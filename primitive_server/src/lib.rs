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
// itself: the accept loop, the tick loop, and the wiring between them.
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
        let x = self.ctx.world.wrap().wrap_block(x);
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
        let body = primitive_shared::raft::launch(aim, yaw, &|x, y, z| self.ctx.world.cached_block(x, y, z))?;
        self.ctx.rafts.lock().unwrap_or_else(|e| e.into_inner()).launch(body)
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
    tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_ok() {
            say!(ctx.admin.log, "\n[server] shutdown requested");
            ctx.request_shutdown();
        }
    });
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
        metrics: Arc::new(Metrics::default()),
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

/// When the next tick is due, kept on a grid of `period`s rather than
/// counted from whenever the last one happened to run.
///
/// **A dedicated server on a busy machine ran the world at three quarters
/// speed and said it was fine.** The night check put a compile on every
/// core and watched the server report 12.5 to 17 ticks a second with
/// `busy 0.0-0.3 ms` and `overruns 0` -- the same server on High priority
/// held 20. The work was never late; the *wake* was. The tick loop was a
/// `tokio::time::interval` with `MissedTickBehavior::Delay`, and Delay
/// treats a wake more than five milliseconds late as a missed tick and
/// starts the next period from *now*: every late wake was lost for good,
/// and a scheduler that hands the thread back 15 ms late every time turns
/// 50 ms ticks into 65 ms ones. The world is stepped by `tick_duration`
/// whatever the wall says, so growth, fire and animals all ran slow, and
/// snapshots reached clients at 15 Hz against the 20 promised in `Welcome`
/// -- which a client sees as every animal stuttering (the second symptom
/// `ask_for_a_finer_timer` describes, with a different cause).
///
/// So a late tick moves the *next* due time by one period from where it was
/// due, not from when it ran: a wake 15 ms late is followed by a tick 35 ms
/// later, and a hitch of half a second is followed by the ten ticks it
/// owed, back to back. **Up to `PAUSE_GAP` and no further**: a debt past it
/// is not a slow machine but a stopped process -- a laptop asleep, a phone
/// in a pocket, a debugger -- and is dropped, the grid starting again from
/// now. Catching up a night would be a day of simulation in a burst with
/// nobody there to see it.
///
/// Rejected, the two other behaviours tokio offers:
///
/// * **`Burst`** catches up everything, the night included, unless the
///   loop notices the gap and resets the interval -- the policy then lives
///   half in tokio and half here, and tokio's own five-millisecond "not
///   really late" allowance is a third rule nobody can see.
/// * **`Skip`** keeps the grid and so fixes small late wakes, but drops
///   every tick a hitch longer than a period swallowed: a machine that
///   stalls the server 120 ms twice a second is back at 16 Hz.
///
/// Written as a plain struct over `Instant`s so the arithmetic is tested
/// without a runtime or a wall (`tick_schedule_tests`).
#[derive(Clone, Copy, Debug)]
struct TickSchedule {
    due: Instant,
    period: Duration,
}

impl TickSchedule {
    fn new(now: Instant, period: Duration) -> Self {
        Self { due: now + period, period }
    }

    /// When the next tick should run. In the past while there is a debt.
    fn due(&self) -> Instant {
        self.due
    }

    /// A tick was woken for at `now`: the next one is a period after this
    /// one was *due* -- or, if the loop is further behind than a pause,
    /// a period from now with the debt forgiven.
    fn woke(&mut self, now: Instant) {
        self.due += self.period;
        if now.saturating_duration_since(self.due) > PAUSE_GAP {
            self.due = now + self.period;
        }
    }
}

#[cfg(test)]
mod tick_schedule_tests {
    use super::*;

    const PERIOD: Duration = Duration::from_millis(50);

    /// Runs the loop's arithmetic for `seconds` of wall, every wake coming
    /// `late(i)` after it was asked for and every tick costing a third of a
    /// millisecond, and counts the ticks.
    fn ticks_in(seconds: u64, late: impl Fn(usize) -> Duration) -> usize {
        let start = Instant::now();
        let end = start + Duration::from_secs(seconds);
        let mut schedule = TickSchedule::new(start, PERIOD);
        let mut now = start;
        let mut ran = 0;
        loop {
            // The loop asks to wake at `due`; a wake asked for in the past
            // is immediate, and either way the scheduler adds its lateness.
            now = now.max(schedule.due()) + late(ran);
            if now > end {
                return ran;
            }
            schedule.woke(now);
            ran += 1;
            now += Duration::from_micros(300);
        }
    }

    #[test]
    fn a_server_whose_every_wake_is_a_few_milliseconds_late_still_runs_twenty_ticks_a_second() {
        // The night check's machine: the thread handed back 3 to 15 ms late,
        // every time. Delay made that 12.5-17 ticks a second.
        let pattern = [3, 8, 15, 12, 5, 9, 15, 4];
        let ran = ticks_in(60, |i| Duration::from_millis(pattern[i % pattern.len()]));
        assert!((1190..=1200).contains(&ran), "{ran} ticks in a minute of late wakes, not 1200");
    }

    #[test]
    fn a_hitch_shorter_than_a_pause_is_made_up_and_does_not_shift_the_grid() {
        // Half a second lost once a second -- a machine paging, a burst of
        // somebody else's work -- and still twenty a second over a minute.
        let ran = ticks_in(60, |i| if i % 20 == 0 { Duration::from_millis(500) } else { Duration::ZERO });
        assert!((1190..=1200).contains(&ran), "{ran} ticks in a minute with a hitch a second, not 1200");
        let start = Instant::now();
        let mut schedule = TickSchedule::new(start, PERIOD);
        schedule.woke(start + PERIOD + Duration::from_millis(500));
        assert_eq!(schedule.due(), start + 2 * PERIOD, "a late tick moved the grid instead of being caught up");
    }

    #[test]
    fn a_night_asleep_is_not_caught_up_in_a_burst_of_ticks() {
        let start = Instant::now();
        let mut schedule = TickSchedule::new(start, PERIOD);
        let morning = start + Duration::from_secs(8 * 3600);
        schedule.woke(morning);
        assert_eq!(schedule.due(), morning + PERIOD, "the night was owed as ticks");
        // ...and a stall just past the pause line is the same.
        let mut schedule = TickSchedule::new(start, PERIOD);
        let after = start + PERIOD + PAUSE_GAP + PERIOD + Duration::from_millis(1);
        schedule.woke(after);
        assert_eq!(schedule.due(), after + PERIOD);
    }
}

/// **A dedicated server asks for a little more of the processor than a
/// program the player started by hand.**
///
/// The schedule above makes up the ticks a busy machine delays; this makes
/// fewer of them late in the first place, so snapshots reach clients evenly
/// rather than in pairs. The night check's server held 20 ticks a second on
/// High priority under the same load that had it at 12.5 on Normal.
///
/// Above normal and not High: High is the class Task Manager warns about,
/// and a server that briefly wants a whole core (a burst of generation)
/// should not be able to take the desktop's input away to get it. Never
/// Realtime. **Only the standalone binary** -- the embedded server is a
/// task inside the game client's process, and raising the class there
/// would raise the renderer too, deciding something about the player's
/// machine nobody asked for. And the process rather than the tick loop's
/// thread, because the tick loop is a task on a multi-threaded runtime and
/// is run by whichever worker picks it up: no one thread is "the tick
/// thread" to raise.
#[cfg(windows)]
pub fn ask_for_a_dedicated_servers_share() {
    const ABOVE_NORMAL_PRIORITY_CLASS: u32 = 0x0000_8000;
    extern "system" {
        fn GetCurrentProcess() -> isize;
        fn SetPriorityClass(process: isize, class: u32) -> i32;
    }
    // SAFETY: the pseudo-handle of this process and a documented constant;
    // a refusal leaves the server at Normal, which it ran at before.
    let raised = unsafe { SetPriorityClass(GetCurrentProcess(), ABOVE_NORMAL_PRIORITY_CLASS) } != 0;
    if !raised {
        eprintln!("[server] the system kept this process at normal priority; ticks may be late under load");
    }
}

/// Elsewhere a raised priority is `nice` with a negative number, which an
/// ordinary user may not ask for; the schedule's catching up is the whole
/// answer there.
#[cfg(not(windows))]
pub fn ask_for_a_dedicated_servers_share() {}

/// Everything that measures a player by the wall, told the wall jumped.
fn forgive_the_pause(ctx: &Context, gap: Duration) {
    if ctx.options.logging {
        say!(ctx.admin.log, 
            "[server] {:.1} s passed between two ticks; the process was not running, and nobody is timed out for it",
            gap.as_secs_f32()
        );
    }
    for handle in ctx.registry.handles() {
        handle.forgive_pause();
    }
}

async fn tick_loop(ctx: Arc<Context>) {
    // Before the ticker is built, because it is the ticker this is for.
    ask_for_a_finer_timer();

    let tick_duration = ctx.settings.tick_duration();
    // On a grid, and caught up when late. See `TickSchedule` for the
    // 15-tick world this replaced.
    let mut schedule = TickSchedule::new(Instant::now(), tick_duration);

    let keepalive_every =
        ((ctx.settings.keepalive_interval_secs * ctx.settings.tick_rate_hz) as u64).max(1);
    let time_sync_every =
        ((primitive_shared::protocol::TIME_SYNC_SECONDS * ctx.settings.tick_rate_hz) as u64).max(1);
    let client_timeout = Duration::from_secs_f32(ctx.settings.client_timeout_secs);
    let radius = ctx.settings.interest_radius_blocks;

    // Reused every tick for every player. These were two fresh `Vec`s
    // per player per tick -- at 20 Hz and a full server, tens of
    // thousands of allocations a second for data that is serialised
    // and dropped immediately.
    let mut visible: Vec<PlayerState> = Vec::new();
    // Each player's own figure as last sent them (`ServerMessage::YourFigure`).
    let mut figures_sent: std::collections::HashMap<PlayerId, PlayerState> = std::collections::HashMap::new();
    let mut visible_entities: Vec<primitive_shared::protocol::EntityState> = Vec::new();
    /// Above this many blocks a second, a player is sprinting.
    ///
    /// Between a walk (5.5) and a sprint (8.8), so that neither a
    /// laggy update nor a player being carried downhill by their own
    /// momentum is billed as running. See `survival::Effort`.
    const SPRINT_THRESHOLD: f32 = 7.0;
    // Where each player was when hunger last billed them, so the
    // distance moved can be measured without a field on the player.
    //
    // A local rather than state on `PlayerRuntime`, because it is the
    // tick loop's own bookkeeping: nothing else in the server has any
    // business knowing where somebody was one tick ago, and a field
    // would invite something to.
    let mut billed_position: std::collections::HashMap<PlayerId, (f32, f32, f32)> =
        std::collections::HashMap::new();
    // On a server whose ticks are asked for (`TickPacer`), when each player
    // was last heard from and the tick that noticed it: the keepalive's
    // clock there. A local for the reason the one above is. See the
    // keepalive below.
    let mut heard_at_tick: std::collections::HashMap<PlayerId, (Instant, u64)> = std::collections::HashMap::new();
    // What the sky puts back into standing water. A local for the same
    // reason: it is a clock and a random number generator, it belongs to
    // the tick and nothing else in the server has any business reaching
    // for it. See `logic::water::Rainfall`.
    let mut rainfall = water::Rainfall::new();
    // ...and what the year does to standing water: the bay that closes in
    // the autumn and opens in the spring. A local for the rain's reason --
    // it is a clock and a random number generator, and it belongs to the
    // tick. See `logic::water::Frost`.
    let mut frost = water::Frost::for_world(u64::from(ctx.world.seed()));
    // ...and when the bodies standing on its ice were last weighed, once a
    // second (`logic::thin_ice`): a transform is not sent by a player who is
    // standing still, and a sheet that the cold has thinned under one is a
    // sheet they should fall through all the same.
    let mut since_weighed = 0.0f32;
    frost.reach_view(ctx.settings.view_distance_chunks);
    let mut snowfall = crate::logic::snowfall::Snowfall::new();
    snowfall.reach_view(ctx.settings.view_distance_chunks);
    // Whether the sky is held wet for `PRIMITIVE_SNOW_LAYERS`' snowfall, so
    // it is handed back once, when the snow has grown (`hook_sky`).
    let mut hook_snowing = false;
    // The rain on the boards; a local for the snow's reason. See
    // `logic::weathering`.
    let mut weathering = crate::logic::weathering::Weathering::new();
    // The dry summer on the land, and the stage of it each player was last
    // told of; locals for the snow's reason. See `logic::drought`.
    let mut drought_land = crate::logic::drought::DroughtLand::new();
    let mut drought_told: std::collections::HashMap<PlayerId, primitive_shared::drought::Stage> =
        std::collections::HashMap::new();
    // The clock the world's food goes off by. A local for the same
    // reason again; see `logic::rot`.
    let mut rot = logic::rot::Rot::new();
    // Where the wind brings the tumbleweeds from (`logic::tumbleweeds`). A
    // local for the rain's reason: a random number generator that belongs to
    // the tick.
    let mut tumble_dice = logic::rng::Rng::from_clock();
    // ...and the boars' noses over the caches (`logic::caches`), the same.
    let mut cache_noses = logic::rng::Rng::from_clock();
    // ...and whether they were standing on something, which is the only
    // way the server can see a jump: a player who was on the ground, is
    // not now, and has gone *up* has jumped. Leaving a ledge is the same
    // transition without the rise, and it costs nothing, which is right
    // -- falling is not effort.
    let mut billed_grounded: std::collections::HashMap<PlayerId, bool> =
        std::collections::HashMap::new();
    // Whether the last `Entities` message sent to each player had
    // anything in it, so the *first* empty one is sent and the rest are
    // not. See the note at the send site.
    let mut sent_entities: std::collections::HashMap<PlayerId, bool> =
        std::collections::HashMap::new();
    // ...and whether each head was under water last tick, which is the
    // only way to turn a *state* the tick loop already computes into the
    // two *events* a mod can act on. A local for the same reason the
    // three above are: nothing else in the server has any business
    // knowing whether somebody was submerged one tick ago, and a field
    // on `PlayerRuntime` would invite something to.
    let mut was_submerged: std::collections::HashMap<PlayerId, bool> =
        std::collections::HashMap::new();
    // When the last tick ran, and whether the loop was held still since.
    // See `PAUSE_GAP`.
    let mut last_tick_at = Instant::now();
    let mut was_paused = false;

    loop {
        // Every background loop exits on shutdown rather than running
        // until the process does. That is invisible for the standalone
        // binary, whose shutdown *is* the process ending -- but the
        // client starts and stops a server for every singleplayer
        // session, and a tick loop per world left running would go on
        // ticking, saving and simulating for the rest of the game.
        // Whose clock the tick is on: the wall's, or the caller's. See
        // `TickPacer`.
        match &ctx.pacer {
            None => {
                let late = Duration::from_micros(ctx.late_wake_us.load(Ordering::Relaxed));
                let wake = tokio::time::Instant::from_std(schedule.due() + late);
                tokio::select! {
                    _ = tokio::time::sleep_until(wake) => schedule.woke(Instant::now()),
                    _ = ctx.shutdown_requested() => break,
                }
            }
            Some(pacer) => tokio::select! {
                permit = pacer.asked.acquire() => match permit {
                    // Taken for good: the count of ticks run is the
                    // answer, and handing the permit back would let the
                    // same ask be spent twice.
                    Ok(permit) => permit.forget(),
                    Err(_) => break,
                },
                _ = ctx.shutdown_requested() => break,
            },
        }
        // From here to the end of the iteration this tick is owed to
        // whoever asked for it, however the iteration ends.
        let _finish = ctx.pacer.as_ref().map(TickFinish);
        if let Some(stall) = ctx.stall.lock().unwrap_or_else(|e| e.into_inner()).take() {
            std::thread::sleep(stall);
        }
        // Held still: nothing is simulated, nobody is pinged or timed
        // out, and the clock does not move. See `Server::set_paused`.
        if ctx.paused.load(Ordering::Acquire) {
            was_paused = true;
            last_tick_at = Instant::now();
            continue;
        }
        // **The tick is one step of the game, and a save is taken between
        // steps** (`stores::Still`): a corpse filled from a pack, a kiln
        // emptied onto the ground, is never half in one store's picture and
        // half in another's. Let go at the end of the iteration, before the
        // next wait.
        let _one_step = ctx.still.enter();
        let started = Instant::now();
        let gap = started.saturating_duration_since(last_tick_at);
        last_tick_at = started;
        if was_paused || gap > PAUSE_GAP {
            was_paused = false;
            forgive_the_pause(&ctx, gap);
        }
        ctx.world.refresh_clock();
        let tick = ctx.clock.advance();
        ctx.metrics.ticks.fetch_add(1, Ordering::Relaxed);

        // --- plugins ---
        // Once a second rather than every tick: a script that runs 20
        // times a second is a footgun for plugin authors, and nothing
        // a plugin does here needs tick precision.
        if tick.is_multiple_of((ctx.settings.tick_rate_hz as u64).max(1)) {
            fire_plugin_hook(&ctx, "on_tick", vec![crate::logic::plugins::Value::Int(tick as i64)], None);
        }
        // ...and the owner's rules that asked for every tick, which no
        // plugin may (see above). Nothing is held here; see `game::rules`.
        game::rules::tick(&ctx);
        // ...and the Rust mods that asked for every tick (`rustmod`). Native
        // code with the whole `Context` in its hands, and no lock held.
        for (_, on_tick) in &ctx.rust.tick {
            on_tick(&ctx, tick);
        }

        // --- felled trees landing ---
        // On the tick their fall is over (`fall::landing_ticks`): the logs a
        // client has been drawing in the air are written where they came down.
        land_trees(&ctx, tick);

        // --- falling blocks ---
        // Every tick, with the real timestep: falling blocks are
        // entities now, so this integrates their motion rather than
        // teleporting them one cell at a time.
        {
            let (mut changes, entity_count) = {
                let mut sim = ctx.falling.lock().unwrap_or_else(|e| e.into_inner());
                let changes = sim.step(&*ctx.world, tick_duration.as_secs_f32());
                (changes, sim.entity_count())
            };
            // ...and anything else registered, on the same tick and
            // into the same batch. Water is the one that ships; the
            // emptiness check keeps this to a lock and a length for a
            // server that has none.
            {
                // **Where the players are, once a second**, so a flow with
                // more to do than its budget spends it where somebody is
                // looking (`water::Water::nearest_first`). A second, because
                // a walk crosses a few blocks in it and the order only has
                // to be roughly right. Collected before the mechanics are
                // locked, so no player's lock is ever taken under theirs.
                let around: Option<Vec<(i32, i32, i32)>> = tick.is_multiple_of((ctx.settings.tick_rate_hz as u64).max(1)).then(|| {
                    ctx.registry
                        .handles()
                        .iter()
                        .map(|handle| {
                            let (x, y, z) = handle.state.lock().unwrap_or_else(|e| e.into_inner()).position;
                            (x.floor() as i32, y.floor() as i32, z.floor() as i32)
                        })
                        .collect()
                });
                let mut mechanics = ctx.mechanics.lock().unwrap_or_else(|e| e.into_inner());
                if !mechanics.is_empty() {
                    if let Some(around) = around {
                        mechanics.near(&around);
                    }
                    changes.extend(mechanics.step(&*ctx.world, tick_duration.as_secs_f32()));
                }
                // **A heap running water took goes downstream as the handfuls
                // it was** (`water::Carried`): put in the stream where it
                // stood, moving the way the water was, and the current does
                // the rest (`items::step_one`). Deleted, a trench bank washed
                // out was earth that went nowhere.
                let carried = mechanics.take_carried();
                drop(mechanics);
                if !carried.is_empty() {
                    let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
                    for heap in carried {
                        let Some((handful, count)) = primitive_shared::build::handfuls_left(heap.block) else {
                            continue;
                        };
                        let centre = (heap.at.0 as f32 + 0.5, heap.at.1 as f32 + 0.25, heap.at.2 as f32 + 0.5);
                        // A nudge the way the water goes, not its speed: a
                        // spawn is a lob (`Items::spawn_worn`), and a
                        // stream's two blocks a second as a lob threw the
                        // earth out of the channel.
                        let (vx, vz) = heap.velocity;
                        let speed = (vx * vx + vz * vz).sqrt();
                        let nudge = if speed > 0.0 { (vx / speed * 0.5, vz / speed * 0.5) } else { (0.0, 0.0) };
                        items.spawn(
                            handful,
                            count,
                            primitive_shared::geometry::wide(centre),
                            (nudge.0, 0.0, nudge.1),
                            None,
                            Instant::now(),
                        );
                    }
                }
            }
            // A column of sand sliding away takes whatever was growing
            // on top of it. Done here rather than inside the simulation
            // because the simulation is about sand: it has no opinion on
            // plants, and giving it one would mean teaching it about
            // drops and inventories too.
            if !changes.is_empty() {
                let mut fallen = Vec::new();
                for change in &changes {
                    fallen.extend(collapse_unsupported(
                        &ctx,
                        change.global_x,
                        change.global_y,
                        change.global_z,
                    ));
                }
                changes.extend(fallen);
            }
            ctx.metrics
                .falling_entities
                .store(entity_count as u64, Ordering::Relaxed);

            // **Moving water, for the beavers** (`animals::woods`): every cell
            // the flow just wrote that is still water. A river standing in its
            // bed writes nothing and is heard by nobody; a pond let out through
            // its bank writes a front of cells every step, and that front is
            // where the beavers go.
            let running: Vec<(i32, i32, i32)> = changes
                .iter()
                .filter(|c| primitive_shared::types::is_liquid(c.block_id))
                .map(|c| (c.global_x, c.global_y, c.global_z))
                .collect();
            if !running.is_empty() {
                ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).hear_running_water(running);
            }

            broadcast_changes(&ctx, changes);
            // After the blocks have moved and before anything else reads
            // health: whoever a block fell through this tick is hurt now,
            // through the armour path. See `logic::collapse`.
            logic::collapse::crush_whoever_is_under(&ctx);
        }

        // --- the sky ---
        //
        // Before anything that reads it: the fires want to know whether
        // it is raining on them this tick rather than last one. Costs a
        // subtraction on every tick and a message a few times an hour.
        // The drought's calendar is the world's clock (`World::drought_at`),
        // and the sky is held dry for as long as a dry spell is over the
        // world (`Sky::set_dry_spell`) -- told before it steps, so the spell
        // that ends this tick breaks in a storm this tick.
        ctx.world.note_world_days(ctx.clock.world_days());
        let dry_spell = ctx.world.drought().sky_dry(ctx.clock.world_days());
        let raining = {
            let (changed, now) = {
                let mut sky = ctx.sky.lock().unwrap_or_else(|e| e.into_inner());
                sky.set_dry_spell(dry_spell);
                let changed = sky.step(tick_duration.as_secs_f32());
                // Read out of the same lock the step took, because the
                // rain below wants it and a second lock a tick for a
                // value that has just been computed is a lock a tick for
                // nothing.
                (changed, sky.weather())
            };
            if let Some(weather) = changed {
                ctx.fires
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .set_weather(weather);
                // ...and the pits, which the rain puts out on the same
                // news.
                ctx.pits
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .set_weather(weather);
                weather_changed(&ctx, weather);
                let sync = ServerMessage::WeatherSync { weather };
                if let Some(frame) = players::frame(&sync) {
                    for handle in ctx.registry.handles() {
                        handle.send_frame(Arc::clone(&frame), &sync);
                    }
                }
                if ctx.options.logging {
                    say!(ctx.admin.log, "[weather] {}", weather.name());
                }
            }
            now.is_wet()
        };

        // Everyone currently connected, sampled once for the whole
        // tick.
        //
        // This used to be asked for separately by each pass that wanted
        // it -- the item pickup, the snapshots, the regeneration -- and
        // each ask copies the map into a fresh `Vec` of reference
        // counts. Three copies a tick is nothing at two players and
        // exactly the shape of thing that stops being nothing at two
        // hundred.
        let handles = ctx.registry.handles();

        // --- the rain, into whatever standing water it can find ---
        //
        // **The one thing in the game that makes water**, and the only
        // reason a world that has been played in for a month is not
        // drier than the one that was generated. Everything about how it
        // is bounded is in `logic::water::Rainfall`; what belongs here is
        // only that it needs to know where people are, which this file
        // knows and that one does not.
        //
        // The clock is asked first and the positions collected second,
        // so a dry sky costs a comparison and a wet one costs a lock per
        // player once every two seconds.
        // --- spilled water, soaking away ---
        //
        // Every tick and not on the rain's clock, because a spill's minute
        // and a half is counted in the ticks it stood; nothing but a length
        // check when nothing has been spilled, which is nearly always.
        {
            let dried = {
                let mut spills = ctx.spills.lock().unwrap_or_else(|e| e.into_inner());
                if spills.is_empty() {
                    Vec::new()
                } else {
                    spills.dry(&*ctx.world, tick_duration.as_secs_f32())
                }
            };
            let changes: Vec<BlockChange> = dried
                .into_iter()
                .map(|((x, y, z), block_id)| {
                    notify_mechanics(&ctx, x, y, z);
                    BlockChange { global_x: x, global_y: y, global_z: z, block_id }
                })
                .collect();
            broadcast_changes(&ctx, with_what_let_go(&ctx, changes));
        }

        if rainfall.due(tick_duration.as_secs_f32(), raining) && !handles.is_empty() {
            let around: Vec<(i32, i32, i32)> = handles
                .iter()
                .map(|handle| {
                    let (x, y, z) = handle
                        .state
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .position;
                    (
                        x.floor() as i32,
                        (y.floor() as i32)
                            .clamp(0, primitive_shared::types::CHUNK_SIZE_Y as i32 - 1),
                        z.floor() as i32,
                    )
                })
                .collect();
            // **Told to the clients, every drop.** This used to say nothing
            // was broadcast because three eighths and four drew alike --
            // true once, and not since every eighth has been drawn at its
            // own height (`fluid::surface_height`). Most drops land in a
            // cell with nowhere to send the eighth (that is what the sky
            // asks of a cell, `Rainfall::standing`), so the flow never
            // writes it again either, and the client went on drawing the
            // pond an eighth lower than the server held it -- a player's
            // eyes on one surface and their collider and drowning on
            // another, in exactly the place it rains.
            let changes: Vec<BlockChange> = rainfall
                .fall(&*ctx.world, &around)
                .into_iter()
                .map(|((x, y, z), block_id)| {
                    // ...and the flow, or the water the sky just added
                    // sits there until something else nearby is disturbed.
                    notify_mechanics(&ctx, x, y, z);
                    BlockChange { global_x: x, global_y: y, global_z: z, block_id }
                })
                .collect();
            broadcast_changes(&ctx, changes);
        }

        // --- the year, into the water it can see ---
        //
        // Ice that forms in the autumn and opens in the spring. The
        // generator lays only the ice that never thaws
        // (`worldgen::freezes`); this is the rest of it, and the two used to
        // be one number -- which is why a northern lake was frozen solid in
        // a country whose thermometer read twenty degrees. Everything about
        // how it is bounded is in `logic::water::Frost`; what belongs here
        // is that it needs to know where people are and what day it is.
        //
        // The clock is asked first and the positions collected second, on
        // the rain's terms: a tick that is not due costs one comparison.
        if frost.due(tick_duration.as_secs_f32()) && !handles.is_empty() {
            let around: Vec<(i32, i32, i32)> = handles
                .iter()
                .map(|handle| {
                    let (x, y, z) = handle.state.lock().unwrap_or_else(|e| e.into_inner()).position;
                    (
                        x.floor() as i32,
                        (y.floor() as i32).clamp(0, primitive_shared::types::CHUNK_SIZE_Y as i32 - 1),
                        z.floor() as i32,
                    )
                })
                .collect();
            let world = Arc::clone(&ctx.world);
            let changes = frost.pass(
                &*ctx.world,
                &around,
                ctx.clock.world_days(),
                |x, y, z| world.climate_at(x, y, z).0,
                |z| world.latitude_degrees(z),
            );
            // **Broadcast, unlike the rain.** Water going from three eighths
            // to four draws identically and ice does not: a lid arriving is
            // a cell every client has to redraw. The flow simulation is told
            // as well, because water that has just been uncovered by a thaw
            // has to be looked at again -- it may have somewhere to go.
            for change in &changes {
                notify_mechanics(&ctx, change.global_x, change.global_y, change.global_z);
            }
            // A pad on water that has frozen is on ice, which holds it no more
            // than mud does (`types::floats_on_water`).
            broadcast_changes(&ctx, with_what_let_go(&ctx, changes));
        }

        // --- the bodies on the ice, once a second ---
        //
        // A player at rest sends no transform, so the weighing that
        // `net::connection` does for one that moves never reaches them; this
        // is the standing still of it. Everything it reads is the server's
        // own: where the body is, whether it is on the ground, what it carries.
        since_weighed += tick_duration.as_secs_f32();
        if since_weighed >= 1.0 {
            since_weighed = 0.0;
            for handle in &handles {
                let (feet, mass, standing) = {
                    let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                    let carried = state.inventory.total_weight() + state.equipment.weight();
                    (state.position, primitive_shared::ice::BODY_KG + carried, state.on_ground && !state.flying)
                };
                if standing {
                    logic::thin_ice::weigh(&ctx, feet, mass, logic::thin_ice::Press::Standing);
                }
            }
        }

        // --- the snow, onto the ground it falls on ---
        //
        // A snowfall lays drifts round the players and a thaw takes them
        // back; everything about how is in `logic::snowfall`. Beside the
        // frost because it asks the frost's questions -- where people are,
        // what the climate and the season say -- and the rain's one besides.
        let code = ctx.snow_held.load(std::sync::atomic::Ordering::Relaxed);
        let grows = code != SNOW_NOT_HELD && code & SNOW_GROWS != 0;
        let held = (code != SNOW_NOT_HELD).then_some(code & !SNOW_GROWS);
        if snowfall.held() != held || snowfall.grows() != grows {
            match held {
                Some(depth) if grows => snowfall.grow_to_depth(depth),
                _ => snowfall.hold_depth(held),
            }
        }
        // **The hook's snow comes out of a snowing sky** (`grow_to_depth`):
        // held wet while it grows, so the client draws it falling and the
        // sky goes grey, and handed back to the weather once it has grown.
        let wanted = snowfall.still_growing();
        if wanted != hook_snowing {
            hook_snowing = wanted;
            hook_sky(&ctx, wanted);
        }
        if snowfall.due(tick_duration.as_secs_f32()) && !handles.is_empty() {
            let around: Vec<(i32, i32, i32)> = handles
                .iter()
                .map(|handle| {
                    let (x, y, z) = handle.state.lock().unwrap_or_else(|e| e.into_inner()).position;
                    (
                        x.floor() as i32,
                        (y.floor() as i32).clamp(0, primitive_shared::types::CHUNK_SIZE_Y as i32 - 1),
                        z.floor() as i32,
                    )
                })
                .collect();
            let world = Arc::clone(&ctx.world);
            let changes = snowfall.pass(
                &*ctx.world,
                &around,
                crate::logic::snowfall::Sky {
                    precipitating: raining,
                    // The sun on the snow: day, and nothing falling out of
                    // the sky between them.
                    sunny: !raining && !crate::logic::animals::is_night(ctx.clock.time_of_day()),
                },
                ctx.clock.world_days(),
                |x, y, z| world.climate_at(x, y, z).0,
                |z| world.latitude_degrees(z),
                |x, z| primitive_shared::season::deepest_snow(world.biome_at(x, z)),
            );
            for change in &changes {
                notify_mechanics(&ctx, change.global_x, change.global_y, change.global_z);
            }
            broadcast_changes(&ctx, changes);
        }

        // --- the rain, onto the boards it falls on ---
        //
        // Boards with open sky over them grey and, over years, rot; see
        // `logic::weathering`. The sky is noted every tick, so the boards
        // start drying the moment it clears; the positions are only
        // collected on a pass. **Mechanics are told**, and that matters here
        // more than for the snow: a board gone rotten holds like earth
        // (`falling::material_looseness`), and the collapse has to look at
        // the roof it is in.
        if weathering.due(tick_duration.as_secs_f32(), raining) && !handles.is_empty() {
            let around: Vec<(i32, i32, i32)> = handles
                .iter()
                .map(|handle| {
                    let (x, y, z) = handle.state.lock().unwrap_or_else(|e| e.into_inner()).position;
                    (
                        x.floor() as i32,
                        (y.floor() as i32).clamp(0, primitive_shared::types::CHUNK_SIZE_Y as i32 - 1),
                        z.floor() as i32,
                    )
                })
                .collect();
            let changes = weathering.pass(&*ctx.world, &around, ctx.clock.day_length_seconds);
            for change in &changes {
                notify_mechanics(&ctx, change.global_x, change.global_y, change.global_z);
            }
            broadcast_changes(&ctx, changes);
        }

        // --- the ground, moving on its own ---
        //
        // Slopes that slide, roofs that sag, quakes -- and the warnings
        // before each; everything about it is in `logic::upheaval`. Here
        // because it needs where everybody is, the sky and the falling
        // blocks, and hands back what moved and what is to be told.
        let tick_seconds = tick_duration.as_secs_f32();
        let upheaval_due = ctx.upheaval.lock().unwrap_or_else(|e| e.into_inner()).due(tick_seconds);
        if upheaval_due && !handles.is_empty() {
            step_upheaval(&ctx, &handles, 1.0);
        }

        // --- the dry summer, on the land ---
        //
        // Turf going yellow, earth cracking, shallow water going down, and
        // all of it back after the rain; see `logic::drought`. The notices
        // are said to each player as the stage under them changes.
        if drought_land.due(tick_seconds) && !handles.is_empty() {
            step_drought(&ctx, &handles, &mut drought_land, &mut drought_told);
        }

        // Forget the three per-player notes above about anyone who has
        // left. **A player id is never reused** -- `Registry::allocate_id`
        // is a counter -- so an entry for somebody who logged out can
        // never be read again, and nothing here ever removed one: the
        // maps grew by three entries per session for the life of the
        // process. Invisible on a server that is restarted daily and a
        // slow leak on one that is not.
        //
        // Guarded by the length rather than run every tick, so the
        // common case -- nobody left this tick -- is a comparison. The
        // sweep costs one pass over the maps, on the tick after a
        // departure and no other.
        if billed_position.len() > handles.len() {
            let online: std::collections::HashSet<PlayerId> =
                handles.iter().map(|handle| handle.id).collect();
            billed_position.retain(|id, _| online.contains(id));
            billed_grounded.retain(|id, _| online.contains(id));
            sent_entities.retain(|id, _| online.contains(id));
            was_submerged.retain(|id, _| online.contains(id));
        }

        // --- rafts, and whoever is standing on them ---
        //
        // Before the items and long before the snapshots: a rider's world
        // position is worked out here from their raft (see
        // `PlayerRuntime::aboard` and `rafts::tick`), so every snapshot sent
        // below has the rider and the raft at the same tick.
        let rafted = rafts::tick(&ctx, &handles, tick_duration.as_secs_f32());
        for (id, (dx, dy, dz)) in &rafted.carried {
            // **Riding is not walking.** The ground a rider covers on a
            // moving deck is the raft's, and billing it as a stride would
            // make a passenger at five blocks a second a sprinter, starving
            // for standing still. Moved by the carriage, the billed position
            // leaves only what they walked on the deck.
            if let Some(billed) = billed_position.get_mut(id) {
                billed.0 += dx;
                billed.1 += dy;
                billed.2 += dz;
            }
        }

        // --- dropped items ---
        //
        // Stepped every tick, and that is all: nothing on the ground goes
        // into a pack unless a hand reaches for it (`pick_up`).
        // --- tumbleweeds ---
        //
        // Before the drops are stepped, because they are drops: a ball that
        // breaks loose here rolls on the same tick. The wind is handed to the
        // item store, which rolls every tumbleweed in it -- the ones the
        // country sends and the ones a player drops alike. See
        // `logic::tumbleweeds`.
        {
            let now = Instant::now();
            let weather = ctx.sky.lock().unwrap_or_else(|e| e.into_inner()).weather();
            let wind = primitive_shared::raft::wind(ctx.clock.world_days(), weather).vector();
            let feet: Vec<(f64, f64, f64)> = handles
                .iter()
                .filter_map(|handle| {
                    let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                    (!state.vitals.is_dead()).then_some(state.position)
                })
                .collect();
            let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
            items.set_wind(wind);
            for at in feet {
                let near = items.tumbleweeds_near(at, logic::tumbleweeds::NEAR);
                let loose = logic::tumbleweeds::loose_ball(
                    at,
                    wind,
                    near,
                    tick_duration.as_secs_f32(),
                    &mut tumble_dice,
                    |x, z| logic::tumbleweeds_surface(&ctx.world, x, z, at.1),
                    |x, z| ctx.world.generator().biome_at(x, z),
                );
                if let Some(spot) = loose {
                    items.spawn(primitive_shared::types::BLOCK_TUMBLEWEED, 1, spot, (0.0, 0.0, 0.0), None, now);
                }
            }
        }

        {
            let now = Instant::now();
            ctx.items.lock().unwrap_or_else(|e| e.into_inner()).step(&ctx.world, tick_duration.as_secs_f32(), now);
        }

        // **Whatever a full queue refused, again** -- after the pick-ups,
        // which are the commonest change to a pack a tick makes. See
        // `resend_owed`.
        resend_owed(&ctx, &handles);

        // Where everybody is, sampled once and reused by the three
        // things that need it: the animals, which decide what to run
        // from; the growth sample, which walks out from players; and
        // nothing else, because everything else already has the
        // handles.
        // ...and who is carrying a lit torch, gathered under the same
        // lock: a wolf keeps off a flame in a hand as it keeps off a
        // hearth on the ground (`Animals::carrying_fire`), and the only
        // place the held item is known is the player's state.
        let mut fire_bearers: Vec<PlayerId> = Vec::new();
        // ...and what each of them is doing that an ear or an eye would
        // notice -- facing, working, jumping, sitting, bleeding -- for the
        // same reason and under the same lock: see `animals::PlayerSign`.
        let mut player_signs: Vec<logic::animals::PlayerSign> = Vec::new();
        // ...and who has a shield up and which way, for the wolves that go
        // round it (`animals::wounds::circles_the_guard`).
        let mut guards: Vec<(PlayerId, f32)> = Vec::new();
        // ...and the state each would cook in, for whatever comes off a
        // fire they are standing at (`smelting::cook_at`). Read here,
        // under the player's own lock, because the hearths are stepped
        // under the fires and the chests, and the player lock is never
        // taken inside those.
        let mut cooks: Vec<logic::smelting::Cook> = Vec::new();
        let where_everyone_is: Vec<(PlayerId, (f32, f32, f32))> = handles
            .iter()
            .map(|h| {
                let state = h.state.lock().unwrap_or_else(|e| e.into_inner());
                if state
                    .inventory
                    .block_in(state.selected_slot)
                    .is_some_and(primitive_shared::types::is_lit_torch)
                {
                    fire_bearers.push(h.id);
                }
                let now = std::time::Instant::now();
                let lately = |at: Option<std::time::Instant>| {
                    at.is_some_and(|at| now.duration_since(at) < std::time::Duration::from_secs(1))
                };
                player_signs.push(logic::animals::PlayerSign {
                    who: h.id,
                    facing: state.yaw,
                    working: state.digging_until.is_some_and(|until| until > now)
                        || lately(state.last_edit)
                        || lately(state.last_swing),
                    airborne: !state.on_ground && !state.flying,
                    low: state.sitting_on.is_some() || state.sleeping_in.is_some() || state.rowing.is_some(),
                    wounded: state.vitals.health() < logic::survival::MAX_HEALTH * 0.5,
                    asleep: state.sleeping_in.is_some() && state.asleep_since.is_some(),
                    held: state.inventory.block_in(state.selected_slot),
                    reek: state.equipment.reek(),
                });
                if state.fight.is_guarding() {
                    guards.push((h.id, state.yaw));
                }
                // At the hearth, which is the station, with the hands a
                // cook uses: see `quality::Maker::craft` for why no tool
                // is `1.0` here.
                cooks.push(logic::smelting::Cook {
                    at: primitive_shared::geometry::narrow(state.position),
                    maker: maker_of(&state, true, 1.0, None),
                });
                (h.id, primitive_shared::geometry::narrow(state.position))
            })
            .collect();

        // --- fires, and what grows ---
        //
        // Both hand back block changes, and both go out through the same
        // batching path the falling sand uses -- one message per chunk
        // per tick, however many cells changed.
        {
            let dt = tick_duration.as_secs_f32();
            // **Kept apart until they have been announced.** Both end up
            // in the same batch on the wire -- one message per chunk,
            // however many cells changed -- but a fire going out and a
            // bush filling again are two different events, and merging
            // the lists first would leave nothing to tell them apart by.
            // Every change `Fires::step` returns is a fire that has just
            // burnt through, and every change `Growth::step` returns is
            // something that grew; see both.
            let fire_changes = {
                let mut fires = ctx.fires.lock().unwrap_or_else(|e| e.into_inner());
                fires.step(&*ctx.world, dt, simulation::DEFAULT_TICK_BUDGET)
            };
            // **The night passes when everybody is in bed, and only
            // then.** One sleeper on a server of five does not decide
            // what time it is for the other four -- that is the rule
            // every game of this shape settles on, and it settles on it
            // because the alternative is a player being marched into
            // morning by somebody they have never met.
            //
            // Singleplayer is the same code with one player in it,
            // which is the whole reason it is written this way: the
            // common case is not a special case.
            //
            // The hours skipped are *charged for*, not skipped over --
            // see `sleep_through_to_dawn` -- and they are skipped behind
            // every sleeper's closed eyes, never in front of them: see
            // `night_may_pass`.
            if night_may_pass(&handles) {
                pass_the_night(&ctx, &handles);
            }

            // A crop's air is the climate's, and the climate reads the fire
            // map (a fire beside a field warms it) -- so this step holds
            // two locks. The weather is read first and let go at once; the
            // fire map is taken *before* the growth queue, which is the
            // order the `/stats` line takes them in as well. A second order
            // anywhere is a deadlock waiting for a busy tick.
            let weather = ctx.sky.lock().unwrap_or_else(|e| e.into_inner()).weather();
            let growth_changes = {
                let fires = ctx.fires.lock().unwrap_or_else(|e| e.into_inner());
                let mut growth = ctx.growth.lock().unwrap_or_else(|e| e.into_inner());
                growth.watch(where_everyone_is.iter().map(|&(_, at)| at).collect());
                let soil = WorldSoil {
                    world: &ctx.world,
                    fires: &fires,
                    world_days: ctx.clock.world_days(),
                    weather,
                };
                growth.step(&*ctx.world, &soil, dt, simulation::DEFAULT_TICK_BUDGET)
            };
            // The carcasses, on the same budget: this only reconciles
            // the queue of changed cells -- a kill joining the list and
            // a butchered one leaving it. The *ageing* is on the rot
            // clock, four times a day, in `rot::Rot::pass`.
            {
                let mut carrion = ctx.carrion.lock().unwrap_or_else(|e| e.into_inner());
                carrion.reconcile(simulation::DEFAULT_TICK_BUDGET, |at| {
                    ctx.world.cached_block(at.0, at.1, at.2)
                });
            }
            // ...and the traps, on the same budget and the same terms: a
            // trap set joins the list here, and the filling is on the rot
            // clock (`rot::Rot::pass`).
            ctx.fishing
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .reconcile(simulation::DEFAULT_TICK_BUDGET, |at| ctx.world.cached_block(at.0, at.1, at.2));
            for change in &fire_changes {
                fire_died(
                    &ctx,
                    (change.global_x, change.global_y, change.global_z),
                );
            }
            for change in &growth_changes {
                growth_step(
                    &ctx,
                    (change.global_x, change.global_y, change.global_z),
                    change.block_id,
                );
            }
            let mut changes = fire_changes;
            changes.extend(growth_changes);
            broadcast_changes(&ctx, changes);

            // ...and the fires in the ground, on their own hour. See
            // `step_pits`.
            step_pits(&ctx, f64::from(dt));

            // ...and the lines in the water. See `step_fishing`.
            step_fishing(&ctx, dt);
            // ...and the fish seen from the bank. See `step_rises`.
            step_rises(&ctx, dt);

            // ...and what the hearths set alight, the smoke they fill a
            // room with and the soot they lay on its ceiling. See
            // `step_wildfire`.
            step_wildfire(&ctx, &where_everyone_is, dt);

            // ...and, in a storm, the bolt that starts one. After the
            // wildfire rather than before it, so a tree lit this tick is
            // adopted by a clock that has already run: the fire starts
            // burning next tick rather than being stepped a tick before
            // it existed. See `step_lightning`.
            step_lightning(&ctx, &where_everyone_is, dt);

            // ...and what the lit ones are cooking. After the fires
            // rather than with them: a hearth that has just gone out
            // this tick should not also finish a batch on it.
            //
            // The two locks are taken here and only here, in this
            // order, which is what keeps the lock order in this file a
            // fact rather than a hope.
            let cooked = {
                let mut fires = ctx.fires.lock().unwrap_or_else(|e| e.into_inner());
                let mut chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
                let mut smelting = ctx.smelting.lock().unwrap_or_else(|e| e.into_inner());
                let world = Arc::clone(&ctx.world);
                smelting.step(
                    &mut fires,
                    &mut chests,
                    move |at| world.cached_block(at.0, at.1, at.2),
                    &cooks,
                    dt,
                )
            };
            // Three lists rather than one: a hearth that drew a log is
            // sent to its watchers but is not a finished smelt, and a
            // hearth whose fire merely got hotter is sent so its gauge
            // moves -- see `smelting::Stepped`.
            for at in cooked.changed.iter().chain(&cooked.warming) {
                broadcast_chest_state(&ctx, *at);
            }
            for at in cooked.finished {
                smelting_finished(&ctx, at);
            }

            // ...and the hides on the racks, on the same tick and out of
            // the same two locks. Stepped on its own coarse interval
            // inside `Drying::step` rather than here, because twelve
            // minutes of curing does not need a twentieth-of-a-second
            // clock -- see `logic::drying`.
            //
            // The weather and the hour are read once and handed in, so
            // the racks and the players are looking at the same sky.
            let stepped = {
                let weather = ctx.sky.lock().unwrap_or_else(|e| e.into_inner()).weather();
                let fires = ctx.fires.lock().unwrap_or_else(|e| e.into_inner());
                let mut chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
                let mut racks = ctx.drying.lock().unwrap_or_else(|e| e.into_inner());
                racks.step(
                    &ctx.world,
                    &fires,
                    &mut chests,
                    weather,
                    ctx.clock.world_days(),
                    dt,
                )
            };
            // **The bar has to move on its own.** A rack's contents do
            // not change for twelve minutes, so a screen told only about
            // changes to them would show one photograph for the whole of
            // the wait -- and the thing a player opened it to find out is
            // exactly what is happening in between. Once every step (two
            // seconds), and only to whoever has that rack open: see the
            // guard at the top of `broadcast_chest_state`.
            for at in stepped.advanced {
                broadcast_chest_state(&ctx, at);
                // The frame empties itself when the last skin is banked,
                // and the block has to stop showing one.
                refresh_rack_block(&ctx, at);
            }
            // ...and the peat set down on the ground, in the same sky. A sod
            // that turned -- half dried, back to wet in the rain, into a
            // brick -- is a different thing lying there, and everybody near
            // is told what (`tell_set_down`); the bar between moves nothing.
            let turned = {
                let weather = ctx.sky.lock().unwrap_or_else(|e| e.into_inner()).weather();
                let fires = ctx.fires.lock().unwrap_or_else(|e| e.into_inner());
                let mut chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
                let mut sods = ctx.peat.lock().unwrap_or_else(|e| e.into_inner());
                sods.step(&ctx.world, &fires, &mut chests, weather, ctx.clock.world_days(), dt)
            };
            for at in turned {
                tell_set_down(&ctx, at);
            }
            // ...and the walls drying in it, which change what the cell *is*:
            // a lift dry enough for the next, or daub washed off its rods.
            // Written as any edit is, so a washed lift that leaves air lets
            // the sand over it come down.
            let walls_changed = {
                let weather = ctx.sky.lock().unwrap_or_else(|e| e.into_inner()).weather();
                let fires = ctx.fires.lock().unwrap_or_else(|e| e.into_inner());
                let mut wet = ctx.walls.lock().unwrap_or_else(|e| e.into_inner());
                // First whatever wet cells the chunks that came in since hold
                // and the list does not: what a crash between the edits' save
                // and `walls.bin`'s left wet for ever (`Walls::adopt`).
                for pos in ctx.world.take_arrivals() {
                    wet.adopt(ctx.world.edits_in(pos));
                }
                wet.step(&ctx.world, &fires, weather, ctx.clock.world_days(), dt)
            };
            for (at, now) in walls_changed {
                if ctx.world.set_block(at.0, at.1, at.2, now) {
                    broadcast_block(&ctx, at, now);
                    ctx.falling.lock().unwrap_or_else(|e| e.into_inner()).on_block_changed(at.0, at.1, at.2);
                    notify_mechanics(&ctx, at.0, at.1, at.2);
                }
            }
            for at in stepped.finished {
                fire_plugin_hook(
                    &ctx,
                    "on_hide_cured",
                    vec![
                        plugins::Value::Int(at.0 as i64),
                        plugins::Value::Int(at.1 as i64),
                        plugins::Value::Int(at.2 as i64),
                    ],
                    None,
                );
            }
        }

        // --- the food, going off ---
        //
        // Four times a game day, every pack, chest and drop. The packs
        // are sent from inside; a chest that aged has to reach whoever
        // is standing at it. See `logic::rot`.
        for at in rot.pass(&ctx, tick_duration.as_secs_f32()) {
            broadcast_chest_state(&ctx, at);
        }

        // --- the caches in the ground ---
        //
        // What the ground let go of some other way than a spade, and what
        // the boars' noses found (`logic::caches`). Nothing to do, and
        // nothing locked past the first look, on a server with no caches.
        logic::caches::tick(&ctx, tick_duration.as_secs_f32(), &mut cache_noses);

        // --- the vermin ---
        //
        // After the food's own clock and before the animals move, so a rat
        // that raided a chest this tick is standing where it was standing
        // when it did. Three clocks, all slow (`logic::vermin`): the map of
        // where people live is warmed every tick and aged every ten
        // seconds, somewhere to put a rat is looked for every thirty, and
        // the containers near one are gone through every twenty.
        let raided = {
            let mut vermin = ctx.vermin.lock().unwrap_or_else(|e| e.into_inner());
            step_vermin(&ctx, &mut vermin, &where_everyone_is, tick_duration.as_secs_f32())
        };
        for at in raided {
            broadcast_chest_state(&ctx, at);
        }

        // --- animals ---
        //
        // Stepped after the sky and the fires and before the snapshots,
        // so what is replicated this tick is where they actually are
        // rather than where they were. The blows come back as data for
        // the same reason a mechanic's changes do: what a hit *does* to
        // a player -- the death screen, the body left behind, the plugin
        // hook -- is the tick loop's business and not the boar's.
        {
            // The rafts' wind (`raft::wind`), read with the sky's lock let go
            // before the animals' is taken: a hunter who has watched the smoke
            // lean knows which side to come at a deer from.
            let (wind, raining) = {
                let weather = ctx.sky.lock().unwrap_or_else(|e| e.into_inner()).weather();
                (
                    primitive_shared::raft::wind(ctx.clock.world_days(), weather).vector(),
                    weather != primitive_shared::weather::Weather::Clear,
                )
            };
            // **Meat left lying, for the foxes**: where it is and nothing else,
            // read with the items' lock let go before the animals' is taken.
            // See `Animals::meat_lying`.
            let meat: Vec<(f32, f32, f32)> = ctx
                .items
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .iter()
                .filter(|item| is_meat(item.block))
                .map(|item| primitive_shared::geometry::narrow(item.position))
                .collect();
            let (blows, births, deaths, fallen, staked, dung, heavy, thefts) = {
                let mut animals = ctx.animals.lock().unwrap_or_else(|e| e.into_inner());
                animals.meat_lying(meat);
                animals.carrying_fire(std::mem::take(&mut fire_bearers));
                animals.player_signs(std::mem::take(&mut player_signs));
                animals.guards(std::mem::take(&mut guards));
                animals.feel_wind(wind);
                animals.rain(raining);
                // The calendar the young grow by and the spring they are
                // born in. See `Animals::calendar`.
                animals.calendar(ctx.clock.world_days());
                let blows = animals.step(
                    &*ctx.world,
                    &where_everyone_is,
                    tick_duration.as_secs_f32(),
                    ctx.clock.time_of_day(),
                );
                // Drained with the same lock that produced them and
                // announced without it -- see `Animals::take_births`.
                (
                    blows,
                    animals.take_births(),
                    animals.take_deaths(),
                    animals.take_fallen(),
                    animals.take_staked(),
                    animals.take_dung(),
                    animals.heavy_feet(),
                    animals.take_thefts(),
                )
            };
            // **A pit's cover gives way under a deer, and under a person**
            // (`pitfall`): every heavy animal and every player, where they
            // stand after the step. Written with the animals' lock let go,
            // for the carcasses' reason.
            collapse_pit_covers(&ctx, heavy.iter().chain(where_everyone_is.iter().map(|(_, at)| at)).copied());
            for at in staked {
                broadcast_staked(&ctx, at);
            }
            // What the kept animals left, written after the lock is gone for
            // the carcasses' reason: `set_block` and the broadcast.
            for at in dung {
                lay_animal_dung(&ctx, at);
            }
            // ...and the bites they took out of the haystacks, on the same
            // terms. Its own drain rather than a ninth member of the tuple
            // above: a lock taken twice a tick is nothing, and the tuple is
            // everybody's.
            let hay_eaten = ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).take_hay_eaten();
            for at in hay_eaten {
                bite_the_haystack(&ctx, at);
            }
            // ...and who the pythons have hold of, kept where they are held.
            let holds = ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).take_holds();
            hold_the_held(&ctx, holds, tick_duration.as_secs_f32());
            // ...and what the woods' animals did to the world -- a stick of a
            // beaver's dam, a bear's mouthful of a berry bush or a hive, a
            // fox's of a carcass -- and the meat the foxes took off the ground,
            // on the same terms (`animals::woods`).
            let (edits, taken) = {
                let mut animals = ctx.animals.lock().unwrap_or_else(|e| e.into_inner());
                (animals.take_edits(), animals.take_meat_taken())
            };
            for edit in edits {
                apply_animal_edit(&ctx, edit);
            }
            for (fox, at) in taken {
                let cell = (at.0.floor() as i32, at.1.floor() as i32, at.2.floor() as i32);
                let mut took = None;
                ctx.items.lock().unwrap_or_else(|e| e.into_inner()).take_lying_in(
                    cell,
                    |block| {
                        let wanted = took.is_none() && is_meat(block);
                        if wanted {
                            took = Some(block);
                        }
                        wanted
                    },
                    1,
                );
                ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).fox_took(fox, took);
            }
            // ...and what the monkeys took, for the same reason: an
            // inventory is the tick loop's, not the animals'.
            for (who, thief) in thefts {
                rob_the_hand(&ctx, who, thief);
            }
            for (entity, at) in births {
                entity_appeared(&ctx, entity, at, true);
            }
            for entity in deaths {
                entity_appeared(&ctx, entity, (0.0, 0.0, 0.0), false);
            }
            // What the world killed rather than anybody's blow -- a fall, a
            // fire, held breath, the last of a spear's poison -- leaves a
            // body the way a spear's kill does. After the lock is gone:
            // `lay_carcass` takes the items and broadcasts.
            //
            // **Every** death comes this way now, a spear's included: the body
            // falls for `animals::FALL_SECONDS` first and the carcass goes
            // where it came to rest. See `Animals::fell`.
            for death in fallen {
                lay_carcass(&ctx, death);
            }
            for blow in blows {
                let Some(victim) = ctx.registry.get(blow.victim) else {
                    continue;
                };
                // What the animal does, rather than one verb for
                // everything alive: a boar gores and a wolf does not
                // have the tusks to.
                //
                // **Every species by name, and no `_` arm.** The catch-all
                // said "gored by a boar" and was wrong from the day the bear
                // arrived: a new hostile animal is exactly when nobody
                // remembers this line, so a new species is a compile error
                // here instead.
                use primitive_shared::animals::Species;
                // The words are the species' own (`Species::death_cause`),
                // because the client reads them back to say them again in
                // the player's language.
                let how = blow.species.death_cause();
                // ...and what the blow leaves on a body, on the same rule:
                // every species by name, so a new hunter is a compile error
                // here rather than an animal whose bite never bleeds. A
                // wolf's teeth cut and never break; a boar's tusk comes in
                // low and bruises what it cuts; a bear or a lion rears and
                // comes down with weight, which is what breaks an arm. See
                // `injury::Blow`.
                use primitive_shared::injury::Blow;
                let wound = match blow.species {
                    Species::Wolf => Blow::Bite,
                    Species::Boar => Blow::Tusk,
                    Species::Bear | Species::Lion => Blow::Claw,
                    Species::Hare
                    | Species::Deer
                    | Species::Sheep
                    | Species::Fowl
                    | Species::Zebra
                    | Species::Antelope
                    | Species::Fish
                    | Species::Cod
                    | Species::Trout
                    | Species::Pike
                    | Species::Herring
                    | Species::Gull
                    | Species::Rat
                    | Species::Monkey
                    | Species::Horse => Blow::Blunt,
                    // **A claw, and it is the only claw in the game that
                    // does not come with weight behind it.** A pinch cuts
                    // where a bear's swipe breaks, and half a point of it
                    // cannot break anything anyway (`Species::Crab`); what
                    // it gets right is the *kind* of hurt, so a hand that
                    // has been nipped bleeds a little rather than aching.
                    Species::Crab => Blow::Claw,
                    // **A forehoof coming down, with the biggest animal alive
                    // behind it**: no edge, all weight, and heavy enough to
                    // break -- which is `Crush`, the falling tree's blow. The
                    // elk is the only one of the five that lands one at all
                    // (`Species::damage`); the other four are named for the
                    // compile error above.
                    Species::Elk => Blow::Crush,
                    Species::Fox | Species::Beaver | Species::Duck | Species::Frog => Blow::Blunt,
                    // **Fangs are teeth**: a snake's bite cuts, a little, and
                    // what it does after is the venom's (`snake_bite`), not the
                    // wound's. The rat snake's is the deep one.
                    Species::Adder | Species::SandViper | Species::Cobra | Species::RatSnake => Blow::Bite,
                    // **Coils are weight with no edge**, the falling tree's blow
                    // spread round a body: what breaks under a python is ribs.
                    Species::Python => Blow::Crush,
                    // **An ostrich's kick ends in a claw** the length of a
                    // finger, with the fastest leg in the world behind it: the
                    // bear's swipe from below, which cuts and breaks.
                    Species::Ostrich => Blow::Claw,
                    // Named for the compile error; none of them lands a blow.
                    Species::Squirrel | Species::Turtle | Species::GrassSnake => Blow::Blunt,
                };
                // **From where the animal stood**, so a raised shield can be
                // asked about it; and a boar's charge, taken on a shield,
                // throws its holder back (`fight::BOAR_SHOVE`). The part is
                // still the teeth's roll.
                let aimed = logic::fight::Aimed {
                    shoves: blow.species == Species::Boar,
                    ..logic::fight::Aimed::from(primitive_shared::geometry::wide(blow.from))
                };
                let outcome = strike_player_aimed(&ctx, &victim, blow.damage, how, wound, aimed).outcome;
                let landed = !matches!(outcome, survival::Outcome::Unchanged);
                if landed {
                    report_vitals(&ctx, &victim, outcome);
                }
                // **What a snake's bite leaves in the blood**, and **what an
                // ostrich's kick does to where you are standing**: both the
                // victim's alone, whoever else is about.
                if landed {
                    snake_bite(&victim, blow.species);
                    if blow.species == Species::Ostrich {
                        kicked(&ctx, &victim, blow.from);
                    }
                }
            }
        }

        // --- riders, on the horses that have just moved ---
        //
        // After the animals and before the snapshots, for the reason the
        // rafts go first (`horses::tick`): the rider and the horse in one
        // snapshot are one instant. What a dead horse carried goes on the
        // ground here too.
        horses::spill(&ctx);
        for (id, (dx, dy, dz)) in horses::tick(&ctx, &handles) {
            // **Riding is not walking**, the raft's rule again: the ground a
            // horse covers is not a stride the rider is billed hunger for.
            if let Some(billed) = billed_position.get_mut(&id) {
                billed.0 += dx;
                billed.1 += dy;
                billed.2 += dz;
            }
        }

        // --- arrows ---
        //
        // After the animals, so an arrow meets a deer where it now is, and
        // before the snapshots, so what is sent is where the arrows are.
        // See `logic::fight::tick_arrows`.
        logic::fight::tick_arrows(&ctx, &handles, tick_duration.as_secs_f32());

        // --- prints in the ground ---
        //
        // After every body has moved this tick -- the players, the animals,
        // the horses under their riders -- so a footfall goes where the foot
        // now is, and before the snapshots for no reason but tidiness: the
        // prints go out on their own clock (`tracks::FLUSH_SECONDS`).
        step_tracks(&ctx, &handles, tick_duration.as_secs_f32());

        // Falling blocks, dropped items and animals, bucketed the same
        // way the players are: built once per tick, queried once per
        // player, so the cost is what is actually near people rather
        // than players x entities. See `EntityGrid`.
        let entity_grid = {
            let sim = ctx.falling.lock().unwrap_or_else(|e| e.into_inner());
            let items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
            let animals = ctx.animals.lock().unwrap_or_else(|e| e.into_inner());
            let rafts = ctx.rafts.lock().unwrap_or_else(|e| e.into_inner());
            let arrows = ctx.arrows.lock().unwrap_or_else(|e| e.into_inner());
            let states: Vec<primitive_shared::protocol::EntityState> = sim
                .entities()
                .iter()
                .map(|e| e.state())
                .chain(items.states())
                .chain(animals.states())
                .chain(rafts.states())
                .chain(arrows.states())
                .collect();
            players::EntityGrid::build(states, radius).with_wrap(ctx.world.wrap())
        };

        if !handles.is_empty() {
            // Sample every player once, then reuse that sample for all
            // recipients. Sampling per recipient would be O(n²) lock
            // acquisitions instead of O(n).
            let states: Vec<(PlayerId, PlayerState)> = handles
                .iter()
                .map(|h| (h.id, h.player_state()))
                .collect();
            // Each player's own line, kept for them before the grid takes
            // the list: see `ServerMessage::YourFigure`.
            let own: Vec<PlayerState> = states.iter().map(|&(_, state)| state).collect();
            // Built once per tick and queried once per player, instead
            // of every player being compared against every other. See
            // `InterestGrid` for the arithmetic that made this worth
            // doing.
            let grid = players::InterestGrid::build(states, radius).with_wrap(ctx.world.wrap());

            // Rebuilt each tick, so a player who has gone is forgotten and
            // one who comes back is sent their figure afresh.
            let mut figures_now = std::collections::HashMap::with_capacity(handles.len());
            for (handle, own) in handles.iter().zip(own) {
                // **Measured against the line last sent, not last tick's.**
                // It was kept every tick whether it went or not, so a change
                // smaller than `same_figure` lets pass *a tick* was never
                // sent however far it added up: a rower's seat turns with
                // the raft by a fortieth of a radian a tick, and their own
                // line kept the heading they took the oars at for the whole
                // of a turn right round.
                let sent = match figures_sent.get(&handle.id) {
                    Some(sent) if sent.same_figure(&own) => *sent,
                    _ => {
                        handle.send(ServerMessage::YourFigure(own));
                        own
                    }
                };
                figures_now.insert(handle.id, sent);
                let origin = {
                    let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                    state.position
                };
                grid.nearby(origin, radius, handle.id, &mut visible);
                if !visible.is_empty() {
                    handle.send(ServerMessage::Snapshot {
                        tick,
                        states: visible.clone(),
                    });
                    ctx.metrics.snapshots_sent.fetch_add(1, Ordering::Relaxed);
                }

                // Entities get the same interest filtering as players.
                //
                // **And an explicit empty set when the last one leaves**,
                // which the players' snapshots do not need and this does.
                // The old contract was "a client drops whatever it stops
                // hearing about", with a 150 ms timeout on the client
                // doing the dropping -- so removal and *silence* were the
                // same signal, and the timeout had to be short enough to
                // make a picked-up item vanish promptly. Three dropped
                // messages in a row then blinked a dropped block out of
                // existence, and chunk data shares this queue, so a
                // player streaming terrain saw exactly that.
                //
                // One empty message when the set empties separates the
                // two: removal is a snapshot that omits the thing, and
                // the client's timeout goes back to being a backstop for
                // a dead connection. It costs one message per player per
                // time the last nearby entity leaves, which is nothing.
                entity_grid.nearby(origin, radius, &mut visible_entities);
                let had_entities = sent_entities.insert(handle.id, !visible_entities.is_empty());
                if !visible_entities.is_empty() || had_entities == Some(true) {
                    handle.send(ServerMessage::Entities {
                        tick,
                        states: visible_entities.clone(),
                    });
                }
            }
            figures_sent = figures_now;

            // Breathing, then regeneration. Both every tick, because
            // both are continuous -- but `Vitals` only reports a change
            // once it adds up to something worth a packet, so this is
            // almost always free.
            //
            // Drowning is judged against the *server's* world at the
            // server's copy of the player's position, for the same
            // reason the swim check in the anti-cheat is: a client that
            // decided for itself whether its own head was under water
            // would be a client that never drowns.
            for handle in &handles {
                let (position, dead, downed, lying) = {
                    let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                    (
                        state.position,
                        state.vitals.is_dead(),
                        state.vitals.is_downed(),
                        // The yaw the sleeper was laid at, which is the way
                        // their head points: see `lying_place`.
                        state.sleeping_in.map(|_| state.yaw),
                    )
                };
                if !dead {
                    // **A body on the ground breathes at the ground.** The
                    // standing eye height here let a downed player lie in
                    // knee-deep water with the underwater view on their
                    // screen and never lose a breath, because the server
                    // was asking about a head a block above the one the
                    // client was drawing from. See `downed::CRAWL_EYE`.
                    let eye_height = if downed {
                        primitive_shared::downed::CRAWL_EYE
                    } else {
                        primitive_shared::geometry::EYE_HEIGHT
                    };
                    let eye = (
                        position.0,
                        position.1 + f64::from(eye_height),
                        position.2,
                    );
                    // How deep the cell at eye level actually is, not
                    // merely whether it holds water: a cell can hold an
                    // eighth of a puddle now that water flows, and the
                    // client draws -- and the collider reads -- exactly
                    // this line. See `fluid::covers_with_above`.
                    //
                    // **And the cell over it**, which is what makes the
                    // difference at depth. A full cell of water stops
                    // `SURFACE_DROP` short of its ceiling, so without
                    // the block above in hand the top twelve per cent of
                    // every submerged cell read as air: a player on the
                    // sea floor whose eyes landed in that band had their
                    // breath handed back every tick, and drowning deep
                    // under water was a matter of where you happened to
                    // be standing.
                    //
                    // **A sleeper's is the pillow's cell**, so the "went
                    // under" a mod is handed names the cell the breath was
                    // actually billed from (`geometry::lying_eye`) rather
                    // than a cell a block over the sleeper's face.
                    let head = match lying {
                        Some(yaw) => primitive_shared::geometry::lying_eye(
                            primitive_shared::geometry::narrow(position),
                            yaw,
                        ),
                        None => (eye.0 as f32, eye.1 as f32, eye.2 as f32),
                    };
                    let eye_cell = (
                        head.0.floor() as i32,
                        head.1.floor() as i32,
                        head.2.floor() as i32,
                    );
                    // The rule itself lives in `head_under_water` now,
                    // because `PlayersApi::is_submerged` asks the same
                    // question and two copies of the twelve per cent at
                    // the top of a full cell is exactly the sort of
                    // duplicate that took a player drowning on the sea
                    // floor to find the first time.
                    // **A sleeper breathes at the pillow**, which is not
                    // over their feet and not at a standing height: see
                    // `body::sleeper_head_under_water`. Asked at
                    // `EYE_HEIGHT`, a bedroom the river had got into took no
                    // breath at all -- the same bug the downed body had, one
                    // posture along.
                    let head_under = match lying {
                        Some(yaw) => primitive_shared::body::sleeper_head_under_water(
                            primitive_shared::geometry::narrow(position),
                            yaw,
                            |x, y, z| ctx.world.cached_block(x, y, z),
                        ),
                        None => head_under_water_at(&ctx, position, eye_height),
                    };
                    // ...and whether the water is past the waist, which is
                    // what everybody else draws them by. See
                    // `Posture::Swimming`.
                    //
                    // **...or the head is under it, for a body lying along
                    // the water whose waist is in the rock.** A swimmer lies
                    // down into the top of their own body (`physics::
                    // LYING_ALONG`), and through a flooded tunnel a block high
                    // their feet -- and the waist a standing body's middle is
                    // asked at -- are in the floor under it. Asked of the
                    // waist alone, a swimmer going through one was drawn to
                    // everybody else standing in the rock with their head in
                    // the water. Not for a sleeper, whose head is the pillow's.
                    let swimming = waist_in_water(&ctx, position) || (lying.is_none() && head_under);
                    handle.state.lock().unwrap_or_else(|e| e.into_inner()).swimming = swimming;
                    // The crossing, either way, for the mods. Recorded
                    // before anything else happens with it so that a
                    // player who drowns this tick still gets the
                    // "went under" they earned.
                    let before = was_submerged.insert(handle.id, head_under);
                    // A player nobody has looked at yet crossed nothing.
                    // Their first reading is where they are standing,
                    // not a change -- and somebody who joins already in
                    // a lake did not *enter* it. A mod that cares asks
                    // `PlayersApi::is_submerged` on `PlayerJoined`.
                    if before.is_some_and(|was| was != head_under) {
                        player_water_line(&ctx, handle.id, eye_cell, head_under);
                    }
                    // **Standing in a fire burns, and so does standing on
                    // one.** The feet's cell and the eye's, because a
                    // campfire is a quarter of a cell tall; and the cell
                    // under the feet, because a burning pit fills its
                    // cell and a player on it is in the air above the
                    // fire. See `survival::touches_fire`.
                    let in_fire = survival::touches_fire(primitive_shared::geometry::narrow(position), &[(eye.1 - position.1) as f32], |x, y, z| {
                        ctx.world.cached_block(x, y, z)
                    });
                    // **The torch burns down**, and it burns in seconds
                    // rather than in ticks: the counter is hundredths of
                    // a second (see `types::TORCH_LIFE`), so the same wad
                    // lasts the same forty-five seconds on a server
                    // ticking at twenty hertz and on one ticking at
                    // five. A torch measured in ticks would be a
                    // different item on every host.
                    //
                    // Only the torch actually in the hand. One in the
                    // pack is a torch nobody is holding to the dark, and
                    // burning it there would mean a player's spare
                    // torches went out while they walked.
                    {
                        let (slot, went_out) = {
                            let mut state =
                                handle.state.lock().unwrap_or_else(|e| e.into_inner());
                            let slot = state.selected_slot;
                            // Hundredths, so a twenty-hertz tick is
                            // exactly five of them and nothing has to be
                            // carried over -- see `types::TORCH_LIFE`.
                            let steps = (tick_duration.as_secs_f32() * 100.0) as u32;
                            let burn = state.inventory.burn_torch(slot, steps);
                            // **The rain puts a torch out**, under an open
                            // sky and never under a roof: `rained_on` is the
                            // rain reaching this player, not merely falling.
                            // A fibre wad drowns in a shower, a tarred one only
                            // now and then in a storm (`types::torch_rain_chance`).
                            // Rolled per tick on the clock and the player, so
                            // it is the same storm on any host.
                            let drowned = burn == primitive_shared::inventory::TorchBurn::Burning
                                && state.ambient.rained_on
                                && state.inventory.block_in(slot).is_some_and(|held| {
                                    let storm = ctx.sky.lock().unwrap_or_else(|e| e.into_inner()).weather()
                                        == primitive_shared::weather::Weather::Storm;
                                    let chance = primitive_shared::types::torch_rain_chance(held, storm)
                                        * tick_duration.as_secs_f32();
                                    let seed = ctx.clock.tick() ^ handle.id.wrapping_mul(0x9E37_79B9_7F4A_7C15);
                                    primitive_shared::injury::roll(seed) < chance
                                })
                                && state.inventory.put_out_torch(slot);
                            (slot, burn == primitive_shared::inventory::TorchBurn::WentOut || drowned)
                        };
                        if went_out {
                            held_slot_changed(
                                &ctx,
                                handle.id,
                                slot,
                                Some(primitive_shared::types::BLOCK_TORCH_SPENT),
                            );
                        }
                    }
                    // Read before the player's lock is taken: the wildfire's
                    // lock is never held under it.
                    let smoke = ctx.wildfire.lock().unwrap_or_else(|e| e.into_inner()).smoke_at(eye_cell);
                    let drowning = {
                        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                        let burned = state.vitals.burn(in_fire, tick_duration.as_secs_f32());
                        if !matches!(burned, survival::Outcome::Unchanged) {
                            drop(state);
                            report_vitals(&ctx, handle, burned);
                            state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                        }
                        // **The smoke of a fire in a closed room** is breathed
                        // where water is not. See `Vitals::breathe_smoke`.
                        if head_under {
                            state.vitals.breathe(true, tick_duration.as_secs_f32())
                        } else {
                            state.vitals.breathe_smoke(smoke, tick_duration.as_secs_f32())
                        }
                    };
                    // `report_vitals` already announces a death, closes
                    // the chest screen and fires the plugin hook.
                    if !matches!(drowning, survival::Outcome::Unchanged) {
                        report_vitals(&ctx, handle, drowning);
                    }
                    // The meter, when it has changed. A player who
                    // drowns with no warning on screen has been ambushed
                    // by a rule -- the fog says "under water", not "for
                    // how much longer".
                    //
                    // **On change, including the change back to full.**
                    // Sending only while the head was under meant the
                    // last thing a client ever heard was "nearly out of
                    // air", and it kept the bar on screen for the rest
                    // of the session -- through surfacing, through
                    // drowning, through respawning.
                    let breath = {
                        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                        let now = state.vitals.breath_fraction();
                        // A hundredth is under a pixel of the bar, and
                        // this runs twenty times a second per player.
                        if (now - state.breath_reported).abs() > 0.01 {
                            state.breath_reported = now;
                            Some(now)
                        } else {
                            None
                        }
                    };
                    if let Some(fraction) = breath {
                        handle.send(ServerMessage::Breath { fraction });
                    }
                    // ...and the smoke, on the same terms: a twentieth is
                    // under a shade of the fog, and the last reading is
                    // always nought once the room clears.
                    let smoke_news = {
                        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                        let moved = (smoke - state.smoke_reported).abs() > 0.05;
                        let cleared = smoke == 0.0 && state.smoke_reported != 0.0;
                        if moved || cleared {
                            state.smoke_reported = smoke;
                            Some(smoke)
                        } else {
                            None
                        }
                    };
                    if let Some(thickness) = smoke_news {
                        handle.send(ServerMessage::Smoke { thickness });
                    }
                    // The way back: a body emptied, broken or burnt comes
                    // off the map. See `forget_recovered_bags`.
                    forget_recovered_bags(&ctx, handle);
                    // ...and the way *there*: the circle round a player
                    // with a map on them fills in as they walk. See
                    // `walk_the_trail` for why it is asked every tick.
                    walk_the_trail(handle);
                }

                // --- warmth, and the water it costs ---
                //
                // Before hunger, because being cold is what makes a
                // player hungry (`body::shiver_hunger_multiplier`) and
                // being hot is what makes them thirsty
                // (`body::thirst_multiplier`) -- so the temperature has
                // to be this tick's before either bill is worked out.
                //
                // The *world* half of it is resampled on a slow interval
                // and held in between; the body keeps drifting toward
                // whatever the last sample said, every tick. See
                // `logic::climate` for why that is not a compromise.
                let (ambient, worn, wetness) = {
                    let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                    state.since_ambient += tick_duration.as_secs_f32();
                    let due = state.since_ambient >= climate::SAMPLE_INTERVAL_SECS;
                    let worn = state.equipment.worn();
                    if due {
                        let position = state.position;
                        // The lock on the player is dropped before the
                        // fire map is taken, and taken again after.
                        // Every other path in this file that touches
                        // both takes them in this order, and that is
                        // what keeps the lock order in this server a
                        // fact rather than a hope.
                        state.since_ambient = 0.0;
                        drop(state);
                        let weather =
                            ctx.sky.lock().unwrap_or_else(|e| e.into_inner()).weather();
                        // **The room, with the shelters' lock let go before
                        // the fires' is taken** and taken again after: the
                        // lock order stays the fact the note above says it
                        // is. See `logic::shelters` for why the room is
                        // cached and the warmth is the room's.
                        let days = ctx.clock.world_days();
                        let wind = primitive_shared::raft::wind(days, weather);
                        let feet_cell = (
                            position.0.floor() as i32,
                            position.1.floor() as i32,
                            position.2.floor() as i32,
                        );
                        let (room, afterglow) = {
                            let mut shelters = ctx.shelters.lock().unwrap_or_else(|e| e.into_inner());
                            let room = shelters.room_at(&ctx.world, feet_cell);
                            let afterglow = room.as_deref().map_or(0.0, |r| shelters.warmth(r, f64::from(days)));
                            (room, afterglow)
                        };
                        let (sampled, reading, hearth) = {
                            let fires = ctx.fires.lock().unwrap_or_else(|e| e.into_inner());
                            climate::Ambient::of_player(
                                &ctx.world,
                                &fires,
                                primitive_shared::geometry::narrow(position),
                                days,
                                weather,
                                room.as_deref().map(|room| climate::Indoors { room, wind, afterglow }),
                            )
                        };
                        if let Some(room) = &room {
                            ctx.shelters
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .warmed(room, wind, hearth, f64::from(days));
                        }
                        let mut state =
                            handle.state.lock().unwrap_or_else(|e| e.into_inner());
                        state.ambient = sampled;
                        if state.shelter_reported.is_none_or(|told| told.differs(&reading)) {
                            state.shelter_reported = Some(reading);
                            handle.send(ServerMessage::Shelter { reading });
                        }
                        let wetness = sampled.step_wetness_dressed(
                            state.vitals.wetness(),
                            climate::SAMPLE_INTERVAL_SECS,
                            worn.shed_rain,
                        );
                        // **The pack gets wet with the body** (`wet`): at
                        // once in a swim, once the coat is through in the
                        // rain, and dry again after a while by a fire or in
                        // the sun. Decided on the sample, where the rain and
                        // the water are already known, and sent only when a
                        // slot changed -- which is almost never.
                        let (weather, drying) = primitive_shared::wet::pack_weather(
                            sampled.swimming,
                            sampled.rained_on,
                            wetness,
                            sampled.near_fire,
                            sampled.sun_c > 0.0,
                            state.pack_drying,
                            climate::SAMPLE_INTERVAL_SECS,
                        );
                        state.pack_drying = drying;
                        // A clay seal in the pack is mud in the same soaking
                        // (`seal`), and the player is told: it is the one
                        // thing the river took that is not on the slot's face.
                        let clay_went = weather == primitive_shared::wet::PackWeather::Soak
                            && primitive_shared::seal::clay_sealed_in(&state.inventory);
                        if primitive_shared::wet::weather_inventory(&mut state.inventory, weather) {
                            if clay_went {
                                handle.send(ServerMessage::Notice {
                                    what: primitive_shared::notice::Notice::ClaySealSoftened,
                                });
                            }
                            state.inventory_dirty = true;
                            let slot = state.selected_slot;
                            let held = state.inventory.block_in(slot);
                            drop(state);
                            held_slot_changed(&ctx, handle.id, slot, held);
                            send_inventory(handle);
                            state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                        }
                        (sampled, worn, wetness)
                    } else {
                        (state.ambient, worn, state.vitals.wetness())
                    }
                };
                let exposure = {
                    let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                    state.vitals.warm(
                        ambient.exposure(),
                        worn.insulation,
                        worn.shade,
                        wetness,
                        tick_duration.as_secs_f32(),
                    )
                };
                if !matches!(exposure, survival::Outcome::Unchanged) {
                    report_vitals(&ctx, handle, exposure);
                }

                // Hunger, before regeneration and not after: an empty
                // stomach is what *stops* a wound closing, and the two
                // running the other way round would heal a starving
                // player for one tick out of every one.
                //
                // What the player was doing is read off two things the
                // server already knows -- how far they moved since the
                // last tick, and whether they finished a block edit
                // recently. Neither is something a client asserts, which
                // is the whole point: a "I am not sprinting" flag is a
                // flag a cheat client never sets.
                let starving = {
                    let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                    let moved = billed_position
                        .get(&handle.id)
                        .map(|&(x, _, z)| {
                            let (dx, dz) = (state.position.0 - f64::from(x), state.position.2 - f64::from(z));
                            (dx * dx + dz * dz).sqrt()
                        })
                        .unwrap_or(0.0);
                    let rose = billed_position
                        .get(&handle.id)
                        .is_some_and(|&(_, y, _)| state.position.1 > f64::from(y + 0.05));
                    let was_grounded = billed_grounded
                        .insert(handle.id, state.on_ground)
                        .unwrap_or(true);
                    if was_grounded && !state.on_ground && rose {
                        state.vitals.jumped();
                    }
                    billed_position.insert(handle.id, primitive_shared::geometry::narrow(state.position));
                    let effort = survival::Effort {
                        // Faster than a walk can only be a sprint. The
                        // threshold sits between the two rather than at
                        // the sprint speed itself, so a player shoved
                        // downhill by their own momentum is not billed
                        // for running.
                        sprinting: moved / f64::from(tick_duration.as_secs_f32()) > f64::from(SPRINT_THRESHOLD),
                        mining: state.last_edit.is_some_and(|at| {
                            at.elapsed() < std::time::Duration::from_secs(1)
                        })
                            // **Rowing is work**, billed as the work a pick
                            // is: the oars' pace costs food, and the sail's
                            // does not -- which is half of why a sail is
                            // worth four leathers. Read off the server's own
                            // oars, not anything the rower claims about them.
                            || rafted.pulling.contains(&handle.id),
                        // **Swimming is work, and the server decides
                        // whether it is happening.** Read off the
                        // server's own copy of the world at the
                        // server's own copy of the position -- the same
                        // question the breath clock asks a few lines
                        // down -- because a client that said "I am not
                        // swimming" would otherwise cross an ocean for
                        // nothing. See `survival::Effort::swimming`.
                        swimming: head_under_water(&ctx, state.position),
                    };
                    // The stages of an empty stomach and skin are counted
                    // in the world's days (`food::STARVATION_GRACE_DAYS`,
                    // `body::Thirst`), so the body is told how long one is.
                    state.vitals.set_day_length(ctx.clock.day_length_seconds());
                    state.vitals.digest(effort, tick_duration.as_secs_f32())
                };
                if !matches!(starving, survival::Outcome::Unchanged) {
                    report_vitals(&ctx, handle, starving);
                }
                let food_changed = {
                    let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                    state.vitals.needs_food_report()
                };
                if food_changed {
                    send_nourishment(handle);
                }

                // --- thirst ---
                //
                // The same `Effort` hunger was just billed against, in
                // the vocabulary `body` uses. Two names for one fact
                // rather than two measurements: the tick loop worked out
                // what this player was doing once, above, and neither
                // meter gets to disagree with the other about it.
                let parched = {
                    let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                    let moved = billed_position
                        .get(&handle.id)
                        .map(|&(x, _, z)| {
                            let (dx, dz) = (state.position.0 - f64::from(x), state.position.2 - f64::from(z));
                            (dx * dx + dz * dz).sqrt()
                        })
                        .unwrap_or(0.0)
                        / f64::from(tick_duration.as_secs_f32());
                    let exertion = primitive_shared::body::Exertion {
                        moving: moved > 0.6,
                        sprinting: moved > f64::from(SPRINT_THRESHOLD),
                        working: state.last_edit.is_some_and(|at| {
                            at.elapsed() < std::time::Duration::from_secs(1)
                        }),
                    };
                    state
                        .vitals
                        .drink_down(exertion, tick_duration.as_secs_f32())
                };
                if !matches!(parched, survival::Outcome::Unchanged) {
                    report_vitals(&ctx, handle, parched);
                }

                // **Tiredness, and the three ways it moves.** Asleep
                // it drains fast and the player is pinned; sitting on
                // a stool it trickles off while they stay there; and
                // otherwise it fills, slowly, all day. One place, so
                // the three can never disagree about which is
                // happening. See `body::WAKING_SECONDS`.
                let (tired, get_up) = {
                    let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                    let dt = tick_duration.as_secs_f32();
                    // A sleeper whose bed has gone -- broken, burnt,
                    // dug out from under them -- is a player lying in a
                    // hole. They wake, which is also what stops
                    // `sleeping_in` outliving the block it names.
                    let bed_gone = state.sleeping_in.is_some_and(|at| {
                        ctx.world
                            .cached_block(at.0, at.1, at.2)
                            .and_then(primitive_shared::body::Rest::of)
                            .is_none()
                    });
                    // ...and so does one that something is *hitting*
                    // (`survival::Harm::Blow`). Not one the cold or a bad
                    // swallow is working on: those used to wake a sleeper on
                    // every tick of themselves, so a player who got into bed
                    // the tick before the exposure clock next fired was
                    // thrown straight back out of it with no wolf in sight.
                    // The bed refuses a freezing body at the door instead
                    // (`lie_down`), which is a refusal a player can act on.
                    let hurt = state.vitals.last_blow_elapsed() < 1.0;
                    let woken = state.sleeping_in.is_some() && (bed_gone || hurt);
                    // A player who walked off their stool, or whose stool
                    // was broken under them, is not sitting on it any
                    // more. The distance is a stride's worth rather than
                    // the block and a quarter it used to be: the server
                    // puts a sitter exactly on the seat, so any real step
                    // is getting up, and the old allowance kept a player
                    // resting while they worked at the bench beside it.
                    // What is under them, read once: whether it is still a
                    // seat decides whether they are still sitting, and
                    // which seat decides how fast they rest.
                    let seat_block = state
                        .sitting_on
                        .and_then(|seat| ctx.world.cached_block(seat.0, seat.1, seat.2));
                    let risen = state.sitting_on.is_some_and(|seat| {
                        let (dx, dy, dz) = (
                            state.position.0 - f64::from(seat.0 as f32 + 0.5),
                            state.position.1 - f64::from(seat.1 as f32),
                            state.position.2 - f64::from(seat.2 as f32 + 0.5),
                        );
                        // Any seat, not the stool by name: a chair checked
                        // against `BLOCK_STOOL` here stood its sitter up on
                        // the first tick, as if it had been broken.
                        let gone = !seat_block.is_some_and(primitive_shared::types::is_seat);
                        gone || dx * dx + dz * dz > 0.6 * 0.6 || dy.abs() > 1.0
                    });
                    let sleeping = state.sleeping_in.filter(|_| !woken);
                    let sitting = state.sitting_on.is_some() && !risen;
                    // Both are stood up below, once the lock is let go:
                    // `stand_up` has to look at the world to find a place.
                    let get_up = woken || risen;
                    let outcome = if let Some(rest) = sleeping.and_then(|at| {
                        ctx.world
                            .cached_block(at.0, at.1, at.2)
                            .and_then(primitive_shared::body::Rest::of)
                    }) {
                        let floor = 1.0 - rest.recovery();
                        state.vitals.rest(
                            dt,
                            primitive_shared::body::SLEEP_RECOVERY_PER_SECOND,
                            floor,
                        )
                    } else if sitting {
                        // The seat decides the rate: a chair rests half
                        // again as fast as a stool (`body::sitting_recovery`).
                        state.vitals.rest(
                            dt,
                            primitive_shared::body::sitting_recovery(seat_block.unwrap_or(0)),
                            0.0,
                        )
                    } else {
                        state.vitals.tire(dt)
                    };
                    (outcome, get_up)
                };
                if get_up {
                    stand_up(&ctx, handle, None);
                }
                // **Not reported here.** Tiredness is a gauge, and it
                // rides with the other two on `send_body` below -- see
                // `Vitals::needs_body_report`, which explains what
                // sending it as a health event cost. What this arm is
                // for is the *deaths*: `rest` and `tire` cannot kill
                // anybody, so an outcome that is not `Unchanged` is
                // simply a number that moved.
                let _ = tired;

                // **Wounds bleed and mend here**, six times as fast in a
                // bed -- which is what makes sleep the second half of the
                // answer to a cut or a break. Beside the tiredness because
                // both ask the same question of the same tick: is this
                // player lying down?
                //
                // **The outcome goes to `report_vitals`.** Bleeding can
                // kill, and a `Died` dropped here is a player at zero
                // walking about -- the shape of the bug that once made a
                // starving sleeper immortal. A `Changed` is only worth a
                // packet when the bar has visibly moved, on the rule
                // `needs_report` keeps for everything else: a cut bleeds a
                // crumb every tick.
                //
                // It used to say "your leg has mended" in the chat. The
                // client says it now, in the player's language, off the
                // `Injuries` it is sent.
                {
                    let (outcome, bar_moved, drip) = {
                        let mut state =
                            handle.state.lock().unwrap_or_else(|e| e.into_inner());
                        let asleep = state.sleeping_in.is_some();
                        let outcome = state.vitals.mend(tick_duration.as_secs_f32(), asleep);
                        // ...and what an open cut sheds, a drop at a time,
                        // from the hip rather than the chest: a drip runs
                        // down before it falls. See `Vitals::drips`.
                        let drops = state.vitals.drips(tick_duration.as_secs_f32());
                        let (x, y, z) = state.position;
                        // ...from the hip of a body on its feet, and from the
                        // body itself when it is on the ground (`chest_of`).
                        let hip = if lying_down(&state) { f64::from(LYING_CHEST) } else { 0.9 };
                        let drip = (drops > 0).then_some(((x, y + hip, z), drops));
                        (outcome, state.vitals.needs_report(), drip)
                    };
                    if let Some((at, drops)) = drip {
                        broadcast_blood(&ctx, at, drops);
                    }
                    match outcome {
                        survival::Outcome::Died { .. } => report_vitals(&ctx, handle, outcome),
                        survival::Outcome::Changed if bar_moved => {
                            report_vitals(&ctx, handle, outcome)
                        }
                        _ => {}
                    }
                    send_injuries(handle);
                }

                // **A downed body's clock**, after everything this tick that
                // could have saved it -- the fire's warmth, the breath, the
                // bandage the connection task put on a moment ago -- and
                // before the next tick can take any more from it. Raised is
                // a `Changed` (the bar has three points on it again) and the
                // clock running out is a `Died`, down the one reporting path
                // every death takes. See `primitive_shared::downed`.
                step_downed_body(&ctx, handle, tick_duration.as_secs_f32());

                // Whatever the block above decided, the client is told
                // if it changed -- including the two involuntary
                // wakings, which are the cases where a silent server
                // would leave a player's controls dead.
                send_asleep(handle);

                // ...and what bad water is still taking. Beside the
                // thirst because it *is* the thirst's other half: what
                // a player drank decides both how full they are and
                // how ill. See `Vitals::sicken`.
                //
                // **Told when the bar has visibly moved**, on the rule the
                // bleeding above keeps. It was a `Health` message every tick
                // of an illness -- twenty a second for the three quarters of
                // a minute a raw fish lasts -- and the client drew each one
                // as a blow: a burst of blood at the chest, a kick of the
                // camera and the hurt sound. That was the fountain a player
                // saw after eating a fish. The blood belongs to blows and
                // cuts now (`ServerMessage::Blood`), and a crumb of health
                // nobody can see is not worth a packet until it is a
                // twentieth of a point.
                let (ill, bar_moved) = {
                    let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                    let ill = state.vitals.sicken(tick_duration.as_secs_f32());
                    (ill, state.vitals.needs_report())
                };
                match ill {
                    survival::Outcome::Died { .. } => report_vitals(&ctx, handle, ill),
                    survival::Outcome::Changed if bar_moved => report_vitals(&ctx, handle, ill),
                    _ => {}
                }

                // --- comfort ---
                //
                // **After everything it reads and before the healing it
                // scales**: the temperature, the tiredness, the wetness and
                // the wounds are this tick's by here, and `regenerate` below
                // is the one place the value is spent on the server. See
                // `primitive_shared::comfort`.
                //
                // The place is looked at every `SURVEY_SECONDS`, off the
                // world with the player's lock let go (the flood fill reads
                // up to a few thousand cells); the body settles every tick.
                {
                    let dt = tick_duration.as_secs_f32();
                    let survey_at = {
                        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                        state.since_survey += dt;
                        let due = state.since_survey >= primitive_shared::comfort::SURVEY_SECONDS
                            && !state.vitals.is_dead();
                        if due {
                            state.since_survey = 0.0;
                        }
                        due.then_some(state.position)
                    };
                    if let Some(position) = survey_at {
                        let feet = (
                            position.0.floor() as i32,
                            position.1.floor() as i32,
                            position.2.floor() as i32,
                        );
                        let place = primitive_shared::comfort::survey(
                            |x, y, z| ctx.world.cached_block(x, y, z),
                            feet,
                        );
                        let due = {
                            let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                            state.surroundings = place;
                            // Not in a bed, on a seat or in the air: a body
                            // lying down or mid-jump waits until it is
                            // standing somewhere.
                            state.vitals.goes_now(place.enclosure)
                                && state.on_ground
                                && state.sleeping_in.is_none()
                                && state.sitting_on.is_none()
                        };
                        if due {
                            leave_dung(&ctx, handle, feet);
                        }
                    }
                    let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                    let place = state.surroundings;
                    let asleep = state.sleeping_in.is_some();
                    // The smoke as last reported rather than read again: it
                    // is within a twentieth of the real thickness, and taking
                    // the wildfire's lock a second time a tick for a number
                    // that settles over twenty seconds buys nothing.
                    let smoke = state.smoke_reported;
                    let (in_water, rained_on) =
                        (state.ambient.in_water, state.ambient.getting_wet && !state.ambient.in_water);
                    state.vitals.settle_comfort(place, asleep, smoke, in_water, rained_on, dt);
                }

                // ...and the two gauges, when either has moved far
                // enough to be worth a packet. See
                // `Vitals::needs_body_report`.
                //
                // ...and the stamina multiplier comfort is worth, past a
                // twentieth: finer than that is a bar filling a hair faster,
                // which nobody sees.
                let body_changed = {
                    let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                    state.vitals.needs_body_report(state.body_reported)
                        || (state.vitals.recovery() - state.recovery_reported).abs() > 0.05
                };
                if body_changed {
                    send_body(handle);
                }

                // The worn set, if a blow or a save changed it since the
                // last tick. Almost always free: `send_equipment`
                // returns immediately unless the dirty flag is set.
                send_equipment(handle);

                let (outcome, regained) = {
                    let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                    let before = state.vitals.health();
                    let outcome = state.vitals.regenerate(tick_duration.as_secs_f32());
                    (outcome, state.vitals.health() - before)
                };
                // The mods hear about every heal, this one included --
                // see `heal_player`, which is the other half. Outside
                // the guard block, because nothing may call into a mod
                // with a lock held.
                if regained > 0.0 {
                    player_healed(&ctx, handle.id, regained);
                }
                let needs_report = {
                    let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                    state.vitals.needs_report()
                };
                if matches!(outcome, survival::Outcome::Changed) && needs_report {
                    report_vitals(&ctx, handle, outcome);
                }
            }

            // Both of these say the same thing to everyone, so both are
            // serialised once and fanned out as shared bytes rather
            // than bincoded again in every writer task.
            //
            // **Silence on a hand-paced server is counted in its ticks**
            // (`heard_at_tick`). The ping goes out every `keepalive_every`
            // ticks and the silence was measured by the wall
            // (`PlayerHandle::idle_for`), which is one clock on a server
            // that ticks by the wall and two on one whose ticks are asked
            // for by a scenario's frames. A scenario's player standing still
            // says nothing between two pings (an unchanged transform is not
            // sent), so on a machine slow enough that a hundred ticks of
            // frames took more than `client_timeout_secs` of wall, the next
            // ping found them silent for thirty to fifty seconds and threw
            // them out. Nobody was online after that, so every animal was
            // forgotten (`Animals::forget_the_distant`), and the scenario's
            // client, which never hears it was kicked, went on looking at
            // where they had last been: `a_hunter_follows_a_deers_prints_...`
            // red in one run in six with four copies of it running at once,
            // as a deer that "stopped ten blocks off, in plain sight" -- and
            // thrown out in three runs of four, the rest of them after the
            // deer had already been found, which nothing noticed. In
            // ticks, the patience is what the docs above always said it was
            // -- the server's own running time -- and a client that stopped
            // asking for ticks and answering pings is still timed out by
            // the next client's frames.
            //
            // Rejected: the scenario sending its transform by the wall
            // whether or not it moved. It would keep this one harness alive
            // and leave the server measuring a hand-paced world's silence
            // by a clock that world does not run on; and the game's client
            // does not do it, which is what a scenario is meant to be.
            if ctx.pacer.is_some() {
                heard_at_tick.retain(|id, _| handles.iter().any(|h| h.id == *id));
                for handle in &handles {
                    let last = handle.last_heard();
                    let heard = heard_at_tick.entry(handle.id).or_insert((last, tick));
                    if heard.0 != last {
                        *heard = (last, tick);
                    }
                }
            }
            if tick.is_multiple_of(keepalive_every) {
                let ping = players::frame(&ServerMessage::Ping { nonce: tick });
                // The clock every `Pong` is measured against: a player's
                // ping, which a panel shows beside their name.
                ctx.admin.pinged(tick);
                for handle in &handles {
                    let silent = match heard_at_tick.get(&handle.id) {
                        Some(&(_, at)) => tick_duration.saturating_mul(u32::try_from(tick - at).unwrap_or(u32::MAX)),
                        None => handle.idle_for(),
                    };
                    if silent > client_timeout {
                        handle.request_kick(DisconnectReason::Timeout);
                    } else if let Some(ping) = &ping {
                        handle.send_raw(Arc::clone(ping));
                    }
                }
            }

            if tick.is_multiple_of(time_sync_every) {
                if let Some(sync) = players::frame(&ctx.clock.sync()) {
                    for handle in &handles {
                        handle.send_raw(Arc::clone(&sync));
                    }
                }
            }
        }

        let busy = started.elapsed();
        ctx.metrics
            .tick_busy_micros
            .fetch_add(busy.as_micros() as u64, Ordering::Relaxed);
        if busy > tick_duration {
            ctx.metrics.tick_overruns.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// What a whole tick costs, measured by running the real loop.
///
/// **The real `tick_loop`, not a list of the steps it calls.** Every step has
/// a benchmark of its own (`herd_of_a_hundred_and_twenty_animals_*`, the
/// water's reference spill), and none of them can say what the loop costs
/// with all of them in it plus the snapshots, the vitals and the locks
/// between -- which is the number a player feels as a server that keeps up or
/// does not. So this builds a context, puts one player and a full field of
/// animals on real terrain, lets the loop run for a few seconds at its own
/// rate, and reads `tick_busy_micros` back: the same counter `/stats` prints.
#[cfg(test)]
mod tick_cost {
    use super::*;
    use primitive_shared::animals::{Species, MAX_ANIMALS};

    /// ```text
    /// cargo test -p primitive_server --release --lib what_a_tick_costs -- --ignored --nocapture
    /// ```
    #[test]
    #[ignore = "a measurement, not an assertion"]
    fn what_a_tick_costs() {
        for (label, animals) in [("nobody but the player", 0usize), ("a full field", MAX_ANIMALS)] {
            let ctx = test_context(ServerSettings::default(), RunOptions::embedded());
            let (sx, _, sz) = ctx.world.spawn_point();
            let centre = ChunkPos::from_global(sx.floor() as i32, sz.floor() as i32).0;
            for dz in -3..=3 {
                for dx in -3..=3 {
                    let pos = ChunkPos::new(centre.x + dx, centre.z + dz);
                    ctx.world.insert(ctx.world.generate(pos));
                }
            }
            let ground = |x: i32, z: i32| -> f32 {
                (1..primitive_shared::types::CHUNK_SIZE_Y as i32)
                    .rev()
                    .find(|&y| ctx.world.cached_block(x, y, z).is_some_and(primitive_shared::types::is_collidable))
                    .map_or(80.0, |y| y as f32 + 1.0)
            };
            let feet = (sx, ground(sx.floor() as i32, sz.floor() as i32), sz);
            let (tx, rx) = tokio::sync::mpsc::channel(4096);
            let (chunk_tx, chunk_rx) = tokio::sync::mpsc::channel(8);
            // Kept alive, as `drinking_tests` does: a closed queue counts
            // every send as dropped, which is not the tick being measured.
            std::mem::forget((rx, chunk_rx));
            let handle = Arc::new(players::PlayerHandle::new(
                1,
                "measured".to_string(),
                "127.0.0.1:1".parse().unwrap(),
                tx,
                chunk_tx,
                10_000,
                primitive_shared::geometry::wide(feet),
                crate::logic::anticheat::AntiCheat::new(crate::settings::AntiCheatSettings::default(), 8, primitive_shared::geometry::wide(feet)),
            ));
            assert!(ctx.registry.insert_unique(handle));
            {
                let mut herd = ctx.animals.lock().unwrap();
                for i in 0..animals {
                    let species = Species::ALL[i % Species::ALL.len()];
                    let (x, z) = (sx.floor() as i32 + (i % 8) as i32 * 4 - 16, sz.floor() as i32 + (i / 8) as i32 * 4 - 16);
                    herd.spawn(species, (x as f32 + 0.5, ground(x, z) + 0.1, z as f32 + 0.5));
                }
            }
            let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("a runtime");
            let (ticks, busy) = runtime.block_on(async {
                let looping = tokio::spawn(tick_loop(Arc::clone(&ctx)));
                tokio::time::sleep(Duration::from_secs(4)).await;
                ctx.request_shutdown();
                let _ = looping.await;
                (
                    ctx.metrics.ticks.load(Ordering::Relaxed),
                    ctx.metrics.tick_busy_micros.load(Ordering::Relaxed),
                )
            });
            println!(
                "[tick] {label}: {:.3} ms busy a tick over {ticks} ticks, {} animals alive at the end",
                busy as f64 / ticks.max(1) as f64 / 1000.0,
                ctx.animals.lock().unwrap().len()
            );
        }
    }
}

async fn autosave_loop(ctx: Arc<Context>, dir: PathBuf) {
    let mut ticker = tokio::time::interval(Duration::from_secs_f32(
        ctx.settings.autosave_interval_secs.max(5.0),
    ));
    ticker.tick().await; // the first tick fires immediately; skip it
    loop {
        tokio::select! {
            _ = ticker.tick() => {}
            _ = ctx.shutdown_requested() => break,
        }
        // **Every store, from the one list** (`stores::STORES`) -- the same
        // walk `/save` and a clean stop take, so there is no store the
        // autosave writes and they do not, or the other way about. That is
        // how the pits, the herd and the rafts were each lost to one of the
        // three in turn.
        //
        // On a blocking worker: writing files from an async task parks a
        // runtime thread that is also driving player sockets and the tick
        // loop -- which in singleplayer is the same process as the game, so
        // it shows up as the world stuttering every autosave.
        let saved = {
            let ctx = Arc::clone(&ctx);
            let dir = dir.clone();
            tokio::task::spawn_blocking(move || stores::save_stores(&ctx, &dir, stores::Occasion::Autosave)).await
        };
        let Ok(saved) = saved else {
            say!(err ctx.admin.log, "[world] autosave task failed");
            continue;
        };
        for (store, written) in &saved.0 {
            match (store.file, written) {
                ("edits.bin", Ok(Some(n))) => say!(ctx.admin.log, "[world] autosaved {n} block edit(s)"),
                (_, Ok(Some(n))) if ctx.options.logging && *n > 0 => say!(ctx.admin.log, "[world] saved {n} {}", store.records),
                _ => {}
            }
        }
    }
}

/// **The prints of one tick**: every walking body's feet counted, the prints
/// they leave stamped, and -- once a fifth of a second -- the new ones sent to
/// the players who hold their chunks, one message each. See `logic::tracks`.
///
/// Who walks: a player on their feet on the ground -- not flying, swimming,
/// riding, rowing, sitting, asleep, down or dead -- in whatever their feet
/// are wearing; and every living animal on the ground, by its species and
/// how grown it is (`tracks::Gait::of`, which says no for a fish and for
/// every snake).
fn step_tracks(ctx: &Arc<Context>, handles: &[Arc<players::PlayerHandle>], dt: f32) {
    use logic::tracks::Mover;
    use primitive_shared::tracks::Gait;
    let weather = ctx.sky.lock().unwrap_or_else(|e| e.into_inner()).weather();
    let wrap = ctx.world.wrap();
    let animals = ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).walkers();
    struct Person {
        id: PlayerId,
        feet: (f64, f64, f64),
        walking: bool,
        gait: Gait,
    }
    let people: Vec<Person> = handles
        .iter()
        .map(|handle| {
            let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            let shod = state.equipment.in_slot(primitive_shared::equipment::Slot::Feet).is_some();
            let walking = state.on_ground
                && !state.flying
                && !state.swimming
                && state.riding.is_none()
                && state.aboard.is_none()
                && state.rowing.is_none()
                && state.sitting_on.is_none()
                && state.sleeping_in.is_none()
                && !state.vitals.is_dead()
                && !state.vitals.is_downed();
            Person { id: handle.id, feet: state.position, walking, gait: Gait::person(shod, state.equipment.snowshoes()) }
        })
        .collect();
    let block_at = |x: i32, y: i32, z: i32| ctx.world.cached_block(x, y, z);
    let mut tracks = ctx.tracks.lock().unwrap_or_else(|e| e.into_inner());
    tracks.wear(dt, weather);
    // On their feet, so the trail is laid round where they stand and not
    // round the spawn they are falling onto.
    if let Some(first) = people.first().filter(|p| p.walking) {
        tracks.lay_bench_trail(first.feet, wrap, block_at);
    }
    for person in &people {
        tracks.walk(Mover::Player(person.id), person.feet, dt, person.walking, Some(person.gait), wrap, block_at);
    }
    for animal in &animals {
        let gait = Gait::of(animal.species, animal.growth);
        tracks.walk(Mover::Animal(animal.id), animal.feet, dt, animal.on_ground, gait, wrap, block_at);
    }
    tracks.forget(|who| match who {
        Mover::Player(id) => people.iter().any(|p| p.id == *id),
        Mover::Animal(id) => animals.iter().any(|a| a.id == *id),
    });
    if !tracks.flush_due(dt) {
        return;
    }
    let batch = tracks.take_fresh();
    drop(tracks);
    // **Each player's share in one message**: the prints of every chunk it
    // holds, gathered across chunks before anything is sent.
    let mut shares: std::collections::HashMap<PlayerId, (Arc<players::PlayerHandle>, Vec<primitive_shared::tracks::Print>)> =
        std::collections::HashMap::new();
    for (pos, prints) in batch {
        for handle in ctx.registry.subscribers(pos) {
            shares.entry(handle.id).or_insert_with(|| (Arc::clone(&handle), Vec::new())).1.extend_from_slice(&prints);
        }
    }
    for (_, (handle, prints)) in shares {
        handle.send(ServerMessage::Tracks(prints));
    }
}

/// What each mod saved, in one file beside the world's.
///
/// **Opaque bytes, keyed by mod name.** The host has no idea what is in
/// them and no business having one: a mod knows what its own state is,
/// and a key/value store here would be the server inventing a schema for
/// data it cannot read. What the server owns is the filing.
///
/// Its own file on the same terms the chests and the racks have theirs:
/// a world saved before mods existed has none, which reads as "no mod
/// has saved anything", and nothing has to be migrated.
#[cfg(feature = "mods")]
const MOD_SAVE_VERSION: u32 = 1;

#[cfg(feature = "mods")]
#[derive(serde::Serialize, serde::Deserialize)]
struct ModSaveFile {
    version: u32,
    blobs: Vec<(String, Vec<u8>)>,
}

/// Reads `mods.bin` back.
///
/// A missing file is not an error, and neither is one this build cannot
/// read: a mod's blob is that mod's business, and refusing to start a
/// world because one of them wrote something odd would be the server
/// taking a hostage. The mod is told it has no saved state, which is a
/// case every mod already has to handle -- it is what a fresh world
/// looks like.
#[cfg(feature = "mods")]
fn load_mod_blobs(dir: &std::path::Path) -> std::io::Result<Vec<(String, Vec<u8>)>> {
    let path = dir.join("mods.bin");
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let version: u32 = match bincode::deserialize(&bytes) {
        Ok(v) => v,
        Err(_) => return Ok(Vec::new()),
    };
    if version != MOD_SAVE_VERSION {
        return Ok(Vec::new());
    }
    match bincode::deserialize::<ModSaveFile>(&bytes) {
        Ok(save) => Ok(save.blobs),
        Err(_) => Ok(Vec::new()),
    }
}

/// Where the world's own hour is kept.
///
/// **One number, written as text.** Everything else beside a world is a
/// binary file because everything else is thousands of records; this is
/// a single fraction of a day, and a fraction of a day is a thing an
/// operator wants to be able to read and change with an editor -- "the
/// server is stuck at night" is a support question, and `0.5` typed
/// into a file is the answer to it.
fn clock_path(dir: &std::path::Path) -> std::path::PathBuf {
    dir.join("clock.txt")
}

/// The hour a saved world was left at, if it kept one.
///
/// `None` for a world saved before this existed, which is every world
/// there was until now: that reads as "no opinion", and the caller
/// falls back to the setting a new world starts at. An unreadable or
/// nonsensical file reads the same way rather than refusing to open the
/// world -- a corrupted clock is not worth a save nobody can get into.
/// The clock file holds the world's age in days, hour in the fraction
/// -- unwrapped, so the seasons survive a restart. A file written before
/// the calendar existed holds a bare hour, which reads as day zero.
/// **The test world's animals**: the paddock's broken horses and one of
/// every land animal in the menagerie (`showcase::paddock_horses`,
/// `showcase::menagerie`), put down kept and parked (`Animals::park_kept`).
/// Answers how many were put down.
///
/// **Per species, and only for a species nobody keeps.** The chests' rule
/// is "only when the store is empty", and for animals that rule is wrong in
/// both directions: a herd file holding one sheep a player tamed would have
/// stopped the horses ever arriving, and a menagerie restocked on every
/// start would breed a second wolf into its pit each time the world opened.
/// So the paddock is filled when there is no kept horse anywhere, and a pit
/// when there is no kept animal of its kind: a player who rode every horse
/// off and lost them gets a paddock again, and one who kept them has theirs.
///
/// **Tame, all of them, and that is a bookkeeping word for most.** Taming
/// files an animal under the kept ceiling (`MAX_KEPT`) rather than the
/// meadow's (`MAX_ANIMALS`), so twenty-seven pits do not use up the wild
/// animals a player meets on the walk out; and it is what parks a kept
/// animal rather than forgetting it when nobody is near. What a wolf *does*
/// is unchanged -- only the horse, the sheep and the boar have a mind for
/// people as keepers (`tend_thought`) -- so a "tame" wolf in its pit is a
/// wolf, and the pit is what holds it. Unfed, each goes wild again over a
/// few days, as any kept animal does; the next start puts its kind back.
fn stock_the_test_world_animals(herd: &mut animals::Animals, today: f32) -> usize {
    use primitive_shared::animals::Species;
    use primitive_shared::husbandry::Keeping;
    let kept_at = |at: (f32, f32, f32)| Keeping {
        trust: 1.0,
        tame: true,
        home: Some(at),
        hunger: 0.0,
        well_fed: primitive_shared::husbandry::WELL_FED_DAYS,
        ..Keeping::wild()
    };
    let mut stocked = 0;
    if herd.kept_of(Species::Horse) == 0 {
        for horse in primitive_shared::showcase::paddock_horses() {
            let gear = primitive_shared::horse::Gear {
                saddle: horse.saddled,
                bags: horse.bags.then(primitive_shared::inventory::Inventory::new),
                rides: 0,
            };
            herd.park_kept(Species::Horse, horse.at, horse.yaw, kept_at(horse.at), Some(gear), today);
            stocked += 1;
        }
    }
    for (species, at) in primitive_shared::showcase::menagerie() {
        if herd.kept_of(species) > 0 {
            continue;
        }
        let id = herd.park_kept(species, at, 0.0, kept_at(at), None, today);
        if species == Species::Ostrich {
            herd.give_nest(id, primitive_shared::showcase::ostrich_nest(), true);
        }
        stocked += 1;
    }
    stocked
}

/// What [`Context::snow_held`] holds when the snow is the weather's.
pub const SNOW_NOT_HELD: u8 = u8::MAX;

/// The bit of [`Context::snow_held`] that says the depth is to be snowed
/// up to over a minute or two rather than laid at once
/// (`Snowfall::grow_to_depth`): what `PRIMITIVE_SNOW_LAYERS` asks for, and a
/// scenario's `hold_snow_depth` does not.
pub const SNOW_GROWS: u8 = 0x40;

/// **Holds the sky snowing for `PRIMITIVE_SNOW_LAYERS`, or hands it back**:
/// what `/weather rain` and `/weather auto` do, told to the fires, the pits,
/// the mods and every client the same way. Rain and not a storm: a storm is
/// the wind and the lightning as well, and the photograph is of snow.
fn hook_sky(ctx: &Arc<Context>, snowing: bool) {
    use primitive_shared::weather::Weather;
    let (weather, changed) = {
        let mut sky = ctx.sky.lock().unwrap_or_else(|e| e.into_inner());
        if snowing {
            (Weather::Rain, sky.set(Weather::Rain))
        } else {
            let before = sky.weather();
            sky.release();
            (sky.weather(), sky.weather() != before)
        }
    };
    say!(ctx.admin.log, 
        "[snow] {}",
        if snowing { "a snowfall over the players while the held snow grows" } else { "the held snow has grown; the sky is the weather's again" }
    );
    if changed {
        ctx.fires.lock().unwrap_or_else(|e| e.into_inner()).set_weather(weather);
        ctx.pits.lock().unwrap_or_else(|e| e.into_inner()).set_weather(weather);
        weather_changed(ctx, weather);
        ctx.registry.broadcast(ServerMessage::WeatherSync { weather });
    }
}

/// **`PRIMITIVE_SNOW_LAYERS=<0..8>`**, read: the depth of fallen snow held
/// round the players (`logic::snowfall`'s module note), or
/// [`SNOW_NOT_HELD`] when it is unset or says nothing a depth can be.
/// Printed when used, as every hook that changes the world is: a world
/// photographed with it keeps the snow it laid when it saves.
fn snow_layers_from(raw: Option<&str>) -> u8 {
    let Some(raw) = raw else {
        return SNOW_NOT_HELD;
    };
    match raw.trim().parse::<u8>() {
        Ok(0) => {
            println!("[snow] PRIMITIVE_SNOW_LAYERS=0: the fallen snow round the players is cleared and kept off");
            0
        }
        Ok(eighths) if eighths <= primitive_shared::dig::SNOW_LAYERS => {
            println!(
                "[snow] PRIMITIVE_SNOW_LAYERS={eighths}: it snows round the players until the snow is {eighths} eighths deep, about {:.0} s, and is held there",
                crate::logic::snowfall::Snowfall::grown_after(eighths)
            );
            eighths | SNOW_GROWS
        }
        _ => {
            eprintln!("[snow] PRIMITIVE_SNOW_LAYERS={raw} is not a depth in eighths (0..8); ignored");
            SNOW_NOT_HELD
        }
    }
}

/// **`PRIMITIVE_SEASON_DAY=<day of the year>` opens a world on that day**:
/// `0..40`, the year's own days (`season`: spring 0..10, summer 10..20,
/// autumn 20..30, winter 30..40), the hour kept.
///
/// For the reason every hook in CLAUDE.md has one: a photograph of the year
/// (`engine::year` on the client) wants the same view on day 5, 15, 25 and
/// 35, and the year is twenty hours of play long. **The server's clock and
/// not the client's picture**, so a winter photographed is a winter -- the
/// snow line, the frost on the ponds, the cold -- and not a summer wearing
/// bare trees.
///
/// **Forward only**, to the next time the year comes round to that day:
/// a clock that ran backwards would hand everything that counts days -- a
/// crop, a drying rack, a herd's absence -- a negative age. It moves the
/// world's calendar for good when the world saves, so it is a tool for a
/// world kept for photographs, said so in CLAUDE.md, and printed when used.
fn on_the_season_day(world_time: f32, wanted: Option<&str>) -> f32 {
    let Some(raw) = wanted else {
        return world_time;
    };
    let Some(day) = raw.trim().parse::<f32>().ok().filter(|d| d.is_finite()) else {
        eprintln!("[season] PRIMITIVE_SEASON_DAY={raw} is not a day of the year (0..40); ignored");
        return world_time;
    };
    let (moved, ahead, wanted_day) = season_day_ahead(world_time, day);
    println!(
        "[season] PRIMITIVE_SEASON_DAY={raw}: the world's clock moved {ahead} day(s) on, to day {wanted_day} of the year ({})",
        primitive_shared::season::Season::at(moved).name()
    );
    moved
}

/// **Where the calendar lands for day `day` of the year**, forward only and
/// the hour kept: the arithmetic behind both `PRIMITIVE_SEASON_DAY` and the
/// operator's `/season`, one function so the two cannot disagree about what
/// "day 25" means. Answers the new world time, how many days on that was, and
/// the whole day of the year arrived at.
fn season_day_ahead(world_time: f32, day: f32) -> (f32, f32, f32) {
    let year = primitive_shared::season::YEAR_DAYS;
    let wanted_day = day.rem_euclid(year).floor();
    let today = primitive_shared::season::day_of_year(world_time).floor();
    let ahead = (wanted_day - today).rem_euclid(year);
    (world_time + ahead, ahead, wanted_day)
}

#[cfg(test)]
mod season_day_tests {
    use super::on_the_season_day;
    use primitive_shared::season::day_of_year;

    #[test]
    fn the_season_day_hook_moves_the_clock_forward_to_that_day_and_keeps_the_hour() {
        for start in [0.3_f32, 12.75, 47.5] {
            for wanted in [5.0_f32, 15.0, 22.0, 35.0] {
                let moved = on_the_season_day(start, Some(&wanted.to_string()));
                assert!(moved >= start, "day {wanted} from {start} went back to {moved}");
                assert!(moved - start < primitive_shared::season::YEAR_DAYS, "more than a year on");
                assert_eq!(day_of_year(moved).floor(), wanted, "from {start}");
                assert!((moved.fract() - start.fract()).abs() < 1e-3, "the hour moved");
            }
        }
        assert_eq!(on_the_season_day(3.25, None), 3.25);
        assert_eq!(on_the_season_day(3.25, Some("winter")), 3.25, "a word moved the clock");
    }
}

fn load_time_of_day(dir: &std::path::Path) -> Option<f32> {
    let text = std::fs::read_to_string(clock_path(dir)).ok()?;
    let parsed: f32 = text.trim().parse().ok()?;
    (parsed.is_finite() && parsed >= 0.0).then_some(parsed)
}

/// Copies one connected player's state into their profile.
///
/// Called when they leave, and for everyone on every autosave.
pub(crate) fn store_profile(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>) {
    let Some(uuid) = handle.uuid else {
        return;
    };
    let (inventory, position, yaw, pitch, health, nourishment, slot, body) = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        (
            state.inventory.clone(),
            state.position,
            state.yaw,
            state.pitch,
            state.vitals.health(),
            state.vitals.nourishment(),
            state.selected_slot as u8,
            profiles::StoredBody {
                equipment: state.equipment.clone(),
                hydration: state.vitals.hydration(),
                body_c: state.vitals.temperature(),
                wetness: state.vitals.wetness(),
                fatigue: state.vitals.fatigue(),
                injuries: *state.vitals.injuries(),
                // ...and the illness, which used to be cured by quitting
                // to the menu. See `profiles::Profile::sick_for`. With
                // what is still being digested folded in, so logging out
                // before it arrives does not escape it.
                sick_for: state.vitals.illness_owed(),
                // ...and the ground, if they are on it: leaving no longer
                // finishes a body that is down. See `Profile::downed`.
                downed: state.vitals.downed().map(|down| (down, state.vitals.downed_words().to_string())),
            },
        )
    };
    // What they have found and where their bags are, read under a second
    // short lock rather than as two more columns of the tuple above: that
    // tuple is the body, and this is the memory -- see
    // `Profiles::remember`.
    let (discovered, bags, trail) = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        (state.discovered.clone(), state.bags.clone(), state.trail.clone())
    };
    let mut profiles = ctx.profiles.lock().unwrap_or_else(|e| e.into_inner());
    profiles.remember(uuid, &discovered, &bags, &trail);
    profiles.store(
        uuid,
        inventory,
        position,
        yaw,
        pitch,
        health,
        nourishment,
        slot,
        body,
    );
}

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

/// Tell everyone why they're being disconnected, then persist the world.
/// Order matters: players first (so the message goes out while sockets are
/// still alive), save second (so it happens even if a client hangs).
async fn shutdown(ctx: &Arc<Context>, world_dir: Option<PathBuf>) {
    let online = ctx.registry.len();
    if online > 0 {
        if ctx.options.logging {
            say!(ctx.admin.log, "[server] disconnecting {online} player(s)");
        }
        ctx.registry
            .broadcast(ServerMessage::Kick(DisconnectReason::ServerShutdown));
        for handle in ctx.registry.handles() {
            handle.request_kick(DisconnectReason::ServerShutdown);
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }

    // A tree still in the air lands before the world is saved.
    land_trees(ctx, u64::MAX);
    if let Some(dir) = world_dir {
        for line in save_everything(ctx, &dir, stores::Occasion::Stop) {
            if ctx.options.logging {
                say!(ctx.admin.log, "[world] {line}");
            }
        }
    }
    // The mods, told before anything is written: a mod's `on_unload` is
    // its last chance to hand the host a blob, and a save that ran first
    // would write the one from before.
    //
    // `stop_all` rather than `ServerStopping` through `notify_mods!` and
    // then `unload_all`: the connections and the tick loop are still
    // running at this point and still calling into the mods, and the
    // libraries must not be closed under them -- see `mods::Gate`.
    #[cfg(feature = "mods")]
    mods::stop_all(ctx);

    // The generator pool, joined rather than left to the allocator.
    //
    // It holds an `Arc<World>`, and the client starts and stops one of
    // these per singleplayer session: threads still running after the
    // player went back to the menu would keep the last world's terrain
    // alive underneath the next one's. Joined *after* the save, because
    // a chunk a worker is halfway through is a chunk the save has
    // already decided it does not contain.
    ctx.chunks.stop();
    // The Rust mods that asked to be told (`rustmod::StopFn`), last: after
    // the save, so a mod showing the server -- ServerGui+ -- shows it to the
    // end, and before `main` returns and takes any thread of theirs with it.
    for (_, on_stop) in &ctx.rust.stop {
        on_stop(ctx);
    }
    if ctx.options.logging {
        say!(ctx.admin.log, "[server] bye");
    }
}

/// Writes down everything a running server is holding in memory, and
/// says what it did.
///
/// **The three files are one operation, and the whole point of this
/// function is that there is nowhere left to write only some of them.**
/// A world is not `edits.bin`: it is the block overlay, the chests, and
/// the profiles that hold what every player is carrying and where they
/// are standing. Saving the overlay alone is worse than not saving at
/// all, because it produces a world whose *buildings* are current and
/// whose *contents* are as old as the last autosave -- so the chest a
/// player filled five minutes ago opens empty next to the wall they
/// built around it, and the pack they filled is gone with it.
///
/// That is exactly what `/save` used to do, while the help line promised
/// to "flush the world to disk". `shutdown` had all three calls in the
/// right order and `/save` had one of them, which is the shape a bug
/// like this always has: two callers that must agree, written twice.
/// Now there is one caller's worth of code and two callers.
///
/// Which files there are, and in what order they go, is not decided here
/// any more: it is `stores::STORES`, walked by the autosave as well, so the
/// three writes cannot drift apart again. A failure to write one store is
/// said in the answer and does not stop the rest -- half a save is bad, but
/// a save abandoned at the first error is worse.
fn save_everything(ctx: &Arc<Context>, dir: &std::path::Path, occasion: stores::Occasion) -> Vec<String> {
    let mut said = Vec::new();
    // **Before anything is written: put down whatever is in the air.**
    // A falling block is an entity in memory, the cell it left is
    // already an edit in the overlay, and the save format knows only
    // about cells -- so a world saved while a dune was coming down came
    // back with that sand missing from both ends. Finishing the fall
    // first costs a few dozen passes over a handful of entities and
    // puts every block exactly where it was going. See
    // `falling::FallingBlocks::ground_all` for the alternative that was
    // rejected (teaching the format about things in mid-air).
    let grounded = ground_the_falling(ctx);
    if !grounded.is_empty() {
        // Anyone still connected -- `/save` is not only a shutdown --
        // has to see the landing, or their copy of the world keeps a
        // hole where the sand used to be.
        broadcast_changes(ctx, grounded);
    }
    // Every store, from the one list, whatever failed: see `stores`.
    let saved = stores::save_stores(ctx, dir, occasion);
    said.extend(saved.failures());
    // One line naming every part of it, because the whole bug this format
    // is answering was an operator being told "the world is saved" when two
    // thirds of it were not.
    said.push(format!(
        "saved {} block edit(s), {} chest(s), {} fire(s), {} rack(s), {} carcass(es), {} kept animal(s), {} raft(s), {} profile(s) and the clock at {:.3} to {}",
        saved.count("edits.bin"),
        saved.count("chests.bin"),
        saved.count("fires.bin"),
        saved.count("racks.bin"),
        saved.count("carrion.bin"),
        saved.count("herd.bin"),
        saved.count("rafts.bin"),
        saved.count("players.bin"),
        ctx.clock.world_days(),
        dir.display()
    ));
    said
}

/// **`/backup`: a save and a copy, as one moment.** The world is put down
/// whole first, exactly as `/save` puts it (falling blocks grounded, every
/// store from `stores::STORES`), and copied while no other save can start
/// (`stores::backup`): what is copied is the save just made, never a world
/// with the autosave's next picture half written into it.
fn backup_everything(ctx: &Arc<Context>, dir: &std::path::Path, name: &str) -> Vec<String> {
    let grounded = ground_the_falling(ctx);
    if !grounded.is_empty() {
        broadcast_changes(ctx, grounded);
    }
    let into = admin::backup_root(dir).join(name);
    if into.exists() {
        return vec![format!("there is a backup called '{name}' already")];
    }
    let (saved, copied) = stores::backup(ctx, dir, &into, stores::Occasion::Command);
    let mut said = saved.failures();
    said.push(match copied {
        Ok(files) => format!("backed up {files} file(s) of {} into {}", dir.display(), into.display()),
        Err(e) => format!("the backup failed: {e}"),
    });
    said
}

/// Puts down whatever is in the air, so the save that follows has it where
/// it was going. See `save_everything`.
fn ground_the_falling(ctx: &Arc<Context>) -> Vec<BlockChange> {
    let mut sim = ctx.falling.lock().unwrap_or_else(|e| e.into_inner());
    sim.ground_all(&*ctx.world)
}

/// What is extending this server, for a client that asked.
///
/// **The same host state `/mods` prints, in columns rather than in
/// sentences** -- see `protocol::ExtensionList` for why a screen must
/// not be handed a console's lines to parse. The two renderings are
/// built one after the other from the same two locks, which is the only
/// arrangement in which they cannot disagree.
///
/// Whether this build *has* either loader is part of the answer, not
/// something the client is left to infer from an empty list. The
/// client's own embedded server is built with `default-features =
/// false` and therefore has neither, so "no mods" is the ordinary
/// singleplayer case and a screen that could only say "none installed"
/// would be lying about it every time.
pub fn extension_list(ctx: &Arc<Context>) -> primitive_shared::protocol::ExtensionList {
    // The `mut` is used only in the build that has a native loader.
    // One attribute rather than two copies of this function behind
    // `cfg`, which is how the two builds drift.
    #[allow(unused_mut)]
    let mut items = {
        let host = ctx.plugins.lock().unwrap_or_else(|e| e.into_inner());
        host.catalogue()
    };
    #[cfg(feature = "mods")]
    let native_api = {
        let host = ctx.mods.lock().unwrap_or_else(|e| e.into_inner());
        items.extend(host.catalogue());
        Some((
            primitive_modapi::API_VERSION.major,
            primitive_modapi::API_VERSION.minor,
        ))
    };
    #[cfg(not(feature = "mods"))]
    let native_api = None;

    primitive_shared::protocol::ExtensionList {
        native_api,
        scripts_supported: cfg!(feature = "plugins"),
        items,
    }
}

/// Runs a parsed command's effect and returns the lines to show whoever
/// asked. Shared by the console and by chat commands, so `/list` can't
/// mean two different things depending on where it was typed.
pub fn run_command(
    ctx: &Arc<Context>,
    line: &str,
    permission: commands::Permission,
    caller: Option<PlayerId>,
) -> Vec<String> {
    use commands::{authorize, parse, Response};

    let command = match parse(line) {
        Ok(command) => command,
        Err(commands::ParseError::Unknown(name)) => {
            // Unknown commands are offered to the plugins before being
            // reported as a mistake -- that's how a plugin adds `/home`
            // or `/kit` without touching the server's own command table.
            let args: Vec<String> = line
                .trim_start_matches('/')
                .split_whitespace()
                .skip(1)
                .map(|s| s.to_string())
                .collect();
            let handled = fire_plugin_hook(
                ctx,
                "on_command",
                vec![
                    plugins::Value::Int(caller.unwrap_or(0) as i64),
                    plugins::Value::Text(name.clone()),
                    plugins::Value::List(args.into_iter().map(plugins::Value::Text).collect()),
                ],
                None,
            );
            // A plugin signals "I handled this" by returning false, the
            // same convention the cancellable hooks use.
            if !handled {
                return Vec::new();
            }
            return vec![commands::ParseError::Unknown(name).to_string()];
        }
        Err(e) => return vec![e.to_string()],
    };

    match authorize(command, permission, caller) {
        // **A world of one's own says where the switch is.** Its player is
        // refused only because its owner left «команды и тестирование»
        // off (`RunOptions::local_world`), and "operator-only" on its own
        // reads as a rule of somebody else's server. The refusal keeps its
        // words: the give page recognises one by them.
        Response::Denied(reason) if ctx.options.local_world && !ctx.options.local_operator => {
            vec![format!("{reason} -- turn on \"commands and testing\" in this world's settings")]
        }
        Response::Denied(reason) => vec![reason],

        Response::Reply(lines) => match lines.first().map(|s| s.as_str()) {
            Some("__LIST__") => {
                let handles = ctx.registry.handles();
                if handles.is_empty() {
                    return vec!["nobody is online".to_string()];
                }
                let mut out = vec![format!(
                    "{} player(s) online (peak {}):",
                    handles.len(),
                    ctx.registry.peak_players()
                )];
                // **Where, for an operator only.** A player's `/list` used to
                // carry every position to a tenth of a block -- a live map of
                // everybody, for a game whose whole design is that the world
                // is found by walking it, and on a server where a player
                // found is a player robbed.
                let operator = permission == commands::Permission::Operator;
                for handle in handles {
                    if !operator {
                        out.push(format!("  {}", handle.username));
                        continue;
                    }
                    let state = handle.player_state();
                    out.push(format!(
                        "  #{} {} at ({:.1}, {:.1}, {:.1})",
                        handle.id, handle.username, state.x, state.y, state.z
                    ));
                    // The identity their things are filed under, which
                    // is the number an operator needs when a name is
                    // ambiguous or has been changed.
                    if let Some(uuid) = handle.uuid {
                        out.push(format!("       {uuid}"));
                    }
                }
                out
            }

            // Everyone the server has ever seen, online or not: names,
            // identities, and where each of them left off.
            Some("__PROFILES__") => {
                let profiles = ctx.profiles.lock().unwrap_or_else(|e| e.into_inner());
                let all = profiles.all();
                if all.is_empty() {
                    return vec!["nobody has ever played here".to_string()];
                }
                let online: std::collections::HashSet<crate::logic::profiles::Uuid> = ctx
                    .registry
                    .handles()
                    .iter()
                    .filter_map(|h| h.uuid)
                    .collect();
                let mut out = vec![format!("{} known player(s):", all.len())];
                for profile in all {
                    out.push(format!(
                        "  {} {} -- {} join(s), left at ({:.0}, {:.0}, {:.0}), {} item(s){}",
                        profile.uuid,
                        profile.username,
                        profile.joins,
                        profile.position.0,
                        profile.position.1,
                        profile.position.2,
                        profile.inventory.total_items(),
                        if online.contains(&profile.uuid) { ", online" } else { "" },
                    ));
                }
                out
            }

            Some("__STATS__") => {
                let m = &ctx.metrics;
                let uptime = ctx.started.elapsed().as_secs();
                let world = ctx.world.stats();
                // **The stats line, once, on demand** -- the one that is no
                // longer printed on its own clock (`stats_loop`): measured
                // from the loop's last look, or from the start.
                let line = {
                    let mark = ctx.admin.stats_mark.lock().unwrap_or_else(|e| e.into_inner()).clone();
                    let (since, previous) = mark.unwrap_or((ctx.started, Snapshotted::default()));
                    stats_line(ctx, &previous, &Snapshotted::capture(ctx), since.elapsed().as_secs_f32())
                };
                vec![
                    line,
                    format!(
                        "uptime {}h{:02}m{:02}s | players {} (peak {})",
                        uptime / 3600,
                        (uptime % 3600) / 60,
                        uptime % 60,
                        ctx.registry.len(),
                        ctx.registry.peak_players()
                    ),
                    format!(
                        "ticks {} (overruns {}) | messages in {} | chunks sent {} | edits {}",
                        m.ticks.load(Ordering::Relaxed),
                        m.tick_overruns.load(Ordering::Relaxed),
                        m.messages_in.load(Ordering::Relaxed),
                        m.chunks_sent.load(Ordering::Relaxed),
                        m.block_edits.load(Ordering::Relaxed),
                    ),
                    format!(
                        "cached chunks {} | edited blocks {} | anti-cheat flags {} | kicks {}",
                        world.cached_chunks,
                        world.edited_blocks,
                        m.anticheat_flags.load(Ordering::Relaxed),
                        m.kicks.load(Ordering::Relaxed),
                    ),
                    {
                        let sim = ctx.falling.lock().unwrap_or_else(|e| e.into_inner());
                        format!(
                            "falling blocks: {} landed, {} in the air, {} cells queued",
                            sim.dropped(),
                            sim.entity_count(),
                            sim.pending()
                        )
                    },
                    {
                        let animals = ctx.animals.lock().unwrap_or_else(|e| e.into_inner());
                        let (spawned, killed, forgotten) = animals.stats();
                        format!(
                            "animals: {} alive, {spawned} spawned, {killed} killed,                              {forgotten} forgotten",
                            animals.len()
                        )
                    },
                    {
                        let fires = ctx.fires.lock().unwrap_or_else(|e| e.into_inner());
                        let growth = ctx.growth.lock().unwrap_or_else(|e| e.into_inner());
                        format!(
                            "fires: {} burning | bushes: {} ripening | weather: {}",
                            fires.len(),
                            growth.ripening(),
                            ctx.sky
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .weather()
                                .name()
                        )
                    },
                    {
                        let g = ctx.chunks.stats();
                        format!(
                            "terrain: {} thread(s), {} queued, {} in flight, {} made,                              {} shared, {} dropped",
                            g.workers, g.queued, g.in_flight, g.generated, g.deduplicated, g.dropped
                        )
                    },
                    {
                        // A queue that is growing rather than draining is
                        // the one failure mode a cell mechanic has, and
                        // it is invisible unless something says so.
                        let mut mechanics = ctx.mechanics.lock().unwrap_or_else(|e| e.into_inner());
                        mechanics.reports().join(" | ")
                    },
                ]
            }

            Some("__BANS__") => {
                let bans = ctx.admin.bans.lock().unwrap_or_else(|e| e.into_inner()).list();
                if bans.is_empty() {
                    return vec!["nobody is banned".to_string()];
                }
                let mut out = vec![format!("{} name(s) refused at the door:", bans.len())];
                out.extend(bans.into_iter().map(|b| format!("  {} -- {}", b.username, b.reason)));
                out
            }

            Some("__BACKUPS__") => {
                let Some(dir) = &ctx.world_dir else {
                    return vec!["persistence is disabled (world_dir is empty)".to_string()];
                };
                let list = admin::backups(dir);
                if list.is_empty() {
                    return vec![format!("no backups in {}", admin::backup_root(dir).display())];
                }
                let mut out = vec![format!("{} backup(s) in {}:", list.len(), admin::backup_root(dir).display())];
                out.extend(list.into_iter().map(|b| format!("  {} ({} KiB)", b.name, b.bytes / 1024)));
                out
            }

            // What is extending this server, both kinds together. See
            // `commands::Command::Extensions` for why it is one command.
            Some("__EXTENSIONS__") => {
                let mut out = Vec::new();
                {
                    let host = ctx.plugins.lock().unwrap_or_else(|e| e.into_inner());
                    // Rendered by the host rather than walked here: in a
                    // build without the scripting engine there is no
                    // `Plugin` type to walk, and this call site is
                    // compiled into both. See `PluginHost::describe`.
                    let all = host.describe();
                    out.push(format!(
                        "{} plugin(s), {} active:",
                        all.len(),
                        host.active_count()
                    ));
                    for line in all {
                        out.push(format!("  {line}"));
                    }
                }
                #[cfg(feature = "mods")]
                {
                    let host = ctx.mods.lock().unwrap_or_else(|e| e.into_inner());
                    let all = host.describe();
                    out.push(format!(
                        "{} mod(s), {} active (API {}):",
                        all.len(),
                        host.active_count(),
                        primitive_modapi::API_VERSION
                    ));
                    for line in all {
                        out.push(format!("  {line}"));
                    }
                    let commands = host.commands();
                    if !commands.is_empty() {
                        out.push("commands claimed by mods:".to_string());
                        for (name, help) in commands {
                            out.push(format!("  /{name} -- {help}"));
                        }
                    }
                }
                #[cfg(not(feature = "mods"))]
                out.push("this build has no native mod loader".to_string());
                out
            }

            Some("__TIME__") => {
                let t = ctx.clock.time_of_day();
                let minutes = (t * 24.0 * 60.0) as u32;
                vec![format!(
                    "time of day {:.3} ({:02}:{:02}), full day = {:.0}s",
                    t,
                    minutes / 60,
                    minutes % 60,
                    ctx.clock.day_length_seconds()
                )]
            }

            Some("__WEATHER__") => {
                let sky = ctx.sky.lock().unwrap_or_else(|e| e.into_inner());
                let held = if sky.is_held() { " (held by an operator)" } else { "" };
                vec![format!(
                    "weather: {}{held}, next roll in {:.0}s",
                    sky.weather().name(),
                    sky.remaining().max(0.0)
                )]
            }

            Some("__DROUGHT__") => {
                let day = ctx.clock.world_days();
                let drought = ctx.world.drought();
                let here = caller.and_then(|id| ctx.registry.get(id)).map(|handle| {
                    let (x, y, z) = handle.state.lock().unwrap_or_else(|e| e.into_inner()).position;
                    (x.floor() as i32, y.floor() as i32, z.floor() as i32)
                });
                let mut said = Vec::new();
                if let Some(held) = drought.held {
                    said.push(format!("a drought of {held:.2} is held everywhere by an operator"));
                }
                match primitive_shared::drought::spell_at(drought.seed, day) {
                    Some(spell) => said.push(format!(
                        "a dry spell of {:.2} is over the world until day {:.1}",
                        spell.strength,
                        spell.end() + 1.0
                    )),
                    None => {
                        let next = primitive_shared::drought::spell(drought.seed, primitive_shared::drought::year_of(day))
                            .filter(|s| s.start > day)
                            .or_else(|| primitive_shared::drought::spell(drought.seed, primitive_shared::drought::year_of(day) + 1));
                        said.push(match next {
                            Some(s) => format!("no dry spell now; the next is due on day {:.1}", s.start + 1.0),
                            None => "no dry spell now, and none due this year or next".to_string(),
                        });
                    }
                }
                if let Some((x, y, z)) = here {
                    let (t, h) = ctx.world.climate_at(x, y, z);
                    let severity = ctx.world.drought_at(x, y, z);
                    said.push(format!(
                        "here: dryness {:.2}, drought {:.2} ({:?})",
                        primitive_shared::drought::dryness_in(ctx.world.biome_at(x, z), t, h),
                        severity,
                        primitive_shared::drought::Stage::of(severity)
                    ));
                }
                said
            }

            Some("__EVENTS__") => {
                let upheaval = ctx.upheaval.lock().unwrap_or_else(|e| e.into_inner());
                let mut said = vec![format!(
                    "the ground moves on its own: {} (from {}); the hills are {:.0}% soaked; {} warning(s) standing",
                    upheaval.frequency().name(),
                    upheaval.frequency_source(),
                    upheaval.soak() * 100.0,
                    upheaval.standing().len()
                )];
                for (kind, at, due) in upheaval.standing() {
                    said.push(format!("  {} at ({}, {}, {}) due on day {:.2}", kind.name(), at.0, at.1, at.2, due + 1.0));
                }
                said
            }

            Some("__WHERE__") => match caller.and_then(|id| ctx.registry.get(id)) {
                Some(handle) => {
                    let s = handle.player_state();
                    vec![format!("you are at ({:.2}, {:.2}, {:.2})", s.x, s.y, s.z)]
                }
                None => vec!["you are not online".to_string()],
            },

            _ => lines,
        },

        Response::Broadcast(text) => {
            if ctx.options.logging {
                say!(ctx.admin.log, "[server] {text}");
            }
            ctx.registry.broadcast(ServerMessage::Chat {
                from: None,
                username: "server".to_string(),
                text: text.clone(),
            });
            vec![format!("broadcast: {text}")]
        }

        // The `PRIMITIVE_SEASON_DAY` hook, while the world runs: the same
        // arithmetic (`season_day_ahead`), the clock moved on as a night slept
        // through moves it, and every client told at once. Saved with the
        // world like any other day, by the save that writes the clock.
        Response::SetSeasonDay(day) => {
            let (moved, ahead, wanted_day) = season_day_ahead(ctx.clock.world_days(), day);
            ctx.clock.set_world_days(moved);
            time_changed(ctx, ctx.clock.time_of_day());
            ctx.registry.broadcast(ctx.clock.sync());
            vec![format!(
                "the world's clock moved {ahead} day(s) on, to day {wanted_day} of the year ({})",
                primitive_shared::season::Season::at(moved).name()
            )]
        }

        Response::SetTime(t) => {
            ctx.clock.set_time_of_day(t);
            // **Somebody moved the sun**, which is what
            // `Event::TimeChanged` means -- as opposed to time passing,
            // which is every tick and is `Event::Tick`. Fired here as
            // well as in the mod API's own `set_time_of_day`, because a
            // mod watching for the hour being changed should not care
            // which of the two did it.
            time_changed(ctx, t);
            // Push it immediately rather than waiting for the periodic
            // sync, so `/time night` looks instant.
            ctx.registry.broadcast(ctx.clock.sync());
            vec![format!("time of day set to {t:.3}")]
        }

        Response::Quake { at, strength } => {
            let epicentre = match at {
                Some(column) => column,
                None => {
                    let Some(handle) = caller.and_then(|id| ctx.registry.get(id)) else {
                        return vec!["you are not online".to_string()];
                    };
                    let (x, _, z) = handle.state.lock().unwrap_or_else(|e| e.into_inner()).position;
                    (x.floor() as i32, z.floor() as i32)
                }
            };
            quake_at(ctx, epicentre, strength);
            vec![format!("the ground rumbles at ({}, {}): a quake of {strength:.1} in twelve seconds", epicentre.0, epicentre.1)]
        }

        Response::SetDrought(held) => {
            ctx.world.hold_drought(held);
            match held {
                Some(s) => vec![format!("a drought of {s:.2} held everywhere")],
                None => vec!["the summers are the seed's again".to_string()],
            }
        }

        Response::SetEvents(frequency) => {
            ctx.upheaval.lock().unwrap_or_else(|e| e.into_inner()).set_frequency(frequency);
            vec![format!("the ground moves on its own: {}", frequency.name())]
        }

        Response::SetWeather(wanted) => {
            let (weather, changed) = {
                let mut sky = ctx.sky.lock().unwrap_or_else(|e| e.into_inner());
                match wanted {
                    Some(weather) => (weather, sky.set(weather)),
                    None => {
                        sky.release();
                        (sky.weather(), false)
                    }
                }
            };
            if changed {
                // Pushed immediately rather than waiting for the sky to
                // change on its own, so `/weather storm` looks instant.
                ctx.fires
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .set_weather(weather);
                ctx.pits
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .set_weather(weather);
                // ...and the mods, with the fire map's lock let go.
                weather_changed(ctx, weather);
                ctx.registry.broadcast(ServerMessage::WeatherSync { weather });
            }
            match wanted {
                Some(_) => vec![format!("weather set to {}", weather.name())],
                None => vec![format!(
                    "weather is {} again and left to the world",
                    weather.name()
                )],
            }
        }

        Response::TeleportSelf { x, y, z } => match caller.and_then(|id| ctx.registry.get(id)) {
            Some(handle) => {
                teleport(&handle, x, y, z, "teleported");
                vec![format!("teleported to ({x:.1}, {y:.1}, {z:.1})")]
            }
            None => vec!["you are not online".to_string()],
        },

        Response::TeleportSelfToSpawn => match caller.and_then(|id| ctx.registry.get(id)) {
            Some(handle) => {
                let (x, y, z) = ctx.world.spawn_point();
                teleport(&handle, x, y, z, "returned to spawn");
                vec!["teleported to spawn".to_string()]
            }
            None => vec!["you are not online".to_string()],
        },

        // **A bolt, now**, because a bolt cannot be waited for: see
        // `Command::Lightning`. The column form strikes the top of that
        // column whatever the sky is doing; the bare form asks the storm
        // where it would have put one near the caller, which is the same
        // draw a real bolt goes through, metal and all.
        Response::Lightning { at } => {
            let where_it_went = match at {
                Some((gx, gz)) => {
                    let top = (0..primitive_shared::types::CHUNK_SIZE_Y as i32)
                        .rev()
                        .find(|&y| {
                            ctx.world
                                .cached_block(gx, y, gz)
                                .is_some_and(|block| !primitive_shared::types::is_air(block))
                        })
                        .map(|y| (gx, y, gz));
                    top.or_else(|| {
                        // Nothing loaded there: strike the generator's
                        // own surface rather than refusing, so a
                        // scenario can aim at a column it has only just
                        // written.
                        Some((gx, ctx.world.height_at(gx, gz), gz))
                    })
                }
                None => {
                    let Some(handle) = caller.and_then(|id| ctx.registry.get(id)) else {
                        return vec!["you are not online".to_string()];
                    };
                    let (feet, metal) = {
                        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                        let held = state.inventory.block_in(state.selected_slot);
                        (
                            (state.position.0 as f32, state.position.1 as f32, state.position.2 as f32),
                            matches!(
                                primitive_shared::types::tool_tier(held),
                                primitive_shared::blocks::Tier::Copper
                                    | primitive_shared::blocks::Tier::Bronze
                                    | primitive_shared::blocks::Tier::Iron
                            ),
                        )
                    };
                    let mut storm = ctx.storm.lock().unwrap_or_else(|e| e.into_inner());
                    storm.draw(&*ctx.world, feet, metal)
                }
            };
            let Some(at) = where_it_went else {
                return vec!["nothing near you for a bolt to hit".to_string()];
            };
            strike(ctx, at);
            vec![format!("lightning struck ({}, {}, {})", at.0, at.1, at.2)]
        }

        // **The nearest chunk of a named biome, and the ground in it.**
        //
        // Three things can go wrong and each is answered with what the
        // caller needs next rather than with "usage": a name nobody
        // recognises comes back with the list of names, a biome that is
        // not within the search comes back with how far it looked (so
        // the answer reads as "not near here" rather than "no such
        // place"), and a chunk with no room in its middle column is
        // handled by `safe_position`, which is the same function a
        // player's own saved position goes through on joining.
        Response::TeleportSelfToBiome { biome } => {
            let Some(handle) = caller.and_then(|id| ctx.registry.get(id)) else {
                return vec!["you are not online".to_string()];
            };
            let Some(wanted) = primitive_shared::worldgen::Biome::parse(&biome) else {
                let names: Vec<&str> = primitive_shared::worldgen::Biome::ALL
                    .iter()
                    .map(|b| b.name())
                    .collect();
                return vec![
                    format!("no biome called '{biome}'"),
                    format!("try one of: {}", names.join(", ")),
                ];
            };
            let side = primitive_shared::types::CHUNK_SIZE_X as i32;
            let from = handle.player_state();
            let from_chunk = (
                (from.x.floor() as i32).div_euclid(side),
                (from.z.floor() as i32).div_euclid(side),
            );
            // The middle column of a chunk, which is what the search
            // itself tests. Asking the generator rather than the loaded
            // world: `biome_at` is noise and a pure function of the
            // seed, so looking a kilometre away generates nothing.
            let found = commands::nearest_biome(from_chunk, wanted, |cx, cz| {
                ctx.world.biome_at(cx * side + side / 2, cz * side + side / 2)
            });
            let Some((chunk, rings)) = found else {
                return vec![format!(
                    "no {} within {} chunks ({} blocks) of here",
                    wanted.name(),
                    commands::BIOME_SEARCH_CHUNKS,
                    commands::BIOME_SEARCH_CHUNKS * side
                )];
            };
            let (gx, gz) = (chunk.0 * side + side / 2, chunk.1 * side + side / 2);
            // **Where a player would stand in that column**, which is the
            // question the spawn point asks and not the generator's
            // height plus one: the generator's height is the ground, and
            // a tuft, a lip of snow or a fallen log is standing on it.
            // Plus one put them inside the turf, stuck.
            let (x, y, z) = (
                f64::from(gx) + 0.5,
                f64::from(ctx.world.standing_height(gx, gz)),
                f64::from(gz) + 0.5,
            );
            teleport(&handle, x, y, z, "teleported");
            vec![format!(
                "teleported to {} at ({x:.0}, {y:.0}, {z:.0}), {} chunks away",
                wanted.name(),
                rings
            )]
        }

        Response::Give { block, count } => {
            let Some(handle) = caller.and_then(|id| ctx.registry.get(id)) else {
                return vec!["you are not online".to_string()];
            };
            // Named the way the game names it, so `/give cobblestone`
            // works and `/give 11` is not a thing anyone has to know.
            // ...and a block a Rust mod added by the name it gave it: the
            // game's list is a constant and cannot know it (`rustmod`).
            let found = primitive_shared::types::ALL_BLOCK_IDS
                .iter()
                .find(|&&(_, name)| name == block)
                .map(|&(id, _)| id)
                .or_else(|| primitive_shared::rustmod::mod_block_named(&block));
            let Some(id) = found else {
                return vec![format!("no block called '{block}'")];
            };
            // **`/give campfire_lit` gives a campfire.** A passing state is a
            // picture of a fire in a pack (`types::is_passing_state`), so the
            // command hands over the thing it is a state of, and says so by
            // printing that thing's name; a state that is no thing at all (a
            // burning wall) is refused the way an unknown name is, because
            // to the pack it is one.
            let Some(id) = primitive_shared::types::carried_form(id) else {
                return vec![format!("no block called '{block}'")];
            };
            let name = primitive_shared::types::block_name(id);
            // Bounded: this is the one command that makes something out
            // of nothing, and a typo with an extra zero should not be a
            // pack that takes a minute to sort out.
            let count = count.clamp(1, primitive_shared::inventory::MAX_STACK);
            let left = {
                let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                let left = state.inventory.add(id, count);
                state.inventory_dirty = true;
                left
            };
            send_inventory(&handle);
            if left > 0 {
                vec![format!("gave {} {name}, {left} would not fit", count - left)]
            } else {
                vec![format!("gave {count} {name}")]
            }
        }

        Response::Kick { username, reason } => {
            let target = ctx
                .registry
                .handles()
                .into_iter()
                .find(|h| h.username.eq_ignore_ascii_case(&username));
            match target {
                Some(handle) => {
                    handle.request_kick(DisconnectReason::Other(reason.clone()));
                    ctx.metrics.kicks.fetch_add(1, Ordering::Relaxed);
                    vec![format!("kicked {} ({reason})", handle.username)]
                }
                None => vec![format!("no player called '{username}' is online")],
            }
        }

        Response::SetOperator { username, operator } => {
            use crate::logic::profiles::OperatorChange;

            // By profile and not by connection: promoting someone who is
            // not here is the ordinary case, and requiring them to be
            // online would mean an operator has to wait for the person
            // they are trying to give the keys to.
            // **No operator without a password.** An operator record is
            // believed only for a session that proved its name
            // (`profile_says_operator`), so promoting a name nobody can prove
            // is a promotion that does nothing -- and on a server with the
            // login plugin, a name with no password is offered "choose one"
            // to whoever arrives first. Said, with the way through, rather
            // than done and left to fail later. Not in a world of one's own,
            // where every player is an operator already and nobody has one.
            if operator && !ctx.options.local_operator && !ctx.credentials.has_password(&username) {
                let known = ctx
                    .profiles
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get(crate::logic::profiles::Uuid::of_name(&username))
                    .is_some();
                return vec![if known {
                    format!(
                        "{username} has no password, and an operator without one is an operator                          for whoever types the name: they must choose a password first (the login                          plugin asks for one at the door), then /op them"
                    )
                } else {
                    format!("no player called '{username}' has ever played here")
                }];
            }
            let change = {
                let mut profiles = ctx.profiles.lock().unwrap_or_else(|e| e.into_inner());
                profiles.set_operator(&username, operator)
            };
            let name = match &change {
                OperatorChange::Changed { username } | OperatorChange::Unchanged { username } => {
                    username.clone()
                }
                OperatorChange::NoSuchPlayer => username.clone(),
            };
            match change {
                // Said rather than done silently: an operator who typed
                // `/op alice` and got nothing back would reasonably
                // assume it worked, and the difference matters when the
                // name was a typo for someone else's.
                OperatorChange::NoSuchPlayer => {
                    vec![format!("no player called '{name}' has ever played here")]
                }
                OperatorChange::Unchanged { .. } => vec![if operator {
                    format!("{name} is already an operator")
                } else {
                    format!("{name} is not an operator")
                }],
                OperatorChange::Changed { .. } => {
                    // Flushed now rather than at the next autosave. Every
                    // other profile field describes where a player was
                    // standing, and losing a few minutes of that to a
                    // crash is a nuisance; losing the fact that somebody
                    // is an operator is the kind of thing nobody notices
                    // until they need it.
                    if let Some(dir) = ctx.world_dir.clone() {
                        if let Err(e) = stores::profiles(ctx, &dir, stores::Occasion::Command) {
                            say!(err ctx.admin.log, "[players] save failed: {e}");
                        }
                    }
                    // The other party hears about it too. Being quietly
                    // promoted and finding out by guessing is no way to
                    // learn you have the run of the server; being quietly
                    // demoted and finding out by being refused is worse.
                    if let Some(handle) = ctx
                        .registry
                        .handles()
                        .into_iter()
                        .find(|h| h.username.eq_ignore_ascii_case(&name))
                    {
                        handle.send(ServerMessage::Chat {
                            from: None,
                            username: "server".to_string(),
                            text: if operator {
                                "you are now an operator".to_string()
                            } else {
                                "you are no longer an operator".to_string()
                            },
                        });
                    }
                    vec![if operator {
                        format!("{name} is now an operator")
                    } else {
                        format!("{name} is no longer an operator")
                    }]
                }
            }
        }

        Response::ForgetDevices { username } => {
            let name = match username {
                Some(name) => name,
                None => match caller.and_then(|id| ctx.registry.get(id)) {
                    Some(handle) => handle.username.clone(),
                    None => return vec!["nobody to forget the devices of".to_string()],
                },
            };
            let count = ctx.credentials.forget_devices(&name);
            vec![match count {
                0 => format!("{name} has no remembered devices"),
                1 => format!("forgot 1 device of {name}; it will be asked for the password again"),
                n => format!("forgot {n} devices of {name}; each will be asked for the password again"),
            }]
        }

        Response::ResetPassword { username } => {
            if ctx.credentials.clear(&username) {
                vec![format!(
                    "{username} has no password now; whoever logs in as {username} next chooses one"
                )]
            } else {
                vec![format!("{username} had no password")]
            }
        }

        // Everything, not just the blocks. An operator types this
        // before doing something they might have to recover from, and
        // the one thing it must not do is leave the chests and the packs
        // behind -- see `save_everything`.
        Response::Save => match &ctx.world_dir {
            Some(dir) => save_everything(ctx, dir, stores::Occasion::Command),
            None => vec!["persistence is disabled (world_dir is empty)".to_string()],
        },

        Response::Ban { username, reason } => {
            let written = ctx.admin.bans.lock().unwrap_or_else(|e| e.into_inner()).ban(&username, &reason);
            let mut said = vec![match written {
                Ok(true) => format!("{username} is banned ({reason})"),
                Ok(false) => format!("{username} was banned already; the reason is now: {reason}"),
                // Still banned for as long as this server runs: the list in
                // memory changed, only the file did not.
                Err(e) => format!("{username} is banned until the server stops, but {} could not be written: {e}", admin::BANS_FILE),
            }];
            if let Some(handle) =
                ctx.registry.handles().into_iter().find(|h| h.username.eq_ignore_ascii_case(&username))
            {
                handle.request_kick(DisconnectReason::Banned);
                ctx.metrics.kicks.fetch_add(1, Ordering::Relaxed);
                said.push(format!("{} was online and is sent away", handle.username));
            }
            said
        }

        Response::Unban { username } => {
            match ctx.admin.bans.lock().unwrap_or_else(|e| e.into_inner()).unban(&username) {
                Ok(true) => vec![format!("{username} may come in again")],
                Ok(false) => vec![format!("{username} was not banned")],
                Err(e) => vec![format!("{username} may come in again, but {} could not be written: {e}", admin::BANS_FILE)],
            }
        }

        Response::TeleportPlayer { username, to } => {
            let find = |name: &str| ctx.registry.handles().into_iter().find(|h| h.username.eq_ignore_ascii_case(name));
            let Some(handle) = find(&username) else {
                return vec![format!("no player called '{username}' is online")];
            };
            match to {
                commands::TeleportTo::Place { x, y, z } => {
                    teleport(&handle, x, y, z, "moved by an operator");
                    vec![format!("moved {} to ({x:.1}, {y:.1}, {z:.1})", handle.username)]
                }
                commands::TeleportTo::Player(other) => {
                    let Some(target) = find(&other) else {
                        return vec![format!("no player called '{other}' is online")];
                    };
                    let at = target.state.lock().unwrap_or_else(|e| e.into_inner()).position;
                    teleport(&handle, at.0, at.1, at.2, "moved by an operator");
                    vec![format!("moved {} to {}", handle.username, target.username)]
                }
            }
        }

        Response::Backup { name } => match &ctx.world_dir {
            None => vec!["persistence is disabled (world_dir is empty)".to_string()],
            Some(dir) => {
                let name = name.unwrap_or_else(admin::backup_name_now);
                if !admin::valid_backup_name(&name) {
                    return vec![format!("'{name}' cannot be a backup's name: letters, digits, '-', '_' and '.' only")];
                }
                backup_everything(ctx, dir, &name)
            }
        },

        Response::Restore { name } => match &ctx.world_dir {
            None => vec!["persistence is disabled (world_dir is empty)".to_string()],
            Some(dir) => match admin::schedule_restore(dir, &name) {
                Ok(line) | Err(line) => vec![line],
            },
        },

        Response::Reload { plugin } => {
            let said = ctx.plugins.lock().unwrap_or_else(|e| e.into_inner()).reload(&plugin);
            vec![match said {
                Ok(line) | Err(line) => line,
            }]
        }

        // **A world inside the game is not stopped from its chat.** It
        // used to be: the embedded server shut down, the client kept
        // drawing the last world it had been sent, and the player walked
        // about a picture nothing answered any more -- no blocks broke,
        // nothing saved after that, and only the pause menu got them out.
        // Leaving a world of one's own is "leave to the menu", which saves
        // and stops the server in the right order; `/stop` stays for the
        // standalone server, where it is the only way to stop one.
        Response::Stop if ctx.options.local_world => {
            vec!["a world in the game is left from the pause menu (Esc): /stop is for servers".to_string()]
        }
        Response::Stop => {
            ctx.request_shutdown();
            vec!["shutting down".to_string()]
        }
    }
}

/// A blow landing on somebody, with what they are wearing taken off it.
///
/// **Every hit from another body goes through here**, and that is the
/// whole of what makes armour armour: there is no second path where a
/// boar's tusk or a bronze knife reaches `Vitals::hurt` directly, so
/// there is nowhere for a damage source to be added that quietly ignores
/// a cuirass.
///
/// What does *not* come through here is deliberate and is the other half
/// of the design. Drowning, starving, thirst and exposure are not blows:
/// a helmet does not help you breathe, and a coat that stopped
/// hypothermia by "absorbing" it would be doing the same job twice --
/// insulation is already in the temperature maths (`body::felt_ambient`)
/// and counting it again here would make a full leather set immune to
/// the cold rather than slow to feel it. Falls are the third exception,
/// and armour makes those *worse* rather than better, through the weight
/// it adds to the load the fall is judged against.
///
/// The set is charged one point of wear per blow it actually stopped
/// something of. A blow that gets through untouched -- because nothing
/// is worn -- costs nothing, which is what keeps a naked player's
/// equipment screen from filling up with wear on garments they do not
/// have.
///
/// **And every blow says what it was.** `blow` is what the hit leaves on
/// the body -- a cut, a bruise, a break (see `injury::Blow`) -- and it is a
/// parameter rather than something worked out here for the reason the
/// armour is applied here: this is the one door every blow comes through,
/// so a damage source added later cannot forget to leave a wound, and it
/// cannot leave one the armour did not see first. What the wound is sized
/// by is what got *through*, so a tunic turns a bite into a scratch.
pub(crate) fn strike_player(
    ctx: &Arc<Context>,
    victim: &Arc<players::PlayerHandle>,
    damage: f32,
    cause: &str,
    blow: primitive_shared::injury::Blow,
) -> survival::Outcome {
    strike_player_aimed(ctx, victim, damage, cause, blow, logic::fight::Aimed::default()).outcome
}

/// One arrow as a scenario sees it: where its point is, which way it is
/// going, and whether it has stopped. See `Server::arrows`.
pub type ArrowSeen = ((f64, f64, f64), [f32; 3], bool);

/// What `strike_player_aimed` did, beyond the health.
#[derive(Debug, Clone)]
pub(crate) struct Landing {
    pub outcome: survival::Outcome,
    /// The shield took it.
    pub blocked: bool,
}

/// `strike_player`, knowing where the blow came from and, for an aimed
/// one, where it lands (`logic::fight::Aimed`).
///
/// **The one door is still one door.** Every blow on a player comes in
/// here, the unaimed ones through `strike_player`, and the order of what
/// happens to it is the same for all of them:
///
/// 1. **The shield**, if it is up and the blow came from in front of it
///    (`fight::shield_takes`): it turns its share, and what is left lands
///    on the shield arm as a bruise. A club or a blow heavier than the
///    shield knocks the arm aside; a boar knocks its holder down.
/// 2. **Where it lands**: the part it was aimed at, or a roll by the blow's
///    reach (`Vitals::roll_part`) -- an animal's teeth go where they go. An
///    aimed blow is worth what its part is worth (`combat::on_part`); a
///    rolled one is an animal's, whose damage is already the average over
///    where it lands, and is not weighted twice.
/// 3. **The armour on that part, and only that part**
///    (`Equipment::protection_on`): a cap turns a blow on the head and
///    nothing on the shins. Only the pieces there wear.
/// 4. **What it does to the next seconds**: a head struck hard is dazed
///    (`combat::DAZED_SECONDS`); a weapon arm struck hard drops what it holds
///    (`combat::DISARMS_FROM`); any blow that gets through interrupts a
///    wind-up (`fight::Fighter::lands`) and spoils a draw.
///
/// The mod hook is asked with the number that will actually land, after
/// the shield and the armour, for the reason it always was.
pub(crate) fn strike_player_aimed(
    ctx: &Arc<Context>,
    victim: &Arc<players::PlayerHandle>,
    damage: f32,
    cause: &str,
    blow: primitive_shared::injury::Blow,
    aimed: logic::fight::Aimed,
) -> Landing {
    use primitive_shared::combat;
    use primitive_shared::injury::Part;
    let unchanged = Landing { outcome: survival::Outcome::Unchanged, blocked: false };
    let now = Instant::now();
    // **The plan, read under the lock and changed nothing.** A mod deciding
    // whether somebody may be hurt needs to see what it would cost after the
    // shield and the armour; everything is worked out first and applied
    // after the hook says yes.
    let (part, blocked, before_armour, through) = {
        let mut state = victim.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.vitals.is_dead() {
            return unchanged;
        }
        let guarding = if state.fight.is_guarding() { logic::fight::shield_in_belt(&state.inventory) } else { None };
        let blocked = logic::fight::shield_takes(guarding, state.position, state.yaw, &aimed, damage);
        let part = match (blocked, aimed.part) {
            (Some(_), _) => Part::LeftArm,
            (None, Some(part)) => part,
            (None, None) => state.vitals.roll_part(blow),
        };
        let before_armour = match (blocked, aimed.part) {
            (Some(taken), _) => taken.through,
            (None, Some(part)) => combat::on_part(part, damage),
            (None, None) => damage,
        };
        let protection = state.equipment.protection_on(part);
        let through = primitive_shared::equipment::through_protection(protection, before_armour);
        (part, blocked, before_armour, through)
    };
    if !player_hurt(ctx, victim.id, through, cause) {
        return unchanged;
    }

    let (mut dazed, mut guard_down, mut shove) = (0.0f32, 0.0f32, [0.0f32; 3]);
    let (outcome, broke, bled, shield_wear, disarm, at) = {
        let mut state = victim.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.vitals.is_dead() {
            return unchanged;
        }
        let stopped = before_armour - through > 1e-4;
        let broke = if stopped {
            let worn_out = state.equipment.take_a_blow_on(part);
            if !worn_out.is_empty() {
                state.equipment_dirty = true;
            }
            worn_out
                .into_iter()
                .filter(|(_, wear)| matches!(wear, primitive_shared::inventory::Wear::Broke))
                .map(|(slot, _)| slot)
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        // **The shield wears a point for every blow it turns**, as a bow does
        // a shot and a spear a thrust: `durability` is how many blows it has
        // in it.
        let shield_wear = blocked.map(|taken| {
            let wear = state.inventory.wear_tool(taken.slot);
            state.inventory_dirty |= !matches!(wear, primitive_shared::inventory::Wear::None);
            wear
        });
        // The wound before the damage, so a blow that kills still leaves
        // one -- the order of cause and effect should not depend on who
        // survived it. What a shield let through is a knock on the arm
        // behind it: a bruise, whatever the edge was.
        let wound = if blocked.is_some() { primitive_shared::injury::Blow::Blunt } else { blow };
        state.vitals.take_blow_on(wound, through, part);
        let mut disarm = None;
        match blocked {
            Some(taken) => {
                if taken.knocked {
                    state.fight.knock_guard(now, primitive_shared::arms::KNOCKED_SECONDS);
                    guard_down = primitive_shared::arms::KNOCKED_SECONDS;
                }
                if let Some(v) = taken.shove {
                    state.fight.daze(now, logic::fight::BOAR_DAZE);
                    dazed = logic::fight::BOAR_DAZE;
                    shove = [v.0, v.1, v.2];
                }
            }
            None if through > 0.0 => {
                state.fight.hurt(now);
                // **Thrown back by it**, away from whoever struck: see
                // `combat::KNOCKBACK`. The struck client puts it on its own
                // velocity (`ServerMessage::Struck::shove`).
                if let Some(v) = logic::fight::knock_back(state.position, &aimed) {
                    shove = v;
                }
                if part == Part::Head && through >= combat::DAZES_FROM {
                    state.fight.daze(now, combat::DAZED_SECONDS);
                    dazed = combat::DAZED_SECONDS;
                }
                // **The weapon hand is the right one**, and only an aimed
                // blow reaches for it: a wolf's bite on the forearm is a
                // bite, and a player losing their spear to one would be a
                // player losing it to the dice.
                let holding = state.inventory.block_in(state.selected_slot).is_some();
                if part == Part::RightArm && aimed.part.is_some() && through >= combat::DISARMS_FROM && holding {
                    disarm = Some(state.selected_slot);
                }
            }
            None => {}
        }
        // Whatever throws the body, the anticheat is told what it can
        // carry, so the knock is not corrected as a sprint (`credit_shove`).
        if shove != [0.0; 3] {
            state.anticheat.credit_shove(combat::shove_carries(shove));
        }
        // **Blood for a blow that got through, and only here.** This is the
        // one door every blow comes in by (see above), which makes it the one
        // place a spray can be sent from without a damage-over-time path ever
        // being able to send one. A blow the armour or a shield stopped
        // entirely shows nothing: it did not reach skin.
        let bled = (through > 0.0 && blocked.is_none())
            .then(|| (chest_of(primitive_shared::geometry::narrow(state.position), lying_down(&state)), blow.drops()));
        (state.vitals.hurt(through, cause), broke, bled, shield_wear, disarm, state.position)
    };
    // With the victim's lock let go: telling everybody near takes each of
    // their locks in turn, the victim's among them.
    if let Some((at, drops)) = bled {
        broadcast_blood(ctx, primitive_shared::geometry::wide(at), drops);
    }
    for slot in broke {
        use primitive_shared::equipment::Slot;
        use primitive_shared::notice::Notice;
        victim.send(ServerMessage::Notice {
            what: match slot {
                Slot::Head => Notice::HeadArmourFell,
                Slot::Chest => Notice::ChestArmourFell,
                Slot::Legs => Notice::LegsArmourFell,
                Slot::Feet => Notice::FeetArmourFell,
                Slot::Back => Notice::BackArmourFell,
            },
        });
    }
    match shield_wear {
        Some(primitive_shared::inventory::Wear::Broke) => {
            send_inventory(victim);
            victim.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::ToolBroke });
        }
        Some(primitive_shared::inventory::Wear::Worn) => send_inventory(victim),
        _ => {}
    }
    victim.send(ServerMessage::Struck {
        part: part.index() as u8,
        blocked: blocked.is_some(),
        dazed,
        guard_down,
        shove,
        disarmed: disarm.is_some(),
    });
    logic::fight::broadcast_near(
        ctx,
        at,
        ServerMessage::Flinch { player: Some(victim.id), entity: None, part: part.index() as u8, blocked: blocked.is_some() },
    );
    // **Knocked out of the hand, onto the ground at the feet**: the drop a
    // player makes with their own key, so it is theirs to pick up and every
    // mod that watches drops sees it.
    if let Some(slot) = disarm {
        drop_from_slot(ctx, victim, slot, true);
    }
    // The worn set changed, so the client has to be told: it draws the
    // equipment screen from this and works out its own speed from it.
    send_equipment(victim);
    // ...and the weight, because a piece that broke is a piece nobody is
    // carrying any more -- and weight is what a fall costs.
    refresh_carried_weight(victim);
    Landing { outcome, blocked: blocked.is_some() }
}

/// Puts health back and says so.
///
/// **One path, so `Event::PlayerHealed` fires for both kinds of heal.**
/// Health comes back two ways -- a mod handing it over and the body's
/// own regeneration -- and an event that fired for one of them would be
/// an event a mod could not build a rule on. See the note on the event
/// for why it is not cancellable.
///
/// **In every build now, and it was behind the `mods` feature**, on the
/// argument that nothing but a mod hands a player health outright and a
/// helper nobody calls is one the dead-code pass is right about. The
/// owner's rules (`game::Player::heal`) are in every build, the phone's
/// included, and they hand it out -- through this, so a rule's heal is
/// the mods' `PlayerHealed` too and never raises a corpse.
pub(crate) fn heal_player(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    amount: f32,
) -> survival::Outcome {
    if !amount.is_finite() || amount <= 0.0 {
        return survival::Outcome::Unchanged;
    }
    let gained = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        // **A corpse is not healed.** `set_health` is the loading path and
        // clears `dead` as it writes -- rightly, for a profile coming in
        // off disk -- so a heal that went through it on a dead player
        // raised them where they fell: alive at the death site with the
        // death screen still up, the pack already on the ground, and the
        // respawn button refused because the server no longer thought
        // they were dead. A mod healing everyone nearby every tick did
        // that to every death in range. Coming back is `respawn_player`.
        if state.vitals.is_dead() {
            return survival::Outcome::Unchanged;
        }
        let before = state.vitals.health();
        state
            .vitals
            .set_health((before + amount).min(survival::MAX_HEALTH));
        state.vitals.health() - before
    };
    if gained <= 0.0 {
        return survival::Outcome::Unchanged;
    }
    player_healed(ctx, handle.id, gained);
    survival::Outcome::Changed
}

/// Tells a player what their health is now, and handles the case where
/// the answer is "none".
///
/// Health is only ever pushed from here, so the "did it change enough to
/// be worth a message" decision lives in exactly one place.
pub(crate) fn report_vitals(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    outcome: survival::Outcome,
) {
    match outcome {
        survival::Outcome::Unchanged => {}
        survival::Outcome::Changed => send_health(handle),
        survival::Outcome::Died { cause } => {
            send_health(handle);
            // A corpse is not standing at a chest. Closed here rather
            // than left for the next gesture to refuse, so the screen
            // does not sit open behind the death screen.
            let was_at_chest = {
                let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                let was_at_chest = state.open_chest.take();
                // ...and a corpse is not sitting in a chair. The seat used
                // to be let go of only at the respawn, so for as long as the
                // death screen stood the body was drawn seated on every
                // other screen and the chair refused the next player who
                // tried it ("somebody is already sitting there").
                state.sitting_on = None;
                was_at_chest
            };
            handle.send(ServerMessage::ChestClosed);
            // A mod told the chest was opened is told it was shut, or the
            // corpse stands at that chest in its books for ever.
            // ...and the lid comes down, or a chest stands open over a body.
            if let Some(at) = was_at_chest {
                container_closed(ctx, handle.id, at);
                tell_chest_lid(ctx, at);
            }
            // Before `Died`, and that ordering is the whole of what the
            // client sees: the pack is already in the world by the time
            // the death screen goes up, so the empty inventory that
            // arrives with it is the truth rather than a state the
            // client has to be corrected out of a moment later.
            leave_corpse(ctx, handle);
            handle.send(ServerMessage::Died {
                cause: cause.clone(),
            });
            if ctx.options.logging {
                say!(ctx.admin.log, "[survival] {} {cause}", handle.username);
            }
            // Everyone hears about it. Deaths are the most interesting
            // thing that happens on a small server. **As a code, not as
            // English** (`notice::Said::death`): this was the last line
            // of the server's own voice that reached the chat untranslated.
            ctx.registry.broadcast(ServerMessage::Said {
                said: primitive_shared::notice::Said::death(&handle.username, &cause),
                to_log: true,
            });
            fire_plugin_hook(
                ctx,
                "on_death",
                vec![
                    plugins::Value::Int(handle.id as i64),
                    plugins::Value::Text(cause),
                ],
                None,
            );
        }
    }
}

/// Pushes the inventory to its owner, if it has changed.
///
/// A snapshot rather than a delta: forty slots is under half a kilobyte,
/// and a snapshot cannot drift out of step with the server the way a
/// stream of deltas can after one dropped message.
pub(crate) fn send_inventory(handle: &Arc<players::PlayerHandle>) {
    // **What was held is noted here, because this is the one door.** A
    // pick-up, a craft, a chest emptied into the pack, a mod's gift: every
    // change to a pack leaves the server through this function, so a
    // kind noted here is a kind noted whatever put it there -- and a
    // hook in each of those paths would be a recipe book with a hole
    // wherever somebody added a path and forgot. See `discovery`.
    let (inventory, learned) = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if !state.inventory_dirty {
            return;
        }
        state.inventory_dirty = false;
        let inventory = state.inventory.clone();
        let learned = state
            .discovered
            .note_inventory(&inventory)
            .then(|| state.discovered.kinds().to_vec());
        (inventory, learned)
    };
    // **A snapshot the queue refused is still owed.** The flag was taken
    // down above, under the lock, and a send refused by a full queue
    // (`PlayerHandle::send`) used to leave it down: the client went on
    // drawing the pack it had, and nothing ever told it otherwise until the
    // pack happened to change again. That was a block of earth in the hand
    // that the server had already spent -- set down once, the snapshot
    // saying so lost behind a queue full of chunks, and the second try
    // answered "you are not carrying that" about a block the bar still
    // showed. Put back up, the tick sends it again (`resend_owed`) as soon
    // as there is room.
    if !handle.send(ServerMessage::InventoryState { inventory }) {
        handle.state.lock().unwrap_or_else(|e| e.into_inner()).inventory_dirty = true;
    }
    if let Some(kinds) = learned {
        handle.send(ServerMessage::Discovered { kinds });
    }
}

/// **Everything a client is owed, sent again.** Once a tick, for every
/// player whose queue has room: what a full queue refused (`net::owed`), and
/// the pack and the clothes whose flags `send_inventory` and `send_equipment`
/// left up. This is what makes a refusal a delay rather than a loss.
///
/// **In the order a client needs them**: the cells first, because a pack
/// that arrives ahead of the block it was spent on is a pack drawn against
/// the wrong world; then where the body is; then the pack and the clothes;
/// then every kept state, in `owed::Slot`'s order.
///
/// Rejected: **sending the pack every few seconds whatever happened.** It
/// would heal the same loss, a few seconds late, and cost a whole pack on
/// the wire for every player every few seconds forever to cover a loss that
/// happens to one of them when their link is full. Rejected too: **a
/// reliable second queue for state.** Every message in the one queue keeps
/// its order with the rest -- a pack arriving ahead of the block update that
/// spent from it is a pack drawn against the wrong world for a frame -- and
/// two queues would have to be ordered against each other by hand.
pub(crate) fn resend_owed(ctx: &Arc<Context>, handles: &[Arc<players::PlayerHandle>]) {
    for handle in handles {
        // Not into a queue that is still full: the try would only be
        // refused again and counted against the player as one more drop
        // (`slow_client_drop_threshold`), and a client that is behind
        // would be pushed toward the kick by the very thing that is
        // trying to help it.
        if handle.room() == 0 {
            continue;
        }
        if handle.owes() {
            resend_owed_cells(ctx, handle);
            resend_owed_correction(handle);
        }
        send_inventory(handle);
        send_equipment(handle);
        if handle.owes_kept() {
            let (at_station, loaded) = {
                let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                (state.station.is_some(), state.loaded_chunks.clone())
            };
            handle.resend_kept(|slot| match (slot, slot.cell()) {
                (crate::net::owed::Slot::Station, _) => at_station,
                (_, Some(cell)) => loaded.contains(&ChunkPos::from_global(cell.0, cell.2).0),
                _ => true,
            });
        }
    }
}

/// **The cells a client missed, as the world has them now** -- not as the
/// lost messages had them, which may be two changes old. Only for chunks the
/// client still holds: one it let go of comes back whole when it is asked
/// for again.
fn resend_owed_cells(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>) {
    let cells = handle.take_owed_cells();
    if cells.is_empty() {
        return;
    }
    let loaded = handle.state.lock().unwrap_or_else(|e| e.into_inner()).loaded_chunks.clone();
    let changes: Vec<BlockChange> = cells
        .into_iter()
        .filter(|&(x, _, z)| loaded.contains(&ChunkPos::from_global(x, z).0))
        .filter_map(|(x, y, z)| {
            let block_id = ctx.world.cached_block(x, y, z)?;
            Some(BlockChange { global_x: x, global_y: y, global_z: z, block_id })
        })
        .collect();
    // ...and the water the holders among them hold (`held`), behind the
    // blocks that say they are holders: a patch a chunk, every level as the
    // world has it now.
    let mut held: std::collections::HashMap<ChunkPos, Vec<(u32, u8)>> = std::collections::HashMap::new();
    for change in changes.iter().filter(|c| primitive_shared::held::holds(c.block_id)) {
        let (x, y, z) = (change.global_x, change.global_y, change.global_z);
        let (pos, lx, lz) = ChunkPos::from_global(x, z);
        let level = ctx.world.held_water(x, y, z).unwrap_or(0);
        held.entry(pos).or_default().push((primitive_shared::types::Chunk::index(lx, y as usize, lz) as u32, level));
    }
    send_owed_cells(handle, &changes);
    for (chunk, cells) in held {
        if !handle.send(ServerMessage::HeldWater { chunk, cells, whole: false }) {
            break;
        }
    }
}

/// The owed cells in batches, stopping at the first the queue refuses.
///
/// **What was not tried is owed again.** A refusal of a batch is noted by
/// the send itself, cell by cell -- but the batches after it were taken out
/// of the ledger with the rest and never sent, and they used to be dropped
/// there: a queue with room for one batch of a long backlog sent that one
/// and lost the others, and the blocks on that player's screen stayed what
/// they were. Not sent into the full queue either: every refusal is counted
/// against the player (`slow_client_drop_threshold`).
pub(crate) fn send_owed_cells(handle: &Arc<players::PlayerHandle>, changes: &[BlockChange]) {
    let mut batches = changes.chunks(OWED_CELLS_A_MESSAGE);
    for batch in batches.by_ref() {
        if !handle.send(ServerMessage::BlockUpdates(batch.to_vec())) {
            break;
        }
    }
    let rest: Vec<BlockChange> = batches.flatten().copied().collect();
    if !rest.is_empty() {
        handle.owe_again(ServerMessage::BlockUpdates(rest));
    }
}

/// How many cells one message sent again carries: a few tens of kilobytes,
/// so that a storm of falling sand owed to a client is a handful of messages
/// and not one that holds its writer up.
const OWED_CELLS_A_MESSAGE: usize = 2048;

/// **A correction the client never heard, as where the server has the body
/// now.** Not the place the lost one named: the anticheat may have allowed
/// the player on from it since, and putting them back there would be a
/// second correction for nothing.
fn resend_owed_correction(handle: &Arc<players::PlayerHandle>) {
    let Some(reason) = handle.take_owed_correction() else {
        return;
    };
    let at = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let at = state.position;
        // `teleport`'s two, for its reasons: the anticheat judges from here,
        // and a correction is not a fall.
        state.anticheat.reset_to(at);
        state.vitals.clear_fall();
        at
    };
    handle.send(ServerMessage::PositionCorrection { x: at.0, y: at.1, z: at.2, reason });
}

/// Tells a player everything they have held. On join; after that
/// `send_inventory` sends it whenever it grows.
pub(crate) fn send_discovered(handle: &Arc<players::PlayerHandle>) {
    let kinds = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.discovered.kinds().to_vec()
    };
    handle.send(ServerMessage::Discovered { kinds });
}

/// Pulls down anything that was standing on a cell which has just
/// stopped being able to hold it, and says what changed.
///
/// Worldgen refuses to *plant* grass on rock or a cactus on soil (see
/// `types::can_grow_on`), but nothing enforced that afterwards: mine the
/// dirt out from under a tuft and it stayed exactly where it was,
/// hanging in the air with daylight under it. The same went for a sand
/// column collapsing beneath a cactus, which is the commonest way it
/// happened, since sand is the one thing that falls.
///
/// Cascading matters as much as the first step. A cactus is a stack, and
/// removing the sand under it has to take the whole plant, not the
/// bottom segment -- so each cell that is emptied becomes the new ground
/// for the one above it, which is then asked the same question.
///
/// Returns the changes rather than broadcasting them, because the two
/// callers have different ideas about batching: a player's edit sends
/// one message per cell, the falling-block simulation groups a tick's
/// worth by chunk.
pub(crate) fn collapse_unsupported(
    ctx: &Arc<Context>,
    x: i32,
    y: i32,
    z: i32,
) -> Vec<BlockChange> {
    use primitive_shared::types::{BLOCK_AIR, CHUNK_SIZE_Y};

    let mut broken = Vec::new();
    let Some(ground) = ctx.world.cached_block(x, y, z) else {
        return broken; // the chunk is not loaded; nothing to decide
    };

    // The run of plants standing on this cell, read before anything is
    // changed. Stops at the first thing that is not one, which is
    // usually the very first cell.
    let mut column = Vec::new();
    for level in (y + 1)..CHUNK_SIZE_Y as i32 {
        match ctx.world.cached_block(x, level, z) {
            Some(block) if primitive_shared::types::needs_support(block) => {
                column.push(block)
            }
            _ => break,
        }
    }

    for (offset, block) in column
        .iter()
        .copied()
        .take(unsupported_run(ground, &column))
        .enumerate()
    {
        let level = y + 1 + offset as i32;
        // **Only what is still there.** The column was read before anything
        // changed, and the partner of a half taken below -- a door's top, a
        // standing torch's flame -- has already gone with it
        // (`break_bed_partner`): writing air over that air paid the thing out
        // a second time, so a door whose floor was dug out dropped two doors.
        //
        // ...and only what is still there *at the write* (`World::replace_block`):
        // two breaks under one plant in the same instant each read it, each
        // found it unsupported, and each dropped it.
        if ctx.world.cached_block(x, level, z) != Some(block) {
            continue;
        }
        if !ctx.world.replace_block(x, level, z, block, BLOCK_AIR) {
            break;
        }
        spawn_block_drop(ctx, block, (x, level, z));
        // The half of a bed whose floor went takes the other half, which
        // still has one: a bed hanging half off a ledge is not a bed.
        // Broadcast by `break_bed_partner` itself, because the other half
        // may be in the next chunk and `broken` goes to this one's players.
        break_bed_partner(ctx, (x, level, z), block);
        broken.push(BlockChange {
            global_x: x,
            global_y: level,
            global_z: z,
            block_id: BLOCK_AIR,
        });
    }

    // **And a thing that stands on it, once there is nothing under its feet**
    // ("кровать и другие модели можно заставить левитировать"). A bed, a
    // table, a chest or a barrel does not `needs_support` -- a cube is
    // placeable anywhere, and they are cubes to that rule -- so the floor dug
    // out from under one left it standing on air. Lowered by a bite it
    // follows the top down (`geometry::standing_rest` reads the ground
    // again); with no box under it at all it comes down, as a plant does,
    // and a bed takes its other half with it (`break_bed_partner`).
    //
    // Only when the ground is not something a body could stand on: asked as
    // "no level top" (`standing_drop`) it would also take down a rack's
    // upper row whenever its lower row changed, which is the same rack, and
    // a chest stood on a table, which has legs under it.
    if !primitive_shared::types::is_collidable(ground) {
        if let Some(block) = ctx.world.cached_block(x, y + 1, z) {
            // Over the model that was read, for the run's reason above.
            if primitive_shared::types::is_standing_model(block) && ctx.world.replace_block(x, y + 1, z, block, BLOCK_AIR) {
                // A chest's or a barrel's goods on the floor, as a player's
                // break spills them: the drop below is only the box.
                if primitive_shared::blocks::definition(block).container {
                    spill_chest(ctx, (x, y + 1, z));
                }
                spawn_block_drop(ctx, block, (x, y + 1, z));
                break_bed_partner(ctx, (x, y + 1, z), block);
                broken.push(BlockChange { global_x: x, global_y: y + 1, global_z: z, block_id: BLOCK_AIR });
            }
        }
    }

    // **And the shelves growing out of its sides.**
    //
    // The run above walks straight up, which is where every other
    // supported block in this world lives. A bracket fungus is held by
    // the cell *beside* it (see `types::support_at`), so felling a
    // trunk left its brackets hanging in the air -- the exact fault
    // this function was written to stop, in the one direction it could
    // not see.
    //
    // One ring and no cascade: a bracket holds nothing up, so nothing
    // comes down with it.
    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        let (nx, nz) = (x + dx, z + dz);
        let Some(block) = ctx.world.cached_block(nx, y, nz) else {
            continue;
        };
        if !primitive_shared::types::needs_support(block) {
            continue;
        }
        let (sx, sy, sz) = primitive_shared::types::support_at(block);
        if (nx + sx, y + sy, nz + sz) != (x, y, z) {
            continue; // held by something else, or held from below
        }
        if primitive_shared::types::can_grow_on(block, ground) {
            continue; // whatever is there now still holds it
        }
        if !ctx.world.replace_block(nx, y, nz, block, BLOCK_AIR) {
            continue;
        }
        spawn_block_drop(ctx, block, (nx, y, nz));
        broken.push(BlockChange {
            global_x: nx,
            global_y: y,
            global_z: nz,
            block_id: BLOCK_AIR,
        });
    }

    // **And what hangs under it, all the way down.** Hanging moss, a bine of
    // hop and a stalactite are held by the cell *above* them
    // (`types::support_at`), and the run up from this cell could not see
    // them: a leaf broken out of a crown left its moss hanging from the sky,
    // and a bine of hop four cells long would have lost only its top. Each
    // cell that lets go is the ceiling of the one under it, the cascade the
    // run up keeps.
    let mut ceiling = ground;
    for level in (1..y).rev() {
        let Some(block) = ctx.world.cached_block(x, level, z) else { break };
        if !primitive_shared::types::needs_support(block)
            || primitive_shared::types::support_at(block) != (0, 1, 0)
            || primitive_shared::types::can_grow_on(block, ceiling)
        {
            break;
        }
        if !ctx.world.replace_block(x, level, z, block, BLOCK_AIR) {
            break;
        }
        spawn_block_drop(ctx, block, (x, level, z));
        broken.push(BlockChange { global_x: x, global_y: level, global_z: z, block_id: BLOCK_AIR });
        ceiling = BLOCK_AIR;
    }

    // **And a wild hive stuck to it.** A hive is held by the trunk beside it
    // and by nothing under it (`types::hive_side`), so neither the run up nor
    // the ring above -- which asks `needs_support`, and a hive is not propped,
    // for the reason `felling::take_the_hives` gives -- took one: a log cut
    // out of a standing trunk at the hive's height left the comb hanging in
    // the air. What it held comes down where it hung, as a felled tree's does.
    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        let (nx, nz) = (x + dx, z + dz);
        let Some(block) = ctx.world.cached_block(nx, y, nz) else { continue };
        if primitive_shared::types::block_kind(block) != primitive_shared::types::BLOCK_WILD_HIVE {
            continue;
        }
        if primitive_shared::types::hive_side(block).step() != (-dx, -dz) || felling::is_wood(ground) {
            continue;
        }
        if !ctx.world.replace_block(nx, y, nz, block, BLOCK_AIR) {
            continue;
        }
        spawn_block_drop(ctx, block, (nx, y, nz));
        broken.push(BlockChange { global_x: nx, global_y: y, global_z: nz, block_id: BLOCK_AIR });
    }
    broken
}

/// `changes`, and whatever stood on any of them and no longer can
/// (`collapse_unsupported`), for a pass that writes the world on its own
/// clock rather than through an edit or the mechanics' step.
///
/// **Why the water's other writers need it**: a lily pad is held up by the
/// whole cell of water under it (`types::floats_on_water`), and the flow's
/// own step already lets go of one as it drains the pond -- its changes go
/// through `collapse_unsupported` in the tick. The drought that takes a
/// swamp's pool down an eighth a look, a spill soaking away and the frost
/// that closes a pool under a lid wrote the same cell and told nobody what
/// lay on it, so a pad stayed where the water had been: "кувшинки остаются
/// в воздухе если воду слить". One read up from each changed cell, and only
/// for those passes' few cells a second.
pub(crate) fn with_what_let_go(ctx: &Arc<Context>, mut changes: Vec<BlockChange>) -> Vec<BlockChange> {
    let mut fallen = Vec::new();
    for change in &changes {
        fallen.extend(collapse_unsupported(ctx, change.global_x, change.global_y, change.global_z));
    }
    changes.extend(fallen);
    changes
}

/// How many of `column` -- the cells stacked directly above a support --
/// come down when that support becomes `ground`.
///
/// Pure, so the cascade can be checked without a world. The cascade is
/// the part worth checking: each cell that empties becomes the ground
/// for the one above it, which is what takes a whole cactus rather than
/// its bottom segment.
pub(crate) fn unsupported_run(
    ground: primitive_shared::types::BlockId,
    column: &[primitive_shared::types::BlockId],
) -> usize {
    use primitive_shared::types::{can_grow_on, support_at, BLOCK_AIR};

    let mut under = ground;
    let mut count = 0;
    for &block in column {
        // **Only what stands on the cell under it.** A bine of hop, hanging
        // moss and a stalactite are held from above (`types::support_at`), so
        // the cell under one is not its ground and air there takes nothing
        // away from it. Asked about the air anyway, a bine was told it could
        // not grow on air -- which it cannot, from *below* -- and the whole
        // of it came down when its lowest cell was cut ("если сломать нижний
        // кусок лианы, падает вся лиана"). What hangs from the cell that went
        // is the run down's business (`collapse_unsupported`), and a thing
        // held from the side is the ring's; the run up stops at either, as
        // it stops at anything that holds itself up.
        if support_at(block) != (0, -1, 0) || can_grow_on(block, under) {
            break;
        }
        count += 1;
        under = BLOCK_AIR;
    }
    count
}

/// Puts what a broken block yields on the ground where it was.
/// Tells every registered mechanic that a cell changed.
///
/// Beside the falling-sand notification rather than inside it: sand is
/// not a mechanic that happens to be registered, it is a field the
/// entity replication path reads directly, and folding the two together
/// would mean the tick loop could no longer ask it what is in the air.
/// One extra uncontended lock on an edit, and nothing at all when
/// nothing is registered.
pub(crate) fn notify_mechanics(ctx: &Arc<Context>, x: i32, y: i32, z: i32) {
    {
        let mut mechanics = ctx.mechanics.lock().unwrap_or_else(|e| e.into_inner());
        if !mechanics.is_empty() {
            mechanics.on_block_changed(x, y, z);
        }
    }
    // The two that keep their own fields rather than living in the
    // registry (see `Context::fires`). They are notified through this
    // one function anyway, so that every edit path -- the player's, the
    // falling sand's, the water's -- reaches all of them or none.
    ctx.fires
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .on_block_changed(x, y, z);
    ctx.growth
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .on_block_changed(x, y, z);
    ctx.carrion
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .on_block_changed(x, y, z);
    ctx.fishing
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .on_block_changed(x, y, z);
    ctx.pits
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .on_block_changed(x, y, z);
    ctx.wildfire
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .on_block_changed(x, y, z);
    // ...and the ground, which looks up from every cell dug for a roof at
    // the edge of what it holds (`logic::upheaval`). A push.
    ctx.upheaval
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .on_block_changed(x, y, z);
}

/// A quake at a column, now: the rumble to everybody in reach, and the
/// shaking twelve seconds later (`Upheaval::start_quake`). What `/quake` and
/// the scenarios call.
pub(crate) fn quake_at(ctx: &Arc<Context>, epicentre: (i32, i32), strength: f32) {
    let handles = ctx.registry.handles();
    let around = cells_of(&handles);
    let world = Arc::clone(&ctx.world);
    let height = |x: i32, z: i32| world.height_at(x, z);
    let edited = |x: i32, y: i32, z: i32| world.is_edited(x, y, z);
    let ground = crate::logic::upheaval::Ground { world: &*ctx.world, height: &height, edited: &edited };
    let outcome = ctx.upheaval.lock().unwrap_or_else(|e| e.into_inner()).start_quake(
        &ground,
        &around,
        epicentre,
        strength,
        ctx.clock.world_days(),
        ctx.clock.day_length_seconds,
    );
    announce_upheaval(ctx, &handles, outcome);
}

/// Where everybody is, as cells, for the passes that look round them.
fn cells_of(handles: &[Arc<players::PlayerHandle>]) -> Vec<(i32, i32, i32)> {
    handles
        .iter()
        .map(|handle| {
            let (x, y, z) = handle.state.lock().unwrap_or_else(|e| e.into_inner()).position;
            (
                x.floor() as i32,
                (y.floor() as i32).clamp(0, primitive_shared::types::CHUNK_SIZE_Y as i32 - 1),
                z.floor() as i32,
            )
        })
        .collect()
}

/// One look of `logic::upheaval`, and what it did sent on (`announce_upheaval`).
///
/// The upheaval's lock and the falling blocks' are taken together and let
/// go before anything is announced, for `step_wildfire`'s reason: telling
/// the mechanics reaches the upheaval's own lock again (`notify_mechanics`).
pub(crate) fn step_upheaval(ctx: &Arc<Context>, handles: &[Arc<players::PlayerHandle>], seconds: f32) {
    let around = cells_of(handles);
    let weather = ctx.sky.lock().unwrap_or_else(|e| e.into_inner()).weather();
    let world = Arc::clone(&ctx.world);
    let height = |x: i32, z: i32| world.height_at(x, z);
    let edited = |x: i32, y: i32, z: i32| world.is_edited(x, y, z);
    let ground = crate::logic::upheaval::Ground { world: &*ctx.world, height: &height, edited: &edited };
    let outcome = {
        let mut upheaval = ctx.upheaval.lock().unwrap_or_else(|e| e.into_inner());
        let mut falling = ctx.falling.lock().unwrap_or_else(|e| e.into_inner());
        upheaval.pass(
            &ground,
            &mut falling,
            &around,
            ctx.settings.view_distance_chunks,
            ctx.clock.world_days(),
            weather,
            ctx.clock.day_length_seconds,
            seconds,
        )
    };
    announce_upheaval(ctx, handles, outcome);
}

/// What an upheaval's look did, sent on: the cells that moved to everybody,
/// the mechanics told of each (the water above all, which may have a new
/// hole to run into), the plants on a cell that went let go of, and the
/// warnings and the shaking to whoever is in reach of them, at the strength
/// they feel (`upheaval::for_listener`).
pub(crate) fn announce_upheaval(
    ctx: &Arc<Context>,
    handles: &[Arc<players::PlayerHandle>],
    outcome: crate::logic::upheaval::Outcome,
) {
    let mut changes = outcome.changes;
    let mut fallen = Vec::new();
    for change in &changes {
        notify_mechanics(ctx, change.global_x, change.global_y, change.global_z);
        fallen.extend(collapse_unsupported(ctx, change.global_x, change.global_y, change.global_z));
    }
    changes.extend(fallen);
    broadcast_changes(ctx, changes);
    if outcome.told.is_empty() {
        return;
    }
    for handle in handles {
        let (x, y, z) = handle.state.lock().unwrap_or_else(|e| e.into_inner()).position;
        for told in &outcome.told {
            // The listener's copy beside what moved, on a planet: a quake a
            // stride over the date line is felt as a stride, not a lap.
            let x = ctx.world.wrap().near(x, f64::from(told.at.0));
            let listener = (x as f32, y as f32, z as f32);
            if let Some(felt) = crate::logic::upheaval::for_listener(told, listener) {
                handle.send(ServerMessage::Upheaval { told: felt });
            }
        }
    }
    if ctx.options.logging {
        for told in outcome.told.iter().filter(|t| t.stage == primitive_shared::upheaval::Stage::Event) {
            say!(ctx.admin.log, "[ground] {} at {:.0} {:.0} {:.0}", told.kind.name(), told.at.0, told.at.1, told.at.2);
        }
    }
}

/// One pass of `logic::drought` round everybody, and a notice to each
/// player whose stage of a drought has changed under them: the signs, the
/// drought proper, and its breaking -- the last only to somebody who was
/// told it had begun, so a player walking out of a dry country into a wet
/// one is told it broke, which for them it has.
pub(crate) fn step_drought(
    ctx: &Arc<Context>,
    handles: &[Arc<players::PlayerHandle>],
    land: &mut crate::logic::drought::DroughtLand,
    told: &mut std::collections::HashMap<PlayerId, primitive_shared::drought::Stage>,
) {
    use primitive_shared::drought::Stage;
    use primitive_shared::notice::Notice;
    let around = cells_of(handles);
    let weather = ctx.sky.lock().unwrap_or_else(|e| e.into_inner()).weather();
    let world = Arc::clone(&ctx.world);
    let changes = land.pass(&*ctx.world, &around, weather, |x, z| Some(world.biome_at(x, z)));
    for change in &changes {
        notify_mechanics(ctx, change.global_x, change.global_y, change.global_z);
    }
    // A pool going down an eighth lets go of the pads on it.
    broadcast_changes(ctx, with_what_let_go(ctx, changes));

    told.retain(|id, _| handles.iter().any(|h| h.id == *id));
    for handle in handles {
        let (x, y, z) = handle.state.lock().unwrap_or_else(|e| e.into_inner()).position;
        let now = crate::logic::drought::stage_here(&*ctx.world, (x as f32, y as f32, z as f32));
        let before = told.get(&handle.id).copied().unwrap_or(Stage::None);
        if now == before {
            continue;
        }
        let notice = match (before, now) {
            (Stage::None, Stage::Signs) => Some(Notice::DroughtSigns),
            (_, Stage::Drought) => Some(Notice::DroughtBites),
            (Stage::Signs | Stage::Drought, Stage::None) => Some(Notice::DroughtBroke),
            _ => None,
        };
        told.insert(handle.id, now);
        if let Some(what) = notice {
            handle.send(ServerMessage::Notice { what });
        }
    }
}

/// What this player has burning within reach to work at.
///
/// What `crafting::Station` asks, answered against the server's own copy
/// of where the player is and its own map of what is alight. A client
/// that decided this for itself would be a client that smelts bronze in
/// a meadow.
///
/// The *kind* of each fire comes from the world rather than from the
/// fire map, which stores positions and fuel and has never needed to
/// know what it is burning in. One block lookup per nearby fire, on a
/// path taken once per craft.
pub(crate) fn heat_within_reach(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
) -> primitive_shared::crafting::Heat {
    use primitive_shared::types::{block_kind, BLOCK_BLOOMERY_LIT, BLOCK_KILN_LIT};
    let feet = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.position
    };
    let near: Vec<(i32, i32, i32)> = ctx
        .fires
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .within(primitive_shared::geometry::narrow(feet), primitive_shared::types::FIRE_WORKING_RANGE)
        .collect();
    let mut heat = primitive_shared::crafting::Heat::NONE;
    for (x, y, z) in near {
        match ctx.world.cached_block(x, y, z) {
            Some(block) if block_kind(block) == BLOCK_KILN_LIT => heat.kiln = true,
            Some(block) if block_kind(block) == BLOCK_BLOOMERY_LIT => heat.bloomery = true,
            // A cell the server has burning but cannot read is counted
            // as an ordinary fire rather than as nothing: the fire map
            // is the authority on *whether* something is alight, and
            // downgrading a kiln to a campfire refuses a craft where
            // guessing the other way would allow one.
            _ => heat.fire = true,
        }
    }
    // **The workshops are looked for in the world, not in a map.** A fire
    // map exists because fires burn down and have to be ticked; a bench
    // just stands there, and an index of benches would be one more thing
    // to keep in step with every block a player places or breaks, for a
    // question asked once per craft. A cube of cells the range across is
    // a few hundred cached lookups, and the same cube `fire_within_reach`
    // scans on the client -- centre of the cell, from the feet -- so a row
    // the menu offers is a row this allows.
    let range = primitive_shared::types::FIRE_WORKING_RANGE;
    let reach = range.ceil() as i32;
    let (fx, fy, fz) = (feet.0.floor() as i32, feet.1.floor() as i32, feet.2.floor() as i32);
    for dy in -reach..=reach {
        for dz in -reach..=reach {
            for dx in -reach..=reach {
                let (x, y, z) = (fx + dx, fy + dy, fz + dz);
                let Some(station) = ctx.world.cached_block(x, y, z).and_then(primitive_shared::crafting::Station::of_workshop)
                else {
                    continue;
                };
                // Widened through a generic rather than a cast, so the sum is the
                // same whether a position is kept in `f32` or in `f64`.
                fn wide<T: Into<f64>>(v: T) -> f64 {
                    v.into()
                }
                let (ox, oy, oz) = (f64::from(x) + 0.5 - wide(feet.0), f64::from(y) + 0.5 - wide(feet.1), f64::from(z) + 0.5 - wide(feet.2));
                if ox * ox + oy * oy + oz * oz <= f64::from(range * range) {
                    heat = heat.with_workshop(station);
                }
            }
        }
    }
    heat
}

/// Runs a recipe against a player's pack, up to `times`, and answers how
/// many came out.
///
/// **One path for both callers.** A player's `Craft` message and a mod's
/// `CraftingApi::craft` used to be able to diverge -- there was only
/// one, inline in the connection loop, and the mod API had no way in at
/// all -- and the day they diverged would be the day a mod could smelt
/// bronze in a meadow while a player could not. What is shared is the
/// whole of it: the fire is checked against the *server's* idea of where
/// the player is standing, `ItemCrafted` is asked first and may refuse,
/// and the new pack goes out.
///
/// `times` is bounded by the caller. The connection loop caps what a
/// client may ask for; a mod is native code in this process and is not
/// second-guessed, on the same reasoning `CoreApi::run_command` runs at
/// operator permission.
/// The state the player is in, as `quality` wants it.
///
/// **One place, because there are two benches.** The crafting screen and
/// the anvil both judge a piece out of the same person, and two readings
/// of "how tired are they" that drifted apart would be two mechanics
/// wearing one name. `accuracy` is `None` for every row that has no
/// marker to hit, which is nearly all of them.
fn maker_of(
    state: &net::players::PlayerRuntime,
    at_station: bool,
    tool: f32,
    accuracy: Option<f32>,
) -> primitive_shared::quality::Maker {
    primitive_shared::quality::Maker {
        fatigue: state.vitals.felt_fatigue(),
        comfort: state.vitals.comfort_level(),
        health: (state.vitals.health() / logic::survival::MAX_HEALTH).clamp(0.0, 1.0),
        // The bar the other way up: `nourishment_fraction` is 1 when full
        // and `Maker::hunger` is 1 when empty.
        hunger: 1.0 - state.vitals.nourishment_fraction(),
        at_station,
        tool,
        accuracy,
    }
}

pub(crate) fn craft_for(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    index: usize,
    times: u32,
) -> Crafts {
    use primitive_shared::crafting::{Attempt, Crafted};

    let Some(recipe) = primitive_shared::crafting::recipe(index) else {
        return Crafts::NONE;
    };
    // Whether there is a fire within reach, asked once before the loop
    // and with the player's own lock not yet taken -- `heat_within_reach`
    // takes the fires and then the player, and the reverse order here
    // would be the deadlock that only happens on a busy server.
    let heat = heat_within_reach(ctx, handle);
    // ...and the mods, asked once for the same reason: a hook fired per
    // repetition would be a hook fired sixty-four times for one click.
    if !item_crafted(ctx, handle.id, index, recipe.output.0, recipe.output.1) {
        return Crafts::NONE;
    }
    // ...and the owner's rules (`game::rules::may_craft`), after the mods and
    // only for a craft the game itself would run: a rule's reason shown for
    // what was really an empty pack or the wrong fire would be the wrong
    // words. Before anything is spent, with nothing locked. `told`, so the
    // caller does not say "cannot make that" over the rule's own reason.
    let ready = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        primitive_shared::crafting::feasibility(&state.inventory, recipe, heat).is_ready()
    };
    if ready {
        if let Some(why) = game::rules::may_craft(ctx, handle, recipe, times) {
            game::rules::tell_refused(handle, &why);
            return Crafts { told: true, ..Crafts::NONE };
        }
    }
    // **The knapping die, rolled here and nowhere else.** The recipe
    // table says how often a blow shatters the nodule (`Recipe::failure`)
    // and the pure `craft` is told the outcome rather than rolling it --
    // the shared crate has no random source, on purpose, because the
    // client has a copy of the table and a client that could roll would
    // be a client that could re-roll. One generator per click rather
    // than one per repetition: `from_clock` mixes a counter into the
    // nanoseconds, but sixty-four seeds taken in the same microsecond are
    // sixty-four seeds a step apart, and one stream is the honest shape.
    let mut dice = logic::rng::Rng::from_clock();
    let crafts = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        // **One judgement for the click, not one per repetition.** The
        // first cut rolled inside the loop, on the argument that eight
        // blades are eight separate things -- and they are, but two of
        // them at different qualities do not stack (`quality`), so a
        // click for sixty-four blades made sixty-four one-item stacks,
        // overflowed a forty-square pack and dropped the rest on the
        // floor. `knapping_on_the_server_shatters_some_of_the_flint`
        // counted eighty-seven blades where a hundred and thirty-five
        // blows had landed, which is how that was found.
        //
        // The honest reading is also the cheap one: a batch is one
        // sitting, by one person, in one state, with one hand. The roll
        // still varies from click to click, which is where the spread
        // was ever going to be felt.
        //
        // The maker is read once for the same reason, before anything is
        // spent: the tool this row is worked with wears as the batch goes
        // (`craft_made`), and re-reading would make the last blade of a
        // long run worse for work the same run did.
        let maker = maker_of(
            &state,
            !recipe.station.is_hearth(),
            primitive_shared::crafting::tool_goodness(&state.inventory, recipe),
            None,
        );
        let quality = maker.judge(dice.range(0.0, 1.0));
        let mut crafts = Crafts::NONE;
        for _ in 0..times {
            let attempt = if dice.chance(recipe.failure) {
                Attempt::Fails
            } else {
                Attempt::Succeeds
            };
            match primitive_shared::crafting::craft_made(
                &mut state.inventory,
                recipe,
                heat,
                attempt,
                quality,
            ) {
                Crafted::Made => crafts.made += 1,
                // A shattered nodule spent its flakes and the loop goes
                // on: the player asked for eight blades and the honest
                // answer to that is "here are the five that did not
                // break", not a stop at the first one that did.
                Crafted::Failed => crafts.failed += 1,
                Crafted::Refused => break,
            }
        }
        state.inventory_dirty |= crafts.ran() > 0;
        crafts
    };
    if crafts.ran() > 0 {
        send_inventory(handle);
        refresh_carried_weight(handle);
    }
    if crafts.made > 0 {
        game::rules::crafted(ctx, handle, recipe, crafts.made);
    }
    if crafts.failed > 0 {
        // Told in words, because the pack shows only that the flakes are
        // gone, and flakes that vanish without a blade look like a bug
        // rather than a bad blow. The same channel every other refusal
        // uses, so it lands in the same place on the screen.
        use primitive_shared::notice::{Notice, Said};
        if crafts.failed == 1 {
            handle.send(ServerMessage::Notice { what: Notice::FlintShattered });
        } else {
            handle.send(ServerMessage::Said {
                said: Said::new(Notice::FlintsShattered, &[crafts.failed]),
                to_log: false,
            });
        }
    }
    crafts
}

/// What a run of `craft_for` did: how many came out, and how many
/// attempts spent their flint on nothing.
///
/// Two numbers rather than the one this used to return, because the
/// callers ask different questions of them. The connection loop says
/// "cannot make that" only when *nothing ran* -- a click that shattered
/// a nodule ran, and telling the player it could not be made on top of
/// telling them it broke is two messages for one blow. A mod's
/// `CraftingApi::craft` reports what was *made*, and a shattered nodule
/// is not a thing made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Crafts {
    pub made: u32,
    pub failed: u32,
    /// Nothing ran, and the player has already been told why -- an owner's
    /// rule refused it (`game::rules::may_craft`) with words of its own.
    pub told: bool,
}

impl Crafts {
    pub const NONE: Crafts = Crafts { made: 0, failed: 0, told: false };

    /// Attempts that spent their inputs, whichever way they went.
    pub fn ran(self) -> u32 {
        self.made + self.failed
    }
}

/// Whether the head of a player standing at `feet` is under water.
///
/// **Extracted so there is one answer to it.** The tick loop asks this
/// to run the breath clock and `PlayersApi::is_submerged` asks it for a
/// mod, and two copies of the rule would be two copies of the twelve per
/// cent at the top of a full cell that is water and does not look like
/// it -- which is the part that took a player drowning on the sea floor
/// to find. See `fluid::covers_with_above`.
pub(crate) fn head_under_water(ctx: &Arc<Context>, feet: (f64, f64, f64)) -> bool {
    head_under_water_at(ctx, feet, primitive_shared::geometry::EYE_HEIGHT)
}

/// `head_under_water` for a head `eye_height` over the feet: a crawling
/// body's is `downed::CRAWL_EYE`, and asking at a standing one is how a
/// downed player lay in shallow water without drowning.
///
/// **The feet in `f64`**, as they are kept: the cell the eye is in is a
/// floor of the position, and an `f32` a few million blocks out -- the far
/// side of an Earth-sized planet -- rounds to the next column as often as
/// not, which is a player drowning in the air beside a pool or breathing
/// under it.
pub(crate) fn head_under_water_at(ctx: &Arc<Context>, feet: (f64, f64, f64), eye_height: f32) -> bool {
    let eye = (feet.0, feet.1 + f64::from(eye_height), feet.2);
    let cell = (
        eye.0.floor() as i32,
        eye.1.floor() as i32,
        eye.2.floor() as i32,
    );
    ctx.world
        .cached_block(cell.0, cell.1, cell.2)
        .is_some_and(|block| {
            let above = ctx
                .world
                .cached_block(cell.0, cell.1 + 1, cell.2)
                .unwrap_or(primitive_shared::types::BLOCK_AIR);
            primitive_shared::fluid::covers_with_above(block, above, (eye.1 - eye.1.floor()) as f32)
        })
}

/// Is the water past the waist of a body standing at `feet`?
///
/// **The line the client's own physics swims at** (`physics::SWIM_DEPTH`,
/// half a body): past it there is more water than legs and a player swims
/// rather than walks, and a figure drawn by a different rule would be a
/// swimmer everybody else sees wading, or a wader they see swimming. Asked
/// at one point, the middle of the body, with the cell over it for the
/// twelve per cent at the top of a full cell (`head_under_water`).
pub(crate) fn waist_in_water(ctx: &Arc<Context>, feet: (f64, f64, f64)) -> bool {
    let waist = feet.1 + f64::from(primitive_shared::geometry::PLAYER_HEIGHT * 0.5);
    let cell = (feet.0.floor() as i32, waist.floor() as i32, feet.2.floor() as i32);
    ctx.world.cached_block(cell.0, cell.1, cell.2).is_some_and(|block| {
        let above = ctx
            .world
            .cached_block(cell.0, cell.1 + 1, cell.2)
            .unwrap_or(primitive_shared::types::BLOCK_AIR);
        primitive_shared::fluid::covers_with_above(block, above, (waist - waist.floor()) as f32)
    })
}

/// Moves the selected hotbar slot, and says so.
///
/// The client's own key press and `PlayersApi::set_selected_slot` come
/// through here together, so a mod watching `HeldSlotChanged` hears its
/// own change as well as the player's -- an event that fired for one and
/// not the other would be an event a mod could not trust.
pub(crate) fn select_slot(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    slot: usize,
) {
    let slot = slot.min(primitive_shared::inventory::HOTBAR_SLOTS - 1);
    let (changed, block) = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let changed = state.selected_slot != slot;
        state.selected_slot = slot;
        (changed, state.inventory.block_in(slot))
    };
    if changed {
        held_slot_changed(ctx, handle.id, slot, block);
    }
}

/// Empties a full jug into the player.
///
/// The empty jug comes back, which is the whole reason a jug is worth
/// making: a mouthful from a river is a mouthful, and a jug is a
/// mouthful you can carry and then keep. Nothing is spent unless the
/// drink actually did something -- a jug emptied at full hydration is an
/// item destroyed, which is the same class of bug as a craft that
/// consumes its ingredients and produces nothing.
fn drink_from_slot(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    slot: usize,
    becomes_empty: primitive_shared::types::BlockId,
) {
    let drank = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.vitals.is_dead() {
            return;
        }
        // Room for the empty one, **before the water is credited**. A
        // pack with no room keeps the full jug rather than losing it --
        // the player is thirsty, not robbed.
        //
        // This used to run *after* `drink`, and the order was the whole
        // bug: `drink` is not a question, it fills the meter. So a
        // player whose pack was full drank the jug, kept the jug, and
        // could click it again -- an unlimited water supply, available
        // exactly when a player is most likely to be carrying a full
        // pack. A slot holding one jug is always fine, because emptying
        // it frees the slot the empty one goes back into.
        let single = state.inventory.count_in(slot) == 1;
        if !single && !state.inventory.has_room_for(becomes_empty, 1) {
            return;
        }
        // **What the jug was filled from**, which it has carried in its
        // own id since it was dipped (see `types::vessel_water`). A jug
        // of pond water is still pond water a week later and in
        // somebody else's chest.
        let kind = primitive_shared::types::vessel_water(
            state.inventory.block_in(slot).unwrap_or(becomes_empty),
        );
        if !state
            .vitals
            .drink_water(kind, primitive_shared::body::JUG_HYDRATION)
        {
            return;
        }
        state.inventory.take_from(slot, 1);
        let left = state.inventory.add(becomes_empty, 1);
        debug_assert_eq!(left, 0, "an emptied jug had nowhere to go");
        state.inventory_dirty = true;
        state.gesture.made(primitive_shared::protocol::Action::Drink);
        true
    };
    if drank {
        send_inventory(handle);
        send_body(handle);
        // Two litres less to carry.
        refresh_carried_weight(handle);
        fire_plugin_hook(
            ctx,
            "on_drink",
            vec![plugins::Value::Int(handle.id as i64)],
            None,
        );
    }
}

/// A right click on a block that was neither a placement nor a chest.
///
/// Fire, water, the hoe, and the knife: strike a spark into a laid
/// hearth, drink from or fill a jug at a river, till turf, and take a
/// cut off a carcass. What happens is decided entirely here, from the
/// block and from what the server believes is in the player's hand --
/// the message carries neither, because a client that could name the
/// *effect* could light a fire with an empty hand, or skin a deer with
/// one.
pub(crate) fn use_block(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    at: (i32, i32, i32),
) {
    use primitive_shared::types::{is_burning, is_hearth, lights_into};

    let (feet, held, _slot, dead) = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        (
            state.position,
            state.inventory.block_in(state.selected_slot),
            state.selected_slot,
            state.vitals.is_dead(),
        )
    };
    if dead {
        return;
    }
    // A hand's reach to a block (`combat::block_within_reach`), the one
    // the client's crosshair offers. It used to be a punch's reach with a
    // punch's margin, which was the same number while a punch reached
    // four and a half; with the punch brought down to three it would have
    // refused the chest the crosshair had just lit. A spear in the hand
    // still does not open a chest from further off: reaching a lever is an
    // arm, not a weapon.
    let centre = (at.0 as f32 + 0.5, at.1 as f32 + 0.5, at.2 as f32 + 0.5);
    if !primitive_shared::combat::block_within_reach(
        (feet.0, feet.1 + f64::from(primitive_shared::geometry::EYE_HEIGHT), feet.2),
        primitive_shared::geometry::wide(centre),
    ) {
        // A door the client has already swung on its own screen is put back
        // the way it really hangs (`swing_door`): refused in silence, the
        // player's door would stay open for them and shut for everyone else.
        unswing_door(ctx, handle, at);
        return;
    }

    let Some(block) = ctx.world.cached_block(at.0, at.1, at.2) else {
        return; // a cell nobody has loaded
    };

    // **An unlit torch at any fire takes the flame from it**, first and
    // whatever the fire is: a hearth, a kiln, a pit kiln or a log pile
    // burning, a burning wall, a standing torch alight
    // (`types::lights_a_torch`). It used to be two branches further down,
    // one for hearths and one for standing torches, and a torch held to a
    // burning house or a firing pit kiln did nothing -- or, at a kiln, fed
    // the kiln. A torch is lit *from* a fire rather than struck: the wad is
    // dry grass, which takes from a flame far more readily than from a
    // spark. Nothing is spent but the wad's forty-five seconds.
    if held.is_some_and(|held| primitive_shared::types::block_kind(held) == primitive_shared::types::BLOCK_TORCH)
        && primitive_shared::types::lights_a_torch(block)
    {
        // A wet wad does not take the flame (`wet`), and says so rather
        // than falling through to feeding the fire with the torch.
        if held.is_some_and(primitive_shared::wet::will_not_light) {
            handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::TorchWet });
            return;
        }
        let (slot, lit) = {
            let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            let slot = state.selected_slot;
            (slot, state.inventory.light_torch(slot, primitive_shared::types::BLOCK_TORCH_LIT))
        };
        if lit {
            held_slot_changed(ctx, handle.id, slot, Some(primitive_shared::types::BLOCK_TORCH_LIT));
        }
        return;
    }

    // ---- the gestures that need nothing in hand ----
    //
    // **These come before the empty-hand guard, and that ordering is the
    // whole of a bug this had.** Everything below the guard needs a
    // *tool*: a hoe to till with, a striker to light a fire with, a jug
    // to fill. Taking leather off a rack and drinking from a river need
    // neither, and a player doing either would naturally have empty
    // hands -- so a guard placed before them meant the answer to "take
    // the leather off" was silence unless you happened to be holding
    // something.

    // **A door swings**, whatever is in the hand: a player carrying boards
    // home opens the door with them in their arms, and a door that wanted an
    // empty hand would be a door that wanted the pack rearranged first. See
    // `swing_door`.
    if primitive_shared::types::is_door(block) {
        if !swing_door(ctx, at, block) {
            unswing_door(ctx, handle, at);
        }
        return;
    }

    // **Not from the ground.** A downed body can drink from the river and
    // strike a spark into the hearth beside it -- those are what the crawl
    // is for -- but it cannot climb into a bed or onto a chair, and letting
    // it would put a body with a clock on it into the one posture that
    // passes the night.
    if (primitive_shared::body::Rest::of(block).is_some() || primitive_shared::types::is_seat(block)) && {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.vitals.is_downed()
    } {
        return;
    }

    // **Lying down**, which needs nothing in hand and belongs up here
    // with the other empty-handed gestures for exactly that reason.
    if let Some(rest) = primitive_shared::body::Rest::of(block) {
        lie_down(ctx, handle, at, rest);
        return;
    }

    // ...and sitting, which is the same gesture at a smaller piece of
    // furniture and is deliberately *not* the same mechanic. Sitting
    // does not pass time and does not lock the player: it is a slow
    // trickle off the tiredness meter while they stay put, which is
    // what somebody at a fire between jobs is doing. See
    // `body::sitting_recovery`. A stool or a chair (`types::is_seat`).
    if primitive_shared::types::is_seat(block) {
        sit_down(ctx, handle, at, block);
        return;
    }

    // **A fish trap with fish in it**, emptied into the pack with whatever
    // is in the hand -- a player coming back to a trap is carrying the day's
    // things, and a trap that wanted an empty hand would be a trap that
    // wanted the pack rearranged first. An empty one says so. See
    // `empty_trap`.
    if primitive_shared::types::block_kind(block) == primitive_shared::types::BLOCK_FISH_TRAP {
        empty_trap(ctx, handle, at, block);
        return;
    }
    // **A snare with a hare in it, or one a fox has robbed**, whatever is in
    // the hand, on the trap's argument: see `tend_snare`.
    if primitive_shared::snare::is_snare(block) {
        tend_snare(ctx, handle, at, block);
        return;
    }
    // **A salt pan**, filled from a jug of the sea or scraped: `tend_pan`.
    if primitive_shared::saltpan::is_pan(block) {
        tend_pan(ctx, handle, at, block);
        return;
    }

    // **A thing set down is taken back**, with whatever is in the hand: the
    // hand that laid a knife on a stone is usually holding the next thing.
    if primitive_shared::types::is_set_down(block) {
        pick_up_set_down(ctx, handle, at);
        return;
    }

    // **Feed into a pot** -- ash, a handful of leaves, withered stalks --
    // aimed at the pot or at what grows in it (`logic::garden::feed_pot`).
    // Before the picking below: a hand holding ash out to a berry bush in a
    // pot is feeding it, and it used to pick the berries. Before the field's
    // ash as well, which asks only about tilled earth and says nothing to a
    // pot.
    if logic::garden::feed_pot(ctx, handle, at, block, held) {
        return;
    }

    // **Apples, picked off the tree by hand.** Up here with the other
    // gestures that need nothing in hand, because an empty hand is exactly
    // what somebody reaching into a tree has.
    // ...and **moss, scraped off a stone or a trunk by an empty hand**
    // (`ground::scraped`): the same take into the pack, what is left the bare
    // block. An empty hand only, so a mossy log still strips under an axe.
    if primitive_shared::types::picks_by_hand(block) || (held.is_none() && primitive_shared::ground::is_mossy(block)) {
        pick_by_hand(ctx, handle, at, block, held);
        return;
    }

    // **A palm, shaken by its trunk**, with the empty hand that shakes a
    // tree. The coconuts hang a trunk's height up, and climbing to pick
    // them is one way; this is the other, and what it costs is where the
    // nut lands -- on the ground under the crown, where it rolls, and on a
    // beach that is sometimes the sea.
    if held.is_none()
        && primitive_shared::types::block_kind(block) == primitive_shared::types::BLOCK_PALM_TRUNK
    {
        shake_palm(ctx, at);
        return;
    }

    // **A barrel**: pour the full jug in hand into it, dip the empty one,
    // or drink from it with nothing in hand. Not water to the world -- the
    // ray stops at its staves -- so it is asked about by name rather than
    // falling into the river below, and it comes before the tool guard
    // because a bare hand is one of the three.
    if primitive_shared::types::is_barrel(block) {
        use_barrel(ctx, handle, at, block, held);
        return;
    }

    // **A raft, launched.** Before the water's own gestures, because a raft
    // in the hand at a lake is not a thirsty player: it is what they carried
    // there. See `rafts::launch`.
    if primitive_shared::types::is_liquid(block)
        && held.is_some_and(|held| {
            primitive_shared::types::block_kind(held) == primitive_shared::types::BLOCK_RAFT
        })
    {
        rafts::launch(ctx, handle, at);
        return;
    }

    // **A rod at the water is not a use at all any more**, and this branch
    // stays to say so: the throw is held and let go
    // (`ClientMessage::CastLine`), so a plain use with a rod in hand must
    // fall through to nothing rather than on to the water's own gestures.
    // Without this, a player holding a rod at a lake would drink from it,
    // which is what happened the first time the cast moved off `UseBlock`.
    if primitive_shared::types::is_liquid(block)
        && held.is_some_and(|held| {
            primitive_shared::types::block_kind(held) == primitive_shared::types::BLOCK_FISHING_ROD
        })
    {
        return;
    }

    // Water: fill a jug if there is one in hand, and drink from it if
    // there is not.
    if primitive_shared::types::is_liquid(block) {
        // **What kind of water this is** -- see `water_kind`. It decides
        // what the mouthful is worth and what it costs afterwards, and
        // a jug carries the answer away with it.
        //
        // **A cave lake is clean to drink, and only to drink.** Water that
        // came down through the rock is what a well taps, and that is the
        // reason to carry a jug down to one (`worldgen::cave_water`). It is
        // decided here rather than in `water_kind`, because the rod and the
        // trap ask that too, and a pool no light reaches that bit at a
        // river's rate would be the best fishing in the world.
        let kind = match water_kind(ctx, at, block) {
            primitive_shared::body::Water::Standing if ctx.world.cave_water_at(at.0, at.1, at.2) => {
                primitive_shared::body::Water::Fresh
            }
            kind => kind,
        };
        if held.and_then(primitive_shared::types::filled_vessel).is_some() {
            fill_vessel(ctx, handle, primitive_shared::types::jug_of(kind));
            return;
        }
        // A mouthful, straight from the river. Less than a jug (see
        // `body::DRINK_HYDRATION`), which is what keeps a jug worth
        // making for somebody standing at a lake.
        let drank = {
            let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            let drank = state
                .vitals
                .drink_water(kind, primitive_shared::body::DRINK_HYDRATION);
            if drank {
                state.gesture.made(primitive_shared::protocol::Action::Drink);
            }
            drank
        };
        if drank {
            send_body(handle);
            warn_about_water(handle, kind);
        }
        return;
    }

    // **A carcass.** Before the empty-hand guard on purpose, and for
    // the opposite reason to the two gestures above: a bare hand on a
    // carcass does nothing, and the player has to be *told* that,
    // because a heap that ignores a click reads as a heap that cannot
    // be used. The decision -- knife, wrong tool, no tool -- is in the
    // shared crate; see `animals::butcher`.
    //
    // **On a butcher's table, and with how good a blade** (`butchery`): the
    // table under the carcass and the make of the knife in hand are what the
    // cut is told beyond the carcass and the kind of thing held
    // (`animals::Cutting`).
    let cutting = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let quality = state
            .inventory
            .slots()
            .get(state.selected_slot)
            .copied()
            .flatten()
            .map(|stack| stack.quality())
            .unwrap_or_default();
        let table = ctx.world.cached_block(at.0, at.1 - 1, at.2).filter(|&b| primitive_shared::butchery::is_table(b));
        primitive_shared::animals::Cutting { quality, table }
    };
    if let Some(outcome) = primitive_shared::animals::butcher_with(block, held, cutting) {
        butcher_carcass(ctx, handle, at, block, outcome, cutting.table.map(|table| ((at.0, at.1 - 1, at.2), table)));
        return;
    }
    // **A jug of water over a bloodied butcher's table washes it**
    // (`logic::butchery::wash_table`). A clean table and a jug is a drink,
    // which the client never sends here.
    if primitive_shared::butchery::is_table(block) && logic::butchery::wash_table(ctx, handle, at, block, held) {
        return;
    }
    // ...and a dead player's body, with a knife. The same doing as a
    // carcass -- the cut at the butcher's feet, the knife worn -- and the
    // body's things stay where they are: its last cut leaves the bones,
    // which are the same container. See `animals::cut_body`.
    if primitive_shared::types::block_kind(block) == primitive_shared::types::BLOCK_CORPSE
        && held.is_some_and(primitive_shared::types::is_knife)
    {
        if let Some(outcome) = primitive_shared::animals::cut_body(block, held) {
            butcher_carcass(ctx, handle, at, block, outcome, None);
        }
        return;
    }

    // **Fires in the ground: a pit kiln or a log pile.** Before the tool
    // guard, because two of their gestures are empty-handed -- taking a pot
    // back out, asking how long is left -- and everything they do is
    // decided in `logic::pits`, which answers what left the hand and what
    // the player is told.
    if primitive_shared::pit::is_pit_kiln(block) || primitive_shared::pit::is_log_pile(block) {
        pit_gesture(ctx, handle, held, |pits, held| {
            if primitive_shared::pit::is_pit_kiln(block) {
                pits.use_kiln(&*ctx.world, at, held)
            } else {
                pits.use_pile(&*ctx.world, at, held)
            }
        });
        return;
    }
    // ...and pottery held at the floor of an empty pit, which starts one:
    // «Кладутся в низ предметы для обжога». The cell used is the floor the
    // player is looking at, and the pit is the air over it.
    if held.is_some_and(primitive_shared::pit::is_raw_pottery)
        && primitive_shared::pit::takes_pottery_above(|x, y, z| ctx.world.cached_block(x, y, z), at)
    {
        pit_gesture(ctx, handle, held, |pits, held| pits.use_kiln(&*ctx.world, (at.0, at.1 + 1, at.2), held));
        return;
    }

    // Everything past here is a gesture with a tool in it.
    let Some(held) = held else { return };

    // **Tapping a trunk for resin, back.** It went with the glue, on the
    // argument that a gesture whose yield no recipe wants teaches a dead
    // end; the standing torch wants it now. See `tap_trunk`.
    if primitive_shared::types::is_knife(held) {
        if let Some(outcome) = tap_trunk(ctx, handle, at, block) {
            if let Err(said) = outcome {
                handle.send(ServerMessage::Notice { what: said });
            }
            return;
        }
    }

    // **A lump of resin at a standing torch that has burnt out** lights it
    // again where it stands: the wad is what burns, and the pole is fine.
    // Either cell of the torch, because a player aims at the pole as often
    // as at the knot a head higher.
    if primitive_shared::types::block_kind(held) == primitive_shared::types::BLOCK_RESIN
        && primitive_shared::wildfire::is_standing_torch(block)
    {
        let top = if primitive_shared::wildfire::is_standing_torch_top(block) { at } else { (at.0, at.1 + 1, at.2) };
        let lit = ctx
            .wildfire
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .rewad_torch(&*ctx.world, top);
        if lit {
            spend_held(ctx, handle);
            ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
            notify_mechanics(ctx, top.0, top.1, top.2);
            broadcast_block(ctx, top, primitive_shared::types::BLOCK_STANDING_TORCH_LIT);
        }
        return;
    }

    // **Ash dug into a field.** See `wildfire::ASH_DRESSING_FACTOR` for why
    // this is what ash is for.
    if primitive_shared::types::block_kind(held) == primitive_shared::types::BLOCK_ASH {
        if let Some(field) = primitive_shared::wildfire::dressed(block) {
            if ctx.world.set_block(at.0, at.1, at.2, field) {
                spend_held(ctx, handle);
                ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
                notify_mechanics(ctx, at.0, at.1, at.2);
                broadcast_block(ctx, at, field);
                handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::AshDugIn });
            }
            return;
        }
        if primitive_shared::wildfire::is_dressed(block) {
            handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::FurrowHasAsh });
            return;
        }
    }

    // **The peg.** Driven into boards, and only into boards: what it
    // fastens is a joint (see `types::pegged_form`). A pegged board
    // holds itself up whatever it spans and ends the span its
    // neighbours are measured across, which is the whole answer to a
    // roof that will otherwise come down -- see
    // `falling::Looseness::Built`.
    //
    // Before the hoe, because both are implements and the hoe's own
    // test is about the ground: a peg held over a meadow tilled it for
    // exactly as long as `is_implement` was the only question asked.
    if primitive_shared::types::block_kind(held) == primitive_shared::types::BLOCK_PEG {
        let Some(fastened) = primitive_shared::types::pegged_form(block) else {
            return;
        };
        if !ctx.world.set_block(at.0, at.1, at.2, fastened) {
            return;
        }
        let (slot, left) = {
            let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            let slot = state.selected_slot;
            state.inventory.take_from(slot, 1);
            (slot, state.inventory.block_in(slot))
        };
        held_slot_changed(ctx, handle.id, slot, left);
        send_inventory(handle);
        refresh_carried_weight(handle);
        ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
        notify_mechanics(ctx, at.0, at.1, at.2);
        broadcast_block(ctx, at, fastened);
        return;
    }

    // What a hoe makes a field of is the ground's question (`ground::tills`):
    // turf, bare earth, the savanna's dry ground and turf, and the fertile
    // soils -- the steppe's black earth, not the taiga's podzol.
    if primitive_shared::types::is_hoe(held) && primitive_shared::ground::tills(block)
    {
        // Room to grow. Tilling under a floor gives a field that can
        // never be planted, which reads as the hoe not working.
        let above = ctx.world.cached_block(at.0, at.1 + 1, at.2);
        if !above.is_some_and(primitive_shared::types::is_air) {
            return;
        }
        if !ctx
            .world
            .set_block(at.0, at.1, at.2, primitive_shared::types::BLOCK_FARMLAND)
        {
            return;
        }
        ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
        notify_mechanics(ctx, at.0, at.1, at.2);
        broadcast_block(ctx, at, primitive_shared::types::BLOCK_FARMLAND);
        // **The soil says what it is when it is turned, and only
        // then.** Fertility decides how fast a crop grows here (see
        // `worldgen::Fertility`), and a mechanic a player cannot
        // perceive is a mechanic that does not exist -- but a permanent
        // readout would be another number on the screen. The moment a
        // spadeful of earth is turned over is exactly when a farmer
        // learns this, so it is said once, in the place they are
        // looking, and never again.
        //
        // Only the two ends of the soil are named; ordinary ground says
        // nothing about itself, because most of the world is ordinary.
        //
        // ...and whether the earth is wet, which is the other half of what
        // a farmer learns with a spade in their hand. A field with no water
        // within `growth::WATER_REACH` grows two and a half times slower
        // (`growth::DRY_FIELD_FACTOR`), and a player who cannot see that
        // happening would put every field in the wrong place.
        //
        // **Said when the news changes, not every spadeful.** The soil was
        // the only thing said, and only at its two ends, because a line
        // that appears every time is a line nobody reads. Water is worth
        // saying either way, which put a line under every cell: a
        // nine-by-nine field was eighty-one lines of chat. So the same
        // news to the same player within `FIELD_NOTE_REPEAT_SECS` is not
        // repeated. The next cell of the same field says nothing; a
        // different field, or the same one once the channel reaches it,
        // does.
        let note = field_note(
            ctx.world.fertility_at(at.0, at.2),
            logic::growth::watered(&*ctx.world, at.0, at.1, at.2),
        );
        let news = {
            let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            let news = match state.field_note {
                Some((said, when)) => {
                    said != note || when.elapsed().as_secs_f32() > FIELD_NOTE_REPEAT_SECS
                }
                None => true,
            };
            if news {
                state.field_note = Some((note, Instant::now()));
            }
            news
        };
        // To the log, where it always went, and in the player's words.
        if news {
            handle.send(ServerMessage::Said { said: note.into(), to_log: true });
        }
        return;
    }

    // **A firepit, struck where it lies.** Flint at the ground with three
    // sticks and a log lying on it -- see `strike_firepit`. Before the
    // hearth guard, because the ground is not a hearth yet.
    if !is_hearth(block) && primitive_shared::types::block_kind(held) == fire::STRIKER {
        strike_firepit(ctx, handle, at);
        return;
    }

    if !is_hearth(block) {
        return;
    }

    // **Feeding by hand is gone.** A hearth has a fuel slot now (see
    // `primitive_shared::hearth`), and a gesture that put a log into a
    // fire without opening it would be a second way to do one thing --
    // with its own rules about what counts as fuel, its own cap, and its
    // own message when the cap is reached. What is left of the right
    // click is lighting, which is the one thing that is *not* about the
    // inside of the fire.
    if is_burning(block) {
        return;
    }

    // Lighting. A nodule of flint struck against the ring of stones --
    // see `fire::STRIKER` for why it is the nodule rather than a flake
    // or a finished knife.
    if primitive_shared::types::block_kind(held) != fire::STRIKER {
        return;
    }
    // **Wet fuel in the slot does not catch** (`wet`). The strike is refused
    // before the flint is spent, and the player is told why: a hearth that
    // took the spark and burned nothing would be a nodule gone for a fire
    // that never was. An empty slot is still the laid fire it always was.
    let fuel = ctx
        .chests
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .contents(at)
        .block_in(primitive_shared::hearth::FUEL_SLOT);
    if fuel.is_some_and(primitive_shared::wet::will_not_light) {
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::FuelWet });
        return;
    }
    if !ctx
        .fires
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .light(at)
    {
        return; // somebody else struck it in the same tick
    }
    let Some(alight) = lights_into(block) else {
        return; // already burning, which the branch above handled
    };
    if !ctx.world.set_block(at.0, at.1, at.2, alight) {
        // Out of bounds, which cannot happen for a cell that just read
        // as a campfire -- and if it ever does, the fire has to be
        // forgotten again rather than left burning in a map with nothing
        // under it.
        ctx.fires
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .extinguish(at);
        return;
    }
    ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
    // **The nodule is spent**, where it used to be kept. See
    // `fire::STRIKER` for the decision and the two it was chosen over.
    spend_striker(ctx, handle);
    notify_mechanics(ctx, at.0, at.1, at.2);
    broadcast_block(ctx, at, alight);
    game::rules::fire_lit(ctx, Some(handle), at);
}

/// Takes one of whatever is in the selected slot out of the hand, and tells
/// the client: the pack, the hand, the weight.
pub(crate) fn spend_held(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>) {
    let (slot, left) = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let slot = state.selected_slot;
        state.inventory.take_from(slot, 1);
        state.inventory_dirty = true;
        (slot, state.inventory.block_in(slot))
    };
    held_slot_changed(ctx, handle.id, slot, left);
    send_inventory(handle);
    refresh_carried_weight(handle);
}

/// **A monkey has reached somebody's hand**: one of what is in it goes, and
/// they are told so.
///
/// One, and out of the *hand* rather than out of the pack, which is the whole
/// of what makes the theft answerable. The monkey came at what it could see
/// (`animals::raid` reads `PlayerSign::held`), so what it takes is the thing
/// the player was holding out -- and the defence is the obvious one: put the
/// food away, or do not stand in the grove eating.
///
/// **Not the stack.** A troop that emptied a slot would be a troop that costs
/// a morning's smoking in one touch, and the player would have no way to
/// learn the rule before it had already been expensive. One at a time is a
/// mechanic that teaches itself: the first monkey is a curiosity, the third
/// is a decision about where the stores live.
///
/// A hand with nothing in it costs nothing, and that is not a special case
/// worth avoiding -- the monkey decided a fraction of a second ago, against a
/// sign that is a tick old, and a player who put the apple away in that
/// fraction has earned it.
fn rob_the_hand(
    ctx: &Arc<Context>,
    who: primitive_shared::protocol::PlayerId,
    thief: primitive_shared::protocol::EntityId,
) {
    // Which monkey is not read yet, and the argument is in `rob_the_hand`'s
    // own doc: nothing is carried away that can be recovered. It is taken
    // because the day something is -- a monkey that drops what it stole when
    // it is killed -- the tick loop already knows which one to ask.
    let _ = thief;
    let Some(handle) = ctx.registry.get(who) else {
        return;
    };
    let (slot, taken, left) = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let slot = state.selected_slot;
        let Some(held) = state.inventory.block_in(slot).filter(|&b| primitive_shared::food::is_food(b)) else {
            return;
        };
        state.inventory.take_from(slot, 1);
        state.inventory_dirty = true;
        (slot, held, state.inventory.block_in(slot))
    };
    let _ = taken;
    held_slot_changed(ctx, handle.id, slot, left);
    send_inventory(&handle);
    refresh_carried_weight(&handle);
    handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::MonkeyTakesIt });
}

/// How long a scored trunk takes to bleed again, in seconds.
///
/// Ten minutes: a player who wants a torch for every night taps a stand of
/// trees and not one trunk over and over, and a camp in the steppe with two
/// trees in sight has to carry its resin in. See `tap_trunk`.
pub(crate) const RESIN_REGROW_SECONDS: f32 = 600.0;

/// A knife on a standing trunk: a lump of resin into the pack, if this cell
/// of trunk has not been scored in the last `RESIN_REGROW_SECONDS`.
///
/// `None` when the block is not a standing trunk, so the knife's other uses
/// go on; `Some(Err)` is a refusal with the reason.
///
/// **The trunk is not changed**, and that is the difference from the tap
/// that went with the glue, which took the bark off the block. A stripped
/// cell in a standing tree is a cell the felling has to recognise as the
/// same tree, and a pale ring round every trunk a player has tapped is a
/// forest that looks damaged for good. So the wound is remembered on the
/// server instead, and forgotten at a restart -- which costs a restart's
/// worth of extra resin, and nobody a thing.
pub(crate) fn tap_trunk(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    at: (i32, i32, i32),
    block: primitive_shared::types::BlockId,
) -> Option<Result<(), primitive_shared::notice::Notice>> {
    use primitive_shared::types::{block_axis, block_kind, Axis, BLOCK_RESIN, BLOCK_STRIPPED_LOG};
    let standing = primitive_shared::wildfire::fuel(block) == Some(primitive_shared::wildfire::Fuel::Log)
        && block_axis(block) == Axis::Y
        && block_kind(block) != BLOCK_STRIPPED_LOG;
    if !standing {
        return None;
    }
    let bleeding = ctx
        .wildfire
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .score_trunk(at, RESIN_REGROW_SECONDS);
    if !bleeding {
        return Some(Err(primitive_shared::notice::Notice::TrunkScored));
    }
    // **A birch and a willow give their bark, and the rest their resin.**
    // Neither is a resinous tree -- the pitch a torch is wadded with bleeds
    // out of a conifer, and a birch's white bark is what tar is cooked from
    // (`crafting`, "distil tar"), a willow's what a bruise is bound with
    // (`injury::Treatment::WillowBark`). The same cut, the same ten minutes
    // before the trunk gives again: the difference is which tree the
    // player walked to, which is the whole of what makes a birch wood and a
    // river's willows two places.
    //
    // Rejected: bark *and* resin off every trunk. A knife that took two
    // things off one tree would make the tree a second answer to the
    // question the other trees already answer.
    let taken = match block_kind(block) {
        primitive_shared::types::BLOCK_BIRCH_LOG => primitive_shared::types::BLOCK_BIRCH_BARK,
        primitive_shared::types::BLOCK_WILLOW_LOG => primitive_shared::types::BLOCK_WILLOW_BARK,
        _ => BLOCK_RESIN,
    };
    let (spare, slot, held) = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let spare = state.inventory.add(taken, 1);
        state.inventory_dirty = true;
        let slot = state.selected_slot;
        let _ = state.inventory.wear_tool(slot);
        (spare, slot, state.inventory.block_in(slot))
    };
    if spare > 0 {
        let feet = handle.state.lock().unwrap_or_else(|e| e.into_inner()).position;
        ctx.items.lock().unwrap_or_else(|e| e.into_inner()).spawn(
            taken,
            spare,
            (feet.0, (feet.1 + 0.5), feet.2),
            (0.0, 0.0, 0.0),
            None,
            Instant::now(),
        );
    }
    held_slot_changed(ctx, handle.id, slot, held);
    send_inventory(handle);
    refresh_carried_weight(handle);
    Some(Ok(()))
}

/// Takes the nodule a fire was just struck with out of the hand.
///
/// Called only once the fire has caught -- after the block is written --
/// so a strike refused for any reason (a fire already lit, rain, a pit
/// with nothing in it) costs nothing, which is the one rule that keeps
/// spending a striker from being a tax on clicking. See `fire::STRIKER`.
pub(crate) fn spend_striker(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>) {
    let spent = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let slot = state.selected_slot;
        if state.inventory.block_in(slot).map(primitive_shared::types::block_kind) != Some(fire::STRIKER) {
            None
        } else {
            state.inventory.take_from(slot, 1);
            state.inventory_dirty = true;
            Some((slot, state.inventory.block_in(slot)))
        }
    };
    let Some((slot, left)) = spent else {
        return;
    };
    held_slot_changed(ctx, handle.id, slot, left);
    send_inventory(handle);
    refresh_carried_weight(handle);
}

/// Swaps an empty vessel in the selected slot for a full one.
///
/// Split out of `use_block` because it is the only branch there that
/// changes the *pack* rather than the world, and because the two rules
/// it has to get right -- spend the empty one only if the full one fits,
/// and only ever one at a time -- are the same two rules every other
/// gesture in this file that turns one item into another has to get
/// right.
/// What kind of water is in this cell: a stream, a pond, or the sea.
///
/// **Three questions, in the order that answers them cheapest.** The
/// biome says which body of water this is -- the sea is salt, a river
/// is running -- and it is the generator's own answer, so a channel a
/// player dug from a river is not a river. What catches that is the
/// second test: water that is *flowing* (a cell holding less than a
/// full block, see `fluid::is_flowing`) is water that is moving, and
/// moving water is fresh wherever it is. Everything else -- a lake, a
/// puddle, a flooded shaft -- is standing.
///
/// The rule a player learns from it is the true one: drink from
/// something that is going somewhere.
fn water_kind(
    ctx: &Arc<Context>,
    at: (i32, i32, i32),
    block: primitive_shared::types::BlockId,
) -> primitive_shared::body::Water {
    use primitive_shared::body::Water;
    use primitive_shared::worldgen::Biome;
    match ctx.world.biome_at(at.0, at.2) {
        Biome::Ocean | Biome::Beach => Water::Salt,
        Biome::River => Water::Fresh,
        _ if primitive_shared::fluid::is_flowing(block) => Water::Fresh,
        _ => Water::Standing,
    }
}

fn fill_vessel(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    full: primitive_shared::types::BlockId,
) {
    let filled = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let slot = state.selected_slot;
        // **A jug with grain in it is not dipped.** The swap below takes
        // the jug out of its slot and puts a jug of water in, and the grain
        // that rode in the old jug's `damage` went with it -- the barrel's
        // `exchange_in_hand` already refused this, and the river did not.
        let holding_goods = state
            .inventory
            .slots()
            .get(slot)
            .copied()
            .flatten()
            .and_then(|stack| primitive_shared::inventory::jug_contents(&stack))
            .is_some();
        if holding_goods {
            drop(state);
            handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::JugNotEmpty });
            return;
        }
        let single = state.inventory.count_in(slot) == 1;
        if !single && !state.inventory.has_room_for(full, 1) {
            drop(state);
            handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::PackFull });
            return;
        }
        if state.inventory.take_from(slot, 1) == 0 {
            return;
        }
        let left = state.inventory.add(full, 1);
        debug_assert_eq!(left, 0, "a filled jug had nowhere to go");
        state.inventory_dirty = true;
        true
    };
    if filled {
        send_inventory(handle);
        // Two litres more to carry, which is the cost of the decision.
        refresh_carried_weight(handle);
        let _ = ctx;
    }
}

/// Takes what grows on a cell -- the apples on an apple tree -- into the
/// pack, and leaves the plant standing to grow them again.
///
/// **Exactly what breaking the cell gives, and exactly what breaking it
/// leaves** (`types::block_drop`, `block_drop_count`, `block_residue`), so
/// a right click and a punch can never disagree about how many apples a
/// leaf holds or what it turns into. What differs is where the apple goes:
/// into the hand that picked it rather than onto the ground below, which
/// is the difference between picking an apple and knocking one down.
///
/// **A full pack leaves the apple on the tree**, and says so. Dropping it at
/// the player's feet instead was not taken: an apple that falls out of a
/// right click is an apple to go down on your knees for, which is the chore
/// picking was asked for to remove -- and the tree would be picked bare
/// into a pack that took nothing.
///
/// The cell is written first and put back if the pack refuses, for the
/// reason `use_barrel` gives: a cell is one value, and nobody is told about
/// either write until both have held.
fn pick_by_hand(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    at: (i32, i32, i32),
    block: primitive_shared::types::BlockId,
    held: Option<primitive_shared::types::BlockId>,
) {
    use primitive_shared::types::{block_drop, block_drop_count, block_residue};

    // **A mussel bed is a pick of its own, and the only one the hand's
    // contents change**: an edge prises a clump off where fingers take them
    // one at a time (`shore::gather`). Before the moss, because a bed has no
    // `block_drop` at all -- what it gives is decided by what is on it and
    // what is holding it, which is the one thing `block_drop` cannot say.
    if primitive_shared::shore::is_bed(block) {
        let Some((left, count)) = primitive_shared::shore::gather(block, held) else {
            return;
        };
        return finish_pick(ctx, handle, at, block, primitive_shared::types::BLOCK_MUSSELS, count, left);
    }
    // **A prickly pear's fruit, off its rims** (`opuntia::pick`): the fruit,
    // and the clump left standing bare. A pick of its own because the break
    // gives the pads as well -- cutting a clump is its end, picking is not --
    // and the row's drop is the pad. A bare hand is pricked for it, the
    // nettle's bargain (`sting_from_nettle`): a knife takes the fruit off
    // without holding it.
    if let Some((fruit, count, left)) = primitive_shared::opuntia::pick(block) {
        finish_pick(ctx, handle, at, block, fruit, count, left);
        if ctx.world.cached_block(at.0, at.1, at.2) == Some(left) {
            sting_from_nettle(handle, block, held);
        }
        return;
    }
    // Moss is a pick of its own: what comes off is a wad of moss and what is
    // left is the block without it, where breaking it would give the log.
    let (fruit, count, left) = match primitive_shared::ground::scraped(block) {
        Some(bare) => (primitive_shared::types::BLOCK_MOSS, 1, bare),
        None => {
            let Some(fruit) = block_drop(block) else {
                return;
            };
            (fruit, u32::from(block_drop_count(block)), block_residue(block))
        }
    };
    finish_pick(ctx, handle, at, block, fruit, count, left);
}

/// Writes one pick into the world: what comes away goes into the pack, what
/// is left stands in the cell, and everything that has to hear about it does.
///
/// **Split out of `pick_by_hand` for the mussel bed**, which decides its own
/// `fruit`, `count` and `left` out of `shore::gather` -- three answers the
/// block tables cannot give, because they depend on what is in the hand. The
/// half that follows, including the put-it-back if the pack is full, is the
/// same for an apple, a wad of moss and a handful of mussels, and one copy of
/// it is what stops the day somebody fixes the full-pack bug in two of three.
#[allow(clippy::too_many_arguments)]
fn finish_pick(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    at: (i32, i32, i32),
    block: primitive_shared::types::BlockId,
    fruit: primitive_shared::types::BlockId,
    count: u32,
    left: primitive_shared::types::BlockId,
) {
    // **A bush in a pot gives what its earth makes of it**
    // (`logic::garden::pot_yield`): a berry more out of a fed pot, one fewer
    // out of a burnt one. The dose it costs is spent once the pick has gone
    // into the pack, below -- a full pack puts the berries back and costs the
    // pot nothing.
    let count = logic::garden::pot_yield(ctx, at, count);
    // **Over the bush that was read, or not at all** (`World::replace_block`):
    // two hands on one bush in the same instant both read it laden, both
    // wrote it bare, and both went home with the berries.
    if !ctx.world.replace_block(at.0, at.1, at.2, block, left) {
        return;
    }
    let picked = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.inventory.has_room_for(fruit, count) {
            let spare = state.inventory.add(fruit, count);
            debug_assert_eq!(spare, 0, "an apple the pack had room for did not go in");
            state.inventory_dirty = true;
            true
        } else {
            false
        }
    };
    if !picked {
        // Put back only over what this wrote (`World::replace_block`): a
        // change somebody made since is theirs, and writing the old block
        // over it would hand back what they just took.
        ctx.world.replace_block(at.0, at.1, at.2, left, block);
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::PackFull });
        return;
    }
    ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
    // The growth mechanic hears about the picked leaf here, and that is
    // what starts it filling again.
    notify_mechanics(ctx, at.0, at.1, at.2);
    broadcast_block(ctx, at, left);
    logic::garden::spend_pot(ctx, at);
    send_inventory(handle);
    refresh_carried_weight(handle);
}

/// Shakes the palm whose trunk is at `at`: one cluster of coconuts comes
/// down out of its crown, as an item where it hung, and the frond it hung
/// in is left to fruit again.
///
/// **One cluster a shake, not the whole crown.** A crown that emptied at a
/// touch would make picking pointless and the palm a vending machine; one at
/// a time is the same count a player gets by climbing, paid for in nuts
/// chased down a beach instead of in a climb.
///
/// The crown is found the way the palm grew it: up the trunk one piece at a
/// time, straight up or one column across (`worldgen::place_palm`), and the
/// nuts hang beside the top piece. What comes down and what is left are the
/// break's own answers (`block_drop`, `block_residue`), so a shake, a pick
/// and a felling all agree about a cluster.
fn shake_palm(ctx: &Arc<Context>, at: (i32, i32, i32)) {
    use primitive_shared::types::{
        block_drop, block_drop_count, block_kind, block_residue, BLOCK_PALM_COCONUTS, BLOCK_PALM_TRUNK,
    };
    const STEPS: [(i32, i32); 9] = [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)];
    let is_trunk = |(x, y, z): (i32, i32, i32)| {
        ctx.world.cached_block(x, y, z).is_some_and(|b| block_kind(b) == BLOCK_PALM_TRUNK)
    };
    let mut top = at;
    for _ in 0..felling::MAX_TRUNK {
        match STEPS.iter().map(|&(dx, dz)| (top.0 + dx, top.1 + 1, top.2 + dz)).find(|&c| is_trunk(c)) {
            Some(next) => top = next,
            None => break,
        }
    }
    let mut cluster = None;
    'search: for dy in (-1..=1).rev() {
        for &(dx, dz) in &STEPS {
            let cell = (top.0 + dx, top.1 + dy, top.2 + dz);
            if let Some(block) = ctx.world.cached_block(cell.0, cell.1, cell.2) {
                if block_kind(block) == BLOCK_PALM_COCONUTS {
                    cluster = Some((cell, block));
                    break 'search;
                }
            }
        }
    }
    let Some((cell, block)) = cluster else {
        return;
    };
    let Some(nut) = block_drop(block) else {
        return;
    };
    let left = block_residue(block);
    // Over the cluster that was found, for `finish_pick`'s reason.
    if !ctx.world.replace_block(cell.0, cell.1, cell.2, block, left) {
        return;
    }
    ctx.items.lock().unwrap_or_else(|e| e.into_inner()).spawn(
        nut,
        u32::from(block_drop_count(block)),
        (f64::from(cell.0 as f32 + 0.5), f64::from(cell.1 as f32 + 0.5), f64::from(cell.2 as f32 + 0.5)),
        (0.0, 0.0, 0.0),
        None,
        Instant::now(),
    );
    ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
    notify_mechanics(ctx, cell.0, cell.1, cell.2);
    broadcast_block(ctx, cell, left);
}

/// Pours the jug in hand into a barrel, or dips it full from one.
///
/// Decided by the jug, the way a river decides: a full one pours, an
/// empty one dips, and anything else is not a gesture at a barrel. What
/// the barrel holds afterwards is `types::barrel_after_pouring` and
/// `barrel_after_dipping`, tested there; this is the doing.
///
/// **The barrel is written first and put back if the hand refuses.**
/// The other order -- empty the jug, then find the cell will not take
/// the water -- leaves a jug poured into nothing, and undoing a pack is
/// the harder half: the empty jug `add` produced need not be in the slot
/// the full one left. A cell is one value, so undoing it is writing the
/// old value back, and nobody is told about either write until both have
/// held.
fn use_barrel(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    at: (i32, i32, i32),
    barrel: primitive_shared::types::BlockId,
    held: Option<primitive_shared::types::BlockId>,
) {
    use primitive_shared::types::{
        barrel_after_dipping, barrel_after_pouring, block_kind, BLOCK_JUG, BLOCK_JUG_WATER,
    };

    // **An empty hand drinks.** It used to be no gesture at all -- "the
    // water is reached with a jug, the way it is carried" -- and that made
    // the barrel the one body of water in the game a thirsty player could
    // stand at and not drink from, while the pond behind it let them.
    let Some(held) = held else {
        // ...unless there is grain in it, which is said rather than being
        // "the barrel is empty" to somebody looking at a full one.
        if primitive_shared::types::barrel_goods(barrel).is_some() {
            refuse_at_barrel(handle, primitive_shared::types::BarrelRefusal::HoldsGrain);
            return;
        }
        drink_from_barrel(ctx, handle, at, barrel);
        return;
    };
    // **A jug with grain in it, or any jug at a barrel of grain**, is the
    // harvest's half of the barrel. Asked of the pack and not of `held`,
    // because `held` is an id and a jug's contents are not in its id: an
    // empty jug and a jug of sixteen seeds are the same `BLOCK_JUG` here.
    // An empty jug at a barrel of *water* is not this and goes on to be
    // dipped below.
    if block_kind(held) == BLOCK_JUG {
        let inside = selected_jug_contents(handle);
        if inside.is_some() || primitive_shared::types::barrel_goods(barrel).is_some() {
            pour_or_scoop_grain(ctx, handle, at, barrel, inside);
            return;
        }
    }
    if block_kind(held) == BLOCK_JUG_WATER && primitive_shared::types::barrel_goods(barrel).is_some() {
        refuse_at_barrel(handle, primitive_shared::types::BarrelRefusal::HoldsGrain);
        return;
    }
    let (next, got) = match block_kind(held) {
        BLOCK_JUG_WATER => match barrel_after_pouring(barrel, held) {
            Some(next) => (next, BLOCK_JUG),
            None => {
                handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::BarrelFull });
                return;
            }
        },
        BLOCK_JUG => match barrel_after_dipping(barrel) {
            Some((next, full)) => (next, full),
            None => {
                handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::BarrelEmpty });
                return;
            }
        },
        _ => return,
    };
    // **Over the barrel that was read** (`World::replace_block`): two jugs
    // dipped in the same instant both read the last measure and both came
    // out full.
    if !ctx.world.replace_block(at.0, at.1, at.2, barrel, next) {
        return;
    }
    if !exchange_in_hand(handle, held, got) {
        // Put back only over what this wrote (`World::replace_block`): a
        // change somebody made since is theirs, and writing the old block
        // over it would hand back what they just took.
        ctx.world.replace_block(at.0, at.1, at.2, next, barrel);
        return;
    }
    ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
    notify_mechanics(ctx, at.0, at.1, at.2);
    broadcast_block(ctx, at, next);
    send_inventory(handle);
    // Two litres more or less to carry.
    refresh_carried_weight(handle);
}

/// Tells a player why the barrel did nothing.
fn refuse_at_barrel(handle: &Arc<players::PlayerHandle>, why: primitive_shared::types::BarrelRefusal) {
    handle.send(ServerMessage::Notice { what: why.notice() });
}

/// What the jug in the selected slot holds, if it is a jug holding
/// anything.
fn selected_jug_contents(
    handle: &Arc<players::PlayerHandle>,
) -> Option<(primitive_shared::types::BlockId, u32)> {
    let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
    let stack = state.inventory.slots().get(state.selected_slot).copied().flatten()?;
    primitive_shared::inventory::jug_contents(&stack)
}

/// Empties the full jug of grain in hand into a barrel, or scoops a jug's
/// measure of grain out of one into the empty jug in hand.
///
/// What the barrel holds afterwards, and every refusal, is
/// `types::barrel_after_pouring_goods` and `barrel_after_scooping`, tested
/// there; this is the doing, in `use_barrel`'s order and for its reason --
/// **the cell first and put back if the pack refuses**, because a cell is
/// one value to write back and a pack is not.
///
/// The pack is checked again under its lock rather than trusted from
/// `inside`: between the look and the write the slot can have changed --
/// another message from the same player, a death -- and a jug that is no
/// longer there must not have been poured.
fn pour_or_scoop_grain(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    at: (i32, i32, i32),
    barrel: primitive_shared::types::BlockId,
    inside: Option<(primitive_shared::types::BlockId, u32)>,
) {
    use primitive_shared::inventory::{filled_jug, jug_contents, Stack, JUG_UNITS};
    use primitive_shared::types::{barrel_after_pouring_goods, barrel_after_scooping, BLOCK_JUG};

    let (next, jug_after) = match inside {
        Some((goods, units)) => match barrel_after_pouring_goods(barrel, goods, units) {
            Ok(next) => (next, Stack::new(BLOCK_JUG, 1)),
            Err(why) => return refuse_at_barrel(handle, why),
        },
        None => match barrel_after_scooping(barrel) {
            Ok((next, goods)) => (next, filled_jug(goods, JUG_UNITS)),
            Err(why) => return refuse_at_barrel(handle, why),
        },
    };
    // Over the barrel that was read, for `use_barrel`'s reason.
    if !ctx.world.replace_block(at.0, at.1, at.2, barrel, next) {
        return;
    }
    let swapped = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let slot = state.selected_slot;
        let still = state
            .inventory
            .slots()
            .get(slot)
            .copied()
            .flatten()
            .filter(|stack| stack.block == BLOCK_JUG && stack.count == 1)
            .map(|stack| jug_contents(&stack));
        if state.vitals.is_dead() || still != Some(inside) {
            false
        } else {
            // Emptied and refilled rather than merged into, for the reason
            // `pour_into_jug` gives: a jug stacks to one, so there is no room
            // to merge a new `damage` into.
            state.inventory.take_slot(slot);
            let rejected = state.inventory.put_in_slot(slot, jug_after);
            debug_assert!(rejected.is_none(), "a jug did not fit back into its own slot");
            state.inventory_dirty = true;
            true
        }
    };
    if !swapped {
        // Put back only over what this wrote (`World::replace_block`): a
        // change somebody made since is theirs, and writing the old block
        // over it would hand back what they just took.
        ctx.world.replace_block(at.0, at.1, at.2, next, barrel);
        return;
    }
    ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
    notify_mechanics(ctx, at.0, at.1, at.2);
    broadcast_block(ctx, at, next);
    send_inventory(handle);
    // Sixteen grains more or less to carry.
    refresh_carried_weight(handle);
}

/// Drinks from a barrel with a bare hand.
///
/// One jug off the level and a jug's worth into the player -- see
/// `types::BARREL_DRINK_JUGS` for why exactly that, and not a river's
/// mouthful for nothing. The swallow is `Vitals::drink_water`, the call a
/// river and a jug make, so a barrel of pond water costs what a pond
/// costs and a barrel of the sea makes a player thirstier exactly as the
/// sea does. There is no second set of rules to drift.
///
/// **The barrel is written first and put back if the body refuses**,
/// the order `use_barrel` keeps for the reason written there. Here the
/// refusal is a player who is not thirsty: `drink_water` answers no
/// within a sip of full, and a barrel lowered for a drink nobody took is
/// a jug of water poured on the ground. The other order cannot be undone
/// at all -- water credited to a body does not come back out of it.
fn drink_from_barrel(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    at: (i32, i32, i32),
    barrel: primitive_shared::types::BlockId,
) {
    let Some((next, kind)) = primitive_shared::types::barrel_after_drinking(barrel) else {
        // The words dipping an empty jug gets, because it is the same
        // discovery.
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::BarrelEmpty });
        return;
    };
    // Over the barrel that was read, for `use_barrel`'s reason.
    if !ctx.world.replace_block(at.0, at.1, at.2, barrel, next) {
        return;
    }
    let drank = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let drank = !state.vitals.is_dead()
            && state
                .vitals
                .drink_water(kind, primitive_shared::body::JUG_HYDRATION);
        if drank {
            state.gesture.made(primitive_shared::protocol::Action::Drink);
        }
        drank
    };
    if !drank {
        // Put back only over what this wrote (`World::replace_block`): a
        // change somebody made since is theirs, and writing the old block
        // over it would hand back what they just took.
        ctx.world.replace_block(at.0, at.1, at.2, next, barrel);
        return;
    }
    ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
    notify_mechanics(ctx, at.0, at.1, at.2);
    // The level everybody at the barrel sees drop -- the one piece of
    // feedback a bare-handed drink has that a river does not.
    broadcast_block(ctx, at, next);
    send_body(handle);
    warn_about_water(handle, kind);
    // A jug's worth, told to the mods the way a jug is.
    fire_plugin_hook(
        ctx,
        "on_drink",
        vec![plugins::Value::Int(handle.id as i64)],
        None,
    );
}

/// Tells a player they have just swallowed something that will cost them.
///
/// **Said out loud, once, at the moment of the mistake.** What it costs
/// comes slowly (`body::SICKNESS_PER_SECOND`), and a slow cost nobody was
/// warned about is a bug report rather than a lesson. One copy of the
/// words, because a river and a barrel of the same pond are the same
/// mistake and saying it two ways would make them sound like two.
fn warn_about_water(handle: &Arc<players::PlayerHandle>, kind: primitive_shared::body::Water) {
    // A code, not the sentence: the words are `ui::lang`'s, in the
    // language the player chose. They used to be written out here in
    // English and printed in the banner over a Russian interface.
    let what = match kind {
        primitive_shared::body::Water::Fresh => return,
        primitive_shared::body::Water::Salt => primitive_shared::notice::Notice::SeaWaterIsSalt,
        primitive_shared::body::Water::Standing => primitive_shared::notice::Notice::StaleWater,
    };
    handle.send(ServerMessage::Notice { what });
}

/// Swaps one `gave` in the selected slot for one `got`, if the pack has
/// room for it; `false`, with nothing changed, if not.
///
/// **A jug with something poured into it is not an empty jug here.**
/// Grain rides in the slot's `damage` (`inventory::jug_contents`), and a
/// jug of grain dipped in a barrel would come out a jug of water with the
/// grain simply gone -- contents deleted by a gesture that was only ever
/// about water.
pub(crate) fn exchange_in_hand(
    handle: &Arc<players::PlayerHandle>,
    gave: primitive_shared::types::BlockId,
    got: primitive_shared::types::BlockId,
) -> bool {
    let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
    if state.vitals.is_dead() {
        return false;
    }
    let slot = state.selected_slot;
    let Some(stack) = state.inventory.slots().get(slot).copied().flatten() else {
        return false;
    };
    if stack.block != gave {
        return false;
    }
    if primitive_shared::inventory::jug_contents(&stack).is_some() {
        drop(state);
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::JugNotEmpty });
        return false;
    }
    // A slot holding one is always fine, because taking it frees the
    // slot the other goes back into -- the drink's rule.
    let single = state.inventory.count_in(slot) == 1;
    if !single && !state.inventory.has_room_for(got, 1) {
        drop(state);
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::PackFull });
        return false;
    }
    if state.inventory.take_from(slot, 1) == 0 {
        return false;
    }
    let left = state.inventory.add(got, 1);
    debug_assert_eq!(left, 0, "a jug taken from its slot had nowhere to go back to");
    state.inventory_dirty = true;
    true
}

/// Sends a tick's worth of block changes to everybody who can see them.
///
/// Grouped by chunk, so each player gets one batched message per
/// affected chunk rather than one per cell, through the same subscriber
/// index manual edits use. Serialised once per chunk, not once per
/// recipient: every subscriber gets the same bytes, and the shape this
/// replaced deep-cloned the whole change list for each of them just so
/// every writer task could bincode an identical copy.
///
/// A function rather than the loop it was, because four things produce
/// changes now -- the falling sand, the water, the fires going out and
/// the bushes filling -- and four copies of this would be four places to
/// forget the batching in.
pub(crate) fn broadcast_changes(ctx: &Arc<Context>, mut changes: Vec<BlockChange>) {
    // **The water the holders hold, first** (`held`): its levels change with
    // no block changing, so they are told here, at the door every tick's
    // changes come through, whether or not a block moved.
    broadcast_held(ctx);
    if changes.is_empty() {
        return;
    }
    for change in &mut changes {
        change.block_id = as_written(ctx, (change.global_x, change.global_y, change.global_z), change.block_id);
    }
    // **Mods hear about every cell, players about every chunk.** The
    // batching below is a network decision -- one message per chunk
    // rather than one per cell -- and a mod watching for a particular
    // block would have to undo it to be useful. Fired first and with no
    // lock held, which is the rule this whole subsystem rests on.
    for change in &changes {
        block_changed(
            ctx,
            (change.global_x, change.global_y, change.global_z),
            change.block_id,
        );
    }
    let mut by_chunk: std::collections::HashMap<ChunkPos, Vec<BlockChange>> =
        std::collections::HashMap::new();
    for change in changes {
        let (pos, _, _) = ChunkPos::from_global(change.global_x, change.global_z);
        by_chunk.entry(pos).or_default().push(change);
    }
    for (pos, batch) in by_chunk {
        let updates = ServerMessage::BlockUpdates(batch);
        let Some(frame) = players::frame(&updates) else {
            continue;
        };
        for subscriber in ctx.registry.subscribers(pos) {
            subscriber.send_frame(Arc::clone(&frame), &updates);
        }
    }
}

/// **What a change of a cell to air really wrote**: air, or -- where a thing
/// standing in the snow was taken out -- the snow it stood in, which
/// `World::set_block` leaves in its place (`left_in_the_snow`). Every caller
/// tells the clients what it asked for; read back here, at the two choke
/// points, so no client is told of a pit the server does not have. Only
/// fallen snow is taken from the world: anything else written since is
/// another change, with its own message.
fn as_written(ctx: &Arc<Context>, at: (i32, i32, i32), asked: primitive_shared::types::BlockId) -> primitive_shared::types::BlockId {
    if asked != primitive_shared::types::BLOCK_AIR {
        return asked;
    }
    match ctx.world.cached_block(at.0, at.1, at.2) {
        Some(snow) if primitive_shared::dig::fallen_snow(snow).is_some() => snow,
        _ => asked,
    }
}

/// Blood at `at`, told to everybody near enough to see it -- the player it
/// came off and the player who drew it included. See `ServerMessage::Blood`
/// for why nobody predicts it, and why nothing but a blow or an open cut
/// sends it.
///
/// Out to the snapshot's own radius, so blood is seen by exactly the people
/// who can see the body it came off.
pub(crate) fn broadcast_blood(ctx: &Arc<Context>, at: (f64, f64, f64), drops: u8) {
    if drops == 0 {
        return;
    }
    let radius = ctx.settings.interest_radius_blocks;
    for handle in ctx.registry.handles() {
        let near = {
            let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            let (dx, dy, dz) = (
                state.position.0 - at.0,
                state.position.1 - at.1,
                state.position.2 - at.2,
            );
            dx * dx + dy * dy + dz * dz <= f64::from(radius * radius)
        };
        if near {
            handle.send(ServerMessage::Blood { at, drops });
        }
    }
}

/// A body driven onto sharpened stakes at `at`, told to everybody near
/// enough to hear it -- the victim included. See `ServerMessage::Staked`.
///
/// Out to the same radius blood is, for the same reason: it is heard by the
/// people who can see the body it happened to.
pub(crate) fn broadcast_staked(ctx: &Arc<Context>, at: (f64, f64, f64)) {
    let radius = f64::from(ctx.settings.interest_radius_blocks);
    for handle in ctx.registry.handles() {
        let near = {
            let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            let (dx, dy, dz) = (state.position.0 - at.0, state.position.1 - at.1, state.position.2 - at.2);
            dx * dx + dy * dy + dz * dz <= radius * radius
        };
        if near {
            handle.send(ServerMessage::Staked { at });
        }
    }
}

/// A sheet of ice gave way at `at`: told to everybody near enough to hear it,
/// the one who stood on it included. See `ServerMessage::IceCracked`.
pub(crate) fn broadcast_ice_cracked(ctx: &Arc<Context>, at: (f64, f64, f64)) {
    let radius = f64::from(ctx.settings.interest_radius_blocks);
    for handle in ctx.registry.handles() {
        let near = {
            let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            let (dx, dy, dz) = (state.position.0 - at.0, state.position.1 - at.1, state.position.2 - at.2);
            dx * dx + dy * dy + dz * dz <= radius * radius
        };
        if near {
            handle.send(ServerMessage::IceCracked { at });
        }
    }
}

/// Where the blood of a blow comes from on a body standing at `feet`: the
/// chest, a third of a metre under the eye.
///
/// **The point the client sprayed its own blood from, and for its reason.**
/// A burst at the eye is a burst inside the near plane of the player it came
/// off -- half of it clipped and the rest a smear across the frame -- and a
/// third of a metre down it arcs through the bottom of their view instead.
///
/// **...and a body on the ground has its chest on the ground.** A player
/// crawling or lying down was bled on from a metre and a quarter over their
/// back -- the chest of somebody standing there -- so the drops of every blow
/// on a downed player rained down onto the figure out of the air, which is
/// the first half of what the owner saw: "кровь течет на части тела". From
/// inside the body, the drops leave it and fall to the ground beside it.
fn chest_of(feet: (f32, f32, f32), lying: bool) -> (f32, f32, f32) {
    let up = if lying { LYING_CHEST } else { primitive_shared::geometry::EYE_HEIGHT - 0.35 };
    (feet.0, feet.1 + up, feet.2)
}

/// How high the middle of a body on the ground is over its feet: a crawl
/// and a lie both put the chest a hand's breadth off the ground.
const LYING_CHEST: f32 = 0.3;

/// Is this body on the ground -- downed and crawling, or in bed?
fn lying_down(state: &players::PlayerRuntime) -> bool {
    state.vitals.is_downed() || state.sleeping_in.is_some()
}

/// Sends one block change to everybody who has the chunk loaded, and
/// tells the mods.
///
/// **The choke point for `Event::BlockChanged`**, with
/// `broadcast_changes` above. Every path that alters a cell -- a
/// player's edit, the falling sand, the water, a fire going out, a mod's
/// own `set_block` -- ends up in one of these two, which is what makes
/// "anything at all changed a cell" an event that can be honestly
/// promised rather than one that is fired from wherever somebody
/// remembered to.
/// The held water written since the last call (`World::take_held_changes`),
/// to every player who has the chunk, a patch a chunk
/// (`ServerMessage::HeldWater`).
pub(crate) fn broadcast_held(ctx: &Arc<Context>) {
    let written = ctx.world.take_held_changes();
    if written.is_empty() {
        return;
    }
    let mut by_chunk: std::collections::HashMap<ChunkPos, Vec<(u32, u8)>> = std::collections::HashMap::new();
    for ((x, y, z), depth) in written {
        let (pos, lx, lz) = ChunkPos::from_global(x, z);
        let index = primitive_shared::types::Chunk::index(lx, y as usize, lz) as u32;
        let cells = by_chunk.entry(pos).or_default();
        // The last write of a cell is the one that stands.
        cells.retain(|&(i, _)| i != index);
        cells.push((index, depth));
    }
    for (pos, cells) in by_chunk {
        let message = ServerMessage::HeldWater { chunk: pos, cells, whole: false };
        let Some(frame) = players::frame(&message) else {
            continue;
        };
        for subscriber in ctx.registry.subscribers(pos) {
            subscriber.send_frame(Arc::clone(&frame), &message);
        }
    }
}

pub(crate) fn broadcast_block(ctx: &Arc<Context>, at: (i32, i32, i32), block_id: primitive_shared::types::BlockId) {
    let block_id = as_written(ctx, at, block_id);
    block_changed(ctx, at, block_id);
    let (chunk_pos, _, _) = ChunkPos::from_global(at.0, at.2);
    let change = BlockChange {
        global_x: at.0,
        global_y: at.1,
        global_z: at.2,
        block_id,
    };
    for subscriber in ctx.registry.subscribers(chunk_pos) {
        subscriber.send(ServerMessage::BlockUpdate(change));
    }
}

/// Eats what is in a slot.
///
/// The slot rather than a block id, because the server's copy of the
/// pack is the real one. Nothing is spent unless it actually did
/// something: a haunch of meat eaten at full is an item destroyed, which
/// is the same class of bug as a craft that consumes its ingredients and
/// produces nothing.
/// Answers whether anything was actually eaten, which is what
/// `FoodApi::eat` reports back to a mod -- and what tells a mod that
/// cancelled its own `PlayerAte` that it was refused.
pub(crate) fn eat_from_slot(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    slot: usize,
) -> bool {
    // **A full jug is drunk rather than eaten.** The same gesture and
    // the same message, because it is the same thing from the player's
    // side -- a thing in your pack that you put in your mouth -- and a
    // second `Drink` message would be a second rate limit, a second
    // reach check and a second place to forget the "is it worth
    // spending" rule below.
    {
        let held = {
            let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            state.inventory.block_in(slot)
        };
        if let Some(empty) = held.and_then(primitive_shared::types::emptied_vessel) {
            drink_from_slot(ctx, handle, slot, empty);
            return true;
        }
    }

    // What is about to go in the mouth, read and the lock let go, so the
    // mods can be asked with nothing held.
    let Some(about_to_eat) = ({
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.inventory.block_in(slot)
    }) else {
        return false;
    };
    if !player_ate(ctx, handle.id, about_to_eat, slot) {
        return false;
    }
    // The owner's rules, after the mods and only for food -- a click on a
    // stone is the game's "nothing happened", not a rule's question. The
    // pack is sent back with the refusal: a client that already drew the
    // bite taken is put straight, as a refused edit's cell is.
    if primitive_shared::food::is_food(about_to_eat) {
        if let Some(why) = game::rules::may_eat(ctx, handle, about_to_eat) {
            game::rules::tell_refused(handle, &why);
            send_inventory(handle);
            return false;
        }
    }

    let (ate, outcome) = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let Some(stack) = state.inventory.slots().get(slot).copied().flatten() else {
            return false;
        };
        let block = stack.block;
        // **The bowl comes back, so it has to have somewhere to go**, and
        // that is asked before anything is eaten -- the jug's rule
        // (`a_jug_with_nowhere_to_put_the_empty_one_is_not_drunk_for_free`)
        // the other way round: eating first and then finding the pack full
        // would be a bowl that stopped existing. The last stew in a stack
        // leaves its own slot for its bowl. See `food::served_in`.
        let bowl = primitive_shared::food::served_in(block);
        if let Some(bowl) = bowl {
            if stack.count > 1 && !state.inventory.has_room_for(bowl, 1) {
                drop(state);
                handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::NowhereForBowl });
                return false;
            }
        }
        // How well it was cooked, off the stack rather than off the id: a
        // fine loaf and a poor one are the same block (`quality`).
        let outcome = state.vitals.eat_made(block, stack.quality());
        if matches!(outcome, survival::Outcome::Unchanged) {
            // Either it is not food or there is no room for it. Both are
            // "nothing happened", and the client greys the gesture out
            // for the first, so this is not worth an error message.
            return false;
        }
        state.inventory.take_from(slot, 1);
        if let Some(bowl) = bowl {
            let left = state.inventory.add(bowl, 1);
            debug_assert_eq!(left, 0, "the room for the bowl was asked for and is gone");
        }
        state.inventory_dirty = true;
        state.gesture.made(primitive_shared::protocol::Action::Eat);
        (true, outcome)
    };
    if ate {
        // **Said out loud, once, at the moment of the mistake.** The
        // same rule the stale river follows: what illness costs comes
        // slowly (`body::SICKNESS_PER_SECOND`), and a slow cost nobody
        // was warned about is a bug report rather than a lesson.
        let illness = primitive_shared::food::sickness_seconds(about_to_eat);
        if illness > 0.0 {
            use primitive_shared::notice::Notice;
            handle.send(ServerMessage::Notice {
                what: match primitive_shared::types::block_kind(about_to_eat) {
                    primitive_shared::types::BLOCK_TOADSTOOL => Notice::WrongCap,
                    primitive_shared::types::BLOCK_ROTTEN => Notice::MeatTurned,
                    _ => Notice::RawFlesh,
                },
            });
        }
        send_inventory(handle);
        send_nourishment(handle);
        // Weight changed, and weight decides what a fall costs.
        refresh_carried_weight(handle);
        // ...and whatever it did to them, which for one mushroom in this
        // world is take health -- possibly the last of it. Reported
        // through the one path that knows how to announce a death.
        report_vitals(ctx, handle, outcome);
        // The rules hear it eaten, where the mods heard it about to be:
        // a rule's effect is for food that went down, not for a meal the
        // full pack or a full belly then refused.
        game::rules::ate(ctx, handle, about_to_eat);
    }
    ate
}

// ---- what a player is wearing ----
//
// Two gestures and nothing else. There is no *moving* a garment between
// slots, because the slot a garment goes in is a fact about the garment
// (see `primitive_shared::equipment::slot_of`) -- so the whole surface
// is "put this on" and "take that off", and neither of them carries a
// destination for a client to get wrong or to lie about.

/// Puts on whatever is in a slot of the player's pack.
///
/// Whatever comes off goes back into the pack, and if it will not fit
/// the swap is refused outright rather than half done. That is the one
/// rule this function actually enforces: **a gesture that cannot be
/// completed must change nothing.** Taking the tunic off first and then
/// discovering there is nowhere to put it is how a player's second-best
/// coat stops existing.
pub(crate) fn equip_from_slot(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    slot: usize,
) {
    let changed: Option<primitive_shared::equipment::Slot> = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.vitals.is_dead() {
            return;
        }
        let Some(stack) = state.inventory.slots().get(slot).copied().flatten() else {
            return;
        };
        let Some(body_slot) = primitive_shared::equipment::slot_of(stack.block) else {
            return; // not a garment; the client should not have offered it
        };
        // Room for what is coming off, checked *before* anything moves.
        // The slot being vacated counts, which is what makes swapping a
        // helmet for a helmet work in a completely full pack.
        let displaced = state.equipment.in_slot(body_slot);
        if let Some(coming_off) = displaced {
            let single = state.inventory.count_in(slot) == 1;
            let room = single || state.inventory.has_room_for(coming_off.block, 1);
            if !room {
                drop(state);
                handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::NoRoomToTakeOff });
                return;
            }
        }
        // Out of the pack first, so the slot is free for the swap.
        let taken = state.inventory.take_slot(slot);
        let Some(taken) = taken else { return };
        // A garment stacks to one, so `take_slot` cannot have handed
        // back more -- but if a future block table says otherwise, the
        // remainder goes back rather than being eaten.
        if taken.count > 1 {
            state.inventory.add(taken.block, taken.count - 1);
        }
        let coming_off = state.equipment.wear(primitive_shared::inventory::Stack::worn(
            taken.block,
            1,
            taken.damage,
        ));
        // **The squares appear before the displaced piece looks for a
        // home.** Putting a rucksack on is the one equip that changes
        // how big the pack is, and doing it after the line below would
        // mean swapping one rucksack for another in a full pack fails
        // for want of a square that was about to exist.
        if body_slot == primitive_shared::equipment::Slot::Back {
            state.inventory.open_backpack();
        }
        if let Some(old) = coming_off {
            let left = state
                .inventory
                .put_in_slot(slot, old)
                .and_then(|rejected| {
                    // The freed slot was taken by something in between,
                    // which cannot happen under one lock -- belt and
                    // braces, and `add` cannot delete anything.
                    let over = state.inventory.add(rejected.block, rejected.count);
                    (over > 0).then_some(rejected.block)
                });
            debug_assert!(left.is_none(), "a displaced garment had nowhere to go");
        }
        state.inventory_dirty = true;
        state.equipment_dirty = true;
        Some(body_slot)
    };
    if let Some(slot) = changed {
        finish_equipment_change(ctx, handle, slot);
    }
}

/// Takes a piece off and puts it in the pack.
pub(crate) fn unequip_slot(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    slot: usize,
) {
    let Some(body_slot) = primitive_shared::equipment::Slot::from_index(slot) else {
        return; // an index off the end of the body
    };
    let changed = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.vitals.is_dead() {
            return;
        }
        let Some(worn) = state.equipment.in_slot(body_slot) else {
            return;
        };
        // **A rucksack with anything in it stays on.** The ten squares
        // it lends vanish the moment it comes off, and there is no good
        // answer to "where do the stacks in them go" -- see
        // `Inventory::close_backpack`, which argues the three bad ones.
        // Refused here, before anything moves, so the player gets a line
        // of text and a pack exactly as they left it.
        //
        // Asked against a *trial* copy rather than against the real one,
        // because `close_backpack` shortens the pack when it succeeds
        // and the piece still has to find a square afterwards.
        if body_slot == primitive_shared::equipment::Slot::Back {
            let mut trial = state.inventory.clone();
            if !trial.close_backpack() {
                drop(state);
                handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::EmptyRucksackFirst });
                return;
            }
            // ...and the square it lands in has to be one of the body's
            // own. `has_room_for` below counts the rucksack's ten as
            // room, which for every other garment is true and here is
            // the one case where it is not: they are about to stop
            // existing.
            if (0..primitive_shared::inventory::SLOTS)
                .all(|square| state.inventory.block_in(square).is_some())
            {
                drop(state);
                handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::PackFull });
                return;
            }
        }
        // Same rule as above: nowhere to put it means nothing happens,
        // rather than a garment that stops existing.
        if !state.inventory.has_room_for(worn.block, 1) {
            drop(state);
            handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::PackFull });
            return;
        }
        let Some(taken) = state.equipment.take(body_slot) else {
            return;
        };
        // Through `put_in_slot` into the first free square rather than
        // `add`, because `add` merges by block and a part-worn garment
        // must not merge with a fresh one -- the wear is on the stack.
        let mut placed = false;
        for square in 0..primitive_shared::inventory::SLOTS {
            if state.inventory.block_in(square).is_none() {
                state.inventory.put_in_slot(square, taken);
                placed = true;
                break;
            }
        }
        if !placed {
            // `has_room_for` said there was room, so this is
            // unreachable -- and if it ever is reached, the garment goes
            // back on rather than nowhere.
            state.equipment.wear(taken);
            return;
        }
        // **Last, and only once the rucksack itself has a square.** The
        // squares go away here rather than at the check above, because
        // between the two the piece has to be put somewhere and the
        // `!placed` arm puts it back on -- shortening the pack before
        // that would leave a player wearing a rucksack whose squares
        // were gone.
        if body_slot == primitive_shared::equipment::Slot::Back {
            let closed = state.inventory.close_backpack();
            debug_assert!(closed, "a rucksack that was empty a moment ago is not");
        }
        state.inventory_dirty = true;
        state.equipment_dirty = true;
        true
    };
    if changed {
        finish_equipment_change(ctx, handle, body_slot);
    }
}

// ---- what a jug carries when it is not carrying water ----
//
// Two gestures, and they are each other's inverse: pour a stack of dry
// goods into an empty jug, and tip the jug back out into the pack.
// What is in the jug lives in the slot's `damage` field -- see
// `inventory::jug_contents`, which is also where the encoding and the
// two designs it beat are written down.
//
// **Both of them are re-decided here from the server's own copy of the
// pack**, exactly as `equip_from_slot` is. The client offers the
// gesture, which means the client has already asked all three
// questions; asking them again costs two table lookups and is the
// difference between a rule and a suggestion. A client that skipped
// them would otherwise pour meat into a jug and stop its rot clock (see
// `types::pours` for why that is the one thing this must not allow).

/// Pours everything in `from` that will fit into the jug in `jug`.
///
/// Nothing is destroyed on any path out of this: what does not fit
/// stays in the slot it came from, so a half-filled jug and a
/// part-spent stack is the honest result of pouring twenty units into
/// a sixteen-unit jug.
pub(crate) fn pour_into_jug(handle: &Arc<players::PlayerHandle>, from: usize, jug: usize) {
    let poured = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.vitals.is_dead() {
            return;
        }
        // Pouring a slot into itself is not a gesture; it is also the
        // one index pair that would read the source after the jug had
        // already been rewritten.
        if from == jug {
            return;
        }
        let slots = state.inventory.slots();
        let (Some(source), Some(vessel)) = (
            slots.get(from).copied().flatten(),
            slots.get(jug).copied().flatten(),
        ) else {
            return;
        };
        if !primitive_shared::types::pours(source.block) {
            return;
        }
        if primitive_shared::types::block_kind(vessel.block)
            != primitive_shared::types::BLOCK_JUG
        {
            return;
        }
        // Empty, or already holding the same goods -- topping a jug up
        // is the commonest second pour and refusing it would mean
        // tipping it out first. A jug holding *something else* is
        // refused rather than swapped: one number describes one kind of
        // contents, and quietly replacing them is quietly deleting them.
        // The rule itself is `inventory::jug_room`, which a jug set down
        // on a shelf is asked by too -- one answer to "may this go in",
        // wherever the jug is.
        let already = primitive_shared::inventory::jug_contents(&vessel);
        let room = primitive_shared::inventory::jug_room(already, source.block);
        let moved = room.min(source.count);
        if moved == 0 {
            return;
        }
        let now = already.map_or(0, |(_, count)| count) + moved;
        let filled = primitive_shared::inventory::filled_jug(source.block, now);
        // Out of the source first and then straight in, under one lock:
        // there is no moment here where the goods are in neither slot
        // that anything else could observe.
        state.inventory.take_from(from, moved);
        // **Emptied and refilled rather than merged into.**
        // `put_in_slot` on a slot that already holds a jug takes the
        // "same block" arm, and that arm keeps the target's own
        // `damage` and moves nothing -- with a stack limit of one there
        // is no room, so the new contents would be silently dropped.
        // Taking the slot first makes it the empty arm, which writes
        // the whole stack including its `damage`.
        state.inventory.take_slot(jug);
        let rejected = state.inventory.put_in_slot(jug, filled);
        debug_assert!(rejected.is_none(), "a filled jug did not fit its own slot");
        state.inventory_dirty = true;
        true
    };
    if poured {
        send_inventory(handle);
        // The jug is heavier by exactly what went into it. See
        // `Stack::weight`, which is what makes that true.
        refresh_carried_weight(handle);
    }
}

/// Takes what is in the jug in `jug` out into the pack slot `to` -- all of
/// it, or half.
///
/// **The gesture opening a jug needed.** `empty_jug` tips everything into
/// wherever there is room, which is a shift-click; a player looking into a
/// jug of seeds and dragging a handful onto the square beside the hoe
/// wants them *there*, and some of them. What will not fit in `to` stays in
/// the jug.
///
/// `to` must be empty or already hold the same goods. Anything else would
/// be a swap with the inside of a jug, which is two pours at once and the
/// second one unchecked -- an axe swapped into a jug is exactly the vessel
/// inside a vessel `inventory::jug_room` exists to refuse.
///
/// One lock, the slot filled and the jug rewritten together, so there is
/// no moment in which the goods are in both places or in neither.
pub(crate) fn take_from_jug(
    handle: &Arc<players::PlayerHandle>,
    jug: usize,
    to: usize,
    portion: primitive_shared::inventory::Portion,
) {
    use primitive_shared::inventory::{filled_jug, jug_contents, Stack, SLOTS};
    let taken = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.vitals.is_dead() || jug == to || to >= SLOTS {
            return;
        }
        let Some(vessel) = state.inventory.slots().get(jug).copied().flatten() else {
            return;
        };
        let Some((goods, count)) = jug_contents(&vessel) else {
            return; // not a jug, or an empty one
        };
        match state.inventory.slots()[to] {
            None => {}
            Some(there) if there.block == goods => {}
            Some(_) => return,
        }
        // Rounded up, the rule every other half gesture follows: half of
        // one seed is the seed. A said number is never more than is in the
        // jug. Both are `Portion::of`.
        let wanted = portion.of(count);
        if wanted == 0 {
            return;
        }
        let left = state.inventory.put_in_slot(to, Stack::new(goods, wanted));
        let moved = wanted - left.map_or(0, |left| left.count);
        if moved == 0 {
            return;
        }
        // Emptied and refilled rather than merged into, for the reason
        // `pour_into_jug` gives: a stack limit of one leaves no room to
        // merge a new `damage` into.
        state.inventory.take_slot(jug);
        let rejected = state.inventory.put_in_slot(jug, filled_jug(goods, count - moved));
        debug_assert!(rejected.is_none(), "a jug did not fit back into its own slot");
        state.inventory_dirty = true;
        true
    };
    if taken {
        // No weight to refresh: the grain moved from a jug in the pack to
        // a square of the same pack, and weighs what it weighed.
        send_inventory(handle);
    }
}

/// Tips a jug out into the pack.
///
/// What will not fit stays in the jug. The alternative -- refusing the
/// whole gesture unless every unit fits -- reads as a jug that cannot
/// be emptied at all when a player most needs the thing in it, and the
/// alternative to *that* is goods on the floor of a screen with no
/// floor.
pub(crate) fn empty_jug(handle: &Arc<players::PlayerHandle>, slot: usize) {
    let tipped = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.vitals.is_dead() {
            return;
        }
        let Some(vessel) = state.inventory.slots().get(slot).copied().flatten() else {
            return;
        };
        let Some((block, count)) = primitive_shared::inventory::jug_contents(&vessel) else {
            return; // not a jug, or an empty one
        };
        // The jug is emptied *first*, and then the goods are offered to
        // the pack. Doing it the other way round means `add` can find
        // room, and then the jug has to be emptied by a second step
        // that has no way of failing but is a second step all the same;
        // this way there is exactly one moment where the goods exist
        // twice and it is inside the same lock as the moment they do
        // not. Whatever `add` hands back goes straight back in below,
        // so no path leaves the pack holding less than it started with.
        state.inventory.take_slot(slot);
        state.inventory.put_in_slot(
            slot,
            primitive_shared::inventory::Stack::new(vessel.block, 1),
        );
        let left = state.inventory.add(block, count);
        if left > 0 {
            // Whatever had nowhere to go goes back in the jug rather
            // than nowhere at all.
            state.inventory.take_slot(slot);
            state
                .inventory
                .put_in_slot(slot, primitive_shared::inventory::filled_jug(block, left));
        }
        state.inventory_dirty = true;
        left < count
    };
    if tipped {
        send_inventory(handle);
        refresh_carried_weight(handle);
    }
}

/// Everything a change of clothes has to update, in one place.
///
/// Three things follow from what a player is wearing: what they are
/// carrying, what they are told they have on, and how heavy they are.
///
/// Two things deliberately need nothing here. **Warmth** is recomputed
/// by the tick loop from the worn set every time, so there is no cached
/// insulation to invalidate. **Speed** is the client's: it reads the
/// same `equipment::Worn::mobility` off the same `EquipmentState` this
/// sends, and the anti-cheat needs no telling because armour can only
/// ever make a player *slower* -- its speed check is an upper bound, and
/// a bound nobody is trying to reach is a bound that stays correct.
///
/// `block` is what is on that part of the body now, or zero for bare --
/// which is what `Event::EquipmentChanged` carries, and is the one thing
/// a mod cannot work out for itself from the fact that something moved.
fn finish_equipment_change(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    slot: primitive_shared::equipment::Slot,
) {
    send_inventory(handle);
    send_equipment(handle);
    refresh_carried_weight(handle);
    let now = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.equipment.in_slot(slot).map(|stack| stack.block)
    };
    equipment_changed(ctx, handle.id, now.unwrap_or(0), slot);
}

/// Pushes the worn set to its owner, if it has changed.
pub(crate) fn send_equipment(handle: &Arc<players::PlayerHandle>) {
    let equipment = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if !state.equipment_dirty {
            return;
        }
        state.equipment_dirty = false;
        state.equipment.clone()
    };
    // Owed again if the queue refused it, for the pack's reason
    // (`send_inventory`): a coat drawn on that the server took off.
    if !handle.send(ServerMessage::EquipmentState { equipment }) {
        handle.state.lock().unwrap_or_else(|e| e.into_inner()).equipment_dirty = true;
    }
}

/// Leaves a pat of dung beside a player who is due, if there is anywhere to
/// put one.
///
/// **Beside the feet, never under them.** A block written into the cell a
/// player is standing in is a body inside a block, which the collider pushes
/// out of and the anticheat then corrects -- a jolt for something that should
/// pass unnoticed. A neighbouring cell of air over ground that holds a roof
/// (`blocks_the_sky`, so not water, a fire or a doorway) is enough; with none,
/// nothing is left and the debt waits for the next survey.
fn leave_dung(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, feet: (i32, i32, i32)) {
    use primitive_shared::types::{blocks_the_sky, is_air, BLOCK_DUNG};
    let spot = [(1, 0), (0, 1), (-1, 0), (0, -1)].into_iter().map(|(dx, dz)| (feet.0 + dx, feet.1, feet.2 + dz)).find(|&(x, y, z)| {
        ctx.world.cached_block(x, y, z).is_some_and(is_air)
            && ctx.world.cached_block(x, y - 1, z).is_some_and(blocks_the_sky)
    });
    let Some(at) = spot else {
        return;
    };
    if !ctx.world.set_block(at.0, at.1, at.2, BLOCK_DUNG) {
        return;
    }
    broadcast_block(ctx, at, BLOCK_DUNG);
    handle.state.lock().unwrap_or_else(|e| e.into_inner()).vitals.went();
}

/// Leaves a pat of dung beside a kept animal standing at `feet`.
///
/// **`leave_dung`'s rule, and for its reason**: beside the feet, on ground
/// that holds a roof, never in the cell the body is in -- there it would be
/// an animal standing inside a block. With nowhere to put it, nothing is
/// left: a flock packed wall to wall in a pen of bare stone is a pen with
/// nowhere to foul, and that is not worth a special case.
///
/// **This is the dung the field was waiting for** (`manure_the_furrow_under`):
/// a pen put on a tired strip for a few days leaves it dunged where the flock
/// stood, and the pats are cleared into the furrows. Rejected: dung as an
/// item carried from the pen, for `BLOCK_DUNG`'s reason -- carried muck is a
/// way to foul somebody's house.
fn lay_animal_dung(ctx: &Arc<Context>, feet: (f64, f64, f64)) {
    use primitive_shared::types::{blocks_the_sky, is_air, BLOCK_DUNG};
    let (x, y, z) = (feet.0.floor() as i32, feet.1.floor() as i32, feet.2.floor() as i32);
    let spot = [(1, 0), (0, 1), (-1, 0), (0, -1)].into_iter().map(|(dx, dz)| (x + dx, y, z + dz)).find(|&(x, y, z)| {
        ctx.world.cached_block(x, y, z).is_some_and(is_air)
            && ctx.world.cached_block(x, y - 1, z).is_some_and(blocks_the_sky)
    });
    let Some(at) = spot else {
        return;
    };
    if ctx.world.set_block(at.0, at.1, at.2, BLOCK_DUNG) {
        broadcast_block(ctx, at, BLOCK_DUNG);
    }
}

/// One bite out of the haystack at `at`: a stack of one fewer, and nothing
/// once the last is eaten (`types::haystack_holding`). A cell that is not a
/// stack any more -- broken between the step and now -- is left alone; the
/// sheep ate from a stack that was there when it ate.
/// Is this a piece of meat a fox would take? Anything the diet counts as
/// meat (`food::Group::Meat`): raw or cooked, dried or salted, a fish or a
/// haunch. A fox is not particular.
fn is_meat(block: primitive_shared::types::BlockId) -> bool {
    primitive_shared::food::group(block) == Some(primitive_shared::food::Group::Meat)
}

/// Writes what an animal did to a cell (`animals::Edit`), with the broadcast
/// and the wake-up every other edit gets -- the water beside a new stick of
/// dam has to be re-examined, or the flow runs on past it until something
/// else nearby moves.
///
/// **Each edit checks the cell again**, because the animal decided on the
/// last thought and the world may have moved since: a stick is laid only on
/// water, a bush is stripped only while it has berries, a carcass is gnawed
/// only while there is a carcass.
fn apply_animal_edit(ctx: &Arc<Context>, edit: logic::animals::Edit) {
    use logic::animals::Edit;
    use primitive_shared::types::{block_kind, is_carcass, is_liquid, BLOCK_AIR, BLOCK_BARE_BUSH, BLOCK_BEAVER_DAM, BLOCK_BERRY_BUSH, BLOCK_WILD_HIVE};
    let (at, next) = match edit {
        // **A stick on moving water.** The water in the cell goes with the
        // cell, as it does under a stone dropped into a lake or a trap set in
        // a stream (`types::BLOCK_FISH_TRAP`): at most one cell's worth, on
        // a front that is thin because it is moving.
        Edit::Dam(at) => {
            if !ctx.world.cached_block(at.0, at.1, at.2).is_some_and(is_liquid) {
                return;
            }
            (at, BLOCK_BEAVER_DAM)
        }
        Edit::Forage(at) => match ctx.world.cached_block(at.0, at.1, at.2) {
            Some(block) if block_kind(block) == BLOCK_BERRY_BUSH => (at, BLOCK_BARE_BUSH),
            Some(block) if block_kind(block) == BLOCK_WILD_HIVE => {
                let honey = primitive_shared::bees::honey_in(block);
                if honey == 0 {
                    return;
                }
                (at, primitive_shared::bees::with_honey(block, honey - 1))
            }
            _ => return,
        },
        // **A cut's worth gone** from a carcass nobody came back for: the
        // stage moves on as if a knife had taken it, and what came off is in
        // the fox. The last cut takes the carcass away.
        Edit::Gnaw(at) => {
            let Some(block) = ctx.world.cached_block(at.0, at.1, at.2).filter(|&b| is_carcass(b)) else {
                return;
            };
            let Some(species) = primitive_shared::animals::Species::of_carcass(block) else {
                return;
            };
            let next = primitive_shared::animals::butchering_stage(block) + 1;
            if next >= species.butchering().len() {
                (at, BLOCK_AIR)
            } else {
                (at, primitive_shared::animals::carcass_at_stage(species, next))
            }
        }
        // **A squirrel's cache**, in an empty cell over earth: a scuff of
        // leaves the cell above the ground, which is what a player finds. A
        // cell somebody has built in since is nobody's cache.
        Edit::Cache(at) => {
            let empty = ctx.world.cached_block(at.0, at.1, at.2) == Some(BLOCK_AIR);
            let earth = ctx.world.cached_block(at.0, at.1 - 1, at.2).is_some_and(primitive_shared::types::is_collidable);
            if !empty || !earth {
                return;
            }
            (at, primitive_shared::types::BLOCK_SQUIRREL_CACHE)
        }
        // ...dug up again by its squirrel, and eaten: only if it is still
        // there -- a player who robbed it first has the nuts.
        Edit::Dig(at) => {
            if !ctx.world.cached_block(at.0, at.1, at.2).is_some_and(|b| block_kind(b) == primitive_shared::types::BLOCK_SQUIRREL_CACHE) {
                return;
            }
            (at, BLOCK_AIR)
        }
        // **An ostrich's scrape with its clutch**, on the cell the flock arrived
        // in, if it is still empty ground.
        Edit::Nest(at, eggs) => {
            let empty = ctx.world.cached_block(at.0, at.1, at.2) == Some(BLOCK_AIR);
            let ground = ctx.world.cached_block(at.0, at.1 - 1, at.2).is_some_and(primitive_shared::types::is_collidable);
            if !empty || !ground {
                return;
            }
            (at, primitive_shared::types::ostrich_nest(eggs))
        }
    };
    if ctx.world.set_block(at.0, at.1, at.2, next) {
        ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
        broadcast_block(ctx, at, next);
        ctx.falling.lock().unwrap_or_else(|e| e.into_inner()).on_block_changed(at.0, at.1, at.2);
        notify_mechanics(ctx, at.0, at.1, at.2);
    }
}

fn bite_the_haystack(ctx: &Arc<Context>, at: (i32, i32, i32)) {
    use primitive_shared::types::{hay_in_stack, haystack_holding};
    if ctx.world.cached_block(at.0, at.1, at.2).and_then(hay_in_stack).is_none() {
        return;
    }
    // **A column of stacks is eaten from its top.** A stack is as tall as
    // the hay left in it (`types::block_layers`), and a stack on a stack --
    // two high is how the showcase builds them -- does not come down into
    // the eighths a bite leaves under it, because a stack is not a drift
    // (`types::adds_to_its_layers`). A bite out of the lower one would hang
    // the upper over a gap that grew a day at a time. The animal reached
    // for the stack it stands at; the bite comes off the top of that
    // stack's column, and the bottom stack is the last to go.
    let mut at = at;
    while ctx.world.cached_block(at.0, at.1 + 1, at.2).and_then(hay_in_stack).is_some() {
        at.1 += 1;
    }
    let Some(left) = ctx.world.cached_block(at.0, at.1, at.2).and_then(hay_in_stack) else {
        return;
    };
    let next = haystack_holding(left.saturating_sub(1));
    if ctx.world.set_block(at.0, at.1, at.2, next) {
        ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
        broadcast_block(ctx, at, next);
        // The last bite leaves air, and whatever stood on the stack falls.
        ctx.falling.lock().unwrap_or_else(|e| e.into_inner()).on_block_changed(at.0, at.1, at.2);
        notify_mechanics(ctx, at.0, at.1, at.2);
    }
}

/// A right click on an animal with something to tend it with
/// (`ClientMessage::TendAnimal`): the animal decides (`Animals::tend`), and
/// the pack pays for what it decided -- one feed, the knife's wear and the
/// wool, a bowl for a bowl of milk.
///
/// **The pack is checked for room before the animal is asked**, for the wool
/// and the milk: a fleece taken off a sheep into a full pack would be wool
/// lost, and the sheep would be bare for three days for nothing.
pub(crate) fn tend_animal(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    target: primitive_shared::protocol::EntityId,
) {
    use primitive_shared::types::{block_kind, is_knife, BLOCK_BOWL, BLOCK_BOWL_MILK, BLOCK_WOOL};
    // **A knife on a horse takes its tack off** (`Animals::unbuckle`). Its
    // own way before the wool's room is checked below: the pack is asked a
    // different question -- room for the bags and their load, not for a
    // fleece -- and a pack full of wool is no reason a saddle cannot come off.
    let knife = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.inventory.block_in(state.selected_slot).is_some_and(is_knife)
    };
    if knife && ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).horse_at(target).is_some() {
        horses::unbuckle(ctx, handle, target);
        return;
    }
    let (eye, held, slot) = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.vitals.is_dead() {
            return;
        }
        let eye = (
            state.position.0,
            state.position.1 + f64::from(primitive_shared::geometry::EYE_HEIGHT),
            state.position.2,
        );
        let slot = state.selected_slot;
        let held = state.inventory.block_in(slot);
        let room = match held {
            Some(h) if is_knife(h) => state.inventory.has_room_for(BLOCK_WOOL, primitive_shared::husbandry::FLEECE_WOOL),
            // The milk goes where the bowl was if it was the last one, and
            // needs a slot of its own otherwise.
            Some(h) if block_kind(h) == BLOCK_BOWL => {
                state.inventory.count_in(slot) == 1 || state.inventory.has_room_for(BLOCK_BOWL_MILK, 1)
            }
            _ => true,
        };
        if !room {
            drop(state);
            handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::PackFull });
            return;
        }
        (primitive_shared::geometry::narrow(eye), held, slot)
    };
    let tended = {
        let mut animals = ctx.animals.lock().unwrap_or_else(|e| e.into_inner());
        animals.tend(target, eye, held)
    };
    let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
    match tended {
        animals::Tended::Refused(why) => {
            drop(state);
            handle.send(ServerMessage::Notice { what: why });
            return;
        }
        animals::Tended::Fed { gentled, tamed } => {
            state.inventory.take_from(slot, 1);
            if gentled {
                handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::HorseTakesFood });
            }
            // The feed that tamed it is said: see `Notice::AnimalTamed`.
            if tamed {
                handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::AnimalTamed });
            }
        }
        // The saddle or the bags in the hand went onto the horse.
        animals::Tended::Saddled | animals::Tended::Bagged => {
            state.inventory.take_from(slot, 1);
        }
        animals::Tended::Shorn(wool) => {
            state.inventory.wear_tool(slot);
            state.inventory.add(BLOCK_WOOL, wool);
        }
        animals::Tended::Milked => {
            if state.inventory.count_in(slot) == 1 {
                state.inventory.retype_slot(slot, BLOCK_BOWL_MILK);
            } else {
                state.inventory.take_from(slot, 1);
                state.inventory.add(BLOCK_BOWL_MILK, 1);
            }
        }
    }
    state.inventory_dirty = true;
    drop(state);
    send_inventory(handle);
}

/// Digs a pat of dung cleared from `at` into the furrow under it, if there is
/// one: the furrow is dressed, exactly as ash dresses it
/// (`wildfire::dressed`), and a tired one is rested by the same stroke.
///
/// **Muck is what a field was fed with before anything else was**, and the
/// dung already existed with nothing to do (`types::BLOCK_DUNG`). It stays
/// no item -- carrying it about would be a way to foul somebody's house --
/// so the only dung a field gets is dung dropped on it, and a body that is
/// due waits for the open air (`comfort::goes_now`). Where a player goes is
/// now a choice with a use: the fallow strip beside the wheat, rather than
/// the doorstep, where it is filth to everybody's comfort.
///
/// Rejected: dung fertilising the ground it lies on by itself, on a clock.
/// It would be a second fallow timer beside the one the furrow already has,
/// and a pat nobody clears is filth that nobody chose to put to use.
pub(crate) fn manure_the_furrow_under(ctx: &Arc<Context>, at: (i32, i32, i32)) {
    let below = (at.0, at.1 - 1, at.2);
    let Some(ground) = ctx.world.cached_block(below.0, below.1, below.2) else {
        return;
    };
    // ...or into a pot it was lying on: two doses of feed
    // (`garden::dose`), the richest a pot is given -- and the one a pot
    // stood in a pen for a few days earns.
    let Some(field) = primitive_shared::wildfire::dressed(ground).or_else(|| {
        primitive_shared::garden::fed(ground, primitive_shared::garden::dose(primitive_shared::types::BLOCK_DUNG)?)
    }) else {
        return;
    };
    if !ctx.world.set_block(below.0, below.1, below.2, field) {
        return;
    }
    ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
    notify_mechanics(ctx, below.0, below.1, below.2);
    broadcast_block(ctx, below, field);
}

/// Tells a player how warm they are and how much water they have left.
fn send_body(handle: &Arc<players::PlayerHandle>) {
    let (temperature_c, comfort, hydration, fatigue, recovery, wetness, grime, diet_groups) = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let temperature_c = state.vitals.temperature();
        let hydration = state.vitals.hydration_fraction();
        // The tiredness the body *feels* (`Vitals::felt_fatigue`): a body
        // weak from thirst walks and reads as worn out, and the client
        // predicts the pace from this number.
        state.body_reported = (temperature_c, hydration, state.vitals.felt_fatigue());
        state.recovery_reported = state.vitals.recovery();
        (
            temperature_c,
            state.vitals.comfort(),
            hydration,
            state.vitals.felt_fatigue(),
            state.vitals.recovery(),
            // **Read on this message's gate, not on one of their own.**
            // Wetness, grime and the diet count are read by the pack
            // screen's health page and by nothing that has to be exact:
            // a number a tenth of a second stale on a page the player
            // opened deliberately is invisible, and three more gates
            // would be three more reasons to send a packet.
            state.vitals.wetness(),
            state.vitals.grime(),
            state.vitals.diet_groups().min(u8::MAX as usize) as u8,
        )
    };
    handle.send(ServerMessage::Body {
        temperature_c,
        comfort,
        hydration,
        fatigue,
        recovery,
        wetness,
        grime,
        diet_groups,
    });
}

/// Tells a player what is wrong with them, if it has changed enough to
/// draw since they were last told. See `Injuries::worth_reporting`.
///
/// Called every tick and almost always free: the comparison is two
/// hundred-byte values side by side, and it is what stands between a
/// bleeding player and a packet a tick.
pub(crate) fn send_injuries(handle: &Arc<players::PlayerHandle>) {
    let injuries = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if !state.vitals.needs_injury_report(&state.injuries_reported) {
            return;
        }
        let now = *state.vitals.injuries();
        state.injuries_reported = now;
        now
    };
    handle.send(ServerMessage::Injuries { injuries });
}

/// Tells a player they are on the ground, or up off it, when that changed
/// -- or when something took time off the clock. See
/// `ServerMessage::Downed` for why the clock itself is not sent.
pub(crate) fn send_downed(handle: &Arc<players::PlayerHandle>) {
    let down = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if !state.vitals.take_downed_report() {
            return;
        }
        state.vitals.downed()
    };
    handle.send(ServerMessage::Downed { down });
}

/// One tick of a downed body, from the tick loop: its clock, and getting
/// it off whatever it was on when it went down.
///
/// **A body that gives out comes off whatever it was on.** Getting into a
/// bed, onto a seat, a horse or the oars is refused from the ground
/// (`use_block`, `barred_while_downed`) -- and so is every way *off* them:
/// `StandUp`, `Dismount`, `Rein`, `Row`. A rider downed by a bite was
/// therefore carried on by a horse nobody could steer or leave, a rower sat
/// pinned at the oars (a rower's transforms are dropped) and could not crawl
/// to anything, and a sleeper the night starved woke in a bed they could not
/// get out of -- until the clock ran out on every one of them. Here, once a
/// tick, rather than at each of the twenty places health is taken: a tick
/// late is a twentieth of a second on the saddle.
fn step_downed_body(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, dt: f32) {
    let (outcome, perched) = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let outcome = state.vitals.step_downed(dt);
        let perched = state.vitals.is_downed()
            && (state.sleeping_in.is_some()
                || state.sitting_on.is_some()
                || state.rowing.is_some()
                || state.riding.is_some());
        (outcome, perched)
    };
    if perched {
        stand_up(ctx, handle, None);
    }
    report_vitals(ctx, handle, outcome);
    send_downed(handle);
}

/// A downed player lets go: dead now, down the ordinary path, with the
/// words of whatever put them on the ground. The respawn key while down,
/// and a connection closing on a body that is down (see the field note on
/// `survival::Vitals::downed` for why leaving is dying). Nothing for
/// anybody who is not down.
pub(crate) fn give_up(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>) {
    let outcome = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.vitals.give_up()
    };
    report_vitals(ctx, handle, outcome);
    send_downed(handle);
}

/// **Another player's hands on a downed body**: `ClientMessage::HelpUp`.
///
/// What the helper is holding has to be what the body is waiting for
/// (`downed::Rescue::can_be_helped`): a dressing on a bite, a splint on a
/// fall, something to eat for the starving and a jug for the parched or
/// the sick. It is spent from the *helper's* pack and done to the *downed*
/// body through the same `Vitals` calls the body would have made itself --
/// `treat`, `eat`, `drink_water` -- so a mouthful given is billed and
/// credited exactly as a mouthful taken, and the raise comes on the downed
/// player's next tick through `step_downed`, the one door every rescue uses.
///
/// Rejected: **helping up with an empty hand.** It would make a second
/// player a free rescue from anything, and the table in `downed` is a
/// table of *what saves you*; a friend is somebody who brought it, not a
/// substitute for it. The states -- warmth, cool, clean air -- cannot be
/// handed over at all, and nothing carries a player to them; a friend can
/// still build the fire where the body lies, which is the same rescue
/// arrived at by the world.
///
/// **Three locks, never two at once**, as `melee_attack` takes them: two
/// players helping each other on two connection tasks would otherwise be a
/// deadlock. The item is taken out first and put back if the body turns
/// out not to want it after all (dead in between, or raised by somebody
/// else), so nothing is spent on nothing.
pub(crate) fn help_up(ctx: &Arc<Context>, helper: &Arc<players::PlayerHandle>, target: PlayerId) {
    use primitive_shared::downed::Rescue;
    use primitive_shared::injury::{Part, Treatment};
    if target == helper.id {
        return;
    }
    let Some(downed) = ctx.registry.get(target) else {
        return;
    };
    let (from, slot, held) = {
        let state = helper.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.vitals.is_dead() || state.vitals.is_downed() {
            return;
        }
        (state.position, state.selected_slot, state.inventory.block_in(state.selected_slot))
    };
    let Some(held) = held else {
        return;
    };
    let rescue = {
        let state = downed.state.lock().unwrap_or_else(|e| e.into_inner());
        if !primitive_shared::combat::within_reach(from, state.position, None) {
            return;
        }
        match state.vitals.downed() {
            Some(down) => down.rescue(),
            None => return,
        }
    };
    // What the hand holds, as the rescue it is. A food that comes in a bowl
    // is the downed player's own to eat: handing somebody stew leaves the
    // question of whose pack the bowl goes back into, and the answer
    // "nobody's" is a bowl that stopped existing.
    let fits = match rescue {
        Rescue::Dressing | Rescue::Splint => Treatment::of(held).is_some_and(|t| rescue.by_treatment(t)),
        Rescue::Food => {
            primitive_shared::food::is_food(held) && primitive_shared::food::served_in(held).is_none()
        }
        Rescue::Water => primitive_shared::types::emptied_vessel(held).is_some(),
        Rescue::Warmth | Rescue::Cooling | Rescue::Air => false,
    };
    if !fits {
        return;
    }
    // Out of the helper's hand...
    {
        let mut state = helper.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.inventory.block_in(slot) != Some(held) {
            return;
        }
        // Room for the empty jug before the full one goes, on
        // `drink_from_slot`'s rule: the last one in a slot leaves its own
        // room, and anything else has to find some.
        if let Some(empty) = primitive_shared::types::emptied_vessel(held) {
            if state.inventory.count_in(slot) > 1 && !state.inventory.has_room_for(empty, 1) {
                return;
            }
        }
        if state.inventory.take_from(slot, 1) == 0 {
            return;
        }
        state.inventory_dirty = true;
    }
    // ...onto the body...
    let done = {
        let mut state = downed.state.lock().unwrap_or_else(|e| e.into_inner());
        state.vitals.is_downed()
            && match rescue {
                Rescue::Dressing | Rescue::Splint => state.vitals.treat(Part::Torso, held).is_ok(),
                Rescue::Food => !matches!(state.vitals.eat(held), survival::Outcome::Unchanged),
                Rescue::Water => state.vitals.drink_water(
                    primitive_shared::types::vessel_water(held),
                    primitive_shared::body::JUG_HYDRATION,
                ),
                Rescue::Warmth | Rescue::Cooling | Rescue::Air => false,
            }
    };
    // ...and what comes back, or the thing itself if it was not wanted.
    {
        let mut state = helper.state.lock().unwrap_or_else(|e| e.into_inner());
        let back = if done { primitive_shared::types::emptied_vessel(held) } else { Some(held) };
        if let Some(back) = back {
            // Room was made for it above: the thing itself goes back where it
            // came from, and the jug's room was asked for before it was taken.
            let left = state.inventory.add(back, 1);
            debug_assert_eq!(left, 0, "what the helper held had nowhere to go back to");
            state.inventory_dirty = true;
        }
    }
    send_inventory(helper);
    refresh_carried_weight(helper);
    if done {
        send_injuries(&downed);
        send_nourishment(&downed);
        send_body(&downed);
        if ctx.options.logging {
            say!(ctx.admin.log, "[survival] {} helps {} up", helper.username, downed.username);
        }
    }
}

/// Puts what is in a slot of the pack on a part of the body.
///
/// **Read, judged and spent under one lock**, so the bandage that is
/// checked is the bandage that is taken: a pack snapshot changing between
/// "is this a bandage" and "take one" would be a player dressing a wound
/// with a stone. A refusal keeps the item and says why, in words -- a
/// silent nothing on the mannequin reads as the drop having missed, and
/// the player tries again with the same bandage on the same clean leg.
pub(crate) fn treat_from_slot(handle: &Arc<players::PlayerHandle>, slot: usize, part: usize) {
    use primitive_shared::injury::{Part, Refusal, Treatment};
    let Some(part) = Part::from_index(part) else {
        return;
    };
    let verdict = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let Some(block) = state.inventory.block_in(slot) else {
            return;
        };
        match state.vitals.treat(part, block) {
            Ok(kind) => {
                state.inventory.take_from(slot, 1);
                state.inventory_dirty = true;
                Ok(kind)
            }
            Err(refusal) => Err((refusal, Treatment::of(block))),
        }
    };
    match verdict {
        Ok(_) => {
            send_inventory(handle);
            send_injuries(handle);
            // A bandage weighs next to nothing, and the load is still the
            // load a fall is judged against.
            refresh_carried_weight(handle);
        }
        Err((Refusal::NotATreatment, _)) | Err((_, None)) => {}
        // The part and the dressing are not named: the player has just
        // chosen both, and naming them was English the client could not
        // put into their language.
        Err((Refusal::NothingItHelps, Some(_))) => {
            handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::NothingItWouldHelp });
        }
    }
}

/// A swing at something that is not a player.
///
/// The reach and the cooldown are the same ones a punch at a player
/// uses, because it is the same swing -- see `melee_attack`. What is
/// different is what a tool is worth: an animal is the one thing in the
/// world where the *edge* matters rather than the tier, so a knife hits
/// harder than a fistful of dirt.
pub(crate) fn attack_animal(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    target: primitive_shared::protocol::EntityId,
    aim: Option<[f32; 3]>,
) {
    use primitive_shared::combat;

    let (from, damage, poison, reach, in_hand) = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.vitals.is_dead() {
            return;
        }
        let now = Instant::now();
        // **The weapon's own rhythm, not one rhythm for all of them.**
        // A knife swings half again as often as a fist and a spear
        // rather less often, so the refusal here has to ask what is in
        // the hand -- read before the check rather than after it, which
        // is the whole of the change. See `combat::swing_seconds`.
        // ...and what a struck arm leaves of it (`combat::swing_seconds_hurt`).
        let held = state.inventory.block_in(state.selected_slot);
        let arm = state.vitals.arm_hurt();
        let ready = state.last_swing.is_none_or(|last| {
            now.saturating_duration_since(last).as_secs_f32()
                >= combat::swing_seconds_hurt(held, arm) - combat::COOLDOWN_SLACK_SECS
        });
        if !ready {
            return;
        }
        state.last_swing = Some(now);
        // A wind-up the client announced has set the figure swinging already
        // (`fight::wind_up`); asked before `lands`, which takes it.
        let shown = state.fight.winding(now, held);
        // **A wind-up struck before it lands is a blow lost**, and a dazed
        // head strikes nothing: the swing's time is spent either way. See
        // `fight::Fighter::lands`.
        if state.fight.lands(now, held).is_err() {
            return;
        }
        // Seen by everybody near, hit or miss: the arm moved either way --
        // from the wind-up, or from here for a client that announced none.
        if !shown {
            state.gesture.made(primitive_shared::protocol::Action::Strike);
        }
        // The blow's breath, as at a person (`melee_attack`).
        let cost = primitive_shared::breath::effort(held);
        let recovery = state.vitals.recovery();
        let tired = state.fight.exert(now, recovery, cost);
        handle.send(ServerMessage::Exerted { spent: cost });
        (
            (
                state.position.0,
                state.position.1 + f64::from(primitive_shared::geometry::EYE_HEIGHT),
                state.position.2,
            ),
            // ...less what a broken arm cannot put behind it. See
            // `injury::BROKEN_ARM_STRENGTH`.
            hunting_damage(held) * state.vitals.strength_factor() * tired,
            // **Fly agaric on the point, if there is any.** The paste
            // lives in the weapon's own id (`types::is_poisoned`), so
            // this is a question about what is in the hand and nothing
            // else -- read here, inside the lock that already has the
            // pack open.
            if held.is_some_and(primitive_shared::types::is_poisoned) {
                primitive_shared::combat::POISON_SECONDS
            } else {
                0.0
            },
            combat::reach_with(held),
            // Carried out of the lock for the crab: what is in the hand
            // decides whether a claw can reach the hand back (see below).
            held,
        )
    };

    // **The owner's rules** (`game::rules::may_strike_animal`): the swing's
    // time is spent, as a miss's is, and nothing has touched the animal.
    // A raft is not an animal, and a rule about blows is not asked about one.
    if primitive_shared::protocol::entity_source(target) != Some(primitive_shared::protocol::EntitySource::Raft) {
        if let Some(why) = game::rules::may_strike_animal(ctx, handle, target) {
            game::rules::tell_refused(handle, &why);
            return;
        }
    }

    // **A raft takes the same swing** -- the same cooldown and the same
    // reach, spent above -- and is not an animal: no edge matters, no paste
    // is spent and no blade is worn on timber. See `rafts::strike`.
    if primitive_shared::protocol::entity_source(target)
        == Some(primitive_shared::protocol::EntitySource::Raft)
    {
        rafts::strike(ctx, handle, target, primitive_shared::geometry::narrow(from), reach);
        return;
    }

    let (struck, species, part) = {
        let mut animals = ctx.animals.lock().unwrap_or_else(|e| e.into_inner());
        let species = animals
            .species_index(target)
            .and_then(|i| primitive_shared::animals::Species::ALL.get(i as usize).copied());
        // **Where the blow lands, off the server's own copy of the animal**
        // and the direction the client was looking (`hit`). A blow sent
        // without a look lands where it always did: on the animal, nowhere
        // in particular.
        let part = aim.and_then(|aim| animals.aimed_part(target, from, (aim[0], aim[1], aim[2])));
        let struck = match part {
            Some(part) => animals.strike_on(target, primitive_shared::geometry::narrow(from), reach, damage, poison, part),
            None => animals.strike_poisoned(target, primitive_shared::geometry::narrow(from), reach, damage, poison),
        };
        (struck, species, part)
    };
    // The owner's rules hear a blow that landed, with the lock let go.
    if let (Some(species), false) = (species, matches!(struck, animals::Struck::Missed)) {
        let killed = matches!(struck, animals::Struck::Killed { .. });
        game::rules::animal_hurt(ctx, Some(handle), target, species, damage, killed);
    }
    // The flinch, for everybody watching: the animal jerks away from where
    // it was struck.
    if let (Some(part), false) = (part, matches!(struck, animals::Struck::Missed)) {
        logic::fight::broadcast_near(
            ctx,
            from,
            ServerMessage::Flinch { player: None, entity: Some(target), part: part.index() as u8, blocked: false },
        );
    }

    // **A crab pinches the hand that closes on it**, and only a hand: with
    // anything in it the blow lands from further off than a claw reaches.
    //
    // Here rather than in `Animals`, because what comes back out of a blow
    // has to reach the player who threw it, and the animals module is given
    // player *positions* and not player handles -- the same line `raid` is
    // on the other side of. It is not a `Blow` either: a `Blow` is something
    // an animal decided to do on its own tick, and this is the answer to a
    // gesture, in the same breath as the gesture.
    //
    // **Killed or not, it pinches** -- what it takes is the grab reaching
    // it, and a swing that missed reached nothing. A crab killed outright
    // still got its claw in first, and the alternative -- a nip only when
    // the crab survives -- would make the whole mechanic vanish on the
    // player's first morning, because a fist kills a crab in one. Half a
    // point is what the first evening on a beach costs; see `Species::Crab`.
    if species == Some(primitive_shared::animals::Species::Crab)
        && in_hand.is_none()
        && !matches!(struck, animals::Struck::Missed)
    {
        let nip = primitive_shared::animals::Species::Crab.damage();
        let how = primitive_shared::animals::Species::Crab.death_cause();
        let outcome = strike_player(ctx, handle, nip, how, primitive_shared::injury::Blow::Claw);
        if !matches!(outcome, survival::Outcome::Unchanged) {
            report_vitals(ctx, handle, outcome);
        }
    }
    // **And one thrust takes it off.** The spear keeps its wear and
    // loses its paste, which is the whole of what "one use" means --
    // done here rather than in `Animals` because the pack is the
    // server's and the animal knows nothing about it. Only a blow that
    // landed spends it: smearing a toadstool onto the air would be a
    // way to lose two of them to a misjudged reach.
    if poison > 0.0 && !matches!(struck, animals::Struck::Missed) {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let slot = state.selected_slot;
        if let Some(block) = state.inventory.block_in(slot) {
            let clean = primitive_shared::types::unpoisoned(block);
            if clean != block {
                state.inventory.retype_slot(slot, clean);
                state.inventory_dirty = true;
            }
        }
    }
    // A blow costs the blade, the same as a swing at a block costs the
    // pick -- and only when it lands, so swinging at the air is free.
    if !matches!(struck, animals::Struck::Missed) {
        let wear = {
            let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            let slot = state.selected_slot;
            let wear = state.inventory.wear_tool(slot);
            state.inventory_dirty |= !matches!(wear, primitive_shared::inventory::Wear::None);
            wear
        };
        match wear {
            primitive_shared::inventory::Wear::None => {}
            primitive_shared::inventory::Wear::Worn => send_inventory(handle),
            primitive_shared::inventory::Wear::Broke => {
                send_inventory(handle);
                handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::ToolBroke });
            }
        }
    }
    // A kill leaves nothing *here*. The body goes down for
    // `animals::FALL_SECONDS` and the tick loop lays the carcass where it came
    // to rest (`Animals::take_fallen`): laying it now, where the blow landed,
    // was a carcass under a deer that was still falling -- and a second one
    // when the fall ended.
}

/// Where a dead animal's carcass goes, if anywhere.
///
/// The cell at its feet, or the first free cell under it that has
/// something solid to lie on -- at most three down, which is the height
/// an animal can be off the ground in the middle of a hop or a knock
/// back. `None` if there is no such cell: the animal died in water, in
/// mid-air over a pit, or standing in a doorway somebody has already
/// filled.
///
/// "Free" is air or the two decorative shapes you walk through -- a tuft
/// of grass, a flower, a pebble. A carcass has to be able to land on a
/// meadow, and a meadow is mostly tufts; a rule that wanted bare air
/// under every deer would put most of them back into the old heap. A
/// torch or a campfire is not free: it is a thing somebody placed, and
/// a boar does not get to put it out by dying on it.
///
/// A pure function of a lookup so it can be tested against a closure
/// rather than a `World`; `lay_carcass` hands it the chunk cache.
pub(crate) fn carcass_cell(
    at: (f32, f32, f32),
    block_at: impl Fn(i32, i32, i32) -> Option<primitive_shared::types::BlockId>,
) -> Option<(i32, i32, i32)> {
    use primitive_shared::blocks::{definition, Shape};
    use primitive_shared::types::{has_full_top, is_air};

    // **Water counts as free, and that is the whole of the fix for a body
    // in the shallows.** A cell of water is not air, so a deer shot while
    // wading found no cell at all and went straight to the heap: the player
    // saw a carcass turn into meat and guts the instant it touched the water
    // ("в воде туши сразу падают в мясо и потраха"), with the hide, the
    // sinew and the bone lost with it. On a bed it can be reached and cut up
    // like any other, and the water closes over it again when it is gone.
    //
    // Deep water still gives the heap: a body with nothing under it within
    // three cells has nothing to lie on, and a carcass floating in open sea
    // would need a body that floats, which is `logic::rafts`' machinery and
    // not a block.
    let free = |block: primitive_shared::types::BlockId| {
        is_air(block)
            || primitive_shared::types::is_liquid(block)
            || matches!(definition(block).shape, Shape::Cross | Shape::Flat)
    };
    let (x, z) = (at.0.floor() as i32, at.2.floor() as i32);
    // A hair up, so an animal resting exactly on a block boundary --
    // which is where a standing one is -- reads as *in* the cell above
    // the floor rather than in the floor.
    let feet = (at.1 + 0.01).floor() as i32;
    // **On a whole floor**, which is what the carcass is drawn lying on:
    // the floor of its own cell. It asked only for something solid, and a
    // slab, a step, a campfire or a drift of snow is solid with its top
    // short of the cell's -- a boar killed on a stair lay on the air over
    // the tread. Where there is no whole floor the meat goes to the heap,
    // the answer this already gives over water.
    (0..=3).map(|down| feet - down).find_map(|y| {
        let here = block_at(x, y, z)?;
        let under = block_at(x, y - 1, z)?;
        (free(here) && has_full_top(under)).then_some((x, y, z))
    })
}

/// What a death leaves behind.
///
/// **A carcass where it fell, and the old heap where a carcass cannot
/// lie.** The block goes into the world through the same three calls a
/// tilled field does -- `set_block`, the edit metric, the broadcast --
/// so a carcass is a block change like any other to the mods, the
/// mesher and the save. The heap is kept for the cells `carcass_cell`
/// refuses: an animal that dies over water still leaves its meat,
/// through the item path, rather than leaving nothing because the
/// nicer answer had nowhere to go. The heap is `Species::drops` -- no
/// sinew, no bone -- which is the small price of shooting a deer off a
/// cliff into a lake.
///
/// One function for the three ways an animal dies (a player's blow, a
/// mod's `entity_damage`, a mod's `entity_kill`), because the first
/// version of this lived in `attack_animal` alone and a mod that killed
/// a deer got a heap while a player got a carcass.
pub(crate) fn lay_carcass(ctx: &Arc<Context>, death: animals::Death) {
    let animals::Death { species, at, growth, shorn, yaw } = death;
    // The owner's rules hear the death here because every death comes
    // here -- the spear's, the fall's, the fire's -- and nowhere else
    // knows them all. First, because what follows has three ways out.
    game::rules::animal_died(ctx, species, at);
    // **A young one leaves a heap of what it had, not its species' carcass**
    // -- see `youth::leaves_carcass`, which is where the reason lives: the
    // carcass is the adult's, drawn and butchered at the adult's size.
    if !primitive_shared::youth::leaves_carcass(growth) {
        let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
        let unshorn = |&(block, _): &(primitive_shared::types::BlockId, u32)| !(shorn && block == primitive_shared::types::BLOCK_WOOL);
        for (block, count) in primitive_shared::youth::drops(species, growth).into_iter().filter(unshorn) {
            items.spawn(
                block,
                count,
                (f64::from(at.0), f64::from(at.1 + 0.5), f64::from(at.2)),
                (0.0, 0.0, 0.0),
                None,
                Instant::now(),
            );
        }
        return;
    }
    // **A fish leaves no carcass** (`Species::carcass`), so it goes straight
    // to the heap: the fish itself, where it died. Asking for a cell first
    // would find one for a fish killed stranded on a bank, and write the
    // air `carcass_at_stage` answers for a species with no body into it.
    let cell = species
        .carcass()
        .and_then(|_| carcass_cell(at, |x, y, z| ctx.world.cached_block(x, y, z)));
    if let Some(cell) = cell {
        // A shorn sheep's carcass starts with its first cut made: the fleece
        // is the sheep's first cut (`Species::butchering`) and it is already
        // off. See `animals::Death::shorn`.
        let carcass = primitive_shared::animals::carcass_at_stage(species, usize::from(shorn));
        // **Along its cell, the way it faced as it fell** unless that is into
        // a wall (`carcass::laid_down`): the box it is walked into is the
        // figure drawn on it, and the figure has to know which way it lies.
        let near = |dx: i32, dy: i32, dz: i32| {
            ctx.world.cached_block(cell.0 + dx, cell.1 + dy, cell.2 + dz).unwrap_or(primitive_shared::types::BLOCK_AIR)
        };
        let carcass = primitive_shared::carcass::laid_down(carcass, yaw, near);
        if ctx.world.set_block(cell.0, cell.1, cell.2, carcass) {
            ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
            notify_mechanics(ctx, cell.0, cell.1, cell.2);
            broadcast_block(ctx, cell, carcass);
            return;
        }
    }
    // Through the same item path a broken block uses, so it bobs,
    // merges, expires and is picked up by walking over it like
    // everything else.
    let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
    for &(block, count) in species.drops().iter().filter(|(block, _)| !(shorn && *block == primitive_shared::types::BLOCK_WOOL)) {
        items.spawn(
            block,
            count,
            (f64::from(at.0), f64::from(at.1 + 0.5), f64::from(at.2)),
            (0.0, 0.0, 0.0),
            None,
            Instant::now(),
        );
    }
}

/// One cut off a carcass: what a right click on one does.
///
/// The decision -- which cut, what it yields, what the cell holds
/// afterwards -- is `primitive_shared::animals::butcher`, and is tested
/// there; this is the doing. On a butcher's table the yield goes into
/// the pack and only what does not fit falls; elsewhere it goes on the
/// ground at the carcass rather than into the pack, through the same item path a
/// broken block uses, so a full pack is not a reason the cut cannot be
/// made and the meat is where the animal is rather than wherever the
/// player was standing.
///
/// The tool wears one point a cut, through the same call a blow on the
/// animal costs it, and the cut is completed even if that point was the
/// last one: the knife broke *on* the cut, not instead of it, and a cut
/// that vanished with the tool would read as the game taking the meat
/// back.
///
/// `table` is the butcher's table the carcass lies on, where it is and what it
/// is (`butchery`): a carcass finished on it leaves its blood in the grain, a
/// soaked one fouls the meat, and a cleaver standing in it splits the bone and
/// takes that cut's wear instead of the knife.
fn butcher_carcass(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    at: (i32, i32, i32),
    was: primitive_shared::types::BlockId,
    outcome: primitive_shared::animals::Butchered,
    table: Option<((i32, i32, i32), primitive_shared::types::BlockId)>,
) {
    use primitive_shared::animals::Butchered;

    let (took, next) = match outcome {
        Butchered::NeedsATool => {
            handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::NeedsAKnife });
            return;
        }
        Butchered::Cut { took, next } => (took, next),
    };
    // The cut is as old as the body (`carcass::cut_at_age`), whose age on
    // the ground is the carrion map's -- read before the cell changes. On a
    // table soaked through it is a step older again (`butchery::fouls`).
    let age = ctx.carrion.lock().unwrap_or_else(|e| e.into_inner()).age_at(at);
    let age = age.saturating_add(u8::from(table.is_some_and(|(_, table)| primitive_shared::butchery::fouls(table))));
    let took = took.map(|(what, count)| (primitive_shared::carcass::cut_at_age(what, age), count));
    // **Over the carcass the cut was worked out from** (`World::replace_block`):
    // two knives on one carcass in the same instant both read the same stage,
    // both wrote the next, and both took the same cut.
    if !ctx.world.replace_block(at.0, at.1, at.2, was, next) {
        return;
    }
    ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
    notify_mechanics(ctx, at.0, at.1, at.2);
    broadcast_block(ctx, at, next);
    // **Blood on the hands**, whatever the carcass lay on (`butchery::GRIME_PER_CUT`).
    // Told at once, as a drink is: the body's own gate waits for a change a
    // crawl adds up to, and a cut's worth is under it.
    handle.state.lock().unwrap_or_else(|e| e.into_inner()).vitals.soil(primitive_shared::butchery::GRIME_PER_CUT);
    send_body(handle);
    // **The table: its blood, and the cleaver standing in it.** The cleaver
    // makes the bone cut when it stands there (`butchery::cleaver_cuts`) and
    // takes that cut's wear; the knife in hand takes the rest. The blood is
    // counted on the last cut, the one that empties the cell
    // (`butchery::after_a_carcass`).
    let mut cleaver_cut = false;
    if let Some((under, before)) = table {
        let mut after = before;
        // A cleaver in the hand makes its own cut and wears itself below.
        let in_hand = {
            let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            state.inventory.block_in(state.selected_slot)
        };
        let split = primitive_shared::butchery::has_cleaver(before)
            && took.is_some_and(|(what, _)| primitive_shared::butchery::cleaver_cuts(what))
            && !in_hand.is_some_and(primitive_shared::butchery::is_cleaver);
        if split {
            cleaver_cut = true;
            let (worn, wear) = logic::butchery::wear_standing_cleaver(ctx, under, after);
            after = worn;
            if matches!(wear, primitive_shared::inventory::Wear::Broke) {
                handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::ToolBroke });
            }
        }
        if next == primitive_shared::types::BLOCK_AIR {
            after = primitive_shared::butchery::after_a_carcass(after);
        }
        if after != before && ctx.world.set_block(under.0, under.1, under.2, after) {
            notify_mechanics(ctx, under.0, under.1, under.2);
            broadcast_block(ctx, under, after);
        }
    }

    // **On the table the cut goes into the pack.** A table is where a
    // butcher stands to work a whole carcass, and with every cut thrown
    // to the floor the owner spent the session bending to pick up a
    // dozen scraps between cuts. On the ground the cut still lands at
    // the feet (below): there the carcass is wherever the animal fell,
    // and a pack filling itself from a kill in a field is meat the
    // player never chose to carry. What the pack has no room for falls
    // as before, so a full pack is still never a reason a cut is lost.
    let took = match (took, table) {
        (Some((block, count)), Some(_)) => {
            let left = {
                let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                let left = state.inventory.add(block, count);
                state.inventory_dirty |= left < count;
                left
            };
            if left < count {
                send_inventory(handle);
                refresh_carried_weight(handle);
            }
            (left > 0).then_some((block, left))
        }
        (took, _) => took,
    };
    if let Some((block, count)) = took {
        // **Out of the carcass and towards the butcher, not into the
        // heap.** The cut used to appear at the middle of the cell, which
        // is *inside* the lying model: a bone showed as a white square
        // under the boar's belly, a hide as a tan one under the wolf,
        // the sinews as yellow specks between the legs, and the player
        // reported them as rendering faults -- reasonably, because
        // nothing about a thing poking out of a dead animal says
        // "pick me up". So the cut is thrown from above the body
        // towards where the butcher stands, and lands at their feet, a
        // step clear of the carcass. The player's position is read and
        // released before the items are locked, in the lock order the
        // rest of the file keeps.
        let feet = handle.state.lock().unwrap_or_else(|e| e.into_inner()).position;
        let centre = (at.0 as f32 + 0.5, at.2 as f32 + 0.5);
        let (dx, dz) = (feet.0 - f64::from(centre.0), feet.2 - f64::from(centre.1));
        let len = (dx * dx + dz * dz).sqrt();
        let towards = if len > 1e-3 { (dx / len, dz / len) } else { (1.0, 0.0) };
        // The cell beside the carcass on the butcher's side, if it is
        // open: the cut is set down there and falls to the floor beside
        // the animal. Thrown from above the body it came down on the
        // carcass's own collider -- the slab its table row is -- and lay
        // on top of it, inside the model, which is where it started.
        // Against a wall or a chest it falls back to the throw.
        let side = (
            at.0 + towards.0.round() as i32,
            at.1,
            at.2 + towards.1.round() as i32,
        );
        let side_open = ctx
            .world
            .cached_block(side.0, side.1, side.2)
            .is_some_and(|b| !primitive_shared::types::is_collidable(b));
        let (spawn_at, direction) = if side_open {
            ((f64::from(side.0) + 0.5, f64::from(at.1) + 0.5, f64::from(side.2) + 0.5), (0.0, 0.0, 0.0))
        } else {
            ((f64::from(centre.0), f64::from(at.1) + 0.9, f64::from(centre.1)), (towards.0 as f32, 0.3, towards.1 as f32))
        };
        let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
        items.spawn(block, count, spawn_at, direction, None, Instant::now());
    }

    if cleaver_cut {
        return;
    }
    let wear = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let slot = state.selected_slot;
        let wear = state.inventory.wear_tool(slot);
        state.inventory_dirty |= !matches!(wear, primitive_shared::inventory::Wear::None);
        wear
    };
    match wear {
        primitive_shared::inventory::Wear::None => {}
        primitive_shared::inventory::Wear::Worn => send_inventory(handle),
        primitive_shared::inventory::Wear::Broke => {
            send_inventory(handle);
            handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::ToolBroke });
        }
    }
}

/// `ClientMessage::ButcherInPack`: the next cut off a carcass carried whole
/// (`carcass::carried_whole`), with the blade in another slot of the pack.
///
/// **The grass's rule, in the pack.** Which cut, what it yields and what the
/// tool does to it are `animals::butcher`'s -- the decision a click on the
/// carcass where it fell goes by -- so a knife takes a hare apart the same
/// way wherever it lies, an axe tears its skin in both places, and the blade
/// wears a point a cut in both. The one difference is where the cut goes:
/// into the pack, where the butcher's hands are, and what the pack has no
/// room for down at the feet -- a full pack is not a reason the cut cannot
/// be made, as it is not in the grass.
pub(crate) fn butcher_in_pack(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, carcass: usize, blade: usize) {
    use primitive_shared::animals::{butcher_with, Butchered, Cutting};
    use primitive_shared::inventory::{Stack, Wear};
    let (wear, spilled, feet) = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.vitals.is_dead() || carcass == blade {
            return;
        }
        let slots = state.inventory.slots();
        let (Some(body), Some(tool)) = (slots.get(carcass).copied().flatten(), slots.get(blade).copied().flatten()) else {
            return;
        };
        // Only what can be carried is cut in the pack: anything else in a
        // carcass's place is a pack the client has made up.
        if !primitive_shared::carcass::carried_whole(body.block) {
            return;
        }
        // The blade's make counts in the pack as in the grass
        // (`butchery::poor_blade_leaves`); a pack is no table.
        let Some(outcome) = butcher_with(body.block, Some(tool.block), Cutting { quality: tool.quality(), table: None }) else {
            return;
        };
        let Butchered::Cut { took, next } = outcome else {
            drop(state);
            handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::NeedsAKnife });
            return;
        };
        state.inventory.take_slot(carcass);
        // `next` lies as the body did (`carcass::lying_as`), and in a pack
        // the lie's bits are its age: cut, it is no younger.
        if next != primitive_shared::types::BLOCK_AIR {
            let rejected = state.inventory.put_in_slot(carcass, Stack::new(next, 1));
            debug_assert!(rejected.is_none(), "a carcass did not fit the slot it was cut in");
        }
        let age = primitive_shared::carcass::carried_age(body.block);
        let took = took.map(|(what, count)| (primitive_shared::carcass::cut_at_age(what, age), count));
        let spilled = took.and_then(|(what, count)| {
            let left = state.inventory.add(what, count);
            (left > 0).then_some((what, left))
        });
        let wear = state.inventory.wear_tool(blade);
        // Blood on the hands, as in the grass (`butchery::GRIME_PER_CUT`).
        state.vitals.soil(primitive_shared::butchery::GRIME_PER_CUT);
        state.inventory_dirty = true;
        (wear, spilled, state.position)
    };
    if let Some((what, count)) = spilled {
        let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
        items.spawn(what, count, (feet.0, feet.1 + 0.5, feet.2), (0.0, 0.0, 0.0), None, Instant::now());
    }
    send_inventory(handle);
    refresh_carried_weight(handle);
    send_body(handle);
    if matches!(wear, Wear::Broke) {
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::ToolBroke });
    }
}

/// What a swing at an animal is worth, with that in hand.
///
/// **A knife is the hunting tool**, and this is the only place in the
/// game where `Work::Plant` means something other than cutting grass:
/// what kills an animal is an edge, and the axe and the pick are weight
/// on a stick. A tier multiplies it, so a bronze knife is a real
/// improvement on a flint one -- which is the first reason to want metal
/// that is not about digging.
///
/// The bare-handed figure is the same punch a player throws at another
/// player, so nothing here makes a fist better than it was.
fn hunting_damage(held: Option<primitive_shared::types::BlockId>) -> f32 {
    use primitive_shared::blocks::{definition, Work};
    use primitive_shared::combat::MELEE_DAMAGE;

    let Some(held) = held else { return MELEE_DAMAGE };
    // **The spear, which is the only thing here that is a weapon and
    // not a tool.** It has no tier -- it opens no block -- so the
    // ladder below never sees it, and it is answered by name first.
    //
    // Above every knife, the iron one included, and that is the point
    // of it rather than a number to tune: a knife's stroke is an edge
    // driven by a wrist, and a better metal makes a better edge; a
    // spear's thrust is a flint point with two metres of haft and the
    // hunter's weight behind it, and no metal in the point would make
    // that heavier. Two and a half times the knife's factor at the top
    // of the ladder, so a hunter with a spear does not wish for an iron
    // knife -- the knife is what the carcass is for. What it costs is a
    // knapped head that shatters half the time, a cord, and seventy
    // thrusts before the point is gone (`durability`, in `blocks`).
    if primitive_shared::types::is_weapon(held) {
        // **Four spears now, and the head is what differs**: the point
        // moves the thrust a quarter at a time (`tools::spear_head`, which
        // the thrown spear reads as well).
        let head = primitive_shared::tools::spear_head(held);
        // **A named thrust, and it was a mining speed.** This read
        // `2.5 * Tier::Iron.speed()`: the haft and the hunter multiplied by
        // how fast an iron pick opens rock, so the day the pick was made
        // honest every spear lost a quarter of its thrust. Fifteen is what
        // that came to, kept exactly, and now it is its own number. See
        // `tools::SPEAR_THRUST`.
        return MELEE_DAMAGE * primitive_shared::tools::SPEAR_THRUST * head;
    }
    let def = definition(held);
    // **No tier: a stick, a stone, a log -- or a handful of berries.** It was
    // a fist for all of them, so a branch picked up against a wolf was a
    // punch; now it is the thing's own shape and weight, the same figure a
    // person takes from it (`combat::Heft`).
    let Some(tier) = def.tool else { return primitive_shared::combat::improvised_damage(held) };
    // **An axe is a chopping head on a haft: half again a knife of its
    // metal**, edge and bluntness counted the same way. It fell through to
    // the pick's line below -- "a haft with a stone on the end", 2.25, a
    // third of a flint knife -- and a stone axe took over ten seconds of
    // steady blows to bring a deer down ("топор урон увеличь"). Still under
    // a spear of the same metal, which is what a hunt is for.
    if is_an_axe(held) {
        return MELEE_DAMAGE * 3.0 * primitive_shared::tools::blade_factor(tier, held);
    }
    if def.work == Work::Plant {
        // An edge, and a good one is a better one -- and a blunt one a
        // worse one. The metal's factor is the hunt's own table rather than
        // the mining ladder, for the spear's reason above: see
        // `tools::blade_factor`.
        MELEE_DAMAGE * 2.0 * primitive_shared::tools::blade_factor(tier, held)
    } else {
        // A haft with a stone on the end of it. Better than a fist and
        // not by much.
        MELEE_DAMAGE * 1.5
    }
}

/// An axe of any metal, by kind.
fn is_an_axe(held: primitive_shared::types::BlockId) -> bool {
    use primitive_shared::types::{block_kind, BLOCK_BRONZE_AXE, BLOCK_COPPER_AXE, BLOCK_IRON_AXE, BLOCK_STONE_AXE};
    matches!(block_kind(held), BLOCK_STONE_AXE | BLOCK_COPPER_AXE | BLOCK_BRONZE_AXE | BLOCK_IRON_AXE)
}

/// What a person's swing leaves on another person, by what is in the hand.
///
/// **An edge cuts and everything else bruises**, and "an edge" is the same
/// question `hunting_damage` asks: a spear, or a tool whose work is cutting
/// (`Work::Plant` -- the knife, the axe, the hoe's blade). A pick is weight
/// on a stick, and so is a fist.
fn blow_of(held: Option<primitive_shared::types::BlockId>) -> primitive_shared::injury::Blow {
    use primitive_shared::blocks::{definition, Work};
    use primitive_shared::injury::Blow;
    match held {
        Some(block) if primitive_shared::types::is_weapon(block) => Blow::Edge,
        // An arrow driven by hand is still a point.
        Some(block) if primitive_shared::arms::is_arrow(block) => Blow::Edge,
        Some(block) if definition(block).tool.is_some() && definition(block).work == Work::Plant => {
            Blow::Edge
        }
        _ => Blow::Blunt,
    }
}

/// Tells the client how full it is, and notes that it has been told.
fn send_nourishment(handle: &Arc<players::PlayerHandle>) {
    let fraction = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.vitals.mark_food_reported();
        state.vitals.nourishment_fraction()
    };
    handle.send(ServerMessage::Nourishment { fraction });
}

/// Recomputes what a player is carrying, which is what a fall costs and
/// whether they can move at all.
///
/// **The armour is in it**, as it is in the client's pace: worn iron is
/// carried iron. Counted on one side only, a player in full mail with a
/// hundred kilos in the pack was walked by the client and held by the
/// server -- a rubber band nobody could explain.
///
/// **Crossing the line is said** (`Notice::TooHeavyToMove`): a player who
/// picks up one stone too many stops dead, and without a word that reads as
/// the game freezing rather than as a load. Said on the way over only, not
/// every time the pack is weighed while it stays over.
pub(crate) fn refresh_carried_weight(handle: &Arc<players::PlayerHandle>) {
    use primitive_shared::load::{burden, Burden};
    let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
    let before = burden(state.vitals.carried_weight());
    let kilograms = state.inventory.total_weight() + state.equipment.weight();
    state.vitals.set_carried_weight(kilograms);
    let after = burden(state.vitals.carried_weight());
    state.anticheat.set_rooted(after == Burden::Immovable);
    drop(state);
    if after == Burden::Immovable && before != Burden::Immovable {
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::TooHeavyToMove });
    }
}

/// Moves what was poured into a jug into the container store at the cell
/// it has just been set down in.
///
/// `damage` is the jug stack's own field, where its contents lived while
/// it was carried (`inventory::jug_contents`). Called by the placement
/// after the cell has been written, so a refused placement never leaves
/// grain behind in a cell with no jug in it.
///
/// **Whatever was already stored at the cell is spilled first.** A cell
/// only has a store entry while a container stands in it, but not every
/// path that replaces a container empties it -- a mod writing a cell, a
/// tree landing -- and an orphan left there would be read as this jug's
/// contents: forty slots of somebody's chest turning up inside a jug of
/// seeds. Spilled rather than deleted, because it was somebody's.
pub(crate) fn set_down_vessel(ctx: &Arc<Context>, at: containers::ChestPos, damage: u32) {
    let carried = primitive_shared::inventory::Stack::worn(
        primitive_shared::types::BLOCK_JUG,
        1,
        damage,
    );
    let orphan = {
        let mut chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
        let orphan = chests.take(at);
        if let Some((goods, count)) = primitive_shared::inventory::jug_contents(&carried) {
            chests.edit(at, |store| {
                store.put_in_slot(
                    primitive_shared::inventory::VESSEL_SLOT,
                    primitive_shared::inventory::Stack::new(goods, count),
                )
            });
        }
        orphan
    };
    if let Some(orphan) = orphan {
        let centre = (at.0 as f32 + 0.5, at.1 as f32 + 1.0, at.2 as f32 + 0.5);
        spill_inventory(ctx, &orphan, centre);
    }
}

/// The jug that drops out of a cell a jug stood in, with what was in it
/// folded back inside.
///
/// The other half of `set_down_vessel`, and the reason a jug of grain can
/// be set down and picked up again and still be a jug of grain. Called
/// from `spawn_block_drop`, which every way a block turns into an item
/// goes through -- a player's break, a mod's, and the collapse of a jug
/// whose table was taken out from under it -- so no path can drop an empty
/// jug and leave the grain in a store entry nobody can reach.
///
/// Anything in the store a jug could not hold (see
/// `inventory::vessel_store_contents`) is spilled beside it rather than
/// squeezed in or deleted. Anyone looking into the jug is shut out of it
/// first, for the reason `spill_chest` gives.
fn pick_up_vessel(ctx: &Arc<Context>, at: containers::ChestPos) -> primitive_shared::inventory::Stack {
    close_chest_for_everyone(ctx, at);
    let stored = {
        let mut chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
        chests.take(at)
    };
    let Some(mut stored) = stored else {
        return primitive_shared::inventory::Stack::new(primitive_shared::types::BLOCK_JUG, 1);
    };
    let jug = match primitive_shared::inventory::vessel_store_contents(&stored) {
        Some((goods, count)) => {
            stored.take_slot(primitive_shared::inventory::VESSEL_SLOT);
            primitive_shared::inventory::filled_jug(goods, count)
        }
        None => primitive_shared::inventory::Stack::new(primitive_shared::types::BLOCK_JUG, 1),
    };
    if !stored.is_empty() {
        let centre = (at.0 as f32 + 0.5, at.1 as f32 + 0.5, at.2 as f32 + 0.5);
        spill_inventory(ctx, &stored, centre);
    }
    jug
}

/// Pours what a broken vessel held onto the floor where it stood: a barrel
/// of water (`types::barrel_contents`), or every jug of water in a thing set
/// down (`BLOCK_SET_DOWN`), which drops back as the empty jug it now is.
///
/// **Called from `spawn_block_drop`, which every way a block turns into an
/// item goes through** -- a player's break, a mod's, a floor dug out from
/// under it -- so no path loses the water. The player's break also calls it
/// before the set-down's store is spilled (`net::connection`), because that
/// path empties the store first; a second call finds no water left in it,
/// and a barrel has no store to find twice.
///
/// Rejected for a set-down jug: dropping it full, as it was. Knocking a jug
/// of water over and picking it up full is the one thing a jug on its side
/// does not do, and taking it back by hand (`pick_up_set_down`) is still
/// there for a player who wants the water.
pub(crate) fn tip_out_water(ctx: &Arc<Context>, broken: primitive_shared::types::BlockId, at: (i32, i32, i32)) {
    use primitive_shared::types::{barrel_contents, block_kind, is_set_down, BLOCK_JUG, BLOCK_JUG_WATER};
    let jugs = if let Some((_, jugs)) = barrel_contents(broken) {
        u32::from(jugs)
    } else if is_set_down(broken) {
        let mut chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
        chests.edit(at, |store| {
            let mut jugs = 0;
            for slot in 0..store.slots().len() {
                if store.block_in(slot).is_some_and(|block| block_kind(block) == BLOCK_JUG_WATER) {
                    if let Some(full) = store.take_slot(slot) {
                        jugs += full.count;
                        // A plain jug, not the full one's wear carried over: an
                        // empty jug's wear is what is in it (`jug_contents`),
                        // and a water jug's would read back as grain.
                        //
                        // An empty jug stacks to one and a full one did not:
                        // what the square will not take goes elsewhere in the
                        // store rather than nowhere (`seals::tipped_by_a_fall`).
                        if let Some(rest) = store.put_in_slot(slot, primitive_shared::inventory::Stack::new(BLOCK_JUG, full.count)) {
                            store.add_worn(rest.block, rest.count, rest.damage);
                        }
                    }
                }
            }
            jugs
        })
    } else {
        0
    };
    if jugs == 0 {
        return;
    }
    let written = water::spill(&*ctx.world, at, jugs.saturating_mul(water::SPILL_EIGHTHS_PER_JUG));
    if written.is_empty() {
        return;
    }
    ctx.spills.lock().unwrap_or_else(|e| e.into_inner()).spilled(at);
    let changes: Vec<BlockChange> = written
        .into_iter()
        .map(|((x, y, z), block_id)| {
            notify_mechanics(ctx, x, y, z);
            BlockChange { global_x: x, global_y: y, global_z: z, block_id }
        })
        .collect();
    broadcast_changes(ctx, changes);
}

/// Everything a cell broken into items drops, and **the ids of what it put
/// on the ground** -- which is all the reaper's hand may take
/// (`gather_the_harvest`). Recorded per thread (`items::spawned_by_this_thread`)
/// rather than handed back from each of the dozen spawns below, so a new rule
/// added here cannot forget to say what it dropped.
pub(crate) fn spawn_block_drop(ctx: &Arc<Context>, broken: u16, at: (i32, i32, i32)) -> Vec<primitive_shared::protocol::EntityId> {
    items::spawned_by_this_thread(|| drop_block_items(ctx, broken, at)).1
}

fn drop_block_items(ctx: &Arc<Context>, broken: u16, at: (i32, i32, i32)) {
    // **What was buried under it comes up with it** (`logic::caches`), on
    // every path that breaks a cell into items -- the spade, a mod, the
    // floor collapsing -- before anything else the cell drops.
    logic::caches::unearth_at(ctx, at);
    // The water a vessel held goes on the floor first, before the vessel's
    // own drop reads what is left in it. See `tip_out_water`.
    tip_out_water(ctx, broken, at);
    // **A thing set down drops the thing**, however the cell went: a
    // player's break has already spilled it, and the floor dug out from
    // under it (`collapse_unsupported`) comes only through here.
    if primitive_shared::types::is_set_down(broken) {
        spill_chest(ctx, at);
        return;
    }
    // ...and a butcher's table the cleaver standing in it (`butchery`): not a
    // container to the gesture, so the player's break does not spill it, and
    // every break comes through here.
    if primitive_shared::butchery::is_table(broken) {
        spill_chest(ctx, at);
    }
    // **A jug drops as the jug it was**, contents and all -- see
    // `pick_up_vessel`. Before the drop table, whose answer is a plain jug.
    if primitive_shared::types::opens_as_vessel(broken) {
        let jug = pick_up_vessel(ctx, at);
        let centre = (at.0 as f32 + 0.5, at.1 as f32 + 0.5, at.2 as f32 + 0.5);
        let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
        items.spawn_worn(
            jug.block,
            jug.count,
            jug.damage,
            primitive_shared::geometry::wide(centre),
            (0.0, 0.0, 0.0),
            None,
            Instant::now(),
        );
        return;
    }
    // **A trap lifted with fish in it spills them**, beside the basket. They
    // are in its variant (`types::trap_catch`), which the drop table's plain
    // trap does not carry, and a trap broken rather than emptied was a catch
    // deleted by the wrong button.
    let caught = primitive_shared::types::trap_catch(broken);
    if caught > 0 {
        ctx.items.lock().unwrap_or_else(|e| e.into_inner()).spawn(
            primitive_shared::types::BLOCK_RAW_FISH,
            u32::from(caught),
            (f64::from(at.0 as f32 + 0.5), f64::from(at.1 as f32 + 0.5), f64::from(at.2 as f32 + 0.5)),
            (0.0, 0.0, 0.0),
            None,
            Instant::now(),
        );
    }
    // **A barrel of grain broken spills the grain**, beside the staves, on
    // the trap's reasoning: the level is its variant, the drop table's empty
    // barrel cannot carry it, and a barrel knocked over is a heap on the
    // ground and not a harvest deleted. Water in a barrel goes into the
    // ground, which is where water goes.
    if let Some((goods, jugs)) = primitive_shared::types::barrel_goods(broken) {
        ctx.items.lock().unwrap_or_else(|e| e.into_inner()).spawn(
            goods,
            u32::from(jugs) * primitive_shared::inventory::JUG_UNITS,
            (f64::from(at.0 as f32 + 0.5), f64::from(at.1 as f32 + 0.5), f64::from(at.2 as f32 + 0.5)),
            (0.0, 0.0, 0.0),
            None,
            Instant::now(),
        );
    }
    // **A wall in stages gives back what was laid into it** (`build::refund`),
    // which its row cannot say: how many bricks depends on how many courses.
    if let Some(refund) = primitive_shared::build::refund(broken) {
        let centre = (at.0 as f32 + 0.5, at.1 as f32 + 0.5, at.2 as f32 + 0.5);
        let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
        for (block, count) in refund {
            items.spawn(block, count, primitive_shared::geometry::wide(centre), (0.0, 0.0, 0.0), None, Instant::now());
        }
        return;
    }
    // **A hare lifted is as old as it lay.** On the ground its age is in the
    // carrion map, not in the block (`logic::carrion`), and the drop table
    // can only say a fresh one; a body a day dead picked up was a day's meat
    // made new. Read before the map hears the cell went.
    if primitive_shared::carcass::carried_whole(broken) {
        let age = ctx.carrion.lock().unwrap_or_else(|e| e.into_inner()).age_at(at);
        let carried = primitive_shared::carcass::with_carried_age(primitive_shared::carcass::as_carried(broken), age);
        let centre = (at.0 as f32 + 0.5, at.1 as f32 + 0.3, at.2 as f32 + 0.5);
        ctx.items.lock().unwrap_or_else(|e| e.into_inner()).spawn(
            carried,
            1,
            primitive_shared::geometry::wide(centre),
            (0.0, 0.0, 0.0),
            None,
            Instant::now(),
        );
        return;
    }
    let Some(drop) = primitive_shared::types::block_drop(broken) else {
        return; // water and air leave nothing behind
    };
    // **A harvest out of a pot is what the pot's earth makes of it**
    // (`logic::garden::pot_yield`), and the dose it cost is taken out of the
    // pot here -- before the items are locked, because taking the dose writes
    // the pot and tells the mechanics, and nothing else here holds the items
    // while it does that.
    let count = u32::from(primitive_shared::types::block_drop_count(broken));
    let count = if primitive_shared::garden::is_harvest(broken) {
        let potted = logic::garden::pot_yield(ctx, at, count);
        logic::garden::spend_pot(ctx, at);
        potted
    } else {
        count
    };
    let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());

    // **Where a field comes from -- and it is not this.** Seed used to
    // fall out of one tuft of grass in four, right here, and that made
    // agriculture free and invisible: a player pulling up fibre in
    // their first minute was already holding a field, so the moment of
    // *becoming a farmer* never happened.
    //
    // Seed comes off wild wheat now -- a stand of real cereal that
    // grows in open, warm, dry country and nowhere else (see
    // `worldgen::Biome::wild_wheat_spacing`). Finding it is the work,
    // and the work is the point. What a tuft of grass gives is fibre,
    // which is what a tuft of grass is.

    // **Half the tufts give no fibre.** Fibre is what a cord is twisted
    // from, six to the cord, and the cord is what every stone tool is
    // lashed with -- so fibre is where the price of a tool is paid, and
    // a meadow that gave a strand per tuft paid it in a minute. One tuft
    // in two, decided by where it grew for the same reason the seed is
    // (above): the same tuft always answers the same way, so nothing is
    // re-rolled and nothing is stored. A reed gives two fibre for one
    // (the "reed fibre" recipe), which is what makes a riverbank the
    // fibre country and a meadow the place you make do. The seed is
    // unaffected: a tuft that carried seed and no fibre still drops the
    // seed, above.
    // Dry grass is the same grass dried, and gives fibre on the same rule.
    if matches!(
        primitive_shared::types::block_kind(broken),
        primitive_shared::types::BLOCK_TALL_GRASS | primitive_shared::types::BLOCK_DRY_GRASS
    ) && !fibrous(at)
    {
        // ...but a tuft with no fibre in it can still have had something
        // living in it. See `bait_from_the_ground`, which is asked before
        // this returns for exactly that reason: half the meadow would
        // otherwise be silently barren of grubs as well.
        if let Some(bait) = bait_from_the_ground(broken, at) {
            items.spawn(bait, 1, primitive_shared::geometry::wide(
                (at.0 as f32 + 0.5, at.1 as f32 + 0.5, at.2 as f32 + 0.5),
            ), (0.0, 0.0, 0.0), None, Instant::now());
        }
        return;
    }

    // **What was living in the ground.** A worm out of dug soil or a dung
    // heap, a grub out of a tuft of grass -- see `bait_from_the_ground` for
    // why it is decided by the cell and not by a die.
    if let Some(bait) = bait_from_the_ground(broken, at) {
        items.spawn(bait, 1, primitive_shared::geometry::wide(
            (at.0 as f32 + 0.5, at.1 as f32 + 0.5, at.2 as f32 + 0.5),
        ), (0.0, 0.0, 0.0), None, Instant::now());
    }

    // Centre of the cell that was just emptied, so the drop pops out of
    // the hole rather than out of its floor.
    let centre = (at.0 as f32 + 0.5, at.1 as f32 + 0.5, at.2 as f32 + 0.5);
    // **The last quarter of a bitten heap of loose ground is a handful**, and
    // so is every quarter still standing when a bite is broken some other
    // way -- the other three came off one a swing (`dig_one_slice`). A whole
    // block broken whole still drops the block. See `build`.
    if let Some((handful, count)) = primitive_shared::build::handfuls_left(broken) {
        items.spawn(handful, count, primitive_shared::geometry::wide(centre), (0.0, 0.0, 0.0), None, Instant::now());
        return;
    }
    items.spawn(
        drop,
        count,
        primitive_shared::geometry::wide(centre),
        (0.0, 0.0, 0.0),
        None,
        Instant::now(),
    );
    // **The seed a harvest carries**, which is what lets a field sow
    // itself again -- see `types::also_drops` for why it is one seed and
    // why it lives there rather than here. Out of the same hole as the
    // harvest: two stacks of two kinds never merge, so the player sees
    // both come out of the plant.
    if let Some((seed, count)) = primitive_shared::types::also_drops(broken) {
        items.spawn(seed, u32::from(count), primitive_shared::geometry::wide(centre), (0.0, 0.0, 0.0), None, Instant::now());
    }
    // **A lodestone out of one iron cell in eight**, beside the ore. See
    // `lodestone_in`.
    if let Some(stone) = lodestone_in(broken, at) {
        items.spawn(stone, 1, primitive_shared::geometry::wide(centre), (0.0, 0.0, 0.0), None, Instant::now());
    }
}

/// **Whether this iron ore was a lodestone**, and so gives one beside its
/// ore: one cell in eight, off the hash `fibrous` and `bait_from_the_ground`
/// use, and **read off bits 40 to 42** -- clear of the fibre's ninth and the
/// bait's twentieth, the trap `fibrous` names. By the cell rather than a
/// die, for the bait's reason: the same vein cell answers the same way
/// however often it is asked.
///
/// The honest hole, the same as the worm's: ore set down in a new cell and
/// broken again is a new cell asked. It is left open because what it buys
/// is one stone, and one stone is every compass a household makes (the
/// recipe gives it back). Rejected: a lodestone block of its own in the
/// generator -- a second ore to find where the point is that it is found
/// *in the iron*, which is what puts the compass in the iron age.
fn lodestone_in(broken: u16, at: (i32, i32, i32)) -> Option<primitive_shared::types::BlockId> {
    use primitive_shared::types::{block_kind, BLOCK_IRON_ORE, BLOCK_LODESTONE};
    if block_kind(broken) != BLOCK_IRON_ORE {
        return None;
    }
    let mut h = (at.0 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (at.1 as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
        ^ (at.2 as u64).wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= h >> 30;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 27;
    ((h >> 40) & 7 == 0).then_some(BLOCK_LODESTONE)
}

/// **What bait was in this cell**, if any: a worm in soil, a grub in grass.
///
/// One cell in four, off the same hash as `fibrous` and for the same reason:
/// it has to be the same answer every time it is asked about the same cell,
/// or a player could stand over one patch of dirt, put it back and dig it
/// again until a worm came out. **Read off different bits from the fibre**
/// -- the trap named in `fibrous`'s own note, fallen into once already: read
/// off the same bits and every fibrous tuft would be a grubby one, and the
/// meadow would sort itself into rich tufts and empty ones.
///
/// A dung heap always has worms in it, which is the only thing dung has ever
/// been good for and the reason it is worth not clearing away.
fn bait_from_the_ground(broken: u16, at: (i32, i32, i32)) -> Option<primitive_shared::types::BlockId> {
    use primitive_shared::types::{
        block_kind, BLOCK_DIRT, BLOCK_DRY_GRASS, BLOCK_DUNG, BLOCK_FARMLAND, BLOCK_GRASS, BLOCK_GRUB,
        BLOCK_TALL_GRASS, BLOCK_WORM,
    };
    let kind = block_kind(broken);
    if kind == BLOCK_DUNG {
        return Some(BLOCK_WORM);
    }
    let bait = match kind {
        BLOCK_DIRT | BLOCK_GRASS | BLOCK_FARMLAND => BLOCK_WORM,
        BLOCK_TALL_GRASS | BLOCK_DRY_GRASS => BLOCK_GRUB,
        _ => return None,
    };
    let mut h = (at.0 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (at.1 as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
        ^ (at.2 as u64).wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= h >> 30;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 27;
    // **A worm in one cell of soil in eight, a grub in one tuft in
    // sixteen**, both well clear of the fibre's ninth bit.
    //
    // It was one in four for both, and a player pulling grass for cord --
    // which is the first thing anybody does, over and over -- came away
    // with a pocketful of larvae they could not even eat ("личинки падают
    // слишком часто"). Grass is pulled by the armful and soil is dug by
    // the block, so the tuft is the rarer of the two: bait should be a
    // small find, not the yield of the meadow.
    let mask = if bait == BLOCK_GRUB { 15 } else { 7 };
    ((h >> 20) & mask == 0).then_some(bait)
}

/// Did this tuft of grass give fibre?
///
/// One in two, by a hash of the cell rather than a die roll: it has to
/// be the same answer every time it is asked about the same tuft, or a
/// player standing over one cell could re-roll it. The mixing is the one
/// from `logic::rng`'s splitmix, cut down to the three coordinates, and
/// the answer is read off the ninth bit.
///
/// **There used to be a second answer read off the low two bits** -- one
/// tuft in four carried seed. Seed comes off wild wheat now (see the
/// note in `spawn_block_drop`), and the reason the two answers were
/// taken from different bits is recorded here because it is the trap
/// anybody adding a third one will fall into: read off the same bits,
/// every seeded tuft would have been a fibrous one, and the meadow would
/// have been sorted into rich tufts and empty ones.
fn fibrous(at: (i32, i32, i32)) -> bool {
    let mut h = (at.0 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (at.1 as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
        ^ (at.2 as u64).wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= h >> 30;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 27;
    (h >> 8) & 1 == 0
}

/// Throws part or all of a slot into the world in front of the player.
pub(crate) fn drop_from_slot(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    slot: usize,
    whole_stack: bool,
) -> bool {
    // Asked before the stack leaves the pack, and with nothing locked --
    // a mod that refuses this must leave the player holding what they
    // were holding, and a veto that arrived after the take would have
    // to put it back.
    {
        let (block, count) = {
            let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            let Some(block) = state.inventory.block_in(slot) else {
                return false;
            };
            let count = if whole_stack {
                state.inventory.count_in(slot)
            } else {
                1
            };
            (block, count)
        };
        if !item_dropped(ctx, handle.id, block, count) {
            return false;
        }
    }

    let thrown = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let Some(block) = state.inventory.block_in(slot) else {
            return false;
        };
        // **Read before the stack is taken, and carried to the ground
        // with it.** Wear is a fact about the object; a half-spent axe
        // thrown down and picked back up used to come back new, which
        // is a free repair for two taps. See `items::Item::damage`,
        // which is the field this fills, and `Items::spawn_worn`, which
        // is the door it has to come through.
        let damage = state
            .inventory
            .slots()
            .get(slot)
            .copied()
            .flatten()
            .map_or(0, |stack| stack.damage);
        let want = if whole_stack {
            state.inventory.count_in(slot)
        } else {
            1
        };
        let count = state.inventory.take_from(slot, want);
        if count == 0 {
            return false;
        }
        state.inventory_dirty = true;
        let (x, y, z) = state.position;
        (block, count, damage, (x, y, z), state.yaw, state.pitch)
    };
    let (block, count, damage, position, yaw, pitch) = thrown;

    // Where the player is actually looking, pitch included. Yaw alone
    // threw everything flat out in front regardless of whether you were
    // aiming at your own feet or at the sky, which is the one thing a
    // throw is expected to obey.
    //
    // Same basis as the client camera's `forward`, so the two agree.
    let look = (
        yaw.cos() * pitch.cos(),
        pitch.sin(),
        yaw.sin() * pitch.cos(),
    );

    // **An open jug of water thrown lands on its side** (`seal`): it lands
    // empty and the water goes on the ground where it was thrown. A sealed
    // one lands full.
    let (block_landing, damage_landing, poured) = logic::seals::thrown(block, count, damage);
    let thrown = {
        let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
        items.spawn_worn(
            block_landing,
            count,
            damage_landing,
            // From eye height and a little way along the look direction,
            // so it leaves from where the player is aiming rather than
            // from inside them -- and, more to the point, so a throw at
            // a wall one step away does not spawn on the far side of it.
            (
                (position.0 + f64::from(look.0 * 0.4)),
                (position.1 + f64::from(primitive_shared::geometry::EYE_HEIGHT) + f64::from(look.1 * 0.4)),
                (position.2 + f64::from(look.2 * 0.4)),
            ),
            look,
            Some(handle.id),
            Instant::now(),
        )
    };

    if !thrown {
        // The world is at its item cap. The stack is already out of the
        // pack, so it has to go back in: a throw that quietly deletes
        // what it threw is the same bug as a refused placement that
        // still spends the block.
        //
        // **As it went, wear and all, and into the square it left.** This
        // was `add(block, count)`, which makes a new stack: a half-spent
        // pick thrown while the world was at its item cap came back
        // whole -- the same free repair the ground was cured of above, by
        // the one route that did not go through the ground. `put_in_slot`
        // carries the damage; `add_worn` takes whatever that refuses,
        // which needs the square to have been filled in the moment the
        // lock was let go.
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(refused) = state.inventory.put_in_slot(
            slot,
            primitive_shared::inventory::Stack::worn(block, count, damage),
        ) {
            state.inventory.add_worn(refused.block, refused.count, refused.damage);
        }
        drop(state);
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::TooMuchLyingAround });
    } else if poured > 0 {
        // A pace in front, at the feet: where a jug thrown down lands.
        let cell = (
            (position.0 + f64::from(look.0)).floor() as i32,
            position.1.floor() as i32,
            (position.2 + f64::from(look.2)).floor() as i32,
        );
        logic::seals::pour_on_the_ground(ctx, cell, poured);
    }
    send_inventory(handle);
    thrown
}

fn send_health(handle: &Arc<players::PlayerHandle>) {
    let current = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.vitals.mark_reported();
        state.vitals.health()
    };
    handle.send(ServerMessage::Health {
        current,
        max: survival::MAX_HEALTH,
    });
}

// ---- chests ----
//
// A chest is the first thing in this world that two players can be
// inside at once, and everything below is shaped by that. The client is
// never told "your move succeeded"; it is told what the chest contains
// now, and so is everyone else standing at it. A snapshot cannot drift,
// and two people taking from the same slot at the same moment end up
// with one of them getting it and both of them seeing that.
//
// What the server checks, every single gesture: that the player has a
// chest open, that the cell still holds one, and that they are still
// near enough to reach it. A client that skips the open, walks away
// mid-gesture, or names a slot that does not exist is asking questions
// this already has answers to -- and the answer is silence.

/// How far a player may be from a chest and still use it.
///
/// The block-editing reach with the same slack a swing gets: the player
/// moves between the click and the message arriving, and a chest that
/// slams shut because you stepped back half a block is a chest nobody
/// keeps anything in.
fn chest_reach(ctx: &Arc<Context>) -> f32 {
    ctx.settings.anticheat.max_reach + 1.5
}

/// Whether a player standing at `from` may use the chest at `at`.
///
/// Both halves matter and they fail differently: out of range means the
/// player walked off, and no chest there means it was broken (possibly
/// by someone else) while the screen was open.
/// Whether a container still stands at `at`: asked by the chest gestures
/// under the chests' lock (`Chests::edit_standing`), the second time, after
/// `chest_in_use` asked it before the lock.
fn still_standing(ctx: &Arc<Context>, at: containers::ChestPos) -> bool {
    ctx.world.cached_block(at.0, at.1, at.2).is_some_and(primitive_shared::types::is_container)
}

fn chest_in_use(ctx: &Arc<Context>, from: (f32, f32, f32), at: containers::ChestPos) -> bool {
    let centre = (at.0 as f32 + 0.5, at.1 as f32 + 0.5, at.2 as f32 + 0.5);
    let (dx, dy, dz) = (centre.0 - from.0, centre.1 - from.1, centre.2 - from.2);
    let distance_squared = dx * dx + dy * dy + dz * dz;
    if !distance_squared.is_finite() || distance_squared > chest_reach(ctx).powi(2) {
        return false;
    }
    // **A thing set down is not a chest to look into**: its store is how it
    // is kept, not a lid. Taken back by hand (`pick_up_set_down`), and a
    // client that asked to open one would be a client moving forty stacks
    // into a knife.
    ctx.world.cached_block(at.0, at.1, at.2).is_some_and(|block| {
        primitive_shared::types::is_container(block) && !primitive_shared::types::is_set_down(block)
    })
}

/// A player asking to open the chest they are looking at.
pub(crate) fn open_chest(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    at: containers::ChestPos,
) {
    let position = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.vitals.is_dead() {
            return;
        }
        state.position
    };
    // **A rack is opened at its anchor**, whichever of its four cells was
    // clicked (`types::rack_anchor`): the frame is one thing, and its
    // contents hang on the ridge rather than in a cell. A lone cell from an
    // older save is its own anchor, so nothing there changes.
    let at = match ctx.world.cached_block(at.0, at.1, at.2) {
        Some(block) if primitive_shared::rack::is_rack(block) => primitive_shared::types::rack_anchor(at, block),
        _ => at,
    };
    if !chest_in_use(ctx, primitive_shared::geometry::narrow(position), at) {
        return;
    }
    unseal_ruin_chest(ctx, at);
    // **Asked before the screen is opened**, so a mod that refuses is a
    // lock rather than a screen that closes itself half a second later.
    // With nothing held, which is why the position was read and the lock
    // let go above.
    let block = ctx.world.cached_block(at.0, at.1, at.2).unwrap_or(0);
    if !container_opened(ctx, handle.id, at, block) {
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::WillNotOpen });
        return;
    }
    let left = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.open_chest.replace(at)
    };
    // **The one they were at, if they are somehow at another already.** The
    // client shuts its screen before it opens the next (`CloseChest`), so
    // this is nearly always nothing; a lid left up by the message that never
    // came is a chest standing open with nobody at it for ever.
    if let Some(left) = left.filter(|&left| left != at) {
        tell_chest_lid(ctx, left);
    }
    tell_chest_lid(ctx, at);
    send_chest_state(ctx, handle, at);
}

// ---- the anvil and the potter's wheel ----
//
// **The screens the server has to be the judge of, and the only ones where
// what it is judging is a moment in time.** The rules are in
// `primitive_shared::minigame`, which both sides read; everything here is the
// part that cannot be shared -- reach, materials, the clock, and the pack.
//
// The shape is the chest's, deliberately: a player opens one station, the
// server remembers *which*, and every message after that carries no position.
// See `ClientMessage::OpenStation`.

/// A player standing at an anvil or a wheel, and the run on it.
pub struct StationSeat {
    /// The cell whose block was opened. Re-checked before a run begins,
    /// because a station can be broken -- possibly by somebody else -- while
    /// its screen is up.
    pub at: (i32, i32, i32),
    pub game: primitive_shared::minigame::Game,
    /// The width of the sweet spot this screen was opened with, from the
    /// hammer that was in the hand at the time. Kept rather than re-read, so
    /// a player cannot widen their own window by swapping to an iron hammer
    /// half way through a run -- and so the screen is scored by exactly the
    /// number it was drawn with.
    pub tolerance: f32,
    /// The job under way: which, when the server agreed to it, and the seed
    /// the sweet spots come out of.
    pub run: Option<(primitive_shared::minigame::Job, Instant, u32)>,
    /// The piece a sawhorse run is cutting, already paid for: what it is (in
    /// its wood), how many, and the boards of that wood a true cut hands
    /// back. See `crafting::begin_piece`.
    pub piece: Option<(primitive_shared::types::BlockId, u32, primitive_shared::types::BlockId)>,
    /// The tool on the honing stone: the slot it was in when the run began
    /// and its kind. **Checked again at the end**, so a player who swapped
    /// the axe for a pick half way through does not get the pick sharpened
    /// for the axe's run.
    pub honing: Option<(usize, primitive_shared::types::BlockId)>,
}

/// How long a run may sit unfinished before it is thrown away.
///
/// Twice the longest run there is, plus a minute for a player who opened the
/// screen and went to make tea. What it stops is the one abuse the clock rule
/// cannot: a client that begins a run, waits an hour and *then* sends a
/// perfect set of timings -- by then `Instant::elapsed` is an hour and every
/// claimed press is trivially "not ahead of the server". A run is a run; an
/// hour at a cooling bar is not.
const STATION_RUN_EXPIRES: Duration = Duration::from_secs(90);

/// A player asking to open the anvil or the wheel they are looking at.
pub(crate) fn open_station(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, at: (i32, i32, i32)) {
    use primitive_shared::minigame::{self, Game};
    let (position, held) = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.vitals.is_dead() {
            return;
        }
        (state.position, state.inventory.block_in(state.selected_slot))
    };
    let Some(game) = station_at(ctx, at) else {
        return;
    };
    if !within_station_reach(ctx, primitive_shared::geometry::narrow(position), at) {
        return;
    }
    // **A hammer in the hand is what makes an anvil an anvil.** Refused here
    // rather than at the first blow, because a screen that opens and then can
    // do nothing is a screen that reads as broken -- and the note says what to
    // go and get. The wheel asks for nothing: a potter works with their hands.
    if game == Game::Anvil && !held.is_some_and(minigame::is_hammer) {
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::NeedHammerAtAnvil });
        return;
    }
    // ...and a saw is what makes a sawhorse one, for the same reason.
    if game == Game::Saw && !held.is_some_and(minigame::is_saw) {
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::NeedSawAtSawhorse });
        return;
    }
    // **The stone sharpens what is in the hand**, so the hand has to hold an
    // edge. Asked at the door rather than at the first stroke, for the
    // anvil's reason.
    if game == Game::Whet && !held.is_some_and(primitive_shared::tools::takes_an_edge) {
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::HoldBladeToSharpen });
        return;
    }
    let tolerance = minigame::tolerance(match game {
        Game::Anvil | Game::Saw => held,
        Game::Wheel | Game::Whet => None,
    });
    {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.station = Some(StationSeat { at, game, tolerance, run: None, piece: None, honing: None });
    }
    handle.send(ServerMessage::StationOpen { game, tolerance });
}

/// Which game, if any, the cell at `at` is.
fn station_at(ctx: &Arc<Context>, at: (i32, i32, i32)) -> Option<primitive_shared::minigame::Game> {
    use primitive_shared::minigame::Game;
    use primitive_shared::types::{block_kind, BLOCK_ANVIL, BLOCK_HONING_STONE, BLOCK_POTTERS_WHEEL, BLOCK_SAWHORSE};
    match block_kind(ctx.world.cached_block(at.0, at.1, at.2)?) {
        BLOCK_ANVIL => Some(Game::Anvil),
        BLOCK_POTTERS_WHEEL => Some(Game::Wheel),
        BLOCK_SAWHORSE => Some(Game::Saw),
        BLOCK_HONING_STONE => Some(Game::Whet),
        _ => None,
    }
}

/// The chest's reach, asked of a station: a player who walked away from the
/// anvil is not working at it any more.
fn within_station_reach(ctx: &Arc<Context>, from: (f32, f32, f32), at: (i32, i32, i32)) -> bool {
    let centre = (at.0 as f32 + 0.5, at.1 as f32 + 0.5, at.2 as f32 + 0.5);
    let (dx, dy, dz) = (centre.0 - from.0, centre.1 - from.1, centre.2 - from.2);
    let distance_squared = dx * dx + dy * dy + dz * dz;
    distance_squared.is_finite() && distance_squared <= chest_reach(ctx).powi(2)
}

/// A player asking to start a job. The materials are spent here.
pub(crate) fn station_begin(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    job: primitive_shared::minigame::Job,
) {
    use primitive_shared::minigame::{outcome, Verdict};
    let (at, game, position) = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.vitals.is_dead() {
            return;
        }
        match state.station.as_ref() {
            // One run at a time. A second "begin" while a run is up is either
            // a double click or a client trying to pay once and score twice.
            Some(seat) if seat.run.is_none() => (seat.at, seat.game, state.position),
            _ => return,
        }
    };
    // **The station is still there and still in reach.** Both can have stopped
    // being true since the screen opened: the player walked off, or somebody
    // else broke the anvil out from under them.
    if job.game() != game
        || station_at(ctx, at) != Some(game)
        || !within_station_reach(ctx, primitive_shared::geometry::narrow(position), at)
    {
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::NotAtStation });
        return;
    }
    let seed = (logic::rng::Rng::from_clock().next_u64() >> 32) as u32;
    // **Nothing is sent from inside the player's lock.** Every refusal below
    // comes back out as a word and is spoken after it is let go, which is the
    // rule `open_chest` keeps and for its reason: a send that ever grew a lock
    // of its own would deadlock against this one, on a busy server, once.
    let refused = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let state = &mut *state;
        if job == primitive_shared::minigame::Job::Hone {
            // **Nothing is spent at the stone**: the run works the blade in
            // the hand. A sharp one is refused rather than honed for nothing
            // -- the stone would take its metal and give back what it had.
            let slot = state.selected_slot;
            let held = state.inventory.block_in(slot);
            match held {
                Some(block) if primitive_shared::tools::takes_an_edge(block) => {
                    if primitive_shared::tools::blunt_step(block) == 0 {
                        Some(primitive_shared::notice::Notice::EdgeAlreadySharp)
                    } else {
                        if let Some(seat) = state.station.as_mut() {
                            seat.honing = Some((slot, primitive_shared::types::block_kind(block)));
                            seat.run = Some((job, Instant::now(), seed));
                        }
                        None
                    }
                }
                _ => Some(primitive_shared::notice::Notice::HoldBladeToSharpen),
            }
        } else if let Some(recipe) = job.recipe() {
            // **The row itself, run up to the moment of making** -- any
            // wood's boards, the room checked, all or nothing -- and the
            // piece lifted back off the bench until the cut is judged. The
            // sawhorse stands in for the joiner's bench for the pieces it
            // cuts: it is a second way to a chair, and one that asked for a
            // bench as well would be a toll on the first.
            use primitive_shared::crafting::{begin_piece, Heat, Station};
            match begin_piece(&mut state.inventory, recipe, Heat::NONE.with_workshop(Station::Bench)) {
                Some(piece) => {
                    state.inventory_dirty = true;
                    if let Some(seat) = state.station.as_mut() {
                        seat.piece = Some(piece);
                        seat.run = Some((job, Instant::now(), seed));
                    }
                    None
                }
                None => Some(primitive_shared::notice::Notice::ShortOfMaterials),
            }
        } else {
        let mut short = false;
        for &(block, amount) in job.inputs() {
            if state.inventory.count(block) < amount {
                short = true;
            }
        }
        if short {
            Some(primitive_shared::notice::Notice::ShortOfMaterials)
        } else {
        // **Room for the best the run could go, checked before a thing is
        // spent.** The crafting table's rule for the crafting table's reason:
        // taking the clay and then finding nowhere to put two pots would
        // destroy them, and "my blocks vanished" is the worst bug report there
        // is. See `crafting::feasibility`.
        let best = outcome(job, Verdict::Fine);
        let mut after = state.inventory.clone();
        for &(block, amount) in job.inputs() {
            after.take_exact(block, amount);
        }
        if best.made.is_some_and(|(block, count)| !after.has_room_for(block, count)) {
            Some(primitive_shared::notice::Notice::NoRoomForIt)
        } else {
            for &(block, amount) in job.inputs() {
                state.inventory.take_exact(block, amount);
            }
            state.inventory_dirty = true;
            // The clock starts when the server says so, and not a moment
            // earlier.
            if let Some(seat) = state.station.as_mut() {
                seat.run = Some((job, Instant::now(), seed));
            }
            None
        }
        }
        }
    };
    if let Some(what) = refused {
        handle.send(ServerMessage::Notice { what });
        return;
    }
    send_inventory(handle);
    refresh_carried_weight(handle);
    handle.send(ServerMessage::StationBegun { seed });
}

/// A player handing in a whole run: the timing of every blow.
pub(crate) fn station_run(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, presses: Vec<u32>) {
    use primitive_shared::minigame::{self, Game};
    // **Bounded before it is read.** `presses` came off the wire as a `Vec`,
    // and the length check inside `judge` is a rule about the *game*; this one
    // is a rule about this process. A million-element run would be a
    // million-element allocation a client chose.
    if presses.len() > 16 {
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::NotARun });
        return;
    }
    let taken = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let Some(seat) = state.station.as_mut() else {
            return;
        };
        seat.run.take().map(|run| (seat.game, seat.tolerance, run, seat.piece.take(), seat.honing.take()))
    };
    let Some((game, tolerance, (job, began, seed), piece, honing)) = taken else {
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::NothingOnAnvil });
        return;
    };
    let elapsed = began.elapsed();
    if elapsed > STATION_RUN_EXPIRES {
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::PieceWentCold });
        return;
    }
    let elapsed_ms = elapsed.as_millis().min(u128::from(u32::MAX)) as u32;
    let accuracy = match minigame::judge(game, seed, tolerance, &presses, elapsed_ms) {
        Ok(accuracy) => accuracy,
        Err(refusal) => {
            // The materials stay spent. A refused run is a bar that was heated
            // and a lump that was wedged; what it is not is a free retry, or
            // every cheat in the book would be worth trying once.
            handle.send(ServerMessage::Notice { what: refusal.note() });
            return;
        }
    };
    let verdict = minigame::verdict(accuracy);
    let mut result = minigame::outcome(job, verdict);
    // **A sawhorse's piece is the one paid for at the start**, in the wood its
    // boards were, and the boards a cut hands back are that wood's too: the
    // table names oak (`minigame::joinery_outcome`), the pack does not.
    if let Some((made, count, boards)) = piece {
        use primitive_shared::types::{block_kind, BLOCK_PLANKS};
        result.made = result.made.map(|_| (made, count));
        for back in &mut result.back {
            if block_kind(back.0) == BLOCK_PLANKS {
                back.0 = boards;
            }
        }
    }
    // **What the pack has no room for falls at the player's feet.** The room
    // was checked when the run began, and a run is seconds long -- long
    // enough to walk over a heap and have the pack filled by it. Both adds
    // below used to drop what they could not place, and a fine run into a
    // full pack paid nothing: the clay spent, and the bowls nowhere.
    let mut no_room: Vec<(primitive_shared::types::BlockId, u32, u32)> = Vec::new();
    let feet = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        // **The stone works the blade that was on it**, in the slot it was
        // in, and only if it is still the same kind of tool. What the run
        // decided is how much metal the edge cost (`tools::hone_by`); the
        // result names the honed tool so the screen can say what it came to.
        if let Some((slot, kind)) = honing {
            let held = state.inventory.slots().get(slot).copied().flatten();
            if let Some(stack) = held.filter(|stack| primitive_shared::types::block_kind(stack.block) == kind) {
                let honed = primitive_shared::tools::hone_by(stack, verdict);
                state.inventory.take_from(slot, stack.count);
                let _ = state.inventory.put_in_slot(slot, honed);
                result.made = Some((honed.block, 1));
            }
        }
        if let Some((block, count)) = result.made.filter(|_| honing.is_none()) {
            // **The run is half of the piece and the smith is the other
            // half** (`quality::Maker::aim`). What the mini-game already
            // decided is *how much* comes out (`minigame::outcome`); what
            // it decides here is how good it is, together with how tired
            // and how comfortable the person swinging the hammer was.
            // Feeding the accuracy in rather than inventing a second
            // scale is the whole reason `Maker::accuracy` is an option.
            //
            // The hammer is the tool for an anvil job; a potter's hands
            // are the right hands, which is `1.0` and not zero -- see
            // `Maker::craft`.
            //
            // At the sawhorse the saw is the tool, and its edge counts as a
            // chisel's does at the bench (`crafting::tool_goodness`): a blunt
            // saw tears the fibres at the end of the cut.
            let held = state.inventory.slots().get(state.selected_slot).copied().flatten();
            let tool = match game {
                Game::Anvil => held.filter(|stack| minigame::is_hammer(stack.block)).map_or(0.0, |stack| {
                    0.75 * stack.condition() + 0.25 * stack.quality().fraction()
                }),
                Game::Saw => held.filter(|stack| minigame::is_saw(stack.block)).map_or(0.0, |stack| {
                    (0.75 * stack.condition() + 0.25 * stack.quality().fraction())
                        * primitive_shared::tools::edge_factor(stack.block)
                }),
                Game::Wheel | Game::Whet => 1.0,
            };
            let maker = maker_of(&state, true, tool, Some(accuracy));
            let quality = maker.judge(logic::rng::Rng::from_clock().range(0.0, 1.0));
            let word = if primitive_shared::quality::takes_quality(block) {
                primitive_shared::inventory::Stack::new(block, 0)
                    .with_quality(quality)
                    .damage
            } else {
                // A handful of nails is a handful of nails. See
                // `quality::takes_quality` for what marking them costs.
                0
            };
            let left = state.inventory.add_worn(block, count, word);
            if left > 0 {
                no_room.push((block, left, word));
            }
        }
        for &(block, amount) in &result.back {
            let left = state.inventory.add(block, amount);
            if left > 0 {
                no_room.push((block, left, 0));
            }
        }
        // **The hammer takes a blow's worth of wear, and more for a bad run.**
        // Worn from the selected slot, which is where the hand is: a player who
        // swapped tools mid-run wears whatever they swapped *to*, and that is
        // the honest answer -- the run was still scored by the head they
        // started with (`StationSeat::tolerance`), which is the half that could
        // have been cheated.
        //
        // A saw at the sawhorse the same way: a point of wear a piece, and
        // the edge dulls on that wear like any other (`wear_tool`).
        let worn_here = match game {
            Game::Anvil => Some(minigame::is_hammer as fn(primitive_shared::types::BlockId) -> bool),
            Game::Saw => Some(minigame::is_saw as fn(primitive_shared::types::BlockId) -> bool),
            Game::Wheel | Game::Whet => None,
        };
        if let Some(is_the_tool) = worn_here {
            let slot = state.selected_slot;
            if state.inventory.block_in(slot).is_some_and(is_the_tool) {
                for _ in 0..=result.extra_wear {
                    state.inventory.wear_tool(slot);
                }
            }
        }
        state.inventory_dirty = true;
        state.position
    };
    if !no_room.is_empty() {
        let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
        for (block, count, word) in no_room {
            items.spawn_worn(block, count, word, (feet.0, feet.1 + 0.5, feet.2), (0.0, 0.0, 0.0), None, Instant::now());
        }
    }
    send_inventory(handle);
    refresh_carried_weight(handle);
    handle.send(ServerMessage::StationResult { verdict, made: result.made });
}

/// A player shutting the screen, or having it shut for them.
pub(crate) fn close_station(handle: &Arc<players::PlayerHandle>) {
    // A run abandoned with the screen is a run lost, materials and all. It has
    // to be: the alternative is a player who begins a job, sees the first
    // sweet spot land badly and closes the screen to get their bar back, which
    // would make the game a re-roll rather than a run.
    handle.state.lock().unwrap_or_else(|e| e.into_inner()).station = None;
}

/// What a container at `at` is, and what its fire is doing.
///
/// One function, because the two facts travel together in every message
/// about a container and working them out twice is how a hearth ends up
/// drawn as a chest.
fn describe_container(
    ctx: &Arc<Context>,
    at: containers::ChestPos,
    contents: &primitive_shared::inventory::Inventory,
) -> (
    primitive_shared::protocol::ContainerKind,
    Option<primitive_shared::protocol::HearthState>,
    Option<primitive_shared::protocol::RackState>,
) {
    use primitive_shared::protocol::{ContainerKind, HearthState, RackState};
    let block = ctx.world.cached_block(at.0, at.1, at.2).unwrap_or(0);
    if primitive_shared::rack::is_rack(block) {
        // **Every lock taken and let go before the next.** The tick loop
        // holds the fires, the chests and the racks at once, in that
        // order; this runs on a connection thread, and taking any two of
        // them the other way round would be the deadlock that only
        // happens on a busy server. Nothing here needs two at a time.
        let weather = ctx.sky.lock().unwrap_or_else(|e| e.into_inner()).weather();
        let ambient = {
            let fires = ctx.fires.lock().unwrap_or_else(|e| e.into_inner());
            crate::climate::Ambient::of(
                &ctx.world,
                &fires,
                (at.0 as f32 + 0.5, at.1 as f32, at.2 as f32 + 0.5),
                ctx.clock.world_days(),
                weather,
            )
        };
        let progress = {
            let racks = ctx.drying.lock().unwrap_or_else(|e| e.into_inner());
            racks.progress_at(at)
        };
        // **A frame with nothing on it reports nothing**, because that
        // is what the next step will find as well -- see `Drying::step`,
        // which drops the progress of an empty rack. A frame with a skin
        // on it and a full tray reports how far along that skin is: the
        // wait is kept, and a bar sitting at ninety-nine per cent over
        // the words "the tray is full" is the screen saying exactly what
        // to do about it.
        let on_the_frame = contents.block_in(primitive_shared::rack::HIDE_SLOT);
        let progress = match on_the_frame.and_then(primitive_shared::rack::cures_into) {
            Some(_) => progress,
            None => 0.0,
        };
        return (
            ContainerKind::Rack,
            None,
            Some(RackState {
                progress,
                rate: drying::Drying::rate(&ambient, weather),
                wet: ambient.getting_wet || (weather.is_wet() && !ambient.sheltered),
                near_fire: ambient.near_fire,
            }),
        );
    }
    // A jug has nothing going on inside it but what is in it: no fire and
    // no weather, so only its kind travels, which is what gives it a
    // one-slot screen rather than forty squares with some seeds in one.
    if primitive_shared::types::opens_as_vessel(block) {
        return (ContainerKind::Vessel, None, None);
    }
    // A bundle or a pot: its squares, and nothing else going on in it.
    if let Some(slots) = primitive_shared::cache::holder_slots(block) {
        return (ContainerKind::Cache { slots: slots as u8 }, None, None);
    }
    let Some(kind) = primitive_shared::hearth::Kind::of(block) else {
        return (ContainerKind::Chest, None, None);
    };
    let (fuel_left, degrees, wet) = {
        let fires = ctx.fires.lock().unwrap_or_else(|e| e.into_inner());
        (
            fires.fuel_left(at).unwrap_or(0.0),
            fires.degrees(at),
            fires.is_wet(at),
        )
    };
    let progress = {
        let smelting = ctx.smelting.lock().unwrap_or_else(|e| e.into_inner());
        smelting.progress(at, contents, kind)
    };
    (
        ContainerKind::Hearth(kind),
        Some(HearthState {
            fuel_left,
            progress: progress.fraction(),
            degrees,
            // The heat the batch is held to, from the same function the
            // tick holds it to -- so the line on the gauge is the line.
            needs: progress.needs,
            wet,
        }),
        None,
    )
}

/// Sends one player what is in a chest.
fn send_chest_state(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    at: containers::ChestPos,
) {
    let inventory = {
        let chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
        chests.contents(at)
    };
    let (kind, hearth, rack) = describe_container(ctx, at, &inventory);
    handle.send(ServerMessage::ChestState {
        global_x: at.0,
        global_y: at.1,
        global_z: at.2,
        inventory,
        kind,
        hearth,
        rack,
    });
}

/// One tick of the vermin: warm the map, look for somewhere to put a rat,
/// and go through the containers near the ones that are already out.
///
/// Answers which containers changed, so the caller can tell whoever has
/// one open -- the same contract `rot::Rot::pass` has.
///
/// **The light is computed once per chunk and thrown away.** A cell's
/// light level costs one chunk's flood fill (`api_impl::chunk_light` says
/// why it is never cached), and a raid can ask about several chests in the
/// same room; the memo below is for the length of one raid and no longer,
/// so nothing here can ever answer with a light level from a torch that
/// has since burned out.
fn step_vermin(
    ctx: &Arc<Context>,
    vermin: &mut logic::vermin::Vermin,
    where_everyone_is: &[(PlayerId, (f32, f32, f32))],
    dt: f32,
) -> Vec<containers::ChestPos> {
    let standing: Vec<(f32, f32)> = where_everyone_is.iter().map(|&(_, at)| (at.0, at.2)).collect();
    vermin.tick(&standing, dt);
    // Nobody about is nobody to steal from, and an empty server must not
    // be paying for a flood fill every twenty seconds.
    if standing.is_empty() {
        return Vec::new();
    }
    let night = ctx.clock.time_of_day().rem_euclid(1.0);
    let night = !(0.25..0.75).contains(&night);

    if vermin.spawn_due(dt) && night {
        make_a_rat(ctx, vermin);
    }

    if !vermin.raid_due(dt) {
        return Vec::new();
    }
    let rats = {
        let animals = ctx.animals.lock().unwrap_or_else(|e| e.into_inner());
        animals.where_the(primitive_shared::animals::Species::Rat)
    };
    if rats.is_empty() {
        return Vec::new();
    }
    let mut lights: std::collections::HashMap<primitive_shared::types::ChunkPos, Vec<u8>> =
        std::collections::HashMap::new();
    let mut chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
    logic::vermin::raid(&mut chests, &rats, |at| light_for_vermin(ctx, &mut lights, at))
}

/// Puts one rat in the darkest lived-in corner there is, if the world
/// will take another.
fn make_a_rat(ctx: &Arc<Context>, vermin: &logic::vermin::Vermin) {
    use primitive_shared::animals::Species;
    let living = {
        let animals = ctx.animals.lock().unwrap_or_else(|e| e.into_inner());
        animals.where_the(Species::Rat).len()
    };
    if logic::vermin::Vermin::room_for_more(living) == 0 {
        return;
    }
    // **One flood fill a chunk, not one a column.** `dark_floor_in` walks
    // up to sixty-four columns of a cell and gives up only when every one
    // of them is lit -- which is exactly what happens to a player who has
    // done the one thing the mechanic asks of them and put a torch in the
    // storeroom. Asking the world about each column on its own meant a
    // chunk decode and a whole-chunk light pass apiece (0.70 ms measured,
    // `lighting::bench_lighting`), so a lit home cost forty-five
    // milliseconds a cell and a world with a few lived-in places stalled
    // the tick for half a second every thirty seconds -- a hitch you
    // earned by defending yourself properly. An eight-block cell covers
    // four chunks at the very most and usually one, so the memo turns
    // sixty-four fills into one or four. It is the same memo
    // `light_for_vermin` keeps for a raid, and it lives exactly as long:
    // one pass, so no answer here can come from a torch that has since
    // burnt out.
    let mut probe = ColumnProbe::new(ctx);
    let at = vermin.somewhere_to_come_out(true, |cell| {
        logic::vermin::dark_floor_in(cell, true, |x, z| probe.standing_room(x, z))
    });
    let Some(at) = at else {
        return;
    };
    let born = {
        let mut animals = ctx.animals.lock().unwrap_or_else(|e| e.into_inner());
        animals.spawn_at(Species::Rat, at)
    };
    if let Some(entity) = born {
        entity_appeared(ctx, entity, at, true);
    }
}

/// Somewhere to stand, column by column, with the chunks it has already
/// looked at kept for the length of one spawner pass.
///
/// The memo is the whole reason this is a struct rather than a function:
/// see `make_a_rat`. `fills` is what the test watches -- the number of
/// light passes actually run, which is the cost, as opposed to the number
/// of columns asked about, which is free.
struct ColumnProbe<'a> {
    ctx: &'a Arc<Context>,
    seen: std::collections::HashMap<
        primitive_shared::types::ChunkPos,
        (Vec<primitive_shared::types::BlockId>, Vec<u8>),
    >,
    fills: usize,
}

impl<'a> ColumnProbe<'a> {
    fn new(ctx: &'a Arc<Context>) -> ColumnProbe<'a> {
        ColumnProbe { ctx, seen: std::collections::HashMap::new(), fills: 0 }
    }

    /// A place to stand in this column, and how dark it is there.
    ///
    /// `None` for a column in a chunk nobody has loaded, for one with no
    /// floor, and for one whose floor is under water -- a rat is not a
    /// fish, and a vermin spawner that did not say so would put them in
    /// the bottom of the well.
    fn standing_room(&mut self, x: i32, z: i32) -> Option<(f32, u8)> {
        use primitive_shared::types::{is_air, is_liquid, CHUNK_SIZE_Y};
        let (pos, lx, lz) = primitive_shared::types::ChunkPos::from_global(x, z);
        let (blocks, light) = match self.seen.entry(pos) {
            std::collections::hash_map::Entry::Occupied(held) => held.into_mut(),
            std::collections::hash_map::Entry::Vacant(empty) => {
                // A chunk nobody has loaded is not memoised as "missing":
                // it is a handful of columns at the edge of a cell, and
                // holding a `None` for it would mean a second map to say
                // which chunks were absent. Absent chunks cost a cache
                // lookup and nothing else.
                let chunk = self.ctx.world.cached(pos)?;
                let blocks = chunk.to_blocks();
                let light = primitive_shared::lighting::compute_isolated(&blocks);
                self.fills += 1;
                empty.insert((blocks, light))
            }
        };
        // Downwards from the top: the first air over something solid is the
        // floor of whatever room is highest here, which is the floor a player
        // walking about is on.
        for y in (1..CHUNK_SIZE_Y - 1).rev() {
            let here = primitive_shared::types::Chunk::index(lx, y, lz);
            let below = primitive_shared::types::Chunk::index(lx, y - 1, lz);
            let head = primitive_shared::types::Chunk::index(lx, y + 1, lz);
            let (floor, air, over) = (blocks[below], blocks[here], blocks[head]);
            if is_air(floor) || is_liquid(floor) || !is_air(air) || !is_air(over) {
                continue;
            }
            // Whichever of the two is brighter: a torch and the sun both keep
            // rats out, and reading only the block light would make a doorway
            // at noon a nest.
            let packed = light.get(here).copied().unwrap_or(0);
            let lit = (packed & 0x0F).max((packed >> 4) & 0x0F);
            return Some((y as f32, lit));
        }
        None
    }
}

/// The light over one container, memoised by chunk for the length of one
/// raid. See `step_vermin`.
fn light_for_vermin(
    ctx: &Arc<Context>,
    lights: &mut std::collections::HashMap<primitive_shared::types::ChunkPos, Vec<u8>>,
    at: containers::ChestPos,
) -> u8 {
    use primitive_shared::types::CHUNK_SIZE_Y;
    if at.1 < 0 || at.1 >= CHUNK_SIZE_Y as i32 {
        return 0;
    }
    let (pos, lx, lz) = primitive_shared::types::ChunkPos::from_global(at.0, at.2);
    let light = match lights.entry(pos) {
        std::collections::hash_map::Entry::Occupied(held) => held.into_mut(),
        std::collections::hash_map::Entry::Vacant(empty) => {
            let Some(chunk) = ctx.world.cached(pos) else {
                // A chest in a chunk nobody has loaded is not raided at
                // all: `raid` is only ever asked about chests beside a
                // rat, and a rat is in a loaded chunk by definition. A
                // bright answer is the safe one either way.
                return 15;
            };
            empty.insert(primitive_shared::lighting::compute_isolated(&chunk.to_blocks()))
        }
    };
    let packed = light
        .get(primitive_shared::types::Chunk::index(lx, at.1 as usize, lz))
        .copied()
        .unwrap_or(0);
    (packed & 0x0F).max((packed >> 4) & 0x0F)
}

/// Sends it to *everyone* standing at that chest.
///
/// The reason two players can share one: whoever changed it is told the
/// same way everyone else is, so there is one code path and no chance of
/// the mover seeing something the others do not.
fn broadcast_chest_state(ctx: &Arc<Context>, at: containers::ChestPos) {
    // A body's contents are also what it is drawn wearing, and *that* is
    // for everybody who can see it, watching or not. Every gesture that
    // changes what is in a container ends here, which is why it is asked
    // here and not at each of them.
    tell_body_worn(ctx, at);
    // ...and a thing set down is drawn as what is in it, on the same terms
    // -- the rot clock turning a loaf in one ends here too.
    tell_set_down(ctx, at);
    // **Nobody looking, nothing to send.** Asked first because building
    // the message is the expensive half -- a forty-slot snapshot cloned
    // per watcher, and for a rack a climate sample as well -- and the
    // racks call this every two seconds for every frame in a loaded
    // chunk, which is mostly frames nobody is standing at.
    let watched = ctx.registry.handles().iter().any(|handle| {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.open_chest == Some(at)
    });
    if !watched {
        return;
    }
    let inventory = {
        let chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
        chests.contents(at)
    };
    let (kind, hearth, rack) = describe_container(ctx, at, &inventory);
    for handle in ctx.registry.handles() {
        let watching = {
            let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            state.open_chest == Some(at)
        };
        if watching {
            handle.send(ServerMessage::ChestState {
                global_x: at.0,
                global_y: at.1,
                global_z: at.2,
                inventory: inventory.clone(),
                kind,
                hearth,
                rack,
            });
        }
    }
}

/// Shuts the screen of everyone who has this chest open.
///
/// Called when the block goes. Leaving them looking at a chest that no
/// longer exists is how a player puts something into nothing.
pub(crate) fn close_chest_for_everyone(ctx: &Arc<Context>, at: containers::ChestPos) {
    for handle in ctx.registry.handles() {
        let watching = {
            let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            if state.open_chest == Some(at) {
                state.open_chest = None;
                true
            } else {
                false
            }
        };
        if watching {
            handle.send(ServerMessage::ChestClosed);
            container_closed(ctx, handle.id, at);
        }
    }
    // The lid comes down for everyone watching it, which is not the same
    // set: the block may have gone, and then there is nothing to draw a lid
    // on and this says nothing (`tell_chest_lid`).
    tell_chest_lid(ctx, at);
}

/// Which set of slot rules the container at `at` plays by.
///
/// **Three containers, one store.** A chest is forty slots that mean
/// nothing in particular; a hearth is seven that mean something (see
/// `primitive_shared::hearth`); a drying rack is two (see
/// `primitive_shared::rack`). Every gesture below asks this once and
/// then follows one set of rules, which is what stops the third kind of
/// container from being a third copy of the chest code.
///
/// A cell nobody has loaded, or one holding something that is not a
/// container at all, reads as a chest -- the harmless answer: the
/// gesture is refused a moment later by `usable_chest`, which is where
/// "is that still a container" belongs.
#[derive(Clone, Copy, PartialEq)]
enum Roles {
    Chest,
    /// A dead player's body, or the bones it rots to: a chest's rules,
    /// over a chest's forty and -- when the player died wearing a rucksack
    /// -- the rucksack's compartment after them (`CORPSE_COMPARTMENT`).
    ///
    /// **Its own role rather than a chest with a longer limit**, because the
    /// limit is the whole difference and it has to be refused somewhere. A
    /// chest that accepted square forty-five would be a chest whose client
    /// could put things into squares it never draws; a save edited, or a
    /// cell that was a body and is now a chest, would then be a box with a
    /// hidden back room.
    Body,
    Hearth(primitive_shared::hearth::Kind),
    /// A rack, and which of the two: the larder of two by two or the hide
    /// frame (`rack::Trade`). The slots are the same; what goes on the
    /// frame is not.
    Rack(primitive_shared::rack::Trade),
    /// A set-down jug: one slot, loose goods only, a jug's measure of
    /// them. See `inventory::VESSEL_SLOT`.
    Vessel,
    /// A horse's saddlebags: a chest's rules over `horse::BAGS_SLOTS`
    /// squares. Never read off a cell -- the bags are on a horse, not in the
    /// world -- so `roles_at` never answers it; `horses::with_open_bags`
    /// hands it in.
    Bags,
    /// A cache's bundle or pot, open in its hole: a chest's rules over its
    /// own few squares (`cache::holder_slots`). A square past them is the
    /// back room the body's note warns of.
    Cache(usize),
}

fn roles_at(ctx: &Arc<Context>, at: containers::ChestPos) -> Roles {
    let Some(block) = ctx.world.cached_block(at.0, at.1, at.2) else {
        return Roles::Chest;
    };
    if let Some(kind) = primitive_shared::hearth::Kind::of(block) {
        return Roles::Hearth(kind);
    }
    if let Some(trade) = primitive_shared::rack::Trade::of(block) {
        return Roles::Rack(trade);
    }
    if primitive_shared::types::opens_as_vessel(block) {
        return Roles::Vessel;
    }
    if primitive_shared::types::is_corpse(block) {
        return Roles::Body;
    }
    if let Some(slots) = primitive_shared::cache::holder_slots(block) {
        return Roles::Cache(slots);
    }
    Roles::Chest
}

/// May this block be put into that slot of the container at `at`? See
/// `Roles::accepts`, which is the rule once the world has said which
/// container it is.
///
/// Only a mod asks this of a slot (`api_impl`); the server's own paths hold
/// the `Roles` already. Compiled with the mods, so a phone -- whose server
/// has none -- does not build a function nothing calls.
#[cfg(feature = "mods")]
fn container_accepts(
    ctx: &Arc<Context>,
    at: containers::ChestPos,
    slot: usize,
    block: primitive_shared::types::BlockId,
) -> bool {
    roles_at(ctx, at).accepts(slot, block)
}

impl Roles {
    /// May this block be put into that slot of a container playing by
    /// these rules?
    ///
    /// **A chest takes anything anywhere; a hearth does not, and neither
    /// does a rack.** Nothing goes into a hearth's output slots -- they are
    /// where it puts things, and a player who can fill them can jam the
    /// furnace -- only fuel goes in the fuel slot, and nothing but a skin
    /// goes on a frame. Checked here as well as drawn on the client, for the
    /// reason every other rule in this file is checked here: the client is
    /// a request, not an authority.
    fn accepts(self, slot: usize, block: primitive_shared::types::BlockId) -> bool {
        match self {
            // `CHEST_SLOTS`, not the player's own count: a box in the
            // world stayed forty squares when the pack was halved, and
            // validating against the pack would have made the back half
            // of every chest unreachable -- with everything already in
            // it still there and no way to get it out.
            Roles::Chest => slot < primitive_shared::inventory::CHEST_SLOTS,
            // Up to the end of a rucksack's compartment. A body that has
            // none is forty long, and a move into a square it does not have
            // comes back from `put_in_slot` whole and goes back where it
            // came from -- so the length of the body is the rest of the
            // rule, and it is not a second thing to keep true here.
            Roles::Body => slot < primitive_shared::inventory::CORPSE_SLOTS,
            Roles::Bags => slot < primitive_shared::horse::BAGS_SLOTS,
            Roles::Cache(slots) => slot < slots,
            Roles::Hearth(_) => primitive_shared::hearth::accepts(slot, block),
            Roles::Rack(trade) => primitive_shared::rack::accepts_on(trade, slot, block),
            // One slot, and only what a jug in the hand would take -- the
            // same `jug_room` question, so a jug on a shelf is not a way
            // round the rot clock or round a vessel inside a vessel.
            Roles::Vessel => {
                slot == primitive_shared::inventory::VESSEL_SLOT
                    && primitive_shared::inventory::jug_room(None, block) > 0
            }
        }
    }
}

/// Where a shift-click from the pack should land in a hearth.
///
/// Fuel goes to the fuel slot and everything else to the ingredients,
/// which is the only routing a player would ever want and saves them
/// dragging charcoal to a particular square. `None` for a block a hearth
/// has no use for at all -- an ingot, say -- which then stays in the
/// pack rather than being swallowed by a slot it will never leave.
fn hearth_target(contents: &primitive_shared::inventory::Inventory, block: primitive_shared::types::BlockId) -> Option<std::ops::Range<usize>> {
    use primitive_shared::hearth::{FUEL_SLOT, INPUT_SLOTS};
    if primitive_shared::hearth::is_fuel(block) {
        let fuel = FUEL_SLOT..FUEL_SLOT + 1;
        // ...unless the fuel slot is full of something else, in which
        // case it is an ingredient: charcoal is both, and a hearth with
        // a full fuel slot should still take coal to smelt with.
        match contents.block_in(FUEL_SLOT) {
            None => return Some(fuel),
            Some(held) if held == block => return Some(fuel),
            Some(_) => {}
        }
    }
    Some(INPUT_SLOTS)
}

/// Where a shift-click from the pack should land in a rack.
///
/// The frame, or nowhere. A rack has exactly one slot a player may put
/// anything in and exactly one kind of thing that goes in it, so the
/// gesture is either "put this skin on the frame" or it is not a gesture
/// at all -- and a stone that vanished into a rack would be a stone the
/// player has to fish back out.
fn rack_target(trade: primitive_shared::rack::Trade, block: primitive_shared::types::BlockId) -> Option<std::ops::Range<usize>> {
    use primitive_shared::rack::HIDE_SLOT;
    trade.takes(block).then_some(HIDE_SLOT..HIDE_SLOT + 1)
}

/// Says why a rack refused what was offered to it, **when the reason is that
/// it is the other rack's work** (`rack::refused_for_its_trade`): a skin at
/// the larder, a fish at the frame. Silent for everything else, which is
/// the refusal a stone always got.
fn tell_rack_refused(handle: &Arc<players::PlayerHandle>, roles: Roles, offered: Option<primitive_shared::types::BlockId>) {
    let (Roles::Rack(trade), Some(offered)) = (roles, offered) else {
        return;
    };
    if primitive_shared::rack::refused_for_its_trade(trade, offered) {
        handle.send(ServerMessage::RackRefused { rack: trade });
    }
}

/// One move between a player's pack and the chest they have open.
///
/// `half` is the right-click. `from` and `to` may name either side, so
/// this is also how things are rearranged inside a chest or inside a
/// pack while the screen is up.
pub(crate) fn chest_move(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    from: (Side, u8),
    to: (Side, u8),
    portion: primitive_shared::inventory::Portion,
) {
    // **The saddlebags first**: a player with a horse's bags open is at the
    // bags, and has no chest open (`horses::open_bags` shuts it).
    if horses::with_open_bags(ctx, handle, |pack, bags| {
        container_move(pack, bags, Roles::Bags, (from.0, from.1 as usize), (to.0, to.1 as usize), portion)
    })
    .is_some()
    {
        return;
    }
    let Some(at) = reachable_chest(ctx, handle) else {
        return;
    };
    #[cfg(test)]
    interleave::here("chest_move: the chest was there");
    let (from_side, from_slot) = (from.0, from.1 as usize);
    let (to_side, to_slot) = (to.0, to.1 as usize);
    if from_side == to_side && from_slot == to_slot {
        return;
    }

    // Read once, before either lock: `roles_at` reads the world, and the
    // pure half below must not reach for anything.
    let roles = roles_at(ctx, at);
    // What is being offered to the container, for the one refusal that is
    // said out loud (`tell_rack_refused`). Read before the move, because
    // after it the stack is somewhere else.
    let offered = match (from_side, to_side) {
        (Side::Pack, Side::Chest) => handle.state.lock().unwrap_or_else(|e| e.into_inner()).inventory.block_in(from_slot),
        _ => None,
    };
    let changed = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let mut chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
        // The chest asked for again under its lock (`Chests::edit_standing`):
        // a break between `reachable_chest` and here left this move making a
        // store under air.
        chests
            .edit_standing(at, || still_standing(ctx, at), |chest| {
                container_move(
                    &mut state.inventory,
                    chest,
                    roles,
                    (from_side, from_slot),
                    (to_side, to_slot),
                    portion,
                )
            })
            .unwrap_or(false)
    };

    if changed {
        finish_chest_gesture(ctx, handle, at);
    } else {
        tell_rack_refused(handle, roles, offered);
    }
}

/// The whole of a `ChestMove`, with the world already asked what kind of
/// container this is.
///
/// Pure, so that the rule about which slot may hold what can be tested on
/// two inventories rather than on a server.
fn container_move(
    pack: &mut primitive_shared::inventory::Inventory,
    chest: &mut primitive_shared::inventory::Inventory,
    roles: Roles,
    (from_side, from_slot): (Side, usize),
    (to_side, to_slot): (Side, usize),
    portion: primitive_shared::inventory::Portion,
) -> bool {
    use primitive_shared::inventory::{move_between, split_some_between, Portion};
    // How many a part-move carries, out of the stack it is taken from.
    // `None` is the whole stack, which is not a split: it merges, and it
    // swaps with a different block in the way, where a part refuses one.
    let part = |count: u32| match portion {
        Portion::Whole => None,
        _ => Some(portion.of(count)),
    };
    let allowed = |slot: usize, block: primitive_shared::types::BlockId| roles.accepts(slot, block);
    // **A swap is two moves, and the second one goes into the container
    // too.** Only the first used to be asked: a player lifting supper out
    // of the tray and dropping it on a square of the belt holding sticks
    // got the supper -- and the sticks went into the output tray, which
    // nothing may be put into, and the fire stopped with nowhere to put
    // the next steak. The same on a rack (a stone on the leather peg) and
    // in a jug (an axe inside it). A different block in the way of a move
    // out of a container is fine only if the slot it lands back in takes
    // it; otherwise the gesture does nothing, exactly as a refused drop in
    // does.
    let swap_back_allowed = |slot: usize,
                             moving: primitive_shared::types::BlockId,
                             in_the_way: Option<primitive_shared::types::BlockId>| {
        match in_the_way {
            Some(there) if there != moving => allowed(slot, there),
            _ => true,
        }
    };
    match (from_side, to_side) {
        // Within one inventory: the pack's own rules, which
        // already know how to merge, swap and halve.
        (Side::Pack, Side::Pack) => match part(pack.count_in(from_slot)) {
            Some(wanted) => pack.split_some_into(from_slot, to_slot, wanted),
            None => pack.move_or_merge(from_slot, to_slot),
        },
        (Side::Chest, Side::Chest) => {
            // Rearranging inside the container obeys the same
            // rule: sliding ore from an input slot into the
            // output tray is the same jam by another route.
            match chest.block_in(from_slot) {
                Some(block) if allowed(to_slot, block) => {
                    if let Some(wanted) = part(chest.count_in(from_slot)) {
                        chest.split_some_into(from_slot, to_slot, wanted)
                    } else if swap_back_allowed(from_slot, block, chest.block_in(to_slot)) {
                        chest.move_or_merge(from_slot, to_slot)
                    } else {
                        false
                    }
                }
                _ => false,
            }
        }
        // **Into a set-down jug, all that fits, half or not.**
        // `move_between` would put a whole stack of 128 seeds into
        // the jug's slot, because the store's slot limit is the
        // pack's; the jug's measure is `JUG_UNITS`, and only
        // `pour_into_vessel` knows it. The same pour the jug in the
        // hand gets, so the jug on the shelf is not a bigger jug.
        (Side::Pack, Side::Chest) if roles == Roles::Vessel => {
            to_slot == primitive_shared::inventory::VESSEL_SLOT
                && primitive_shared::inventory::pour_into_vessel(pack, from_slot, chest) > 0
        }
        (Side::Pack, Side::Chest) => {
            // The one gesture a hearth can refuse: what the
            // player is holding has to be something that slot
            // takes. Read before the move, because after it the
            // stack is somewhere else.
            match pack.block_in(from_slot) {
                Some(block) if allowed(to_slot, block) => match part(pack.count_in(from_slot)) {
                    Some(wanted) => split_some_between(pack, from_slot, chest, to_slot, wanted),
                    None => move_between(pack, from_slot, chest, to_slot),
                },
                _ => false,
            }
        }
        (Side::Chest, Side::Pack) => match chest.block_in(from_slot) {
            Some(_) if portion != Portion::Whole => {
                let wanted = portion.of(chest.count_in(from_slot));
                split_some_between(chest, from_slot, pack, to_slot, wanted)
            }
            Some(block) if swap_back_allowed(from_slot, block, pack.block_in(to_slot)) => {
                move_between(chest, from_slot, pack, to_slot)
            }
            _ => false,
        },
    }
}

/// The shift-click: a whole slot to the other side.
pub(crate) fn chest_quick_move(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    side: Side,
    slot: u8,
) {
    if horses::with_open_bags(ctx, handle, |pack, bags| match side {
        Side::Chest => primitive_shared::inventory::quick_move_between(bags, slot as usize, pack),
        Side::Pack => shift_into_roles(pack, slot as usize, bags, Roles::Bags),
    })
    .is_some()
    {
        return;
    }
    let Some(at) = reachable_chest(ctx, handle) else {
        return;
    };
    let slot = slot as usize;
    let roles = roles_at(ctx, at);
    let changed = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let mut chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
        // Under the lock, for `chest_move`'s reason.
        chests
            .edit_standing(at, || still_standing(ctx, at), |chest| {
                use primitive_shared::inventory::quick_move_between;
                match side {
                    // Out of a container: the same whatever it is. A
                    // shift-click on the output tray is how a player empties
                    // a furnace -- or takes the leather off a rack -- and it
                    // must not be refused because the slot it came from does
                    // not "accept" what is in it.
                    Side::Chest => quick_move_between(chest, slot, &mut state.inventory),
                    // ...and in, routed rather than dropped in the first
                    // slot with room. See `shift_into_roles`.
                    Side::Pack => shift_into_roles(&mut state.inventory, slot, chest, roles),
                }
            })
            .unwrap_or(false)
    };
    if changed {
        finish_chest_gesture(ctx, handle, at);
    } else if side == Side::Pack {
        let offered = handle.state.lock().unwrap_or_else(|e| e.into_inner()).inventory.block_in(slot);
        tell_rack_refused(handle, roles, offered);
    }
}

/// Every stack of one kind across to the other side: the ctrl-click. See
/// `ClientMessage::ChestMoveKind`.
///
/// Each stack goes exactly as its own shift-click would -- out of a
/// container anywhere with room, into one by role -- so this is the same
/// rule as `chest_quick_move` applied to every slot that holds the kind,
/// and a hearth cannot be filled the wrong way round by it.
pub(crate) fn chest_move_kind(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, side: Side, slot: u8) {
    if horses::with_open_bags(ctx, handle, |pack, bags| move_kind(pack, bags, Roles::Bags, side, slot)).is_some() {
        return;
    }
    let Some(at) = reachable_chest(ctx, handle) else {
        return;
    };
    let roles = roles_at(ctx, at);
    let changed = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let mut chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
        // Under the lock, for `chest_move`'s reason.
        chests
            .edit_standing(at, || still_standing(ctx, at), |chest| move_kind(&mut state.inventory, chest, roles, side, slot))
            .unwrap_or(false)
    };
    if changed {
        finish_chest_gesture(ctx, handle, at);
    }
}

/// The whole of a `ChestMoveKind` between a pack and a container: pure, so
/// the chest and the saddlebags share it.
fn move_kind(
    pack: &mut primitive_shared::inventory::Inventory,
    chest: &mut primitive_shared::inventory::Inventory,
    roles: Roles,
    side: Side,
    slot: u8,
) -> bool {
    use primitive_shared::inventory::quick_move_between;
    use primitive_shared::types::block_kind;
    let from: &primitive_shared::inventory::Inventory = match side {
        Side::Chest => chest,
        Side::Pack => pack,
    };
    let Some(kind) = from.block_in(slot as usize).map(block_kind) else {
        return false;
    };
    let mut moved = false;
    // Every square the side being emptied has -- a body's
    // compartment included, for the reason `chest_bulk_move` gives.
    let squares = match side {
        Side::Chest => chest.slots().len(),
        // The pack's own length, rucksack and all: this was `SLOTS`,
        // and a worn rucksack's compartment was skipped.
        Side::Pack => pack.slots().len(),
    };
    for each in 0..squares {
        match side {
            Side::Chest => {
                if chest.block_in(each).map(block_kind) == Some(kind) {
                    moved |= quick_move_between(chest, each, pack);
                }
            }
            Side::Pack => {
                if pack.block_in(each).map(block_kind) == Some(kind) {
                    moved |= shift_into_roles(pack, each, chest, roles);
                }
            }
        }
    }
    moved
}

/// A shift-click from the pack into a container with roles.
///
/// Not `quick_move_between`, which fills the first slot with room --
/// in a hearth that is an input slot, so charcoal shift-clicked at a
/// kiln would go in as an *ingredient* and never be burnt, and in a rack
/// it is the frame, so anything at all would land on it. What a player
/// means by the gesture is "put this where it belongs", and where it
/// belongs is a fact about the block.
fn shift_into_roles(
    pack: &mut primitive_shared::inventory::Inventory,
    slot: usize,
    container: &mut primitive_shared::inventory::Inventory,
    roles: Roles,
) -> bool {
    let Some(stack) = pack.slots().get(slot).copied().flatten() else {
        return false;
    };
    let range = match roles {
        // A chest has no roles at all: the first slot with room is
        // exactly where the player means it to go.
        Roles::Chest | Roles::Body => {
            return primitive_shared::inventory::quick_move_between(pack, slot, container)
        }
        Roles::Hearth(_) => hearth_target(container, stack.block),
        Roles::Rack(trade) => rack_target(trade, stack.block),
        Roles::Bags => Some(0..primitive_shared::horse::BAGS_SLOTS),
        Roles::Cache(slots) => Some(0..slots),
        // A jug's slot, capped at a jug's measure -- `add_within` would
        // cap it at a stack. See the same arm in `chest_move`.
        Roles::Vessel => {
            return primitive_shared::inventory::pour_into_vessel(pack, slot, container) > 0
        }
    };
    let Some(range) = range else {
        return false;
    };
    // `add_worn_within`, carrying the stack's `damage`: this was
    // `add_within`, and a worn pick shift-clicked into a campfire came back
    // out of it new -- and a jug of grain came back empty. See
    // `Inventory::add_worn_within`.
    let left = container.add_worn_within(range, stack.block, stack.count, stack.damage);
    let moved = stack.count - left;
    if moved == 0 {
        return false;
    }
    pack.take_from(slot, moved);
    true
}

/// Everything that fits, in one gesture.
///
/// The loop is here rather than on the client for the reason every
/// other chest gesture is: the client would have to send forty
/// messages, the rate limit exists to refuse exactly that, and a
/// transfer that is half applied is worse than one that is refused. It
/// is also the only version that can be *atomic* -- both sides see one
/// answer, with no window in which the pack and the chest disagree.
///
/// What does not fit stays where it is. A player who asks to store
/// everything and has nine slots' worth of room gets nine slots' worth
/// stored, which is what "store what fits" means and what the button
/// says.
pub(crate) fn chest_bulk_move(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    to_chest: bool,
) {
    if horses::with_open_bags(ctx, handle, |pack, bags| bulk_move(pack, bags, Roles::Bags, to_chest)).is_some() {
        return;
    }
    let Some(at) = reachable_chest(ctx, handle) else {
        return;
    };
    let roles = roles_at(ctx, at);
    let changed = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let mut chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
        // Under the lock, for `chest_move`'s reason.
        chests
            .edit_standing(at, || still_standing(ctx, at), |chest| bulk_move(&mut state.inventory, chest, roles, to_chest))
            .unwrap_or(false)
    };
    if changed {
        finish_chest_gesture(ctx, handle, at);
    }
}

/// The whole of a `ChestBulkMove`: pure, for `move_kind`'s reason.
fn bulk_move(
    pack: &mut primitive_shared::inventory::Inventory,
    chest: &mut primitive_shared::inventory::Inventory,
    roles: Roles,
    to_chest: bool,
) -> bool {
    use primitive_shared::inventory::quick_move_between;
    let mut moved = false;
    // Out of a container, every square it has: TAKE ALL at a body
    // stopped at the fortieth, and the rucksack's compartment after
    // it was the one part of a dead player's things the button
    // did not reach.
    // Into one, the same for the pack: STORE ALL stopped at the fortieth
    // square too, and left a worn rucksack full.
    let squares = if to_chest { pack.slots().len() } else { chest.slots().len() };
    for slot in 0..squares {
        moved |= if to_chest {
            shift_into_roles(pack, slot, chest, roles)
        } else {
            quick_move_between(chest, slot, pack)
        };
    }
    moved
}

/// Folds the part-stacks in an open container together.
///
/// **Not offered for a hearth or a rack**, and the reason is the roles:
/// tidying sorts by block and packs from the top, which would shovel the
/// fuel into an ingredient slot and the results back in with the ore --
/// or slide the leather back onto the frame. Their slots mean things; a
/// chest's are forty of the same.
pub(crate) fn chest_sort(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>) {
    let Some(at) = reachable_chest(ctx, handle) else {
        return;
    };
    // A body tidies like a chest; `sort_all` keeps its rucksack's
    // compartment on its own side of the seam.
    if !matches!(roles_at(ctx, at), Roles::Chest | Roles::Body) {
        return;
    }
    let changed = {
        let mut chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
        // Under the lock, for `chest_move`'s reason.
        chests.edit_standing(at, || still_standing(ctx, at), |chest| chest.sort_all()).unwrap_or(false)
    };
    if changed {
        broadcast_chest_state(ctx, at);
    }
}

/// The container this player has open, if they can still reach it.
fn reachable_chest(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
) -> Option<containers::ChestPos> {
    let (at, position, dead) = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        (state.open_chest?, state.position, state.vitals.is_dead())
    };
    if dead || !chest_in_use(ctx, primitive_shared::geometry::narrow(position), at) {
        // Walked off, died, or someone broke it: shut the screen rather
        // than silently ignoring everything they do at it.
        close_chest_for_everyone(ctx, at);
        return None;
    }
    Some(at)
}

/// What every successful gesture ends with: both sides told what they
/// hold now.
fn finish_chest_gesture(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    at: containers::ChestPos,
) {
    {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.inventory_dirty = true;
    }
    send_inventory(handle);
    broadcast_chest_state(ctx, at);
    refresh_rack_block(ctx, at);
}

/// Puts the skin on the rack, or takes it off -- **on the block**.
///
/// A drying rack is drawn as a frame with a hide stretched in it when it
/// has one and as a bare frame when it does not (see
/// `mesh::rack_block`), and which of the two is a bit on the block id
/// (`types::RACK_LOADED`). That bit is what a *chunk* carries, so it is
/// the only part of a container's contents anybody can see from across
/// the camp -- and the whole reason a tannery reads as a tannery rather
/// than as a row of identical frames.
///
/// Called after everything that can change what is on a frame: a
/// player's gesture, and the step that turns a skin into leather. Cheap
/// enough for both -- it compares the two ids and writes nothing when
/// they agree, which is every call but the two that matter.
pub(crate) fn refresh_rack_block(ctx: &Arc<Context>, at: containers::ChestPos) {
    let Some(block) = ctx.world.cached_block(at.0, at.1, at.2) else {
        return;
    };
    if !primitive_shared::rack::is_rack(block) {
        return;
    }
    let contents = {
        let chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
        chests.contents(at)
    };
    // **A rack of four cells says what hangs on it in its own bits**
    // (`types::rack_goods`): two a cell, four a column, an index into
    // `rack::HANGING`. The near column shows what was hung and the far one
    // what has come off dry (`rack::columns_showing`), so a player across
    // the camp can see a rack of red strips turn dark from the far end.
    //
    // A lone cell from an older save has nowhere to put four bits and keeps
    // the one it always had: `RACK_LOADED`, "there is a skin on it". A hide
    // frame says one thing more, that the skin has cured and is waiting in
    // the tray (`types::HIDE_CURED`), so a frame is drawn bare only when
    // there is nothing on it to take.
    let whole = primitive_shared::types::rack_whole(at, block, |cell| ctx.world.cached_block(cell.0, cell.1, cell.2));
    #[cfg(test)]
    crate::interleave::here("refresh_rack_block: the cells were read");
    let mut changes = Vec::new();
    if whole {
        let (near, far) = primitive_shared::rack::columns_showing(&contents);
        let anchor = primitive_shared::types::rack_anchor(at, block);
        for (cell, shape) in primitive_shared::types::rack_cells(anchor, primitive_shared::types::block_facing(block)) {
            let column = if primitive_shared::types::rack_is_far(shape) { far } else { near };
            let bits = if primitive_shared::types::rack_is_top(shape) { column >> 2 } else { column & 0b11 };
            let wanted = primitive_shared::types::with_rack_goods(shape, bits);
            // **Only over a cell that still is this rack's, as it was read**
            // (`World::replace_block`). This was a plain write, and a break
            // landing between the read above and here took the four cells
            // and dropped the rack -- and the repaint then wrote all four
            // back with the goods on them: a rack on the ground and the same
            // rack standing. A cell taken since is left as it is.
            let Some(there) = ctx.world.cached_block(cell.0, cell.1, cell.2) else {
                continue;
            };
            if there == wanted || primitive_shared::types::rack_shape(there) != shape {
                continue;
            }
            if !ctx.world.replace_block(cell.0, cell.1, cell.2, there, wanted) {
                continue;
            }
            changes.push(BlockChange { global_x: cell.0, global_y: cell.1, global_z: cell.2, block_id: wanted });
        }
    } else {
        let raw = contents
            .block_in(primitive_shared::rack::HIDE_SLOT)
            .and_then(primitive_shared::rack::cures_into)
            .is_some();
        let cured = contents.block_in(primitive_shared::rack::LEATHER_SLOT).is_some();
        let wanted = primitive_shared::types::hide_frame_showing(block, raw, cured);
        if wanted == block {
            return;
        }
        // Over the frame as it was read, for the four cells' reason above.
        if !ctx.world.replace_block(at.0, at.1, at.2, block, wanted) {
            return;
        }
        changes.push(BlockChange { global_x: at.0, global_y: at.1, global_z: at.2, block_id: wanted });
    }
    if changes.is_empty() {
        return;
    }
    // Through the ordinary broadcast, so the cells are remeshed for
    // everyone who can see them -- the same path a placed block takes.
    broadcast_changes(ctx, changes);
}

/// Kills whoever is standing where the trunk is about to land.
///
/// **A tree that falls on you kills you**, and it is the one thing in
/// this game that does not take a fraction of your health first. The
/// reasons it is not damage: a five-metre trunk is not a punch, the
/// number would have to be balanced against armour that is not armour
/// against *this*, and a player who survived it at two hearts would
/// have learnt nothing about standing under a tree they are cutting.
///
/// It is avoidable, and that is what makes it fair rather than cruel:
/// which way a tree goes is decided by its lean, the room around it and
/// the ground under it (see `logic::felling`) -- all of it visible from
/// where the player is standing, all of it the same every time, and the
/// feller's own cell is the tie-break that keeps a tree with a choice
/// from picking them.
///
/// The whole player box is tested against the whole cell, rather than
/// the cell their feet are in: a trunk laid through the square next to
/// you catches you if you are leaning into it, which is what a metre of
/// wood at head height does.
fn crush_anyone_under(
    ctx: &Arc<Context>,
    laid: &[((i32, i32, i32), primitive_shared::types::BlockId)],
) {
    use primitive_shared::geometry::{PLAYER_HALF_WIDTH, PLAYER_HEIGHT};

    if laid.is_empty() {
        return;
    }
    for handle in ctx.registry.handles() {
        let outcome = {
            let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            if state.vitals.is_dead() {
                continue;
            }
            let (px, py, pz) = state.position;
            if !px.is_finite() || !py.is_finite() || !pz.is_finite() {
                continue;
            }
            let hit = laid.iter().any(|&((cx, cy, cz), _)| {
                px + f64::from(PLAYER_HALF_WIDTH) > f64::from(cx as f32)
                    && px - f64::from(PLAYER_HALF_WIDTH) < f64::from(cx as f32 + 1.0)
                    && pz + f64::from(PLAYER_HALF_WIDTH) > f64::from(cz as f32)
                    && pz - f64::from(PLAYER_HALF_WIDTH) < f64::from(cz as f32 + 1.0)
                    && py + f64::from(PLAYER_HEIGHT) > f64::from(cy as f32)
                    && py < f64::from(cy as f32 + 1.0)
            });
            if !hit {
                continue;
            }
            // Whatever they had left. `hurt` is the one path that
            // announces a death, drops the pack and fires the hooks --
            // see `report_vitals` -- and going round it to set health to
            // zero would be a death nobody hears about.
            state.vitals.hurt(f32::MAX, "was crushed by a falling tree")
        };
        report_vitals(ctx, &handle, outcome);
    }
    // **And whatever animal stands there, on the same terms.** Only players
    // were asked, so a deer, a boar or a tethered horse in the lane of a
    // falling trunk lived on inside the logs written over it -- standing in
    // a wall of wood, where nothing in the animals' step gets a body out of
    // a solid. A falling stone already kills them (`collapse`); a tree that
    // spared them would be the one weight in the game that knows who it is
    // landing on. Killed through `Animals::hurt`, the one way to die, so the
    // carcass is laid where a carcass can lie.
    let mut animals = ctx.animals.lock().unwrap_or_else(|e| e.into_inner());
    let under: Vec<primitive_shared::protocol::EntityId> = animals
        .states()
        .into_iter()
        .filter_map(|state| {
            let primitive_shared::protocol::EntityKind::Animal { species, .. } = state.kind else {
                return None;
            };
            let (hx, _, hz) = species.half_extents();
            let (ax, ay, az) = (state.x, state.y, state.z);
            let (hx, hz, height) = (f64::from(hx), f64::from(hz), f64::from(species.height()));
            laid.iter()
                .any(|&((cx, cy, cz), _)| {
                    ax + hx > f64::from(cx)
                        && ax - hx < f64::from(cx) + 1.0
                        && az + hz > f64::from(cz)
                        && az - hz < f64::from(cz) + 1.0
                        && ay + height > f64::from(cy)
                        && ay < f64::from(cy) + 1.0
                })
                .then_some(state.id)
        })
        .collect();
    for id in under {
        let _ = animals.hurt(id, f32::MAX);
    }
}

/// Empties a chest into the world, because the block holding it is gone.
///
/// One dropped stack per slot rather than one per block: forty items
/// popping out of a broken chest is fine, five thousand is a server
/// falling over. The stacks land in the cell the chest was in, which is
/// now air, so they are reachable.
/// Brings a tree down, because its base was just cut.
///
/// Does nothing unless the cell that was broken was the bottom of a
/// standing trunk, so the break path can call it unconditionally --
/// `felling::fell` is the one that decides, and it decides from the
/// world rather than from anything the client said.
///
/// **What it does is edits**, through exactly the paths a player's own
/// edit takes: the falling sand is told, the cell mechanics are told,
/// and the changes go out through the same batching every other tick's
/// worth of changes uses. A tree that came down by a private route
/// would be a tree the water and the fires never heard about.
pub(crate) fn fell_tree(
    ctx: &Arc<Context>,
    stump: (i32, i32, i32),
    feller: Option<&Arc<players::PlayerHandle>>,
) -> u32 {
    // Where the axe was swung from, as a cell. The last of the four
    // things that decide which way the tree goes -- see `felling`.
    let from = feller.map(|handle| {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let (px, _, pz) = state.position;
        (px.floor() as i32, pz.floor() as i32)
    });
    // **Whatever the biome.** This asked the biome whether its trees had a
    // crown and did not fell a dead forest's bare poles at all, because
    // felling one cleared seven blocks and laid three ("в мёртвом лесу
    // деревья при рубке пропадают"). The trunk vanished because a fall kept
    // two thirds of it; a fall gives back every log now, so a dead tree
    // comes down as any other does -- and left standing, it was a pole on
    // air over the cut ("вообще не падают"). See `felling`'s module note.
    let plan = felling::fell(stump, |x, y, z| ctx.world.cached_block(x, y, z), from);
    if plan.is_empty() {
        return 0;
    }
    bring_down(ctx, stump, plan, feller)
}

/// **The second half of felling: a planned fall carried out** -- the cells
/// cleared, the fall told to every client, the logs written when it lands
/// (`land_trees`), and what it shook loose dropped at `stump`. Split out of
/// `fell_tree` for a tree nobody felled: a burnt one going over on its own
/// (`settle_burnt_trees`) falls by every one of these steps, or it would be
/// a tree the water, the fires and the mods never heard come down.
pub(crate) fn bring_down(
    ctx: &Arc<Context>,
    stump: (i32, i32, i32),
    plan: felling::Felled,
    feller: Option<&Arc<players::PlayerHandle>>,
) -> u32 {
    use primitive_shared::types::BLOCK_AIR;
    // **Asked before anything moves**, because a veto has to leave the
    // tree standing rather than put it back up. The plan is already
    // worked out, so the count a mod is shown is the real one -- an
    // event that said "a tree is coming down, somewhere, somehow" would
    // not be enough to decide anything with.
    if !tree_felled(
        ctx,
        feller.map(|h| h.id).unwrap_or(0),
        stump,
        (plan.cleared.len() + plan.laid.len()) as u32,
    ) {
        return 0;
    }
    // **Crushing is when it lands** (`land_trees`), not when the axe goes
    // through: the trunk is in the air for `fall::FALL_SECONDS`, and the
    // player under it is the one standing where it comes down.

    // The picture of the fall (`fall::TreeFall`): the logs where they will
    // lie, and everything else that came down where it stood. The cells the
    // laid logs stood in are drawn by those logs.
    let mut fall = primitive_shared::fall::TreeFall {
        stump,
        toward: (plan.toward.0 as i8, plan.toward.1 as i8),
        drop: plan.drop as i8,
        laid: plan.laid.clone(),
        falling: Vec::new(),
    };
    let stood: std::collections::HashSet<(i32, i32, i32)> = fall.stood_cells().collect();

    let mut changes: Vec<BlockChange> = Vec::new();
    // **A tree that comes down shakes its apples loose**, onto the ground
    // with the sticks -- what picking each by hand would have given, read
    // before the cell is cleared because afterwards it is air. Without it
    // an apple tree felled in fruit took its apples with the leaves they
    // hung in: the one food a player had walked to, deleted by the axe.
    let mut shaken: Vec<(primitive_shared::types::BlockId, u32)> = Vec::new();
    // **A prickly pear's crown comes down as what its clumps are**: their
    // pads and whatever fruit was on them, as cutting each would give
    // (`types::block_drop_count`, `also_drops`) -- not as the sticks a
    // handful of leaves is. Counted out of the leaves' sticks below.
    let mut pad_clumps = 0u32;
    // Cleared first and laid second, and the order matters for one cell:
    // the butt of a trunk that had nowhere to go lands in the stump's
    // own hole, which is a cell the clearing pass may also have touched.
    for (x, y, z) in plan.cleared {
        let was = ctx.world.cached_block(x, y, z);
        if let Some(block) = was.filter(|&b| !primitive_shared::types::is_air(b) && !primitive_shared::types::is_liquid(b)) {
            if !stood.contains(&(x, y, z)) {
                fall.falling.push(((x, y, z), block));
            }
        }
        // **A snag felled out of its pool leaves the pool**, the way cutting
        // one piece of it does (`types::block_residue`): its drowned pieces
        // are the water they stood in, and air there was a hole in the swamp.
        let left = if was.is_some_and(primitive_shared::types::stands_in_water) {
            primitive_shared::types::BLOCK_WATER
        } else {
            BLOCK_AIR
        };
        if !ctx.world.set_block(x, y, z, left) {
            continue;
        }
        if let Some(clump) = was.filter(|&b| primitive_shared::types::block_kind(b) == primitive_shared::types::BLOCK_CACTUS) {
            pad_clumps += 1;
            let pads = (primitive_shared::types::BLOCK_CACTUS, u32::from(primitive_shared::types::block_drop_count(clump)));
            for (drop, count) in std::iter::once(pads).chain(primitive_shared::types::also_drops(clump).map(|(d, c)| (d, u32::from(c)))) {
                match shaken.iter_mut().find(|(kind, _)| *kind == drop) {
                    Some((_, total)) => *total += count,
                    None => shaken.push((drop, count)),
                }
            }
        } else if let Some((drop, fruit)) = was
            .filter(|&b| primitive_shared::types::picks_by_hand(b))
            .and_then(|b| Some((primitive_shared::types::block_drop(b)?, b)))
        {
            let count = u32::from(primitive_shared::types::block_drop_count(fruit));
            match shaken.iter_mut().find(|(kind, _)| *kind == drop) {
                Some((_, total)) => *total += count,
                None => shaken.push((drop, count)),
            }
        }
        changes.push(BlockChange {
            global_x: x,
            global_y: y,
            global_z: z,
            // What was written, not air: a snag felled out of its pool left
            // water on the server and told every client there was a hole.
            block_id: left,
        });
    }
    // **The logs are written when they land** (`land_trees`), on the tick the
    // picture of the fall has them down -- not now, while every client is
    // still drawing them in the air.
    let laid_count = plan.laid.len() as u32;
    if !plan.laid.is_empty() {
        let due = ctx.clock.tick() + primitive_shared::fall::landing_ticks(ctx.settings.tick_rate_hz);
        ctx.tree_falls.lock().unwrap_or_else(|e| e.into_inner()).push(TreeComingDown {
            due,
            stump,
            laid: plan.laid,
            wood: plan.wood,
        });
    }
    // **What hung under the crown comes down with it**: a bine of hop or the
    // moss under a crown the canopy box did not reach -- a bine hangs five
    // cells down a trunk -- held by a leaf that is air now
    // (`collapse_unsupported`, the run down).
    let cleared: Vec<(i32, i32, i32)> =
        changes.iter().filter(|c| c.block_id == BLOCK_AIR).map(|c| (c.global_x, c.global_y, c.global_z)).collect();
    for (x, y, z) in cleared {
        let below = ctx.world.cached_block(x, y - 1, z);
        if below.is_some_and(|b| primitive_shared::types::support_at(b) == (0, 1, 0)) {
            changes.extend(collapse_unsupported(ctx, x, y, z));
        }
    }

    // Everything that watches cells hears about every one of them, on
    // the same terms a player's edit gets.
    {
        let mut sim = ctx.falling.lock().unwrap_or_else(|e| e.into_inner());
        for change in &changes {
            sim.on_block_changed(change.global_x, change.global_y, change.global_z);
        }
    }
    for change in &changes {
        notify_mechanics(ctx, change.global_x, change.global_y, change.global_z);
    }
    ctx.metrics
        .block_edits
        .fetch_add(changes.len() as u64, Ordering::Relaxed);

    // Timber there was no room to lay, and whatever the crown was worth.
    // On the ground at the stump rather than in the player's pack: a
    // tree that filled your bag from across the clearing would be a tree
    // you never have to walk to.
    let at = (
        stump.0 as f32 + 0.5,
        stump.1 as f32 + 0.5,
        stump.2 as f32 + 0.5,
    );
    // ...and the twigs of a tree of branches, which are sticks already.
    //
    // **Unless the tree was on fire** (`wildfire::burnt`, a twig burnt
    // through under it): what a fire brings down is char and embers, not
    // timber and kindling a hand could carry off. Its spare logs are ash if
    // they had burnt out and nothing if they were still alight, and its
    // twigs were the fire's.
    let burnt_wood = primitive_shared::types::block_kind(plan.wood);
    let fire_took = matches!(
        burnt_wood,
        primitive_shared::types::BLOCK_BURNING_LOG | primitive_shared::types::BLOCK_CHARRED_LOG
    );
    let twigs = if fire_took { 0 } else { plan.twigs };
    let sticks = felling::sticks_from(plan.leaves.saturating_sub(pad_clumps)) + felling::sticks_from_twigs(twigs);
    let spare = if burnt_wood == primitive_shared::types::BLOCK_BURNING_LOG { 0 } else { plan.spare };
    let timber = if fire_took {
        primitive_shared::types::BLOCK_ASH
    } else {
        // Off a standing tree, so green (`wood`, "seasoning").
        primitive_shared::wood::green(plan.wood)
    };
    if spare > 0 || sticks > 0 {
        let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
        if spare > 0 {
            items.spawn(
                timber,
                spare,
                primitive_shared::geometry::wide(at),
                (0.0, 0.0, 0.0),
                None,
                Instant::now(),
            );
        }
        if sticks > 0 {
            items.spawn(
                primitive_shared::types::BLOCK_STICK,
                sticks,
                primitive_shared::geometry::wide(at),
                (0.0, 0.0, 0.0),
                None,
                Instant::now(),
            );
        }
    }
    if !shaken.is_empty() {
        let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
        for (drop, count) in shaken {
            items.spawn(drop, count, primitive_shared::geometry::wide(at), (0.0, 0.0, 0.0), None, Instant::now());
        }
    }
    // **A tree comes down with the hives that were on it**
    // (`felling::Felled::hives`). Their cells were cleared with the rest of
    // the trunk above; this is what they held. Nothing holds a hive up
    // (`blocks`, `propped: false`), so before this a felled oak left its
    // comb hanging five cells up over an empty stump, still filling and
    // still stinging.
    //
    // **What it gives is what a hand in it would have given** -- the honey,
    // or the wax of an empty comb (`types::block_drop`) -- at the stump with
    // the timber, and not the emptied comb back: there is no trunk left to
    // stick it to.
    //
    // **And the bees have the feller.** Without the stings the axe would be
    // the way to take honey for nothing, and the whole price of a hive is
    // the bees (`bees`). No held item is read: an axe is what fells a tree,
    // and a fire lit under it still calms them (`hive_is_smoked`).
    for (cell, hive) in plan.hives {
        if let Some(drop) = primitive_shared::types::block_drop(hive) {
            let count = u32::from(primitive_shared::types::block_drop_count(hive));
            ctx.items.lock().unwrap_or_else(|e| e.into_inner()).spawn(
                drop,
                count,
                primitive_shared::geometry::wide(at),
                (0.0, 0.0, 0.0),
                None,
                Instant::now(),
            );
        }
        if let Some(handle) = feller {
            sting_from_bees(ctx, handle, hive, cell, None);
        }
    }

    let count = changes.len() as u32 + laid_count;
    // Told before the cells it clears, so a client has the falling trunk in
    // hand on the frame the standing one goes.
    if !fall.laid.is_empty() || !fall.falling.is_empty() {
        ctx.registry.broadcast(ServerMessage::TreeFall(Box::new(fall)));
    }
    broadcast_changes(ctx, changes);
    count
}

/// A felled tree on its way down: its logs and where they go, written when
/// the tick comes (`land_trees`).
pub struct TreeComingDown {
    /// The server tick it lands on.
    due: u64,
    stump: (i32, i32, i32),
    laid: Vec<((i32, i32, i32), primitive_shared::types::BlockId)>,
    wood: primitive_shared::types::BlockId,
}

/// **The trees whose fall is over by `tick` land**: their logs written where
/// the picture of the fall ends (`fall::TreeFall::laid_pose`), and whoever is
/// standing there crushed. The ground under them is left as it was, lips and
/// all (see `felling::Felled`).
///
/// **A cell taken while the trunk was in the air keeps what took it** -- a
/// block put down in the lane -- and that log is dropped at the stump as
/// timber, as a log with no room always was: a tree that wrote itself over a
/// wall built in the second it fell would be a way to delete walls. What is
/// there is asked again here rather than trusted from the plan, for the same
/// reason.
///
/// `u64::MAX` lands every tree still falling, which is what the shutdown does
/// before it saves: a world closed in the second a tree was coming down must
/// not lose the tree.
pub(crate) fn land_trees(ctx: &Arc<Context>, tick: u64) {
    let landing: Vec<TreeComingDown> = {
        let mut falls = ctx.tree_falls.lock().unwrap_or_else(|e| e.into_inner());
        if falls.is_empty() {
            return;
        }
        let (due, waiting): (Vec<_>, Vec<_>) = falls.drain(..).partition(|fall| fall.due <= tick);
        *falls = waiting;
        due
    };
    for fall in landing {
        crush_anyone_under(ctx, &fall.laid);
        let mut changes: Vec<BlockChange> = Vec::new();
        let mut spare = 0u32;
        for &((x, y, z), block) in &fall.laid {
            let free = ctx.world.cached_block(x, y, z).is_some_and(|here| {
                matches!(primitive_shared::types::layer_placement(here, block), Some(primitive_shared::types::Placement::Fresh))
            });
            if !free || !ctx.world.set_block(x, y, z, block) {
                spare += 1;
                continue;
            }
            changes.push(BlockChange { global_x: x, global_y: y, global_z: z, block_id: block });
        }
        {
            let mut sim = ctx.falling.lock().unwrap_or_else(|e| e.into_inner());
            for change in &changes {
                sim.on_block_changed(change.global_x, change.global_y, change.global_z);
            }
        }
        for change in &changes {
            notify_mechanics(ctx, change.global_x, change.global_y, change.global_z);
        }
        ctx.metrics.block_edits.fetch_add(changes.len() as u64, Ordering::Relaxed);
        if spare > 0 {
            let at = (fall.stump.0 as f32 + 0.5, fall.stump.1 as f32 + 0.5, fall.stump.2 as f32 + 0.5);
            // ...and a burnt log with no room is the ash it breaks into, as
            // `bring_down` drops a burnt tree's spare: char is not an item.
            let timber = match primitive_shared::types::block_kind(fall.wood) {
                primitive_shared::types::BLOCK_CHARRED_LOG | primitive_shared::types::BLOCK_BURNING_LOG => {
                    primitive_shared::types::BLOCK_ASH
                }
                _ => primitive_shared::wood::green(fall.wood),
            };
            ctx.items.lock().unwrap_or_else(|e| e.into_inner()).spawn(
                timber,
                spare,
                primitive_shared::geometry::wide(at),
                (0.0, 0.0, 0.0),
                None,
                Instant::now(),
            );
        }
        broadcast_changes(ctx, changes);
    }
}

/// Brings down a palm's crown that the cell just emptied at `broken` was
/// holding up -- its heart, or the top piece of trunk under the heart -- and
/// says how many cells came down.
///
/// Beside `fell_tree` and called straight after it by every break path,
/// because it is the other half of the same picture: felling takes a crown
/// down with a trunk cut *below* the top, and this takes it down when the
/// cut is the top itself. See `felling::unheld_palm_crown` for which cells
/// that is and why.
///
/// **What comes down is what a felled crown gives**, not what breaking each
/// frond by hand would: the coconuts shaken loose onto the ground (a player
/// who broke a heart to get at the nuts must not lose them), and a stick
/// per handful of fronds by `felling::sticks_from`. A frond torn by hand is
/// fibre; twenty of them for one swing at the heart would make the heart
/// the way to farm fibre, which is a chore with one right answer.
pub(crate) fn drop_unheld_palm_crown(ctx: &Arc<Context>, broken: (i32, i32, i32)) -> u32 {
    use primitive_shared::types::{block_drop, block_drop_count, picks_by_hand, BLOCK_AIR, BLOCK_STICK};

    let falling = felling::unheld_palm_crown(broken, |x, y, z| ctx.world.cached_block(x, y, z));
    if falling.is_empty() {
        return 0;
    }
    let mut changes: Vec<BlockChange> = Vec::new();
    let mut shaken: Vec<(primitive_shared::types::BlockId, u32)> = Vec::new();
    for (x, y, z) in falling {
        let was = ctx.world.cached_block(x, y, z);
        if !ctx.world.set_block(x, y, z, BLOCK_AIR) {
            continue;
        }
        if let Some((drop, fruit)) = was.filter(|&b| picks_by_hand(b)).and_then(|b| Some((block_drop(b)?, b))) {
            let count = u32::from(block_drop_count(fruit));
            match shaken.iter_mut().find(|(kind, _)| *kind == drop) {
                Some((_, total)) => *total += count,
                None => shaken.push((drop, count)),
            }
        }
        changes.push(BlockChange {
            global_x: x,
            global_y: y,
            global_z: z,
            block_id: BLOCK_AIR,
        });
    }
    {
        let mut sim = ctx.falling.lock().unwrap_or_else(|e| e.into_inner());
        for change in &changes {
            sim.on_block_changed(change.global_x, change.global_y, change.global_z);
        }
    }
    for change in &changes {
        notify_mechanics(ctx, change.global_x, change.global_y, change.global_z);
    }
    ctx.metrics
        .block_edits
        .fetch_add(changes.len() as u64, Ordering::Relaxed);

    // In the emptied cell, which is air now, so the drops fall out of the
    // crown onto the sand under it rather than appearing at somebody's feet.
    let at = (broken.0 as f32 + 0.5, broken.1 as f32 + 0.5, broken.2 as f32 + 0.5);
    let sticks = felling::sticks_from(changes.len() as u32);
    if sticks > 0 || !shaken.is_empty() {
        let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
        if sticks > 0 {
            items.spawn(BLOCK_STICK, sticks, primitive_shared::geometry::wide(at), (0.0, 0.0, 0.0), None, Instant::now());
        }
        for (drop, count) in shaken {
            items.spawn(drop, count, primitive_shared::geometry::wide(at), (0.0, 0.0, 0.0), None, Instant::now());
        }
    }

    let count = changes.len() as u32;
    broadcast_changes(ctx, changes);
    count
}

/// **Brings down a crown that the cell just emptied at `broken` left joined
/// to no wood**, and says how many cells came down. Beside
/// `drop_unheld_palm_crown` and called after it by the break path, for every
/// other crown: see `felling::orphaned_crown` for which leaves those are.
///
/// What comes down is a felled crown's: the fruit shaken loose and a stick a
/// handful of leaves (`felling::sticks_from`), at the cut -- and what hung
/// under each leaf, the moss and the hop, with it (`collapse_unsupported`).
pub(crate) fn drop_orphaned_crown(ctx: &Arc<Context>, broken: (i32, i32, i32)) -> u32 {
    use primitive_shared::types::{block_drop, block_drop_count, picks_by_hand, BLOCK_AIR, BLOCK_STICK};

    let falling = felling::orphaned_crown(broken, |x, y, z| ctx.world.cached_block(x, y, z));
    if falling.is_empty() {
        return 0;
    }
    let mut changes: Vec<BlockChange> = Vec::new();
    let mut shaken: Vec<(primitive_shared::types::BlockId, u32)> = Vec::new();
    for &(x, y, z) in &falling {
        let was = ctx.world.cached_block(x, y, z);
        if !ctx.world.set_block(x, y, z, BLOCK_AIR) {
            continue;
        }
        if let Some((drop, fruit)) = was.filter(|&b| picks_by_hand(b)).and_then(|b| Some((block_drop(b)?, b))) {
            let count = u32::from(block_drop_count(fruit));
            match shaken.iter_mut().find(|(kind, _)| *kind == drop) {
                Some((_, total)) => *total += count,
                None => shaken.push((drop, count)),
            }
        }
        changes.push(BlockChange { global_x: x, global_y: y, global_z: z, block_id: BLOCK_AIR });
    }
    let mut hanging = Vec::new();
    for &(x, y, z) in &falling {
        hanging.extend(collapse_unsupported(ctx, x, y, z));
    }
    changes.extend(hanging);
    {
        let mut sim = ctx.falling.lock().unwrap_or_else(|e| e.into_inner());
        for change in &changes {
            sim.on_block_changed(change.global_x, change.global_y, change.global_z);
        }
    }
    for change in &changes {
        notify_mechanics(ctx, change.global_x, change.global_y, change.global_z);
    }
    ctx.metrics.block_edits.fetch_add(changes.len() as u64, Ordering::Relaxed);
    let at = (broken.0 as f32 + 0.5, broken.1 as f32 + 0.5, broken.2 as f32 + 0.5);
    let sticks = felling::sticks_from(falling.len() as u32);
    if sticks > 0 || !shaken.is_empty() {
        let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
        if sticks > 0 {
            items.spawn(BLOCK_STICK, sticks, primitive_shared::geometry::wide(at), (0.0, 0.0, 0.0), None, Instant::now());
        }
        for (drop, count) in shaken {
            items.spawn(drop, count, primitive_shared::geometry::wide(at), (0.0, 0.0, 0.0), None, Instant::now());
        }
    }
    let count = changes.len() as u32;
    broadcast_changes(ctx, changes);
    count
}

/// Forgets how far along a rack was, because the block is gone.
///
/// **The skins are not this function's business any more.** They are in
/// the container store, so breaking a rack spills them exactly the way
/// breaking a chest spills a chest -- see `spill_chest`, which the break
/// path calls first. What is left is the float, and a float against a
/// cell that is now air is a number that would be handed to whatever
/// gets built there next.
pub(crate) fn forget_rack(ctx: &Arc<Context>, at: drying::RackPos) {
    let mut racks = ctx.drying.lock().unwrap_or_else(|e| e.into_inner());
    racks.forget(at);
}

/// Fills a ruin's chest the first time anybody touches it, and never again.
///
/// The generator puts the chest in the terrain, and what is in it is a
/// pure function of the seed and the cell (`worldgen::ruin_chest_loot`);
/// this is where the two meet. **The seal is a world edit**: the chest's
/// own block written back over itself, so from this moment the cell is
/// one somebody has touched and the question is never asked of it again.
/// A chest emptied by a player is therefore empty for good, and a chest a
/// player built never had a seal to break. See the note in
/// `worldgen::ruins` for the two stores this was not put in, and why.
///
/// Called from every door into a chest -- opening it, breaking it (from
/// the connection *before* the cell is overwritten, because afterwards
/// the cell is edited and the chest would spill nothing), and a mod
/// looking inside -- and cheap on all of them: a cell anybody has built
/// or opened stops at the edit lookup, and a chest nowhere near a ruin at
/// one hash and a subtraction.
///
/// Under the chest lock the whole way, so two players opening the same
/// ruin in the same tick cannot both find it sealed and stock it twice.
/// The two files are saved separately, and a crash between them is the
/// one hole: the edit without the contents is a ruin chest found empty,
/// and the contents without the edit are a chest stocked once more --
/// both of them a handful of flint.
pub(crate) fn unseal_ruin_chest(ctx: &Arc<Context>, at: containers::ChestPos) {
    let Some(block) = ctx.world.cached_block(at.0, at.1, at.2) else {
        return;
    };
    if primitive_shared::types::block_kind(block) != primitive_shared::types::BLOCK_CHEST {
        return;
    }
    let mut chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
    if chests.holds_anything(at) || ctx.world.is_edited(at.0, at.1, at.2) {
        return;
    }
    let Some(loot) = primitive_shared::worldgen::ruin_chest_loot(ctx.world.generator(), at) else {
        return;
    };
    // The same chest written over itself, which is what marks it opened --
    // and only over the chest that was read (`World::replace_block`), so a
    // break that landed in between is not answered with loot in a store
    // that no chest stands over.
    if !ctx.world.replace_block(at.0, at.1, at.2, block, block) {
        return;
    }
    chests.edit(at, |inventory| *inventory = loot);
}

/// How far the news of a kiln or a pile carries, in blocks.
///
/// Across a camp, not across a server: a kiln going out is news for the
/// person who built it and whoever stands beside it, and a line in every
/// chat about somebody else's pots would be the line nobody reads.
const PIT_NEWS_REACH: f32 = 48.0;

/// One tick of the pit kilns and log piles: burns them, and sends what
/// changed to whoever can see it and what happened to whoever is near.
/// How far a line about wood catching fire carries, in blocks: the pits'
/// reach, for the pits' reason -- the people who can see the smoke.
const WILDFIRE_NEWS_REACH: f32 = 24.0;

/// One tick of `logic::wildfire`: the hearths the fire map has alight and
/// where everybody is go in; block changes, news and smoke come out.
///
/// The fire map's lock is taken and let go before the wildfire's, and the
/// wildfire's is let go before anything is announced -- `notify_mechanics`
/// takes both. Two locks held at once anywhere else in this file are held
/// in that order or not at all.
pub(crate) fn step_wildfire(ctx: &Arc<Context>, players: &[(PlayerId, (f32, f32, f32))], dt: f32) {
    let (hearths, smouldering, flames) = {
        let fires = ctx.fires.lock().unwrap_or_else(|e| e.into_inner());
        let smouldering = fires.smouldering_cells();
        // **How big each open fire's flame is** (`campfire::flame_for`),
        // from the two numbers only this map has: what is left to burn and
        // how hot it is.
        let hearths = fires.burning_cells();
        let flames: Vec<primitive_shared::campfire::Flame> = hearths
            .iter()
            .map(|&at| {
                primitive_shared::campfire::flame_for(
                    fires.fuel_left(at).unwrap_or(0.0),
                    fires.degrees(at),
                    smouldering.contains(&at),
                )
            })
            .collect();
        (hearths, smouldering, flames)
    };
    // **The fuel, passed through to the smoke** (`wildfire::SMOULDER_SMOKE`),
    // and onto the open hearths' blocks for the plume and the flame every
    // client draws (`campfire::Flame`): written only where the block
    // disagrees with the fire, so a fire burning one fuel all evening is a
    // handful of edits -- caught, stacked, running low -- not one a tick.
    for (&at, &flame) in hearths.iter().zip(&flames) {
        let Some(block) = ctx.world.cached_block(at.0, at.1, at.2) else {
            continue;
        };
        let wanted = primitive_shared::campfire::with_flame(block, flame);
        if wanted != block && ctx.world.set_block(at.0, at.1, at.2, wanted) {
            ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
            broadcast_block(ctx, at, wanted);
        }
    }
    let feet: Vec<(f32, f32, f32)> = players.iter().map(|&(_, at)| at).collect();
    let weather = ctx.sky.lock().unwrap_or_else(|e| e.into_inner()).weather();
    // The rafts' wind, off the same clock: see `raft::wind` on why it is a
    // function of the hour rather than a thing the server rolls.
    let wind = primitive_shared::raft::wind(ctx.clock.world_days(), weather).vector();
    let stepped = {
        let mut wildfire = ctx.wildfire.lock().unwrap_or_else(|e| e.into_inner());
        wildfire.set_weather(weather, wind);
        // ...and the day of the year, which is how dry the country is
        // (`wildfire::seasoning`). The same clock the animals grow by.
        wildfire.set_calendar(ctx.clock.world_days());
        wildfire.set_smouldering(smouldering);
        wildfire.step(&*ctx.world, &hearths, &feet, dt, simulation::DEFAULT_TICK_BUDGET)
    };
    // **What lay on a cell that burnt away comes off it** (`collapse_unsupported`,
    // as for a player's edit and an upheaval's). The fire was the one edit
    // that did not ask: a bush or a twig with ash, snow or litter on it
    // burnt to nothing, and the cover stayed where it was -- the "floating
    // patches of ash" a player on itch found in 1.5.1.
    let mut changes = stepped.changes;
    let mut fallen = Vec::new();
    for change in &changes {
        ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
        notify_mechanics(ctx, change.global_x, change.global_y, change.global_z);
        fallen.extend(collapse_unsupported(ctx, change.global_x, change.global_y, change.global_z));
    }
    changes.extend(fallen);
    if !changes.is_empty() {
        broadcast_changes(ctx, changes);
    }
    // **What a burnt twig held comes down** -- the limbs past it, by the
    // felling's own rule that a piece of a tree with nothing under it falls
    // (`felling::fell`), and then the leaves the fall left with no wood
    // (`wildfire::drop_unsupported_leaves`). After the wildfire's lock is
    // let go, for the reason at the top: the felling tells the mechanics.
    // A burning limb that falls lands alight (`felling` lays the wood it
    // was), and the wildfire adopts it where it lies.
    for &at in &stepped.burnt_through {
        if fell_tree(ctx, at, None) > 0 {
            let fallen = crate::logic::wildfire::drop_unsupported_leaves(&*ctx.world, at);
            for change in &fallen {
                ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
                notify_mechanics(ctx, change.global_x, change.global_y, change.global_z);
            }
            if !fallen.is_empty() {
                broadcast_changes(ctx, fallen);
            }
        }
    }
    // ...and **a tree whose fire is out snaps or goes over** (`snag`,
    // `felling::burnt_tree`), after the twigs: what a twig held is down by
    // then, and the tree that is left is the one that is asked about.
    settle_burnt_trees(ctx, &stepped.wood_out);
    if stepped.news.is_empty() {
        return;
    }
    for handle in ctx.registry.handles() {
        let feet = handle.state.lock().unwrap_or_else(|e| e.into_inner()).position;
        for &(at, text) in &stepped.news {
            let (dx, dy, dz) = (
                at.0 as f32 + 0.5 - feet.0 as f32,
                at.1 as f32 + 0.5 - feet.1 as f32,
                at.2 as f32 + 0.5 - feet.2 as f32,
            );
            if dx * dx + dy * dy + dz * dz <= WILDFIRE_NEWS_REACH * WILDFIRE_NEWS_REACH {
                handle.send(ServerMessage::Chat {
                    from: None,
                    username: "server".to_string(),
                    text: text.to_string(),
                });
            }
        }
    }
}

/// **The burnt trees round `wood_out` whose fire is out, settled**: each
/// snapped to a snag with bare branches, or gone over off its stump, by the
/// fate its foot gives it (`primitive_shared::snag`) -- what a wood looks like
/// after a fire, rather than a field of black poles.
///
/// The cells written in place go out as any edit does; the fall is
/// `bring_down`, a felled tree's. **The players' cells are kept clear** of
/// where it comes to rest (`felling::burnt_tree`): a tree nobody cut that
/// came down on somebody walking through the ash would be the world choosing
/// whom to kill. One who walks into the lane while it falls is crushed as
/// under any felled tree.
fn settle_burnt_trees(ctx: &Arc<Context>, wood_out: &[(i32, i32, i32)]) {
    use primitive_shared::geometry::{PLAYER_HALF_WIDTH, PLAYER_HEIGHT};
    use primitive_shared::types::BLOCK_AIR;
    if wood_out.is_empty() {
        return;
    }
    // Every cell a body stands in, and a cell round it: a player takes a
    // step in the second a tree is in the air.
    let mut bodies: std::collections::HashSet<(i32, i32, i32)> = std::collections::HashSet::new();
    for handle in ctx.registry.handles() {
        let (px, py, pz) = handle.state.lock().unwrap_or_else(|e| e.into_inner()).position;
        if !px.is_finite() || !py.is_finite() || !pz.is_finite() {
            continue;
        }
        let reach = f64::from(PLAYER_HALF_WIDTH) + 1.0;
        let (x0, x1) = ((px - reach).floor() as i32, (px + reach).floor() as i32);
        let (z0, z1) = ((pz - reach).floor() as i32, (pz + reach).floor() as i32);
        let (y0, y1) = (py.floor() as i32, (py + f64::from(PLAYER_HEIGHT)).floor() as i32 + 1);
        for x in x0..=x1 {
            for y in y0..=y1 {
                for z in z0..=z1 {
                    bodies.insert((x, y, z));
                }
            }
        }
    }
    let mut asked: std::collections::HashSet<(i32, i32, i32)> = std::collections::HashSet::new();
    for &at in wood_out {
        // The cell itself, or -- a twig burnt to air -- the wood beside it.
        let around = std::iter::once(at).chain(
            [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)]
                .into_iter()
                .map(move |(dx, dy, dz)| (at.0 + dx, at.1 + dy, at.2 + dz)),
        );
        for cell in around {
            if !asked.insert(cell) {
                continue;
            }
            let look = |x, y, z| ctx.world.cached_block(x, y, z);
            let Some(burnt) = felling::burnt_tree(cell, look, |c| bodies.contains(&c)) else {
                continue;
            };
            if !ctx.wildfire.lock().unwrap_or_else(|e| e.into_inner()).settle(burnt.foot) {
                continue;
            }
            let mut changes: Vec<BlockChange> = Vec::new();
            for &((x, y, z), block) in &burnt.dressed {
                if ctx.world.set_block(x, y, z, block) {
                    changes.push(BlockChange { global_x: x, global_y: y, global_z: z, block_id: block });
                }
            }
            {
                let mut sim = ctx.falling.lock().unwrap_or_else(|e| e.into_inner());
                for change in &changes {
                    sim.on_block_changed(change.global_x, change.global_y, change.global_z);
                }
            }
            for change in &changes {
                notify_mechanics(ctx, change.global_x, change.global_y, change.global_z);
            }
            ctx.metrics.block_edits.fetch_add(changes.len() as u64, Ordering::Relaxed);
            if !changes.is_empty() {
                broadcast_changes(ctx, changes);
            }
            let Some((stump, plan)) = burnt.fall else {
                continue;
            };
            // Where leaves the fire never reached may still hang off what
            // came down: round the middle of it, as far as it reached.
            let (low, high) = plan.cleared.iter().fold(
                ((i32::MAX, i32::MAX, i32::MAX), (i32::MIN, i32::MIN, i32::MIN)),
                |(lo, hi), &c| ((lo.0.min(c.0), lo.1.min(c.1), lo.2.min(c.2)), (hi.0.max(c.0), hi.1.max(c.1), hi.2.max(c.2))),
            );
            if bring_down(ctx, stump, plan, None) == 0 {
                continue;
            }
            let middle = ((low.0 + high.0) / 2, (low.1 + high.1) / 2, (low.2 + high.2) / 2);
            let reach = ((high.0 - low.0).max(high.1 - low.1).max(high.2 - low.2) / 2
                + primitive_shared::wildfire::LEAF_HOLD_REACH)
                .min(primitive_shared::worldgen::BRANCH_REACH + primitive_shared::wildfire::LEAF_HOLD_REACH);
            let fallen = primitive_shared::wildfire::unsupported_leaves(look, middle, reach);
            let mut leaves: Vec<BlockChange> = Vec::new();
            for (x, y, z) in fallen {
                if ctx.world.set_block(x, y, z, BLOCK_AIR) {
                    leaves.push(BlockChange { global_x: x, global_y: y, global_z: z, block_id: BLOCK_AIR });
                }
            }
            for change in &leaves {
                ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
                notify_mechanics(ctx, change.global_x, change.global_y, change.global_z);
            }
            if !leaves.is_empty() {
                broadcast_changes(ctx, leaves);
            }
        }
    }
}

/// One tick of `logic::lightning`: a bolt, when the storm has one due.
///
/// **Once a minute at the most, and nothing at all when the sky is not a
/// storm** -- the first line of `Storm::step` is the weather. What it
/// costs when a bolt *is* due is a few hundred block reads (see
/// `Storm::draw`) and one message to everybody in earshot.
///
/// The storm's lock is taken twice, briefly, and never while a player's
/// is held: the metal a player is carrying is read between the two. Held
/// across, it would be the one place in this file where the storm and a
/// player state are locked together, and the rule here is that two locks
/// are held in one order or not at all.
pub(crate) fn step_lightning(ctx: &Arc<Context>, players: &[(PlayerId, (f32, f32, f32))], dt: f32) {
    let weather = ctx.sky.lock().unwrap_or_else(|e| e.into_inner()).weather();
    let due = {
        let mut storm = ctx.storm.lock().unwrap_or_else(|e| e.into_inner());
        storm.step(weather, dt)
    };
    if !due || players.is_empty() {
        return;
    }
    // **What each player is holding**, which is the one thing about them
    // the sky cares about: an iron axe in the open is worth six blocks of
    // height (`lightning::METAL`). Read before the storm's lock is taken
    // again, and only on the tick a bolt is due -- a lock per player once
    // a minute.
    let metal: Vec<bool> = players
        .iter()
        .map(|&(id, _)| {
            let Some(handle) = ctx.registry.get(id) else {
                return false;
            };
            let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            let held = state.inventory.block_in(state.selected_slot);
            matches!(
                primitive_shared::types::tool_tier(held),
                primitive_shared::blocks::Tier::Copper
                    | primitive_shared::blocks::Tier::Bronze
                    | primitive_shared::blocks::Tier::Iron
            )
        })
        .collect();
    let at = {
        let mut storm = ctx.storm.lock().unwrap_or_else(|e| e.into_inner());
        // One bolt near one player, chosen at random: a storm that threw
        // one at everybody at once would be a storm whose danger scaled
        // with how many people were logged in.
        let who = storm.pick(players.len());
        storm.draw(&*ctx.world, players[who].1, metal[who])
    };
    let Some(at) = at else {
        return;
    };
    strike(ctx, at);
}

/// What a bolt does where it lands: fire, or a burnt patch of turf; a
/// blow to anybody standing in it; and the flash and the crack, which is
/// the one thing with no block behind it.
fn strike(ctx: &Arc<Context>, at: (i32, i32, i32)) {
    use primitive_shared::lightning as rules;
    // **It lights what it hits, and the trunk under it.** The first fuel
    // from the top -- a crown, a tuft, a roof -- takes the flame where the
    // bolt landed, and a trunk or a board within `CROWN_DEPTH` under that
    // takes one too, because a bolt runs down a tree and splits it.
    //
    // It used to light the trunk *only*, skipping everything that flashed
    // to air, and that was most of a wood: a bolt into the edge of a crown,
    // into a crown deeper than five, or into a meadow found no trunk and lit
    // nothing at all -- twelve bolts into a dry forest and not a flame.
    // Leaves and grass burn as blocks now (`wildfire::CROWN_BURN_SECONDS`),
    // so the crown it hits is a fire in its own right.
    let mut lit = false;
    for y in ((at.1 - CROWN_DEPTH).max(0)..=at.1).rev() {
        let Some(block) = ctx.world.cached_block(at.0, y, at.2) else {
            continue;
        };
        let Some(alight) = primitive_shared::wildfire::alight(block) else {
            continue;
        };
        let timber = primitive_shared::wildfire::fuel(block).is_some_and(primitive_shared::wildfire::Fuel::is_timber);
        if (!lit || timber) && ctx.world.set_block(at.0, y, at.2, alight) {
            ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
            // Through the same door every edit goes through, which is
            // what hands the new fire to the wildfire's own clock: it
            // adopts a burning block it has no clock for with a whole
            // burn (`Wildfire::on_block_changed`).
            notify_mechanics(ctx, at.0, y, at.2);
            broadcast_block(ctx, (at.0, y, at.2), alight);
            lit = true;
        }
        if timber {
            break;
        }
    }
    // Nothing burned: the ground is scorched instead, and a burnt patch
    // in a meadow is how a player finds out where the bolt went.
    if !lit {
        if let Some(block) = ctx.world.cached_block(at.0, at.1, at.2) {
            if let Some(bare) = rules::scorched(block) {
                if ctx.world.set_block(at.0, at.1, at.2, bare) {
                    ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
                    notify_mechanics(ctx, at.0, at.1, at.2);
                    broadcast_block(ctx, at, bare);
                }
            }
            if !rules::is_left_alone(block) {
                let above = (at.0, at.1 + 1, at.2);
                // **On turf it lights the meadow's blades** rather than
                // laying ash (`wildfire::Fuel::Turf`): the grass a player
                // sees in a meadow is the turf's, and a bolt into a dry one
                // has to be able to start the fire everybody expects of it.
                // In a wet season the one cell burns out to the same ash.
                let left = if primitive_shared::ground::is_turf(block) {
                    primitive_shared::types::BLOCK_BURNING_GRASS
                } else {
                    rules::ASH
                };
                if ctx
                    .world
                    .cached_block(above.0, above.1, above.2)
                    .is_some_and(rules::may_leave_ash)
                    && ctx.world.set_block(above.0, above.1, above.2, left)
                {
                    ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
                    notify_mechanics(ctx, above.0, above.1, above.2);
                    broadcast_block(ctx, above, left);
                }
            }
        }
    }
    // **Whoever was standing in it.** Through `strike_player`, like every
    // other blow, so the armour, the mods' veto and the death screen all
    // behave as they do for a boar. Metal armour making it worse was
    // rejected: the decision the mechanic asks for is already carried by
    // what a player *holds* (`lightning::METAL`), and a cuirass that
    // attracted bolts would make the best armour in the game a thing you
    // take off when it rains.
    let centre = (at.0 as f64 + 0.5, at.1 as f64 + 0.5, at.2 as f64 + 0.5);
    for handle in ctx.registry.handles() {
        let feet = handle.state.lock().unwrap_or_else(|e| e.into_inner()).position;
        let (dx, dy, dz) = (feet.0 - centre.0, feet.1 - centre.1, feet.2 - centre.2);
        let damage = rules::hurt(((dx * dx + dy * dy + dz * dz).sqrt()) as f32);
        if damage <= 0.0 {
            continue;
        }
        let outcome = strike_player(
            ctx,
            &handle,
            damage,
            "was struck by lightning",
            primitive_shared::injury::Blow::Blunt,
        );
        report_vitals(ctx, &handle, outcome);
    }
    // ...and the light and the noise, to everybody who could see or hear
    // it. The client works the delay out from the distance itself: see
    // `ServerMessage::Lightning`.
    for handle in ctx.registry.handles() {
        let feet = handle.state.lock().unwrap_or_else(|e| e.into_inner()).position;
        let (dx, dz) = (feet.0 - centre.0, feet.2 - centre.2);
        if dx * dx + dz * dz > (rules::HEARD_WITHIN as f64).powi(2) {
            continue;
        }
        handle.send(ServerMessage::Lightning { at: centre });
    }
    if ctx.options.logging {
        say!(ctx.admin.log, "[lightning] {} {} {}", at.0, at.1, at.2);
    }
}

/// How far under the cell it struck a bolt looks for something that will
/// hold a flame. A crown is four or five blocks deep; the trunk is under
/// it. See `strike`.
const CROWN_DEPTH: i32 = 5;

/// The air at a cell of water, in degrees: what stands in for how cold the
/// water is when fishing asks (`fishing::cold_factor`). The climate's number,
/// so a lake in a snowfield is slow to fish for the reason a player standing
/// at it is cold.
fn water_c_at(ctx: &Arc<Context>, at: (i32, i32, i32), weather: primitive_shared::weather::Weather) -> f32 {
    let fires = ctx.fires.lock().unwrap_or_else(|e| e.into_inner());
    climate::Ambient::of(
        &ctx.world,
        &fires,
        (at.0 as f32 + 0.5, at.1 as f32, at.2 as f32 + 0.5),
        ctx.clock.world_days(),
        weather,
    )
    .temperature_c
}

/// **A rod thrown.** See `logic::fishing` and `primitive_shared::fishing`
/// for the rules; this is the throw, the rolls and the refusals.
///
/// `power` is how long the player held the rod back, as
/// `fishing::cast_power` scores it. Where the float lands is worked out here
/// from the player's own transform and the same arc the client drew
/// (`fishing::cast_target`) -- **the client does not say where its float
/// went**, so a cast cannot be aimed anywhere the server did not already
/// believe the player was looking.
///
/// **The refusals are sent, and a client that did its sums shows its own
/// first.** The client walks the same arc through its own chunks and says
/// "too small" in the player's language without sending anything
/// (`cast_refusal` in the client); these English lines are for the cast it
/// could not judge -- a chunk it has not got, or a float that landed
/// somewhere its own arc did not.
fn cast_line(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, power: f32) {
    use primitive_shared::fishing;
    let (eye, look, slot, bait, rod_left) = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let slot = state.selected_slot;
        // The rod has to be in hand. A `CastLine` from a player holding a
        // stone is a client that has drifted or one that is lying, and
        // either way it is not a cast.
        if state.inventory.block_in(slot).map(primitive_shared::types::block_kind)
            != Some(primitive_shared::types::BLOCK_FISHING_ROD)
        {
            drop(state);
            send_line(handle, None);
            return;
        }
        let eye = (
            state.position.0 as f32,
            state.position.1 as f32 + primitive_shared::geometry::EYE_HEIGHT,
            state.position.2 as f32,
        );
        // The client camera's own basis, as `throw_from_slot` uses.
        let look = (
            state.yaw.cos() * state.pitch.cos(),
            state.pitch.sin(),
            state.yaw.sin() * state.pitch.cos(),
        );
        // How much of the rod is left, for where its line parts
        // (`fishing::line_limit`). Read at the cast: a rod does not wear
        // while it waits.
        let rod_left = state.inventory.slots().get(slot).copied().flatten().map_or(1.0, |stack| stack.condition());
        (eye, look, slot, bait_for(&state.inventory, slot), rod_left)
    };
    // **Every way out of here sends the float back as gone.** The client
    // drew a float the moment it threw, from its own copy of the arc; if
    // this side does not agree there is a cast, the picture has to be taken
    // away, or the player is left watching a float over a line nobody is
    // holding.
    let refuse = |why: Option<primitive_shared::notice::Notice>| {
        if let Some(what) = why {
            handle.send(ServerMessage::Notice { what });
        }
        send_line(handle, None);
    };
    let Some(at) = fishing::cast_target(eye, look, power, |x, y, z| ctx.world.cached_block(x, y, z)) else {
        refuse(Some(primitive_shared::notice::Notice::CastShort));
        return;
    };
    let Some(block) = ctx.world.cached_block(at.0, at.1, at.2) else {
        refuse(None);
        return;
    };
    let Some(spot) = fishing::survey(|x, y, z| ctx.world.cached_block(x, y, z), at) else {
        refuse(None);
        return;
    };
    let kind = water_kind(ctx, at, block);
    let habitat = habitat_at(ctx, at, kind);
    let moment = fishing_moment(ctx, at);
    // The fish the server has swimming near the float: what a player saw
    // rise there, and what makes casting at the rise worth it
    // (`fishing::shoal_factor`). Counted before the fishing lock is taken,
    // for the lock order `step_fishing` keeps.
    let fish_near = swimmers_near(ctx, (at.0 as f32 + 0.5, at.1 as f32 + 0.5, at.2 as f32 + 0.5), fishing::SHOAL_REACH).len();
    let now = Instant::now();
    let mut fishing_state = ctx.fishing.lock().unwrap_or_else(|e| e.into_inner());
    let taken = fishing_state.pressure_at(at, now);
    let Some(mean) = fishing::rod_wait_seconds(spot, kind, moment, taken, fish_near, bait.map(|(_, bait)| bait)) else {
        let why = if spot.holds_fish() {
            primitive_shared::notice::Notice::TooShallowToFish
        } else {
            primitive_shared::notice::Notice::NoFishHere
        };
        drop(fishing_state);
        refuse(Some(why));
        return;
    };
    let bite_in = fishing_state.roll_wait(mean);
    let liveliness = liveliness_of(mean);
    fishing_state.cast(
        handle.id,
        crate::logic::fishing::Cast {
            float: at,
            slot,
            bite_in,
            mean,
            bait,
            hooked: None,
            habitat,
            taken,
            rod_left,
            phase: crate::logic::fishing::Phase::Settling(fishing::SETTLE_SECONDS),
            reeling: false,
            liveliness,
            joined_at: handle.joined_at,
        },
    );
    let cast = fishing_state.cast_of(handle.id);
    drop(fishing_state);
    // **The throw, for everybody watching**: the rod they saw drawn back
    // (`Gesture::digging`, while the client wound up) whips forward. Only a
    // cast that went in: a refused one never reached the water, and the
    // thrower was told why in words.
    handle
        .state
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .gesture
        .made(primitive_shared::protocol::Action::Cast);
    if let Some(cast) = cast {
        send_line(handle, Some(&cast));
    }
}

/// **What the water at `at` is, to a fish** (`fishing::Habitat`): its kind,
/// and the cold and the silt its colour is drawn from
/// (`worldgen::water_climate_of`) -- read off the column the float is in, at
/// the surface of the water there, so the fish follow the colour the player
/// is looking at.
fn habitat_at(
    ctx: &Arc<Context>,
    at: (i32, i32, i32),
    kind: primitive_shared::body::Water,
) -> primitive_shared::fishing::Habitat {
    // The surface of the column: the survey counted the depth down from it.
    let mut top = at.1;
    while top - at.1 < 32
        && ctx.world.cached_block(at.0, top + 1, at.2).is_some_and(primitive_shared::types::is_liquid)
    {
        top += 1;
    }
    let (chill, silt) = ctx.world.water_climate(at.0, at.2, top);
    primitive_shared::fishing::Habitat { kind, chill, silt }
}

/// **The hour and the sky at `at`, as a fish feels them**
/// (`fishing::Moment`): the clock, the weather and the weather that is
/// coming, the air at the water and the season.
///
/// One function for the rod and the rising fish, so the two can never read
/// the sky differently -- which is the whole promise of a rise.
fn fishing_moment(ctx: &Arc<Context>, at: (i32, i32, i32)) -> primitive_shared::fishing::Moment {
    let (weather, coming) = {
        let sky = ctx.sky.lock().unwrap_or_else(|e| e.into_inner());
        (sky.weather(), sky.coming())
    };
    primitive_shared::fishing::Moment {
        time_of_day: ctx.clock.time_of_day(),
        weather,
        coming,
        water_c: water_c_at(ctx, at, weather),
        season: primitive_shared::season::Season::at(ctx.clock.world_days()),
    }
}

/// Every swimmer within `reach` of `at`, as the server has them.
fn swimmers_near(
    ctx: &Arc<Context>,
    at: (f32, f32, f32),
    reach: f32,
) -> Vec<(primitive_shared::animals::Species, (f32, f32, f32))> {
    let animals = ctx.animals.lock().unwrap_or_else(|e| e.into_inner());
    primitive_shared::animals::Species::ALL
        .iter()
        .filter(|species| species.swims())
        .flat_map(|&species| animals.positions_of(species).into_iter().map(move |p| (species, p)))
        .filter(|&(_, p)| {
            let (dx, dy, dz) = (p.0 - at.0, p.1 - at.1, p.2 - at.2);
            dx * dx + dy * dy + dz * dz <= reach * reach
        })
        .collect()
}

/// **How good this water looks, as a byte**, for the float to twitch by.
///
/// The client has no numbers on the screen and is not given one: what it
/// gets is how often to make the float shiver, and a player reads "this is
/// a good spot" off a busy float exactly the way they read it off a real
/// one. Half a minute for a bite is a lively spot (255); three minutes is a
/// dead one (0).
fn liveliness_of(mean_seconds: f32) -> u8 {
    let good = (180.0 - mean_seconds) / 150.0;
    (good.clamp(0.0, 1.0) * 255.0) as u8
}

/// **Which bait goes on the hook**, and the slot it will be spent from.
///
/// The bait nearest the rod in the hotbar, counting outwards from the rod's
/// own slot. **A rule rather than a screen**: putting the worms beside the
/// rod and the meat at the far end is how a player says "fish for what the
/// worms catch", and it is done by dragging one stack, in the pack they
/// already have open, with nothing new drawn anywhere. The alternatives
/// weighed were a bait slot on the inventory screen (a screen, for one
/// item), the best bait for the water (which takes the decision away, and
/// the decision is the feature) and asking every cast (a dialogue in the
/// middle of a throw).
fn bait_for(
    inventory: &primitive_shared::inventory::Inventory,
    rod_slot: usize,
) -> Option<(usize, primitive_shared::fishing::Bait)> {
    let hotbar = primitive_shared::inventory::HOTBAR_SLOTS;
    let mut order: Vec<usize> = (0..hotbar).collect();
    order.sort_by_key(|&slot| slot.abs_diff(rod_slot));
    order.into_iter().find_map(|slot| {
        let block = inventory.block_in(slot)?;
        Some((slot, primitive_shared::fishing::Bait::of_block(block)?))
    })
}

/// What the line is doing, to the hand holding it.
fn send_line(handle: &Arc<players::PlayerHandle>, cast: Option<&crate::logic::fishing::Cast>) {
    let (float, phase, strain, liveliness, run) = match cast {
        Some(cast) => {
            // The strain as a share of what parts *this* line, so a worn
            // rod's gauge fills sooner (`fishing::Fight::tension`).
            let (strain, run) = match cast.phase {
                crate::logic::fishing::Phase::Fighting(fight) => {
                    ((fight.tension() * 255.0) as u8, (fight.running() * 255.0) as u8)
                }
                _ => (0, 0),
            };
            (Some(cast.float), cast.phase.code(), strain, cast.liveliness, run)
        }
        None => (None, 0, 0, 0, 0),
    };
    handle.send(ServerMessage::Line {
        float,
        phase,
        strain,
        liveliness,
        run,
    });
}

/// The fish out of a trap and into the pack, and the trap left set.
///
/// Whatever does not fit falls at the player's feet, as the resin off a
/// trunk does: the trap is emptied either way, because a trap that stayed
/// full for want of room in a pack would stop fishing for a reason the
/// player standing at it cannot see.
fn empty_trap(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    at: (i32, i32, i32),
    block: primitive_shared::types::BlockId,
) {
    use primitive_shared::types::{trap_catch, BLOCK_FISH_TRAP};
    let caught = trap_catch(block);
    if caught == 0 {
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::TrapEmpty });
        return;
    }
    // Over the full trap that was read, or two hands empty it twice.
    if !ctx.world.replace_block(at.0, at.1, at.2, block, BLOCK_FISH_TRAP) {
        return;
    }
    ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
    notify_mechanics(ctx, at.0, at.1, at.2);
    broadcast_block(ctx, at, BLOCK_FISH_TRAP);
    land_fish(ctx, handle, u32::from(caught));
}

/// Takes away every pit cover somebody heavy is standing on, if there is a
/// hole under it (`pitfall::gives_way`), and says so to everybody.
///
/// **The cell the feet are in, read a hair below them**: a cover is an
/// eighth of a block deep, so a deer standing on one has its feet an eighth
/// above the cell's floor, inside the cover's cell. Only that cell -- a body
/// is not asked about the four it overlaps, because a trap that caught
/// whatever brushed its edge would be a trap nobody could walk round.
pub(crate) fn collapse_pit_covers(ctx: &Arc<Context>, feet: impl Iterator<Item = (f32, f32, f32)>) {
    let mut written = Vec::new();
    for at in feet {
        let (x, y, z) = (at.0.floor() as i32, (at.1 - 0.05).floor() as i32, at.2.floor() as i32);
        let (Some(cover), Some(below)) = (ctx.world.cached_block(x, y, z), ctx.world.cached_block(x, y - 1, z)) else {
            continue;
        };
        if !primitive_shared::pitfall::gives_way(cover, below) {
            continue;
        }
        if !ctx.world.set_block(x, y, z, primitive_shared::types::BLOCK_AIR) {
            continue;
        }
        ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
        notify_mechanics(ctx, x, y, z);
        written.push(primitive_shared::protocol::BlockChange { global_x: x, global_y: y, global_z: z, block_id: primitive_shared::types::BLOCK_AIR });
    }
    if !written.is_empty() {
        broadcast_changes(ctx, written);
    }
}

/// A hand at a snare: the hare laid on the ground where it hung and the
/// snare into the pack, or a robbed snare set again (`snare`).
///
/// **The hare is a carcass in the snare's own cell**, the one a speared hare
/// would have left, and butchered there with a knife: the snare took the
/// chase out of the hunt, not the knife. The snare goes into the pack rather
/// than staying set, because the place it caught in is the place a player
/// may now want to move it from -- and setting it again is one placement.
pub(crate) fn tend_snare(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    at: (i32, i32, i32),
    block: primitive_shared::types::BlockId,
) {
    use primitive_shared::types::{block_kind, BLOCK_SNARE, BLOCK_SNARE_CAUGHT, BLOCK_SNARE_SPRUNG};
    let now = match block_kind(block) {
        BLOCK_SNARE_CAUGHT => primitive_shared::animals::carcass_at_stage(primitive_shared::animals::Species::Hare, 0),
        BLOCK_SNARE_SPRUNG => BLOCK_SNARE,
        _ => {
            handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::SnareEmpty });
            return;
        }
    };
    // Over the snare that was read, or two hands take one snare twice.
    if !ctx.world.replace_block(at.0, at.1, at.2, block, now) {
        return;
    }
    ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
    notify_mechanics(ctx, at.0, at.1, at.2);
    broadcast_block(ctx, at, now);
    if block_kind(block) == BLOCK_SNARE_CAUGHT {
        land_catch(ctx, handle, BLOCK_SNARE, 1);
    }
}

/// A hand at a salt pan: a jug of the sea poured into an empty one, or the
/// crust scraped out of a dry one (`saltpan`).
///
/// A jug of river water is refused and said so, as the boiling row refuses
/// it: fresh water dries to nothing, and a pan that took it would be a day
/// of waiting for a player to find that out.
pub(crate) fn tend_pan(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    at: (i32, i32, i32),
    block: primitive_shared::types::BlockId,
) {
    use primitive_shared::types::{
        block_kind, vessel_water, BLOCK_JUG, BLOCK_JUG_WATER, BLOCK_SALT, BLOCK_SALT_PAN, BLOCK_SALT_PAN_SALT,
    };
    match block_kind(block) {
        BLOCK_SALT_PAN_SALT => {
            // Over the crust that was read, or two hands scrape it twice.
            if !ctx.world.replace_block(at.0, at.1, at.2, block, BLOCK_SALT_PAN) {
                return;
            }
            ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
            notify_mechanics(ctx, at.0, at.1, at.2);
            broadcast_block(ctx, at, BLOCK_SALT_PAN);
            land_catch(ctx, handle, BLOCK_SALT, primitive_shared::saltpan::YIELD);
        }
        BLOCK_SALT_PAN => {
            let (slot, held) = {
                let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                (state.selected_slot, state.inventory.block_in(state.selected_slot))
            };
            let Some(jug) = held.filter(|&b| block_kind(b) == BLOCK_JUG_WATER) else {
                handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::PanWantsSea });
                return;
            };
            if vessel_water(jug) != primitive_shared::body::Water::Salt {
                handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::PanFreshWater });
                return;
            }
            let brine = primitive_shared::saltpan::brine(0);
            if !ctx.world.replace_block(at.0, at.1, at.2, block, brine) {
                return;
            }
            ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
            notify_mechanics(ctx, at.0, at.1, at.2);
            broadcast_block(ctx, at, brine);
            let (spare, left, feet) = {
                let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                state.inventory.take_from(slot, 1);
                // Into the slot the full one left, if it is empty now; a
                // stack of full jugs keeps its slot and the empty one goes
                // wherever there is room.
                let spare = if state.inventory.block_in(slot).is_none() {
                    state.inventory.put_in_slot(slot, primitive_shared::inventory::Stack::new(BLOCK_JUG, 1)).map_or(0, |s| s.count)
                } else {
                    state.inventory.add(BLOCK_JUG, 1)
                };
                state.inventory_dirty = true;
                (spare, state.inventory.block_in(slot), state.position)
            };
            if spare > 0 {
                ctx.items.lock().unwrap_or_else(|e| e.into_inner()).spawn(
                    BLOCK_JUG,
                    spare,
                    (feet.0, feet.1 + 0.5, feet.2),
                    (0.0, 0.0, 0.0),
                    None,
                    Instant::now(),
                );
            }
            held_slot_changed(ctx, handle.id, slot, left);
            send_inventory(handle);
            refresh_carried_weight(handle);
        }
        _ => {
            handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::PanDrying });
        }
    }
}

/// `count` raw fish into a player's pack, and what will not fit at their
/// feet. What a trap ends in; a rod lands a *species*, whose drops are
/// whatever that fish is worth -- see `land_catch`.
fn land_fish(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, count: u32) {
    use primitive_shared::types::BLOCK_RAW_FISH;
    let (spare, feet) = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let spare = state.inventory.add(BLOCK_RAW_FISH, count);
        state.inventory_dirty = true;
        (spare, state.position)
    };
    if spare > 0 {
        ctx.items.lock().unwrap_or_else(|e| e.into_inner()).spawn(
            BLOCK_RAW_FISH,
            spare,
            (feet.0, (feet.1 + 0.5), feet.2),
            (0.0, 0.0, 0.0),
            None,
            Instant::now(),
        );
    }
    send_inventory(handle);
    refresh_carried_weight(handle);
}

/// Whatever a fish is worth, into the pack, and the rest at the player's
/// feet. `land_fish`'s body for any block, because a rod lands
/// `Species::drops` now and a species may one day drop something that is not
/// a fish.
fn land_catch(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    block: primitive_shared::types::BlockId,
    count: u32,
) {
    let (spare, feet) = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let spare = state.inventory.add(block, count);
        state.inventory_dirty = true;
        (spare, state.position)
    };
    if spare > 0 {
        ctx.items.lock().unwrap_or_else(|e| e.into_inner()).spawn(
            block,
            spare,
            (feet.0, (feet.1 + 0.5), feet.2),
            (0.0, 0.0, 0.0),
            None,
            Instant::now(),
        );
    }
    send_inventory(handle);
    refresh_carried_weight(handle);
}

/// One step of the rot clock over every trap: `rot::Rot::pass` calls it.
///
/// **Two locks, in the rot pass's order**: the fire map (for the air over
/// the water) and then the traps. The blocks are written with both let go,
/// because `notify_mechanics` takes the traps' lock again.
pub(crate) fn fill_traps(ctx: &Arc<Context>, world_time: f32, weather: primitive_shared::weather::Weather) {
    use logic::fishing::Setting;
    use primitive_shared::{fishing, saltpan, snare};
    // Where everybody is, read before the locks below: a hare keeps off a
    // person (`snare::KEEPS_OFF`), and no player's state is held under the
    // traps' lock.
    let people: Vec<(f32, f32, f32)> = ctx
        .registry
        .handles()
        .iter()
        .map(|h| primitive_shared::geometry::narrow(h.state.lock().unwrap_or_else(|e| e.into_inner()).position))
        .collect();
    let changes = {
        let fires = ctx.fires.lock().unwrap_or_else(|e| e.into_inner());
        let mut traps = ctx.fishing.lock().unwrap_or_else(|e| e.into_inner());
        traps.step_traps(|at| {
            let block = ctx.world.cached_block(at.0, at.1, at.2)?;
            let centre = (at.0 as f32 + 0.5, at.1 as f32 + 0.5, at.2 as f32 + 0.5);
            // **A snare**: the cover round it, the snares beside it, and
            // whether anybody is near enough for a hare to smell.
            if snare::is_snare(block) {
                let (mut cover, mut cells, mut neighbours) = (0u32, 0u32, 0u32);
                let reach = snare::COVER_REACH.max(snare::SHARED_RUN);
                for dx in -reach..=reach {
                    for dz in -reach..=reach {
                        if (dx, dz) == (0, 0) {
                            continue;
                        }
                        let (x, z) = (at.0 + dx, at.2 + dz);
                        if dx.abs() <= snare::COVER_REACH && dz.abs() <= snare::COVER_REACH {
                            cells += 1;
                            if (at.1..=at.1 + 1).any(|y| ctx.world.cached_block(x, y, z).is_some_and(snare::is_cover)) {
                                cover += 1;
                            }
                        }
                        if (at.1 - 1..=at.1 + 1).any(|y| ctx.world.cached_block(x, y, z).is_some_and(snare::is_snare)) {
                            neighbours += 1;
                        }
                    }
                }
                let near = people.iter().any(|p| {
                    (p.0 - centre.0).hypot(p.2 - centre.2) < snare::KEEPS_OFF && (p.1 - centre.1).abs() < snare::KEEPS_OFF
                });
                let chance = snare::catch_chance(cover as f32 / cells.max(1) as f32, near, neighbours);
                return Some((block, Setting::Ground(chance)));
            }
            // **A salt pan**: the rain on it, a roof over it, the air.
            if saltpan::is_pan(block) {
                let air = climate::Ambient::of(&ctx.world, &fires, centre, world_time, weather);
                return Some((
                    block,
                    Setting::Sky { rained_on: air.getting_wet, roofed: air.sheltered, air_c: air.temperature_c },
                ));
            }
            let chance = match fishing::trap_water(|x, y, z| ctx.world.cached_block(x, y, z), at) {
                None => 0.0,
                Some((spot, side)) => {
                    let water = ctx
                        .world
                        .cached_block(side.0, side.1, side.2)
                        .unwrap_or(primitive_shared::types::BLOCK_WATER);
                    let air = climate::Ambient::of(
                        &ctx.world,
                        &fires,
                        (side.0 as f32 + 0.5, side.1 as f32, side.2 as f32 + 0.5),
                        world_time,
                        weather,
                    )
                    .temperature_c;
                    fishing::trap_chance(spot, water_kind(ctx, side, water), air)
                }
            };
            Some((block, Setting::Water(chance)))
        })
    };
    let mut written = Vec::with_capacity(changes.len());
    for change in changes {
        if !ctx.world.set_block(change.global_x, change.global_y, change.global_z, change.block_id) {
            continue;
        }
        notify_mechanics(ctx, change.global_x, change.global_y, change.global_z);
        written.push(change);
    }
    if !written.is_empty() {
        broadcast_changes(ctx, written);
    }
}

/// The lines in the water, once a tick: the ones let go of are gone, the
/// ones a fish is nibbling go under, and the ones that were fought up come
/// into the pack.
///
/// **What "let go of" is**, asked of every line (`logic::fishing`): the
/// fisher still connected -- the same connection, not the next one handed the
/// same number -- alive, with the rod still in the slot it was cast from and
/// that slot still in hand, within `fishing::CAST_HOLDS` of the float, and
/// the float still on water. The client asks the same of its own float.
///
/// **No player's state is held under the traps' lock.** Every edit path
/// ends in `notify_mechanics`, which takes the traps' lock, and some of them
/// get there holding a player; so what each fisher is doing is read first,
/// with the traps let go, and the lines are stepped against that copy.
pub(crate) fn step_fishing(ctx: &Arc<Context>, dt: f32) {
    use crate::logic::fishing::CastEvent;
    use primitive_shared::types::{block_kind, is_liquid, BLOCK_FISHING_ROD};
    let fishers = ctx.fishing.lock().unwrap_or_else(|e| e.into_inner()).fishers();
    if fishers.is_empty() {
        return;
    }
    // Player -> (connection began, eye, slot in hand holding a rod, alive).
    let mut seen = std::collections::HashMap::new();
    for player in fishers {
        let Some(handle) = ctx.registry.get(player) else { continue };
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let slot = state.selected_slot;
        let rod = state.inventory.block_in(slot).map(block_kind) == Some(BLOCK_FISHING_ROD);
        let eye = (state.position.0, state.position.1 + f64::from(primitive_shared::geometry::EYE_HEIGHT), state.position.2);
        seen.insert(player, (handle.joined_at, eye, rod.then_some(slot), !state.vitals.is_dead()));
    }
    // What the water holds, asked once per cast that needs it and never
    // under the fishing lock: `rod_species` walks the species table and the
    // biome, and the lock is held while every line in the world is stepped.
    let events = {
        let mut fishing = ctx.fishing.lock().unwrap_or_else(|e| e.into_inner());
        fishing.step_casts(
            dt,
            |player, cast| {
                let Some(&(joined_at, eye, rod_slot, alive)) = seen.get(&player) else {
                    return false;
                };
                joined_at == cast.joined_at
                    && alive
                    && rod_slot == Some(cast.slot)
                    && primitive_shared::fishing::cast_holds(primitive_shared::geometry::narrow(eye), cast.float)
                    && ctx.world.cached_block(cast.float.0, cast.float.1, cast.float.2).is_some_and(is_liquid)
            },
            |_, cast, which, size| {
                let spot = primitive_shared::fishing::survey(|x, y, z| ctx.world.cached_block(x, y, z), cast.float)?;
                let biome = ctx.world.biome_at(cast.float.0, cast.float.2);
                let bait = cast.bait.map(|(_, bait)| bait);
                let species = primitive_shared::fishing::rod_species(biome, spot, cast.habitat, bait, which)?;
                let odds = primitive_shared::fishing::size_odds(spot, cast.habitat, cast.taken, bait);
                Some((species, primitive_shared::fishing::roll_size(odds, size)))
            },
        )
    };
    for (player, cast, event) in events {
        let Some(handle) = ctx.registry.get(player) else { continue };
        match event {
            // The float moving -- a tremble, a dip, the take, a tremble
            // that came to nothing -- and the strain on a fish that is on:
            // each is only the picture changing, and the picture is `Line`.
            // The player has the dip and the take (`fishing::Bite::window`)
            // to strike in.
            CastEvent::Settled
            | CastEvent::Nibbled
            | CastEvent::LeftIt
            | CastEvent::Dipped
            | CastEvent::Took
            | CastEvent::Straining => send_line(&handle, Some(&cast)),
            // The window closed: something ate the bait and went. The line
            // fishes on, barer than it was.
            CastEvent::Missed => {
                spend_bait(ctx, &handle, &cast, false);
                send_line(&handle, Some(&cast));
            }
            CastEvent::Landed(species, size) => {
                // **The fish, in the amount its size is worth**
                // (`fishing::catch_count`), and whatever else it gives -- a
                // fish that one day drops more than meat keeps its other
                // drops whatever its size.
                for &(block, count) in species.drops() {
                    let count = if block == primitive_shared::types::BLOCK_RAW_FISH {
                        primitive_shared::fishing::catch_count(species, size)
                    } else {
                        count
                    };
                    land_catch(ctx, &handle, block, count);
                }
                // ...and what it was, for the client to say in the player's
                // own words. See `ServerMessage::Caught`.
                handle.send(ServerMessage::Caught { species, size: size.code() });
                // The bait went with the fish, and the spot is that much
                // more fished out.
                spend_bait(ctx, &handle, &cast, false);
                ctx.fishing
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .fish_taken(cast.float, Instant::now());
                wear_rod(ctx, &handle, cast.slot, 1);
                send_line(&handle, None);
            }
            // **The line parted.** The fish, the bait and (if it was a fly)
            // the fly go with it -- see `fishing::Bait::keeps`.
            //
            // Nothing is said from here. The client knows a line that was
            // fighting and is now out of the water with no fish in the pack,
            // and it says so in the player's own language
            // (`Msg::FishingLineGone`); an English sentence from the server
            // as well would be the same news twice, in the wrong language
            // second.
            //
            // **...and the rod takes the jolt** (`fishing::snap_shock`): a
            // heavy fish lost is several fish of the rod's life, and a rod
            // that had fewer than that left breaks in the hand -- which
            // `wear_rod` says with the rod's own notice.
            CastEvent::Lost(species, size) => {
                spend_bait(ctx, &handle, &cast, true);
                wear_rod(ctx, &handle, cast.slot, primitive_shared::fishing::snap_shock(species, size));
                send_line(&handle, None);
            }
            CastEvent::Ended => send_line(&handle, None),
        }
    }
}

/// **The fish breaking the surface**, once a tick, near whoever is there to
/// see it: a ring over a swimmer near the top, now and then a fish clean out
/// of the water, told to everybody within `fishing::RISE_SEEN`.
///
/// Off the swimmers the server has, at the rate the rod's own appetite
/// gives (`logic::fishing::Fishing::rises`), so the water a player reads is
/// the water the rod fishes. Per player, because the hour is everybody's
/// but the cold is the water's: a lake in the snow and a lake in the valley
/// at the same dusk rise differently, as they bite differently.
pub(crate) fn step_rises(ctx: &Arc<Context>, dt: f32) {
    use primitive_shared::fishing::{RISE_DEPTH, RISE_SEEN};
    let watchers: Vec<(f32, f32, f32)> = ctx
        .registry
        .handles()
        .iter()
        .map(|handle| {
            let at = handle.state.lock().unwrap_or_else(|e| e.into_inner()).position;
            (at.0 as f32, at.1 as f32, at.2 as f32)
        })
        .collect();
    if watchers.is_empty() {
        return;
    }
    let swimmers: Vec<(primitive_shared::animals::Species, (f32, f32, f32))> = {
        let animals = ctx.animals.lock().unwrap_or_else(|e| e.into_inner());
        primitive_shared::animals::Species::ALL
            .iter()
            .filter(|species| species.swims())
            .flat_map(|&species| animals.positions_of(species).into_iter().map(move |p| (species, p)))
            .collect()
    };
    if swimmers.is_empty() {
        return;
    }
    let near = |a: (f32, f32, f32), b: (f32, f32, f32), reach: f32| {
        let (dx, dz) = (a.0 - b.0, a.2 - b.2);
        dx * dx + dz * dz <= reach * reach
    };
    // Where the top of the water is over a fish, if it is near enough the
    // top to break it: the column climbed while it is water, and the top
    // cell's own surface.
    let surface_over = |at: (f32, f32, f32)| -> Option<f32> {
        let (x, z) = (at.0.floor() as i32, at.2.floor() as i32);
        let mut y = at.1.floor() as i32;
        let mut top = None;
        while (y as f32) < at.1 + RISE_DEPTH + 1.0 {
            match ctx.world.cached_block(x, y, z) {
                Some(block) if primitive_shared::types::is_liquid(block) => {
                    top = Some(y as f32 + primitive_shared::fluid::surface_height(block));
                    y += 1;
                }
                _ => break,
            }
        }
        // Water all the way up past the reach is a fish too deep to rise;
        // anything but air over the top is ice, or a jetty, and no ring.
        let top = top?;
        let open = ctx.world.cached_block(x, y, z).is_some_and(|block| block == primitive_shared::types::BLOCK_AIR);
        (open && top - at.1 <= RISE_DEPTH).then_some(top)
    };
    let mut rises = Vec::new();
    let mut counted = vec![false; swimmers.len()];
    for &watcher in &watchers {
        // Each fish is rolled once a tick however many people are near it,
        // with the moment of the first of them: two players at one lake must
        // not make its fish rise twice as often.
        let mut mine = Vec::new();
        for (i, &fish) in swimmers.iter().enumerate() {
            if !counted[i] && near(fish.1, watcher, RISE_SEEN) {
                counted[i] = true;
                mine.push(fish);
            }
        }
        if mine.is_empty() {
            continue;
        }
        let cell = (watcher.0.floor() as i32, watcher.1.floor() as i32, watcher.2.floor() as i32);
        let moment = fishing_moment(ctx, cell);
        let rolled = ctx.fishing.lock().unwrap_or_else(|e| e.into_inner()).rises(dt, moment, &mine, surface_over);
        rises.extend(rolled);
    }
    for rise in rises {
        for handle in ctx.registry.handles() {
            let at = handle.state.lock().unwrap_or_else(|e| e.into_inner()).position;
            if near((at.0 as f32, at.1 as f32, at.2 as f32), rise.at, RISE_SEEN) {
                handle.send(ServerMessage::FishRise { x: rise.at.0, y: rise.at.1, z: rise.at.2, leap: rise.leap });
            }
        }
    }
}

/// One of whatever the bait was, out of the pack it was in.
///
/// **A fly is not eaten** (`fishing::Bait::keeps`), so it is taken only when
/// the line parts. Taken by *kind* from the whole pack rather than from the
/// slot it was found in, because a stack that ran out and was topped up from
/// the pack is the same bait to the player.
fn spend_bait(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    cast: &crate::logic::fishing::Cast,
    line_parted: bool,
) {
    let Some((_, bait)) = cast.bait else { return };
    // **The fly is the exception, and the broken line is the exception to
    // the exception.** A worm is eaten whether the fish is landed or lost;
    // a fly is taken apart by neither, and only goes when it goes into the
    // lake on the end of a parted line. See `fishing::Bait::keeps`.
    if bait.keeps() && !line_parted {
        return;
    }
    let took = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let took = state.inventory.take_one(bait.block());
        state.inventory_dirty |= took;
        took
    };
    if took {
        send_inventory(handle);
        refresh_carried_weight(handle);
    }
    let _ = ctx;
}

/// **A fish landed is what wears a rod**, and so is a line that parted: a
/// cast that came to nothing has cost the line nothing.
///
/// `times` fish of its life: one for a landing, more for the jolt of a line
/// parting under a heavy fish (`fishing::snap_shock`). Stopped at the break:
/// a rod that is gone is not worn further, and the slot it left is not the
/// next tool's to pay for.
fn wear_rod(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, slot: usize, times: u32) {
    let wear = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let mut wear = primitive_shared::inventory::Wear::None;
        for _ in 0..times.max(1) {
            wear = state.inventory.wear_tool(slot);
            if !matches!(wear, primitive_shared::inventory::Wear::Worn) {
                break;
            }
        }
        state.inventory_dirty |= !matches!(wear, primitive_shared::inventory::Wear::None);
        wear
    };
    match wear {
        primitive_shared::inventory::Wear::None => {}
        primitive_shared::inventory::Wear::Worn => send_inventory(handle),
        primitive_shared::inventory::Wear::Broke => {
            send_inventory(handle);
            handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::LineParted });
        }
    }
    let _ = ctx;
}

/// **The strike**, from the hand. See `fishing::Strike` for the three
/// answers and `logic::fishing::Fishing::strike` for which one this is.
pub(crate) fn strike_line(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>) {
    let (answer, cast) = {
        let mut fishing = ctx.fishing.lock().unwrap_or_else(|e| e.into_inner());
        let answer = fishing.strike(handle.id);
        (answer, fishing.cast_of(handle.id))
    };
    match answer {
        primitive_shared::fishing::Strike::Hooked => send_line(handle, cast.as_ref()),
        // **The server refusing an impossible strike is the whole of the
        // timing rule.** A client that struck early loses the cast here,
        // whatever it drew -- and is told only by the float going, because
        // an honest client has already said "you struck at nothing" in the
        // player's own language (`Msg::FishingStruckAtNothing`).
        primitive_shared::fishing::Strike::TooEarly => send_line(handle, cast.as_ref()),
        primitive_shared::fishing::Strike::NotFishing => {}
    }
}

/// The hand pulling, or giving line.
pub(crate) fn reel_line(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, pulling: bool) {
    ctx.fishing.lock().unwrap_or_else(|e| e.into_inner()).reel(handle.id, pulling);
}

/// The line out of the water, because the player asked.
pub(crate) fn reel_in_line(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>) {
    let had = ctx.fishing.lock().unwrap_or_else(|e| e.into_inner()).reel_in(handle.id);
    if had.is_some() {
        send_line(handle, None);
    }
}

pub(crate) fn step_pits(ctx: &Arc<Context>, dt: f64) {
    let stepped = {
        let mut pits = ctx.pits.lock().unwrap_or_else(|e| e.into_inner());
        pits.step(&*ctx.world, dt, simulation::DEFAULT_TICK_BUDGET)
    };
    // With the pits' lock let go: `notify_mechanics` takes it.
    for change in &stepped.changes {
        notify_mechanics(ctx, change.global_x, change.global_y, change.global_z);
    }
    let cells: Vec<(i32, i32, i32)> = stepped
        .changes
        .iter()
        .map(|change| (change.global_x, change.global_y, change.global_z))
        .collect();
    if !stepped.changes.is_empty() {
        broadcast_changes(ctx, stepped.changes);
    }
    // A kiln that has fired its pottery holds fired pieces now.
    for at in cells {
        tell_pit_pottery(ctx, at);
    }
    if stepped.news.is_empty() {
        return;
    }
    for handle in ctx.registry.handles() {
        let feet = handle.state.lock().unwrap_or_else(|e| e.into_inner()).position;
        for &(at, text) in &stepped.news {
            let (dx, dy, dz) = (
                at.0 as f32 + 0.5 - feet.0 as f32,
                at.1 as f32 + 0.5 - feet.1 as f32,
                at.2 as f32 + 0.5 - feet.2 as f32,
            );
            if dx * dx + dy * dy + dz * dz <= PIT_NEWS_REACH * PIT_NEWS_REACH {
                handle.send(ServerMessage::Chat {
                    from: None,
                    username: "server".to_string(),
                    text: text.to_string(),
                });
            }
        }
    }
}

/// Does what a gesture at a pit answered: the pack, the world, the words.
///
/// **A refusal is a banner and news is a chat line.** A gesture that
/// changed nothing -- seven logs, a side open, rain -- is the player being
/// told no, which the banner is for; one that did something and has
/// something to say about it goes in the chat, where "in an hour the
/// pottery is fired" can be read again in fifty minutes.
///
/// `paid`: the hand has already given what the gesture spent (`pit_gesture`),
/// which is the only way anything is spent at a pit now.
pub(crate) fn apply_pit_outcome(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    outcome: crate::logic::pits::Outcome,
    paid: bool,
) {
    let changed = paid || outcome.spent.is_some() || outcome.returned.is_some() || !outcome.wrote.is_empty();
    if paid || outcome.returned.is_some() {
        let (slot, left, spill) = {
            let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            let slot = state.selected_slot;
            let spill = outcome.returned.map_or(0, |piece| state.inventory.add(piece, 1));
            state.inventory_dirty = true;
            (slot, state.inventory.block_in(slot), spill)
        };
        // A full pack leaves the pot at the player's feet rather than in the
        // pit it was just taken out of: the pit has already let it go.
        if let (Some(piece), true) = (outcome.returned, spill > 0) {
            let feet = handle.state.lock().unwrap_or_else(|e| e.into_inner()).position;
            ctx.items.lock().unwrap_or_else(|e| e.into_inner()).spawn(
                piece,
                spill,
                (feet.0, (feet.1 + 0.5), feet.2),
                (0.0, 0.0, 0.0),
                None,
                Instant::now(),
            );
        }
        held_slot_changed(ctx, handle.id, slot, left);
        send_inventory(handle);
        refresh_carried_weight(handle);
    }
    for (at, block) in outcome.wrote {
        ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
        notify_mechanics(ctx, at.0, at.1, at.2);
        broadcast_block(ctx, at, block);
        // After the block, so a client meets the pit before it meets what
        // is in it -- see `ServerMessage::PitPottery`.
        tell_pit_pottery(ctx, at);
    }
    // News to the log and a refusal to the banner, as it always went --
    // but as a code the client says in the player's language, where it was
    // a chat line and an error in English. See `ServerMessage::Said`.
    if let Some(said) = outcome.said {
        handle.send(ServerMessage::Said { said, to_log: changed });
    }
}

/// `ClientMessage::PileLog`: lays the log in the hand as a pile at `at`.
pub(crate) fn pile_log(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, at: (i32, i32, i32)) {
    let (feet, held, dead) = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        (state.position, state.inventory.block_in(state.selected_slot), state.vitals.is_dead())
    };
    if dead {
        return;
    }
    // The use gesture's reach, for the use gesture's reason.
    let centre = (at.0 as f32 + 0.5, at.1 as f32 + 0.5, at.2 as f32 + 0.5);
    if !primitive_shared::combat::block_within_reach(
        (feet.0, feet.1 + f64::from(primitive_shared::geometry::EYE_HEIGHT), feet.2),
        primitive_shared::geometry::wide(centre),
    ) {
        return;
    }
    #[cfg(test)]
    interleave::here("pile_log: the hand was read");
    pit_gesture(ctx, handle, held, |pits, held| pits.lay_pile(&*ctx.world, at, held));
}

/// **A gesture at a pit, paid for before the pit hears of it.** The thing in
/// the hand -- `held`, as the caller read it -- comes out of the selected
/// square first, under the pack's lock and only if it is still there; the
/// pit is asked with it; and it goes back into the square if the pit took
/// nothing.
///
/// Why: the pit was asked first and the square paid after, with the take's
/// answer thrown away. A log swapped out of the hand, or the square changed
/// by another message, in between was a pile laid -- a log in the ground --
/// for a log that never left the pack.
fn pit_gesture(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    held: Option<primitive_shared::types::BlockId>,
    gesture: impl FnOnce(&mut logic::pits::Pits, Option<primitive_shared::types::BlockId>) -> logic::pits::Outcome,
) {
    let taken = match held {
        None => None,
        Some(held) => {
            let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            let slot = state.selected_slot;
            let stack = state.inventory.slots().get(slot).copied().flatten().filter(|stack| stack.block == held);
            match stack {
                Some(stack) if state.inventory.take_from(slot, 1) == 1 => {
                    Some((slot, primitive_shared::inventory::Stack::worn(stack.block, 1, stack.damage)))
                }
                // Not in the hand any more: nothing to pay with, nothing done.
                _ => return,
            }
        }
    };
    let mut outcome = gesture(&mut ctx.pits.lock().unwrap_or_else(|e| e.into_inner()), held);
    let paid = outcome.spent.take().is_some();
    if let (false, Some((slot, stack))) = (paid, taken) {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let left = match state.inventory.put_in_slot(slot, stack) {
            Some(refused) => state.inventory.add_worn(refused.block, refused.count, refused.damage),
            None => 0,
        };
        debug_assert_eq!(left, 0, "a thing taken out of the hand a moment ago had no room to go back");
    }
    apply_pit_outcome(ctx, handle, outcome, paid);
}

/// `ClientMessage::SetDown`: lays one of what is in the hand in the empty
/// cell `at`, as a `BLOCK_SET_DOWN` holding it.
///
/// **Every refusal before anything is spent**, the placement's rule: the
/// thing has to be one that is set down (`types::can_be_set_down`), the cell
/// has to be air -- not water, which is where a knife is lost rather than
/// laid, and not a tuft of grass, which a set-down knife would otherwise
/// delete -- and the cell under it has to have a flat top at some height
/// (`types::set_down_drop`: a lip, a slab, a step's tread; not a riser). What a mod's
/// protection says is asked as it is for a block put down, because a claim
/// that stopped building and let a player strew a stranger's house with
/// bones would not be a claim.
///
/// One thing, whatever the stack: a player laying out a table lays it out,
/// and a stack of forty arrows set down as one is a chest with no lid.
pub(crate) fn set_down_item(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, at: (i32, i32, i32)) {
    use primitive_shared::types::{can_be_set_down, faced, is_air, set_down_drop, Facing, BLOCK_SET_DOWN};
    let (feet, yaw, slot, held, dead) = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let slot = state.selected_slot;
        (
            state.position,
            state.yaw,
            slot,
            state.inventory.slots().get(slot).copied().flatten(),
            state.vitals.is_dead(),
        )
    };
    if dead {
        return;
    }
    let Some(held) = held.filter(|stack| can_be_set_down(stack.block)) else {
        return;
    };
    // The use gesture's reach, for the use gesture's reason.
    let centre = (at.0 as f32 + 0.5, at.1 as f32 + 0.5, at.2 as f32 + 0.5);
    if !primitive_shared::combat::block_within_reach(
        (feet.0, feet.1 + f64::from(primitive_shared::geometry::EYE_HEIGHT), feet.2),
        primitive_shared::geometry::wide(centre),
    ) {
        return;
    }
    let empty = ctx.world.cached_block(at.0, at.1, at.2).is_some_and(is_air);
    let floor = ctx.world.cached_block(at.0, at.1 - 1, at.2).and_then(set_down_drop).is_some();
    if !empty || !floor {
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::SetDownOnSolidGround });
        return;
    }
    // **A carcass carried whole is laid down as the carcass it is**
    // (`carcass::carried_whole`): on a butcher's table, which is what it was
    // carried home for (`butchery`), or on any floor -- drawn, cut, rotting
    // and picked up again as the body it was in the grass, and as old
    // (`carcass::carried_age`, handed to the carrion map below). Not a thing
    // set down in a store: a hare in a box on the table would be a hare no
    // knife could reach.
    let carcass = primitive_shared::carcass::carried_whole(held.block);
    let block = if carcass {
        let near = |dx: i32, dy: i32, dz: i32| {
            ctx.world.cached_block(at.0 + dx, at.1 + dy, at.2 + dz).unwrap_or(primitive_shared::types::BLOCK_AIR)
        };
        primitive_shared::carcass::laid_down(primitive_shared::carcass::as_carried(held.block), yaw, near)
    } else {
        faced(BLOCK_SET_DOWN, Facing::toward_viewer(yaw))
    };
    let hook_args = vec![
        plugins::Value::Int(handle.id as i64),
        plugins::Value::Int(at.0 as i64),
        plugins::Value::Int(at.1 as i64),
        plugins::Value::Int(at.2 as i64),
        plugins::Value::Int(block as i64),
    ];
    if !fire_plugin_hook(ctx, "on_block_place", hook_args, Some(vec![at])) {
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::PluginRefused });
        return;
    }
    // Spent, then written, then filled: a cell that refused the write gives
    // the thing back, and a store is never filled for a cell with no block.
    let spent = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let still = state.inventory.slots().get(slot).copied().flatten();
        let same = still.is_some_and(|stack| stack.block == held.block && stack.damage == held.damage);
        let taken = same && state.selected_slot == slot && state.inventory.take_from(slot, 1) == 1;
        if taken {
            state.inventory_dirty = true;
        }
        taken
    };
    if !spent {
        return;
    }
    if !ctx.world.set_block(at.0, at.1, at.2, block) {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.inventory.add_worn(held.block, 1, held.damage);
        state.inventory_dirty = true;
        drop(state);
        send_inventory(handle);
        return;
    }
    // Whatever a store at this cell still held is somebody's: spilled, as
    // `set_down_vessel` spills it, and never read as this thing's.
    let orphan = {
        let mut chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
        let orphan = chests.take(at);
        if !carcass {
            chests.edit(at, |store| {
                store.put_in_slot(0, primitive_shared::inventory::Stack::worn(held.block, 1, held.damage))
            });
        }
        orphan
    };
    if carcass {
        ctx.carrion
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .lay(at, primitive_shared::carcass::carried_age(held.block));
    }
    if let Some(orphan) = orphan {
        spill_inventory(ctx, &orphan, (centre.0, centre.1 + 0.5, centre.2));
    }
    // A sod of peat laid out starts drying; anything else laid here takes the
    // cell off the drying list, whatever lay in it before (`Peat::lay`).
    ctx.peat.lock().unwrap_or_else(|e| e.into_inner()).lay(at, held.block);
    ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
    {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.last_edit = Some(Instant::now());
        state.gesture.made(primitive_shared::protocol::Action::Place);
    }
    notify_mechanics(ctx, at.0, at.1, at.2);
    broadcast_block(ctx, at, block);
    // After the block, so no client meets the knife before the cell it is in.
    // Not for a carcass, which has no store to tell of -- and an empty store
    // is what `tell_set_down` clears a cell for.
    if !carcass {
        tell_set_down(ctx, at);
    }
    let left = handle.state.lock().unwrap_or_else(|e| e.into_inner()).inventory.block_in(slot);
    held_slot_changed(ctx, handle.id, slot, left);
    send_inventory(handle);
    refresh_carried_weight(handle);
}

/// **May this player change the cell at `at` to `block`?** What a mod's
/// protection says of a block put down (`on_block_place`), asked for a change
/// that puts nothing down but writes the cell all the same -- a cleaver driven
/// into a table (`logic::butchery`). Says so to the player when it may not.
pub(crate) fn block_change_allowed(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    at: (i32, i32, i32),
    block: primitive_shared::types::BlockId,
) -> bool {
    let hook_args = vec![
        plugins::Value::Int(handle.id as i64),
        plugins::Value::Int(at.0 as i64),
        plugins::Value::Int(at.1 as i64),
        plugins::Value::Int(at.2 as i64),
        plugins::Value::Int(block as i64),
    ];
    if !fire_plugin_hook(ctx, "on_block_place", hook_args, Some(vec![at])) {
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::PluginRefused });
        return false;
    }
    true
}

/// A hand taking back what it set down: `UseBlock` at a `BLOCK_SET_DOWN`.
///
/// **Into the pack, and at the feet when there is no room**, the pit's rule
/// for a pot taken out of it: the cell has already let it go, and a refusal
/// that left it lying would be a knife that could only be broken loose.
/// Everything in the store comes out, not only the first slot -- a store
/// only ever holds one thing, and a cell that somehow held more must not
/// keep the rest when the block goes.
fn pick_up_set_down(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, at: (i32, i32, i32)) {
    use primitive_shared::types::BLOCK_AIR;
    close_chest_for_everyone(ctx, at);
    if !ctx.world.set_block(at.0, at.1, at.2, BLOCK_AIR) {
        return;
    }
    let stored = ctx.chests.lock().unwrap_or_else(|e| e.into_inner()).take(at);
    let (feet, slot, spill) = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let mut spill = Vec::new();
        for stack in stored.iter().flat_map(|stored| stored.slots().iter().flatten()) {
            let left = state.inventory.add_worn(stack.block, stack.count, stack.damage);
            if left > 0 {
                spill.push(primitive_shared::inventory::Stack::worn(stack.block, left, stack.damage));
            }
        }
        state.inventory_dirty = true;
        state.last_edit = Some(Instant::now());
        (state.position, state.selected_slot, spill)
    };
    if !spill.is_empty() {
        let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
        for stack in spill {
            items.spawn_worn(
                stack.block,
                stack.count,
                stack.damage,
                (feet.0, (feet.1 + 0.5), feet.2),
                (0.0, 0.0, 0.0),
                None,
                Instant::now(),
            );
        }
    }
    ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
    ctx.falling.lock().unwrap_or_else(|e| e.into_inner()).on_block_changed(at.0, at.1, at.2);
    notify_mechanics(ctx, at.0, at.1, at.2);
    broadcast_block(ctx, at, BLOCK_AIR);
    let left = handle.state.lock().unwrap_or_else(|e| e.into_inner()).inventory.block_in(slot);
    held_slot_changed(ctx, handle.id, slot, left);
    send_inventory(handle);
    refresh_carried_weight(handle);
}

/// Flint struck at the ground: a firepit, if three sticks and a log lie on
/// it (`primitive_shared::pit::FIREPIT_STICKS`).
///
/// **TerraFirmaCraft's firepit, without its dice.** Its sticks and log are
/// thrown on the ground and struck, and so are these -- dropped from the
/// pack, lying in the cell over the block the player aims at. It never
/// fails: a fire that catches at random is a chore of re-striking, not a
/// decision. A strike at bare ground says nothing, because that is a
/// player holding flint and clicking at a field; a strike at a cell with
/// *some* of the makings says what is missing.
pub(crate) fn strike_firepit(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, at: (i32, i32, i32)) {
    use primitive_shared::pit::{is_log, FIREPIT_LOGS, FIREPIT_STICKS};
    use primitive_shared::types::{block_kind, has_full_top, is_air, BLOCK_FIREPIT_LIT, BLOCK_STICK};
    let cell = (at.0, at.1 + 1, at.2);
    let floor = ctx.world.cached_block(at.0, at.1, at.2).is_some_and(has_full_top);
    let empty = ctx.world.cached_block(cell.0, cell.1, cell.2).is_some_and(is_air);
    if !floor || !empty {
        return;
    }
    // **Only dry wood catches** (`wet`): a firepit laid with sticks carried
    // through a river is laid, and it will not light until they have dried.
    // Counted apart so the refusal can say which it is -- "not enough" and
    // "wet" are two different things to go and fix.
    let dry = |block| !primitive_shared::wet::will_not_light(block);
    let is_stick = |block| block_kind(block) == BLOCK_STICK && dry(block);
    let is_dry_log = |block| is_log(block) && dry(block);
    {
        let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
        let sticks = items.count_lying_in(cell, is_stick);
        let logs = items.count_lying_in(cell, is_dry_log);
        let wet = items.count_lying_in(cell, |block| {
            (block_kind(block) == BLOCK_STICK || is_log(block)) && !dry(block)
        });
        if sticks == 0 && logs == 0 && wet == 0 {
            return;
        }
        if wet > 0 && (sticks < FIREPIT_STICKS || logs < FIREPIT_LOGS) {
            drop(items);
            handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::WoodWet });
            return;
        }
        if sticks < FIREPIT_STICKS || logs < FIREPIT_LOGS {
            drop(items);
            handle.send(ServerMessage::Said {
                said: primitive_shared::notice::Said::new(
                    primitive_shared::notice::Notice::FirepitWants,
                    &[FIREPIT_STICKS, FIREPIT_LOGS, sticks, logs],
                ),
                to_log: false,
            });
            return;
        }
        items.take_lying_in(cell, is_stick, FIREPIT_STICKS);
        items.take_lying_in(cell, is_dry_log, FIREPIT_LOGS);
    }
    if !ctx.fires.lock().unwrap_or_else(|e| e.into_inner()).light(cell) {
        return;
    }
    if !ctx.world.set_block(cell.0, cell.1, cell.2, BLOCK_FIREPIT_LIT) {
        ctx.fires.lock().unwrap_or_else(|e| e.into_inner()).extinguish(cell);
        return;
    }
    ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
    spend_striker(ctx, handle);
    notify_mechanics(ctx, cell.0, cell.1, cell.2);
    broadcast_block(ctx, cell, BLOCK_FIREPIT_LIT);
    game::rules::fire_lit(ctx, Some(handle), cell);
    // **Lighting a fire is knowing fire**, though no firepit was ever in the
    // pack -- the one door every other discovery comes through
    // (`send_inventory`). The ladder's fire rung is marked by it
    // (`ladder::LADDER`); the unlit kind, because that is what the rung
    // names and what a lit one goes back to.
    let learned = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.discovered.note(primitive_shared::types::BLOCK_FIREPIT)
    };
    if learned {
        send_discovered(handle);
    }
}

/// A pit kiln or a log pile broken: what went into it comes out.
pub(crate) fn spill_pit(ctx: &Arc<Context>, at: (i32, i32, i32), broken: primitive_shared::types::BlockId) {
    let out = ctx.pits.lock().unwrap_or_else(|e| e.into_inner()).broken(at, broken);
    let centre = (at.0 as f32 + 0.5, at.1 as f32 + 0.5, at.2 as f32 + 0.5);
    let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
    for (block, count) in out {
        // Kept, as a chest's contents are (`spill_inventory`): the pots and
        // the logs were put away in it, not dropped.
        items.spawn_kept(block, count, 0, primitive_shared::geometry::wide(centre), (0.0, 0.0, 0.0), Instant::now());
    }
}

pub(crate) fn spill_chest(ctx: &Arc<Context>, at: containers::ChestPos) {
    close_chest_for_everyone(ctx, at);
    // A mod breaking a ruin chest nobody has opened gets what was in it;
    // the player's break unseals before it writes the cell, which this
    // line could not do for it.
    unseal_ruin_chest(ctx, at);
    let Some(contents) = ({
        let mut chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
        chests.take(at)
    }) else {
        return; // an empty chest has nothing stored and nothing to spill
    };

    let centre = (at.0 as f32 + 0.5, at.1 as f32 + 0.5, at.2 as f32 + 0.5);
    spill_inventory(ctx, &contents, centre);
}

/// Tips a whole inventory out into the world at a point.
///
/// One dropped stack per slot rather than one per block: forty items
/// popping out of a broken chest is fine, five thousand is a server
/// falling over.
///
/// **Never refused by the item cap** (`Items::spawn_kept`). It used to lose
/// a stack at the cap, "the same answer every other drop gets" -- and on a
/// server where anybody can fill the ground by throwing stones, that was a
/// way to make somebody else's chest, or somebody's body, spill into
/// nothing.
pub(crate) fn spill_inventory(
    ctx: &Arc<Context>,
    contents: &primitive_shared::inventory::Inventory,
    at: (f32, f32, f32),
) {
    let now = Instant::now();
    let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
    for stack in contents.slots().iter().flatten() {
        // Worn as it was: a chest full of half-spent tools broken open used
        // to spill a chest full of new ones.
        items.spawn_kept(stack.block, stack.count, stack.damage, primitive_shared::geometry::wide(at), (0.0, 0.0, 0.0), now);
    }
}

/// Which cell a dead player's body goes into, given a way to look at the
/// world.
///
/// Pure, and takes the world as a closure, because the interesting cases
/// are all *where somebody died* rather than what the server did next:
/// inside a wall, in water, at the bottom of a hole, on the floor of the
/// world. Each of those is a line here and would be a fixture apiece
/// against a real world.
///
/// `look` answering `None` means "not loaded", and that is a refusal
/// rather than "empty": a block written into a chunk nobody has is a
/// block the world will regenerate over.
///
/// Two passes, and their order is the decision. A body lying on the
/// ground is a body you can see from where you respawned; a body hanging
/// in the air over the ravine that killed you is a second death. So a
/// cell with a floor under it wins over a nearer one without, and only
/// when nothing in reach has a floor does the first free cell take it.
pub(crate) fn corpse_cell(
    at: (f32, f32, f32),
    look: impl Fn(i32, i32, i32) -> Option<primitive_shared::types::BlockId>,
) -> Option<(i32, i32, i32)> {
    use primitive_shared::types::{layer_placement, standing_drop, BLOCK_CORPSE, CHUNK_SIZE_Y};

    if !at.0.is_finite() || !at.1.is_finite() || !at.2.is_finite() {
        return None;
    }
    let (x, z) = (at.0.floor() as i32, at.2.floor() as i32);
    let feet = at.1.floor() as i32;

    // The cell they stood in first, then upwards, then the two below.
    // Up before down because the commonest way to die inside a block is
    // to be crushed or drowned in one, and the commonest way to die over
    // a hole is to fall into it -- in both cases the body wants to be
    // where the player can walk back to, not where they cannot.
    let free = |y: i32| -> bool {
        if y < 0 || y >= CHUNK_SIZE_Y as i32 {
            return false;
        }
        look(x, y, z).is_some_and(|here| layer_placement(here, BLOCK_CORPSE).is_some())
    };
    for want_floor in [true, false] {
        for offset in [0, 1, 2, 3, -1, -2] {
            let y = feet + offset;
            if !free(y) {
                continue;
            }
            // **A lip or a slab is a floor** (`types::standing_drop`), and the
            // body lies on its real top (`geometry::standing_rest`). Asked as
            // `has_full_top`, every generated slope -- which is lipped -- had
            // no floor anywhere, and the body went to whatever cell came first.
            if want_floor && !look(x, y - 1, z).is_some_and(|under| standing_drop(under).is_some()) {
                continue;
            }
            return Some((x, y, z));
        }
    }
    None
}

/// Chooses a cell, claims it, and puts `contents` in it -- as one
/// operation, with the chest map held for all three.
///
/// Returns where the body went and whatever would not fit in it.
///
/// ## Why the lock spans the whole of it
///
/// **This was three steps with nothing joining them, and the gap
/// between them destroyed things.** The old shape was: read the world to
/// pick a free cell, write the block into it, take the chest lock,
/// and assign. `World::set_block` answers `true` for any cell in range --
/// it is a write, not a compare-and-swap -- so nothing anywhere in that
/// sequence noticed that somebody else had claimed the cell in between.
///
/// Two players dying in the same cell on the same tick is not exotic: it
/// is a cave-in, a lava flow, a fall down the same shaft, a fight. Both
/// read the cell as free, both wrote the block, and then the second
/// `*inventory = contents` overwrote the first player's pack with the
/// second's. Everything the first player owned stopped existing, with no
/// error anywhere and nothing in the log.
///
/// Holding `chests` across the choice is what closes it. The lock is not
/// protecting the chest map here so much as being *used* as the one lock
/// that serialises the whole gesture -- the world has no lock of its own
/// that spans a read and a write, and inventing a second one would mean
/// two locks taken in an order every future caller has to get right. The
/// hold is a few microseconds of map lookups; the alternative was a
/// compare-and-swap on the world, which is a larger change to the one
/// structure every other system on the server reads through.
///
/// ## Why it merges rather than assigns
///
/// Belt and braces, and cheap. With the lock held the second player will
/// find the cell taken and go elsewhere, so the merge should never have
/// anything to do -- but "should never" is exactly what the old code
/// assumed, and `*inventory = contents` is a statement that *deletes*
/// when the assumption is wrong. `add` cannot delete anything: what does
/// not fit comes back as leftovers and is dropped on the ground by the
/// caller, which is the same fallback a body that could not be placed at
/// all already used.
fn stash_corpse(
    chests: &mut containers::Chests,
    contents: &primitive_shared::inventory::Inventory,
    position: (f32, f32, f32),
    look: impl Fn(i32, i32, i32) -> Option<primitive_shared::types::BlockId>,
    place: impl FnOnce(i32, i32, i32) -> bool,
) -> Option<(containers::ChestPos, primitive_shared::inventory::Inventory)> {
    use primitive_shared::inventory::Inventory;

    let at = corpse_cell(position, &look)?;
    if !place(at.0, at.1, at.2) {
        return None;
    }
    let mut leftovers = Inventory::new();
    chests.edit(at, |inventory| {
        // **Laid in whole when the cell is empty, which is every death
        // there has ever been.** Merging by `add_worn` re-deals: it tops up
        // matching stacks and then fills the first free square, so a pack
        // arranged square by square arrived arranged by nothing -- and a
        // body's rucksack compartment, which `add_worn` into a forty-square
        // box has no squares for, arrived in the body's forty or not at
        // all. An empty cell has nothing an assignment could delete, which
        // is the one objection the note above makes to it.
        if inventory.is_empty() {
            *inventory = contents.clone();
            return;
        }
        // The belt-and-braces merge: make room for a compartment first,
        // so a second body's rucksack is not squeezed into the first's
        // forty and out into the leftovers.
        if contents.has_compartment() && !inventory.has_compartment() {
            let mut grown = primitive_shared::inventory::Inventory::body(true);
            for (square, stack) in inventory.slots().iter().enumerate() {
                if let Some(stack) = *stack {
                    grown.put_in_slot(square, stack);
                }
            }
            *inventory = grown;
        }
        for stack in contents.slots().iter().flatten() {
            // `add_worn`, not `add`: the body a player leaves where they
            // died holds *their* tools, and `add` puts a pristine one in
            // the slot. Dying with three nearly-spent pickaxes and
            // walking back to collect three new ones is a repair bench
            // whose only cost is a respawn.
            let left = inventory.add_worn(stack.block, stack.count, stack.damage);
            if left > 0 {
                leftovers.add_worn(stack.block, left, stack.damage);
            }
        }
    });
    Some((at, leftovers))
}

/// Lays the player's own body where they fell, with everything they were
/// carrying and wearing still on it.
///
/// ## Why a body and not a bag
///
/// This used to leave a backpack (`types::BLOCK_BACKPACK`, which is
/// still defined because old worlds have bags standing in them). The
/// container underneath is unchanged; what changed is what it is, and
/// the reason is that **a bag is an object the world has no opinion
/// about.** It sat there, perfect, for ever. A body is something the
/// world does something to: it rots, on the same clock as every other
/// piece of meat in the game (`logic::carrion`), and at the end of that
/// it is bones holding the half of the kit rot could not touch
/// (`types::BLOCK_REMAINS`). That turns "walk back for your things" from
/// an errand into a decision with a price on either side -- which is the
/// difference between a mechanic and a formality.
///
/// It is also simply what a player expects to find. The bag was a
/// stand-in for the body, and the question "where did I die" was
/// answered by a picture of luggage.
///
/// ## Why a block and not a heap of drops
///
/// Dropping forty stacks on the ground is the obvious answer and it is
/// the wrong one twice over. Items despawn, so a player who dies far
/// from spawn and has to walk back loses everything by arriving late;
/// and forty entities in one cell is the worst case the item system has,
/// produced by the event most likely to happen to several players at
/// once. A block holds its contents forever, costs one cell, and is
/// already the thing this server knows how to store, save, open, share
/// between two players and spill when broken -- see `containers`. The
/// body is a chest with a different picture on it and no recipe.
///
/// ## Why the pack is emptied even if the block cannot be placed
///
/// The one outcome nothing here may produce is a player who respawns
/// carrying their things *and* a body in the world holding them, which is
/// how a death doubles somebody's stock. So the inventory is taken
/// first, and every path after that is about where it ends up; the worst
/// case is the heap of drops this exists to avoid, not a duplication.
///
/// ## The way back
///
/// A body that holds its contents is only half of making a death a
/// trip rather than a loss: the other half is finding it. A player who
/// fell into a ravine at dusk, respawned a kilometre away and walked back
/// through a forest that all looks the same did not lose their things to
/// the death, they lost them to the forest. So the cell goes on the
/// player's list (`remember_bag`) and down the wire to them alone
/// (`ServerMessage::Landmarks`), and the client draws a mark on the map
/// until it is emptied (`forget_recovered_bags`). There used to be a
/// compass to it on the HUD as well; it was taken out, and the way back is
/// read off the map (see the client's `ui::journal`).
///
/// ## Why anyone may open it
///
/// **There is no lock on a body, and there never was one on the bag
/// either.** This is stated again here because it reads like an
/// oversight and is a decision: the alternative was the owner only, for
/// some minutes, then anybody, and it was rejected for three reasons
/// that each decide it alone.
///
/// * **The server is small and the players are friends.** The commonest
///   person to reach a body before its owner is the friend who was
///   standing beside them when they died, and a lock turns "I've got your
///   things" into "I can't touch them, walk back yourself".
/// * **The location is already private.** Only the owner is told where
///   the body is. Somebody else finding it found it -- by being there --
///   which is a thing that happens in a world, not a rule being bent.
/// * **A timer is a number to wait out, not a decision.** A thief who
///   knows the lock lasts ten minutes waits ten minutes; the owner who is
///   eleven minutes away has been given a countdown instead of a reason
///   to hurry.
///
/// What a lock would have cost in machinery -- an owner and a clock per
/// container, saved, checked on every gesture -- is the smaller reason.
/// The rot is the clock this mechanic has, and it runs against the
/// world rather than against the other players.
/// What a body with these things in it is drawn wearing: for each slot, the
/// first garment among its contents that goes there, or `BLOCK_AIR`.
///
/// **Read off the contents, not remembered from the death**, and that is a
/// decision rather than a shortcut. A record of what was worn would be a
/// second thing to save beside the container and a second thing to keep true
/// as it is looted; and a body drawn in a cuirass somebody already took is a
/// body that lies about the one thing a player walking back to it wants to
/// know. The cost is that a spare helmet carried in the pack can be the one
/// drawn -- which is still a helmet that is really there.
///
/// Rejected: the variant bits of `BLOCK_CORPSE`. There are three of them,
/// and a worn set is four block ids.
pub(crate) fn body_worn(
    contents: &primitive_shared::inventory::Inventory,
) -> [primitive_shared::types::BlockId; primitive_shared::equipment::SLOTS] {
    let mut worn = [primitive_shared::types::BLOCK_AIR; primitive_shared::equipment::SLOTS];
    // Over what the container actually has rather than over a player's
    // own count: this is a corpse, which is `CHEST_SLOTS` long, and
    // walking a pack's worth of it would miss a helmet that happened to
    // land past the twentieth square.
    for square in 0..contents.slots().len() {
        let Some(block) = contents.block_in(square) else {
            continue;
        };
        if let Some(slot) = primitive_shared::equipment::slot_of(block) {
            if worn[slot.index()] == primitive_shared::types::BLOCK_AIR {
                worn[slot.index()] = block;
            }
        }
    }
    worn
}

/// The `PitPottery` message for a cell, if a pit kiln is there: what is in
/// it, in the order it went in.
pub(crate) fn pit_pottery_message(ctx: &Arc<Context>, at: (i32, i32, i32)) -> Option<ServerMessage> {
    let block = ctx.world.cached_block(at.0, at.1, at.2)?;
    if !primitive_shared::pit::is_pit_kiln(block) {
        return None;
    }
    let pieces = ctx.pits.lock().unwrap_or_else(|e| e.into_inner()).pottery(at).to_vec();
    Some(ServerMessage::PitPottery { x: at.0, y: at.1, z: at.2, pieces })
}

/// Tells everyone who has the chunk what is in the pit kiln at `at` now.
/// Nothing, if there is no pit there -- a client forgets a pit's pottery
/// when the cell stops being a pit, which it hears as a block change.
pub(crate) fn tell_pit_pottery(ctx: &Arc<Context>, at: (i32, i32, i32)) {
    let Some(message) = pit_pottery_message(ctx, at) else {
        return;
    };
    let (chunk_pos, _, _) = ChunkPos::from_global(at.0, at.2);
    for subscriber in ctx.registry.subscribers(chunk_pos) {
        subscriber.send(message.clone());
    }
}

/// **Tells everyone who can see this chest whether its lid is up**, which is
/// whether anybody is standing at it right now.
///
/// Called wherever a player's `open_chest` is set or cleared -- opening,
/// closing, dying, respawning, being made to let go, and leaving the server
/// -- and it works the answer out from the registry rather than being told
/// it. That is the whole of what keeps two players at one chest honest: the
/// second to open it changes nothing, and the first to walk away does not
/// shut the lid in the other one's face.
///
/// Only for a chest. A rack, a hearth and a set-down cell are containers by
/// the same messages (`open_chest`) and have no lid to move.
pub(crate) fn tell_chest_lid(ctx: &Arc<Context>, at: containers::ChestPos) {
    let Some(block) = ctx.world.cached_block(at.0, at.1, at.2) else {
        return;
    };
    if primitive_shared::types::block_kind(block) != primitive_shared::types::BLOCK_CHEST {
        return;
    }
    let open = ctx.registry.handles().iter().any(|handle| {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.open_chest == Some(at)
    });
    let (chunk_pos, _, _) = ChunkPos::from_global(at.0, at.2);
    for subscriber in ctx.registry.subscribers(chunk_pos) {
        subscriber.send(ServerMessage::ChestLid { x: at.0, y: at.1, z: at.2, open });
    }
}

/// **The lids standing open in a chunk**, as the messages that say so: one
/// `ChestLid { open: true }` for every chest in it that somebody is at.
///
/// Sent right behind the chunk (`connection`'s chunk pump), for the reason a
/// body's clothes and a pit's pots are: the chunk carries the chest and not
/// who is standing at it, and a client that has only ever heard of a lid by
/// its opening draws it shut -- which was every chest opened before the
/// watcher walked up, and every chest whose chunk was unloaded and loaded
/// again while somebody stood at it (the client forgets a chunk's lids with
/// the chunk, `ChunkManager::forget_bodies`).
///
/// From the players rather than from the chunk's cells: at most one open
/// chest a player, and a server has a handful of players and a chunk has
/// sixteen thousand cells.
pub(crate) fn open_lids_in(ctx: &Arc<Context>, pos: ChunkPos) -> Vec<ServerMessage> {
    let mut open: Vec<containers::ChestPos> = ctx
        .registry
        .handles()
        .iter()
        .filter_map(|handle| handle.state.lock().unwrap_or_else(|e| e.into_inner()).open_chest)
        .filter(|at| ChunkPos::from_global(at.0, at.2).0 == pos)
        .collect();
    // Two players at one chest are one lid.
    open.sort_unstable();
    open.dedup();
    open.into_iter()
        .filter(|at| {
            ctx.world
                .cached_block(at.0, at.1, at.2)
                .is_some_and(|block| primitive_shared::types::block_kind(block) == primitive_shared::types::BLOCK_CHEST)
        })
        .map(|at| ServerMessage::ChestLid { x: at.0, y: at.1, z: at.2, open: true })
        .collect()
}

/// The `SetDownItem` message for a cell, if a hand set something down there:
/// the kind in its store, or air for a store with nothing in it.
pub(crate) fn set_down_item_message(ctx: &Arc<Context>, at: (i32, i32, i32)) -> Option<ServerMessage> {
    use primitive_shared::types::BLOCK_AIR;
    let block = ctx.world.cached_block(at.0, at.1, at.2)?;
    if !primitive_shared::types::is_set_down(block) {
        return None;
    }
    let item = {
        let chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
        chests.contents(at).slots().iter().flatten().next().map_or(BLOCK_AIR, |stack| stack.block)
    };
    Some(ServerMessage::SetDownItem { x: at.0, y: at.1, z: at.2, item })
}

/// Tells everyone who has the chunk what lies in the set-down cell at `at`
/// now. Nothing, if nothing was set down there.
///
/// **A cell whose store has gone empty is cleared here**, because this is
/// where every change to a store ends (`broadcast_chest_state`): the rot
/// clock is the one thing that can empty one without a hand, and a loaf
/// that rotted to nothing must not leave an invisible cell nobody can put
/// anything in.
pub(crate) fn tell_set_down(ctx: &Arc<Context>, at: (i32, i32, i32)) {
    use primitive_shared::types::BLOCK_AIR;
    let Some(message) = set_down_item_message(ctx, at) else {
        return;
    };
    if matches!(message, ServerMessage::SetDownItem { item: BLOCK_AIR, .. }) {
        if ctx.world.set_block(at.0, at.1, at.2, BLOCK_AIR) {
            ctx.chests.lock().unwrap_or_else(|e| e.into_inner()).take(at);
            notify_mechanics(ctx, at.0, at.1, at.2);
            broadcast_block(ctx, at, BLOCK_AIR);
        }
        return;
    }
    let (chunk_pos, _, _) = ChunkPos::from_global(at.0, at.2);
    for subscriber in ctx.registry.subscribers(chunk_pos) {
        subscriber.send(message.clone());
    }
}

/// The `BodyWorn` message for a cell, if a body lies there.
pub(crate) fn body_worn_message(ctx: &Arc<Context>, at: (i32, i32, i32)) -> Option<ServerMessage> {
    let block = ctx.world.cached_block(at.0, at.1, at.2)?;
    if primitive_shared::types::block_kind(block) != primitive_shared::types::BLOCK_CORPSE {
        return None;
    }
    let contents = {
        let chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
        chests.contents(at)
    };
    Some(ServerMessage::BodyWorn { x: at.0, y: at.1, z: at.2, worn: body_worn(&contents) })
}

/// Tells everyone who has the chunk what the body at `at` is wearing now.
/// Nothing, if no body lies there.
pub(crate) fn tell_body_worn(ctx: &Arc<Context>, at: (i32, i32, i32)) {
    let Some(message) = body_worn_message(ctx, at) else {
        return;
    };
    let (chunk_pos, _, _) = ChunkPos::from_global(at.0, at.2);
    for subscriber in ctx.registry.subscribers(chunk_pos) {
        subscriber.send(message.clone());
    }
}

#[cfg(test)]
mod body_worn_tests {
    use primitive_shared::equipment::Slot;
    use primitive_shared::inventory::{Inventory, Stack};
    use primitive_shared::types::*;

    /// **A body is drawn in what is on it, slot by slot, and in nothing that
    /// is not.** A pack of a pick, a helmet and boots is a body in a helmet
    /// and boots with bare legs and chest; the first helmet of two is the one
    /// drawn, so the picture does not flicker between them as the pack is
    /// sorted; and a body emptied of its clothes is a bare body.
    #[test]
    fn a_body_wears_the_first_garment_for_each_slot_that_is_in_it() {
        let mut contents = Inventory::new();
        contents.put_in_slot(0, Stack::new(BLOCK_STONE_PICKAXE, 1));
        contents.put_in_slot(3, Stack::new(BLOCK_IRON_HELM, 1));
        contents.put_in_slot(5, Stack::new(BLOCK_BRONZE_HELM, 1));
        contents.put_in_slot(9, Stack::new(BLOCK_LEATHER_BOOTS, 1));
        let worn = super::body_worn(&contents);
        assert_eq!(worn[Slot::Head.index()], BLOCK_IRON_HELM);
        assert_eq!(worn[Slot::Feet.index()], BLOCK_LEATHER_BOOTS);
        assert_eq!(worn[Slot::Chest.index()], BLOCK_AIR);
        assert_eq!(worn[Slot::Legs.index()], BLOCK_AIR);
        assert_eq!(super::body_worn(&Inventory::new()), [BLOCK_AIR; primitive_shared::equipment::SLOTS]);
    }

    /// **A rucksack is on the body too, and it is drawn on the back.**
    /// A death takes the pack and leaves the armour (`leave_corpse`); a
    /// rucksack is neither armour nor loose cargo, and the reason it is
    /// here is that the body a player walks back to has to look like the
    /// player who died. It is also the reason `body_worn` walks the
    /// whole container: a corpse is `CHEST_SLOTS` long, and a rucksack
    /// that landed past a pack's worth of squares would be invisible.
    #[test]
    fn a_body_that_was_wearing_a_rucksack_is_drawn_still_wearing_it() {
        let mut contents = Inventory::chest();
        let last = primitive_shared::inventory::CHEST_SLOTS - 1;
        contents.put_in_slot(last, Stack::new(BLOCK_RUCKSACK, 1));
        let worn = super::body_worn(&contents);
        assert_eq!(worn[Slot::Back.index()], BLOCK_RUCKSACK);
        assert_eq!(worn[Slot::Chest.index()], BLOCK_AIR, "a bag is not a cuirass");
    }
}

#[cfg(test)]
#[path = "lib_rucksack_tests.rs"]
mod rucksack_tests;

/// What a dead player's pack and clothes become as a body, and what is left
/// over to be dropped beside it.
///
/// **Square for square, the rucksack included.** A pack's own forty land on
/// the body's squares of the same number, and a worn rucksack's twenty land
/// in the body's compartment after them (`inventory::CORPSE_COMPARTMENT`),
/// in the same order -- so the body a player walks back to is laid out the
/// way their pack was, rucksack and all. It used to be forty squares
/// whatever was worn, and the rucksack's twenty were dealt into whatever
/// was free and the rest spilled on the ground: nothing was deleted, and a
/// player who had packed their rucksack with care found it in the grass.
///
/// Not `add`, anywhere: `add` merges, and a half-worn axe merged into a
/// fresh one loses its wear.
///
/// **The clothes go last, into the first free square: the body's forty
/// first, then the compartment, then the ground.** Forty squares and five
/// garments only runs out when the pack was full to the last square, and
/// the choice then is between a garment in the rucksack's compartment and a
/// garment on the grass. The compartment wins because it is on the body --
/// the grass is where things go missing, and this function exists so that
/// nothing does. What it costs is a helmet in the rucksack's squares, which
/// is a stranger place for a helmet and still a place the player will look.
/// A body without a compartment keeps the old rule: forty, then the ground.
fn body_from_pack(
    pack: &primitive_shared::inventory::Inventory,
    garments: Vec<primitive_shared::inventory::Stack>,
) -> (primitive_shared::inventory::Inventory, Vec<primitive_shared::inventory::Stack>) {
    use primitive_shared::inventory::{Inventory, BACKPACK_RANGE, CORPSE_COMPARTMENT, SLOTS};
    let mut body = Inventory::body(pack.backpack_open());
    let mut homeless = Vec::new();
    for (square, stack) in pack.slots().iter().enumerate() {
        let Some(stack) = *stack else {
            continue;
        };
        let home = if square < SLOTS {
            Some(square)
        } else if BACKPACK_RANGE.contains(&square) {
            Some(CORPSE_COMPARTMENT.start + (square - BACKPACK_RANGE.start))
        } else {
            // Past a worn rucksack's end: a pack no build makes, found
            // first a free square like a garment is.
            None
        };
        match home {
            Some(home) => homeless.extend(body.put_in_slot(home, stack)),
            None => homeless.push(stack),
        }
    }
    let mut overflow = Vec::new();
    for stack in garments.into_iter().chain(homeless) {
        // In index order, so the body's forty before the compartment --
        // see the note above.
        match (0..body.slots().len()).find(|&square| body.block_in(square).is_none()) {
            Some(free) => overflow.extend(body.put_in_slot(free, stack)),
            None => overflow.push(stack),
        }
    }
    (body, overflow)
}

pub(crate) fn leave_corpse(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>) {
    leave_corpse_at(ctx, handle, None);
}

/// [`leave_corpse`], at `at` rather than where the player stands.
///
/// For the one body that is not left where its owner is: a player saved
/// dead with a full pack, joining at the spawn (`profiles::Restored::died_at`).
pub(crate) fn leave_corpse_at(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    at: Option<(f64, f64, f64)>,
) {
    use primitive_shared::inventory::Inventory;
    use primitive_shared::types::BLOCK_CORPSE;

    // An empty pack leaves nothing behind -- not even a body. Checked
    // before anything is moved: a body with nothing in it is a block the
    // player has to walk back to, break, and find empty, which is worse
    // than no body at all.
    //
    // (A corpse for its own sake, empty, as a marker of where you died,
    // was considered and dropped: the map already marks that, and a world
    // where every bad night leaves a body nobody will ever open is a
    // world littered with rubbish that has to be cleared by hand.)
    let (contents, position, stripped, overflow, yaw) = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.inventory.is_empty() && state.equipment.is_empty() {
            return;
        }
        let taken = std::mem::replace(&mut state.inventory, Inventory::new());
        // **What they were wearing is still on the body.** A death that
        // took the pack and left the armour on would make a full iron
        // set the one thing in the world you cannot lose, which is
        // exactly backwards: the armour is the most valuable thing a
        // player owns and losing it is most of what a death costs.
        //
        // Into the same container rather than a second one, because
        // there is nothing about a body that has to know a cuirass was
        // worn rather than carried -- and one container is one thing to
        // walk back to.
        let garments: Vec<primitive_shared::inventory::Stack> = primitive_shared::equipment::ALL_SLOTS
            .into_iter()
            .filter_map(|slot| state.equipment.take(slot))
            .collect();
        let stripped = !garments.is_empty();
        state.inventory_dirty = true;
        state.equipment_dirty |= stripped;
        let (body, overflow) = body_from_pack(&taken, garments);
        (body, at.unwrap_or(state.position), stripped, overflow, state.yaw)
    };
    send_inventory(handle);
    if stripped {
        send_equipment(handle);
        refresh_carried_weight(handle);
    }

    // Loaded before anything is decided, for the reason `place_block`
    // gives: reads outside the chunk pump see the cache and nothing
    // else, so an uncached column answers `None` to every question and
    // an edit written into it is an edit the generator will paint over.
    // A player can perfectly well die in a chunk nobody is standing in.
    let (chunk_pos, _, _) = ChunkPos::from_global(position.0.floor() as i32, position.2.floor() as i32);
    if ctx.world.cached(chunk_pos).is_none() {
        let chunk = ctx.world.generate(chunk_pos);
        ctx.world.insert(chunk);
    }
    if !overflow.is_empty() {
        let mut spilled = Inventory::chest();
        for (square, stack) in overflow.into_iter().enumerate() {
            spilled.put_in_slot(square, stack);
        }
        spill_inventory(ctx, &spilled, primitive_shared::geometry::narrow(position));
    }

    // Choosing the cell, claiming it and filling it, all under the one
    // lock. See `stash_corpse` for why that is the fix and not an
    // incidental tidy-up.
    let stashed = {
        let mut chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
        stash_corpse(
            &mut chests,
            &contents,
            primitive_shared::geometry::narrow(position),
            |x, y, z| ctx.world.cached_block(x, y, z),
            // **Laid along its cell, the way the ground round it lets it lie**
            // (`corpse::laid_down`): the box it is walked into is the figure
            // drawn on it, and which way that figure lies is written into the
            // block so every client and this server agree on it.
            |x, y, z| {
                let near = |dx: i32, dy: i32, dz: i32| {
                    ctx.world.cached_block(x + dx, y + dy, z + dz).unwrap_or(primitive_shared::types::BLOCK_AIR)
                };
                ctx.world.set_block(x, y, z, primitive_shared::corpse::laid_down(yaw, near))
            },
        )
    };
    let Some((at, leftovers)) = stashed else {
        // Nowhere to put it: buried to the horizon, or at the very top
        // of the world. The heap of drops is the fallback rather than
        // the design, and it is still better than silence.
        spill_inventory(ctx, &contents, primitive_shared::geometry::narrow(position));
        return;
    };
    // Whatever would not fit, which needs a bag already holding
    // something *and* a second body landing in it -- see `stash_corpse`.
    // Drops rather than deletion, on the rule this whole function is
    // built on: the one outcome nothing here may produce is things
    // ceasing to exist.
    if !leftovers.is_empty() {
        spill_inventory(ctx, &leftovers, primitive_shared::geometry::narrow(position));
    }

    let change = BlockChange {
        global_x: at.0,
        global_y: at.1,
        global_z: at.2,
        // What was written, which way it lies and all.
        block_id: ctx.world.cached_block(at.0, at.1, at.2).unwrap_or(BLOCK_CORPSE),
    };
    let (chunk_pos, _, _) = ChunkPos::from_global(at.0, at.2);
    for subscriber in ctx.registry.subscribers(chunk_pos) {
        subscriber.send(ServerMessage::BlockUpdate(change));
    }
    // ...and what the body has on, after the block, so no client is told
    // about clothes on a cell it still thinks is grass.
    tell_body_worn(ctx, at);
    {
        let mut sim = ctx.falling.lock().unwrap_or_else(|e| e.into_inner());
        sim.on_block_changed(at.0, at.1, at.2);
    }
    notify_mechanics(ctx, at.0, at.1, at.2);

    // ...and the way back to it. After the block is in the world and the
    // things are in the block, so the map never marks a cell the tick
    // could find empty and take straight off it again.
    {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        remember_bag(&mut state.bags, at);
    }
    send_landmarks(ctx, handle);

    if ctx.options.logging {
        say!(ctx.admin.log, 
            "[survival] {}'s body is at ({}, {}, {})",
            handle.username, at.0, at.1, at.2
        );
    }
}

/// How many bodies a player is shown the way back to.
///
/// Four, and it is the oldest that is forgotten. A player who has died
/// four times without going back has given up on the first trip, and a
/// map spotted with ten old graves hides the one they are actually
/// walking to. **The body itself is not touched**: it is still in the
/// world -- as bones by then -- a find for whoever walks past it, which
/// is what a body nobody came back for is.
///
/// The name is the wire's: `ServerMessage::Landmarks` has carried a
/// field called `bags` since before there were bodies, and renaming a
/// protocol field to rename a picture would be a version bump for
/// nothing.
pub(crate) const MAX_BAGS: usize = 4;

/// Puts a body on a player's list, newest last.
///
/// Dying twice in one cell is one mark -- `stash_corpse` merges into a
/// container already there -- so it is one entry, moved to the end
/// rather than listed twice.
fn remember_bag(bags: &mut Vec<(i32, i32, i32)>, at: (i32, i32, i32)) {
    bags.retain(|&bag| bag != at);
    bags.push(at);
    if bags.len() > MAX_BAGS {
        let over = bags.len() - MAX_BAGS;
        bags.drain(..over);
    }
}

/// Whether a body a player was shown is no longer worth walking to.
///
/// `None` is "that chunk is not loaded", and it is *not* gone: the far
/// side of the world is exactly where a body is, and the chunk it lies
/// in is uncached for as long as nobody stands near it. Taking it off
/// the map for that would take every body off the map the moment the
/// player respawned. A cell that is loaded and is no longer anywhere
/// their things could be was broken, burnt or buried; one that still is
/// and holds nothing has been emptied -- by the owner or by anybody, see
/// `leave_corpse`.
///
/// **Three blocks count as "their things could be in there", and none of
/// the three is padding.** The body becomes bones where it lies
/// (`BLOCK_CORPSE` -> `BLOCK_REMAINS`, two days, `logic::carrion`), and
/// the mark has to survive that: forgetting a grave the moment it rots
/// would take it off the map at exactly the hour the player is hurrying
/// to it, and they would be walking to a cell the client no longer
/// draws. The backpack is the third because worlds saved before this
/// have bags standing in them and profiles listing where they are --
/// dropping it here would clear every old bag off every old map on the
/// first tick after the update.
fn bag_is_gone(block: Option<primitive_shared::types::BlockId>, holds_anything: bool) -> bool {
    use primitive_shared::types::{block_kind, is_corpse, BLOCK_BACKPACK};
    match block {
        None => false,
        Some(block) => {
            let still_somewhere_their_things_are =
                is_corpse(block) || block_kind(block) == BLOCK_BACKPACK;
            !still_somewhere_their_things_are || !holds_anything
        }
    }
}

/// Tells a player where the spawn and their bodies are.
pub(crate) fn send_landmarks(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>) {
    let spawn = ctx.world.spawn_point();
    let bags = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.bags.clone()
    };
    handle.send(ServerMessage::Landmarks {
        spawn: (spawn.0.floor() as i32, spawn.1.floor() as i32, spawn.2.floor() as i32),
        bags,
    });
}

// ---- the road, and the memory of it (`primitive_shared::trail`) ----

/// Sends a player their whole trail: every cell they have walked with a
/// map on them, and every mark they wrote down.
///
/// Once, on join. Everything after it is `walk_the_trail`'s handful of
/// cells -- a few hundred bytes -- because sending the whole thing every
/// time it grew would be a packet that gets bigger the longer somebody
/// plays, twenty times a second.
pub(crate) fn send_trail(handle: &Arc<players::PlayerHandle>, whole: bool) {
    let (cells, marks) = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        (state.trail.cells().collect::<Vec<_>>(), state.trail.marks().to_vec())
    };
    handle.send(ServerMessage::Trail { cells, marks, whole });
}

/// One tick of walking: fills in the circle round a player who is
/// carrying a map, and sends them only what is new.
///
/// **Every tick, and it costs nothing on nearly all of them.** The
/// question is "which cells of a thirteen-by-thirteen block round me are
/// not in the set yet", and the answer is none for a player standing
/// still or walking over ground they have already covered -- which is
/// what a player is doing almost always. Asked here rather than only when
/// the player crosses into a new cell, because the *pack* can change
/// without them moving: a map crafted at a camp has to fill in the camp,
/// and a rule that waited for the next cell boundary would leave a hole
/// exactly where the player was standing when they made it.
pub(crate) fn walk_the_trail(handle: &Arc<players::PlayerHandle>) {
    let added = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.vitals.is_dead() {
            return;
        }
        let (x, z) = (state.position.0.floor() as i32, state.position.2.floor() as i32);
        // Two borrows of one lock guard: the pack is read while the trail
        // is written, which the borrow checker will not have as two fields
        // of the same struct through one `&mut`. Split here rather than
        // cloning the inventory, which is the pack twice a tick a player.
        let state = &mut *state;
        state.trail.walk(x, z, &state.inventory)
    };
    if !added.is_empty() {
        handle.send(ServerMessage::Trail { cells: added, marks: Vec::new(), whole: false });
    }
}

/// Writes a cairn or a blaze onto the placer's own map, if they are
/// carrying one, and tells them so.
///
/// **The placer's map and nobody else's.** A mark is a thing you wrote
/// down, not a thing that exists; somebody else walking past the same
/// cairn sees a heap of stones and has to write it down themselves. That
/// is what keeps "where is my friend's base" a question you answer by
/// asking them.
pub(crate) fn note_mark(handle: &Arc<players::PlayerHandle>, at: (i32, i32, i32), block: primitive_shared::types::BlockId) {
    let Some(kind) = primitive_shared::trail::MarkKind::of(block) else {
        return;
    };
    let marked = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let state = &mut *state;
        state.trail.mark(at, kind, &state.inventory)
    };
    if let Some(mark) = marked {
        // The cell it stands in comes with it (`Trail::mark`), so the
        // client has ground to draw the mark on from the same message.
        let cells = vec![primitive_shared::trail::cell_of(at.0, at.2)];
        handle.send(ServerMessage::Trail { cells, marks: vec![mark], whole: false });
    }
}

/// Gives a mark the name its player typed.
pub(crate) fn name_mark(handle: &Arc<players::PlayerHandle>, at: (i32, i32, i32), name: &str) {
    let named = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.trail.name_mark(at, name);
        state.trail.marks().iter().find(|mark| mark.at == at).cloned()
    };
    // Echoed back rather than taken on trust by the client, on the rule
    // every other state in this game follows: what the server holds is
    // what is drawn, and a name the server cut short (`MARK_NAME_CHARS`)
    // must not stay long on the map that asked for it.
    if let Some(mark) = named {
        handle.send(ServerMessage::Trail { cells: Vec::new(), marks: vec![mark], whole: false });
    }
}

/// Rubs a mark out: its player went back and found nothing there.
///
/// No echo, because there is nothing to echo -- the client has already
/// stopped drawing it, and it only sent this so the *next* session agrees.
pub(crate) fn forget_mark(handle: &Arc<players::PlayerHandle>, at: (i32, i32, i32)) {
    let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
    state.trail.forget_mark(at);
}

/// **Cuts a blaze into the trunk being looked at** (`types::BLOCK_BLAZE`).
///
/// Everything the client said is checked again here: the reach, the knife,
/// that the cell really is a standing trunk, and that there is an empty
/// cell beside it on the player's side to put the mark in. What the client
/// does *not* send is the face -- see `ClientMessage::Blaze` -- so the side
/// is worked out from where the player is standing, which is the one thing
/// about this that cannot be faked without also being somewhere else.
///
/// **Silent when it cannot.** A knife at a trunk that is already blazed,
/// or boxed in on every side, does nothing and says nothing: the player
/// can see the mark that is there, and a banner for "there is already a
/// blaze on this tree" would fire on the double click everybody makes.
pub(crate) fn cut_blaze(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, at: (i32, i32, i32)) {
    use primitive_shared::types::{
        block_axis, block_kind, is_air, is_knife, placed, Axis, BLOCK_BLAZE, BLOCK_STRIPPED_LOG,
    };
    let (feet, yaw, held, dead) = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        (
            state.position,
            state.yaw,
            state.inventory.block_in(state.selected_slot),
            state.vitals.is_dead(),
        )
    };
    if dead || !held.is_some_and(is_knife) {
        return;
    }
    // The reach a use has, for a use's reason: a mark cut into a tree
    // across the valley is the same cheat as a chest opened across it.
    let centre = (at.0 as f32 + 0.5, at.1 as f32 + 0.5, at.2 as f32 + 0.5);
    if !primitive_shared::combat::block_within_reach(
        (feet.0, feet.1 + f64::from(primitive_shared::geometry::EYE_HEIGHT), feet.2),
        primitive_shared::geometry::wide(centre),
    ) {
        return;
    }
    let Some(block) = ctx.world.cached_block(at.0, at.1, at.2) else {
        return;
    };
    // **A standing tree**, on `tap_trunk`'s own test so the two gestures
    // agree about what a trunk is: a log lying in a woodpile is timber,
    // and a mark on timber is a mark that walks off with whoever takes it.
    let standing = primitive_shared::wildfire::fuel(block) == Some(primitive_shared::wildfire::Fuel::Log)
        && block_axis(block) == Axis::Y
        && block_kind(block) != BLOCK_STRIPPED_LOG;
    if !standing {
        return;
    }
    // Which side to cut: the player's own, then the other three. The
    // nearest air is where a person standing there would actually reach,
    // and the fallback is so a tree in a hedge can still be marked.
    let (dx, dz) = (feet.0 - f64::from(centre.0), feet.2 - f64::from(centre.2));
    let near = if dx.abs() >= dz.abs() {
        (dx.signum() as i32, 0, 0)
    } else {
        (0, 0, dz.signum() as i32)
    };
    let sides = [near, (-near.0, 0, -near.2), (near.2, 0, near.0), (-near.2, 0, -near.0)];
    for side in sides {
        let cell = (at.0 + side.0, at.1, at.2 + side.2);
        if !ctx.world.cached_block(cell.0, cell.1, cell.2).is_some_and(is_air) {
            continue;
        }
        // `placed` turns the face that was cut into the facing that makes
        // `support_at` name this trunk -- the bracket fungus's mechanism,
        // and the reason a blaze falls when the tree does.
        let mark = placed(BLOCK_BLAZE, yaw, side);
        if !ctx.world.set_block(cell.0, cell.1, cell.2, mark) {
            continue;
        }
        ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
        notify_mechanics(ctx, cell.0, cell.1, cell.2);
        broadcast_block(ctx, cell, mark);
        // The edge pays for it, which is the whole price of a blaze: a
        // knife wears, and a player marking every tree on a ridge is a
        // player who will be knapping another one.
        let (slot, left) = {
            let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            let slot = state.selected_slot;
            let _ = state.inventory.wear_tool(slot);
            state.inventory_dirty = true;
            (slot, state.inventory.block_in(slot))
        };
        held_slot_changed(ctx, handle.id, slot, left);
        send_inventory(handle);
        note_mark(handle, cell, mark);
        return;
    }
}

/// Takes the bodies that have been emptied or lost off a player's list.
///
/// **Asked every tick rather than hooked into every way a body can go.**
/// One is emptied by a take-all, by forty single moves, by breaking it,
/// by a fire, by a cave-in, by a mod; a hook in each is a map that marks
/// an empty cell forever the day somebody adds a seventh. The
/// question is a lock, an empty check and -- only for a player who has a
/// body out there -- a map lookup per mark, twenty times a second.
///
/// The player's lock is let go before the chest map is taken, which is
/// the order `leave_corpse` takes them in.
pub(crate) fn forget_recovered_bags(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>) {
    let bags = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.bags.is_empty() {
            return;
        }
        state.bags.clone()
    };
    let gone: Vec<(i32, i32, i32)> = {
        let chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
        bags.into_iter()
            .filter(|&at| bag_is_gone(ctx.world.cached_block(at.0, at.1, at.2), chests.holds_anything(at)))
            .collect()
    };
    if gone.is_empty() {
        return;
    }
    {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.bags.retain(|bag| !gone.contains(bag));
    }
    send_landmarks(ctx, handle);
}

/// One player swinging at another.
///
/// Everything the client said is the *target*, and even that is only a
/// name: the distance is measured between the server's own copies of the
/// two positions, the damage figure is the server's, and the rate is
/// limited here rather than by the client's restraint. A client that
/// strips out its own cooldown, aims at someone across the map, or
/// swings while dead is asking a question this already has the answer
/// to.
///
/// Silence is the response to every refusal. A hit that did not land
/// looks exactly like a miss from the attacker's side, and telling them
/// which of the several reasons applied is telling a cheat client what
/// to fix.
pub(crate) fn melee_attack(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    target: PlayerId,
    aim: Option<[f32; 3]>,
) {
    use primitive_shared::combat;

    if target == handle.id {
        return; // nobody punches themselves
    }
    let Some(victim) = ctx.registry.get(target) else {
        return; // they left between the swing and it arriving
    };

    // The attacker's half: alive, and not swinging faster than a person --
    // a person with this in hand and this arm (`combat::swing_seconds_hurt`).
    let (from, held, strength) = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.vitals.is_dead() {
            return;
        }
        let now = std::time::Instant::now();
        let held = state.inventory.block_in(state.selected_slot);
        let arm = state.vitals.arm_hurt();
        let ready = state.last_swing.is_none_or(|last| {
            now.saturating_duration_since(last).as_secs_f32()
                >= combat::swing_seconds_hurt(held, arm) - combat::COOLDOWN_SLACK_SECS
        });
        if !ready {
            return;
        }
        state.last_swing = Some(now);
        // A wind-up the client announced has set the figure swinging already
        // (`fight::wind_up`); asked before `lands`, which takes it.
        let shown = state.fight.winding(now, held);
        // Struck while winding up, or dazed: the swing is spent and lands
        // nothing. See `fight::Fighter::lands`.
        if state.fight.lands(now, held).is_err() {
            return;
        }
        // Seen by everybody near, hit or miss: the arm moved either way.
        if !shown {
            state.gesture.made(primitive_shared::protocol::Action::Strike);
        }
        // **The blow's breath** (`breath::effort`), spent whether it lands
        // or not, and half the blow without breath for it (`Fighter::exert`).
        let cost = primitive_shared::breath::effort(held);
        let recovery = state.vitals.recovery();
        let tired = state.fight.exert(now, recovery, cost);
        handle.send(ServerMessage::Exerted { spent: cost });
        (state.position, held, state.vitals.strength_factor() * tired)
    };

    // The victim's half. Note the lock is taken *after* the attacker's
    // is released: two players punching each other at the same instant
    // on two connection tasks would otherwise be a deadlock, and the
    // only thing needed from the first lock is a position.
    // Reach is judged before anything is taken off the blow, because
    // being out of range is not a hit that was stopped -- it is a miss,
    // and a miss must not wear anybody's armour out.
    let eye = (from.0, from.1 + f64::from(primitive_shared::geometry::EYE_HEIGHT), from.2);
    let part = {
        let state = victim.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.vitals.is_dead() || !combat::within_reach(from, state.position, held) {
            return;
        }
        // **Where it lands is the server's**: the look the client sent, cast
        // from the server's own copy of the striker's eye at its own copy of
        // the victim (`hit`). No look is a blow that lands where a roll puts
        // it, as every blow did before there was a look to send.
        aim.map(|aim| primitive_shared::hit::person_part_along(eye, (aim[0], aim[1], aim[2]), state.position, state.yaw))
    };
    // **The owner's rules, last, with the reach already judged** -- a rule
    // is asked about a blow that would land, not about a swing at the air.
    // Said, unlike the refusals above: their silence keeps a cheat from
    // learning which check it failed, and a rule's refusal is a rule of the
    // server's that an honest player has to be able to read.
    if let Some(why) = game::rules::may_strike_player(ctx, handle, target) {
        game::rules::tell_refused(handle, &why);
        return;
    }
    let landing = strike_player_aimed(
        ctx,
        &victim,
        // **What is in the hand decides the weight** (`combat::person_damage`),
        // and a broken arm swings at half, at a person as at a boar.
        combat::person_damage(held) * strength,
        &format!("was struck down by {}", handle.username),
        blow_of(held),
        logic::fight::Aimed {
            part,
            held,
            heavy: held.is_some_and(primitive_shared::arms::is_club),
            knocks: combat::KNOCKBACK,
            ..logic::fight::Aimed::from(eye)
        },
    );
    // **Fly agaric on the point works on a person too**, through the body's
    // own sickness (`Vitals::envenom`) -- the same paste, the same thrust
    // that spends it, and a shield that turned the thrust kept it off.
    let poisoned = held.is_some_and(primitive_shared::types::is_poisoned);
    if poisoned && !landing.blocked && !matches!(landing.outcome, survival::Outcome::Unchanged) {
        victim.state.lock().unwrap_or_else(|e| e.into_inner()).vitals.envenom(combat::PERSON_POISON_SECONDS);
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let slot = state.selected_slot;
        if let Some(block) = state.inventory.block_in(slot) {
            let clean = primitive_shared::types::unpoisoned(block);
            if clean != block {
                state.inventory.retype_slot(slot, clean);
                state.inventory_dirty = true;
            }
        }
    }
    report_vitals(ctx, &victim, landing.outcome);
}

/// How close across the ground the server will put somebody down beside
/// somebody already standing there.
///
/// Wider than two bodies (`PLAYER_HALF_WIDTH` twice, 0.6), because the
/// trouble was never only the collider: two new players of one server
/// were both put down on the spawn column, one inside the other, and the
/// second one's eyes were inside the first one's head -- the whole screen
/// was the back of a black cube (`04_mp_player_head_in_face_full.png` of
/// the night check). A neighbour a whole block off is a person you can
/// see; one 0.7 off is still most of the view. Under a block, so that the
/// next column over always counts as clear.
const PERSONAL_SPACE: f64 = 0.9;

/// How far round the wanted place a free column is looked for. The same
/// reach as `World::OUT_OF_THE_TREES`: a step aside, never another spawn.
const ROOM_BESIDE: i32 = 4;

/// How far up or down from the wanted place a column beside it may stand
/// and still count as "beside": a block and a half is a step a player
/// takes without thinking; more is the top of a trunk or the bottom of a
/// gully, which is a different place rather than the one next door.
const STEP_BESIDE: f64 = 1.5;

/// One placement at a time.
///
/// Two players can be in their handshakes at once -- every connection is
/// its own task -- and each reading the registry before the other is in
/// it is exactly the race that puts them in one spot again, just less
/// often. Choosing and *being seen to have chosen* (written into the
/// player's state) happen under this lock, so the second one to get it
/// sees where the first was put.
static PLACING: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// `wanted`, or the nearest column beside it where nobody else in the
/// world is already standing.
///
/// **Two newcomers used to share one body.** Every first visit and every
/// respawn is put at `World::spawn_point`, which is one column, and
/// nothing looked at who was already on it: the second player of a
/// server woke with their eyes in the first one's head and could see
/// nothing but the inside of it until one of them walked off.
///
/// The ring is walked nearest first, a block at a time, and a column
/// counts only if a player stands on it within `STEP_BESIDE` of the
/// wanted height (`World::standing_height` -- the same question the spawn
/// itself is answered by), so the step aside is never up a trunk or down a
/// cliff. Nobody there is the common case and costs one look at each
/// player; a crowd with no room in four blocks keeps the wanted place,
/// which is no worse than it was.
///
/// Rejected: **spreading arrivals at random round the spawn**. It solves
/// the overlap only usually, and two friends who join together land in
/// arbitrarily different places every time. Rejected too: **pushing
/// overlapping players apart in the tick loop**, which is what a physics
/// engine would do -- the first frames of the world would still be the
/// inside of a head, and the client, which is the one that moves its own
/// body, would be corrected sideways the moment it arrived.
pub(crate) fn beside_other_players(
    ctx: &Arc<Context>,
    wanted: (f64, f64, f64),
    me: primitive_shared::protocol::PlayerId,
) -> (f64, f64, f64) {
    let others: Vec<(f64, f64, f64)> = ctx
        .registry
        .handles()
        .into_iter()
        .filter(|other| other.id != me)
        .map(|other| other.state.lock().unwrap_or_else(|e| e.into_inner()).position)
        .collect();
    let taken = |at: (f64, f64, f64)| {
        others.iter().any(|&(x, y, z)| {
            let (dx, dz) = (x - at.0, z - at.2);
            dx * dx + dz * dz < PERSONAL_SPACE * PERSONAL_SPACE
                && (y - at.1).abs() < f64::from(primitive_shared::geometry::PLAYER_HEIGHT)
        })
    };
    if !taken(wanted) {
        return wanted;
    }
    let (gx, gz) = (wanted.0.floor() as i32, wanted.2.floor() as i32);
    for r in 1..=ROOM_BESIDE {
        for i in -r..=r {
            for (x, z) in [(gx + i, gz - r), (gx + i, gz + r), (gx - r, gz + i), (gx + r, gz + i)] {
                let y = f64::from(ctx.world.standing_height(x, z));
                let at = (ctx.world.wrap().wrap(f64::from(x) + 0.5), y, f64::from(z) + 0.5);
                if (y - wanted.1).abs() <= STEP_BESIDE && !taken(at) {
                    return at;
                }
            }
        }
    }
    wanted
}

/// Moves a player who is already in the registry off anybody they were
/// put down inside, and says where they ended up. See
/// `beside_other_players`; this is its locked half.
pub(crate) fn make_room_for(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    wanted: (f64, f64, f64),
) -> (f64, f64, f64) {
    let _one_at_a_time = PLACING.lock().unwrap_or_else(|e| e.into_inner());
    let placed = beside_other_players(ctx, wanted, handle.id);
    let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
    state.position = placed;
    // The anti-cheat measures the first move from here, not from the
    // spot the player was never really at.
    state.anticheat.reset_to(placed);
    placed
}

/// Puts a dead player back in the world at full health.
pub(crate) fn respawn_player(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>) {
    let spawn = ctx.world.spawn_point();
    let was_at_chest = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.vitals.respawn();
        state.position = primitive_shared::geometry::wide(spawn);
        // Whatever they were rummaging in is a long way away now. Its lid
        // is told below, once this lock is let go of (`tell_chest_lid`
        // takes every player's).
        let was_at_chest = state.open_chest.take();
        // ...and so is whatever they were sitting or lying on. Death woke
        // a sleeper already (a blow does), but a seat was only let go of
        // when the next tick noticed the distance, and until then a fresh
        // spawn was resting on a stool across the map.
        state.sleeping_in = None;
        state.asleep_since = None;
        state.sitting_on = None;
        // ...and the fight is over: a shield that was up when the body fell
        // is not up on the one that got up, and the client, which forgets its
        // arms on a respawn, has nothing to lower it with.
        state.fight = logic::fight::Fighter::default();
        // The anti-cheat has to be told, or the jump from the death site
        // to the spawn point looks exactly like the teleport hack it
        // exists to catch.
        state.anticheat.reset_to(primitive_shared::geometry::wide(spawn));
        was_at_chest
    };
    if let Some(at) = was_at_chest {
        tell_chest_lid(ctx, at);
    }
    // ...and not inside whoever is standing on the spawn: two people who
    // died to one wolf get up side by side, not one in the other's head.
    // After the lock above is let go of, because finding room looks at
    // everybody's state.
    let (x, y, z) = make_room_for(ctx, handle, primitive_shared::geometry::wide(spawn));
    handle.send(ServerMessage::Respawned { x, y, z });
    send_health(handle);
}

/// Grants or withdraws flight for one player.
///
/// **The one place in the server that turns it on**, so there is one
/// place where the three things that have to happen together do:
///
/// * the runtime state, which is what the fall tracker reads;
/// * the anti-cheat, which otherwise starts flagging a player for doing
///   exactly what it was just told they may do;
/// * the client, which is the only side that can actually stop applying
///   gravity.
///
/// Any two of those without the third is a bug with a distinctive shape:
/// forget the anti-cheat and the player is kicked for flying; forget the
/// client and nothing happens at all; forget the state and they take
/// fall damage for hovering.
///
/// Idempotent: granting flight to somebody already flying at the same
/// speed re-sends nothing. That matters because the natural way to write
/// a mod is to assert the state every tick.
///
/// **Behind the `mods` feature, because that is the only thing that
/// calls it.** Nothing in the game grants flight on its own -- there is
/// no `/fly` in `logic::commands` and deliberately so, since whether
/// players may fly is a decision about a particular server rather than
/// about the game. The client's embedded server has mods off (see
/// `primitive_server/Cargo.toml`), so a singleplayer world compiles
/// without this and cannot grant flight, which is the truth about it
/// rather than an oversight.
#[cfg(feature = "mods")]
pub(crate) fn set_flight(
    handle: &Arc<players::PlayerHandle>,
    flying: bool,
    speed: f32,
) -> bool {
    let speed = if speed.is_finite() && speed > 0.0 {
        speed.clamp(1.0, 80.0)
    } else {
        players::DEFAULT_FLY_SPEED
    };
    {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.flying == flying && (!flying || (state.fly_speed - speed).abs() < 0.01) {
            return false;
        }
        state.flying = flying;
        state.fly_speed = speed;
        state.anticheat.set_flying(flying);
        // Whatever height they were at is not a fall they took. Coming
        // *out* of flight starts a new one from here, which is the
        // honest answer -- switching it off over a canyon should hurt.
        state.vitals.clear_fall();
    }
    handle.send(ServerMessage::Flight { enabled: flying, speed });
    true
}

/// Server-authoritative reposition. Reuses `PositionCorrection`, which
/// the client already obeys unconditionally, so no new message type and
/// no new client code path is needed for teleports.
///
/// **`f64` in, as every position is kept** (`PROTOCOL_VERSION`'s
/// fifty-seven): a `/tp` to the far side of an Earth-sized planet is twenty
/// million blocks out, where an `f32` has a gap of two between its
/// neighbours, and the place a player was sent was the even column beside
/// the one asked for. Callers holding an `f32` still pass it.
///
/// **And taken into the world's range on a planet** (`primitive_shared::
/// wrap`), with the lap the anticheat already holds: a `/tp` past the date
/// line is a `/tp` to the place a lap back.
fn teleport(handle: &Arc<players::PlayerHandle>, x: impl Into<f64>, y: impl Into<f64>, z: impl Into<f64>, why: &str) {
    let (x, y, z) = (x.into(), y.into(), z.into());
    let x = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let x = state.anticheat.wrap().wrap(x);
        state.position = (x, y, z);
        // Tell the anti-cheat too, or the jump it just authorised looks
        // exactly like the teleport hack it exists to catch -- and fenced
        // (`AntiCheat::teleported_to`), or the transform already in the
        // socket from where the player was undoes it.
        state.anticheat.teleported_to((x, y, z));
        // And the fall tracker, or being moved downwards -- by `/tp`, by
        // a plugin, or by a rubber-band correction -- arrives as fall
        // damage for a fall that never happened.
        state.vitals.clear_fall();
        x
    };
    handle.send(ServerMessage::PositionCorrection { x, y, z, reason: why.to_string() });
}

/// Reads operator commands from the server's own stdin.
async fn console_loop(ctx: Arc<Context>) {
    // **Read on a thread of its own, not with `tokio::io::stdin`.** Tokio's
    // stdin is a blocking read on the runtime's blocking pool, a read in
    // flight cannot be cancelled, and the runtime waits for its blocking
    // pool when it shuts down: `stop` printed "bye" and the process stayed
    // up until somebody pressed Enter -- five times in six on a test night.
    // A detached thread is not waited for; the process ends under it.
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<std::io::Result<String>>();
    std::thread::Builder::new()
        .name("console".into())
        .spawn(move || {
            use std::io::BufRead;
            for line in std::io::stdin().lock().lines() {
                if tx.send(line).is_err() {
                    return;
                }
            }
        })
        .ok();
    say!(ctx.admin.log, "[server] console ready -- type 'help' for commands");
    loop {
        let line = tokio::select! {
            line = rx.recv() => line.transpose(),
            _ = ctx.shutdown_requested() => break,
        };
        match line {
            Ok(Some(line)) => {
                if line.trim().is_empty() {
                    continue;
                }
                // Kept, not printed: the terminal already shows what was
                // typed, and the log a panel reads would otherwise hold the
                // answers to questions it never saw.
                ctx.admin.log.push(admin::Stream::Out, format!("[console] > {}", line.trim()));
                for reply in run_command(&ctx, &line, commands::Permission::Operator, None) {
                    say!(ctx.admin.log, "[console] {reply}");
                }
            }
            // stdin closed (running detached or piped from /dev/null):
            // that's normal, just stop reading. The server keeps serving.
            Ok(None) => break,
            Err(e) => {
                say!(err ctx.admin.log, "[console] read error: {e}");
                break;
            }
        }
    }
}

// ---- one place events happen ----
//
// There are two extension points -- scripted plugins and native mods --
// and they must not become two lists of events that gradually stop
// agreeing about when a block is broken. So every event goes through
// `fire_event`, which fires both, and `fire_plugin_hook` is what it
// calls for the script half.
//
// The order is plugins first, then mods, and it is arbitrary but fixed:
// what matters is that it is the same order every time, so a veto from
// one and an effect from the other compose the same way on every server.

/// Hands an event to the native mods, if this build has any.
///
/// **A macro rather than a function**, and for one reason: in a build
/// without the `mods` feature the `primitive_modapi` types do not
/// exist, so a function signature that mentioned them could not be
/// written at all. The other arm expands to `true` and never looks at
/// its arguments, so a client's embedded server compiles with no
/// mod API, no `libloading`, and no call sites to edit.
///
/// **No `Context` lock may be held across this.** A mod's handler is
/// allowed to call straight back into the host -- that is what the API
/// is for -- and a handler that asks for a block while the caller holds
/// the world lock is a deadlock in somebody else's code that looks like
/// a hang in ours. See `logic::mods`.
///
/// Expands to `false` if any mod cancelled, on the same convention the
/// plugins use.
///
/// The `wants` check comes first and is the point of the macro's shape:
/// building an `EventData` means borrowing strings and reading state,
/// and none of it should happen for an event nobody subscribed to. The
/// body that builds one is only evaluated if somebody is listening.
#[cfg(feature = "mods")]
macro_rules! notify_mods {
    ($ctx:expr, $event:expr, $data:expr) => {{
        let ctx = $ctx;
        let event = $event;
        let listening = ctx
            .mods
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .wants(event);
        if listening {
            let data = $data;
            // Through the free function, which holds no lock while a mod
            // runs. See `logic::mods` -- this was a method taking
            // `&mut self`, and a method is by construction a lock held
            // across somebody else's code.
            matches!(
                crate::mods::dispatch(ctx, event, &data),
                primitive_modapi::HookResult::Continue
            )
        } else {
            true
        }
    }};
}

#[cfg(not(feature = "mods"))]
#[allow(unused_macros)] // there is nothing to notify in this build
macro_rules! notify_mods {
    ($ctx:expr, $event:expr, $data:expr) => {
        true
    };
}

#[allow(unused_imports)] // ...and so nothing uses it either
pub(crate) use notify_mods;

// ---- the events that have no scripted-plugin counterpart ----
//
// `fire_plugin_hook` above is the path for the events both extension
// points see; these are the ones only a native mod can hear, and there
// is one function per event rather than a general "fire this" for two
// reasons.
//
// **A signature that does not mention `primitive_modapi`.** The client
// embeds this crate with the `mods` feature off, and in that build the
// contract's types do not exist at all -- so a call site that named
// `Event::PlayerHurt` could not be compiled out, it would fail to
// parse. Each of these takes plain numbers and hides the whole of that
// behind a `cfg`, which is why the call sites read the same in both
// builds.
//
// **A name that says what happened.** `notify(ctx, 14, data)` at a call
// site is a number somebody has to go and look up; `player_hurt(...)`
// is not. The cancellable ones return `bool`, and `false` means a mod
// said no -- the same convention `fire_plugin_hook` uses.
//
// None of these may be called with a lock held. That is the one rule of
// this whole subsystem (see `logic::mods`), and it is why every one of
// them is called from a statement of its own with the guard block
// already closed.

/// Builds an `EventData` and hands it to whoever subscribed.
///
/// The one place the contract's types are named. Everything above it
/// takes plain numbers.
#[cfg(feature = "mods")]
fn notify_native(
    ctx: &Arc<Context>,
    event: primitive_modapi::Event,
    data: primitive_modapi::EventData,
) -> bool {
    notify_mods!(ctx, event, data)
}

/// A `BlockPos` from the tuples the rest of this file uses.
#[cfg(feature = "mods")]
fn cell(pos: (i32, i32, i32)) -> primitive_modapi::BlockPos {
    primitive_modapi::BlockPos {
        x: pos.0,
        y: pos.1,
        z: pos.2,
    }
}

/// A blow is about to land on a player. `false` means a mod refused it.
pub(crate) fn player_hurt(
    ctx: &Arc<Context>,
    player: PlayerId,
    damage: f32,
    cause: &str,
) -> bool {
    #[cfg(feature = "mods")]
    {
        let data = primitive_modapi::EventData {
            player,
            float: damage,
            text: primitive_modapi::Str::borrow(cause),
            ..Default::default()
        };
        if !notify_native(ctx, primitive_modapi::Event::PlayerHurt, data) {
            return false;
        }
    }
    // The rules hear the blow the mods let through, from this same call --
    // in every build, so outside the `cfg` above.
    game::rules::hurt(ctx, player, damage, cause);
    true
}

/// Health went back up, by however much.
pub(crate) fn player_healed(ctx: &Arc<Context>, player: PlayerId, amount: f32) {
    #[cfg(feature = "mods")]
    {
        let data = primitive_modapi::EventData {
            player,
            float: amount,
            ..Default::default()
        };
        let _ = notify_native(ctx, primitive_modapi::Event::PlayerHealed, data);
    }
    #[cfg(not(feature = "mods"))]
    let _ = (ctx, player, amount);
}

/// Somebody is about to eat something. `false` means a mod refused.
pub(crate) fn player_ate(
    ctx: &Arc<Context>,
    player: PlayerId,
    block: primitive_shared::types::BlockId,
    slot: usize,
) -> bool {
    #[cfg(feature = "mods")]
    {
        let data = primitive_modapi::EventData {
            player,
            block,
            slot: slot as u32,
            ..Default::default()
        };
        notify_native(ctx, primitive_modapi::Event::PlayerAte, data)
    }
    #[cfg(not(feature = "mods"))]
    {
        let _ = (ctx, player, block, slot);
        true
    }
}

/// A head went under, or came back up.
pub(crate) fn player_water_line(
    ctx: &Arc<Context>,
    player: PlayerId,
    at: (i32, i32, i32),
    entered: bool,
) {
    #[cfg(feature = "mods")]
    {
        let data = primitive_modapi::EventData {
            player,
            pos: cell(at),
            ..Default::default()
        };
        let event = if entered {
            primitive_modapi::Event::PlayerEnteredWater
        } else {
            primitive_modapi::Event::PlayerLeftWater
        };
        let _ = notify_native(ctx, event, data);
    }
    #[cfg(not(feature = "mods"))]
    let _ = (ctx, player, at, entered);
}

/// The selected hotbar slot moved.
pub(crate) fn held_slot_changed(
    ctx: &Arc<Context>,
    player: PlayerId,
    slot: usize,
    block: Option<primitive_shared::types::BlockId>,
) {
    #[cfg(feature = "mods")]
    {
        let data = primitive_modapi::EventData {
            player,
            slot: slot as u32,
            block: block.unwrap_or(0),
            ..Default::default()
        };
        let _ = notify_native(ctx, primitive_modapi::Event::HeldSlotChanged, data);
    }
    #[cfg(not(feature = "mods"))]
    let _ = (ctx, player, slot, block);
}

/// A tree is about to come down. `false` means a mod refused, and it
/// stays standing.
pub(crate) fn tree_felled(
    ctx: &Arc<Context>,
    player: PlayerId,
    at: (i32, i32, i32),
    cells: u32,
) -> bool {
    #[cfg(feature = "mods")]
    {
        let data = primitive_modapi::EventData {
            player,
            pos: cell(at),
            count: cells,
            ..Default::default()
        };
        notify_native(ctx, primitive_modapi::Event::TreeFelled, data)
    }
    #[cfg(not(feature = "mods"))]
    {
        let _ = (ctx, player, at, cells);
        true
    }
}

/// A stack came off the ground.
/// **A hand reaching for one thing**: the drop or the stuck arrow `entity`
/// that the player is looking at (`ClientMessage::PickUp`).
///
/// Measured from the server's own copy of the eye to the thing, at a hand's
/// reach to a block (`combat::block_within_reach`) -- the crosshair's own
/// reach, so nothing the crosshair offers is refused and nothing past it is
/// taken. What the pack has no room for stays where it lay; a thing somebody
/// else took first is simply not there. Whatever went in is said to
/// everybody near (`ServerMessage::PickedUp`), for the sound.
///
/// **There is no other way onto a pack from the ground.** Walking within a
/// step and a half of a drop used to take it -- and an arrow out of a tree,
/// and the sticks a player had thrown down by a firepit the moment they
/// shifted their feet -- so that a field crossed was a field gathered. A
/// person bends down for a thing they want; the rest stays on the ground.
pub(crate) fn pick_up(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, entity: primitive_shared::protocol::EntityId) {
    use primitive_shared::protocol::{entity_source, EntitySource};
    let (eye, dead) = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let feet = state.position;
        ((feet.0, feet.1 + f64::from(primitive_shared::geometry::EYE_HEIGHT), feet.2), state.vitals.is_dead())
    };
    if dead {
        return;
    }
    let reachable = |at: (f64, f64, f64)| primitive_shared::combat::block_within_reach(eye, at);
    let taken = match entity_source(entity) {
        Some(EntitySource::Item) => {
            // The items, then the pack: the order the step takes them in, and
            // never both across anything that could call a mod.
            let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
            if !items.position_of(entity).is_some_and(reachable) {
                return;
            }
            let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            items.pick_up(entity, |block, count, damage| {
                // `add_worn`, not `add`: picking a thing up must not change
                // any fact about it, and wear is a fact about it.
                count - state.inventory.add_worn(block, count, damage)
            })
        }
        Some(EntitySource::Arrow) => {
            let mut arrows = ctx.arrows.lock().unwrap_or_else(|e| e.into_inner());
            // By its point, or -- a spear standing a block up out of the
            // turf -- by the haft the hand closes on (`stands_out_at`).
            let haft = arrows.stands_out_at(entity);
            let Some((block, at)) = arrows.stuck(entity).filter(|&(_, at)| reachable(at) || haft.is_some_and(reachable)) else {
                return;
            };
            let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            // `add_worn`, as for anything picked up: a knife pulled out of a
            // trunk comes out as worn as it went in.
            if state.inventory.add_worn(block, 1, arrows.stuck_wear(entity)) > 0 {
                return; // no room: it stays in the tree
            }
            arrows.pull_out(entity);
            Some(items::Taken { block, count: 1, at })
        }
        _ => None,
    };
    let Some(taken) = taken.filter(|taken| taken.count > 0) else {
        return;
    };
    handle.state.lock().unwrap_or_else(|e| e.into_inner()).inventory_dirty = true;
    send_inventory(handle);
    logic::fight::broadcast_near(ctx, taken.at, ServerMessage::PickedUp { by: handle.id, block: taken.block, at: taken.at });
    item_picked_up(ctx, handle.id, taken.block, taken.count);
}

/// **Whether a plant broken by a hand goes straight into the pack** rather
/// than onto the ground: a crop, reaped. Wheat, millet and cotton at every
/// stage a hand can take them, wild wheat, and a bush or a cloudberry picked
/// of its berries.
///
/// A field reaped used to be a field of sheaves on the ground, each to be
/// walked over -- and with walking over gone, each to be bent for: forty
/// stalks of wheat would be eighty gestures for one. A reaper's free hand
/// gathers the stalks the other hand cuts, which is what a harvest is. A
/// full pack still lets them fall where they were cut.
pub(crate) fn reaped_into_the_pack(broken: primitive_shared::types::BlockId) -> bool {
    use primitive_shared::types as t;
    matches!(
        t::block_kind(broken),
        t::BLOCK_WHEAT
            | t::BLOCK_WHEAT_RIPE
            | t::BLOCK_WILD_WHEAT
            | t::BLOCK_MILLET_PLANT
            | t::BLOCK_MILLET_RIPE
            | t::BLOCK_COTTON_PLANT
            | t::BLOCK_COTTON_RIPE
            | t::BLOCK_BERRY_BUSH
            | t::BLOCK_CLOUDBERRY
    )
}

/// Takes what a reaped plant just dropped -- the stacks `dropped`, which
/// `spawn_block_drop` answered (`Items::take_these`) -- into the reaper's
/// pack, and says it as a pick-up where the plant stood. See
/// `reaped_into_the_pack`.
pub(crate) fn gather_the_harvest(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    dropped: &[primitive_shared::protocol::EntityId],
    at: (i32, i32, i32),
) {
    let taken = {
        let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        items.take_these(dropped, |block, count, damage| count - state.inventory.add_worn(block, count, damage))
    };
    let Some(&(first, _)) = taken.first() else {
        return;
    };
    handle.state.lock().unwrap_or_else(|e| e.into_inner()).inventory_dirty = true;
    send_inventory(handle);
    let middle = (f64::from(at.0) + 0.5, f64::from(at.1) + 0.5, f64::from(at.2) + 0.5);
    logic::fight::broadcast_near(ctx, middle, ServerMessage::PickedUp { by: handle.id, block: first, at: middle });
    for (block, count) in taken {
        item_picked_up(ctx, handle.id, block, count);
    }
}

pub(crate) fn item_picked_up(
    ctx: &Arc<Context>,
    player: PlayerId,
    block: primitive_shared::types::BlockId,
    count: u32,
) {
    #[cfg(feature = "mods")]
    {
        let data = primitive_modapi::EventData {
            player,
            block,
            count,
            ..Default::default()
        };
        let _ = notify_native(ctx, primitive_modapi::Event::ItemPickedUp, data);
    }
    #[cfg(not(feature = "mods"))]
    let _ = (ctx, player, block, count);
}

/// A stack is about to be thrown down. `false` means a mod refused.
pub(crate) fn item_dropped(
    ctx: &Arc<Context>,
    player: PlayerId,
    block: primitive_shared::types::BlockId,
    count: u32,
) -> bool {
    #[cfg(feature = "mods")]
    {
        let data = primitive_modapi::EventData {
            player,
            block,
            count,
            ..Default::default()
        };
        notify_native(ctx, primitive_modapi::Event::ItemDropped, data)
    }
    #[cfg(not(feature = "mods"))]
    {
        let _ = (ctx, player, block, count);
        true
    }
}

/// A tool wore out in somebody's hands.
pub(crate) fn tool_broke(
    ctx: &Arc<Context>,
    player: PlayerId,
    block: primitive_shared::types::BlockId,
    slot: usize,
) {
    #[cfg(feature = "mods")]
    {
        let data = primitive_modapi::EventData {
            player,
            block,
            slot: slot as u32,
            ..Default::default()
        };
        let _ = notify_native(ctx, primitive_modapi::Event::ToolBroke, data);
    }
    #[cfg(not(feature = "mods"))]
    let _ = (ctx, player, block, slot);
}

/// Somebody is opening a container. `false` means a mod refused, which
/// is a lock.
pub(crate) fn container_opened(
    ctx: &Arc<Context>,
    player: PlayerId,
    at: (i32, i32, i32),
    block: primitive_shared::types::BlockId,
) -> bool {
    #[cfg(feature = "mods")]
    {
        let data = primitive_modapi::EventData {
            player,
            pos: cell(at),
            block,
            ..Default::default()
        };
        notify_native(ctx, primitive_modapi::Event::ContainerOpened, data)
    }
    #[cfg(not(feature = "mods"))]
    {
        let _ = (ctx, player, at, block);
        true
    }
}

/// ...and closed it, or was made to.
pub(crate) fn container_closed(ctx: &Arc<Context>, player: PlayerId, at: (i32, i32, i32)) {
    #[cfg(feature = "mods")]
    {
        let data = primitive_modapi::EventData {
            player,
            pos: cell(at),
            ..Default::default()
        };
        let _ = notify_native(ctx, primitive_modapi::Event::ContainerClosed, data);
    }
    #[cfg(not(feature = "mods"))]
    let _ = (ctx, player, at);
}

/// A hearth finished a batch.
pub(crate) fn smelting_finished(ctx: &Arc<Context>, at: (i32, i32, i32)) {
    #[cfg(feature = "mods")]
    {
        let data = primitive_modapi::EventData {
            pos: cell(at),
            ..Default::default()
        };
        let _ = notify_native(ctx, primitive_modapi::Event::SmeltingFinished, data);
    }
    #[cfg(not(feature = "mods"))]
    let _ = (ctx, at);
}

/// Something grew.
pub(crate) fn growth_step(
    ctx: &Arc<Context>,
    at: (i32, i32, i32),
    block: primitive_shared::types::BlockId,
) {
    #[cfg(feature = "mods")]
    {
        let data = primitive_modapi::EventData {
            pos: cell(at),
            block,
            ..Default::default()
        };
        let _ = notify_native(ctx, primitive_modapi::Event::GrowthStep, data);
    }
    #[cfg(not(feature = "mods"))]
    let _ = (ctx, at, block);
}

/// Winds the world forward to dawn and wakes everybody.
///
/// **The hours are lived rather than skipped**, and that is the whole
/// design of this function. A night that cost nothing would make a bed
/// the answer to hunger, to thirst and to the cold -- lie down at dusk,
/// stand up fed. So the clock jumps, and every meter that would have
/// moved during those hours is moved by hand: hunger and thirst by the
/// idle rate, tiredness *down* by what the bed is worth.
///
/// Dawn rather than a fixed number of hours, because what a player wants
/// from a bed is the morning; and forward only -- a player who lies down
/// at breakfast sleeps a whole day round to the next dawn, which is
/// silly of them and is what they asked for.
///
/// **Morning wakes a sleeper and leaves them lying there.** It used to
/// stand everybody up, and with the night passing the tick after the one
/// player in a singleplayer world lay down, that was the whole of sleep as
/// a player met it: click the bed, be on your feet at dawn, having watched
/// the sun jump. Now the eyes open in bed -- `ServerMessage::Asleep` goes
/// false and the posture stays lying -- and the player gets up when they
/// press something (`ClientMessage::StandUp`).
fn sleep_through_to_dawn(ctx: &Arc<Context>, handles: &[Arc<players::PlayerHandle>]) {
    sleep_until(ctx, handles, DAWN, &[]);
}

/// When morning is, as a fraction of the day. A quarter: midnight is zero
/// and noon is a half, so this is six in the morning -- the hour the light
/// comes back (see the client's `sky`).
const DAWN: f32 = 0.25;

/// **The night passes -- unless it finds somebody first.** What the tick
/// loop calls when everybody is asleep, in front of `sleep_through_to_dawn`.
///
/// Each sleeper's bed is asked what the night would have made of it
/// (`animals::found_asleep_odds`: a fire near it or a shut door is never
/// found, a lean-to a quarter of the time, the open a half) and the animals
/// roll it (`Animals::find_the_sleeper`), which puts the pack down if it
/// comes. Only after dark: a day slept through is a day, and the wolves are
/// few and fed in it.
///
/// If nobody is found the night passes to dawn exactly as it always has. If
/// somebody is, **the clock stops halfway to dawn** -- the hour they came --
/// and everything up to it is charged as a night is; the found are stood
/// up, told (`Notice::WokenByWolves`), and the pack is already running in. Everybody else sleeps on: the night will pass for them when the
/// found are back in bed, if they get back to it.
///
/// Halfway, and not a random hour, because the hour is not a decision
/// anybody can make and a number nobody can see does not need to vary; and
/// not *at once*, because a night that woke you the moment your eyes shut
/// would read as the bed refusing you rather than as something finding you
/// in the dark.
fn pass_the_night(ctx: &Arc<Context>, handles: &[Arc<players::PlayerHandle>]) {
    let now = ctx.clock.time_of_day();
    if !logic::animals::is_night(now) {
        sleep_through_to_dawn(ctx, handles);
        return;
    }
    // Where each sleeper lies and how exposed it is. Each player's own lock
    // is taken and let go of again before the world is walked, and the
    // animals are asked afterwards, so no player lock is ever held across
    // the animals' one.
    //
    // **The room round the bed is looked at now, not remembered.** It used
    // to be `surroundings`, which is the periodic survey and is up to
    // `comfort::SURVEY_SECONDS` -- four seconds -- old, while the night is
    // judged `body::NIGHT_PASSES_AFTER_SECONDS` -- two and a half -- after
    // the eyes close. A player who walked in, shut the door behind them and
    // clicked the bed was therefore as likely as not judged on the reading
    // taken while they were still standing outside it, and the wolves came
    // through a wall: a shut door is the dearest answer to the night there
    // is (`animals::found_asleep_odds`) and it has to be read, not recalled.
    // One flood fill per sleeper per night, and the reading is kept, so the
    // night's other question -- whether this was a night at home
    // (`comfort::rests_at_home`) -- is answered off the same one.
    let mut asked: Vec<(PlayerId, (f32, f32, f32), f32)> = Vec::new();
    for handle in handles {
        let Some(at) = ({
            let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            state
                .sleeping_in
                .map(|_| primitive_shared::geometry::narrow(state.position))
        }) else {
            continue;
        };
        let feet = (at.0.floor() as i32, at.1.floor() as i32, at.2.floor() as i32);
        let place = primitive_shared::comfort::survey(
            |x, y, z| ctx.world.cached_block(x, y, z),
            feet,
        );
        {
            let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            state.surroundings = place;
            state.since_survey = 0.0;
        }
        asked.push((handle.id, at, place.enclosure));
    }
    let mut found: Vec<PlayerId> = Vec::new();
    {
        let mut animals = ctx.animals.lock().unwrap_or_else(|e| e.into_inner());
        for (who, at, enclosure) in asked {
            let fire = logic::animals::fire_keeps_the_night_off(&*ctx.world, at);
            let odds = primitive_shared::animals::found_asleep_odds(enclosure, fire);
            if !animals.find_the_sleeper(&*ctx.world, at, odds).is_empty() {
                found.push(who);
            }
        }
    }
    if found.is_empty() {
        sleep_through_to_dawn(ctx, handles);
        return;
    }
    let ahead = (DAWN - now).rem_euclid(1.0);
    sleep_until(ctx, handles, (now + ahead * 0.5).rem_euclid(1.0), &found);
}

/// Winds the clock to `until`, charging every sleeper for the hours, and
/// wakes them -- all of them into the morning when `found` is empty, and
/// only the `found` (onto their feet, with the notice) when it is not. See
/// `pass_the_night` for why the two are one function: the hours up to the
/// wolves are billed exactly as the hours up to dawn are.
fn sleep_until(ctx: &Arc<Context>, handles: &[Arc<players::PlayerHandle>], until: f32, found: &[PlayerId]) {
    let now = ctx.clock.time_of_day();
    // How far forward, never backwards and never zero: a player who
    // lies down exactly at dawn sleeps the day round rather than
    // finding the clock refusing to move.
    let ahead = (until - now).rem_euclid(1.0);
    let seconds = ahead * ctx.clock.day_length_seconds();
    ctx.clock.set_time_of_day(until);
    // A night cut short is not a morning: nobody else wakes, nobody is
    // told they slept well, and no lean-to falls in.
    let morning = found.is_empty();

    for handle in handles {
        // **The new hour first, and to this player's own queue.** The
        // periodic sync is up to a couple of seconds away, and the client
        // lifts its dark screen when it is told it is awake: a morning
        // sent after the waking would be a night sky the player opens
        // their eyes on, snapping to day a moment later. One queue keeps
        // the order; a broadcast is a second path to race this one.
        handle.send(ctx.clock.sync());
        let woken = found.contains(&handle.id);
        let outcome = {
            let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            // Awake, and still in the bed -- see the note above. Or, on a
            // night cut short, asleep still unless it was them it found.
            if morning || woken {
                state.asleep_since = None;
            }
            let rest = state
                .sleeping_in
                .and_then(|at| ctx.world.cached_block(at.0, at.1, at.2))
                .and_then(primitive_shared::body::Rest::of)
                .unwrap_or(primitive_shared::body::Rest::Straw);
            // The night's tiredness, all at once and down to what this
            // sort of bed leaves behind.
            let floor = 1.0 - rest.recovery();
            state.vitals.rest(seconds, primitive_shared::body::SLEEP_RECOVERY_PER_SECOND, floor);
            // ...and the night's hunger and thirst, at the resting
            // rate. A sleeping body is the cheapest a body gets and it
            // is not free.
            // The stages are counted in the world's days, as in the tick.
            state.vitals.set_day_length(ctx.clock.day_length_seconds());
            let hunger = state.vitals.digest(survival::Effort::IDLE, seconds);
            let thirst = state
                .vitals
                .drink_down(primitive_shared::body::Exertion::RESTING, seconds);
            // **A night at home** -- a bed, a shut room, a fire lit beside it
            // (`comfort::rests_at_home`) -- keeps the next half day's hunger
            // down, and it is said. After the night's own hunger, so the
            // night is not billed at the rested rate: the reward is the day
            // ahead. The place is the last survey, taken while lying in the
            // bed or on the way to it (`SURVEY_SECONDS`).
            if morning && state.sleeping_in.is_some() && primitive_shared::comfort::rests_at_home(&state.surroundings) {
                state.vitals.rest_at_home();
                handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::SleptAtHome });
            }
            // **Whatever the night did, reported as it happened.** Both
            // outcomes used to be thrown away and "changed" sent in their
            // place, so a night that starved a sleeper to death marked
            // them dead on the server and told nobody: no death screen,
            // health at nothing, and -- because a dead body takes no more
            // damage -- a player who could no longer be hurt by anything.
            // A player reported exactly that: lay down, felt a blow, and
            // woke immortal at zero health.
            let died = |outcome: &survival::Outcome| matches!(outcome, survival::Outcome::Died { .. });
            if died(&hunger) {
                hunger
            } else if died(&thirst) {
                thirst
            } else {
                survival::Outcome::Changed
            }
        };
        // **A body the night killed is taken out of the bed; a living one
        // is not.** Death lets go of a seat and not of a bed (a blow wakes
        // a sleeper first, so it never had to), and a night that starves
        // somebody strikes nothing -- so without this the corpse would be
        // drawn lying in the bed on every other screen until the respawn,
        // and the bed would turn the next player away.
        if matches!(outcome, survival::Outcome::Died { .. }) {
            stand_up(ctx, handle, None);
        } else if woken {
            // **On their feet, and told why.** Stood up rather than left
            // lying, because what woke them is running at the bed and a
            // player who had to press a key to get up first would lose the
            // two seconds the pack was put down far enough off to give.
            stand_up(ctx, handle, None);
            handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::WokenByWolves });
        } else if morning {
            // No line in the chat: "you wake at first light" was English
            // on every screen. The client says it, in the player's
            // language, once the dark has lifted.
            send_asleep(handle);
            // ...and a lean-to slept in falls in with the morning.
            collapse_lean_to(ctx, handle);
        }
        send_body(handle);
        report_vitals(ctx, handle, outcome);
    }
}

/// **A lean-to slept in falls in at dawn** (`types::BLOCK_LEAN_TO`), and the
/// sleeper wakes beside a heap of what is left of it (`LEAN_TO_REMAINS`).
///
/// **At the morning the night passed, not when the sleeper gets up.** Waiting
/// for the gesture would make a lean-to that lasts as long as its sleeper
/// stays lying in it -- a player who never stands up would keep the roof for
/// the day -- and the price is the night, which has been paid by now. The
/// sleeper is stood up first, out of cells that are about to be nothing.
///
/// Rejected: *a lean-to that wears out over nights*, a count of three or
/// five. It is a number nobody could see in a heap of leaves, and "one
/// night" is a rule a player plans a trip around.
fn collapse_lean_to(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>) {
    use primitive_shared::types::{BLOCK_AIR, LEAN_TO_REMAINS};
    let Some(key) = handle.state.lock().unwrap_or_else(|e| e.into_inner()).sleeping_in else {
        return;
    };
    let Some(anchor) = ctx.world.cached_block(key.0, key.1, key.2).filter(|&b| primitive_shared::lean_to::is_lean_to(b)) else {
        return;
    };
    // All fifteen cells that are still this hut, not the bed's two: the walls
    // and the roof fall in with the bed they were over.
    let cells: Vec<(i32, i32, i32)> = primitive_shared::lean_to::cells(
        primitive_shared::lean_to::anchor(key, anchor),
        primitive_shared::types::block_facing(anchor),
    )
    .into_iter()
    .filter(|&(cell, shape)| ctx.world.cached_block(cell.0, cell.1, cell.2) == Some(shape))
    .map(|(cell, _)| cell)
    .collect();
    stand_up(ctx, handle, None);
    for &cell in &cells {
        if !ctx.world.set_block(cell.0, cell.1, cell.2, BLOCK_AIR) {
            continue;
        }
        ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
        broadcast_block(ctx, cell, BLOCK_AIR);
        ctx.falling.lock().unwrap_or_else(|e| e.into_inner()).on_block_changed(cell.0, cell.1, cell.2);
        notify_mechanics(ctx, cell.0, cell.1, cell.2);
    }
    let centre = (key.0 as f32 + 0.5, key.1 as f32 + 0.5, key.2 as f32 + 0.5);
    let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
    for (block, count) in LEAN_TO_REMAINS {
        items.spawn(block, count, primitive_shared::geometry::wide(centre), (0.0, 0.0, 0.0), None, Instant::now());
    }
}

/// Whether the night may pass now: everybody on the server is asleep, and
/// has been for long enough that their screen is already dark.
///
/// **Everybody, and for a while.** Everybody is the old rule and is kept --
/// one sleeper on a server of five does not decide the hour for the other
/// four, and a sleeper whose friends are awake simply lies there resting,
/// on a black screen that says why the night is not passing. *For a while*
/// is the new half, and it is `body::NIGHT_PASSES_AFTER_SECONDS`: the clock
/// used to jump on the first tick everybody was in bed, which in
/// singleplayer is the tick after lying down, in front of eyes that had not
/// had time to close.
///
/// Rejected: the client asking for the night once its fade has finished.
/// It is one message fewer to trust the other way -- but a server that
/// waited for word from every client would be a server one stalled client
/// can keep in the dark for ever, and a modified one could ask on the first
/// frame. The fade's length is a rule both sides already share.
fn night_may_pass(handles: &[Arc<players::PlayerHandle>]) -> bool {
    let wait = std::time::Duration::from_secs_f32(primitive_shared::body::NIGHT_PASSES_AFTER_SECONDS);
    !handles.is_empty()
        && handles.iter().all(|h| {
            h.state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .asleep_since
                .is_some_and(|since| since.elapsed() >= wait)
        })
}

/// A player lies down on a bed or a heap of straw.
///
/// **What sleep is here, and what it deliberately is not.** It is not a
/// cutscene and it is not a skip button: the player lies down, the
/// server stops taking their movement (see `ServerMessage::Asleep`),
/// and tiredness drains at `body::SLEEP_RECOVERY_PER_SECOND` while they
/// lie there. If *everybody* on the server is asleep, the clock is
/// wound forward to dawn -- and the hours it skipped are charged for:
/// hunger, thirst and the body's own drift all advance as if they had
/// been lived through, because a night that fed you would make sleeping
/// the answer to hunger.
///
/// Refused with a reason rather than in silence in three cases: standing
/// too far from the bed to be on it, being in danger, and already being
/// asleep. The middle one is the interesting one -- sleeping through a
/// wolf is not a mechanic anybody wants to discover the morning after.
fn lie_down(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    at: (i32, i32, i32),
    rest: primitive_shared::body::Rest,
) {
    let block = ctx.world.cached_block(at.0, at.1, at.2).unwrap_or(0);
    let key = bed_key(ctx, at, block);
    // **The same gesture gets you up again**, which is why this is a
    // toggle rather than a refusal -- and it is the same bed from either
    // end, because the state names the bed by its key and not by the half
    // that was clicked.
    {
        let already = {
            let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            state.sleeping_in == Some(key)
        };
        if already {
            // Silently: the player pressed the key and saw themselves stand.
            // A chat line saying so was the game narrating its own
            // animation, which is noise in a chat, not news.
            stand_up(ctx, handle, None);
            return;
        }
    }

    let refusal = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.sleeping_in.is_some() {
            Some(primitive_shared::notice::Notice::AlreadyAsleep)
        } else if state.vitals.last_blow_elapsed() < HURT_RECENTLY_SECS {
            // Being hit is the one thing that must stop this, and the
            // check is "were you hit *recently*" rather than "is
            // something near you": the server would otherwise have to
            // scan for animals, and a scan that says "no" the instant
            // before a boar arrives is a scan that bought nothing.
            //
            // **Struck, and only struck** (`survival::Harm::Blow`). This
            // read `last_damage_elapsed`, which every path that took health
            // set -- so the hungry, the parched, the frozen, the sunstruck
            // and the poisoned were all told "you cannot sleep while
            // something is hurting you" and went looking for the something.
            // Four of the five now say what is actually wrong; the fifth,
            // bad water, is a thing you can sleep off and no longer keeps
            // anybody up at all.
            Some(primitive_shared::notice::Notice::HurtCannotSleep)
        } else if state.vitals.exposed_to_death() {
            // **The blizzard and the salt flat**, on the same argument the
            // empty stomach below gets: past `body::FREEZING` the cold is
            // taking health every second, the night is charged in one step,
            // and a player who lies down there is a player who wakes up
            // dead. Refusing turns it into the decision it should be --
            // light a fire, shut the door, put the wool on. Asked of the
            // body's own temperature rather than of a damage clock, because
            // the cold is a state and not an event: a clock would let a
            // freezing player into bed in the gap between two ticks of it.
            let cold = state.vitals.temperature() < primitive_shared::body::FREEZING;
            Some(if cold {
                primitive_shared::notice::Notice::TooColdToSleep
            } else {
                primitive_shared::notice::Notice::TooHotToSleep
            })
        } else if state.vitals.nourishment() <= 0.0 {
            // **An empty stomach or an empty waterskin keeps you up.**
            // The night's hunger and thirst are charged all at once when
            // everybody sleeps (`sleep_through_to_dawn`), and a body that
            // is already starving takes that as damage in one step: the
            // player lies down and is dead by the time the screen goes
            // dark. Refusing with a reason turns it into the decision it
            // should be -- eat first, or stay up.
            Some(primitive_shared::notice::Notice::TooHungryToSleep)
        } else if state.vitals.hydration() <= 0.0 {
            Some(primitive_shared::notice::Notice::TooThirstyToSleep)
        } else {
            None
        }
    };
    // ...and one body to a bed. Two players lying down from its two ends
    // were put in the same place, one inside the other.
    let taken = || {
        ctx.registry.handles().iter().any(|other| {
            other.id != handle.id
                && other.state.lock().unwrap_or_else(|e| e.into_inner()).sleeping_in == Some(key)
        })
    };
    let refusal = refusal.or_else(|| taken().then_some(primitive_shared::notice::Notice::BedTaken));
    if let Some(what) = refusal {
        handle.send(ServerMessage::Notice { what });
        return;
    }

    let player_yaw = handle.state.lock().unwrap_or_else(|e| e.into_inner()).yaw;
    let (place, yaw) = lying_place(ctx, &bed_cells(ctx, key), player_yaw);
    {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.sleeping_in = Some(key);
        // The moment the eyes close, which the night waits on: see
        // `night_may_pass`.
        state.asleep_since = Some(std::time::Instant::now());
        state.sitting_on = None;
        // On the bed rather than beside it, so a sleeper is where the
        // bed is on every other player's screen -- across the middle of
        // it, lying the way it runs (the snapshot's yaw; see
        // `protocol::Posture`).
        state.position = primitive_shared::geometry::wide(place);
        state.yaw = yaw;
        state.anticheat.reset_to(primitive_shared::geometry::wide(place));
    }
    send_asleep(handle);
    handle.send(ServerMessage::Posture {
        posture: primitive_shared::protocol::Posture::Lying,
        at: Some(primitive_shared::geometry::wide(place)),
        yaw,
    });
    let _ = rest;
    game::rules::slept(ctx, handle, at);
}

/// Swings a door: both halves, open if they were shut and shut if they were
/// open, told to everyone who can see either.
///
/// **The client has already done it**, on its own screen, the moment the
/// player clicked (`primitive_client`'s `swing_door_locally`): a door that
/// waited a round trip to move would be a door that sticks on every server
/// further than the next room. This is the authority it predicted, and what
/// it broadcasts is what every client -- the swinger's included -- ends up
/// showing.
///
/// Only the half that is the clicked half's partner goes with it, so a lone
/// half an edit left behind swings alone rather than taking a stranger's
/// door along. Nobody standing in the doorway stops it: a door swung into a
/// player is a door the player is pushed out of the way of, which the
/// collider already does for anything that appears round a body.
///
/// **Both halves are swung only over what was read, and together**
/// (`World::replace_blocks`), and the answer says whether they were. They
/// were two plain writes, and a break landing between the swing's read and
/// its writes took the door, dropped it, and then had both halves written
/// back over the air, swung: a door on the ground and the same door in the
/// frame. A swing that finds the door changed swings nothing, and its
/// caller puts the swinger's screen back (`unswing_door`).
pub(crate) fn swing_door(ctx: &Arc<Context>, at: (i32, i32, i32), block: primitive_shared::types::BlockId) -> bool {
    use primitive_shared::types::{door_partner, door_swung};
    let mut cells = vec![(at, block, door_swung(block))];
    if let Some((other, expected)) = door_partner(at, block) {
        if ctx.world.cached_block(other.0, other.1, other.2) == Some(expected) {
            cells.push((other, expected, door_swung(expected)));
        }
    }
    if !ctx.world.replace_blocks(&cells) {
        return false;
    }
    for (cell, _, swung) in cells {
        broadcast_block(ctx, cell, swung);
        notify_mechanics(ctx, cell.0, cell.1, cell.2);
    }
    true
}

/// Tells one player how a door they could not reach really hangs, both
/// halves: the correction for a swing their client predicted and the
/// server refused. Nothing for a cell that is not a door.
fn unswing_door(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, at: (i32, i32, i32)) {
    let Some(block) = ctx.world.cached_block(at.0, at.1, at.2) else {
        return;
    };
    if !primitive_shared::types::is_door(block) {
        return;
    }
    let mut cells = vec![(at, block)];
    if let Some((other, _)) = primitive_shared::types::door_partner(at, block) {
        if let Some(there) = ctx.world.cached_block(other.0, other.1, other.2) {
            cells.push((other, there));
        }
    }
    for ((x, y, z), block_id) in cells {
        handle.send(ServerMessage::BlockUpdate(BlockChange { global_x: x, global_y: y, global_z: z, block_id }));
    }
}

/// The cell a bed is known by, whichever half was clicked: its head, or
/// the cell itself for a heap of straw or for a lone half an older save
/// left behind.
///
/// **One name per bed**, so that clicking the foot of the bed you are
/// asleep in gets you up (the toggle compares cells), a bed broken at its
/// foot is noticed by a sleeper named at its head, and two players cannot
/// lie down in one bed from its two ends.
fn bed_key(
    ctx: &Arc<Context>,
    at: (i32, i32, i32),
    block: primitive_shared::types::BlockId,
) -> (i32, i32, i32) {
    // **A lean-to is known by its middle**, whichever of its fifteen cells was
    // clicked: its walls and its roof are no bed (`types::is_bed`), and a
    // sleeper named by the wall they clicked would be laid in the wall. The
    // middle is the head of the bed it is, so what follows is the bed's.
    if primitive_shared::lean_to::is_lean_to(block) {
        let anchor = primitive_shared::lean_to::anchor(at, block);
        if ctx.world.cached_block(anchor.0, anchor.1, anchor.2).is_some_and(primitive_shared::lean_to::is_anchor) {
            return anchor;
        }
    }
    match primitive_shared::types::bed_partner(at, block) {
        Some((head, expected))
            if !primitive_shared::types::is_bed_head(block)
                && ctx.world.cached_block(head.0, head.1, head.2) == Some(expected) =>
        {
            head
        }
        _ => at,
    }
}

/// The cells of the bed a key names, head first: two for a whole bed,
/// one for anything else.
fn bed_cells(ctx: &Arc<Context>, key: (i32, i32, i32)) -> Vec<(i32, i32, i32)> {
    let block = ctx.world.cached_block(key.0, key.1, key.2).unwrap_or(0);
    match primitive_shared::types::bed_partner(key, block) {
        Some((foot, expected))
            if primitive_shared::types::is_bed_head(block)
                && ctx.world.cached_block(foot.0, foot.1, foot.2) == Some(expected) =>
        {
            vec![key, foot]
        }
        _ => vec![key],
    }
}

/// Where a body lies on a bed, and which way its head points.
///
/// Across the seam of a whole bed, head toward the head half: the body is
/// two cells long and lies in both. On one cell -- a lone half an older
/// save left behind, a pallet of straw from before it was two cells among
/// them -- the middle of it, head behind the way it faces. Anything else a
/// body can lie on is laid the way the player was facing, turned to the
/// nearest side, because a body lying across a diagonal of its cell would
/// hang out of two corners.
/// How far a thing that stands at `cell` is lowered onto the lip under it
/// (`geometry::standing_rest`), read off the world: the seat and the
/// mattress go down with the stool and the bed, or a sitter sits a quarter
/// over the seat drawn under them.
fn standing_rest_at(ctx: &Arc<Context>, cell: (i32, i32, i32), block: primitive_shared::types::BlockId) -> f32 {
    primitive_shared::geometry::standing_rest(block, |dx, dy, dz| {
        ctx.world.cached_block(cell.0 + dx, cell.1 + dy, cell.2 + dz).unwrap_or(primitive_shared::types::BLOCK_AIR)
    })
}

fn lying_place(
    ctx: &Arc<Context>,
    cells: &[(i32, i32, i32)],
    player_yaw: f32,
) -> ((f32, f32, f32), f32) {
    let key = cells[0];
    let block = ctx.world.cached_block(key.0, key.1, key.2).unwrap_or(0);
    let count = cells.len() as f32;
    let (sx, sz) = cells
        .iter()
        .fold((0.0, 0.0), |(x, z), c| (x + c.0 as f32 + 0.5, z + c.2 as f32 + 0.5));
    // On the bed's top -- which in a lean-to is the bed of leaves inside it,
    // not the top of its cell: the cell is as tall as the thatch over the
    // bed (`types::collision_height`), and a sleeper put there lay on the
    // roof.
    let lies_on = if primitive_shared::lean_to::is_lean_to(block) {
        primitive_shared::lean_to::BED_TOP
    } else {
        primitive_shared::types::collision_height(block)
    };
    // ...on a bed that stands on a lip, a quarter lower (`geometry::standing_rest`).
    let place = (sx / count, key.1 as f32 + lies_on - standing_rest_at(ctx, key, block), sz / count);
    let yaw = if let [head, foot] = cells {
        ((head.2 - foot.2) as f32).atan2((head.0 - foot.0) as f32)
    } else if primitive_shared::types::is_bed(block) {
        // A lone half: its head is behind the way it faces.
        let (dx, dz) = primitive_shared::types::block_facing(block).step();
        (-dz as f32).atan2(-dx as f32)
    } else {
        (player_yaw / std::f32::consts::FRAC_PI_2).round() * std::f32::consts::FRAC_PI_2
    };
    (place, yaw)
}

/// A player sits down on a stool.
///
/// **On it, and seen on it.** Sitting used to set a claim and say "you sit
/// down" in the chat, and nothing else happened: the player stood where
/// they had clicked from, a stride away, their camera at standing height,
/// and every other player saw them standing there too. The body goes onto
/// the seat now -- a seat is the top of the stool's collider, so the feet
/// rest on something -- and the client is told, so the eye comes down
/// (`ServerMessage::Posture`).
///
/// Refused where a seated body would not fit (a stool under a low shelf),
/// because putting the collider there would be putting a player inside a
/// block. Sitting is still not a lock: walking away gets you up, and so
/// does the same click.
///
/// **A chair is sat in facing the way it faces**, and that is the one
/// thing it does a stool does not. The server turns the body to the chair
/// (`types::seat_yaw`) and remembers the turn (`PlayerRuntime::seat_facing`),
/// because a sitter's own transforms keep arriving while they look round:
/// the snapshot's yaw would otherwise be wherever their camera points, and
/// every other screen would draw a figure swivelling on a chair with a
/// back. The body is also set back from the middle of the cell toward the
/// back (`CHAIR_SEAT_BACK`), so the figure leans on it rather than
/// perching a hand's width in front of it.
///
/// **One body to a seat.** The stool never asked, and two players clicking
/// one were put in the same place, one inside the other -- the bed's bug,
/// which `lie_down` answered long ago with the same question.
fn sit_down(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    at: (i32, i32, i32),
    block: primitive_shared::types::BlockId,
) {
    /// How far a chair's sitter is set back from the middle of its cell,
    /// in blocks: a sixteenth, which puts the back of the figure's torso
    /// (two model units deep either side of its middle) against the front
    /// of the uprights at four and three quarter sixteenths from the back
    /// edge (`mesh::CHAIR`). The collider still fits: it reaches three
    /// tenths either side, and the back is not collided with.
    const CHAIR_SEAT_BACK: f32 = 1.0 / 16.0;
    let facing = primitive_shared::types::seat_yaw(block);
    let (back_x, back_z) = facing.map_or((0.0, 0.0), |yaw| {
        (-yaw.cos() * CHAIR_SEAT_BACK, -yaw.sin() * CHAIR_SEAT_BACK)
    });
    let seat = (
        at.0 as f32 + 0.5 + back_x,
        at.1 as f32 + primitive_shared::types::collision_height(block) - standing_rest_at(ctx, at, block),
        at.2 as f32 + 0.5 + back_z,
    );
    let (already, asleep, looking) = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        (state.sitting_on == Some(at), state.sleeping_in.is_some(), state.yaw)
    };
    if already {
        stand_up(ctx, handle, None);
        return;
    }
    if asleep {
        return; // a sleeper's clicks belong to the bed they are in
    }
    let taken = ctx.registry.handles().iter().any(|other| {
        other.id != handle.id
            && other.state.lock().unwrap_or_else(|e| e.into_inner()).sitting_on == Some(at)
    });
    if taken {
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::SeatTaken });
        return;
    }
    if !body_fits(ctx, seat) {
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::NoRoomToSit });
        return;
    }
    let yaw = facing.unwrap_or(looking);
    {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.sitting_on = Some(at);
        // Written every time a seat is taken, `None` for a stool, so a
        // chair's turn never outlives the chair into the next seat.
        state.seat_facing = facing;
        state.position = primitive_shared::geometry::wide(seat);
        if let Some(yaw) = facing {
            state.yaw = yaw;
        }
        state.anticheat.reset_to(primitive_shared::geometry::wide(seat));
    }
    handle.send(ServerMessage::Posture {
        posture: primitive_shared::protocol::Posture::Sitting,
        at: Some(primitive_shared::geometry::wide(seat)),
        yaw,
    });
    // **No "you sit down" in the chat.** The posture is the answer; a line
    // repeating what the screen already shows pushed the lines that
    // mattered -- who arrived, what was refused -- up and out of sight.
    // Refusals still speak (`ServerMessage::Error`), because a refusal is
    // the one thing the screen cannot show.
}

/// Gets a player off whatever they are lying or sitting on, whether they
/// asked to or not.
///
/// One place, because there are six ways it happens -- they asked, they
/// walked off, the bed or the stool was broken, morning came, something
/// hurt them -- and every one of them has to do the same things: clear the
/// state, tell the client (which may not be predicting), and put the body
/// somewhere it can stand. That last one is new, and it is the bug: waking
/// left the collider where the server had laid it, on the mattress, so a
/// bed against a wall woke its sleeper with the headboard through their
/// shoulders, and a player woken by a broken bed was standing in the air
/// over the hole. See `standing_place`. Getting off a stool leaves the body
/// where it is: it is already standing on something, the seat or the floor
/// it walked to.
pub(crate) fn stand_up(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, why: Option<&str>) {
    let (bed, seat, rowing, position) = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        // Out of bed is awake, however they got out of it.
        state.asleep_since = None;
        (state.sleeping_in.take(), state.sitting_on.take(), state.rowing.take(), state.position)
    };
    // **Getting up from the oars** is getting up from a seat: the body stays
    // on the deck where it sat (`aboard` is left alone), and the raft has
    // nobody pulling.
    if rowing.is_some() {
        rafts::forget(ctx, handle.id);
        handle.send(ServerMessage::Oars { raft: None });
    }
    // ...and getting up off a horse is getting off it.
    if handle.state.lock().unwrap_or_else(|e| e.into_inner()).riding.is_some() {
        horses::dismount(ctx, handle, why);
        return;
    }
    if bed.is_none() && seat.is_none() && rowing.is_none() {
        return;
    }
    let at = bed.map(|key| {
        let place = standing_place(ctx, &bed_cells(ctx, key), primitive_shared::geometry::narrow(position));
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.position = primitive_shared::geometry::wide(place);
        state.anticheat.reset_to(primitive_shared::geometry::wide(place));
        place
    });
    send_asleep(handle);
    handle.send(ServerMessage::Posture {
        posture: primitive_shared::protocol::Posture::Standing,
        at: at.map(primitive_shared::geometry::wide),
        yaw: 0.0,
    });
    if let Some(text) = why {
        handle.send(ServerMessage::Chat {
            from: None,
            username: "server".to_string(),
            text: text.to_string(),
        });
    }
    // Out of a *bed*: getting up off a stool or the oars is not waking.
    if bed.is_some() {
        game::rules::woke(ctx, handle);
    }
}

/// Whether a player's whole collider fits with its feet at `feet`: nothing
/// solid anywhere inside it, and every cell it reaches loaded. Touching is
/// fitting -- feet resting exactly on a seat are not inside the seat.
fn body_fits(ctx: &Arc<Context>, feet: (f32, f32, f32)) -> bool {
    use primitive_shared::geometry::{for_each_block_box, BOX_OVERHANG, PLAYER_HALF_WIDTH, PLAYER_HEIGHT};
    const TOUCH: f32 = 1e-3;
    let min = [feet.0 - PLAYER_HALF_WIDTH, feet.1, feet.2 - PLAYER_HALF_WIDTH];
    let max = [feet.0 + PLAYER_HALF_WIDTH, feet.1 + PLAYER_HEIGHT, feet.2 + PLAYER_HALF_WIDTH];
    // **The cells round the body as well as under it**: a leaning palm's bark
    // stands out of the piece it grew in by up to `BOX_OVERHANG`, and the
    // client's collider looks that far (`physics::for_each_solid`). Those
    // cells need not be loaded; the ones the body is in still must.
    let inner = |x: i32, z: i32| {
        (min[0].floor() as i32..=max[0].floor() as i32).contains(&x)
            && (min[2].floor() as i32..=max[2].floor() as i32).contains(&z)
    };
    for x in (min[0] - BOX_OVERHANG).floor() as i32..=(max[0] + BOX_OVERHANG).floor() as i32 {
        for y in min[1].floor() as i32..=max[1].floor() as i32 {
            for z in (min[2] - BOX_OVERHANG).floor() as i32..=(max[2] + BOX_OVERHANG).floor() as i32 {
                let Some(block) = ctx.world.cached_block(x, y, z) else {
                    if inner(x, z) {
                        return false;
                    }
                    continue;
                };
                let mut inside = false;
                let near = |dx: i32, dy: i32, dz: i32| {
                    ctx.world.cached_block(x + dx, y + dy, z + dz).unwrap_or(primitive_shared::types::BLOCK_AIR)
                };
                for_each_block_box(block, x, y, z, near, |lo, hi| {
                    inside |= (0..3).all(|a| lo[a] < max[a] - TOUCH && hi[a] > min[a] + TOUCH);
                });
                if inside {
                    return false;
                }
            }
        }
    }
    true
}

/// Where a player getting out of a bed stands.
///
/// **Beside it, on the floor, and never inside anything.** The cells round
/// the bed are tried in turn -- beside it before past its ends, because
/// that is the way out of a bed -- for one with a whole floor under it and
/// room for a body; if none has, the top of the bed, which always has a
/// floor and is where they already were.
fn standing_place(
    ctx: &Arc<Context>,
    cells: &[(i32, i32, i32)],
    fallback: (f32, f32, f32),
) -> (f32, f32, f32) {
    let (ax, az) = match cells {
        [head, foot] => (head.0 - foot.0, head.2 - foot.2),
        _ => (1, 0),
    };
    let around = [(-az, ax), (az, -ax), (ax, az), (-ax, -az)];
    for &(cx, cy, cz) in cells {
        for (dx, dz) in around {
            let (x, z) = (cx + dx, cz + dz);
            if cells.contains(&(x, cy, z)) {
                continue;
            }
            let floor = ctx
                .world
                .cached_block(x, cy - 1, z)
                .map_or(0.0, primitive_shared::types::collision_height);
            let feet = (x as f32 + 0.5, cy as f32, z as f32 + 0.5);
            if floor >= 1.0 && body_fits(ctx, feet) {
                return feet;
            }
        }
    }
    fallback
}

/// Takes the other half of a bed away once one half has gone, without a
/// second drop.
///
/// **One bed, one item, whichever half went first.** A bed is placed as
/// two cells from one item (see `types::BED_HEAD`), so breaking it gives
/// one item back -- the drop of the half that was broken -- and must not
/// leave the other half standing: half a bed is a pillow on the floor that
/// sleeps as well as a whole one.
///
/// Called from every path a cell stops being a bed on -- the collapse of
/// something whose floor went, a mod's `break_block` -- but the player's
/// break, which pays and so claims the other half with its own in one write
/// (`structure_rest`). It takes the partner only if it still is the
/// matching half, so a lone half from an older save, or a cell somebody has
/// already built over, is left alone.
///
/// **And a door's other half** (`types::door_partner`), open or shut as the
/// half that went was: a door broken at its top gives one door, and does not
/// leave its bottom half standing as a door a cell tall.
///
/// **And a tall plant's other half, on the same terms** (`types::plant_partner`):
/// a nettle pulled up by its top gives its fibre once and takes its stalk with
/// it, and one cut at the foot does not leave its upper half standing on air
/// for the collapse pass to pay out a second time.
pub(crate) fn break_bed_partner(
    ctx: &Arc<Context>,
    at: (i32, i32, i32),
    removed: primitive_shared::types::BlockId,
) {
    // Cell by cell, each only over what it was read as: nobody is paid for
    // these, so a cell somebody else took in between is simply theirs. The
    // player's break does not come here -- it claims the rest with its own
    // cell in one write (`structure_rest`).
    for (cell, there, ours) in structure_rest(ctx, at, removed) {
        if ours && ctx.world.replace_block(cell.0, cell.1, cell.2, there, primitive_shared::types::BLOCK_AIR) {
            rest_taken(ctx, &[(cell, there, ours)]);
        }
    }
}

/// Every other cell of the thing `removed` was a cell of, with exactly what
/// stands in it and whether that still is the thing's -- for a claim that
/// takes the thing's cells and holds the rest to what was read
/// (`World::replace_blocks`). Empty for a thing of one cell; a cell in no
/// loaded chunk is left out.
///
/// **The cells that are not the thing's are in it too**, compared and not
/// taken, and that is the half of this that is not obvious. A door swung
/// open and shut again between the break's read of its own half (shut) and
/// its read of the other (open) found the other no match and claimed its
/// own half alone, and the door's top stood on over its own drop -- for a
/// second breaker to claim alone and drop again. Held to "open" in the
/// claim, the top that is shut again fails it, and the break reads the door
/// afresh.
///
/// **A rack comes down whole, all four cells** (`types::rack_partners`):
/// any one of them broken is the frame taken apart, and a cell left
/// standing would be a rack that is a rack to the eye and to nothing
/// else. The goods bits are left out of the match: what hangs on a
/// column does not decide whether a cell is part of this rack.
/// ...and a lean-to all fifteen, on the same terms: one cell taken is the
/// hut taken apart, and the one item it gave is the hut
/// (`lean_to::partners`). Only the cells that still are this hut's go.
///
/// Split from [`break_bed_partner`] so the player's break can claim these
/// with the cell it was swung at, in one write: two players at the two ends
/// of one bed each claimed only their own end, each won, and each dropped a
/// bed.
pub(crate) fn structure_rest(
    ctx: &Arc<Context>,
    at: (i32, i32, i32),
    removed: primitive_shared::types::BlockId,
) -> Vec<((i32, i32, i32), primitive_shared::types::BlockId, bool)> {
    use primitive_shared::types::BlockId;
    /// What a partner cell has to hold to be the thing's.
    #[derive(Clone, Copy)]
    enum Wants {
        Exactly(BlockId),
        /// A rack cell of this shape, whatever hangs on it.
        RackShape(BlockId),
    }
    let partners: Vec<((i32, i32, i32), Wants)> = if primitive_shared::lean_to::is_lean_to(removed) {
        primitive_shared::lean_to::partners(at, removed).into_iter().map(|(cell, shape)| (cell, Wants::Exactly(shape))).collect()
    } else if primitive_shared::rack::is_rack(removed) {
        primitive_shared::types::rack_partners(at, removed).into_iter().map(|(cell, shape)| (cell, Wants::RackShape(shape))).collect()
    } else {
        primitive_shared::types::bed_partner(at, removed)
            .or_else(|| primitive_shared::types::plant_partner(at, removed))
            .or_else(|| primitive_shared::wildfire::standing_torch_partner(at, removed))
            .or_else(|| primitive_shared::types::door_partner(at, removed))
            .map(|(cell, expected)| (cell, Wants::Exactly(expected)))
            .into_iter()
            .collect()
    };
    let ours = |wants: Wants, there: BlockId| match wants {
        Wants::RackShape(shape) => primitive_shared::types::rack_shape(there) == shape,
        // A standing torch's top is its pole's whether it is burning or
        // burnt out, so the match there is by what the top is, not by the
        // one id `standing_torch_partner` writes on placement.
        Wants::Exactly(expected) => {
            there == expected
                || (primitive_shared::wildfire::is_standing_torch_top(expected)
                    && primitive_shared::wildfire::is_standing_torch_top(there))
        }
    };
    partners
        .into_iter()
        .filter_map(|(cell, wants)| {
            let there = ctx.world.cached_block(cell.0, cell.1, cell.2)?;
            Some((cell, there, ours(wants, there)))
        })
        .collect()
}

/// What follows a thing's other cells being taken (`structure_rest`): every
/// client told, the falling blocks and the mechanics woken at each of the
/// thing's own. The cells that were only compared are not told anything.
pub(crate) fn rest_taken(ctx: &Arc<Context>, cells: &[((i32, i32, i32), primitive_shared::types::BlockId, bool)]) {
    for &(cell, _, ours) in cells {
        if !ours {
            continue;
        }
        broadcast_block(ctx, cell, primitive_shared::types::BLOCK_AIR);
        {
            let mut sim = ctx.falling.lock().unwrap_or_else(|e| e.into_inner());
            sim.on_block_changed(cell.0, cell.1, cell.2);
        }
        notify_mechanics(ctx, cell.0, cell.1, cell.2);
    }
}

/// How much health a nettle takes from the hand that pulls it up, out of
/// `survival::MAX_HEALTH`.
///
/// **One, a twentieth**: enough that a player who clears a riverbank of
/// nettles by hand has paid for the cord with a real share of their health,
/// and little enough that pulling one in an emergency is still a choice.
pub(crate) const NETTLE_STING: f32 = 1.0;

/// Stings the player who pulled up a nettle with no knife in hand
/// (`types::nettle_stings`).
///
/// **Never the last of a player's health.** A sting that killed would be a
/// death by gardening, and a death screen for pulling a weed teaches nothing
/// but to distrust the world; at two health or less the nettle is pulled and
/// nothing happens, which a player that low has more pressing things to learn
/// from.
/// A nettle cut with a blade: one strip of bast where the stalk stood, in
/// place of the handful of fibre the drop table gives. Answers whether it
/// did, so the break path knows not to drop the fibre as well.
///
/// One strip for the whole plant -- the other half of a tall nettle goes
/// with it giving nothing (`break_bed_partner`), as it always has.
pub(crate) fn strip_nettle(
    ctx: &Arc<Context>,
    broken: primitive_shared::types::BlockId,
    held: Option<primitive_shared::types::BlockId>,
    at: (i32, i32, i32),
) -> bool {
    if !primitive_shared::types::strips_bast(broken, held) {
        return false;
    }
    ctx.items.lock().unwrap_or_else(|e| e.into_inner()).spawn(
        primitive_shared::types::BLOCK_NETTLE_BAST,
        1,
        (f64::from(at.0) + 0.5, f64::from(at.1) + 0.5, f64::from(at.2) + 0.5),
        (0.0, 0.0, 0.0),
        None,
        Instant::now(),
    );
    true
}

pub(crate) fn sting_from_nettle(
    handle: &Arc<players::PlayerHandle>,
    broken: primitive_shared::types::BlockId,
    held: Option<primitive_shared::types::BlockId>,
) {
    if !primitive_shared::types::nettle_stings(broken, held) {
        return;
    }
    let stung = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.vitals.is_dead() || state.vitals.health() <= NETTLE_STING * 2.0 {
            false
        } else {
            // Named by what did it: a death line, if it ever were one, that
            // blamed nettles for a cactus would be a lie about the desert.
            let how = if primitive_shared::types::block_kind(broken) == primitive_shared::types::BLOCK_CACTUS {
                "was pricked by a prickly pear"
            } else {
                "was stung by nettles"
            };
            !matches!(state.vitals.hurt(NETTLE_STING, how), survival::Outcome::Unchanged)
        }
    };
    if stung {
        send_health(handle);
    }
}

/// Health a raid on a hive never takes a player below, stings and venom
/// together, out of `survival::MAX_HEALTH`.
///
/// **The nettle's floor, for the nettle's reason** (`sting_from_nettle`): a
/// death by honey teaches nothing but to distrust the woods. A player this
/// low is stung for nothing, and still gets the honey.
pub(crate) const BEE_STING_FLOOR: f32 = 2.0;

/// Is anything smoking the hive at `hive`: a lit torch in the hand that took
/// the comb, something burning within `bees::SMOKE_REACH` of it, or a room
/// full of smoke round it?
///
/// **The hand first**, because it is the gesture: a player who has learnt
/// what calms bees walks up with a torch. The fire under the tree is the
/// other way -- slower to set up, and it does not need a hand free. A box of
/// seven by seven, from three under the hive to three over, is a few hundred
/// reads, once per raid.
pub(crate) fn hive_is_smoked(
    ctx: &Arc<Context>,
    hive: (i32, i32, i32),
    held: Option<primitive_shared::types::BlockId>,
) -> bool {
    use primitive_shared::bees::{smokes_bees, SMOKE_REACH};
    if held.is_some_and(primitive_shared::types::is_lit_torch) {
        return true;
    }
    for dy in -SMOKE_REACH..=SMOKE_REACH {
        for dz in -SMOKE_REACH..=SMOKE_REACH {
            for dx in -SMOKE_REACH..=SMOKE_REACH {
                if ctx
                    .world
                    .cached_block(hive.0 + dx, hive.1 + dy, hive.2 + dz)
                    .is_some_and(smokes_bees)
                {
                    return true;
                }
            }
        }
    }
    ctx.wildfire.lock().unwrap_or_else(|e| e.into_inner()).smoke_at(hive) > 0.0
}

/// Stings the player who broke into a wild hive: `bees::stings` of them, for
/// the air at the hive and whether it was smoked (`hive_is_smoked`).
///
/// **Only the raider.** Everybody standing near was weighed, and it makes a
/// friend's raid a thing that happens *to* you, with nothing you did to
/// decide it; the bees go for the hands in the comb.
pub(crate) fn sting_from_bees(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    broken: primitive_shared::types::BlockId,
    at: (i32, i32, i32),
    held: Option<primitive_shared::types::BlockId>,
) {
    if !primitive_shared::bees::is_hive(broken) {
        return;
    }
    let weather = ctx.sky.lock().unwrap_or_else(|e| e.into_inner()).weather();
    let air = water_c_at(ctx, at, weather);
    let count = primitive_shared::bees::stings(broken, hive_is_smoked(ctx, at, held), air);
    if sting_player(handle, count) {
        send_health(handle);
    }
}

/// `count` stings on one player: the health at once, the venom on the
/// illness clock. Says whether anything was taken, for the health message.
///
/// **Held above [`BEE_STING_FLOOR`], venom included.** The stings stop at the
/// floor, and the venom is cut to what the illness clock could take before
/// reaching it -- so no raid ends in a death some seconds later, on the walk
/// away from the tree.
pub(crate) fn sting_player(handle: &Arc<players::PlayerHandle>, count: u8) -> bool {
    use primitive_shared::bees::{STING_HEALTH, VENOM_SECONDS};
    let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
    let mut stung = false;
    for _ in 0..count {
        if state.vitals.is_dead() || state.vitals.health() - STING_HEALTH <= BEE_STING_FLOOR {
            break;
        }
        stung |= !matches!(state.vitals.hurt(STING_HEALTH, "was stung to death by bees"), survival::Outcome::Unchanged);
        // What the illness already owed is counted against the floor first:
        // a player sick from a pond is nearer it than their health says.
        let owed = state.vitals.illness_owed() * primitive_shared::body::SICKNESS_PER_SECOND;
        let room = (state.vitals.health() - BEE_STING_FLOOR - owed).max(0.0);
        let venom = VENOM_SECONDS.min(room / primitive_shared::body::SICKNESS_PER_SECOND);
        state.vitals.envenom(venom);
    }
    stung
}

/// **A snake's venom, in the one it bit**: the species' own length of illness
/// (`Species::venom`) on the clock the bees' stings already use
/// (`survival::Vitals::envenom`) -- felt at once, added to whatever is
/// already there.
///
/// **A boot keeps out most of a sand viper's** (`SHOD_VENOM`): it strikes the
/// foot that comes down on it, from under the sand, and that foot is the one
/// thing on a person that is ever armoured against it. The adder and the
/// cobra strike higher, at whatever is nearest, and a boot is no help.
///
/// Nothing here holds the venom above a floor the way `sting_player` holds
/// the stings: a cobra's bite is meant to be able to kill, and the clock that
/// carries it is slow enough to walk home on and be tended.
fn snake_bite(victim: &Arc<players::PlayerHandle>, species: primitive_shared::animals::Species) {
    let venom = species.venom();
    if venom <= 0.0 {
        return;
    }
    let mut state = victim.state.lock().unwrap_or_else(|e| e.into_inner());
    let shod = state.equipment.in_slot(primitive_shared::equipment::Slot::Feet).is_some();
    let venom = if shod && species == primitive_shared::animals::Species::SandViper {
        venom * primitive_shared::animals::SHOD_VENOM
    } else {
        venom
    };
    // Told by its own words if it kills (`Vitals::venom_words`): a cobra's
    // death used to read "drank bad water".
    state.vitals.envenom_by(venom, "died of a snake's venom");
}

/// How far an ostrich's kick throws a person, in blocks: a stride and a half,
/// straight away from the bird -- off their feet and out of the fight, which
/// is what "it knocks you down" comes to in a world where a player is never
/// on the ground.
///
/// **A push and not a fall**: the player is put down where the kick sends
/// them (`teleport`, the server's one way of moving somebody), on a spot they
/// fit, or left where they are if there is none. Rejected: a velocity handed
/// to the client, which is a new message and a new code path in the client's
/// physics for one bird.
const KICK_SHOVE: f32 = 1.5;

fn kicked(ctx: &Arc<Context>, victim: &Arc<players::PlayerHandle>, from: (f32, f32, f32)) {
    let at = {
        let state = victim.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.vitals.is_dead() {
            return;
        }
        state.position
    };
    let (dx, dz) = (at.0 as f32 - from.0, at.2 as f32 - from.2);
    let flat = dx.hypot(dz);
    if flat < 1e-3 {
        return;
    }
    let to = (at.0 as f32 + dx / flat * KICK_SHOVE, at.1 as f32, at.2 as f32 + dz / flat * KICK_SHOVE);
    // Room for a body where it lands: the two cells it would stand in are
    // not solid. A kick into a wall is a kick that stops at the wall.
    let (x, y, z) = (to.0.floor() as i32, to.1.floor() as i32, to.2.floor() as i32);
    let clear = |y: i32| !ctx.world.cached_block(x, y, z).is_none_or(primitive_shared::types::is_collidable);
    if clear(y) && clear(y + 1) {
        teleport(victim, to.0, to.1, to.2, "kicked by an ostrich");
    }
}

/// **Who a python has hold of is held.** Each tick the pythons say who and
/// where (`Animals::take_holds`), and the one held is told so
/// (`ServerMessage::Held`): their own client keeps the body within
/// `GRIP_HOLD` of the point and says when it pulls against it
/// (`ClientMessage::Struggle`, counted in `struggle_against_the_coils`).
/// They can turn and swing, which is the quick way free, and every pull
/// counts toward the slow one.
///
/// **Told, not put back.** It used to say nothing: the client walked on as
/// though nothing held it, and every time it got past `GRIP_HOLD` it was put
/// back -- nineteen `PositionCorrection`s in the four and a half seconds it
/// took to pull free, a snap of most of a block four times a second, the
/// friend watching seeing the same, and the only word on the screen the
/// anticheat's "moved back". See `a_held_player_is_never_moved_back_and_pulls_free`.
/// The putting back is still here, past `HOLD_SLACK`, for a client that
/// does not keep to the coils -- an older one, or one that will not.
fn hold_the_held(ctx: &Arc<Context>, holds: Vec<logic::animals::Held>, dt: f32) {
    for handle in ctx.registry.handles() {
        let hold = holds.iter().find(|&&(who, _, _)| who == handle.id).map(|&(_, at, freed)| (at, freed));
        let (dead, far, tell) = {
            let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            let dead = state.vitals.is_dead();
            let far = hold.is_some_and(|(at, _)| {
                let (dx, dz) = (state.position.0 - at.0, state.position.2 - at.2);
                dx.hypot(dz) > f64::from(logic::animals::GRIP_HOLD + HOLD_SLACK)
            });
            // **On change, and once a second while it lasts**: the line on
            // the screen that says what is happening is a notice, and a
            // notice goes when it is not said again (`hud::NOTICE_SECONDS`).
            // The progress is rounded to a twentieth, so a hold being
            // beaten on is not a message every tick.
            let rounded = |held: Option<((f64, f64, f64), f32)>| held.map(|(at, freed)| (at, (freed * 20.0).round()));
            let now = hold.filter(|_| !dead);
            state.held_told_ago += dt;
            let tell = if rounded(state.held) != rounded(now) || (now.is_some() && state.held_told_ago >= HELD_RETOLD) {
                state.held = now;
                state.held_told_ago = 0.0;
                Some(now)
            } else {
                None
            };
            (dead, far, tell)
        };
        if let Some(held) = tell {
            handle.send(ServerMessage::Held {
                at: held.map(|(at, _)| at),
                reach: logic::animals::GRIP_HOLD,
                freed: held.map_or(0.0, |(_, freed)| freed),
            });
        }
        let Some((at, _)) = hold else {
            continue;
        };
        // **Not the dead.** The tick loop hands the animals everybody, dead
        // or alive, so a python went on holding a body that died in it, and
        // the tick after the respawn put the player back in its coils from
        // the spawn point -- squeezed to death again, and again. See
        // `a_python_lets_go_of_a_person_who_dies_in_its_coils`.
        if dead {
            ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).let_go_of(handle.id);
            continue;
        }
        if far {
            // ...and the pull counts toward getting free (`snakes::STRUGGLE`).
            ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).struggle(handle.id);
            teleport(&handle, at.0, at.1, at.2, "held by a python");
        }
    }
}

/// How far past `GRIP_HOLD` a held body may be before it is put back, in
/// blocks. The client keeps itself inside the hold, but it is told of it a
/// tick or two after the seizing, and a body that was walking has gone on a
/// little by then: put back for that, the first thing a player felt of the
/// coils would be the snap they no longer have.
const HOLD_SLACK: f32 = 0.35;

/// How often a hold that has not changed is said again, in seconds: well
/// inside the time a notice stays up.
const HELD_RETOLD: f32 = 1.0;

/// **A pull against the coils** (`ClientMessage::Struggle`): counted toward
/// the python letting go, from a body at the rim of the hold -- which is
/// where a client that keeps to the coils is while its player pushes out of
/// them. One that says it from the middle is not pulling. At most one counts
/// a `snakes::STRUGGLE_EVERY`, however often it is said.
pub(crate) fn struggle_against_the_coils(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>) {
    let at_the_rim = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.held.is_some_and(|(at, _)| {
            let (dx, dz) = (state.position.0 - at.0, state.position.2 - at.2);
            dx.hypot(dz) >= f64::from(logic::animals::GRIP_HOLD * STRUGGLE_RIM)
        })
    };
    if at_the_rim {
        ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).struggle(handle.id);
    }
}

/// How far out of the middle of the hold a body must be for a pull to count,
/// as a fraction of `GRIP_HOLD`: inside the rim the client keeps it to,
/// because the server hears where the body is a little after it got there.
const STRUGGLE_RIM: f32 = 0.7;

/// Tells a client whether it is asleep, if that has changed since last
/// time. The same on-change contract `send_body` has, and for the same
/// reason: this is a state, not an event.
///
/// **Eyes closed, not in bed** (`asleep_since`, not `sleeping_in`): the
/// client lifts its dark screen on the change, and a player the morning
/// woke is still lying in the bed.
fn send_asleep(handle: &Arc<players::PlayerHandle>) {
    let asleep = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let asleep = state.asleep_since.is_some();
        if state.asleep_reported == asleep {
            return;
        }
        state.asleep_reported = asleep;
        asleep
    };
    handle.send(ServerMessage::Asleep { asleep });
}

/// How recently a blow counts as "something is hurting you", in seconds.
///
/// Ten. Long enough that a player cannot lie down between a boar's
/// charges, short enough that a fall on the way home does not cost them
/// the night.
const HURT_RECENTLY_SECS: f32 = 10.0;

/// The world's own answer to "how good is the ground here, and how warm
/// is the air over it".
///
/// A struct rather than an `impl Soil for World`, because the trait
/// belongs to the growth mechanic and the world belongs to the server:
/// tying the two together directly would mean the mechanic could not be
/// tested without a generator, which is the thing the trait exists to
/// avoid. See `logic::growth::Soil`.
///
/// **The air is a player's air.** `climate::Ambient::of` is what a person
/// standing in that cell would be sampled at -- the biome's field with the
/// altitude in it, the season, the hour, the rain, a roof, a fire -- and a
/// crop reading anything else would be a second weather system that
/// disagreed with the first where a player can see both: a field that
/// froze on a night their own skin called mild.
struct WorldSoil<'a> {
    world: &'a Arc<World>,
    fires: &'a crate::logic::fire::Fires,
    world_days: f32,
    weather: primitive_shared::weather::Weather,
}

impl logic::growth::Soil for WorldSoil<'_> {
    fn growth_factor(&self, gx: i32, gz: i32) -> f32 {
        self.world.fertility_at(gx, gz).growth_factor()
    }

    fn air_c(&self, gx: i32, gy: i32, gz: i32) -> Option<f32> {
        // Asked of the cache first. `Ambient::of` answers a cell nobody
        // has loaded with a comfortable neutral, which is right for a
        // player a tick after a teleport and wrong for a crop: a field
        // nobody has loaded is not having a mild night, and a guess here
        // is a guess that decides whether it freezes.
        self.world.cached_block(gx, gy, gz)?;
        let centre = (gx as f32 + 0.5, gy as f32 + 0.5, gz as f32 + 0.5);
        Some(
            crate::logic::climate::Ambient::of(
                self.world,
                self.fires,
                centre,
                self.world_days,
                self.weather,
            )
            .temperature_c,
        )
    }
}

/// How long the same news about a field waits before it is said again,
/// in seconds. A minute: longer than tilling one field takes, shorter
/// than walking to the next one and back.
const FIELD_NOTE_REPEAT_SECS: f32 = 60.0;

/// What turning a spadeful of earth tells a farmer: the soil, when it is
/// worth naming, and whether water is close enough to keep it wet.
///
/// One line rather than two, so the two facts arrive together and the
/// repeat rule is one comparison. The soil keeps the words it always had,
/// because a player who has read "this is rich soil" a hundred times
/// reads it at a glance. Ordinary soil is still said by saying nothing
/// about it -- most of the world is ordinary.
fn field_note(soil: primitive_shared::worldgen::Fertility, watered: bool) -> primitive_shared::notice::Notice {
    use primitive_shared::notice::Notice;
    use primitive_shared::worldgen::Fertility;
    match (soil, watered) {
        (Fertility::Rich, true) => Notice::RichSoilWatered,
        (Fertility::Rich, false) => Notice::RichSoilDry,
        (Fertility::Poor, true) => Notice::ThinSoilWatered,
        (Fertility::Poor, false) => Notice::ThinSoilDry,
        (Fertility::Ordinary, true) => Notice::SoilWatered,
        (Fertility::Ordinary, false) => Notice::SoilDry,
    }
}

/// A fire went out -- burnt through, put out, or broken.
pub(crate) fn fire_died(ctx: &Arc<Context>, at: (i32, i32, i32)) {
    #[cfg(feature = "mods")]
    {
        let data = primitive_modapi::EventData {
            pos: cell(at),
            block: ctx.world.cached_block(at.0, at.1, at.2).unwrap_or(0),
            ..Default::default()
        };
        let _ = notify_native(ctx, primitive_modapi::Event::FireDied, data);
    }
    #[cfg(not(feature = "mods"))]
    let _ = (ctx, at);
}

/// Anything at all changed a cell.
///
/// **The one event that is fired from four places rather than one**, and
/// they are the four places a block change is announced to clients:
/// `broadcast_block`, `broadcast_changes`, the player's own edit, and
/// the mod API's. Routing them all through the two `broadcast_*`
/// functions is what keeps that four down to two -- see those.
pub(crate) fn block_changed(
    ctx: &Arc<Context>,
    at: (i32, i32, i32),
    block: primitive_shared::types::BlockId,
) {
    #[cfg(feature = "mods")]
    {
        let data = primitive_modapi::EventData {
            pos: cell(at),
            block,
            ..Default::default()
        };
        let _ = notify_native(ctx, primitive_modapi::Event::BlockChanged, data);
    }
    #[cfg(not(feature = "mods"))]
    let _ = (ctx, at, block);
}

/// A craft is about to run. `false` means a mod refused, which is how a
/// recipe is taken out of the game.
pub(crate) fn item_crafted(
    ctx: &Arc<Context>,
    player: PlayerId,
    index: usize,
    block: primitive_shared::types::BlockId,
    count: u32,
) -> bool {
    #[cfg(feature = "mods")]
    {
        let data = primitive_modapi::EventData {
            player,
            block,
            count,
            value: index as i64,
            ..Default::default()
        };
        notify_native(ctx, primitive_modapi::Event::ItemCrafted, data)
    }
    #[cfg(not(feature = "mods"))]
    {
        let _ = (ctx, player, index, block, count);
        true
    }
}

/// A garment went on or came off.
pub(crate) fn equipment_changed(
    ctx: &Arc<Context>,
    player: PlayerId,
    block: primitive_shared::types::BlockId,
    slot: primitive_shared::equipment::Slot,
) {
    #[cfg(feature = "mods")]
    {
        let data = primitive_modapi::EventData {
            player,
            block,
            slot: slot as u32,
            ..Default::default()
        };
        let _ = notify_native(ctx, primitive_modapi::Event::EquipmentChanged, data);
    }
    #[cfg(not(feature = "mods"))]
    let _ = (ctx, player, block, slot);
}

/// The sky changed its mind.
pub(crate) fn weather_changed(
    ctx: &Arc<Context>,
    weather: primitive_shared::weather::Weather,
) {
    #[cfg(feature = "mods")]
    {
        use primitive_shared::weather::Weather as W;
        // The contract's own discriminant rather than the game's: an
        // enum's numbering is not a stable thing to promise across a
        // compiler version, which is the whole reason
        // `primitive_modapi::Weather` exists as a separate type.
        let data = primitive_modapi::EventData {
            value: match weather {
                W::Clear => primitive_modapi::Weather::Clear,
                W::Rain => primitive_modapi::Weather::Rain,
                W::Storm => primitive_modapi::Weather::Storm,
            } as i64,
            ..Default::default()
        };
        let _ = notify_native(ctx, primitive_modapi::Event::WeatherChanged, data);
    }
    #[cfg(not(feature = "mods"))]
    let _ = (ctx, weather);
}

/// Somebody moved the sun. Not fired for time merely passing -- see
/// `Event::TimeChanged`.
pub(crate) fn time_changed(ctx: &Arc<Context>, time_of_day: f32) {
    #[cfg(feature = "mods")]
    {
        let data = primitive_modapi::EventData {
            float: time_of_day,
            ..Default::default()
        };
        let _ = notify_native(ctx, primitive_modapi::Event::TimeChanged, data);
    }
    #[cfg(not(feature = "mods"))]
    let _ = (ctx, time_of_day);
}

/// Something that is not a player appeared or went away.
pub(crate) fn entity_appeared(
    ctx: &Arc<Context>,
    entity: u64,
    at: (f32, f32, f32),
    spawned: bool,
) {
    #[cfg(feature = "mods")]
    {
        let data = primitive_modapi::EventData {
            entity,
            pos: cell((
                at.0.floor() as i32,
                at.1.floor() as i32,
                at.2.floor() as i32,
            )),
            ..Default::default()
        };
        let event = if spawned {
            primitive_modapi::Event::EntitySpawned
        } else {
            primitive_modapi::Event::EntityRemoved
        };
        let _ = notify_native(ctx, event, data);
    }
    #[cfg(not(feature = "mods"))]
    let _ = (ctx, entity, at, spawned);
}

/// Gives the world a way to reach the loaded mods when it makes a chunk.
///
/// **This is what makes `GenerationApi::register_decorator` a feature
/// rather than a list.** A mod could register a decorator from the first
/// version of the API and the host wrote it down and never called it:
/// terrain is made by `World::generate`, in a pool of worker threads
/// that hold an `Arc<World>` and nothing else, and there was no path
/// from there to the mod host at all.
///
/// The path is a closure, and it holds a **`Weak`** rather than an
/// `Arc`. The world is owned by the context, so a strong reference here
/// would be the context owning something that owns the context -- and
/// the leak that follows is not academic: the client starts and stops
/// one of these per singleplayer world, so a cycle means every world a
/// player visits stays in memory until the game is closed.
///
/// The upgrade failing is the ordinary shutdown case, not an error: the
/// generator pool is joined after the context is dropped, so a chunk
/// half-made at that moment simply arrives undecorated.
#[cfg(feature = "mods")]
fn install_chunk_decorators(ctx: &Arc<Context>) {
    let weak = Arc::downgrade(ctx);
    let world = Arc::clone(&ctx.world);
    world.set_decorator(Box::new(move |pos, seed, blocks| {
        let Some(ctx) = weak.upgrade() else { return };
        let pos = primitive_modapi::ChunkPos { x: pos.x, z: pos.z };
        mods::decorate(&ctx, pos, seed, blocks);
        // ...and then the event, from the same thread and after the
        // decorators, so a mod that only wants to *know* a chunk was
        // made does not have to register a decorator that does nothing.
        // Fired here rather than where the chunk is cached, because this
        // is the one place every chunk in the world passes through --
        // the pool, the fallback in `ChunkService::take`, and a reload
        // after eviction all end up in `World::generate`.
        let data = primitive_modapi::EventData {
            pos: primitive_modapi::BlockPos {
                x: pos.x,
                y: 0,
                z: pos.z,
            },
            ..Default::default()
        };
        let _ = notify_mods!(&ctx, primitive_modapi::Event::ChunkGenerated, data);
    }));
}

/// Builds the read-only world snapshot plugins see during a hook.
///
/// Assembled up front rather than letting scripts query live state:
/// a hook runs while the caller may already hold world or registry
/// locks, so a script reaching back into them could deadlock the tick
/// loop. `blocks` carries only the cells relevant to the event.
fn plugin_view(ctx: &Arc<Context>, blocks: Vec<(i32, i32, i32)>) -> plugins::HostView {
    let mut view = plugins::HostView {
        time_of_day: ctx.clock.time_of_day(),
        seed: ctx.world.seed(),
        tick: ctx.clock.tick(),
        players: Vec::new(),
        blocks: std::collections::HashMap::new(),
        pending: ctx.gate.names(),
        auth: Some(plugins::AuthView {
            credentials: Arc::clone(&ctx.credentials),
            gate: Arc::clone(&ctx.gate),
        }),
    };
    for handle in ctx.registry.handles() {
        let state = handle.player_state();
        view.players.push((
            handle.id,
            handle.username.clone(),
            (state.x as f32, state.y as f32, state.z as f32),
        ));
    }
    for (x, y, z) in blocks {
        if let Some(id) = ctx.world.cached_block(x, y, z) {
            view.blocks.insert((x, y, z), id);
        }
    }
    view
}

/// Everything an event is, in the vocabulary the mod API uses.
///
/// The bridge between the server's own hook names -- which are strings,
/// because that is what a Rhai script matches on -- and
/// `primitive_modapi::Event`, which is an integer because that is what
/// survives a C ABI. One function, so the day a hook is added there is
/// one place that has to learn about it rather than two.
///
/// `None` for a hook no native event corresponds to, which is not a
/// failure: the two extension points do not have to cover exactly the
/// same ground, and a plugin-only hook is simply one no mod hears.
#[cfg(feature = "mods")]
fn native_event(hook: &str) -> Option<primitive_modapi::Event> {
    use primitive_modapi::Event;
    Some(match hook {
        "on_load" => Event::ServerStarted,
        "on_tick" => Event::Tick,
        "on_join" => Event::PlayerJoined,
        "on_leave" => Event::PlayerLeft,
        "on_chat" => Event::PlayerChat,
        "on_death" => Event::PlayerDied,
        "on_block_place" => Event::BlockPlace,
        "on_block_break" => Event::BlockBreak,
        "on_command" => Event::Command,
        "on_craft" => Event::ItemCrafted,
        "on_hide_cured" => Event::HideCured,
        "on_drink" => Event::PlayerDrank,
        "on_equip" => Event::EquipmentChanged,
        "on_weather" => Event::WeatherChanged,
        _ => return None,
    })
}

/// Turns a hook's arguments into the flat payload a native mod reads.
///
/// The argument lists are positional and were designed for scripts, so
/// this is where the positions are given names. It is deliberately
/// forgiving: a hook called with fewer arguments than a variant usually
/// carries leaves the rest at zero rather than refusing, because the
/// alternative is that adding an argument to a plugin hook silently
/// breaks every mod listening to it.
#[cfg(feature = "mods")]
/// A hook's list-valued argument, joined, so a native mod can be handed
/// one.
///
/// **Built by the caller and lent in**, which is the whole reason it is
/// a separate function. `Str` is a pointer and a length that must stay
/// valid for the length of the call; a `String` built inside
/// `native_payload` would be dropped as that function returned, and the
/// mod would read freed memory.
///
/// It was left out entirely rather than solved, and the cost was
/// invisible: `EventData::args` was documented as "space-joined" and was
/// *always empty* for every mod on every server. A mod adding `/home`
/// got the command and never its arguments -- see `mods/flight`, whose
/// `/fly 20` could not have worked outside its own test.
#[cfg(feature = "mods")]
fn native_args(args: &[plugins::Value]) -> String {
    args.iter()
        .find_map(|value| match value {
            plugins::Value::List(items) => Some(items),
            _ => None,
        })
        .map(|items| {
            items
                .iter()
                .filter_map(|item| match item {
                    plugins::Value::Text(text) => Some(text.as_str()),
                    _ => None,
                })
                .collect::<Vec<&str>>()
                .join(" ")
        })
        .unwrap_or_default()
}

#[cfg(feature = "mods")]
fn native_payload(
    event: primitive_modapi::Event,
    args: &[plugins::Value],
    blocks: &[(i32, i32, i32)],
    joined: &str,
) -> primitive_modapi::EventData {
    use primitive_modapi::{BlockPos, Event, EventData, Str};

    let int = |n: usize| match args.get(n) {
        Some(plugins::Value::Int(v)) => *v,
        _ => 0,
    };
    let text = |n: usize| match args.get(n) {
        Some(plugins::Value::Text(v)) => Str::borrow(v.as_str()),
        _ => Str::EMPTY,
    };
    let mut data = EventData::default();
    if let Some(&(x, y, z)) = blocks.first() {
        data.pos = BlockPos { x, y, z };
    }
    match event {
        Event::Tick => data.tick = int(0).max(0) as u64,
        Event::PlayerDrank => {
            data.player = int(0).max(0) as u64;
        }
        // **The name comes with them, and it used to be dropped here.**
        //
        // `Event::PlayerJoined` has said "`player`, `text`" since 1.0,
        // the hook has been fired with the username as its second
        // argument since 1.0, and this arm read only the first -- so
        // every mod that greeted somebody by name greeted an empty
        // string. Nothing failed, nothing was logged, and it stayed
        // that way until an example mod written to try the boundary
        // said hello to nobody. That is the whole argument for having
        // examples on the far side of an API.
        Event::PlayerJoined | Event::PlayerLeft | Event::PlayerChat | Event::PlayerDied => {
            data.player = int(0).max(0) as u64;
            data.text = text(1);
        }
        Event::BlockPlace => {
            data.player = int(0).max(0) as u64;
            data.pos = BlockPos {
                x: int(1) as i32,
                y: int(2) as i32,
                z: int(3) as i32,
            };
            data.block = int(4).clamp(0, u16::MAX as i64) as u16;
        }
        Event::BlockBreak => {
            data.player = int(0).max(0) as u64;
            data.pos = BlockPos {
                x: int(1) as i32,
                y: int(2) as i32,
                z: int(3) as i32,
            };
        }
        Event::HideCured => {
            data.pos = BlockPos {
                x: int(0) as i32,
                y: int(1) as i32,
                z: int(2) as i32,
            };
        }
        Event::ItemCrafted | Event::EquipmentChanged => {
            data.player = int(0).max(0) as u64;
            data.block = int(1).clamp(0, u16::MAX as i64) as u16;
            data.count = int(2).clamp(0, u32::MAX as i64) as u32;
        }
        Event::Command => {
            data.player = int(0).max(0) as u64;
            data.text = text(1);
            data.args = Str::borrow(joined);
        }
        Event::WeatherChanged => data.value = int(0),
        _ => {}
    }
    data
}

/// Puts a window (or its change, or its closing) on a player's screen,
/// wherever the player is -- in the world, or at the door -- after their
/// own slot has said yes. A refusal is the plugin's mistake and goes in
/// its log; an empty refusal is a close of a window that was not open,
/// which is nobody's mistake and says nothing.
fn send_form(
    ctx: &Arc<Context>,
    player: PlayerId,
    act: impl FnOnce(&mut net::gate::FormSlot) -> Result<ServerMessage, String>,
) {
    let outcome = if let Some(handle) = ctx.registry.get(player) {
        let result = act(&mut handle.form.lock().unwrap_or_else(|e| e.into_inner()));
        result.map(|message| {
            handle.send(message);
        })
    } else if let Some(pending) = ctx.gate.get(player) {
        let result = act(&mut pending.form.lock().unwrap_or_else(|e| e.into_inner()));
        result.map(|message| pending.tell(net::gate::Word::Send(message)))
    } else {
        Ok(())
    };
    if let Err(problem) = outcome {
        if !problem.is_empty() {
            say!(ctx.admin.log, "[plugins] a window for player {player} was refused: {problem}");
        }
    }
}

/// Whether somebody who connects waits at the door until something says
/// who they are. See `net::gate`, and `settings.require_verification` for
/// why a plugin answering `on_join_unverified` shuts it by itself.
pub(crate) fn door_is_shut(ctx: &Arc<Context>) -> bool {
    ctx.settings.require_verification || door_wants_a_plugin(ctx)
}

/// What the profiles say about this session's operator rights, counted
/// only for a session that proved its name (`PlayerHandle::proven`).
/// `None` for a handle with no profile behind it.
///
/// **One answer for the chat, the give menu, the rules and the native
/// mods**, because all four used to ask `Profiles::is_operator` on their
/// own, and the hole was the same in each: the profile is found by the
/// name a client typed, so an operator whose name had no password was an
/// operator for anybody who typed it at an open door. The record is not
/// touched -- the real owner, coming in by password or device key, has
/// their rights back on the same line -- it is only not believed for a
/// session that proved nothing. A world of one's own never gets here
/// (`RunOptions::local_operator` answers first, everywhere).
pub(crate) fn profile_says_operator(ctx: &Context, handle: &net::players::PlayerHandle) -> Option<bool> {
    let uuid = handle.uuid?;
    let operator = ctx.profiles.lock().unwrap_or_else(|e| e.into_inner()).is_operator(uuid);
    Some(operator && handle.proven)
}

/// Every operator whose name has no password: what the startup warning
/// lists. See `profile_says_operator` for why it matters.
pub(crate) fn operators_without_passwords(ctx: &Context) -> Vec<String> {
    ctx.profiles
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .all()
        .into_iter()
        .filter(|p| p.operator && !ctx.credentials.has_password(&p.username))
        .map(|p| p.username.clone())
        .collect()
}

/// Whether a plugin is there to ask.
pub(crate) fn door_wants_a_plugin(ctx: &Arc<Context>) -> bool {
    ctx.plugins
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .handles("on_join_unverified")
}

/// Runs a hook and applies whatever the plugins asked for.
///
/// Returns false if any plugin vetoed the action (only meaningful for
/// the cancellable hooks).
fn fire_plugin_hook(
    ctx: &Arc<Context>,
    hook: &str,
    args: Vec<plugins::Value>,
    blocks: Option<Vec<(i32, i32, i32)>>,
) -> bool {
    let cells = blocks.unwrap_or_default();

    // **The native half, first and separately.** Both extension points
    // see every event, in a fixed order, and a veto from either is a
    // veto -- which is what makes a protection mod and a protection
    // plugin compose rather than race.
    //
    // Fired before the scripts rather than after for no reason beyond
    // needing to be one or the other; what matters is that it is the
    // same order on every server.
    #[allow(unused_mut)] // only the `mods` build ever assigns to it
    let mut allowed_by_mods = true;
    #[cfg(feature = "mods")]
    if let Some(event) = native_event(hook) {
        // Joined out here so it outlives the `Str` that borrows it --
        // see `native_args`. Built whether or not anybody is listening,
        // which costs one allocation on the commands nobody handles and
        // is the price of not writing a lifetime into a `#[repr(C)]`
        // struct.
        let joined = native_args(&args);
        allowed_by_mods =
            notify_mods!(ctx, event, native_payload(event, &args, &cells, &joined));
    }
    // **The owner's rules, from the same place and after the mods**
    // (`game::rules::hook`), and only if no mod said no: a chat line a
    // mute mod swallowed is not a line a rule should hear, and a command
    // a mod already answered is not one a rule should answer twice. In
    // every build, the phone's included -- unlike the mods, a rule is part
    // of the game.
    let allowed_so_far = allowed_by_mods && game::rules::hook(ctx, hook, &args);

    let view = plugin_view(ctx, cells);
    let (allowed, effects) = {
        let mut host = ctx.plugins.lock().unwrap_or_else(|e| e.into_inner());
        if host.active_count() == 0 {
            return allowed_so_far;
        }
        host.fire(hook, args, &view)
    };

    for effect in effects {
        match effect {
            plugins::Effect::Broadcast(text) => {
                if ctx.options.logging {
                    say!(ctx.admin.log, "[plugins] {text}");
                }
                ctx.registry.broadcast(ServerMessage::Chat {
                    from: None,
                    username: "server".to_string(),
                    text,
                });
            }
            plugins::Effect::Tell { player, text } => {
                if let Some(handle) = ctx.registry.get(player) {
                    handle.send(ServerMessage::Chat {
                        from: None,
                        username: "server".to_string(),
                        text,
                    });
                }
            }
            plugins::Effect::Log { plugin, text } => {
                say!(ctx.admin.log, "[plugin:{plugin}] {text}");
            }
            plugins::Effect::SetBlock { x, y, z, block } => {
                if ctx.world.set_block(x, y, z, block) {
                    let (chunk_pos, _, _) = ChunkPos::from_global(x, z);
                    let change = BlockChange {
                        global_x: x,
                        global_y: y,
                        global_z: z,
                        block_id: as_written(ctx, (x, y, z), block),
                    };
                    for subscriber in ctx.registry.subscribers(chunk_pos) {
                        subscriber.send(ServerMessage::BlockUpdate(change));
                    }
                    // The falling blocks' lock let go before the mechanics
                    // are told: `notify_mechanics` takes the upheaval's, and
                    // the upheaval's look holds its own and then this one
                    // (`Context::upheaval`). Held across the call, a plugin
                    // setting a block from a connection's task and the tick
                    // looking at the ground waited on each other for ever.
                    {
                        let mut sim = ctx.falling.lock().unwrap_or_else(|e| e.into_inner());
                        sim.on_block_changed(x, y, z);
                    }
                    notify_mechanics(ctx, x, y, z);
                }
            }
            plugins::Effect::Kick { player, reason } => {
                if let Some(handle) = ctx.registry.get(player) {
                    handle.request_kick(DisconnectReason::Other(reason));
                    ctx.metrics.kicks.fetch_add(1, Ordering::Relaxed);
                } else if let Some(pending) = ctx.gate.get(player) {
                    // At the door: shown out with the plugin's words, which
                    // is the "wrong password, goodbye" a login plugin says.
                    pending.tell(net::gate::Word::Refuse(DisconnectReason::Other(reason)));
                }
            }
            plugins::Effect::SetSkin { player, skin } => {
                if let Some(handle) = ctx.registry.get(player) {
                    handle.state.lock().unwrap_or_else(|e| e.into_inner()).skin = skin;
                }
            }
            plugins::Effect::ShutOut { player, wait_secs } => {
                if let Some(pending) = ctx.gate.get(player) {
                    pending.tell(net::gate::Word::Refuse(DisconnectReason::TooManyAttempts {
                        wait_secs,
                    }));
                }
            }
            plugins::Effect::Password { player, job, then } => {
                // Here, after the plugins' lock is let go, and not in the
                // script: see `plugins::PasswordJob`.
                logic::password_jobs::begin(ctx, player, job, then);
            }
            plugins::Effect::MarkVerified { player } => {
                // Somebody already in the world is already let in; the word
                // means something only at the door.
                if let Some(pending) = ctx.gate.get(player) {
                    pending.tell(net::gate::Word::Verified);
                }
            }
            plugins::Effect::OpenForm { player, id, title, elements } => {
                send_form(ctx, player, |slot| slot.open(id, title, elements));
            }
            plugins::Effect::UpdateForm { player, id, elements } => {
                send_form(ctx, player, |slot| slot.update(id, elements));
            }
            plugins::Effect::CloseForm { player, id } => {
                send_form(ctx, player, |slot| slot.close(&id).ok_or_else(String::new));
            }
            plugins::Effect::Teleport { player, x, y, z } => {
                if let Some(handle) = ctx.registry.get(player) {
                    teleport(&handle, x, y, z, "moved by a plugin");
                }
            }

            plugins::Effect::SpawnFallingBlock { x, y, z, block } => {
                // Put the block in the world and poke the simulation at
                // it. Going through the same path a player edit takes
                // means it falls, lands and replicates by exactly the
                // rules everything else follows.
                if ctx.world.set_block(x, y, z, block) {
                    let (chunk_pos, _, _) = ChunkPos::from_global(x, z);
                    let change = BlockChange {
                        global_x: x,
                        global_y: y,
                        global_z: z,
                        block_id: as_written(ctx, (x, y, z), block),
                    };
                    for subscriber in ctx.registry.subscribers(chunk_pos) {
                        subscriber.send(ServerMessage::BlockUpdate(change));
                    }
                }
                // Let go first, for `SetBlock`'s reason just above.
                {
                    let mut sim = ctx.falling.lock().unwrap_or_else(|e| e.into_inner());
                    sim.on_block_changed(x, y, z);
                }
                notify_mechanics(ctx, x, y, z);
            }

            plugins::Effect::SetTime(t) => {
                ctx.clock.set_time_of_day(t);
                ctx.registry.broadcast(ctx.clock.sync());
            }
        }
    }

    allowed && allowed_so_far
}

/// What comes down when the ground under a plant goes.
///
/// Worldgen refuses to plant grass on rock, but until this existed
/// nothing enforced the rule afterwards: mine the dirt out from under a
/// tuft and it hung in the air with daylight beneath it.
#[cfg(test)]
mod lock_order_tests {
    /// The lock order `Context::upheaval` states, read off the source: no
    /// scope that holds the falling blocks' lock calls `notify_mechanics`.
    ///
    /// **A source scan and not a running test**, because the failure is two
    /// threads each holding one lock, and the window is a few instructions
    /// wide -- a test that tried to race it would pass a thousand times and
    /// prove nothing. The shape is narrow enough to read: a `let` that takes
    /// `falling.lock()` lives until its block closes or it is dropped, and
    /// nothing in between may tell the mechanics.
    #[test]
    fn no_edit_path_tells_the_mechanics_while_holding_the_falling_blocks() {
        let sources = [
            ("lib.rs", include_str!("lib.rs")),
            ("net/connection.rs", include_str!("net/connection.rs")),
            ("logic/api_impl.rs", include_str!("logic/api_impl.rs")),
        ];
        let mut held_scopes = 0;
        for (file, text) in sources {
            let lines: Vec<&str> = text.lines().collect();
            for (at, line) in lines.iter().enumerate() {
                let trimmed = line.trim_start();
                if !(trimmed.starts_with("let mut sim =") || trimmed.starts_with("let sim =")) || !line.contains("falling.lock()") {
                    continue;
                }
                held_scopes += 1;
                let indent = line.len() - trimmed.len();
                for later in &lines[at + 1..] {
                    let later_trimmed = later.trim_start();
                    let later_indent = later.len() - later_trimmed.len();
                    if !later_trimmed.is_empty() && later_indent < indent {
                        break;
                    }
                    if later_trimmed.starts_with("drop(sim)") {
                        break;
                    }
                    assert!(
                        !later.contains("notify_mechanics("),
                        "{file}:{}: `notify_mechanics` is called with the falling blocks' lock held -- let `sim` go first (`Context::upheaval`)",
                        at + 1
                    );
                }
            }
        }
        assert!(held_scopes > 10, "the scan found only {held_scopes} falling-block scopes; it is not reading what it thinks");
    }
}

#[cfg(test)]
mod extension_list_tests {
    use super::*;
    use primitive_shared::protocol::ExtensionKind;

    /// A build with no loaders says so, rather than answering an empty
    /// list.
    ///
    /// A screen handed an empty `items` and nothing else could only say
    /// "none installed", which is a different fact from "this build
    /// cannot run any" -- see `protocol::ExtensionList::native_api`.
    ///
    /// **The two halves of that answer stopped agreeing when
    /// singleplayer grew mods**, and this comment used to say they were
    /// one. A local world still carries no scripting engine -- the
    /// client embeds this crate with `default-features = false` and
    /// never links Rhai -- and it now *does* `dlopen`, because
    /// `primitive_client` asks for the `mods` feature back by name. So
    /// `scripts_supported` and `native_api` are read from their own
    /// features here rather than from one idea of "a client build".
    #[test]
    fn a_build_with_no_loaders_says_so_rather_than_answering_an_empty_list() {
        let ctx = test_context(ServerSettings::default(), RunOptions::embedded());
        let list = extension_list(&ctx);
        assert!(list.items.is_empty(), "a fresh server has nothing loaded");
        assert_eq!(list.scripts_supported, cfg!(feature = "plugins"));
        assert_eq!(list.native_api.is_some(), cfg!(feature = "mods"));
    }

    /// The screen's answer and `/mods`' answer are built from the same
    /// host state and count the same things.
    ///
    /// They are two renderings of one fact, and the whole reason the
    /// second exists is that a screen must not parse a console's lines
    /// -- see `protocol::ExtensionList`. What has to hold is that the
    /// number the console prints in its header is the number of rows
    /// the screen would draw, whatever that number is.
    #[test]
    fn the_screen_and_the_console_count_the_same_extensions() {
        let ctx = test_context(ServerSettings::default(), RunOptions::embedded());
        let list = extension_list(&ctx);
        let printed = run_command(&ctx, "/mods", commands::Permission::Operator, None);

        // "N plugin(s), M active:" -- the header the console prints.
        let counted = |suffix: &str| -> Option<usize> {
            printed
                .iter()
                .find(|line| line.contains(suffix))
                .and_then(|line| line.split_whitespace().next())
                .and_then(|n| n.parse::<usize>().ok())
        };
        let scripts = list
            .items
            .iter()
            .filter(|item| item.kind == ExtensionKind::Script)
            .count();
        assert_eq!(
            counted("plugin(s)"),
            Some(scripts),
            "the console and the screen disagree about the plugins: {printed:?}",
        );
        #[cfg(feature = "mods")]
        {
            let native = list
                .items
                .iter()
                .filter(|item| item.kind == ExtensionKind::Native)
                .count();
            assert_eq!(
                counted("mod(s)"),
                Some(native),
                "the console and the screen disagree about the mods: {printed:?}",
            );
        }
    }
}

/// What a gesture at an open container may put where. Pure halves of
/// `chest_move` and `chest_quick_move`, driven on two inventories.
#[cfg(test)]
#[path = "lib_container_gesture_tests.rs"]
mod container_gesture_tests;

#[cfg(test)]
mod support_tests {
    use super::unsupported_run;
    use primitive_shared::types::{
        BLOCK_AIR, BLOCK_CACTUS, BLOCK_DIRT, BLOCK_GRASS, BLOCK_SAND, BLOCK_STICK, BLOCK_STONE,
        BLOCK_TALL_GRASS,
    };

    #[test]
    fn a_tuft_falls_when_its_soil_does() {
        assert_eq!(unsupported_run(BLOCK_AIR, &[BLOCK_TALL_GRASS]), 1);
        assert_eq!(unsupported_run(BLOCK_STONE, &[BLOCK_TALL_GRASS]), 1);
    }

    #[test]
    fn a_tuft_on_soil_stays_where_it_is() {
        assert_eq!(unsupported_run(BLOCK_GRASS, &[BLOCK_TALL_GRASS]), 0);
        assert_eq!(unsupported_run(BLOCK_DIRT, &[BLOCK_TALL_GRASS]), 0);
    }

    #[test]
    fn a_whole_cactus_comes_down_rather_than_its_bottom_segment() {
        // The cascade: each emptied cell becomes the ground for the one
        // above it. Without that, digging the sand out from under a
        // cactus leaves three quarters of it floating.
        let cactus = [BLOCK_CACTUS; 4];
        assert_eq!(unsupported_run(BLOCK_AIR, &cactus), 4);
        // ...and none of it if the sand is still there.
        assert_eq!(unsupported_run(BLOCK_SAND, &cactus), 0);
    }

    #[test]
    fn the_collapse_stops_at_the_first_thing_that_can_hold_itself_up() {
        // The run stops at the first thing that holds: a cactus on its sand
        // keeps standing, and nothing stacked over it is asked about -- and
        // with the sand gone it goes and so does what was on it, because air
        // holds nothing.
        assert_eq!(unsupported_run(BLOCK_SAND, &[BLOCK_CACTUS, BLOCK_STICK]), 0);
        assert_eq!(unsupported_run(BLOCK_AIR, &[BLOCK_CACTUS, BLOCK_STICK]), 2);
    }

    #[test]
    fn nothing_falls_out_of_an_empty_column() {
        assert_eq!(unsupported_run(BLOCK_AIR, &[]), 0);
    }

    #[test]
    fn cutting_the_lowest_cell_of_a_bine_leaves_the_rest_hanging_from_its_bough() {
        // The run up from the cut cell meets the bine above it, which is held
        // by the bough over it and not by the air the cut left: none of it
        // comes down. The same for moss under a crown and a stalactite under
        // its roof.
        use primitive_shared::types::{BLOCK_HANGING_MOSS, BLOCK_HOP, BLOCK_STALACTITE};
        assert_eq!(unsupported_run(BLOCK_AIR, &[BLOCK_HOP; 4]), 0);
        assert_eq!(unsupported_run(BLOCK_AIR, &[BLOCK_HANGING_MOSS]), 0);
        assert_eq!(unsupported_run(BLOCK_AIR, &[BLOCK_STALACTITE]), 0);
        // ...and a tuft under a bine still goes with its soil, and stops the
        // run where the bine begins.
        assert_eq!(unsupported_run(BLOCK_AIR, &[BLOCK_TALL_GRASS, BLOCK_HOP, BLOCK_HOP]), 1);
    }
}

#[cfg(test)]
mod haystack_bite_tests {
    use super::*;
    use primitive_shared::types::{hay_in_stack, haystack_holding, CHUNK_SIZE_Y, HAYSTACK_HOLDS};

    #[test]
    fn a_column_of_haystacks_is_eaten_from_its_top_so_no_stack_hangs_over_an_eaten_one() {
        let ctx = test_context(ServerSettings::default(), RunOptions::embedded());
        ctx.world.insert(ctx.world.generate(ChunkPos::new(0, 0)));
        // High in the air, over whatever the generator put here: nothing in
        // this test ticks, so nothing falls.
        let (x, y, z) = (4, CHUNK_SIZE_Y as i32 - 6, 4);
        let hay = |dy: i32| ctx.world.cached_block(x, y + dy, z).and_then(hay_in_stack);
        assert!(ctx.world.set_block(x, y, z, haystack_holding(HAYSTACK_HOLDS)));
        assert!(ctx.world.set_block(x, y + 1, z, haystack_holding(HAYSTACK_HOLDS)));
        // The flock reaches for the bottom stack, the one it stands at...
        bite_the_haystack(&ctx, (x, y, z));
        bite_the_haystack(&ctx, (x, y, z));
        // ...and the bites come off the top of the column.
        assert_eq!((hay(0), hay(1)), (Some(HAYSTACK_HOLDS), Some(HAYSTACK_HOLDS - 2)));
        for _ in 2..HAYSTACK_HOLDS {
            bite_the_haystack(&ctx, (x, y, z));
        }
        assert_eq!(hay(1), None, "the top stack outlived its hay");
        // With the top stack eaten away, the bottom one is next.
        bite_the_haystack(&ctx, (x, y, z));
        assert_eq!(hay(0), Some(HAYSTACK_HOLDS - 1));
    }
}

/// Where a dead player's things end up.
///
/// The body goes into a cell chosen from where they fell, and every
/// interesting case is a *place to die* rather than anything the server
/// does afterwards -- which is why the chooser takes the world as a
/// closure and this needs no fixture.
/// The way back to a body: what goes on the list and what comes off it.
#[cfg(test)]
#[path = "lib_way_back_tests.rs"]
mod way_back_tests;

#[cfg(test)]
#[path = "lib_corpse_tests.rs"]
mod corpse_tests;

/// A death, from the blow to the bones, on a real server.
///
/// The unit tests above are about *where* a body goes and what the map
/// does with it; this is the whole gesture through the code a player's
/// death actually runs: the pack emptied, the block written, the
/// container filled, the mark sent, the carrion pass finding it, and two
/// days later the soft half gone and the iron still there.
#[cfg(test)]
#[path = "lib_dying_tests.rs"]
mod dying_tests;

#[cfg(test)]
mod saddlebag_rot_tests {
    use super::butchering_tests::{a_hunter, FLOOR};
    use super::*;
    use primitive_shared::types::BLOCK_COOKED_MEAT;

    /// **A horse is not a larder.** The rot clock walked the packs, the
    /// chests, the ground and the kills, and never the saddlebags: meat
    /// carried on a horse kept for ever.
    #[test]
    fn meat_in_a_horses_saddlebags_goes_off_as_it_would_in_a_chest() {
        let (ctx, _handle, _rx) = a_hunter();
        let horse = {
            let mut animals = ctx.animals.lock().unwrap();
            let horse = animals.spawn(primitive_shared::animals::Species::Horse, (4.5, FLOOR as f32 + 1.0, 4.5)).expect("a horse");
            let mut bags = primitive_shared::inventory::Inventory::new();
            assert_eq!(bags.add(BLOCK_COOKED_MEAT, 4), 0);
            let keep = primitive_shared::husbandry::Keeping { trust: 1.0, tame: true, ..Default::default() };
            animals.put_keeping(horse, keep, Some(primitive_shared::horse::Gear { saddle: true, bags: Some(bags), rides: 0 }));
            horse
        };
        let day = ctx.clock.day_length_seconds();
        let seconds = logic::rot::Rot::step_seconds(day) * (primitive_shared::food::ROT_STEPS_PER_DAY as f32 * 2.0 + 1.0);
        let mut rot = logic::rot::Rot::new();
        for _ in 0..(seconds.ceil() as u32) {
            rot.pass(&ctx, 1.0);
        }
        let bags = ctx.animals.lock().unwrap().gear(horse).and_then(|g| g.bags).expect("the bags went");
        let meat = bags.slots().iter().flatten().next().expect("the meat went");
        assert_ne!(meat.block, BLOCK_COOKED_MEAT, "two days in the saddlebags and the meat is as it went in");
    }
}

/// What `/save` actually writes.
///
/// Driven through `run_command` rather than by calling `save_everything`
/// directly, because the bug this covers was not in any save routine: it
/// was in the *command*, which called one of the three and was
/// documented as flushing the world. A test of the routine would have
/// passed throughout.
#[cfg(test)]
#[path = "lib_save_command_tests.rs"]
mod save_command_tests;

/// Drinking, and the rule every gesture that turns one item into another
/// has to obey: **nothing is spent unless the gesture happened, and the
/// gesture does not happen unless what it produces has somewhere to go.**
#[cfg(test)]
#[path = "lib_drinking_tests.rs"]
mod drinking_tests;

/// Pouring dry goods into a jug and tipping them back out, and the one
/// rule both halves obey: **nothing ever ceases to exist.**
#[cfg(test)]
#[path = "lib_jug_tests.rs"]
mod jug_tests;

/// A jug keeps what is in it wherever it is, and a barrel can be drunk
/// from by hand -- against the real world, the real container store and
/// the real vitals, rather than against the pure rules
/// (`inventory::jug_room`, `types::barrel_after_drinking`) they are built
/// from, because every bug these features could have is in the doing.
#[cfg(test)]
#[path = "lib_vessel_tests.rs"]
mod vessel_tests;

/// Wear travels with the object, wherever the object goes.
#[cfg(test)]
#[path = "lib_wear_tests.rs"]
mod wear_tests;

/// A password being hashed holds up nobody else's hooks.
#[cfg(all(test, feature = "plugins"))]
#[path = "lib_password_lock_tests.rs"]
mod password_lock_tests;

#[cfg(test)]
mod clock_tests {
    use super::*;

    /// A world remembers which hour it was left at.
    ///
    /// **It did not, and nothing else about a world was treated that
    /// way.** Blocks, chests, fires, racks and profiles were all
    /// written down; the clock alone started again from
    /// `start_time_of_day` every time the world was opened. So a player
    /// who logged out at dusk came back to mid-morning, a world had no
    /// history of its own days, and the menu had nothing to show the
    /// hour of -- which is what made the light jump the moment a world
    /// opened.
    #[test]
    fn a_world_reopens_at_the_hour_it_was_left_at() {
        let dir = std::env::temp_dir().join(format!(
            "primitive-clock-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).expect("a place to save into");

        let ctx = test_context(ServerSettings::default(), RunOptions::embedded());
        ctx.clock.set_time_of_day(0.83);
        stores::save_stores(&ctx, &dir, stores::Occasion::Command);

        assert!(
            load_time_of_day(&dir).is_some_and(|read| (read - 0.83).abs() < 1e-4),
            "the hour did not survive the file",
        );

        // ...and a world saved before any of this existed opens on the
        // hour a new world starts at, rather than refusing to open.
        // Every world there is until this ships is one of those.
        std::fs::remove_file(clock_path(&dir)).expect("remove the clock");
        assert_eq!(load_time_of_day(&dir), None, "a missing clock is not an hour");

        // A file somebody has edited into nonsense reads the same way.
        // A corrupted clock is not worth a save nobody can get into.
        std::fs::write(clock_path(&dir), "полдень\n").expect("write nonsense");
        assert_eq!(load_time_of_day(&dir), None, "nonsense was read as an hour");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_autosave_writes_down_the_day_and_the_carcasses_so_a_crash_does_not_rewind_them() {
        use primitive_shared::animals::{carcass_at_stage, Species};
        let dir = std::env::temp_dir().join(format!(
            "primitive-autosave-calendar-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));

        let ctx = test_context(ServerSettings::default(), RunOptions::embedded());
        ctx.clock.set_time_of_day(0.61);
        {
            let mut carrion = ctx.carrion.lock().unwrap();
            carrion.on_block_changed(4, 30, 4);
            carrion.reconcile(8, |_| Some(carcass_at_stage(Species::Deer, 0)));
        }

        // Into a directory that does not exist yet, which is what a world
        // nobody has edited looks like at its first autosave.
        let saved = stores::save_stores(&ctx, &dir, stores::Occasion::Autosave);
        let day = ctx.clock.world_days();
        assert_eq!(saved.count("carrion.bin"), 1, "the autosave did not write the carcass down");
        assert!(
            load_time_of_day(&dir).is_some_and(|read| (read - day).abs() < 1e-3),
            "the autosave did not write the day down"
        );
        assert!((day.rem_euclid(1.0) - 0.61).abs() < 1e-3, "it wrote the wrong hour: {day}");

        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Things set down by hand (`BLOCK_SET_DOWN`), through the calls a player's
/// clicks take, with a real world and a real pack.
#[cfg(test)]
#[path = "lib_set_down_tests.rs"]
mod set_down_tests;

/// Kelp on the rack of two by two, the way a player does it: the screen
/// opened by a click, the frond shifted onto the frame, the sun, and the
/// strip taken off -- through the calls those gestures take, with a real
/// world, so a refusal anywhere on the way is the test going red.
#[cfg(test)]
#[path = "lib_kelp_rack_tests.rs"]
mod kelp_rack_tests;

/// Torches lit at a fire and fires struck with flint, through the call a
/// player's click takes, with a real world and a real pack.
#[cfg(test)]
#[path = "lib_fire_gesture_tests.rs"]
mod fire_gesture_tests;

/// Apples come off a tree into the hand with a right click, and out of a
/// tree that is felled -- on the server, through the calls a player's
/// click and a player's axe take, with a real world and a real pack.
#[cfg(test)]
#[path = "lib_picking_tests.rs"]
mod picking_tests;

/// An animal dies into a carcass, and a carcass comes apart under a
/// knife -- on the server, through the same calls a player's click
/// takes, with a real world and a real pack.
#[cfg(test)]
#[path = "lib_butchering_tests.rs"]
mod butchering_tests;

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

/// Two players acting on one cell, or on one store, in the same instant:
/// whatever the cell or the store held is paid out once.
#[cfg(test)]
#[path = "lib_one_cell_two_hands_tests.rs"]
mod one_cell_two_hands_tests;

/// **Two hands on one thing of several cells**: a bed, a door, a rack, each
/// paid out once whichever of its cells the two players were at.
#[cfg(test)]
#[path = "lib_one_thing_many_cells_tests.rs"]
mod one_thing_many_cells_tests;

/// The honest tool chain on the server: the knapping die, the resin
/// tap, the spear and the fibre a tuft gives -- through the calls a
/// player's click takes, with a real world and a real pack. The pure
/// rules are tested in `primitive_shared::crafting`; this is the doing.
#[cfg(test)]
#[path = "lib_tool_chain_tests.rs"]
mod tool_chain_tests;

/// What it costs to look for somewhere to put a rat.
///
/// The spawner's cheap case -- the first column it tries is dark -- was
/// never the interesting one. The expensive case is a player who has lit
/// their storeroom, because that is the one the mechanic *asks* for: then
/// `vermin::dark_floor_in` refuses every column of the cell and the pass
/// pays for all of them. See `make_a_rat`.
#[cfg(test)]
mod vermin_spawn_cost_tests {
    use super::*;

    /// Lighting a room is the answer the game gives you for rats, and it
    /// must not be the answer that makes the server stutter. One cell of
    /// the haunt map is eight blocks square: it lies over one chunk, or
    /// four where it straddles a corner, and the light pass may run that
    /// many times and no more -- however many of its sixty-four columns
    /// the scan has to look at before it gives up.
    #[test]
    fn scanning_a_whole_cell_for_a_rat_lights_each_chunk_once_and_not_each_column() {
        use primitive_shared::haunt::CELL;
        let settings = ServerSettings { world_dir: String::new(), ..ServerSettings::default() };
        let ctx = test_context(settings, RunOptions::embedded());
        let (sx, _, sz) = ctx.world.spawn_point();
        let centre = ChunkPos::from_global(sx.floor() as i32, sz.floor() as i32).0;
        // Generated all round, so no column is cheap for want of a chunk:
        // an absent chunk costs a cache lookup and would hide the bug.
        for dz in -1..=1 {
            for dx in -1..=1 {
                ctx.world.insert(ctx.world.generate(ChunkPos::new(centre.x + dx, centre.z + dz)));
            }
        }
        // A cell sitting on a chunk corner, which is the worst case there
        // is: four chunks under one cell's columns.
        let corner_x = centre.x * primitive_shared::types::CHUNK_SIZE_X as i32;
        let corner_z = centre.z * primitive_shared::types::CHUNK_SIZE_Z as i32;
        let (base_x, base_z) = (corner_x - CELL / 2, corner_z - CELL / 2);
        let mut probe = ColumnProbe::new(&ctx);
        for dz in 0..CELL {
            for dx in 0..CELL {
                probe.standing_room(base_x + dx, base_z + dz);
            }
        }
        assert!(
            probe.fills <= 4,
            "{} light passes for one cell's {} columns -- the memo is not holding",
            probe.fills,
            CELL * CELL
        );
        // ...and it really did straddle a corner, or the four above is a
        // ceiling nothing ever reached.
        assert!(probe.seen.len() > 1, "the cell did not straddle a chunk boundary");
    }
}

/// Who hears about a chest's lid: everybody who can see the chest, and
/// nobody who cannot -- both when it moves and when they arrive.
#[cfg(test)]
#[path = "lib_chest_lid_tests.rs"]
mod chest_lid_tests;

/// The anvil's and the wheel's round trip, played the way the client plays
/// it: `OpenStation`, `StationBegin`, the blows timed off `StationBegun`'s
/// seed, `StationRun`, and what comes back.
#[cfg(test)]
#[path = "lib_station_round_trip_tests.rs"]
mod station_round_trip_tests;


#[cfg(test)]
#[path = "lib_downed_help_tests.rs"]
mod downed_help_tests;
