//! Where the owner's rules are kept, and the one place they are called from.
//!
//! [`On`] is the list a rule is written into (`on.block_broken(|g, e| ...)`,
//! in `crate::my_rules`), and the functions at the bottom of this file are
//! what the server's own event points call to hear them.
//!
//! ## One dispatch, not a parallel one
//!
//! **Every rule is heard from a point the mods and the plugins already
//! hear**, and from nowhere else: `crate::fire_plugin_hook` for the events
//! the two extension points share (a join, a death, a command, the
//! once-a-second tick), and the typed functions beside it in `lib.rs` for
//! the ones only a mod hears (`crate::player_hurt`). Where the game had no
//! event point at all -- "a block *was* broken", as against the plugins'
//! "may this block be broken" -- the new one is a single line at the end of
//! the path that did it, after everything that could still refuse. A rule
//! that heard about a break the anticheat then put back would drop a pebble
//! for a stone that is still there.
//!
//! The rejected alternative was a second set of hooks threaded through the
//! code beside the first, and it is the drift `logic::mods` describes
//! between the mods and the plugins, one level worse: three lists of when a
//! block is broken that gradually stop agreeing.
//!
//! ## The rules are kept behind a lock that is never held while one runs
//!
//! `Context::rules` is an `RwLock<Arc<On>>`, read for exactly as long as it
//! takes to clone the `Arc`. A rule may then do anything -- including what
//! makes another rule run -- without a lock of this module's on the stack.
//! That is the mod host's shape (`logic::mods`: "lock, copy out, drop the
//! lock, call") for the mod host's reason: the first version of the mod
//! host held its lock across the call and deadlocked the first mod that
//! called back in.
//!
//! ## A rule that sets off itself
//!
//! A rule that hurts a player from `player_hurt` hurts them again, which is
//! `player_hurt` again, for ever -- a stack overflow from a three-line rule.
//! So rules nest at most [`DEEPEST`] deep on one thread, and the one that
//! would have gone deeper is skipped and named on the console, once. Deep
//! enough for a rule that gives a pebble that is then eaten; shallow enough
//! that the loop costs four calls and a line, not the game.

use std::cell::Cell;
use std::panic::Location;
use std::sync::Arc;

use primitive_shared::protocol::PlayerId;

use super::{Block, Player, Pos, G};
use crate::logic::plugins::Value;
use crate::net::players::PlayerHandle;
use crate::Context;

// ------------------------------------------------------------ events

/// A player broke a block, and it is gone: after the anticheat, the tool
/// rule, the plugins and the write. The drop is already on the ground.
#[derive(Debug, Clone)]
pub struct BlockBroken {
    pub player: Player,
    /// The cell it was in.
    pub at: (i32, i32, i32),
    /// What was there.
    pub block: Block,
}

/// A player put a block down, and it is there.
#[derive(Debug, Clone)]
pub struct BlockPlaced {
    pub player: Player,
    pub at: (i32, i32, i32),
    /// What is there now.
    pub block: Block,
}

/// Somebody came into the world.
#[derive(Debug, Clone)]
pub struct Joined {
    pub player: Player,
}

/// Somebody left. **Only an id and a name**: by the time this is heard
/// they are out of the player list, and nothing can be given to or asked
/// of a player who is not there.
#[derive(Debug, Clone)]
pub struct Left {
    pub id: PlayerId,
    pub name: String,
}

/// Somebody ate something, and it went down.
#[derive(Debug, Clone)]
pub struct Ate {
    pub player: Player,
    pub food: Block,
}

/// Somebody drank: from a jug, a river, a barrel.
#[derive(Debug, Clone)]
pub struct Drank {
    pub player: Player,
}

/// A blow is about to land on a player: `damage` is what gets through,
/// after the shield and the armour.
#[derive(Debug, Clone)]
pub struct Hurt {
    pub player: Player,
    pub damage: f32,
    pub cause: String,
}

/// A player died.
#[derive(Debug, Clone)]
pub struct Died {
    pub player: Player,
    pub cause: String,
}

/// An animal died -- of a spear, a fall, a fire, held breath; **any**
/// death, because the body is laid the same way whatever killed it
/// (`crate::lay_carcass`), and nothing at that point knows who swung.
#[derive(Debug, Clone)]
pub struct AnimalDied {
    /// `"sheep"`, `"deer"` -- `Species::name`.
    pub species: &'static str,
    /// Where the body came to rest.
    pub at: Pos,
}

/// A player used a block -- the right button, or a long touch: a fire,
/// a river, a chest. Heard after the game has done whatever it does.
#[derive(Debug, Clone)]
pub struct RightClick {
    pub player: Player,
    pub at: (i32, i32, i32),
    /// What was in the cell when it was clicked.
    pub block: Block,
}

/// Somebody said something in the chat (not a command).
#[derive(Debug, Clone)]
pub struct Chat {
    pub player: Player,
    pub text: String,
}

// ------------------------------------------------------------ the list

type Hook<E> = Rule<dyn Fn(&G, &E) + Send + Sync>;
type Beat = Rule<dyn Fn(&G) + Send + Sync>;
type Command = Rule<dyn Fn(&G, &Player, &[&str]) + Send + Sync>;

/// One rule, and the line of `my_rules.rs` it was written on -- which is
/// what the console names when it goes wrong, because "a rule asked for
/// an item called 'bred'" is no help in a file of twenty rules.
struct Rule<F: ?Sized> {
    at: &'static Location<'static>,
    run: Box<F>,
}

/// The rules of the game the owner added: what `my_rules::rules` writes
/// into, and what the server calls.
#[derive(Default)]
pub struct On {
    block_broken: Vec<Hook<BlockBroken>>,
    block_placed: Vec<Hook<BlockPlaced>>,
    player_joined: Vec<Hook<Joined>>,
    player_left: Vec<Hook<Left>>,
    ate: Vec<Hook<Ate>>,
    drank: Vec<Hook<Drank>>,
    player_hurt: Vec<Hook<Hurt>>,
    player_died: Vec<Hook<Died>>,
    animal_died: Vec<Hook<AnimalDied>>,
    right_click_block: Vec<Hook<RightClick>>,
    chat: Vec<Hook<Chat>>,
    every_second: Vec<Beat>,
    every_tick: Vec<Beat>,
    commands: Vec<(String, Command)>,
    /// A test's loaded dice. See [`On::loaded_dice`].
    pub(crate) dice: Option<f32>,
}

/// Writes the registration methods, which are all the same three lines.
/// `#[track_caller]` is what makes `Location::caller()` the owner's line
/// rather than this file's.
macro_rules! hooks {
    ($($(#[$doc:meta])* $name:ident: $event:ty;)*) => {$(
        $(#[$doc])*
        #[track_caller]
        pub fn $name(&mut self, rule: impl Fn(&G, &$event) + Send + Sync + 'static) -> &mut Self {
            self.$name.push(Rule { at: Location::caller(), run: Box::new(rule) });
            self
        }
    )*};
}

impl On {
    pub fn new() -> Self {
        Self::default()
    }

    /// The rules `build` writes, as a list. For a test that wants exactly
    /// one rule switched on: `On::with(my_rules::pebbles_from_stone)`.
    pub fn with(build: impl FnOnce(&mut On)) -> Self {
        let mut on = On::new();
        build(&mut on);
        on
    }

    hooks! {
        /// `|g, e|` with `e.player`, `e.at`, `e.block` (what was broken).
        block_broken: BlockBroken;
        /// `|g, e|` with `e.player`, `e.at`, `e.block` (what was put down).
        block_placed: BlockPlaced;
        /// `|g, e|` with `e.player`.
        player_joined: Joined;
        /// `|g, e|` with `e.id` and `e.name` -- the player is already gone.
        player_left: Left;
        /// `|g, e|` with `e.player` and `e.food`, after it was eaten.
        ate: Ate;
        /// `|g, e|` with `e.player`, after the drink.
        drank: Drank;
        /// `|g, e|` with `e.player`, `e.damage`, `e.cause`, as the blow lands.
        player_hurt: Hurt;
        /// `|g, e|` with `e.player` and `e.cause`.
        player_died: Died;
        /// `|g, e|` with `e.species` and `e.at`.
        animal_died: AnimalDied;
        /// `|g, e|` with `e.player`, `e.at`, `e.block`.
        right_click_block: RightClick;
        /// `|g, e|` with `e.player` and `e.text`.
        chat: Chat;
    }

    /// `|g|`, once a second -- the plugins' tick, on the same beat.
    #[track_caller]
    pub fn every_second(&mut self, rule: impl Fn(&G) + Send + Sync + 'static) -> &mut Self {
        self.every_second.push(Rule { at: Location::caller(), run: Box::new(rule) });
        self
    }

    /// `|g|`, twenty times a second. **Keep it short**: whatever it costs,
    /// every player pays it in every snapshot. `every_second` is almost
    /// always what is wanted.
    #[track_caller]
    pub fn every_tick(&mut self, rule: impl Fn(&G) + Send + Sync + 'static) -> &mut Self {
        self.every_tick.push(Rule { at: Location::caller(), run: Box::new(rule) });
        self
    }

    /// A new chat command: `on.chat_command("heal", |g, player, args| ...)`
    /// answers `/heal` and `/heal 5` (`args` is `["5"]`).
    ///
    /// **Only for a name the game does not already have.** The game's own
    /// commands are parsed first, and an unknown one is what is offered to
    /// the mods, the rules and the plugins -- the same order `/home` from a
    /// plugin has always gone through. Anybody may type it: a rule that is
    /// for operators asks `player.is_operator()` itself.
    #[track_caller]
    pub fn chat_command(
        &mut self,
        name: &str,
        rule: impl Fn(&G, &Player, &[&str]) + Send + Sync + 'static,
    ) -> &mut Self {
        let name = name.trim().trim_start_matches('/').to_ascii_lowercase();
        self.commands.push((name, Rule { at: Location::caller(), run: Box::new(rule) }));
        self
    }

    /// **Every throw of `g.rng()` comes up `throw`** (0..1) while these
    /// rules are installed. For a test of a rule that happens one time in
    /// four, which would otherwise be a test that passes one time in four.
    #[doc(hidden)]
    pub fn loaded_dice(mut self, throw: f32) -> Self {
        self.dice = Some(throw.clamp(0.0, 1.0));
        self
    }

    /// No rules at all -- the game as it ships.
    pub fn is_empty(&self) -> bool {
        self.block_broken.is_empty()
            && self.block_placed.is_empty()
            && self.player_joined.is_empty()
            && self.player_left.is_empty()
            && self.ate.is_empty()
            && self.drank.is_empty()
            && self.player_hurt.is_empty()
            && self.player_died.is_empty()
            && self.animal_died.is_empty()
            && self.right_click_block.is_empty()
            && self.chat.is_empty()
            && self.every_second.is_empty()
            && self.every_tick.is_empty()
            && self.commands.is_empty()
    }
}

// ------------------------------------------------------------ installing

/// The rules a new server starts with: whatever `my_rules::rules` writes.
pub(crate) fn the_owners() -> std::sync::RwLock<Arc<On>> {
    std::sync::RwLock::new(Arc::new(On::with(crate::my_rules::rules)))
}

/// Replaces the rules of a running server. For a test, or a tool, that
/// wants a different set from `my_rules`.
pub fn install(ctx: &Arc<Context>, on: On) {
    *ctx.rules.write().unwrap_or_else(|e| e.into_inner()) = Arc::new(on);
}

/// The rules, if there are any. The lock is held for the clone and no
/// longer -- see the module note.
pub(crate) fn installed(ctx: &Arc<Context>) -> Option<Arc<On>> {
    let on = Arc::clone(&ctx.rules.read().unwrap_or_else(|e| e.into_inner()));
    (!on.is_empty()).then_some(on)
}

// ------------------------------------------------------------ calling

/// How deep rules may set each other off on one thread. See the module note.
const DEEPEST: u8 = 4;

thread_local! {
    static DEPTH: Cell<u8> = const { Cell::new(0) };
    /// The rule on this thread's stack, for the console to name.
    static CURRENT: Cell<Option<&'static Location<'static>>> = const { Cell::new(None) };
}

/// Puts `DEPTH` and `CURRENT` back however the call ends -- a guard, and
/// not two statements after the call, for the reason `mods::Calling` is
/// one.
struct Calling {
    depth: u8,
    current: Option<&'static Location<'static>>,
}

impl Drop for Calling {
    fn drop(&mut self) {
        DEPTH.with(|d| d.set(self.depth));
        CURRENT.with(|c| c.set(self.current));
    }
}

fn call(at: &'static Location<'static>, run: impl FnOnce()) {
    let depth = DEPTH.with(Cell::get);
    if depth >= DEEPEST {
        complain_once(
            &format!("deep {at}"),
            &format!(
                "the rule at {at} was skipped: rules set each other off {DEEPEST} deep. \
                 A rule that does what it listens for -- hurts a player from player_hurt -- does it for ever"
            ),
        );
        return;
    }
    let _restore = Calling { depth, current: CURRENT.with(|c| c.replace(Some(at))) };
    DEPTH.with(|d| d.set(depth + 1));
    run();
}

/// Says on the console that a rule asked for something that cannot be,
/// naming the rule's own line.
///
/// `eprintln!` and not gated on `options.logging`, for the reason a mod's
/// log line is not (`api_impl::log`): the embedded server is quiet because
/// its stdout is the player's, and the player here is the person who wrote
/// the rule and needs to know why it does nothing.
pub(crate) fn complain(text: &str) {
    match CURRENT.with(Cell::get) {
        Some(at) => eprintln!("[rules] {at}: {text}"),
        None => eprintln!("[rules] {text}"),
    }
}

/// The same, once per rule and `key` for the life of the process: a typo
/// in a rule that runs every tick is one line, not twenty a second.
pub(crate) fn complain_once(key: &str, text: &str) {
    use std::collections::HashSet;
    use std::sync::{Mutex, OnceLock};
    static SAID: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    let at = CURRENT.with(Cell::get).map(|at| at.to_string()).unwrap_or_default();
    let fresh = SAID
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(format!("{at} {key}"));
    if fresh {
        complain(text);
    }
}

/// Runs every rule in one list, with an event built only if there is a
/// rule to hear it -- a player handle cloned for an event nobody listens
/// to is the cost a server without rules should not pay.
fn hear<E>(
    ctx: &Arc<Context>,
    list: impl Fn(&On) -> &Vec<Hook<E>>,
    event: impl FnOnce() -> Option<E>,
) {
    let Some(on) = installed(ctx) else { return };
    let rules = list(&on);
    if rules.is_empty() {
        return;
    }
    let Some(event) = event() else { return };
    let g = G::with_dice(ctx, on.dice);
    for rule in rules {
        call(rule.at, || (rule.run)(&g, &event));
    }
}

fn hear_plain(ctx: &Arc<Context>, list: impl Fn(&On) -> &Vec<Beat>) {
    let Some(on) = installed(ctx) else { return };
    let g = G::with_dice(ctx, on.dice);
    for rule in list(&on) {
        call(rule.at, || (rule.run)(&g));
    }
}

fn player(ctx: &Arc<Context>, id: PlayerId) -> Option<Player> {
    ctx.registry.get(id).map(|handle| Player::of(ctx, handle))
}

// ------------------------------------------------------------ the event points

/// The events the plugins and the mods share, heard from inside
/// `crate::fire_plugin_hook` by the same name and the same arguments.
///
/// The argument lists are positional because a Rhai script is, and this is
/// where the positions get names -- the counterpart of `native_payload`,
/// for the same reason in the same place. Answers `false` when a rule's
/// command handled the line, which is how `fire_plugin_hook` says "handled".
pub(crate) fn hook(ctx: &Arc<Context>, hook: &str, args: &[Value]) -> bool {
    let int = |n: usize| match args.get(n) {
        Some(Value::Int(v)) => Some(*v),
        _ => None,
    };
    let text = |n: usize| match args.get(n) {
        Some(Value::Text(v)) => v.clone(),
        _ => String::new(),
    };
    let who = |n: usize| int(n).and_then(|id| player(ctx, id.max(0) as PlayerId));
    match hook {
        "on_tick" => hear_plain(ctx, |on| &on.every_second),
        "on_join" => hear(ctx, |on| &on.player_joined, || Some(Joined { player: who(0)? })),
        "on_leave" => hear(ctx, |on| &on.player_left, || {
            Some(Left { id: int(0)?.max(0) as PlayerId, name: text(1) })
        }),
        "on_death" => hear(ctx, |on| &on.player_died, || Some(Died { player: who(0)?, cause: text(1) })),
        "on_drink" => hear(ctx, |on| &on.drank, || Some(Drank { player: who(0)? })),
        "on_chat" => hear(ctx, |on| &on.chat, || Some(Chat { player: who(0)?, text: text(1) })),
        "on_command" => {
            let words: Vec<&str> = match args.get(2) {
                Some(Value::List(items)) => items
                    .iter()
                    .filter_map(|item| match item {
                        Value::Text(word) => Some(word.as_str()),
                        _ => None,
                    })
                    .collect(),
                _ => Vec::new(),
            };
            return !command(ctx, int(0).unwrap_or(0).max(0) as PlayerId, &text(1), &words);
        }
        _ => {}
    }
    true
}

/// A rule's chat command, if one has this name. True when one did.
fn command(ctx: &Arc<Context>, caller: PlayerId, name: &str, args: &[&str]) -> bool {
    let Some(on) = installed(ctx) else { return false };
    let name = name.to_ascii_lowercase();
    let mut matching = on.commands.iter().filter(|(n, _)| *n == name).peekable();
    if matching.peek().is_none() {
        return false;
    }
    // The console has no pack, no position and no health, and a rule's
    // command is written about a player. Said, and counted as handled:
    // "unknown command" would be a lie about a command that exists.
    let Some(player) = player(ctx, caller) else {
        eprintln!("[rules] /{name} is a rule's command and needs a player to run it");
        return true;
    };
    let g = G::with_dice(ctx, on.dice);
    for (_, rule) in matching {
        call(rule.at, || (rule.run)(&g, &player, args));
    }
    true
}

/// Twenty times a second, from the tick loop, beside the plugins' tick.
pub(crate) fn tick(ctx: &Arc<Context>) {
    hear_plain(ctx, |on| &on.every_tick);
}

/// A player's break or placement went through. Called once, at the end of
/// the `SetBlock` path, after everything that could still have refused.
pub(crate) fn edited(ctx: &Arc<Context>, handle: &Arc<PlayerHandle>, at: (i32, i32, i32), was: u16, now: u16) {
    if primitive_shared::types::is_air(now) {
        if !primitive_shared::types::is_air(was) {
            hear(ctx, |on| &on.block_broken, || {
                // Whole, not the last quarter of it: a stone dug in four
                // slices is broken as `stone` with the dug bits on it
                // (`dig::whole`), and a rule asked about the stone.
                let block = Block(primitive_shared::dig::whole(was));
                Some(BlockBroken { player: Player::of(ctx, Arc::clone(handle)), at, block })
            });
        }
    } else {
        hear(ctx, |on| &on.block_placed, || {
            Some(BlockPlaced { player: Player::of(ctx, Arc::clone(handle)), at, block: Block(now) })
        });
    }
}

/// Eaten, from `eat_from_slot`, after the food went down.
pub(crate) fn ate(ctx: &Arc<Context>, handle: &Arc<PlayerHandle>, food: u16) {
    hear(ctx, |on| &on.ate, || Some(Ate { player: Player::of(ctx, Arc::clone(handle)), food: Block(food) }));
}

/// A blow, from `crate::player_hurt` -- the mods' `PlayerHurt`, the same call.
pub(crate) fn hurt(ctx: &Arc<Context>, id: PlayerId, damage: f32, cause: &str) {
    hear(ctx, |on| &on.player_hurt, || Some(Hurt { player: player(ctx, id)?, damage, cause: cause.to_string() }));
}

/// A body, from `crate::lay_carcass`, which every animal death goes through.
pub(crate) fn animal_died(ctx: &Arc<Context>, species: primitive_shared::animals::Species, at: (f32, f32, f32)) {
    hear(ctx, |on| &on.animal_died, || Some(AnimalDied { species: species.name(), at: at.into() }));
}

/// A used block, from the `UseBlock` message, after the game answered it.
pub(crate) fn right_clicked(ctx: &Arc<Context>, handle: &Arc<PlayerHandle>, at: (i32, i32, i32), block: u16) {
    hear(ctx, |on| &on.right_click_block, || {
        Some(RightClick { player: Player::of(ctx, Arc::clone(handle)), at, block: Block(block) })
    });
}
