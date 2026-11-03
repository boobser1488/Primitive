//! **The short way in**: the world, the players, the clock and the sky,
//! one call each, for writing a rule of the game in a few lines.
//!
//! ```ignore
//! on.block_broken(|g, e| {
//!     if e.block.is("stone") && g.rng().chance(0.25) {
//!         g.drop_item("pebble", 1, e.at);
//!     }
//! });
//! ```
//!
//! The rules themselves live in `crate::my_rules`, and `docs/player/MECHANICS_RU.md`
//! is the guide to both. This module is the vocabulary they are written in.
//!
//! ## Why this exists beside the mod API and the plugins
//!
//! Three ways to change the game already existed, and none of them was the
//! one wanted here, which is *the game itself, changed by the person who
//! owns it, without a ceremony*:
//!
//! - **A native mod** (`logic::mods`, `primitive_modapi`) is a C ABI: out
//!   pointers, status codes, a separate library, a manifest. Right for a
//!   stranger's code loaded into somebody else's game; forty lines of
//!   `unsafe` to give a player a pebble. And it is compiled out of the
//!   phone build, so a rule written as a mod is a rule the phone never has.
//! - **A plugin** is a script for a server operator, and singleplayer does
//!   not even link the engine that would run it.
//! - **Editing the mechanic where it lives** is what the code base is for,
//!   and it is the right answer for a real mechanic -- but it means finding
//!   the one function out of four hundred where the break is decided, and
//!   it means knowing the lock order before touching anything.
//!
//! This is the fourth thing: ordinary Rust, compiled into every build (the
//! phone's included), heard from the *same* event points the mods and the
//! plugins hear (`crate::fire_plugin_hook` and its typed neighbours), and
//! acting only through the paths the game's own code uses. It is a facade
//! and nothing else: no state of its own, no second copy of any rule.
//!
//! ## The one rule about locks, and why a rule never has to think about it
//!
//! Every hook in `my_rules` is called **with no lock of `Context` held** --
//! the same promise the mod host makes to a mod (`logic::mods`), from the
//! same call sites. And every call here takes whatever lock it needs **for
//! the length of the call and no longer**, and never hands a guard back.
//! Those two together mean that any call here is safe from any hook, which
//! is the whole point: a beginner should not have to know that the
//! upheaval's lock comes before the falling blocks' (`Context::upheaval`).
//!
//! What *does* break that promise is reaching past this module into
//! `g.ctx()` and holding a guard across a call back into it -- for example
//! keeping `ctx.animals.lock()` alive while calling `g.spawn(...)`, which
//! locks the animals again on the same thread and hangs for ever. `ctx()`
//! is there for the day something is missing from this file, and the fix
//! for that day is to add the call here.
//!
//! ### Which calls can wait, and on what
//!
//! Every call can wait for the length of somebody else's hold on the lock
//! it takes -- the tick's on the animals, the fires' on themselves -- which
//! is a fraction of a millisecond. What costs real time is a short list,
//! and it is the list `docs/player/MECHANICS_RU.md` gives the owner: `World::light`
//! (one chunk's flood fill), `G::run` (a whole command), `Animals::all` and
//! `Animals::near` (every animal, copied), and the calls that change the
//! world and announce it (`Plants::harvest`, `Fire::light`, `set_block`).
//! A rule runs on the thread of whatever set it off -- a player's
//! connection for `before_break`, the tick for `every_tick` -- so a slow
//! rule is that player's slow swing, or everybody's slow tick, and never a
//! hang. The same holds for the sections in `animals`, `land`, `items` and
//! `body`: each holds a name or a copy, never a guard.
//!
//! ## Names, not numbers
//!
//! Blocks and items are asked for by the names in
//! `primitive_shared::types::ALL_BLOCK_IDS` (`"stone"`, `"pebble"`,
//! `"bread"`), or by the `BLOCK_*` constants, through the one trait
//! [`What`]. A name nobody recognises is not a panic -- a typo in a rule
//! must not take the game down with it -- it is a line on the console,
//! once per name, saying which rule asked and what it might have meant,
//! and the call does nothing.

use std::sync::Arc;
use primitive_shared::wrap::Row;

use primitive_shared::protocol::{PlayerId, ServerMessage};
use primitive_shared::types::{self, BlockId, BLOCK_AIR};

use crate::net::players::PlayerHandle;
use crate::Context;

pub mod animals;
pub mod body;
pub mod items;
pub mod land;
pub mod rules;

pub use animals::{Animal, Animals};
pub use body::{Body, Equipment, Inventory};
pub use items::{Item, Items, RecipeInfo, Recipes};
pub use land::{Fire, Plants, Stage};
pub use rules::{allow, refuse, Decision, On, Target};

#[cfg(test)]
pub(crate) mod tests;

// ------------------------------------------------------------ G

/// The game, as a rule sees it. Every hook is handed one.
///
/// Borrows the server's context rather than owning anything: it is made
/// fresh for each call of each rule, costs a pointer, and cannot outlive
/// the event it was made for.
pub struct G<'a> {
    ctx: &'a Arc<Context>,
    /// A test's loaded dice (`On::loaded_dice`), copied in when the hook
    /// was called; `None` everywhere a person plays.
    dice: Option<f32>,
}

impl<'a> G<'a> {
    /// The game behind a server's context. Every rule is handed one
    /// already; this is for a test, or for code in the server that wants
    /// the short calls too.
    pub fn new(ctx: &'a Arc<Context>) -> Self {
        let dice = rules::installed(ctx).and_then(|on| on.dice);
        G { ctx, dice }
    }

    pub(crate) fn with_dice(ctx: &'a Arc<Context>, dice: Option<f32>) -> Self {
        G { ctx, dice }
    }

    /// Blocks: read them, write them, ask about light.
    pub fn world(&self) -> World<'a> {
        World { ctx: self.ctx }
    }

    /// Everybody in the world right now.
    pub fn players(&self) -> impl Iterator<Item = Player> + 'a {
        let ctx = self.ctx;
        ctx.registry.handles().into_iter().map(move |handle| Player::of(ctx, handle))
    }

    /// One player by id, if they are still here.
    pub fn player(&self, id: PlayerId) -> Option<Player> {
        self.ctx.registry.get(id).map(|handle| Player::of(self.ctx, handle))
    }

    /// One player by name, if somebody of that name is here.
    pub fn player_named(&self, name: &str) -> Option<Player> {
        self.ctx
            .registry
            .handles()
            .into_iter()
            .find(|handle| handle.username == name)
            .map(|handle| Player::of(self.ctx, handle))
    }

    /// The hour and the day.
    pub fn time(&self) -> Time<'a> {
        Time { ctx: self.ctx }
    }

    /// Rain, and how warm it is anywhere.
    pub fn weather(&self) -> Weather<'a> {
        Weather { ctx: self.ctx }
    }

    /// Животные: найти, ранить, приручить, спугнуть. / The animals: find,
    /// hurt, tame, frighten -- `g.animals().near(pos, 8.0)`.
    pub fn animals(&self) -> Animals<'a> {
        Animals { ctx: self.ctx }
    }

    /// Растения: стадия, рост, урожай. / What grows: its stage, a step of
    /// growth, the harvest -- `g.plants().grow(x, y, z)`.
    pub fn plants(&self) -> Plants<'a> {
        Plants { ctx: self.ctx }
    }

    /// Огонь: зажечь, потушить, горит ли. / Hearths: light one, put one
    /// out, ask if one burns -- `g.fire().light(x, y, z)`.
    pub fn fire(&self) -> Fire<'a> {
        Fire { ctx: self.ctx }
    }

    /// Рецепты: найти, выключить, включить. / The recipes: look one up,
    /// switch one off or on -- `g.recipes().disable("planks", "...")`.
    pub fn recipes(&self) -> Recipes<'a> {
        Recipes { ctx: self.ctx }
    }

    /// Предметы: вес, сытость, прочность, инструмент ли. / What a thing is:
    /// its weight, food value, durability, tool tier -- `g.items().get("stone")`.
    pub fn items(&self) -> Items {
        Items
    }

    /// Puts an animal into the world: `g.spawn("sheep", (10.5, 70.0, 3.5))`.
    ///
    /// Names are the ones in `primitive_shared::animals::Species::name`.
    /// False if the name is unknown or the world is at its animal cap.
    pub fn spawn(&self, species: &str, at: impl Into<Pos>) -> bool {
        let Some(&kind) = primitive_shared::animals::Species::ALL
            .iter()
            .find(|s| s.name().eq_ignore_ascii_case(species.trim()))
        else {
            rules::complain(&format!(
                "there is no animal called \"{species}\" -- the names are in primitive_shared/src/creatures/animals.rs, Species::name"
            ));
            return false;
        };
        let at = at.into().narrow();
        // Spawned and the lock let go before the mods are told: they may
        // ask about the animal they were told about.
        let id = {
            let mut animals = self.ctx.animals.lock().unwrap_or_else(|e| e.into_inner());
            animals.spawn_at(kind, at)
        };
        match id {
            Some(entity) => {
                crate::entity_appeared(self.ctx, entity, at, true);
                true
            }
            None => false,
        }
    }

    /// Drops `count` of something on the ground, the way a broken block's
    /// drop lies there: it bobs, merges, is picked up by walking over it,
    /// and goes off with the rest of the floor.
    ///
    /// A cell `(x, y, z)` drops into the middle of it. False if the name
    /// is unknown, the count is zero, or the world is at its item cap.
    pub fn drop_item(&self, item: impl What, count: u32, at: impl Into<Pos>) -> bool {
        let Some(block) = item.resolve() else { return false };
        if count == 0 {
            return false;
        }
        let at = at.into();
        let mut items = self.ctx.items.lock().unwrap_or_else(|e| e.into_inner());
        items.spawn(block, count, (at.x, at.y, at.z), (0.0, 0.0, 0.0), None, std::time::Instant::now())
    }

    /// Says something to everybody, in the chat, as the server.
    pub fn broadcast(&self, text: &str) {
        self.ctx.registry.broadcast(server_says(text));
    }

    /// Runs a console command -- `/weather rain`, `/time set 0.5`,
    /// `/give alice flint 3` -- with the console's authority, and returns
    /// what it answered. Anything the console can do, a rule can do.
    pub fn run(&self, line: &str) -> Vec<String> {
        crate::run_command(self.ctx, line, crate::logic::commands::Permission::Operator, None)
    }

    /// Dice: `g.rng().chance(0.25)` is true one time in four.
    pub fn rng(&self) -> Dice {
        Dice {
            rng: crate::logic::rng::Rng::from_clock(),
            loaded: self.dice,
        }
    }

    /// How many ticks the server has run (twenty a second by default).
    pub fn tick(&self) -> u64 {
        self.ctx.clock.tick()
    }

    /// The whole server, for what is not in this file yet.
    ///
    /// **Read the note at the top of `game` before using it**: a guard
    /// taken from here and held across a call back into `G` is a hang.
    pub fn ctx(&self) -> &'a Arc<Context> {
        self.ctx
    }
}

/// A line from the server in the chat, as every other server line is
/// sent -- and sanitised as a player's would be, so a rule that pastes a
/// name into a sentence cannot put control characters on somebody's
/// screen.
fn server_says(text: &str) -> ServerMessage {
    ServerMessage::Chat {
        from: None,
        username: "server".to_string(),
        text: primitive_shared::protocol::sanitize_chat(text),
    }
}

// ------------------------------------------------------------ positions

/// A point in the world. Made from a cell `(x, y, z)` of `i32` -- which
/// is the middle of that cell -- or from a position of `f64` or `f32`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pos {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Pos {
    /// The cell this point is in.
    pub fn cell(self) -> (i32, i32, i32) {
        (self.x.floor() as i32, self.y.floor() as i32, self.z.floor() as i32)
    }

    fn narrow(self) -> (f32, f32, f32) {
        (self.x as f32, self.y as f32, self.z as f32)
    }
}

impl From<(i32, i32, i32)> for Pos {
    /// The middle of the cell, not its corner: a pebble dropped at the
    /// corner of a stone lands on the seam between four blocks, and one
    /// spawned at the corner of a cell is half inside the wall beside it.
    fn from((x, y, z): (i32, i32, i32)) -> Self {
        Pos { x: f64::from(x) + 0.5, y: f64::from(y) + 0.5, z: f64::from(z) + 0.5 }
    }
}

impl From<(f64, f64, f64)> for Pos {
    fn from((x, y, z): (f64, f64, f64)) -> Self {
        Pos { x, y, z }
    }
}

impl From<(f32, f32, f32)> for Pos {
    fn from((x, y, z): (f32, f32, f32)) -> Self {
        Pos { x: f64::from(x), y: f64::from(y), z: f64::from(z) }
    }
}

// ------------------------------------------------------------ names

/// Anything that names a block or an item: `"stone"`, `BLOCK_STONE`, or a
/// [`Block`] read out of the world.
pub trait What {
    /// The id, or `None` -- having said so on the console -- for a name
    /// nobody knows.
    fn resolve(self) -> Option<BlockId>;
}

impl What for &str {
    fn resolve(self) -> Option<BlockId> {
        id_named(self)
    }
}

impl What for &String {
    fn resolve(self) -> Option<BlockId> {
        id_named(self)
    }
}

impl What for BlockId {
    fn resolve(self) -> Option<BlockId> {
        if types::is_known_block(self) {
            Some(self)
        } else {
            rules::complain(&format!("{self} is not a block id the game knows"));
            None
        }
    }
}

impl What for Block {
    fn resolve(self) -> Option<BlockId> {
        Some(self.0)
    }
}

/// The id a name stands for.
///
/// **Forgiving about case and spaces** (`"Tall Grass"` is `tall_grass`),
/// because the names a beginner sees are the ones on the screen, and those
/// are capitalised and spaced. **Not forgiving about anything else**: a
/// misspelt name that silently matched its nearest neighbour would be a
/// rule that drops the wrong thing and says nothing.
///
/// A map built once, rather than the scan `api_impl::by_name` does, because
/// a rule that runs every tick and asks for a name every time would scan a
/// thousand rows twenty times a second.
pub fn id_named(name: &str) -> Option<BlockId> {
    use std::collections::HashMap;
    use std::sync::OnceLock;
    static NAMES: OnceLock<HashMap<&'static str, BlockId>> = OnceLock::new();
    let names = NAMES.get_or_init(|| types::ALL_BLOCK_IDS.iter().map(|&(id, name)| (name, id)).collect());
    let wanted = name.trim().to_ascii_lowercase().replace(' ', "_");
    if let Some(&id) = names.get(wanted.as_str()) {
        return Some(id);
    }
    // What it might have meant: every name that contains what was asked
    // for, or that what was asked for contains. Five at most, sorted, so
    // the same typo always gets the same answer.
    let mut near: Vec<&str> = names
        .keys()
        .copied()
        .filter(|known| !wanted.is_empty() && (known.contains(wanted.as_str()) || wanted.contains(known)))
        .collect();
    near.sort_unstable();
    near.truncate(5);
    let hint = if near.is_empty() {
        "the names are in primitive_shared/src/voxel/types.rs, ALL_BLOCK_IDS".to_string()
    } else {
        format!("did you mean {}?", near.join(", "))
    };
    rules::complain_once(&wanted, &format!("there is no block or item called \"{name}\" -- {hint}"));
    None
}

// ------------------------------------------------------------ blocks

/// One block: what is in a cell, or what something is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Block(pub BlockId);

impl Block {
    pub const AIR: Block = Block(BLOCK_AIR);

    /// The number the game keeps it as, variant bits and all.
    pub fn id(self) -> BlockId {
        self.0
    }

    /// Its name in `ALL_BLOCK_IDS`: `"stone"`.
    pub fn name(self) -> &'static str {
        types::block_name(self.0)
    }

    /// Whether it is that kind of block: `block.is("log")`.
    ///
    /// **By kind, not by exact id.** A log lying east-west and one standing
    /// up are different ids (`types::block_kind` strips the bits that say
    /// which way it lies, how grown it is, which wood it is), and a rule
    /// that asked "is this a log" and was told "no" about a fallen one
    /// would be a rule that works on half the logs in the world.
    pub fn is(self, what: impl What) -> bool {
        what.resolve().is_some_and(|other| types::block_kind(self.0) == types::block_kind(other))
    }

    pub fn is_air(self) -> bool {
        types::is_air(self.0)
    }

    /// Water, or anything else that flows.
    pub fn is_liquid(self) -> bool {
        types::is_liquid(self.0)
    }

    /// Whether something can be eaten.
    pub fn is_food(self) -> bool {
        primitive_shared::food::is_food(self.0)
    }
}

// ------------------------------------------------------------ the world

/// The blocks. From `g.world()`.
pub struct World<'a> {
    ctx: &'a Arc<Context>,
}

impl World<'_> {
    /// What is in a cell.
    ///
    /// **A chunk nobody has loaded reads as air**, and is not generated by
    /// asking -- the rule `api_impl::get_block` follows, for its reason: a
    /// call that made the server build terrain by asking about it is a way
    /// to stall it from a loop. [`World::is_loaded`] says which it was.
    pub fn block(&self, x: i32, y: i32, z: i32) -> Block {
        Block(self.ctx.world.cached_block(x, y, z).unwrap_or(BLOCK_AIR))
    }

    /// Whether the chunk with this cell in it is loaded.
    pub fn is_loaded(&self, x: i32, y: i32, z: i32) -> bool {
        self.ctx.world.cached_block(x, y, z).is_some()
    }

    /// Air, and loaded: an unloaded cell is not "empty", it is unknown.
    pub fn is_air(&self, x: i32, y: i32, z: i32) -> bool {
        self.ctx.world.cached_block(x, y, z).is_some_and(types::is_air)
    }

    /// Puts a block in a cell: `g.world().set_block(x, y, z, "stone")`.
    ///
    /// **Through every path a player's edit takes**, which is what makes it
    /// a change to the world rather than to an array: everybody who can see
    /// the cell is told (`broadcast_block`, which also tells the mods), the
    /// sand above may fall, the water beside it may flow, a fire placed here
    /// burns. The falling blocks' lock is let go before the mechanics are
    /// told, in that order -- see
    /// `no_edit_path_tells_the_mechanics_while_holding_the_falling_blocks`.
    ///
    /// **A cell in a chunk nobody has loaded is written too**: the world
    /// keeps every edit beside the generator's terrain (`World::set_block`'s
    /// overlay), so the block is there when somebody walks up to it. False
    /// only if the name is unknown or the cell is above or below the world.
    pub fn set_block(&self, x: i32, y: i32, z: i32, what: impl What) -> bool {
        let Some(block) = what.resolve() else { return false };
        if !self.ctx.world.set_block(x, y, z, block) {
            return false;
        }
        self.ctx.metrics.block_edits.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        {
            let mut sim = self.ctx.falling.lock().unwrap_or_else(|e| e.into_inner());
            sim.on_block_changed(x, y, z);
        }
        crate::notify_mechanics(self.ctx, x, y, z);
        crate::broadcast_block(self.ctx, (x, y, z), block);
        true
    }

    /// Takes the block out of a cell, leaving air. Nothing is dropped: a
    /// rule that wants a drop says so with `g.drop_item`.
    pub fn clear(&self, x: i32, y: i32, z: i32) -> bool {
        self.set_block(x, y, z, BLOCK_AIR)
    }

    /// How light a cell is, 0 (black) to 15: the brighter of the sky's
    /// light and a torch's.
    ///
    /// **Worked out on the spot, for that one chunk.** There is no light
    /// map on a server -- light is computed where it is drawn -- so this is
    /// one chunk's flood fill, with the neighbouring chunks treated as
    /// walls: sunlight down a column is exact, and a torch on the far side
    /// of a chunk border does not reach across (`lighting::compute_isolated`).
    /// Fine once in a while; not for every cell of a chunk every tick.
    pub fn light(&self, x: i32, y: i32, z: i32) -> u8 {
        let (sky, torch) = self.light_parts(x, y, z);
        sky.max(torch)
    }

    /// The sky's half of [`World::light`]: daylight, as if it were noon.
    pub fn sky_light(&self, x: i32, y: i32, z: i32) -> u8 {
        self.light_parts(x, y, z).0
    }

    fn light_parts(&self, x: i32, y: i32, z: i32) -> (u8, u8) {
        if y < 0 || y >= types::CHUNK_SIZE_Y as i32 {
            // Above the world is open sky; below it is nothing at all.
            return if y < 0 { (0, 0) } else { (types::MAX_LIGHT, 0) };
        }
        let (pos, lx, lz) = types::ChunkPos::from_global(self.ctx.world.wrap().wrap_block(x, Row::of_block(z)), z);
        let Some(chunk) = self.ctx.world.cached(pos) else { return (0, 0) };
        let light = primitive_shared::lighting::compute_isolated(&chunk.to_blocks());
        // Low nibble is sky, high is block light (`lighting::LightMap`).
        let packed = light.get(types::Chunk::index(lx, y as usize, lz)).copied().unwrap_or(0);
        (packed & 0x0F, (packed >> 4) & 0x0F)
    }

    /// Nothing opaque between this cell and the sky: the question "is it
    /// raining on me". Exact, one column, unlike [`World::light`].
    pub fn open_to_sky(&self, x: i32, y: i32, z: i32) -> bool {
        if y >= types::CHUNK_SIZE_Y as i32 {
            return true;
        }
        if y < 0 {
            return false;
        }
        let (pos, lx, lz) = types::ChunkPos::from_global(self.ctx.world.wrap().wrap_block(x, Row::of_block(z)), z);
        // Unloaded reads as roofed: a rule that rains on a player whose
        // chunk has not arrived would be raining on somebody indoors.
        let Some(chunk) = self.ctx.world.cached(pos) else { return false };
        ((y as usize + 1)..types::CHUNK_SIZE_Y).all(|cy| !types::is_opaque(chunk.get(lx, cy, lz)))
    }

    /// The landscape's own name for where a column is: `"desert"`,
    /// `"plains"` -- `worldgen::Biome::name`.
    pub fn biome(&self, x: i32, z: i32) -> &'static str {
        self.ctx.world.biome_at(x, z).name()
    }

    /// Where a new player starts.
    pub fn spawn_point(&self) -> Pos {
        self.ctx.world.spawn_point().into()
    }
}

// ------------------------------------------------------------ players

/// One player. From `g.players()`, `g.player(id)` or an event's `e.player`.
///
/// Holds the player's handle, not their state: every call takes the
/// state's lock for itself and lets go before it returns, so a `Player`
/// can be kept for the length of a rule and asked anything in any order.
#[derive(Clone)]
pub struct Player {
    ctx: Arc<Context>,
    handle: Arc<PlayerHandle>,
}

impl std::fmt::Debug for Player {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Player({} #{})", self.handle.username, self.handle.id)
    }
}

impl Player {
    pub(crate) fn of(ctx: &Arc<Context>, handle: Arc<PlayerHandle>) -> Self {
        Player { ctx: Arc::clone(ctx), handle }
    }

    fn state(&self) -> std::sync::MutexGuard<'_, crate::net::players::PlayerRuntime> {
        self.handle.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn id(&self) -> PlayerId {
        self.handle.id
    }

    pub fn name(&self) -> &str {
        &self.handle.username
    }

    /// Where their feet are.
    pub fn pos(&self) -> Pos {
        self.state().position.into()
    }

    /// The cell their feet are in.
    pub fn cell(&self) -> (i32, i32, i32) {
        self.pos().cell()
    }

    /// Health, 0 to [`crate::survival::MAX_HEALTH`] (20).
    pub fn health(&self) -> f32 {
        self.state().vitals.health()
    }

    pub fn is_dead(&self) -> bool {
        self.state().vitals.is_dead()
    }

    /// How warm their body is, in degrees: 37 is well, under 35 is cold.
    pub fn body_temperature(&self) -> f32 {
        self.state().vitals.temperature()
    }

    /// How warm the air round them is, in degrees, as the body last felt it.
    pub fn air_temperature(&self) -> f32 {
        self.state().ambient.temperature_c
    }

    /// Gives health back, up to the most there is. Not to a corpse:
    /// coming back is the respawn's, and a heal that raised the dead
    /// where they fell is the bug `heal_player` remembers.
    pub fn heal(&self, amount: f32) {
        let outcome = crate::heal_player(&self.ctx, &self.handle, amount);
        crate::report_vitals(&self.ctx, &self.handle, outcome);
    }

    /// Takes health off, as a blow does: `player.hurt(2.0, "was stung")`.
    ///
    /// **Through the one door every blow comes through** (`strike_player`),
    /// so armour takes its share, the mods hear `PlayerHurt`, the rules hear
    /// `player_hurt`, and a blow that kills is a death with the cause on
    /// it. A bruise, because it asks least of a player who could not see
    /// it coming -- it fades by itself.
    pub fn hurt(&self, amount: f32, cause: &str) {
        if !amount.is_finite() || amount <= 0.0 {
            return;
        }
        let cause = if cause.trim().is_empty() { "was struck down" } else { cause };
        let outcome =
            crate::strike_player(&self.ctx, &self.handle, amount, cause, primitive_shared::injury::Blow::Blunt);
        crate::report_vitals(&self.ctx, &self.handle, outcome);
    }

    /// Puts things in their pack: `player.give("bread", 2)`. Answers how
    /// many did **not** fit, which a rule may drop at their feet.
    pub fn give(&self, item: impl What, count: u32) -> u32 {
        let Some(block) = item.resolve() else { return count };
        if count == 0 {
            return 0;
        }
        let left = {
            let mut state = self.state();
            let left = state.inventory.add(block, count);
            state.inventory_dirty = true;
            left
        };
        // The pack is sent, and the weight is weighed: a stone in the pack
        // the client is not told about is a pack that disagrees with its
        // owner's screen, and one the body does not carry is free.
        crate::send_inventory(&self.handle);
        crate::refresh_carried_weight(&self.handle);
        left
    }

    /// Gives, and drops at their feet whatever did not fit -- the way the
    /// game's own gifts never vanish.
    pub fn give_or_drop(&self, item: impl What, count: u32) {
        let Some(block) = item.resolve() else { return };
        let left = self.give(block, count);
        if left > 0 {
            G::with_dice(&self.ctx, None).drop_item(block, left, self.pos());
        }
    }

    /// Takes up to `count` of something out of their pack, and answers
    /// how many it took: as many as there were, up to `count`. A rule that
    /// wants all or nothing asks `count` first.
    pub fn take(&self, item: impl What, count: u32) -> u32 {
        let Some(block) = item.resolve() else { return 0 };
        let got = {
            let mut state = self.state();
            let have = state.inventory.count(block).min(count);
            if have > 0 && state.inventory.take_exact(block, have) {
                state.inventory_dirty = true;
                have
            } else {
                0
            }
        };
        if got > 0 {
            crate::send_inventory(&self.handle);
            crate::refresh_carried_weight(&self.handle);
        }
        got
    }

    /// Whether they carry at least one.
    pub fn has(&self, item: impl What) -> bool {
        self.count(item) > 0
    }

    /// How many they carry.
    pub fn count(&self, item: impl What) -> u32 {
        let Some(block) = item.resolve() else { return 0 };
        self.state().inventory.count(block)
    }

    /// What is in the hand: the selected square of the hotbar, air if
    /// it is empty.
    pub fn holding(&self) -> Block {
        let state = self.state();
        Block(state.inventory.block_in(state.selected_slot).unwrap_or(BLOCK_AIR))
    }

    /// Рюкзак (копия на момент вопроса). / The pack, as it is now: slots,
    /// counts, the first empty slot -- `player.inventory().first_empty()`.
    pub fn inventory(&self) -> Inventory {
        Inventory::of(&self.handle)
    }

    /// Что надето. / What they wear, slot by slot: `player.equipment().worn("chest")`.
    pub fn equipment(&self) -> Equipment {
        Equipment::of(&self.handle)
    }

    /// Тело: голод, жажда, тепло, усталость, промокание. / The body:
    /// hunger, thirst, warmth, tiredness, wet -- read and set, and the
    /// client told: `player.body().set_hunger(0.5)`.
    pub fn body(&self) -> Body {
        Body { handle: Arc::clone(&self.handle) }
    }

    /// Says something to this player alone, in the chat.
    pub fn tell(&self, text: &str) {
        self.handle.send(server_says(text));
    }

    /// Opens a window on their screen: a title, some text, and an OK
    /// button -- `player.window("Совет", "Огонь гаснет под дождём.")`.
    ///
    /// **The server's window, with the server's blue rim** (`ui::server_form`),
    /// because it is the server's: the one thing over the world a player
    /// can be shown that the game did not draw, and the rim is how they
    /// tell. Through the plugins' own path (`send_form`), so it is checked
    /// and rate-limited the same way; a refusal goes in the log.
    pub fn window(&self, title: &str, text: &str) {
        use primitive_shared::form::FormElement;
        let elements = vec![
            FormElement::Text(text.to_string()),
            FormElement::Button { label: "OK".to_string() },
        ];
        crate::send_form(&self.ctx, self.handle.id, |slot| slot.open("rules".to_string(), title.to_string(), elements));
    }

    /// Moves them, and tells their client: `player.teleport((0, 80, 0))`.
    ///
    /// Through `crate::teleport`, which tells the anticheat and the fall
    /// tracker too -- a move they were not told about is a teleport hack to
    /// one and a hundred-block fall to the other.
    pub fn teleport(&self, to: impl Into<Pos>) {
        let to = to.into();
        if !(to.x.is_finite() && to.y.is_finite() && to.z.is_finite()) {
            return;
        }
        crate::teleport(&self.handle, to.x, to.y, to.z, "moved by a rule");
    }

    /// Feet or head in water.
    ///
    /// Asked of the world rather than of `swimming`, which is "past the
    /// waist" and kept only for how others draw them: a player wading
    /// knee-deep is in the water by any rule's reading.
    pub fn is_in_water(&self) -> bool {
        let (x, y, z) = self.cell();
        let world = World { ctx: &self.ctx };
        world.block(x, y, z).is_liquid() || world.block(x, y + 1, z).is_liquid()
    }

    /// Whether this player may use operator commands -- the same answer
    /// the chat's `/time` gets (`commands::permission_for`), or a rule and
    /// the server would disagree about who is in charge.
    pub fn is_operator(&self) -> bool {
        if crate::host_by_switch(&self.ctx, self.handle.addr) {
            return true;
        }
        crate::profile_says_operator(&self.ctx, &self.handle) == Some(true)
    }
}

// ------------------------------------------------------------ time

/// The clock. From `g.time()`.
pub struct Time<'a> {
    ctx: &'a Arc<Context>,
}

impl Time<'_> {
    /// The hour, 0.0 to 24.0: 12.0 is noon, 6.5 is half past six.
    pub fn hour(&self) -> f32 {
        self.ctx.clock.time_of_day() * 24.0
    }

    /// Dark out: before six and after six. The same comparison the animals
    /// sleep by (`animals::is_night`), so a rule's night and theirs agree.
    pub fn is_night(&self) -> bool {
        crate::logic::animals::is_night(self.ctx.clock.time_of_day())
    }

    pub fn is_day(&self) -> bool {
        !self.is_night()
    }

    /// Which day of the world it is, counting from 0.
    pub fn day(&self) -> u32 {
        self.ctx.clock.world_days().max(0.0) as u32
    }

    /// Sets the clock to an hour of today, and tells everybody's sky.
    pub fn set_hour(&self, hour: f32) {
        if !hour.is_finite() {
            return;
        }
        let t = (hour / 24.0).rem_euclid(1.0);
        self.ctx.clock.set_time_of_day(t);
        crate::time_changed(self.ctx, t);
    }
}

// ------------------------------------------------------------ weather

/// The sky. From `g.weather()`.
pub struct Weather<'a> {
    ctx: &'a Arc<Context>,
}

impl Weather<'_> {
    fn now(&self) -> primitive_shared::weather::Weather {
        self.ctx.sky.lock().unwrap_or_else(|e| e.into_inner()).weather()
    }

    /// Rain, or a storm (which is rain with thunder).
    pub fn is_raining(&self) -> bool {
        !matches!(self.now(), primitive_shared::weather::Weather::Clear)
    }

    pub fn is_storm(&self) -> bool {
        matches!(self.now(), primitive_shared::weather::Weather::Storm)
    }

    /// `"clear"`, `"rain"` or `"storm"`.
    pub fn name(&self) -> &'static str {
        self.now().name()
    }

    /// Makes it `"clear"`, `"rain"` or `"storm"`, through `/weather` --
    /// so the fires, the kilns and every client hear about it the way they
    /// do when an operator types it.
    pub fn set(&self, weather: &str) -> bool {
        let reply = crate::run_command(
            self.ctx,
            &format!("/weather {}", weather.trim()),
            crate::logic::commands::Permission::Operator,
            None,
        );
        let ok = reply.iter().any(|line| line.starts_with("weather set to"));
        if !ok {
            rules::complain(&format!("the weather cannot be \"{weather}\" -- it is clear, rain or storm"));
        }
        ok
    }

    /// How warm the air is at a place, in degrees: the biome, the height,
    /// the hour, the season, the rain and any fire near by, exactly as a
    /// body standing there would feel it (`climate::Ambient`).
    pub fn temperature_at(&self, at: impl Into<Pos>) -> f32 {
        let sky = self.now();
        let fires = self.ctx.fires.lock().unwrap_or_else(|e| e.into_inner());
        crate::climate::Ambient::of(&self.ctx.world, &fires, at.into().narrow(), self.ctx.clock.world_days(), sky)
            .temperature_c
    }
}

// ------------------------------------------------------------ dice

/// Random numbers. From `g.rng()`.
pub struct Dice {
    rng: crate::logic::rng::Rng,
    /// What every throw comes up as in a test that loaded the dice. A
    /// number in 0..1, read as "the throw".
    loaded: Option<f32>,
}

impl Dice {
    /// True with probability `p`: `chance(0.25)` is one time in four.
    pub fn chance(&mut self, p: f32) -> bool {
        match self.loaded {
            Some(throw) => throw < p.clamp(0.0, 1.0),
            None => self.rng.chance(p),
        }
    }

    /// A whole number from 0 up to, not including, `n`.
    pub fn below(&mut self, n: u32) -> u32 {
        match self.loaded {
            Some(throw) => ((throw * n as f32) as u32).min(n.saturating_sub(1)),
            None => self.rng.below(n),
        }
    }

    /// A number between `low` and `high`.
    pub fn range(&mut self, low: f32, high: f32) -> f32 {
        match self.loaded {
            Some(throw) if high > low => low + throw * (high - low),
            Some(_) => low,
            None => self.rng.range(low, high),
        }
    }
}
