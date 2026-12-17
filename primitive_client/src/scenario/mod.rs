//! **Scenarios: the real game, played by a script.**
//!
//! Why this exists: for days the player found bugs that every unit test
//! had missed, because each of those tests checked one part on its own --
//! a staircase that lifted you a whole block, a rack drawn four times, a
//! hide frame whose collider was an invisible wall, a station screen that
//! did not redraw, a hover false-positive when jumping out of water. Each
//! part was right by itself. What was wrong was where two of them met:
//! the collider and the mesher disagreeing about one block, the client's
//! physics and the server's anticheat disagreeing about one jump.
//!
//! So a scenario is the whole of it at once: a **real in-process server**
//! (`primitive_server::start`, the same call singleplayer makes) with the
//! **movement validator switched on**, the **real network client**
//! (`network::connect`), and on this side the real `ChunkManager`, the
//! real `Player` physics stepped the way the frame steps it, the real
//! `Mining`, `use_gesture`, `try_place_block`, `apply_change`, the real
//! chest and station screens, and the real mesher -- driven by held keys,
//! a look and a click, sixty frames to the second, and asked afterwards
//! what a player would have seen and felt.
//!
//! ## What it shares with `run`, and what it still does not
//!
//! This note used to say the opposite. `run` was one function of six
//! thousand lines with the frame's body written inline in it, so there
//! was nothing to call: the harness kept its own right click, its own
//! step of the hands, its own arms of the socket, and the note here
//! recorded that as a thing rejected for being too large -- "that is the
//! right end state and a refactor of six thousand lines of event handling
//! whose every borrow is load-bearing".
//!
//! The frame lives in `crate::frame` now, and what a scenario plays is
//! what the game runs:
//!
//! * the right click is [`crate::frame::interact::right_click_on_the_world`],
//! * one frame of the hands is [`crate::frame::hands::step`],
//! * and the helpers around them were already shared.
//!
//! What is still a copy, and said plainly so the next person can finish
//! it: **the order of the frame** below (which is `run`'s order, kept by
//! hand), **the body's own step** (`step_body`, which is the collider, the
//! horse and the raft's oars and deck without the posture's getting up or
//! the sail's trim by hand), and **the arms of
//! the socket** this file reads (corrections, block updates, the pack, the
//! containers, the stations, health and death) -- each of them the same
//! statement `drain_network` makes. If `run` grows a step that changes
//! what the player feels, those need the same step, or a scenario will
//! pass on a game that no longer exists.
//!
//! Still rejected: driving the real binary with synthetic input. The
//! platform layer has no way in that is not a window, and a window is a
//! GPU, which is exactly what an unattended run on a build machine does
//! not have.
//!
//! ## Time is counted in frames, and the floor under a frame is real
//!
//! **A scenario's clock is its frame counter.** `seconds(n)` is `n * 60`
//! frames, `until(n)` gives something `n * 60` frames to happen in, the
//! body steps by `FRAME`, and -- this is the part that took the longest
//! to arrive -- **the server runs one tick per frame it is owed and not
//! one because the wall said so** (`RunOptions::ticks_by_hand`, and
//! `Scenario::pace_the_world` below). So a run of a scenario simulates
//! exactly the same world on a free machine and on one with six builds
//! on it; what a loaded machine changes is how long the run takes, and
//! nothing else.
//!
//! That is not how it was, and the symptom is worth writing down. The
//! server ticked on its own 20 Hz wall clock while the client counted
//! frames, so on a busy machine sixty frames of the client took three
//! seconds of the wall and the world aged three times as fast as the
//! player did. One to five scenarios out of seventy went red per run,
//! never the same ones -- a downed player "died before the clock ran
//! out", a horse threw its rider before the rider had got on, a fire
//! burned out during a night that the client had not finished walking
//! through. Every one of them passed on its own. "The tests are green"
//! had stopped being a fact.
//!
//! **What is still measured by the wall, and why.** A frame is never
//! shorter than a sixtieth of a second of wall time, and never catches
//! up after a stall. The anticheat measures a player against
//! `Instant::now()` -- speed budgets, the hover clock -- so a scenario
//! that ran its frames *faster* than the wall would be a player moving
//! faster than the validator allows, and would be corrected for it.
//! Slower is always safe (the budget only refills), and slower is what a
//! loaded machine now produces. So the floor stays: it is the harness's
//! guarantee that it never asks the server for a second of movement in
//! less than a second.
//!
//! The floor is also what gives the real parts of this their real time.
//! The sockets are real, the chunk generation is real and runs on its own
//! threads, and a wait for a chunk to arrive is a wait for work nobody's
//! frame counter can hurry. `until(20.0)` is 1200 frames and therefore at
//! least twenty seconds of wall -- exactly what it was before -- so the
//! arrivals have not lost a moment of the time they had.
//!
//! The transform the client sends the server keeps the wall for the same
//! family of reasons: it is a keepalive as well as a position, and the
//! server's patience (`client_timeout_secs`) is counted in the server's
//! seconds. See the `maybe_send_transform` call in [`Scenario::frame`].
//! **A player standing still sends no transform at all**, though, and only
//! answers the pings; so on a server whose ticks are asked for, the
//! patience is counted in those ticks (the keepalive in the server's tick
//! loop). By the wall it threw a still player out on a loaded machine,
//! where a second of ticks took more than a second of wall.
//!
//! **The one clock a scenario still reads directly** is the station
//! minigame's: `StationScreen` times its own bar with `Instant::now()`
//! and sends the millisecond of each blow up the wire, so a test that
//! plays a run on the beat has to watch the same wall the screen does.
//! `a_run_on_the_marker` does, deliberately, and says so.
//!
//! ## Pictures
//!
//! `PRIMITIVE_SCENARIO_SHOTS=<absolute dir>` writes what a scenario looked
//! at through the real renderer, offscreen, whenever it calls `shot` --
//! see [`Scenario::shot`]. Off by default, and a no-op on a machine
//! without a GPU adapter: the assertions are the test, the pictures are
//! for a person who wants to look.

// A toolkit: not every scenario uses every verb, and a verb nobody calls
// yet is still the harness's vocabulary rather than dead code.
#![allow(dead_code)]

use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

use glam::{DVec3, Vec3};
use primitive_shared::lighting::LightMap;
use primitive_shared::protocol::{ClientMessage, ServerMessage};
use primitive_shared::types::{BlockId, ChunkPos};

use crate::engine::camera::Camera;
use crate::engine::mesh::{build_mesh, MeshBuffers, Neighbourhood};
use crate::logic::chunk_manager::ChunkManager;
use crate::logic::inventory::Inventory;
use crate::logic::mining::Mining;
use crate::logic::physics::Player;
use crate::net::network::{self, NetworkHandle, WelcomeInfo};
use crate::platform::Key;
use crate::ui::debug::DebugStats;
use crate::ui::input::InputState;
use crate::logic::{hand, shake, stamina};
use crate::net::remote_players::RemotePlayers;
use crate::settings::ClientSettings;
use crate::ui::hud::BodyGauges;
use crate::ui::keybinds::Action;
use crate::ui::{chest_screen::ChestScreen, death::DeathScreen, station_screen::StationScreen};
use crate::{Arrivals, Cut, DigSignal, Meal, MeshQueueSet};

mod tests;
// The fight: the bow, the shield, where a blow lands, two players on one
// server seeing the same blow. See `combat_tests`.
#[cfg(test)]
mod combat_tests;
// Arrows in a deer carried on its drawn body while it runs, through its
// death fall and into its carcass. See `stuck_arrow_tests`.
#[cfg(test)]
mod stuck_arrow_tests;
// The planet's date line: a walk, a throw and a ride over it, and two
// players either side of it. See `planet_tests`.
#[cfg(test)]
mod planet_tests;
// The globe: round the eightieth parallel, a raft over the seam, two
// players either side of a globe's date line. See `globe_tests`.
#[cfg(test)]
mod globe_tests;
// The cache in the ground and the sealed jug, between two players. See
// `cache_tests`.
#[cfg(test)]
mod cache_tests;
// A smokehouse: raw meat on a rack under a roof over green oak, the days
// passed, and the smoked haunch kept against a roast. See `smoking_tests`.
#[cfg(test)]
mod smoking_tests;
// The mortar put down, loaded, pounded to paste and a tunic dyed with it.
// See `mortar_tests`.
#[cfg(test)]
mod mortar_tests;
// The churn put down, a jug of milk poured in, churned to butter (at the
// mouse and on the glass) and the buttermilk dipped. See `churn_tests`.
#[cfg(test)]
mod churn_tests;
// A spit over a campfire: a fish turned on a held button until every side is
// done, and a haunch left alone until its underside is black. See
// `spit_tests`.
#[cfg(test)]
mod spit_tests;
// A hide scraped on its frame: patiently into a good one, raked into a torn
// one, cut short by a bite, cancelled. See `scrape_tests`.
#[cfg(test)]
mod scrape_tests;
// A hollow log in a wood: broken, carried, laid again, walked into. See
// `hollow_tests`.
#[cfg(test)]
mod hollow_tests;
// A kiln and a bloomery set down, loaded and struck alight, and drawn as the
// furnaces they are. See `furnace_tests`.
#[cfg(test)]
mod furnace_tests;
// A naked player making clothes, putting armour over them and a cloak over
// that, seen by a friend. See `clothing_tests`.
#[cfg(test)]
mod clothing_tests;
// A pool against a wall laid by hand, and a pond with lily pads let out
// through its bank. See `waterflow_tests`.
#[cfg(test)]
mod waterflow_tests;
// The ground moving and the dry summer, seen by two players at once. See
// `ground_tests`.
#[cfg(test)]
mod ground_tests;
// The door: two people on phones, each with a password, and one of them
// typing the other's name. See `door_tests`.
#[cfg(test)]
mod door_tests;
// Things put down on a slope's lips, and a tree felled down one. See
// `slope_tests`.
#[cfg(test)]
mod slope_tests;
// A dead player's body found where it is seen and opened from every side,
// by a friend and by its own player. See `corpse_tests`.
#[cfg(test)]
mod corpse_tests;
// Two players and what each sees of the other's body: a dig, a run, a bow.
// See `player_anim_tests`.
#[cfg(test)]
mod player_anim_tests;
// LEAVE WORLD with the mods that ship in the repository loaded, again and
// again. See `leave_tests`.
#[cfg(test)]
mod leave_tests;
// The owner's rules (`primitive_server::my_rules`) switched on and played,
// and the client's own presentation mailbox (`game`). See `rules_tests`.
#[cfg(test)]
mod rules_tests;
// The test world as a new player meets it: the paddock's horses, walked
// to, saddled and ridden. See `testworld_tests`.
#[cfg(test)]
mod testworld_tests;
// The homestead's photographs for the wiki and the site, from the shot
// list, with no window. See `homestead_photos_tests`.
#[cfg(test)]
mod homestead_photos_tests;

#[cfg(test)]
mod ambience_tests;
// The sky a client draws against the server's clock, on every frame: held,
// slow, set by hand, across midnight, on long frames and after a hitch. See
// `clock_tests`.
#[cfg(test)]
mod clock_tests;
// The farm worked by two friends: a field tilled, sown, reaped and dressed,
// a sapling grown and felled, a bush picked and filled. See `farming_tests`.
#[cfg(test)]
mod farming_tests;
// Keeping a ewe, breaking and riding a horse, a laden horse outliving a
// restart, and a rod: every click the game's own. See `keeping_tests`.
#[cfg(test)]
mod keeping_tests;
// The six snakes met on foot: the cobra's hood, the python's hold, a snake
// struck and killed, snakes on a step. See `snake_tests`.
#[cfg(test)]
mod snake_tests;
// Prints in the ground: a walk over snow and sand, a trail seen by a second
// player, a trail melting, the animals' feet, a deer tracked down. See
// `tracks_tests`.
#[cfg(test)]
mod tracks_tests;
// Snow in eighths: a meadow and a yard held at every depth, and a walk off
// bare ground up into deep snow. See `snow_tests`.
#[cfg(test)]
mod snow_tests;

// Ice in layers: a lake freezing in a patch from its bank, and a player on sheets
// of every thickness. See `ice_tests`.
#[cfg(test)]
mod ice_tests;
// A grouse put up and chased, and the carcasses animals leave: walked into,
// stood on and clicked where they are drawn. See `bird_tests`.
#[cfg(test)]
mod bird_tests;
// Real trees out of a generated world, felled and photographed a frame of
// the fall at a time. See `felling_tests`.
#[cfg(test)]
mod felling_tests;
// A grove burnt out with a player at its edge: snags with bare branches,
// trunks down by their stumps, nothing in the air. See `burnt_tests`.
#[cfg(test)]
mod burnt_tests;
// The savanna and the desert mown, and the cut kept through a remesh and
// across the wire. See `mowing_tests`.
#[cfg(test)]
mod mowing_tests;
// Riding as the rider sees it: no correction and no jump of the eye over
// lips and round bends, a horse that holds still in the frame, and the body
// astride under the eye. See `horse_tests`.
#[cfg(test)]
mod horse_tests;
// A block of earth the bar showed and the server had spent: the pack a full
// queue refused, sent again once there is room. See `earth_tests`.
#[cfg(test)]
mod earth_tests;
// Granite cobble dug out with a pick: what it drops lies as lumps of
// granite, drawn as stones, and every one is picked up. See `rubble_tests`.
#[cfg(test)]
mod rubble_tests;
// Everything else a full queue refused -- a block, a chest, a death, a
// correction, a horse, the coils, the anvil, the sky -- sent again once there
// is room. See `owed_tests`.
#[cfg(test)]
mod owed_tests;
// A monkey up a palm and a gull in the air, shot at and thrown at: what the
// manual says of them, played. See `aloft_tests`.
#[cfg(test)]
mod aloft_tests;
// The throw as a hold of the drop key: a tap at the feet, further the longer
// it is held, where the stones land and what the server makes of the claim.
// See `throw_tests`.
#[cfg(test)]
mod throw_tests;
// The first half hour walked as a newcomer walks it, on generated ground:
// a stone, a tuft, a stick, a tree, a fire, a horse. See `newcomer_tests`.
#[cfg(test)]
mod newcomer_tests;
// Walking backwards into a wall, a step, a slab, a shelter and furniture:
// what the collider, the eye and the body drawn under the eye do. See
// `backing_tests`.
#[cfg(test)]
mod backing_tests;
// The figure behind the eye as part of the player: backing into a wall,
// turning round at one and in a corner, a corridor and a doorway a block
// wide every way, a ledge, and a staircase backed up and down. See
// `heels_tests`.
#[cfg(test)]
mod heels_tests;
// The Rust mods in `mods/`, compiled in from their own source and played on
// both ends: the low jump, the column, the ping, the sepia, the door. See
// `mods_tests`.
#[cfg(test)]
mod mods_tests;
// An axe swung at the turf at the feet and a look turned slowly with it, as
// the player's own eye sees them, the server's echo of the dig and all. See
// `swing_tests`.
#[cfg(test)]
mod swing_tests;
// A dive through a flooded tunnel a block high lying along the water, and a
// slow dolphin's stroke as a friend on the bank sees it. See `swim_tests`.
#[cfg(test)]
mod swim_tests;
// A torch taken under water by a wader and a diver, a tarred one lit again
// at a fire, and a basin filled up to a torch on its wall. See
// `torch_water_tests`.
#[cfg(test)]
mod torch_water_tests;
// A campfire, a torch on a wall and a standing torch under a flood: out where
// they stand, the water in their cells, and a body there in it. See
// `fire_flood_tests`.
#[cfg(test)]
mod fire_flood_tests;
#[cfg(test)]
mod whistle_tests;
#[cfg(test)]
mod crouch_tests;
#[cfg(test)]
mod plunge_tests;
// A raft rowed right round, a look turned round over the shoulder on it and
// the sea carrying it: where the view and the body face against the deck.
// See `raft_tests`.
#[cfg(test)]
mod raft_tests;
// The stones lying at the foot of an outcrop beside a meadow, walked over:
// what a body meets in them. See `stones_tests`.
#[cfg(test)]
mod stones_tests;
// Things lying on the ground: a heap tipped out in one cell, a thing picked
// up by looking at it, a drop and an arrow kept over a quit, a field reaped
// into the pack. See `litter_tests`.
#[cfg(test)]
mod litter_tests;
// The butcher's table: a cleaver driven in and taken back, hares laid on it
// and cut, the blood in the grain and on the hands, the jug that washes it.
// See `butcher_tests`.
#[cfg(test)]
mod butcher_tests;
// The developer console: opened on its key, a setting typed and seen, an
// autoexec, a bind, and the server's give asked of a server that says yes and
// of one that says no. See `console_tests`.
#[cfg(test)]
mod console_tests;
// Grass and the low plants walked through, a tree felled into them, and the
// first minutes of a new world played by hand. See `grass_tests`.
#[cfg(test)]
mod grass_tests;
// The pit kiln loaded to its eight and the clay kiln's minutes, side by
// side: what each is for. See `kilns_tests`.
#[cfg(test)]
mod kilns_tests;

/// One frame, as the game aims for it.
pub const FRAME: f32 = 1.0 / 60.0;

/// How many chunks round the player the client keeps. Small: a scenario
/// is about the few metres in front of it, and every chunk is one more
/// the server generates before the first frame can run.
const RENDER_DISTANCE: i32 = 3;

pub struct Scenario {
    runtime: tokio::runtime::Runtime,
    /// The server, shared with any client that joined this one's
    /// ([`Scenario::join`]). Shut down by whichever of them is dropped last
    /// -- which in a test is the one declared first.
    server: Option<std::sync::Arc<primitive_server::Server>>,
    /// Who this client is on the server, for the doors that act on a named
    /// player (`Server::give_to`): with two clients connected, "the one
    /// connected player" is nobody in particular.
    pub name: String,
    net: NetworkHandle,
    pub welcome: WelcomeInfo,

    pub chunks: ChunkManager,
    light: LightMap,
    arrivals: Arrivals,
    urgent: VecDeque<ChunkPos>,
    dirty_set: MeshQueueSet,
    versions: HashMap<ChunkPos, u64>,

    pub player: Player,
    pub camera: Camera,
    pub input: InputState,
    /// **The player's settings, whole, and not just their keys.** The
    /// frame's own functions are handed a `&ClientSettings` -- the
    /// bindings, the language a refusal is said in, the reach -- and a
    /// harness that kept only the bindings would have had to invent the
    /// rest, which is the same thing as guessing what the game does.
    settings: ClientSettings,
    pub mining: Mining,
    debug: DebugStats,
    pub audio: crate::Audio,
    soundscape: crate::Soundscape,
    /// **The rest of what one frame of the hands needs**, all of it the
    /// frame's own state and none of it invented here: the arm, the rhythm
    /// a blow comes at, the recoil, the "this player is working" flag the
    /// server is told about, the tank a swing is billed to, the cut and
    /// the mouthful under way, and the rod being wound back.
    ///
    /// They are fields because [`crate::frame::hands::step`] is what runs
    /// them. A harness playing its own copy of a swing could pass while
    /// the game struck twice for every blow -- which the game once did.
    hand: hand::Hand,
    strikes: hand::Strikes,
    shake: shake::Shake,
    dig_signal: DigSignal,
    stamina: stamina::Stamina,
    rod_hold: crate::logic::fishing::Hold,
    /// **The shield and the bow**, through the frame's own (`frame::arms`):
    /// the arms this client holds, and what the glass's shield and bow
    /// buttons are holding -- set by a scenario the way a thumb would.
    pub arms: crate::logic::arms::Arms,
    pub thumbs: crate::frame::arms::Thumbs,
    cut: Option<Cut>,
    meal: Option<Meal>,
    meal_sent: Option<Instant>,
    /// What the server last refused, in the player's own language --
    /// or what this side refused before asking. Several gestures never
    /// reach the wire at all and say so here instead (a throw onto the
    /// bank, a set-down with nowhere to set it down), so a scenario that
    /// asserted only on messages could not see them.
    pub notice: Option<(String, Instant)>,
    /// The hand hints said this session, as `run` keeps them
    /// (`ui::hints::tell_the_hand`).
    pub told_hands: crate::ui::hints::Told,
    /// **A line in the water**, as this client draws it: the float the
    /// frame's own `line_frame` throws, and the `Line` arm of the socket
    /// (`logic::fishing::told`) moves. The game's two halves of fishing,
    /// played here as they are played there.
    pub fishing_float: Option<crate::logic::fishing::Float>,
    /// Where `line_frame` puts the float's specks and the rings. Nobody
    /// draws them; they are here because the frame's function wants
    /// somewhere to put them.
    particles: crate::engine::particles::Particles,
    /// Everybody else, and everything that is not a block. Empty in most
    /// scenarios, and the frame's own types all the same, so the frame's
    /// own functions take them without a shim.
    remote: RemotePlayers,
    sim: crate::logic::entities::Entities,
    /// The player's own body under the eye, stepped at the end of every
    /// frame the way `run` steps it (`logic::own_body`).
    pub own_body: crate::logic::own_body::OwnBody,
    death: DeathScreen,

    pub inventory: Inventory,
    pub equipment: primitive_shared::inventory::Equipment,
    pub health: f32,
    pub dead: Option<String>,
    /// Everything the server says about the body: how tired, how hurt,
    /// how thirsty, and whether it is on the ground. The frame's own
    /// type, because the frame's own functions read it -- see
    /// [`Scenario::downed`], which is the one field of it tests ask about
    /// often enough to deserve a name.
    pub body: BodyGauges,
    pub chest_screen: ChestScreen,
    pub station_screen: StationScreen,
    /// The map: the client's survey of the chunks it has been sent, and
    /// the walk the server says this player has made (`logic::map`). Kept
    /// here rather than in a test's own local, because both halves of it
    /// arrive through the frame -- the chunks and the `Trail` -- and a
    /// scenario that built one by hand would be testing neither.
    pub explored: crate::logic::map::ExploredMap,

    /// Every correction the server has sent that the scenario did not ask
    /// for with [`Scenario::stand_at`], with its reason.
    pub corrections: Vec<String>,
    /// Every message from the server except chunks, in order.
    pub heard: Vec<ServerMessage>,
    /// **The sky this client draws**: told by the server's `TimeSync` in
    /// `drain` and run on in `frame`, both as `run` does it. The one clock
    /// on this side the sun, the moon, the stars, the light and the seasons'
    /// pictures are all read from -- so a scenario comparing it with
    /// `Server::world_days` is comparing what a player sees with what is
    /// true (`clock_tests`).
    pub sky: crate::engine::sky::Sky,

    world_ready: bool,
    frames: u64,
    /// Where this scenario's clock started. Every "now" the frame hands
    /// to the client's own machinery is this plus a whole number of
    /// frames -- see [`Scenario::now`].
    epoch: Instant,
    /// When the last frame ran **by the wall**, and the only field here
    /// that is: it holds the floor under a frame's length. See the
    /// module note.
    last_frame: Instant,
    /// **How long the last frame was, as `run` measures one** -- what the
    /// horse is carried by (`Horseback::predict`), where everything else
    /// steps by `FRAME`, which is the harness's own clamp. On the frame's
    /// clock that is the world's frame (`WorldClock::frame`); against a
    /// server on its own wall clock, the wall the frame took.
    took: f32,
    /// The server keeps its own wall clock: see
    /// [`Scenario::with_a_server_on_its_own_clock`].
    by_wall: bool,
    /// The one clock every client on this server shares. See
    /// [`WorldClock`].
    clock: std::sync::Arc<WorldClock>,
    /// Ticks a second the server was started with -- how many of them a
    /// frame owes it.
    tick_hz: f32,
    /// **By the wall**, like `last_frame` and unlike the rest: see the
    /// `maybe_send_transform` call in `frame`.
    last_sent_at: Instant,
    last_sent_transform: Option<(DVec3, f32, f32)>,
    sequence: u32,
    /// A teleport the scenario asked for, and so not a correction.
    expected_move: Option<DVec3>,
    /// ...and, for a second after it lands, the same place again: see the
    /// correction arm of `drain`.
    grace: Option<(DVec3, u64)>,
    /// Frames the jump key is to be reported as freshly pressed.
    jump_edge: bool,
    /// The horse this client is riding, ahead of the server: the frame's own
    /// `Entities::horseback`, stepped by `step_body` the way `run` steps it.
    pub horseback: Option<crate::logic::horseback::Horseback>,
    /// **The deck under the feet, as `run` keeps it** (`logic::riding`): the
    /// oars predicted, the feet and the view carried, the deck settled and
    /// told to the server -- `frame::body`'s statements, in its order. The
    /// harness had none of it, and every scenario stood on dry land; a raft
    /// that stopped carrying its rower round was a thing no scenario could
    /// see (`raft_tests`).
    pub riding: crate::logic::riding::Riding,
    /// The seat the server put the body on, if any, as `run` reads it off
    /// `ServerMessage::Posture` (`Resting::from_wire`): what puts the eye at
    /// a sitter's height on the stern of a raft.
    resting: crate::logic::posture::Resting,
    /// The client's own generator, built the first time a raft is rowed:
    /// what the river's current under it is read from, as `run` reads it
    /// (`WorldGen::river_current`).
    worldgen: Option<primitive_shared::worldgen::WorldGen>,
    /// Whether a picture (`shot`) draws the player's own body round the eye,
    /// as `run` draws it. Off unless a scenario turns it on: see `shots`.
    pub shoot_own_body: bool,
    /// ...and everybody else, as this client plays them back
    /// (`RemotePlayers`): off for the same reason.
    pub shoot_others: bool,
    /// Felled trees in the air, as the game keeps them (`tree_fall`), on the
    /// scenario's own clock.
    pub falls: crate::logic::tree_fall::TreeFalls,
    /// The latest snapshot of every entity the server has sent, by id.
    pub entities: HashMap<primitive_shared::protocol::EntityId, primitive_shared::protocol::EntityState>,
    /// **What the last snapshot held, and nothing older**: what a picture
    /// draws (`shots`). `entities` keeps every animal ever heard of, which is
    /// what a test counting them wants and exactly what a photograph does not
    /// -- a grouse a fox has already carried off was drawn hanging in the air
    /// of the coop it was killed in.
    pub(crate) in_view: Vec<primitive_shared::protocol::EntityState>,
    /// **The developer console, as `run` keeps it** (`crate::console`):
    /// keys go to the same `Console::key` the frame's keyboard handler
    /// calls, and its scripts are stepped once a frame with the same
    /// `commands::step` -- through a game of this harness's settings, world
    /// and socket ([`ConsoleGame`]). Off until [`Scenario::use_console`].
    pub console: crate::console::Console,
    /// Where its `exec` reads: a folder of the test's own.
    console_cfg: std::path::PathBuf,
}

/// **How far the world has got, in frames, and how many ticks that has
/// already bought.** One of these per server, shared by every client on
/// it (`Scenario::join`).
///
/// Why it is shared rather than one per client: two clients on one server
/// are two people in one world, and the world cannot be at two times at
/// once. A per-client counter gets both of the patterns tests use wrong
/// -- interleaved (`until_both`, a stack thrown to a friend) the world would age
/// twice as fast as either player, and taking turns (a guest joins, does
/// something while the host stands still, and leaves) the client standing
/// still would find the world frozen the moment it started stepping
/// again, because the other one had already spent that time. That second
/// one is not hypothetical: it is what
/// `a_rider_who_disconnects_in_the_saddle` did -- the guest's frames
/// bought no ticks at all, so the server never sent an entity snapshot
/// and the horse "never reached the client".
///
/// So: a frame of any client moves the world to one past wherever it
/// already was *for that client*, and never backwards for anyone. A
/// client that has been idle picks the world up where the other left it.
struct WorldClock {
    inner: std::sync::Mutex<WorldClockState>,
    /// **How many of `FRAME` one of the world's frames is** -- 1 but in
    /// `Scenario::with_long_frames`. The world ages by that many a frame
    /// and the wall under a frame is at least that long, while the client
    /// steps its body by `FRAME` alone: the deterministic shape of a frame
    /// `run` clamped short of what it really took.
    stretch: u32,
    /// The server keeps its own wall clock and is never asked for ticks.
    by_wall: bool,
}

#[derive(Default)]
struct WorldClockState {
    /// Frames of scenario time the world has lived through.
    frames: u64,
    /// Ticks already asked of the server for them.
    asked: u64,
}

/// What one client's frame did to the shared clock: where the world is
/// now, and how many ticks the server has been asked for in all.
struct Stepped {
    frames: u64,
    ask: u32,
    ticks: u64,
}

impl WorldClock {
    fn new(stretch: u32, by_wall: bool) -> Self {
        Self { inner: std::sync::Mutex::new(WorldClockState::default()), stretch: stretch.max(1), by_wall }
    }

    /// One of the world's frames, in seconds.
    fn frame(&self) -> f32 {
        FRAME * self.stretch as f32
    }

    /// One frame on, for a client that was at `mine`.
    fn step(&self, mine: u64, tick_hz: f32) -> Stepped {
        let mut state = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let frames = (mine + 1).max(state.frames);
        state.frames = frames;
        let ticks = (frames as f64 * f64::from(tick_hz) * f64::from(self.frame())) as u64;
        let ask = ticks.saturating_sub(state.asked);
        state.asked = ticks.max(state.asked);
        Stepped { frames, ask: ask as u32, ticks }
    }

    fn frames(&self) -> u64 {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).frames
    }
}

/// The server a scenario plays on: the test world, the validator on.
///
/// **The anticheat is on**, unlike a singleplayer world
/// (`ClientSettings::singleplayer_server` turns it off). A scenario is the
/// strictest reading of "did that feel right": a server that corrects the
/// player is a server that would have rubber-banded them in multiplayer,
/// and the hover false-positive out of water was exactly that.
pub fn scenario_settings() -> primitive_server::settings::ServerSettings {
    primitive_server::settings::ServerSettings {
        bind_addr: "127.0.0.1:0".to_string(),
        server_name: "scenario".to_string(),
        world_dir: String::new(),
        plugin_dir: String::new(),
        mod_dir: String::new(),
        stats_interval_secs: 0.0,
        world_preset: primitive_shared::worldgen::Preset::Test,
        view_distance_chunks: RENDER_DISTANCE + 1,
        // Noon, and a day long enough that it stays noon: the peat test
        // wants the sun, and nothing else here wants the night.
        start_time_of_day: 0.5,
        ..Default::default()
    }
}

impl Scenario {
    /// The test world, a player in it, and the ground under them loaded.
    pub fn new() -> Self {
        Self::with(scenario_settings())
    }

    pub fn with(settings: primitive_server::settings::ServerSettings) -> Self {
        Self::started(settings, WorldClock::new(1, false))
    }

    /// The same, but **every frame lasts `stretch` of `FRAME`** -- on the
    /// wall and in the world's ticks -- while the client still steps its
    /// body by `FRAME`: a machine drawing at a fraction of the pace it
    /// aims for, made the same on every run.
    ///
    /// It is what `run` does with a frame longer than its clamp (a tenth of
    /// a second), and what a loaded machine did to the scenarios on the
    /// wall's clock -- where it could not be repeated, since the load is
    /// whoever else is building. `seconds` and `until` still count the
    /// client's frames, so a second of them is `stretch` seconds of world.
    pub fn with_long_frames(settings: primitive_server::settings::ServerSettings, stretch: u32) -> Self {
        Self::started(settings, WorldClock::new(stretch, false))
    }

    /// The same, but **the server keeps its own 20 Hz wall clock** rather
    /// than taking its ticks from the frame.
    ///
    /// For the two scenarios whose subject *is* that clock: the phone put
    /// in a pocket and the computer put to sleep, which assert about what
    /// the world does while nobody is drawing frames at all. A server
    /// that ticked only when a frame asked would make both of them pass
    /// by saying nothing -- there would be no frames, so of course the
    /// world stood still. Everything else wants the frame's clock; see
    /// the module note.
    pub fn with_a_server_on_its_own_clock(settings: primitive_server::settings::ServerSettings) -> Self {
        Self::started(settings, WorldClock::new(1, true))
    }

    /// The same, with **Rust mods** (`rustmod`) on both ends: the server is
    /// started with `mods` as the game hands its own to a local world, and
    /// this client builds its chains from the same set and says them at the
    /// door. The mods are compiled into the test (`mods_tests`), not loaded
    /// from a library -- everything after the `dlopen` is the game's.
    pub fn with_mods(settings: primitive_server::settings::ServerSettings, mods: &'static crate::rustmod::RustModSet) -> Self {
        Self::started_with(settings, WorldClock::new(1, false), mods)
    }

    fn started(settings: primitive_server::settings::ServerSettings, clock: WorldClock) -> Self {
        Self::started_with(settings, clock, crate::rustmod::RustModSet::empty())
    }

    /// The same, but **the player is nobody in particular**: the server's
    /// `local_operator` off, as on a server somebody else runs, where this
    /// player has no operator's password behind their name. What a command
    /// is refused for, it is refused for here (`commands::permission_for`).
    pub fn not_an_operator(settings: primitive_server::settings::ServerSettings) -> Self {
        Self::started_as(settings, WorldClock::new(1, false), crate::rustmod::RustModSet::empty(), false)
    }

    fn started_with(
        settings: primitive_server::settings::ServerSettings,
        clock: WorldClock,
        mods: &'static crate::rustmod::RustModSet,
    ) -> Self {
        Self::started_as(settings, clock, mods, true)
    }

    fn started_as(
        settings: primitive_server::settings::ServerSettings,
        clock: WorldClock,
        mods: &'static crate::rustmod::RustModSet,
        local_operator: bool,
    ) -> Self {
        let by_hand = !clock.by_wall;
        let tick_hz = settings.tick_rate_hz;
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("runtime");
        let options =
            primitive_server::RunOptions { rust_mods: Some(mods), local_operator, ..primitive_server::RunOptions::embedded() };
        let options = if by_hand { options.ticks_by_hand() } else { options };
        let hooks = crate::rustmod::ClientHooks::build(mods);
        let login = network::Login { mods: hooks.door.clone(), ..network::Login::named("scenario") };
        let (server, connection) = runtime.block_on(async {
            let server = primitive_server::start(settings, options)
                .await
                .expect("the server did not start");
            // Sealed, as every connection is, and trusting exactly the key
            // of the server it just started -- the way a singleplayer
            // world is joined (`spawn_singleplayer`).
            let connection = network::connect(
                &server.address().to_string(),
                &login,
                network::Trust::Exactly(server.public_key()),
                None,
            )
            .await
            .expect("the server refused the scenario");
            (server, connection)
        });
        Self::connected(
            runtime,
            std::sync::Arc::new(server),
            connection,
            "scenario",
            tick_hz,
            std::sync::Arc::new(clock),
            hooks,
        )
    }

    /// **Somebody without this server's mods knocks**: a connection with
    /// no Rust mods at all, and what the game would put on its screen when
    /// the server sends it away (`refusal_text`) -- or `None` if it was let
    /// in, which for a server with mods both ends need is the bug.
    pub fn knock_without_mods(&self, language: crate::ui::lang::Language) -> Option<String> {
        let server = self.server.as_ref().expect("a scenario without a server has no door");
        let address = server.address().to_string();
        let key = server.public_key();
        let result = self.runtime.block_on(network::connect(
            &address,
            &network::Login::named("vanilla"),
            network::Trust::Exactly(key),
            None,
        ));
        match result {
            Ok(_) => None,
            Err(network::ConnectError::Refused(reason)) => Some(crate::refusal_text(&reason, language)),
            Err(other) => Some(other.to_string()),
        }
    }

    /// **A second player on the same server**, called `name`: its own
    /// connection, its own chunks, body, pack and screens, played frame by
    /// frame exactly as this one is.
    ///
    /// Why it exists: what matters between two people in one world -- a
    /// stack one of them throws, a horse one of them rides away --
    /// is about what one client is told because of what the *other* did. One
    /// client could only test the server's half of that. Rejected: a second
    /// connection driven by raw messages, with no screens. It would pass
    /// while the second player's screen drew a button in a place its click
    /// did not land, which is the half a player touches. (It was written for
    /// the barter stall, which is gone; the rider and the thrown stack still
    /// use it.)
    ///
    /// Frames are the caller's to interleave (`until_both`): a client that
    /// is not stepped still has its socket read in the background, it just
    /// does not look at what arrived.
    pub fn join(&self, name: &str) -> Scenario {
        let server = std::sync::Arc::clone(self.server.as_ref().expect("a scenario without a server has nobody to join"));
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .expect("runtime");
        let address = server.address().to_string();
        let hooks = std::sync::Arc::clone(&self.net.mods);
        let login = network::Login { mods: hooks.door.clone(), ..network::Login::named(name) };
        let connection = runtime
            .block_on(network::connect(
                &address,
                &login,
                network::Trust::Exactly(server.public_key()),
                None,
            ))
            .expect("the server refused the second player");
        // **The guest joins the world's clock, not a new one.** Its
        // frames are the same frames; a second counter starting at zero
        // would be a second player living in a world that is already an
        // hour old. See `WorldClock`.
        Self::connected(runtime, server, connection, name, self.tick_hz, std::sync::Arc::clone(&self.clock), hooks)
    }

    fn connected(
        runtime: tokio::runtime::Runtime,
        server: std::sync::Arc<primitive_server::Server>,
        connection: network::Connection,
        name: &str,
        tick_hz: f32,
        clock: std::sync::Arc<WorldClock>,
        hooks: std::sync::Arc<crate::rustmod::ClientHooks>,
    ) -> Self {
        let welcome = connection.welcome;
        let mut connection_handle = connection.handle;
        // The Rust mods' frame and channels, on the socket as `run` puts
        // them (`NetworkHandle::mods`).
        connection_handle.mods = std::sync::Arc::clone(&hooks);
        // **The date line, as the game learns it**: from a generator built
        // off the `Welcome`, as `lib.rs` builds its own (`NetworkHandle::wrap`).
        // Only for a planet -- a plane's wrap is the identity, and building a
        // generator here would be a second landing search in every scenario
        // for nothing.
        if let Some(size) = welcome.planet {
            connection_handle.wrap = primitive_shared::worldgen::WorldGen::as_welcomed(
                welcome.world_seed,
                welcome.preset,
                welcome.zone,
                welcome.scale,
                size,
                welcome.landing,
                welcome.origin,
            )
            .wrap();
        }
        let spawn = DVec3::new(welcome.spawn.0, welcome.spawn.1, welcome.spawn.2);
        let settings = ClientSettings::default();
        let mut player = Player::new(spawn, settings.move_speed);
        // ...and their chain over the body's step, as `run` sets it.
        player.chain = hooks.step_chain();
        let mut camera = Camera::new(player.eye_position(), 16.0 / 9.0);
        camera.yaw = 0.0;
        let now = Instant::now();
        // The sky over the session, set as `run` sets it at `Welcome`.
        let mut sky = crate::engine::sky::Sky::new(welcome.time_of_day, welcome.day_length_seconds);
        sky.on_welcome(welcome.time_of_day, welcome.world_days, welcome.clock_jumps);
        let mut scenario = Scenario {
            sky,
            runtime,
            server: Some(server),
            name: name.to_string(),
            net: connection_handle,
            welcome,
            chunks: ChunkManager::new(RENDER_DISTANCE),
            light: LightMap::new(),
            arrivals: Arrivals::default(),
            urgent: VecDeque::new(),
            dirty_set: MeshQueueSet::new(),
            versions: HashMap::new(),
            player,
            camera,
            input: InputState::default(),
            settings,
            mining: Mining::new(),
            debug: DebugStats::default(),
            audio: crate::Audio::silent(),
            soundscape: crate::Soundscape::new(),
            hand: hand::Hand::new(),
            strikes: hand::Strikes::default(),
            shake: shake::Shake::new(0.0),
            dig_signal: DigSignal::default(),
            stamina: stamina::Stamina::new(),
            rod_hold: crate::logic::fishing::Hold::default(),
            arms: crate::logic::arms::Arms::default(),
            thumbs: crate::frame::arms::Thumbs::default(),
            cut: None,
            meal: None,
            meal_sent: None,
            notice: None,
            told_hands: crate::ui::hints::Told::default(),
            fishing_float: None,
            particles: crate::engine::particles::Particles::new(),
            remote: RemotePlayers::default(),
            sim: crate::logic::entities::Entities::default(),
            own_body: crate::logic::own_body::OwnBody::new(),
            death: DeathScreen::new(),
            inventory: Inventory::new(),
            equipment: Default::default(),
            health: 1.0,
            dead: None,
            body: BodyGauges::default(),
            chest_screen: ChestScreen::new(),
            explored: crate::logic::map::ExploredMap::default(),
            station_screen: StationScreen::new(),
            corrections: Vec::new(),
            heard: Vec::new(),
            world_ready: false,
            // Where the world already is, so a guest's first frame is the
            // next one and not the first one ever. See `WorldClock`.
            frames: clock.frames(),
            // ...and the epoch put back behind it by as much, so this
            // client's "now" is still a real-looking instant rather than
            // one an hour in its own future.
            epoch: now
                .checked_sub(Duration::from_secs_f64(clock.frames() as f64 * f64::from(clock.frame())))
                .unwrap_or(now),
            took: clock.frame(),
            by_wall: clock.by_wall,
            clock,
            last_frame: now,
            tick_hz,
            last_sent_at: now,
            last_sent_transform: None,
            sequence: 0,
            expected_move: None,
            grace: None,
            jump_edge: false,
            horseback: None,
            riding: crate::logic::riding::Riding::default(),
            resting: crate::logic::posture::Resting::Standing,
            worldgen: None,
            shoot_own_body: false,
            shoot_others: false,
            falls: Default::default(),
            entities: HashMap::new(),
            in_view: Vec::new(),
            console: crate::console::Console::new(),
            console_cfg: std::path::PathBuf::from(crate::console::commands::CFG_DIR),
        };
        // **A player in a world has the cursor.** The frame refuses to
        // mine without it (`can_mine`), which is right -- the click that
        // grabs the pointer is not also a swing -- and a harness that
        // left it false is a harness in which nothing can ever be dug.
        scenario.input.mouse_grabbed = true;
        let ready = scenario.until(20.0, |s| s.world_ready && s.player.grounded);
        assert!(ready, "the world never arrived round the spawn");
        scenario
    }

    pub fn server(&self) -> &primitive_server::Server {
        self.server.as_ref().expect("server")
    }

    /// How hard the ground is shaking under this player this frame, 0..1:
    /// what their view is doing, as `logic::shake` has it.
    pub fn tremor(&self) -> f32 {
        self.shake.tremor_now()
    }

    /// On the ground, as the server last said. A reading of [`Scenario::body`]
    /// rather than a field of its own: the frame keeps one answer to
    /// "what is this body doing", and two would be two to keep in step.
    pub fn downed(&self) -> Option<primitive_shared::downed::Down> {
        self.body.downed
    }

    // ---- setting the stage ----

    /// Puts blocks into the world as the generator would have, and waits
    /// until this client has been told about every one of them.
    pub fn build(&mut self, cells: &[((i32, i32, i32), BlockId)]) {
        for &((x, y, z), block) in cells {
            self.server().place_block(x, y, z, block);
        }
        // **Twelve hundred frames, and it is not a guess about the world.**
        // What is waited for is the server's own edit coming back down the
        // wire and through chunk integration -- real work on real threads,
        // paced by how busy this machine is and not by anything the test
        // is asserting. A frame is never shorter than a sixtieth of a
        // second of wall time, so this is still at least twenty seconds of
        // real time for the arrivals to use, and more when the machine is
        // loaded. At five seconds it failed about one run in three on a
        // machine with half a dozen builds on it, in whichever scenario
        // happened to be unlucky; a run where the blocks arrive costs the
        // same either way, because `until` returns the moment they do.
        let all_there = self.until(20.0, |s| {
            cells.iter().all(|&((x, y, z), block)| s.chunks.block_at(x, y, z) == Some(block))
        });
        let missing = cells.iter().find(|&&((x, y, z), block)| self.chunks.block_at(x, y, z) != Some(block));
        let has = missing.map(|&((x, y, z), _)| (self.chunks.block_at(x, y, z), self.server().block_at(x, y, z)));
        assert!(all_there, "the client was never told about what was built: {missing:?}, it has {has:?}");
    }

    /// A box of one block, corners inclusive.
    pub fn fill(&mut self, from: (i32, i32, i32), to: (i32, i32, i32), block: BlockId) {
        let mut cells = Vec::new();
        for x in from.0.min(to.0)..=from.0.max(to.0) {
            for y in from.1.min(to.1)..=from.1.max(to.1) {
                for z in from.2.min(to.2)..=from.2.max(to.2) {
                    cells.push(((x, y, z), block));
                }
            }
        }
        self.build(&cells);
    }

    /// Stands the player at a place, the way `/tp` does, and waits until
    /// both sides agree they are there and on their feet. **Not counted
    /// as a correction**: the scenario asked for it.
    pub fn stand_at(&mut self, feet: (f64, f64, f64)) {
        let at = DVec3::new(feet.0, feet.1, feet.2);
        // **Whatever the set-down itself costs is the harness's, not the
        // player's.** A body put down where the chunk under it has not
        // arrived yet falls until it does, and the anticheat reads that as
        // a hundred blocks a second -- a scenario turned red by a busy
        // machine rather than by anything a player did. So: wait for the
        // body to be standing (or swimming, which several scenarios set
        // down into), and forget the corrections that waiting produced.
        // Corrections from here on are the scenario's own.
        //
        // **On the copy that was named, not merely the place.** The client
        // takes every x the server sends to the copy nearest where its
        // player *was* (`ServerMessage::unwrap_near`), and a teleport is no
        // exception: on a planet, a place more than half a lap from the
        // feet lands at the right spot on the globe but a lap from the
        // number asked. That is the game working -- the client lives in a
        // plane round its player -- but a scenario that then asks its
        // client for the block at the number it named asks about a chunk a
        // lap from the one it stands in, which the client is never sent.
        // The date-line scenarios went red exactly so when worlds without a
        // folder took the bounded landing search: it cut the small planet
        // 1024 blocks further west, the line moved from 30720 to 33792 --
        // past half a lap from the spawn -- and the walkway's first block
        // was asked of a chunk the client held as -1987, not 2109. So a
        // long way round is walked in hops of at most a quarter lap, each a
        // real teleport, high in the air where nothing is in the way.
        // The lap of the row it lands in: on a globe a quarter of the
        // equator is more than half the ring of a row near the pole.
        if let Some(lap) = self.net.wrap.ring(primitive_shared::wrap::Row::of(feet.2)).map(f64::from) {
            const SKY: f64 = (primitive_shared::types::CHUNK_SIZE_Y - 8) as f64;
            loop {
                let gap = feet.0 - self.player.position.x;
                if gap.abs() <= lap / 4.0 {
                    break;
                }
                let hop = DVec3::new(self.player.position.x + gap.signum() * lap / 4.0, SKY, feet.2);
                let before = self.corrections.len();
                self.expected_move = Some(hop);
                self.server().teleport_named(&self.name, hop.x as f32, hop.y as f32, hop.z as f32);
                let arrived = self.until(10.0, |s| s.expected_move.is_none());
                assert!(arrived, "the hop to {hop:?} on the way to {feet:?} never came back");
                self.corrections.truncate(before);
            }
        }
        let before = self.corrections.len();
        self.expected_move = Some(at);
        self.server().teleport_named(&self.name, feet.0 as f32, feet.1 as f32, feet.2 as f32);
        let mut arrived = self.until(10.0, |s| s.expected_move.is_none() && s.world_ready);
        // **Waited for as long as the ground keeps coming**, not a fixed ten
        // seconds: while the move is answered and the chunks round the feet
        // are still arriving, ten more seconds a chunk. At eighty degrees on
        // a globe a fresh chunk takes up to 1.2 s of a debug build, two
        // workers make them, and the nine round a teleport landed four runs
        // in eight red beside a busy build -- a harness's clock, not a world
        // that would not arrive. A chunk that never comes still fails here,
        // ten seconds after the last one that did.
        let missing = |s: &Self| {
            let centre = ChunkManager::chunk_for_world_pos(s.player.position.x, s.player.position.z);
            (-1..=1)
                .flat_map(|dx| (-1..=1).map(move |dz| ChunkPos::new(centre.x + dx, centre.z + dz)))
                .filter(|pos| !s.chunks.is_loaded(*pos))
                .count()
        };
        while !arrived && self.expected_move.is_none() {
            let left = missing(self);
            if !self.until(10.0, |s| s.world_ready || missing(s) < left) {
                break;
            }
            arrived = self.world_ready;
        }
        assert!(
            arrived,
            "the teleport to {feet:?} never came back: the player at {:?}, the move {}, the world {}, the chunks round it missing {:?}, corrections {:?}",
            self.player.position,
            if self.expected_move.is_none() { "answered" } else { "never answered" },
            if self.world_ready { "ready" } else { "not ready" },
            {
                let centre = ChunkManager::chunk_for_world_pos(self.player.position.x, self.player.position.z);
                (-1..=1)
                    .flat_map(|dx| (-1..=1).map(move |dz| ChunkPos::new(centre.x + dx, centre.z + dz)))
                    .filter(|pos| !self.chunks.is_loaded(*pos))
                    .collect::<Vec<_>>()
            },
            &self.corrections[before..]
        );
        self.seconds(0.3);
        self.until(2.0, |s| s.player.grounded || s.player.in_water);
        // **Standing where it was asked, or saying so here.** The
        // corrections above are forgotten, and one of them once put the
        // player straight back where they came from: the transform already
        // in the socket from the old place was taken by the server after
        // the teleport (`anticheat::TELEPORT_FENCE`), and the scenario
        // carried on from the spawn -- a hill walked from the wrong place,
        // reported as a hill a body could not climb.
        let wrap = self.net.wrap;
        let off = (wrap.near(feet.0, primitive_shared::wrap::Row::of(feet.2), self.player.position.x) - self.player.position.x)
            .hypot(feet.2 - self.player.position.z);
        assert!(
            off < 1.5,
            "set down at {feet:?}, standing at {:?}: {:?}",
            self.player.position,
            &self.corrections[before..]
        );
        self.corrections.truncate(before);
    }

    /// Gives the player something, and waits until the pack says so.
    pub fn give(&mut self, block: BlockId, count: u32) {
        let before = self.inventory.count(block);
        assert_eq!(self.server().give_to(&self.name, block, count), 0, "{count} of it did not fit");
        let got = self.until(5.0, |s| s.inventory.count(block) >= before + count);
        assert!(got, "the pack never showed what was given");
    }

    /// Selects the hotbar square holding `block`.
    pub fn select(&mut self, block: BlockId) {
        let slot = (0..crate::logic::inventory::HOTBAR_SLOTS)
            .find(|&s| self.inventory.block_in(s).is_some_and(|b| primitive_shared::types::block_kind(b) == primitive_shared::types::block_kind(block)))
            .unwrap_or_else(|| panic!("{} is not on the hotbar", primitive_shared::types::block_name(block)));
        self.input.hotbar_slot = slot;
        // The frame tells the server whenever the square changes; a
        // placement spends from the square the *server* thinks is held.
        self.net.send(ClientMessage::SelectSlot { slot: slot as u8 });
        self.frames(3);
    }

    // ---- looking ----

    /// How far below the feet what is drawn trails them: a horse's climb
    /// being eased in (`Horseback::view_lag`), which `run` takes off the
    /// body under the eye as it takes off the view.
    fn trail(&self) -> DVec3 {
        DVec3::Y * f64::from(self.horseback.as_ref().map_or(0.0, |horseback| horseback.view_lag()))
    }

    /// Where the camera is for the look it has: the eye. What the ray is
    /// cast from, as in the game.
    fn placed_eye(&self) -> DVec3 {
        // On a seat, a sitter's eye (`Resting::eye`), as `run` places it --
        // the rower on the stern of a raft. Only a seat: the saddle's eye is
        // the horse's to place (`step_body`).
        match self.resting {
            crate::logic::posture::Resting::Sitting { .. } => self.resting.eye(self.player.position),
            _ => self.player.eye_position(),
        }
    }

    /// The raft the feet are on, as it was drawn this frame: its id and its
    /// deck.
    pub fn aboard(&self) -> Option<(primitive_shared::protocol::EntityId, primitive_shared::raft::Body)> {
        self.riding.aboard_raft()
    }

    /// Every raft this client draws, as it draws it this frame.
    pub fn rafts(&self) -> Vec<crate::logic::riding::RaftPose> {
        self.sim.rafts()
    }

    /// The raft this client is rowing, as it predicts it.
    pub fn rowing(&self) -> Option<crate::logic::riding::Steering> {
        self.sim.steering().copied()
    }

    /// **The drawn eye off the water's lid, as `run` keeps it**
    /// (`posture::clear_of_the_lid`), on the side the underwater fog is
    /// drawn for: a harness that left it in the band would photograph the
    /// pool's bed through a clipped lid that no player sees any more.
    /// `shake` is the view's own offset this frame before it (the horse's
    /// climb); the clearance goes on top of it, the view's and not the ray's.
    fn keep_the_eye_off_the_lid(&mut self, shake: Vec3) {
        self.camera.shake = shake;
        let chunks = &self.chunks;
        let under = self.resting.head_under_water(self.player.position, self.player.submerged, |x, y, z| chunks.wet_block_at(x, y, z));
        let drawn = self.camera.eye();
        let cleared = crate::logic::posture::clear_of_the_lid(drawn, under, f64::from(self.camera.near_reach()), |x, y, z| {
            chunks.wet_block_at(x, y, z)
        });
        self.camera.shake += (cleared - drawn).as_vec3();
    }

    /// Turns the head to look at a point from the eye (`placed_eye`).
    pub fn look_at(&mut self, point: DVec3) {
        let dir = (point - self.placed_eye()).as_vec3().normalize();
        self.camera.yaw = dir.z.atan2(dir.x);
        self.camera.pitch = dir.y.asin();
        self.camera.position = self.placed_eye();
    }

    /// Turns to look at the middle of a face of a cell: `face` is the
    /// outward normal, (0, 1, 0) for the top.
    pub fn look_at_face(&mut self, cell: (i32, i32, i32), face: (i32, i32, i32)) {
        let middle = DVec3::new(cell.0 as f64 + 0.5, cell.1 as f64 + 0.5, cell.2 as f64 + 0.5);
        let offset = DVec3::new(face.0 as f64, face.1 as f64, face.2 as f64) * 0.49;
        self.look_at(middle + offset);
    }

    /// Faces a compass direction along the ground: yaw 0 is +x.
    pub fn face(&mut self, yaw: f32) {
        self.camera.yaw = yaw;
        self.camera.pitch = 0.0;
    }

    /// What the crosshair is on, as the right click sees it.
    pub fn aimed(&self) -> Option<((i32, i32, i32), BlockId)> {
        crate::aimed_block(&self.chunks, &self.camera)
    }

    // ---- hands ----

    pub fn hold(&mut self, action: Action) {
        let key = self.settings.keybinds.key(action).expect("an unbound action");
        self.input.set_key(key, true);
        if action == Action::Jump {
            self.jump_edge = true;
        }
    }

    pub fn release(&mut self, action: Action) {
        let key = self.settings.keybinds.key(action).expect("an unbound action");
        self.input.set_key(key, false);
    }

    pub fn release_all(&mut self) {
        self.input.release_all();
    }

    pub fn key(&mut self, key: Key, down: bool) {
        self.input.set_key(key, down);
    }

    /// **Bends down for the thing lying at `at`**, as a player does: looks
    /// at it and taps the pick-up key, through the frame's own hands
    /// (`frame::interact::pick_up_aimed`). Nothing on the ground reaches the
    /// pack any other way; a scenario that used to walk onto its drops walks
    /// up to them and calls this.
    pub fn pick_up_at(&mut self, at: DVec3) {
        self.look_at(at);
        self.frame();
        self.key(Key::KeyE, true);
        self.frame();
        self.key(Key::KeyE, false);
        self.frame();
    }

    /// **The line under the crosshair** -- «E — поднять» -- as `run` would
    /// draw it on this frame on a keyboard (`interact::pick_up_hint`, the
    /// one function both call), or `None`.
    pub fn pick_up_hint(&self) -> Option<String> {
        crate::frame::interact::pick_up_hint(
            self.world_ready && !self.death.is_open() && self.body.downed.is_none(),
            &self.camera,
            &self.chunks,
            &self.sim,
            &self.settings.keybinds,
            self.settings.language,
            false,
        )
    }

    /// Every thing lying within `reach` of the feet, bent down for one at a
    /// time (`pick_up_at`), nearest first, until nothing is left lying.
    ///
    /// **One press, then wait for what it took to be gone, then the next.**
    /// It was one press per thing in the view, three frames apart, each aimed
    /// at where that thing lay. A hole dug three blocks deep has the turf's
    /// earth, the dirt and the clay lying in it at one point, and the
    /// crosshair at that point takes whichever the client still shows
    /// there; a press made before the snapshot without the last one taken
    /// had come in reached for that one again and got nothing. Three presses
    /// for three heaps left one behind, and which one was the sockets'
    /// timing: `a_player_who_walks_to_the_brink_of_a_bank_sees_the_clay_in_its_face`
    /// went red in ten runs of thirty-two with four copies of it running at
    /// once, with the clay still lying in the hole and the pack empty. The
    /// cactus scenario called this twice in a row for the same reason. A
    /// player presses, sees the heap go, and presses again; so does this.
    ///
    /// **Bounded**: a thing still there a second after the press that
    /// reached for it -- a full pack, a heap the crosshair cannot find -- is
    /// left where it is, and no round makes more than `MOST` presses.
    pub fn pick_up_round(&mut self, reach: f64) {
        const MOST: usize = 32;
        let is_lying = |e: &primitive_shared::protocol::EntityState| {
            matches!(e.kind, primitive_shared::protocol::EntityKind::Item { .. })
        };
        let mut left: Vec<primitive_shared::protocol::EntityId> = Vec::new();
        for _ in 0..MOST {
            let here = self.feet();
            // The last snapshot's, not everything ever heard: what was picked
            // up a moment ago is not in it.
            let nearest = self
                .in_view
                .iter()
                .filter(|e| is_lying(e) && !left.contains(&e.id))
                .map(|e| (e.id, DVec3::new(e.x, e.y, e.z)))
                .filter(|(_, at)| at.distance(here) <= reach)
                .min_by(|a, b| a.1.distance(here).total_cmp(&b.1.distance(here)));
            let Some((id, at)) = nearest else { break };
            self.look_at(at);
            self.frame();
            // What the press will take, which among things lying at one
            // point need not be the one aimed at.
            let reached = crate::frame::interact::aimed_pickup(&self.camera, &self.chunks, &self.sim).unwrap_or(id);
            self.key(Key::KeyE, true);
            self.frame();
            self.key(Key::KeyE, false);
            self.frame();
            if !self.until(1.0, |s| !s.in_view.iter().any(|e| e.id == reached)) {
                left.extend([reached, id]);
            }
        }
        self.seconds(0.3);
    }

    /// **The right click, through the frame's own dispatch.**
    ///
    /// It was a copy of that arm: the harness decided for itself what a
    /// blaze, a set-down, a station, a chest and a placement sent, and
    /// panicked on everything it had not been taught. So a scenario
    /// could pass while the game did something else with the same
    /// click, and a gesture the game grew was a gesture the harness
    /// refused to play.
    ///
    /// Now it is [`crate::frame::interact::right_click_on_the_world`],
    /// which is the function the game calls -- after
    /// [`crate::frame::interact::right_click_on_an_animal`], in the game's
    /// order, so a click at a horse or a ewe is the click a player makes.
    /// What stays outside it is a raft and somebody lying on the ground.
    pub fn use_aimed(&mut self) {
        let held = self.inventory.block_in(self.input.hotbar_slot);
        // A thing lying in the crosshair first, as `on_mouse_button` asks.
        if crate::frame::interact::right_click_on_a_thing_lying(held, &self.net, &self.camera, &self.chunks, &self.sim, &mut self.debug) {
            return;
        }
        if crate::frame::interact::right_click_on_an_animal(
            held,
            self.horseback.is_some(),
            &self.settings,
            Some(&self.net),
            &self.camera,
            &self.input,
            &self.chunks,
            &self.sim,
            &mut self.debug,
        ) {
            return;
        }
        crate::frame::interact::right_click_on_the_world(
            // No second finger on a test's glass: the modifier a
            // scenario means is the sprint key it is holding.
            false,
            held,
            &self.settings,
            Some(&self.net),
            &self.audio,
            &self.player,
            &self.camera,
            &self.body,
            &self.sim,
            &[],
            &self.input,
            &self.inventory,
            &mut self.chunks,
            &mut self.light,
            &mut self.arrivals,
            &mut self.urgent,
            &mut self.dirty_set,
            &mut self.versions,
            &mut self.chest_screen,
            &mut self.station_screen,
            &mut self.mining,
            &mut self.hand,
            &mut self.cut,
            &mut self.meal,
            &mut self.notice,
            &mut self.debug,
        );
    }

    /// Shuts whatever container screen is open, as Escape does.
    pub fn close_screens(&mut self) {
        crate::close_chest(&mut self.chest_screen, Some(&self.net), &mut self.debug);
        crate::close_station(&mut self.station_screen, Some(&self.net), &mut self.debug);
    }

    /// A click at `cursor` on the open container screen, through the
    /// screen's own hit test and `click`, and whatever it asks sent the way
    /// the frame sends it (`crate::chest_intent_message`). `cursor` is in
    /// the screen's own space -- a rect's centre from `chest_screen`.
    pub fn chest_click(&mut self, cursor: (f32, f32)) {
        self.chest_screen.set_cursor(Some(cursor));
        let intent = self.chest_screen.click(&self.inventory, crate::ui::inventory_screen::Button::Left, false, false);
        if let Some(message) = intent.and_then(crate::chest_intent_message) {
            self.net.send(message);
        }
    }

    /// The same, shift held: a stack straight across.
    pub fn chest_shift_click(&mut self, cursor: (f32, f32)) {
        self.chest_screen.set_cursor(Some(cursor));
        let intent = self.chest_screen.click(&self.inventory, crate::ui::inventory_screen::Button::Left, true, false);
        if let Some(message) = intent.and_then(crate::chest_intent_message) {
            self.net.send(message);
        }
    }

    /// Sends a message the way a screen's click would have. For the
    /// gestures whose screen logic is its own test (a shift-click in the
    /// chest grid): the scenario says what was clicked, the wire is real.
    pub fn send(&mut self, message: ClientMessage) {
        self.net.send(message);
    }

    /// The player's settings, as the frame reads them.
    pub fn settings(&self) -> &ClientSettings {
        &self.settings
    }

    /// Switches the developer console on, as its settings row does, with
    /// `exec` reading `cfg_dir` -- and runs its `autoexec` there, as the
    /// game does the first frame the console is on.
    pub fn use_console(&mut self, cfg_dir: std::path::PathBuf) {
        self.settings.dev_console = true;
        crate::console::commands::autoexec(&mut self.console, &cfg_dir);
        self.console_cfg = cfg_dir;
    }

    /// A key pressed and let go, as the frame's keyboard handler hands it
    /// to the console -- and, for a key the console passes on, to the
    /// console's binds, as the world's part of that handler does.
    pub fn console_key(&mut self, key: Key, typed: &str) -> crate::console::Keyed {
        let text: crate::platform::Text = typed.chars().collect();
        let now = self.now();
        let enabled = self.settings.dev_console;
        let keyed = self.console.key(enabled, Some(key), text, true, false, false, false, false, now);
        if keyed == crate::console::Keyed::Passed && enabled {
            self.console.key_bound(key, true, false);
        }
        let up = self.console.key(enabled, Some(key), crate::platform::Text::default(), false, false, false, false, false, now);
        if up == crate::console::Keyed::Passed && enabled {
            self.console.key_bound(key, false, false);
        }
        keyed
    }

    /// Types `line` into the open console a character at a time, each a
    /// keystroke with no key the game names, as a layout's letters arrive.
    pub fn console_type(&mut self, line: &str) {
        let now = self.now();
        for c in line.chars() {
            let text: crate::platform::Text = std::iter::once(c).collect();
            self.console.key(self.settings.dev_console, None, text, true, false, false, false, false, now);
        }
    }

    /// One frame of the console's scripts.
    fn console_step(&mut self) {
        if !self.settings.dev_console {
            return;
        }
        let mut game = ConsoleGame {
            settings: &mut self.settings,
            camera: &mut self.camera,
            chunks: &mut self.chunks,
            net: &self.net,
            debug: &mut self.debug,
            cfg: &self.console_cfg,
            server_view_distance: self.welcome.server_view_distance,
        };
        crate::console::commands::step(&mut self.console, &mut game, FRAME);
    }

    /// **The knife drawn across the hide**, through the screen's own pointer:
    /// laid on the first cell, drawn to each of the rest a frame apart --
    /// `frames_a_cell` frames on each, the speed of the drag -- and lifted.
    /// Cells are (`x`, `y`) on the hide's grid, the way its rows are written
    /// (`scraping::lay_out`); the cursor goes to the middle of each cell as
    /// the screen draws it (`scrape_screen::Panel::cell`), so a stroke here is
    /// the stroke a mouse makes there.
    pub fn scrape_stroke(&mut self, cells: &[(u8, u8)], frames_a_cell: u32) {
        let Some(work) = self.station_screen.work() else {
            return;
        };
        let panel = work.panel();
        let centre = |(x, y): (u8, u8)| {
            let rect = panel.cell(x, y);
            (rect.centre_x(), rect.centre_y())
        };
        let Some((&first, rest)) = cells.split_first() else {
            return;
        };
        self.station_screen.set_cursor(Some(centre(first)));
        if let Some(intent) = self.station_screen.click() {
            crate::send_station_intent(intent, &mut self.station_screen, &self.net, &mut self.debug, &self.audio);
        }
        for &cell in rest {
            self.frames(frames_a_cell.max(1));
            self.station_screen.set_cursor(Some(centre(cell)));
        }
        self.frames(frames_a_cell.max(1));
        self.station_screen.release();
        self.station_screen.set_cursor(None);
        // The knife is lifted and laid down again a few frames later, as a
        // hand does: a stroke begun the frame the last one ended would be a
        // touch the worker refuses (`handwork::Hand::lift_ms`).
        self.frames(4);
    }

    /// A press on one of the hide's two buttons -- `done` or CANCEL --
    /// through the screen's own hit test.
    pub fn scrape_button(&mut self, done: bool) {
        let Some(work) = self.station_screen.work() else {
            return;
        };
        let panel = work.panel();
        let rect = if done { panel.done } else { panel.cancel };
        self.station_screen.set_cursor(Some((rect.centre_x(), rect.centre_y())));
        let intent = self.station_screen.click();
        self.station_screen.release();
        self.station_screen.set_cursor(None);
        match intent {
            Some(crate::ui::station_screen::Intent::Close) => {
                crate::close_station(&mut self.station_screen, Some(&self.net), &mut self.debug);
            }
            Some(intent) => {
                crate::send_station_intent(intent, &mut self.station_screen, &self.net, &mut self.debug, &self.audio);
            }
            None => {}
        }
    }

    /// The space bar at an open station, through the screen's own `press`.
    pub fn station_press(&mut self) {
        if let Some(intent) = self.station_screen.press() {
            crate::send_station_intent(intent, &mut self.station_screen, &self.net, &mut self.debug, &self.audio);
        }
    }

    /// A click on a job's row of the open station, through the screen's
    /// own hit-test and `click` -- the cursor put in the middle of the row
    /// the screen draws for it.
    ///
    /// **Through `click`, not by sending `Begin`**: the screen remembers
    /// which job it asked for (`pending`) and only starts its bar when the
    /// server's seed comes back for it. The first version of this sent the
    /// message itself, the server began, and the screen sat still -- the
    /// same screen, from the player's side, as a station that never
    /// answers.
    pub fn station_begin(&mut self, job: primitive_shared::minigame::Job) {
        use crate::ui::station_screen::{jobs_of, Panel};
        let game = job.game();
        let index = jobs_of(game).iter().position(|&j| j == job).expect("a job this station does not offer");
        let row = Panel::for_game(game).row(index);
        self.station_screen.set_cursor(Some((row.centre_x(), row.centre_y())));
        let intent = self.station_screen.click();
        self.station_screen.set_cursor(None);
        let intent = intent.expect("the job's row did not answer a click");
        crate::send_station_intent(intent, &mut self.station_screen, &self.net, &mut self.debug, &self.audio);
    }

    // ---- time ----

    /// **The scenario's own clock**: the frame counter, in the shape the
    /// client's machinery expects a clock in.
    ///
    /// Everything the frame hands a "now" to -- the transform's send
    /// rate, the chunk manager's unload timers, the reins' resend, the
    /// placement's settle -- takes an `Instant`, so a counter can be one
    /// without a single signature changing. Monotonic and always behind
    /// the wall, because a frame is never shorter than `FRAME` of it.
    fn now(&self) -> Instant {
        self.epoch + Duration::from_secs_f64(self.frames as f64 * f64::from(self.clock.frame()))
    }

    /// **The world ages by the frame, not by the wall.**
    ///
    /// The server was started with its ticks in this client's hands
    /// (`RunOptions::ticks_by_hand`); this is the hand. After frame *n*
    /// the server has run exactly `n * tick_hz / 60` ticks -- on an idle
    /// machine, which is what it did before, and on a machine with half a
    /// dozen builds on it, which is what it did not.
    ///
    /// **Waited for, not merely asked for.** A scenario reads the
    /// server's own state the line after it stops stepping
    /// (`s.server().asleep(...)`, `horse_gear`, `player_riding`), and a
    /// pile of unspent asks would mean reading a world a dozen ticks
    /// behind the one the frames drove. So the frame does not return
    /// until the tick it bought has been run.
    fn pace_the_world(&mut self) {
        let stepped = self.clock.step(self.frames, self.tick_hz);
        // Picked up where another client left it, if one has been
        // stepping while this one stood still. See `WorldClock`.
        self.frames = stepped.frames;
        let server = self.server.as_ref().expect("a scenario without a server has no world to age");
        if stepped.ask > 0 {
            server.ask_for_ticks(stepped.ask);
        }
        // The cap is wall time and it is not a timing assertion: it is
        // the difference between a test that fails and a suite that
        // hangs. Nothing asserts on it, and a tick that took thirty
        // seconds is a broken server, not a busy machine.
        const GIVE_UP: Duration = Duration::from_secs(30);
        assert!(
            server.wait_for_ticks(stepped.ticks, GIVE_UP),
            "the server did not run tick {} within {GIVE_UP:?} -- it is not ticking at all",
            stepped.ticks
        );
    }

    /// One frame of the game, as `run` orders it: the world aged by one
    /// frame's worth, the socket, the chunks asked for, the body, the
    /// hands, what is sent back.
    pub fn frame(&mut self) {
        // **Never shorter than a frame of wall time, and never catching
        // up.** The only thing here that reads the wall, and the module
        // note says what it is for: the anticheat bills a player by
        // `Instant::now()`, so a harness that ran faster than the wall
        // would be corrected for speed.
        let due = self.last_frame + Duration::from_secs_f32(self.clock.frame());
        let wall = Instant::now();
        if due > wall {
            std::thread::sleep(due - wall);
        }
        let (was, wall) = (self.last_frame, Instant::now());
        self.last_frame = wall;
        // The frame's own length, as `run` measures it, for the horse: on
        // the frame's clock what the world ages by, and against a server on
        // the wall's, the wall -- which is the only clock that server has.
        self.took = if self.by_wall { (wall - was).as_secs_f32() } else { self.clock.frame() };
        // One frame on, and the world with it: `pace_the_world` is what
        // moves `frames`, because the world's clock is shared and this
        // client's is only its own view of it.
        self.pace_the_world();
        let now = self.now();

        self.drain();
        // The developer console's turn, where `run` gives it one: after the
        // messages, before the body.
        self.console_step();
        // The sky run on by the frame's whole length, as `run` runs it --
        // not the tenth of a second the body's step is clamped to. See the
        // `sky.tick` call there.
        self.sky.tick(self.took);
        // The owner's hook and the presentation mailbox, where the game's
        // frame empties them: after the messages. No chat log here.
        crate::game::frame(
            &crate::game::View {
                chunks: &self.chunks,
                camera: &self.camera,
                player: &self.player,
                settings: &self.settings,
                health: self.health,
                slot: self.input.hotbar_slot,
                holding: self.inventory.block_in(self.input.hotbar_slot).unwrap_or(primitive_shared::types::BLOCK_AIR),
                stamina: self.stamina.fraction(),
            },
            &mut self.notice,
            None,
            &self.audio,
        );
        // The Rust mods' frame, where `run` runs it: after the game's own
        // hook, before the body.
        if !self.net.mods.frame.is_empty() {
            let mods = std::sync::Arc::clone(&self.net.mods);
            mods.run_frame(&mut crate::rustmod::Frame {
                player: &mut self.player,
                camera: &mut self.camera,
                net: &self.net,
                dt: FRAME,
            });
        }
        // The map's own streaming phase, as the frame runs it -- with no
        // budget, because a scenario has no frame to be late for and a
        // half-surveyed map is a test that passes on a fast machine.
        self.explored.catch_up(&self.chunks, Duration::from_secs(1));
        for at in self.explored.take_lost_marks() {
            self.net.send(ClientMessage::ForgetMark { global_x: at.0, global_y: at.1, global_z: at.2 });
        }

        let player_chunk = ChunkManager::chunk_for_world_pos(self.player.position.x, self.player.position.z);
        let (to_request, to_unload) = self.chunks.update(player_chunk, now);
        for batch in to_request.chunks(crate::MAX_REQUEST_BATCH) {
            self.net.send(ClientMessage::RequestChunks(batch.to_vec()));
        }
        for pos in to_unload {
            self.chunks.unload(pos);
            self.light.unload_chunk(pos);
        }
        if !self.world_ready && self.chunks.is_area_ready(player_chunk) {
            self.world_ready = true;
        }

        // Everybody else, played back the way `run` plays them.
        self.remote.tick(FRAME);
        // ...and the dead remembered on their bodies, as the game's frame does.
        self.remote.keep_the_dead(&self.chunks);
        self.chunks.set_body_figures(crate::net::remote_players::body_figures(&self.remote, &self.chunks));
        self.sim.tick_at(now, FRAME);
        // The prints wear on as `run` wears them, under the server's sky.
        let weather = self.server().weather();
        self.sim.tracks.wear(FRAME, weather);
        // The view's own motion, for what the ground does to it: no stride
        // (a scenario's walk is not what is being looked at), the shaking.
        self.shake.update(FRAME, 0.0, self.player.grounded, false);
        if self.world_ready && self.dead.is_none() {
            self.step_body();
            // The body's own splash, as `frame::effects` throws it
            // (`Particles::watch_the_body`).
            self.particles.watch_the_body(&self.player);
            // No pick on the ground: `run`'s `can_mine`.
            if self.body.downed.is_none() {
                self.step_arms();
                self.step_hands();
                self.step_line();
            }
        }
        // This player's arrows handed to the entity list, as `run` hands
        // them after the arms: what `arrows_seen` counts is what is drawn.
        self.sim.set_own_arrows(&self.arms, self.welcome.your_id);
        // The body under the eye, once the eye is where this frame put it,
        // working on the hand's blow (`OwnBody::follow_hand`).
        let held = self.inventory.block_in(self.input.hotbar_slot);
        // The deck under the feet came about and moved on: so does the body,
        // as `run` carries it.
        self.own_body.carried(self.riding.turned_this_frame(), self.riding.shifted_this_frame());
        self.own_body.set_local_view(self.camera.aspect, self.player.crouched, self.player.eye_drop());
        self.own_body.step_local(
            FRAME,
            &crate::logic::own_body::Moment {
                feet: self.player.position - self.trail(),
                look_yaw: self.camera.yaw,
                pitch: self.camera.pitch,
                on_ground: self.player.grounded,
                own: self.remote.own_state(),
                horse_yaw: self.horseback.as_ref().map(|horseback| horseback.body.yaw),
                oars_yaw: self.sim.steering().map(|steering| steering.body.yaw),
                free_look: None,
                fov_y: self.camera.fov_y_radians,
            },
            held,
            None,
        );
        self.own_body.follow_hand(self.hand.body_motion(self.own_body.visual_slot(held)).stroke);
        // ...and what of it is in a wall left out, as `run` leaves it --
        // `PRIMITIVE_SCENARIO_BODY_IN_WALLS=1` draws all of it, walls or not,
        // the "before" of `backing_tests` from the same binary.
        if std::env::var_os("PRIMITIVE_SCENARIO_BODY_IN_WALLS").is_none() {
            self.own_body.fit_to_walls(&self.chunks, self.player.position.y);
            let (chunks, drawn_at, floor) = (&self.chunks, self.player.position - self.trail(), self.player.position.y);
            self.own_body.leave_out_the_buried(FRAME, |corners| crate::logic::physics::box_in_solid(chunks, drawn_at, floor, corners));
        }

        // **This one keeps the wall, and it is the keepalive that says
        // why.** Everything else the frame times is the client talking to
        // itself; this is the client talking to the server, and the
        // server decides a player is gone after `client_timeout_secs` of
        // *its* seconds. `run` sends ten a second by the wall, so a
        // scenario that sent ten a simulated second would, on a loaded
        // machine where a frame takes a fifth of a second, speak once
        // every one and a half -- and a world with a short fuse
        // (`impatient_world`) kicked it for silence. Sending oftener
        // than the body moves is safe by construction: the validator's
        // speed budget is blocks against wall seconds, and smaller steps
        // over the same wall are a slower player, never a faster one.
        //
        // **On a deck, a place on the deck**, as `run` sends it
        // (`Riding::deck_message`), on the same terms and by the same wall.
        let interval = Duration::from_secs_f32(1.0 / crate::settings::ClientSettings::default().player_update_hz);
        let deck = self.riding.deck_message(
            self.player.position,
            self.camera.yaw,
            self.camera.pitch,
            self.player.grounded,
            self.last_frame,
            interval,
            &mut self.sequence,
        );
        match deck {
            crate::logic::riding::DeckTransform::Send(message) => {
                self.net.send(message);
            }
            crate::logic::riding::DeckTransform::Quiet => {}
            crate::logic::riding::DeckTransform::NotAboard => {
                crate::maybe_send_transform(
                    &self.net,
                    &self.player,
                    &self.camera,
                    self.last_frame,
                    // ...and the place stamped with the frame's own clock, which is
                    // what the body moved by and what another client plays it back
                    // on: stamped by the wall, a loaded machine's slow frames drew
                    // the friend standing still on a third of them.
                    self.now(),
                    Duration::from_secs_f32(1.0 / crate::settings::ClientSettings::default().player_update_hz),
                    &mut self.last_sent_at,
                    &mut self.last_sent_transform,
                    &mut self.sequence,
                    &mut self.debug,
                );
            }
        }
        // What the frame's mesher does with an edited chunk, done here and
        // now: rebuilt, and the lids it left out handed to the frame
        // (`ChunkManager::note_meshed_lids`). Without this a lid would
        // never swing, exactly as in the game if the mesh never landed.
        while let Some(pos) = self.urgent.pop_front() {
            self.dirty_set.remove(&pos);
            let (_, left_out) = self.build_mesh(pos);
            self.chunks.note_meshed_lids(pos, &left_out);
        }
        if let Some(intent) = self.station_screen.poll() {
            crate::send_station_intent(intent, &mut self.station_screen, &self.net, &mut self.debug, &self.audio);
        }
        crate::frame::screens::hide_sounds(&mut self.station_screen, &self.audio);
        self.chunks.advance_lids(FRAME);
        self.input.end_frame();
        self.jump_edge = false;
    }

    fn step_body(&mut self) {
        let frozen = self.chest_screen.is_open() || self.station_screen.is_open();
        // **On a horse the keys ride**, exactly as `run` has them (the horse
        // block after the raft's there): the reins off the same wish, the
        // horse predicted, the reins sent, the body put on the saddle and not
        // stepped.
        if let Some(mut horseback) = self.horseback.take() {
            let wish = if frozen { Vec3::ZERO } else { crate::wish_direction(&self.input, self.camera.yaw, &self.settings.keybinds) };
            let (forward, turn) = crate::logic::horseback::Horseback::axes(
                wish.dot(self.camera.forward_horizontal()),
                wish.dot(self.camera.right_horizontal()),
                self.input.stick_speed(),
            );
            let reins = crate::logic::horseback::Horseback::reins_from_keys(
                forward,
                turn,
                !frozen && (self.input.action_down(&self.settings.keybinds, Action::Sprint) || self.input.stick_sprinting()),
                !frozen && self.input.action_down(&self.settings.keybinds, Action::Rein),
                !frozen && (self.jump_edge || self.input.action_pressed(&self.settings.keybinds, Action::Jump)),
            );
            // Getting down, a latch, and the view carried round with the
            // horse, as `frame::body` has them.
            if !frozen && forward.abs() > 0.05 {
                horseback.call_off_down();
            } else if !frozen && self.input.action_pressed(&self.settings.keybinds, Action::Rein) {
                horseback.ask_down(self.now());
            }
            let yaw_before = horseback.body.yaw;
            // **By the frame's own length (`took`), as `run` carries it**
            // (`Horseback::predict`). It was by the wall once, which on the
            // frame's clock was wrong: the server's horse moved one tick per
            // three frames, and a horse predicted by a debug frame's
            // twentieth went three times as fast as the real one. Then it was
            // by `FRAME`, which is wrong on any other clock: against a server
            // on the wall, a busy machine's frames ran three and four times
            // long and the horse was carried a quarter of the way. `took` is
            // the world's frame on the frame's clock, and the wall on the
            // wall's -- the length the server's horse had.
            horseback.predict(reins, &|x, y, z| self.chunks.block_at(x, y, z), self.took);
            horseback.carry_look(yaw_before, &mut self.camera.yaw);
            // **The reins by the wall**, as the transform below, and for its
            // reason: the server lets them lapse after a second of *its*
            // time (`REINS_TIMEOUT`), and `run` resends them by the wall.
            // Timed by the frame counter, a quarter second of resend was
            // fifteen frames, and against a server on its own clock a busy
            // machine's fifteen frames were past that second: the server's
            // horse went slack under a rider still holding the gallop.
            // Sending oftener than that is never wrong.
            if let Some(message) = horseback.rein_message(self.last_frame) {
                self.net.send(message);
            }
            if let Some(message) = horseback.down_message(self.now()) {
                self.net.send(message);
            }
            self.player.position = horseback.rider_feet();
            self.player.velocity = Vec3::ZERO;
            self.player.grounded = horseback.body.on_ground;
            // **The eye over the seat, as `run` puts it** (`Resting::Astride`),
            // and not the standing eye over the saddle's feet: a scenario
            // that rode with its eye half a block over the rider's was
            // asserting about a view no player has.
            let astride = crate::logic::posture::Resting::Astride;
            let eye = astride.eye(self.player.position);
            self.camera.position = astride.ducked(eye, |x, y, z| self.chunks.block_at(x, y, z));
            // ...the climb eased in on the view, as `run` takes it off
            // (`Horseback::view_lag`), and the horse drawn where it is
            // ridden (`Entities::set_ridden`).
            self.keep_the_eye_off_the_lid(-Vec3::Y * horseback.view_lag());
            self.sim.set_ridden(Some((horseback.horse, horseback.drawn_feet(), horseback.body.yaw)));
            self.horseback = Some(horseback);
            return;
        }
        let carried = self.inventory.total_weight() + self.equipment.weight();
        // The crawl in place of the limp, as `run` has it.
        self.player.speed_scale = primitive_shared::load::speed_scale(carried)
            * if primitive_shared::load::must_rest(carried, self.stamina.is_winded()) { 0.0 } else { 1.0 }
            * self.equipment.worn().mobility()
            * self.body.downed.map_or(self.body.injuries.speed_factor(), |down| down.crawl())
            * self.arms.pace(self.now(), crate::logic::arms::shield_in_belt(&self.inventory));
        if let Some(shove) = self.arms.take_shove() {
            self.player.velocity += shove;
        }
        self.player.snowshoes = self.equipment.snowshoes();
        self.player.buoyancy = primitive_shared::load::buoyancy(carried);
        self.player.treading = frozen;
        let wish = if frozen {
            Vec3::ZERO
        } else {
            crate::wish_direction(&self.input, self.camera.yaw, &self.settings.keybinds)
        };
        // **A raft: the oars, and the deck underfoot**, as `frame::body` has
        // them -- the keys that walk row, the rowed raft predicted, the oars
        // sent, and the feet and the view carried from where the deck was
        // to where it is, before the collider runs.
        let now = self.now();
        let rowing = self.sim.steering().map(|steering| steering.id);
        let oars = match rowing {
            Some(_) if !frozen => crate::logic::riding::oars_from_axes(
                wish.dot(self.camera.forward_horizontal()) * self.input.stick_speed(),
                wish.dot(self.camera.right_horizontal()) * self.input.stick_speed(),
                !self.stamina.can_sprint(),
            ),
            _ => primitive_shared::raft::Oars::REST,
        };
        let wish = if rowing.is_some() { Vec3::ZERO } else { wish };
        self.sim.set_trim(self.riding.held_trim(now));
        if let Some(steering) = self.sim.steering().copied() {
            let welcome = &self.welcome;
            let worldgen = self.worldgen.get_or_insert_with(|| primitive_shared::worldgen::WorldGen::new(welcome.world_seed));
            self.sim.set_river_current(worldgen.river_current(steering.body.x as f32, steering.body.y, steering.body.z as f32));
        } else {
            self.sim.set_river_current((0.0, 0.0));
        }
        let (days, weather) = (self.server().world_days(), self.server().weather());
        self.sim.predict(oars, primitive_shared::raft::wind(days, weather), days, &self.chunks, FRAME);
        // ...the oars by the wall, as the reins are: the server lets go of
        // strokes it has not heard about for a second of its own time.
        if let Some(message) = rowing.and_then(|raft| self.riding.row_message(raft, oars, self.last_frame)) {
            self.net.send(message);
        }
        if let Some(message) = self.riding.trim_message(now) {
            self.net.send(message);
        }
        let decks = self.sim.rafts();
        self.riding.carry_player(&decks, &mut self.player.position, &mut self.camera.yaw);
        self.player.decks = decks.iter().map(|pose| pose.now).collect();
        // The whistle, as `frame::body` has it.
        if !frozen
            && (self.input.action_pressed(&self.settings.keybinds, Action::Whistle) || self.input.whistle_thumb)
            && self.remote.whistles.try_whistle()
        {
            self.net.send(ClientMessage::Whistle);
        }
        // The crouch on the rein key, as `frame::body` has it.
        self.player.crouch_key(
            !frozen && self.input.action_pressed(&self.settings.keybinds, Action::Rein),
            matches!(self.resting, crate::logic::posture::Resting::Standing)
                && self.body.downed.is_none()
                && rowing.is_none(),
        );
        // ...and only forwards, as `frame::body` has it.
        let sprinting = !frozen
            && !self.player.crouched
            && self.input.action_down(&self.settings.keybinds, Action::Sprint)
            && crate::logic::physics::sprints_toward(wish, self.camera.forward_horizontal())
            && primitive_shared::load::can_sprint(carried)
            && self.body.injuries.may_sprint()
            && self.body.downed.is_none();
        let jump_pressed = !frozen
            && primitive_shared::load::can_jump(carried)
            && self.body.downed.is_none()
            && (self.jump_edge || self.input.action_pressed(&self.settings.keybinds, Action::Jump));
        let jump_held = !frozen && self.input.action_down(&self.settings.keybinds, Action::Jump);
        // The figure behind the eye handed to the collider, as `run` hands
        // it (`OwnBody::heels`) -- `PRIMITIVE_SCENARIO_NO_HEELS=1` leaves it
        // out, the collider as it was before it had heels, for a "before"
        // from the same binary.
        self.player.heels = if std::env::var_os("PRIMITIVE_SCENARIO_NO_HEELS").is_some() { None } else { self.own_body.heels() };
        self.player.update(&self.chunks, &[], wish, self.camera.forward(), jump_pressed, jump_held, sprinting, FRAME);
        // Which deck the feet ended on, and everybody else put on the decks
        // as they are drawn, as `frame::body` puts them (`RemotePlayers::ride`).
        self.riding.settle(&decks, self.player.position);
        self.remote.ride(&decks, FRAME);
        // ...and the pull against a python's coils, said, as `frame::body`
        // says it.
        if self.player.take_struggle() {
            self.net.send(ClientMessage::Struggle);
        }
        if let Some(down) = self.player.take_crouch_change() {
            self.net.send(ClientMessage::Crouch { down });
        }
        // **The breath, refilled and spent by the run, as `frame::body` has
        // it.** A harness whose tank only ever went down could not play a
        // blow struck once the breath had come back -- and the server holds
        // every blow to what this tank says (`ClientMessage::Breath`).
        let really_running = sprinting && self.player.grounded && !self.player.swimming && self.player.horizontal_speed() > 0.5;
        self.stamina.update(FRAME, primitive_shared::load::load_fraction(carried), really_running);
        self.camera.position = self.placed_eye();
        if let Some(down) = self.body.downed.as_mut() {
            self.camera.position = self.player.position
                + DVec3::new(0.0, f64::from(primitive_shared::downed::CRAWL_EYE), 0.0);
            down.tick(FRAME);
        }
        self.keep_the_eye_off_the_lid(Vec3::ZERO);
        // The red on the screen, eased as the game's own frame eases it.
        self.body.red.step(self.body.downed, self.dead.is_some(), crate::hurt_from(self.health), FRAME);
    }

    /// **One frame of the hands, through the frame's own.**
    ///
    /// It was a copy of the mining half and nothing else: the harness
    /// dug at a flat `FRAME` a swing, never billed the tank, never
    /// struck anybody, never finished a cut or a mouthful, and never
    /// told the server this player was working. Every one of those is a
    /// thing a player feels and a thing a scenario could not see.
    /// **One frame of the shield and the bow, through the frame's own**
    /// (`frame::arms::step`), before the hands, as `run` has it.
    fn step_arms(&mut self) {
        // The sky the server has, which is what `run` has from `WeatherSync`.
        let wind = primitive_shared::raft::wind(self.server().world_days(), self.server().weather()).vector();
        crate::frame::arms::step(
            FRAME,
            self.now(),
            self.world_ready && self.body.downed.is_none(),
            &self.settings,
            &self.input,
            self.thumbs,
            &self.inventory,
            &self.chunks,
            wind,
            &self.net,
            &self.audio,
            &mut self.camera,
            &mut self.stamina,
            &mut self.strikes,
            &mut self.hand,
            &mut self.arms,
            &mut self.notice,
            &mut self.debug,
        );
    }

    fn step_hands(&mut self) {
        let worked = crate::frame::hands::step(
            FRAME,
            self.now(),
            self.world_ready,
            // A scenario is never paused and never trimming a sail: it
            // has no pause menu, and no scenario plays the sheets.
            false,
            None,
            &self.death,
            &self.body,
            &self.arms,
            &self.input,
            self.input.action_down(&self.settings.keybinds, Action::Sprint) || self.input.uprooting,
            self.input.action_pressed(&self.settings.keybinds, Action::PickUp),
            &self.inventory,
            self.equipment.in_slot(primitive_shared::equipment::Slot::Hands).is_some(),
            &self.player,
            &mut self.remote,
            &self.chunks,
            &self.camera,
            &self.sim,
            &self.rod_hold,
            &self.net,
            &self.audio,
            &mut self.soundscape,
            &mut self.mining,
            &mut self.stamina,
            &mut self.strikes,
            &mut self.hand,
            &mut self.dig_signal,
            &mut self.cut,
            &mut self.meal,
            &mut self.meal_sent,
            &mut self.debug,
        );
        // ...and the refusal it says, as `run` puts it on the screen.
        if let Some(why) = worked.refused {
            self.notice = Some((self.settings.language.text(why).to_string(), self.now()));
        }
        // ...and what a tool in the hand is for, as `run` says it -- after
        // the refusal, which it gives way to. A test's glass is a keyboard's
        // unless it says otherwise.
        let held = self.inventory.block_in(self.input.hotbar_slot);
        let now = self.now();
        crate::ui::hints::tell_the_hand(&mut self.told_hands, held, &mut self.notice, now, self.settings.language, false);
    }

    /// **One frame of the line and the rod**, through the frame's own
    /// (`frame::effects::line_frame`): the throw, the strike and the reel
    /// off the use button, and the float and the rod in the hand moved by
    /// what the server last said.
    fn step_line(&mut self) {
        // The pestles, a frame on, by the game's own step (`logic::mortar`).
        crate::logic::mortar::step(&mut self.chunks, FRAME, &mut self.particles, &self.audio);
        crate::logic::spit::step(&mut self.chunks, FRAME, &mut self.particles, &self.audio);
        crate::frame::effects::line_frame(
            FRAME,
            &self.settings,
            &self.chunks,
            &self.camera,
            &self.input,
            &self.inventory,
            &self.audio,
            &self.net,
            &mut self.particles,
            &mut self.hand,
            &mut self.rod_hold,
            &mut self.fishing_float,
            &mut self.notice,
            &mut self.debug,
        );
    }

    /// The use button down or up, with the pointer the game's -- which is
    /// what the rod reads (`logic::fishing::Hold`).
    pub fn press_use(&mut self, down: bool) {
        self.input.mouse_grabbed = true;
        self.input.using = down;
    }

    /// The arms of `drain_network` a scenario reads. See the module note.
    fn drain(&mut self) {
        // The logs of a tree whose fall is over, as `drain_network` writes
        // them. A scenario's picture is meshed when it is taken, so the mesh
        // that draws them is on screen from the moment they are written.
        for change in self.falls.release(self.now()) {
            self.apply(change);
            self.falls.note_written(&change, 0);
        }
        let _ = self.falls.step(self.now(), |_| Some(0));
        while let Ok(incoming) = self.net.to_game.try_recv() {
            // Moved to the copies beside the player as `drain_network` moves
            // them (`primitive_shared::wrap`): a scenario that walks over the
            // date line has to see what the game sees there.
            let message = match incoming {
                network::Incoming::Chunk(mut chunk) => {
                    let near = (self.player.position.x.floor() as i32).div_euclid(primitive_shared::types::CHUNK_SIZE_X as i32);
                    chunk.pos.x = self.net.wrap.near_chunk(chunk.pos.x, primitive_shared::wrap::Row::chunk(chunk.pos.z), near);
                    self.explored.note_chunk(chunk.pos);
                    // What its holders held goes with the old copy: the
                    // server sends this one's behind it (`HeldWater`).
                    self.chunks.note_arrival(chunk.pos);
                    self.chunks.insert(*chunk);
                    continue;
                }
                network::Incoming::Message(mut message) => {
                    message.unwrap_near(self.net.wrap, self.player.position.x);
                    message
                }
            };
            match &message {
                ServerMessage::TreeFall(fall) => {
                    let world = primitive_shared::worldgen::WorldGen::new(self.welcome.world_seed);
                    let now = self.now();
                    let chunks = &self.chunks;
                    self.falls.start(
                        (**fall).clone(),
                        now,
                        |block, cell| crate::engine::mesh::tint_in_the_world(&world, block, cell),
                        |(x, y, z)| chunks.block_at(x, y, z),
                    );
                }
                ServerMessage::BlockUpdate(change) => {
                    if !self.falls.hold(change, self.now()) {
                        self.apply(*change);
                        self.falls.note_written(change, 0);
                    }
                }
                ServerMessage::BlockUpdates(changes) => {
                    for change in changes.clone() {
                        if !self.falls.hold(&change, self.now()) {
                            self.apply(change);
                            self.falls.note_written(&change, 0);
                        }
                    }
                }
                ServerMessage::HeldWater { chunk, cells, whole } => {
                    self.chunks.apply_held(*chunk, cells, *whole);
                    // ...and the chunk meshed again for it, as the game does
                    // (`frame::arrivals`). Without this the harness drew a
                    // floor's water only when some block in the chunk next
                    // changed: water that ran onto a terrace of lips was
                    // held by server and client alike and photographed as dry
                    // turf, the mesh still the one from before it arrived.
                    crate::bump_version(&mut self.versions, *chunk);
                    crate::mark_urgent(&mut self.urgent, &mut self.dirty_set, *chunk);
                }
                ServerMessage::PositionCorrection { x, y, z, reason } => {
                    let at = DVec3::new(*x, *y, *z);
                    // **Asked for means the same place, not the same
                    // numbers.** A planet's x is only known to a lap: the
                    // server answers a teleport in its own range and the
                    // message has just been unwrapped near where the player
                    // *was*, so a `stand_at` to the west end of the range
                    // from a spawn nearer its east end comes back a lap
                    // east of what was asked. Compared as numbers, it never
                    // matched -- the date-line scenario went red the day
                    // the plate continents moved the spawn two kilometres
                    // east of the range's middle, and nothing about the
                    // teleport was wrong.
                    let wrap = self.net.wrap;
                    let asked_for = |wanted: Option<DVec3>| {
                        wanted.is_some_and(|w| {
                            DVec3::new(wrap.near(w.x, primitive_shared::wrap::Row::of(w.z), at.x), w.y, w.z).distance(at) < 0.01
                        })
                    };
                    if asked_for(self.expected_move) {
                        self.expected_move = None;
                        self.grace = Some((at, self.frames + 60));
                    } else if asked_for(self.grace.map(|(w, _)| w)) && self.grace.is_some_and(|(_, until)| self.frames < until) {
                        // The transform that was already in the socket when
                        // the teleport went out, from where the player *was*:
                        // the validator sends them back to the new place, and
                        // the real client races `/tp` exactly the same way.
                    } else {
                        self.corrections.push(format!(
                            "{reason} (from {:.2},{:.2},{:.2} to {x:.2},{y:.2},{z:.2}, frame {})",
                            self.player.position.x, self.player.position.y, self.player.position.z, self.frames
                        ));
                    }
                    self.player.teleport(at);
                    self.camera.position = self.player.eye_position();
                    crate::respawn_gate(&self.chunks, *x, *z, &mut self.world_ready);
                }
                ServerMessage::Ping { nonce } => {
                    self.net.send(ClientMessage::Pong { nonce: *nonce });
                }
                ServerMessage::Held { at, reach, freed } => {
                    crate::told_held(&mut self.player, self.settings.language, &mut self.notice, *at, *reach, *freed);
                }
                ServerMessage::InventoryState { inventory } => {
                    let mut state = inventory.clone();
                    state.sanitize();
                    self.inventory = state;
                    self.chest_screen.sync_with(&self.inventory);
                }
                ServerMessage::EquipmentState { equipment } => self.equipment = equipment.clone(),
                ServerMessage::Injuries { injuries } => self.body.injuries = *injuries,
                // How dirty the body is, as `run` keeps it for the health
                // page: the butcher's hands (`butcher_tests`).
                ServerMessage::Body { grime, .. } => self.body.grime = if grime.is_finite() { grime.clamp(0.0, 1.0) } else { 0.0 },
                ServerMessage::Health { current, max } => {
                    let now = if *max > 0.0 { current / max } else { 0.0 };
                    // The owner's `on_damage`, in points as the game's own
                    // arm reckons them -- this harness keeps a fraction.
                    crate::game::damaged((self.health - now) * max);
                    self.health = now;
                }
                // **A refusal is the banner**, as `drain_network`'s `Error`
                // arm has it: what an owner's rule refused with is read by a
                // scenario where the player would read it.
                ServerMessage::Error(text) => self.notice = Some((text.clone(), Instant::now())),
                ServerMessage::Downed { down } => self.body.downed = *down,
                ServerMessage::Died { cause } => {
                    self.body.downed = None;
                    self.dead = Some(format!("{cause:?}"));
                }
                ServerMessage::Respawned { x, y, z } => {
                    self.dead = None;
                    self.body.downed = None;
                    self.player.teleport(DVec3::new(*x, *y, *z));
                    crate::respawn_gate(&self.chunks, *x, *z, &mut self.world_ready);
                }
                ServerMessage::StationOpen { game, tolerance } => {
                    self.audio.play(crate::audio::Sfx::StationOpen);
                    self.station_screen.show(*game, *tolerance);
                }
                ServerMessage::StationBegun { seed } => self.station_screen.begun(*seed),
                ServerMessage::StationResult { verdict, made } => self.station_screen.finished(*verdict, *made),
                // The hide, as `drain_network` has it: opened from the seed,
                // handed in at once when a blow knocks the knife off, judged.
                ServerMessage::WorkOpen { seed, skin, slip, .. } => {
                    self.audio.play(crate::audio::Sfx::StationOpen);
                    self.station_screen.show_work(*seed, *skin, *slip);
                }
                ServerMessage::WorkInterrupted => {
                    if let Some(intent) = self.station_screen.work_knocked_off() {
                        crate::send_station_intent(intent, &mut self.station_screen, &self.net, &mut self.debug, &self.audio);
                    }
                }
                ServerMessage::WorkEnded { ending } => self.station_screen.work_judged(*ending),
                ServerMessage::ChestState { global_x, global_y, global_z, inventory, kind, hearth, rack } => {
                    let at = (*global_x, *global_y, *global_z);
                    if self.chest_screen.wants_state_for(at) {
                        let mut contents = inventory.clone();
                        contents.sanitize();
                        self.chest_screen.show(at, contents, self.chunks.block_at(at.0, at.1, at.2), *kind, *hearth, *rack);
                        self.chest_screen.sync_with(&self.inventory);
                    }
                }
                ServerMessage::ChestClosed => self.chest_screen.close(),
                ServerMessage::ChestLid { x, y, z, open } => {
                    if self.chunks.note_chest_lid((*x, *y, *z), *open) {
                        let pos = ChunkPos::from_world(*x, *z);
                        crate::bump_version(&mut self.versions, pos);
                        crate::mark_urgent(&mut self.urgent, &mut self.dirty_set, pos);
                    }
                    if self.chest_screen.at() != Some((*x, *y, *z)) {
                        let sfx = if *open { crate::audio::Sfx::ChestOpen } else { crate::audio::Sfx::ChestClose };
                        self.audio.play_at_block(sfx, (*x, *y, *z), 0.9, 1.0);
                    }
                }
                ServerMessage::SetDownItem { x, y, z, item } => self.chunks.note_set_down((*x, *y, *z), *item),
                // The line, through the one function the game's socket
                // hands it to. What it says -- a catch, a parted line, a
                // bait eaten -- is the game's to show; the scenario reads
                // the float and the pack.
                ServerMessage::Line { float, phase, strain, liveliness, run } => {
                    let fish_now = self.inventory.count(primitive_shared::types::BLOCK_RAW_FISH);
                    let slot = self.input.hotbar_slot;
                    crate::logic::fishing::told(&mut self.fishing_float, *float, *phase, *strain, *liveliness, *run, fish_now, || slot);
                }
                ServerMessage::Trail { cells, marks, whole } => {
                    self.explored.trail_arrived(cells.clone(), marks.clone(), *whole);
                }
                // The horse arms of `drain_network`, the same statements.
                ServerMessage::Mounted { horse, at, yaw, wind, fettle } => match horse {
                    Some(id) => match self.horseback.as_mut().filter(|h| h.horse == *id) {
                        Some(riding) => riding.told(*wind, *fettle),
                        None => {
                            self.horseback = Some(crate::logic::horseback::Horseback::new(
                                *id,
                                DVec3::new(at.0, at.1, at.2),
                                *yaw,
                                *wind,
                                *fettle,
                            ));
                        }
                    },
                    None => {
                        self.horseback = None;
                        self.sim.set_ridden(None);
                        self.camera.shake = Vec3::ZERO;
                    }
                },
                // `drain_network`'s arm: the seat read off this client's own
                // world (`Resting::from_wire`), and the body put on it.
                ServerMessage::Posture { posture, at, yaw } => {
                    let chunks = &self.chunks;
                    let seat = at.and_then(|(x, y, z)| chunks.block_at(x.floor() as i32, (y - 0.01).floor() as i32, z.floor() as i32));
                    self.resting = crate::logic::posture::Resting::from_wire(*posture, *yaw, seat);
                    if let Some((x, y, z)) = at {
                        self.player.teleport(DVec3::new(*x, *y, *z));
                        self.camera.position = self.placed_eye();
                    }
                }
                // The oars, taken or let go, as `drain_network` takes them.
                ServerMessage::Oars { raft } => self.sim.steer(*raft),
                // Everybody else, where the server says -- what a blow at
                // another player is aimed at (`player_under_crosshair`).
                ServerMessage::Snapshot { tick, states } => {
                    self.remote.apply_snapshot(*tick, states, Some(self.welcome.your_id));
                    continue;
                }
                // ...and the player's own line, which the body under the eye
                // is dressed from: one a tick, so not kept either.
                ServerMessage::YourFigure(state) => {
                    self.remote.set_own_state(*state);
                    continue;
                }
                // A flinch is somebody's body; and the arms' three are the
                // arms', as `drain_network` reads them.
                ServerMessage::Flinch { player, entity, part, blocked } => {
                    let part = primitive_shared::injury::Part::from_index(usize::from(*part))
                        .unwrap_or(primitive_shared::injury::Part::Torso);
                    if let Some(id) = player.filter(|&id| id != self.welcome.your_id) {
                        self.remote.flinch(id, part, *blocked);
                    }
                    if let Some(id) = entity {
                        self.sim.flinch(*id, part);
                    }
                    self.arms.told(&message, self.now());
                }
                ServerMessage::Struck { .. } | ServerMessage::ArrowStruck { .. } | ServerMessage::Exerted { .. } => {
                    self.arms.told(&message, self.now());
                }
                // The ground, through the game's own arm (`logic::ground`):
                // the shaking a scenario asserts on is the shaking a player
                // would have felt.
                // A thing taken up off the ground, heard where it lay, by the
                // game's own arm (`frame::arms::picked_up`).
                ServerMessage::PickedUp { block, at, .. } => {
                    crate::frame::arms::picked_up(&self.audio, *block, DVec3::new(at.0, at.1, at.2));
                }
                // A sheet of ice giving way, heard where it was, by the game's
                // own function (`ice_cracked`).
                ServerMessage::Whistled { by, at } => {
                    self.remote.whistles.hear(&self.audio, *by, DVec3::new(at.0, at.1, at.2), self.welcome.your_id);
                }
                // A stroke at a mortar, by the game's own table
                // (`logic::mortar`).
                ServerMessage::Pounded { at, done, of } => {
                    self.chunks.mortars.heard(*at, *done, *of);
                }
                ServerMessage::Roasting { at, sides } => {
                    self.chunks.spits.heard(*at, *sides);
                }
                ServerMessage::IceCracked { at } => {
                    crate::ice_cracked(&self.audio, at);
                }
                ServerMessage::Upheaval { told } => {
                    crate::logic::ground::told(told, self.player.position, &mut self.shake, &mut self.particles, &self.audio);
                }
                ServerMessage::Entities { tick, states } => {
                    if let Some(riding) = self.horseback.as_mut() {
                        riding.server_saw(*tick, 1.0 / self.tick_hz, states);
                    }
                    // **...and into the frame's own table**, on the frame's
                    // clock, as `drain_network` puts them: what the crosshair
                    // finds an animal in (`Entities::aimed_at`). Left empty,
                    // a right click at a ewe found nothing to feed, and the
                    // scenarios about keeping animals had to send the wire
                    // message themselves -- passing whatever the click did.
                    self.sim.apply_snapshot_at(*tick, states, self.now());
                    for state in states {
                        self.entities.insert(state.id, *state);
                    }
                    self.in_view = states.clone();
                    // Snapshots are twenty a second: not kept in `heard`.
                    continue;
                }
                // Into the frame's own store, as `drain_network` puts them.
                ServerMessage::Tracks(prints) => {
                    self.sim.tracks.receive(prints, self.net.wrap);
                }
                // The world's clock, as `drain_network` hands it to the sky.
                ServerMessage::TimeSync { time_of_day, world_days, jumps, .. } => {
                    self.sky.on_server_sync(*time_of_day, *world_days, *jumps);
                }
                // A Rust mod's own message, as `drain_network` hands it on.
                ServerMessage::Mod { channel, bytes } => {
                    let mods = std::sync::Arc::clone(&self.net.mods);
                    mods.deliver(&mut crate::rustmod::Heard { player: &mut self.player, net: &self.net }, channel, bytes);
                }
                // **Thrown out is the end of the scenario, said where it
                // happened.** The harness used to take a kick like any other
                // message and play on against a server that had forgotten
                // its player, and the red came ten assertions later as
                // something else: a player timed out for silence went red as
                // a deer that "stopped ten blocks off, in plain sight",
                // because a server with nobody on it forgets every animal and
                // the client kept drawing the last place it had heard of.
                // No scenario is meant to be thrown out; the ones about the
                // timeout (`impatient_world`) assert that nobody was.
                ServerMessage::Kick(reason) => panic!("the server threw the scenario's player out: {reason:?}"),
                _ => {}
            }
            self.heard.push(message);
        }
    }

    fn apply(&mut self, change: primitive_shared::protocol::BlockChange) {
        self.mining.confirm_placement(&change, self.now());
        let at = (change.global_x, change.global_y, change.global_z);
        let turf = crate::turf_under_my_break(&self.chunks, &change, crate::game::is_my_break(at));
        crate::game::block_changed(at, self.chunks.block_at(at.0, at.1, at.2), change.block_id);
        self.explored.note_edit(change.global_x, change.global_z);
        // The chips and the noise, read off the cell before it changes, in
        // `drain_network`'s order: a mow is a thing a player has to *see*
        // happen (`garden::MOWN`), and a harness that skipped the burst could
        // not ask whether it did.
        crate::burst_for(&mut self.particles, &self.chunks, &change);
        crate::sound_for(&self.audio, &mut self.soundscape, &self.chunks, &change);
        crate::apply_change(
            &mut self.chunks,
            &mut self.light,
            &mut self.arrivals,
            &mut self.urgent,
            &mut self.dirty_set,
            &mut self.versions,
            change,
        );
        // `drain_network`'s order: the turf under this player's own break
        // mown as the break lands. See `turf_under_my_break`.
        if let Some(turf) = turf {
            crate::apply_change(
                &mut self.chunks,
                &mut self.light,
                &mut self.arrivals,
                &mut self.urgent,
                &mut self.dirty_set,
                &mut self.versions,
                turf,
            );
        }
    }

    pub fn frames(&mut self, n: u32) {
        for _ in 0..n {
            self.frame();
        }
    }

    pub fn seconds(&mut self, seconds: f32) {
        self.frames((seconds / FRAME).round() as u32);
    }

    /// [`Scenario::until`], stepping this client and `other` a frame each
    /// in turn, so neither stops reading its socket while the other waits.
    ///
    /// **Counted in frames, as `until` is, and it used to be a deadline
    /// of `Instant::now`.** A wall-clock window is a different number of
    /// frames on a busy machine than on a quiet one, which is a stall
    /// scenario turning red because something else was compiling. See
    /// the module note.
    pub fn until_both(&mut self, other: &mut Scenario, seconds: f32, mut done: impl FnMut(&Self, &Scenario) -> bool) -> bool {
        let frames = (seconds / FRAME).ceil() as u32;
        for _ in 0..frames {
            if done(self, other) {
                return true;
            }
            self.frame();
            other.frame();
        }
        done(self, other)
    }

    /// Runs frames until `done` says so or `seconds` of them have passed,
    /// and says which. `seconds` is the scenario's own seconds: sixty
    /// frames to one, whatever the wall is doing.
    pub fn until(&mut self, seconds: f32, mut done: impl FnMut(&Self) -> bool) -> bool {
        let frames = (seconds / FRAME).ceil() as u32;
        for _ in 0..frames {
            self.frame();
            if done(self) {
                return true;
            }
        }
        false
    }

    // ---- what a player would see ----

    pub fn feet(&self) -> DVec3 {
        self.player.position
    }

    pub fn block(&self, cell: (i32, i32, i32)) -> Option<BlockId> {
        self.chunks.block_at(cell.0, cell.1, cell.2)
    }

    /// Every sound asked for since the scenario began.
    pub fn sounds(&self) -> Vec<crate::audio::Sfx> {
        self.audio.heard.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// The chunk as the mesher draws it, now: the real `build_mesh` over
    /// what this client has, lit from scratch.
    ///
    /// **Without the turf's own blades**, which is what every test of where
    /// a thing is drawn was written against: the blades are a graphics step
    /// (`engine::meadow`), and a box measured round a prop must not grow by
    /// the lawn beside it. [`Scenario::blades_over`] asks for them.
    pub fn mesh(&self, pos: ChunkPos) -> MeshBuffers {
        self.build_mesh(pos).0
    }

    /// How many of the turf's own blades stand on `turf`, as a desktop draws
    /// the chunk (`meadow::Density::Thick`, the default off a phone).
    ///
    /// **The question "трава не ломается" was never asked.** The mow was a
    /// server's bit and the blades are the mesher's picture, and every mesh a
    /// scenario took was built with the blades off -- so a scenario could
    /// prove the turf was mown and say nothing about whether the grass the
    /// player was looking at went away. This counts the corners of the
    /// cross quads carrying the cover bit (`sway::COVER_BIT`) that stand on
    /// the turf's top inside its column.
    pub fn blades_over(&self, turf: (i32, i32, i32)) -> usize {
        let pos = ChunkPos::from_world(turf.0, turf.2);
        let mesh = self.build_mesh_with(pos, crate::engine::meadow::Density::Thick).0;
        let origin = [pos.x as f32 * 16.0, pos.z as f32 * 16.0];
        let inside = |c: i32, p: f32| p > c as f32 + 1e-3 && p < c as f32 + 1.0 - 1e-3;
        let mut corners: Vec<u32> = mesh.indices[mesh.leaf_end as usize..mesh.sprite_end as usize].to_vec();
        corners.sort_unstable();
        corners.dedup();
        corners
            .into_iter()
            .map(|i| mesh.vertices[i as usize])
            .filter(|v| v.uv & crate::engine::sway::COVER_BIT != 0)
            .filter(|v| {
                let (x, y, z) = (v.position[0] + origin[0], v.position[1], v.position[2] + origin[1]);
                inside(turf.0, x) && inside(turf.2, z) && y > turf.1 as f32 + 0.5 && y < turf.1 as f32 + 2.0
            })
            .count()
    }

    /// How many specks are in the air: chips of a broken block, the cut
    /// grass of a mow, whatever the frame's own `burst_for` threw. The pool
    /// is never aged in a scenario, so this only ever grows.
    pub fn specks_thrown(&self) -> usize {
        self.particles.len()
    }

    fn build_mesh(&self, pos: ChunkPos) -> (MeshBuffers, Vec<(i32, i32, i32)>) {
        self.build_mesh_with(pos, crate::engine::meadow::Density::Off)
    }

    fn build_mesh_with(&self, pos: ChunkPos, blades: crate::engine::meadow::Density) -> (MeshBuffers, Vec<(i32, i32, i32)>) {
        let mut light = LightMap::new();
        for dz in -1..=1 {
            for dx in -1..=1 {
                let around = ChunkPos::new(pos.x + dx, pos.z + dz);
                if self.chunks.is_loaded(around) {
                    light.load_chunk(&self.chunks, around);
                }
            }
        }
        let mut cache = Box::<Neighbourhood>::default();
        cache.fill(pos, &self.chunks, &light);
        cache.set_pottery(self.chunks.pit_pottery_in(pos));
        cache.set_swung_lids(self.chunks.lids_in(pos));
        cache.set_held_around(pos, |p| self.chunks.held_in(p));
        cache.grow_blades(blades);
        let layers = crate::engine::texture::FaceLayers::empty_for_test();
        let generator = primitive_shared::worldgen::WorldGen::new(self.welcome.world_seed);
        let mut out = MeshBuffers::default();
        build_mesh(pos, &cache, &layers, &generator, &mut out);
        let left_out = cache.swung_lids().to_vec();
        (out, left_out)
    }

    /// The box, in world blocks, round everything the mesher drew in the
    /// cells from `low` to `high` (inclusive) -- which is what a player sees
    /// standing there.
    ///
    /// **Only triangles wholly inside the cells, and none lying flat on
    /// their boundary.** The first version took every vertex in the box and
    /// measured the neighbours: the top of the grass under a prop and the
    /// face of the wall behind it both have corners on the cell's edge, and
    /// every shape came out as the whole cell.
    pub fn drawn_bounds(&self, low: (i32, i32, i32), high: (i32, i32, i32)) -> Option<([f32; 3], [f32; 3])> {
        let pos = ChunkPos::from_world(low.0, low.2);
        let mesh = self.mesh(pos);
        let origin = [pos.x as f32 * 16.0, 0.0, pos.z as f32 * 16.0];
        let from = [low.0 as f32, low.1 as f32, low.2 as f32];
        let to = [high.0 as f32 + 1.0, high.1 as f32 + 1.0, high.2 as f32 + 1.0];
        // A hundredth: models are drawn a hair proud of their box (an
        // eight-hundredth, so coplanar faces do not fight), and a tighter
        // tolerance threw a prop out of its own cell.
        const E: f32 = 0.01;
        let mut lo = [f32::MAX; 3];
        let mut hi = [f32::MIN; 3];
        let mut any = false;
        // Every pass: a model may land in the solid range or among the
        // sprites, and what the eye sees is all of them. **Not the blended
        // one**, which is water: a part block standing in a pond holds the
        // pond in its own cell now (`mesh::part_in_water`), and the bounds of
        // a heap by a pond came out as the surface over it -- so a hand that
        // aimed at its top aimed into the water, which a ray goes through.
        for tri in mesh.indices[..mesh.sprite_end as usize].chunks(3) {
            let corners: Vec<[f32; 3]> = tri
                .iter()
                .map(|&i| {
                    let v = mesh.vertices[i as usize].position;
                    [v[0] + origin[0], v[1] + origin[1], v[2] + origin[2]]
                })
                .collect();
            let inside = corners.iter().all(|c| (0..3).all(|i| c[i] >= from[i] - E && c[i] <= to[i] + E));
            let on_boundary = (0..3).any(|i| {
                corners.iter().all(|c| (c[i] - from[i]).abs() < E) || corners.iter().all(|c| (c[i] - to[i]).abs() < E)
            });
            if inside && !on_boundary {
                any = true;
                for c in &corners {
                    for i in 0..3 {
                        lo[i] = lo[i].min(c[i]);
                        hi[i] = hi[i].max(c[i]);
                    }
                }
            }
        }
        any.then_some((lo, hi))
    }

    /// The first message that matches, of those heard so far.
    pub fn heard_any(&self, want: impl Fn(&ServerMessage) -> bool) -> bool {
        self.heard.iter().any(want)
    }

    pub fn physics_solid(&self, cell: (i32, i32, i32)) -> bool {
        self.chunks.is_solid(cell.0, cell.1, cell.2)
    }

    /// Writes what the camera sees to `<PRIMITIVE_SCENARIO_SHOTS>/<name>.png`
    /// through the real renderer, when that variable is set. See the
    /// module note.
    pub fn shot(&self, name: &str) {
        self.shot_with(name, &[]);
    }

    /// `shot`, with the animals as this client is drawing them this frame --
    /// mid-stride and mid-wingbeat -- rather than fresh from the last snapshot
    /// (`shots::render_as`). For a picture of something moving.
    pub fn shot_live(&self, name: &str) {
        let Ok(dir) = std::env::var("PRIMITIVE_SCENARIO_SHOTS") else {
            return;
        };
        shots::write_as(self, std::path::Path::new(&dir), name, &[], true);
    }

    /// `shot`, with small things drawn into the picture that the offscreen
    /// tool cannot draw itself: `(where, half a side, block whose picture it
    /// wears)`. The float, the rings on the water, the fish under it -- see
    /// `mesh::add_specks` for why they are boxes.
    pub fn shot_with(&self, name: &str, specks: &[(DVec3, f32, BlockId)]) {
        let Ok(dir) = std::env::var("PRIMITIVE_SCENARIO_SHOTS") else {
            return;
        };
        shots::write(self, std::path::Path::new(&dir), name, specks);
    }
}

impl Drop for Scenario {
    fn drop(&mut self) {
        let _ = self.net.send(ClientMessage::Disconnect);
        // Only the last client holding the server stops it: a guest that
        // leaves first leaves the host's world running.
        if let Some(server) = self.server.take().and_then(|server| std::sync::Arc::try_unwrap(server).ok()) {
            self.runtime.block_on(server.stop());
        }
    }
}

mod shots;

/// The cell under a point.
pub fn cell_of(p: DVec3) -> (i32, i32, i32) {
    (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32)
}

/// Where a player stands on the test world's field.
pub const GROUND: i32 = primitive_shared::showcase::GROUND_Y;

/// The start of a strip of plain field, clear of every plot: the test
/// world's structures fill a block of chunks round the spawn and
/// everything past it is grass (see `showcase`).
pub const FIELD: (i32, i32) = (200, 8);

pub fn feet_on(x: i32, z: i32) -> (f64, f64, f64) {
    (x as f64 + 0.5, (GROUND + 1) as f64, z as f64 + 0.5)
}

/// The developer console's game in a scenario: the harness's settings,
/// world and socket, applied and sent with the game's own statements
/// (`apply_view`, a chat `/command`). No card, so no picture to apply a
/// setting to and no frame to write; and no save, so a test never writes
/// `client_settings.toml` into the repository.
struct ConsoleGame<'a> {
    settings: &'a mut ClientSettings,
    camera: &'a mut Camera,
    chunks: &'a mut ChunkManager,
    net: &'a NetworkHandle,
    debug: &'a mut DebugStats,
    cfg: &'a std::path::Path,
    server_view_distance: i32,
}

impl crate::console::commands::Game for ConsoleGame<'_> {
    fn settings(&mut self) -> &mut ClientSettings {
        self.settings
    }

    fn settings_changed(&mut self) {
        let mut render_distance = self.chunks.render_distance();
        crate::apply_view(self.settings, self.camera, self.chunks, &mut render_distance, self.server_view_distance);
    }

    fn send_command(&mut self, line: &str) -> Result<(), String> {
        self.net.send(ClientMessage::Chat(line.to_owned()));
        Ok(())
    }

    fn stats(&mut self) -> Option<&mut DebugStats> {
        Some(self.debug)
    }

    fn cfg_dir(&self) -> std::path::PathBuf {
        self.cfg.to_path_buf()
    }
}
