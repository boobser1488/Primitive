//! Базовый серверный античит.
//!
//! The rule this module exists to enforce is the one from the plan:
//! **никогда не доверяйте клиенту**. Everything a client asserts about
//! itself -- where it is, whether it's standing on something, what block
//! it just broke six hundred metres away -- is treated as a claim to be
//! checked, not a fact to be applied.
//!
//! What it checks
//! - **Sanity**: NaN/infinite coordinates, positions outside the world
//!   border. These are instant kicks; no legitimate client produces them.
//! - **Speed**, as a distance budget rather than an instantaneous
//!   `distance / dt`. Naive per-update speed checks are the classic
//!   source of false positives: after a network stall, several updates
//!   arrive back-to-back, so `dt` is tiny while the distance is real. A
//!   budget that refills at the legal speed and is spent by actual
//!   movement tolerates that burst while still capping *sustained* speed.
//! - **Teleport**: a single jump larger than any plausible step, which no
//!   amount of lag explains.
//! - **Flight/hover**: sustained climb while airborne, and floating in
//!   place with nothing underneath. Both cross-checked against the real
//!   world -- but only against chunks already in cache, so a client can't
//!   use these checks to make the server generate terrain on demand.
//! - **Reach**: block edits are measured from the player's *last
//!   server-known* eye position, not from a position supplied with the
//!   edit.
//! - **Rate limits**: per-message-class token buckets, so a flood of
//!   chunk requests or block edits costs the attacker a disconnect rather
//!   than costing the server its tick budget.
//!
//! What it deliberately does not do: full server-side movement
//! simulation. That's the real fix for movement cheating, and it needs
//! the server to run the same collision code as the client. This is the
//! "basic" layer -- it catches the obvious things cheaply, and the
//! violation scoring below is designed so a laggy honest player is never
//! kicked for one bad second.

use std::time::{Duration, Instant};
use primitive_shared::wrap::Row;

use primitive_shared::geometry::{EYE_HEIGHT, PLAYER_HEIGHT};
use primitive_shared::types::{
    is_collidable, is_known_block, is_placeable, BlockId, ChunkPos, BLOCK_AIR,
    CHUNK_SIZE_Y,
};

use crate::settings::AntiCheatSettings;
use crate::logic::world::World;

// Violation weights. A kick needs several of these (default threshold
// 12.0, decaying 0.5/s), so one lag spike is never fatal.
const W_SPEED: f32 = 1.0;
const W_TELEPORT: f32 = 3.0;
const W_FLIGHT: f32 = 2.0;
const W_HOVER: f32 = 1.5;
const W_FAKE_GROUND: f32 = 2.0;
const W_REACH: f32 = 2.0;
const W_BAD_BLOCK: f32 = 3.0;
const W_OUT_OF_RANGE_CHUNK: f32 = 0.25;
const W_RATE_LIMIT: f32 = 1.5;
const W_REPLAY: f32 = 0.5;

/// **The share of a swing's time the server insists on**
/// ([`AntiCheat::check_dig_time`]): seven tenths, so a client a little ahead
/// of the server's clock -- a frame's rounding, a tick's batching -- is never
/// the one refused, and one digging half again as fast as the tool is.
pub const DIG_SHARE: f32 = 0.7;

/// How long a player may have been digging before the server heard a
/// swing, in seconds: the work banked while idle, so a swing after a pause
/// is never short of time. Two, the edit bucket's own burst.
pub const DIG_BANK_SECONDS: f32 = 2.0;

/// How far past now the digging let through may run, in seconds: the
/// jitter of a round trip.
pub const DIG_LAG_SECONDS: f32 = 0.3;

/// **A rider's speed limit**, in blocks a second: a gallop and a third
/// again. The third is the client's prediction, which runs a round trip ahead
/// of the horse the server has and is corrected toward it in easings rather
/// than in steps -- a burst the budget's second and a half absorbs, not a
/// sustained speed. A saddle doing twenty blocks a second is not on a horse.
pub const MOUNTED_SPEED: f32 = primitive_shared::horse::GALLOP * 1.35;

/// **The fastest crawl in `downed`'s table**, as a share of a walk: what a
/// body on the ground is held to, against the walker's own limit. One share
/// for every cause rather than the cause's own, because the limit already
/// carries the walker's margin over a sprint and a crawl is a sprint times
/// this at most -- a slower crawl caught by the same budget is still a body
/// that cannot run. A test holds it to the table.
pub const FASTEST_CRAWL: f32 = 0.35;

/// **What a crouched body is held to**, as a share of the walker's limit:
/// the crouch's own share of a walk (`geometry::CROUCH_SPEED_SHARE`), a
/// third, which against the limit's 9 is three blocks a second -- twice
/// what a crouch goes (1.43), and well under a walk (4.3).
///
/// **Billed at all because the flag buys something.** A crouched body is
/// heard and seen at six tenths of a standing one (`PlayerSign::low`), and
/// the client says it is crouched (`ClientMessage::Crouch`): a modified
/// client that said so and walked would carry a deer's deafness at a
/// walker's pace. Held under the walk and not at the crouch itself, for
/// the crawl's reason -- the limit's margin is for what the sender's
/// clock does to a pace, and a crouch has a clock too.
pub const FASTEST_CROUCH: f32 = primitive_shared::geometry::CROUCH_SPEED_SHARE;

/// **What a body under more than it can carry is allowed to drift**, as a
/// share of a walker's limit: a tenth, a block and a bit a second, with the
/// budget's second and a half of burst. The client stands such a body still
/// (`load::speed_scale` is zero past `CARRY_CAPACITY_KG`); this is the
/// server holding it there against a client that would not. Not zero,
/// because a knock from a boar or a slide off an edge still moves a body
/// nobody is walking -- and those are a block, not a stroll.
pub const ROOTED_SHARE: f32 = 0.1;

/// The pace a walker going *away from where they face* is held to, in blocks
/// a second: the walk (`physics::DEFAULT_MOVE_SPEED`, 4.3) and a fifth again
/// for a lag spike, and well under the sprint (6.45).
///
/// **The sprint is forwards, and the server says so too**
/// (`physics::SPRINT_ARC_COS` on the client). The client already turns a
/// sprint held while backing off into a walk; a modified client need not,
/// and the walker's budget ([`AntiCheatSettings::max_horizontal_speed`], 9)
/// has room for a run in any direction -- backing away from a boar at a full
/// run, eyes on it, was the very thing the rule exists to take away. So a
/// move more than sixty degrees off the facing the same transform carries is
/// billed a second time, against this.
///
/// **A budget, not a per-sample angle test**, for the reasons a per-sample
/// test was rejected on the client side of this rule: a mouse flick turns
/// the facing between two samples while the body still carries the run
/// it was in, and a jump turned round in the air lands moving backwards at
/// a sprint. The second and a half this bucket holds absorbs both; a run
/// kept up backwards spends a block and a quarter of it a second, and is
/// corrected within about six. Water carrying the body (`water_carries`)
/// and a knock the server dealt (`credit_shove`) are not billed.
pub const BACKING_SPEED: f32 = 5.2;

/// How far off the facing a move still counts as ahead, as a cosine: sixty
/// degrees either side, the client's `physics::SPRINT_ARC_COS` (a test there
/// holds the two together).
pub const BACKING_ARC_COS: f32 = 0.5;

#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    /// Request is plausible; apply it.
    Allow,
    /// Request is refused. `correction` is where the server believes the
    /// player actually is -- when present, the client is rubber-banded
    /// back there.
    Reject {
        reason: String,
        correction: Option<(f64, f64, f64)>,
    },
    /// Enough accumulated violations; close the connection.
    Kick(String),
}

impl Verdict {
    pub fn is_allowed(&self) -> bool {
        matches!(self, Verdict::Allow)
    }
}

/// Token bucket used for both rate limiting and the movement distance
/// budget.
#[derive(Debug)]
struct TokenBucket {
    tokens: f32,
    capacity: f32,
    refill_per_sec: f32,
    last_refill: Instant,
}

impl TokenBucket {
    fn new(refill_per_sec: f32, burst_seconds: f32, now: Instant) -> Self {
        let capacity = (refill_per_sec * burst_seconds).max(1.0);
        Self {
            tokens: capacity,
            capacity,
            refill_per_sec,
            last_refill: now,
        }
    }

    fn refill(&mut self, now: Instant) {
        let dt = now.saturating_duration_since(self.last_refill).as_secs_f32();
        if dt > 0.0 {
            // **Never down to the cap**: a credit (`credit`) may stand over
            // it until it is spent, and a refill that clamped would take it
            // back the next transform.
            if self.tokens < self.capacity {
                self.tokens = (self.tokens + dt * self.refill_per_sec).min(self.capacity);
            }
            self.last_refill = now;
        }
    }

    /// Distance the server itself caused, added over the cap.
    fn credit(&mut self, amount: f32) {
        if amount.is_finite() && amount > 0.0 {
            self.tokens += amount;
        }
    }

    fn take(&mut self, amount: f32, now: Instant) -> bool {
        self.refill(now);
        if self.tokens >= amount {
            self.tokens -= amount;
            true
        } else {
            false
        }
    }
}

pub struct AntiCheat {
    cfg: AntiCheatSettings,
    view_distance_chunks: i32,
    /// How the world closes east to west (`primitive_shared::wrap`): what a
    /// reach and a chunk's distance are measured the short way round with.
    /// A plane unless `with_wrap` says otherwise.
    wrap: primitive_shared::wrap::Wrap,

    last_pos: Option<(f64, f64, f64)>,
    last_update: Instant,
    last_sequence: Option<u32>,

    /// Distance budget in blocks (see module docs).
    move_budget: TokenBucket,
    /// ...and a crawling body's, at [`FASTEST_CRAWL`] of it. See
    /// `set_crawling`.
    crawl_budget: TokenBucket,
    crawling: bool,
    /// ...and a crouched body's, at [`FASTEST_CROUCH`] of it. See
    /// `set_crouching`.
    crouch_budget: TokenBucket,
    crouching: bool,
    /// See [`AntiCheat::set_rooted`].
    rooted_budget: TokenBucket,
    rooted: bool,
    /// The way the body faces, the yaw of the transform being judged
    /// (`set_facing`); `None` until a client has said.
    facing: Option<f32>,
    /// See [`BACKING_SPEED`].
    backing_budget: TokenBucket,
    /// Height gained since the last time the player was on the ground or
    /// descended.
    ascent_run: f32,
    airborne_since: Option<Instant>,

    /// This player has been *granted* flight, so the checks that measure
    /// motion against what a body on the ground can do do not apply.
    ///
    /// **Not the same thing as turning the anti-cheat off, and the
    /// difference is the whole point.** Sanity, the rate limits, the
    /// replay check, reach on block edits and the block table are all
    /// still enforced -- a flying player who starts editing cells six
    /// hundred metres away is caught by exactly the code that would
    /// catch a walking one. What is suspended is the ascent run, the
    /// hover timer and the two speed limits, because those measure
    /// motion against a set of rules this player has been told not to
    /// follow.
    ///
    /// Set only by the server, from `set_flight`. Nothing a client
    /// sends can reach it.
    flying: bool,

    /// **On a horse**: the transforms are a rider's saddle, not a pair of
    /// feet, and are judged as such -- see `set_mounted`. Set only by the
    /// server (`horses::seat`, `horses::dismount`).
    mounted: bool,
    /// The distance budget a rider's saddle is held to, the horse's own
    /// gallop and the slack a prediction a round trip ahead needs. Its own
    /// bucket so a gallop does not spend the walker's, and the walker's
    /// full budget is waiting when they get down.
    mount_budget: TokenBucket,

    /// **Where a teleport put this player, until a transform says they are
    /// there** (`teleported_to`). See [`TELEPORT_FENCE`].
    fence: Option<(f64, f64, f64)>,

    msg_bucket: TokenBucket,
    edit_bucket: TokenBucket,
    chunk_bucket: TokenBucket,
    transform_bucket: TokenBucket,
    chat_bucket: TokenBucket,
    /// When the digging this player has been let do so far could have
    /// been finished at the earliest; `None` before the first swing. See
    /// [`AntiCheat::check_dig_time`].
    dug_until: Option<Instant>,
    /// Whether the server saw ground under the last transform it judged:
    /// `None` when it could not tell or did not look. Taken by the fall
    /// tracker (`take_ground_seen`).
    ground_seen: Option<bool>,

    score: f32,
    last_decay: Instant,
    pub total_violations: u32,
    pub last_reason: Option<String>,
}

/// Is there anything solid under the player's *feet*, as opposed to
/// under the single point at the middle of them?
///
/// `None` when the chunk is not cached: the caller gives the player the
/// benefit of the doubt rather than generating terrain to prove a point.
///
/// **The footprint rather than the centre, and that is a 1.5 fix.** The
/// probe used to be one sample under the middle of the player, which was
/// exactly right while every solid block in the world filled its cell:
/// there was nothing short enough to stand on the edge of. Half-height
/// blocks -- a campfire, a dropped pack -- changed that, and they broke
/// it in the most visible way possible.
///
/// Stepping onto one, the client raises the player before it moves them
/// horizontally into the block's own column. For a frame or two they are
/// therefore *above* the ground they are leaving, rising, and honestly
/// reporting that they are standing on something -- which is the exact
/// signature of the flight cheat this check exists to catch. Every
/// player who tried to stand on a campfire was kicked.
///
/// Four corners of the collider, so what counts as ground is what the
/// collider actually rests on.
///
/// `half` is the half-width of what is standing: a player's, or a horse's
/// under a rider (`AntiCheat::set_mounted`). **The horse's, and it was a
/// kick.** A horse walks up a step as soon as its front hooves are over it,
/// with its middle -- where the rider sits -- still over the lower ground; a
/// rider's four corners there were over air, rising, and claiming ground,
/// and the first scenario that rode at a step was put off its horse for it.
/// [`ground_under`] at a position: whether a body `half` wide standing at
/// `pos` has ground under it, as the flight check reads it.
pub fn ground_seen_at(world: &crate::logic::world::World, pos: (f64, f64, f64), half: f32) -> Option<bool> {
    ground_under(world, pos.0, pos.1, pos.2, half)
}

/// Whether a body is stopped by anything in this cell, as the collision
/// both sides share gathers it (`geometry::for_each_block_box`): for what
/// the cell's own id does not say -- see `ground_under`.
fn stands_in_its_cell(world: &crate::logic::world::World, block: primitive_shared::types::BlockId, cell: (i32, i32, i32)) -> bool {
    let mut any = false;
    primitive_shared::geometry::for_each_block_box(
        block,
        cell.0,
        cell.1,
        cell.2,
        |dx, dy, dz| world.cached_block(cell.0 + dx, cell.1 + dy, cell.2 + dz).unwrap_or(primitive_shared::types::BLOCK_AIR),
        |_, _| any = true,
    );
    any
}
fn ground_under(world: &crate::logic::world::World, x: f64, y: f64, z: f64, half: f32) -> Option<bool> {
    let foot = (y - 0.1).floor() as i32;
    let mut known = false;
    for (dx, dz) in [(-half, -half), (half, -half), (-half, half), (half, half)] {
        let cell = ((x + f64::from(dx)).floor() as i32, foot, (z + f64::from(dz)).floor() as i32);
        match world.cached_block(cell.0, cell.1, cell.2) {
            // Anything solid under any corner is ground. A player with
            // one foot on a ledge is standing on it.
            //
            // **...and any piece of a tree.** A twig's row is not
            // collidable (that line is about the cell, `types::is_collidable`)
            // and its wood is stood on since branches were given their
            // shape (`branch`): a player on a sapling's limb, told there was
            // air under them, would be a hover cheat for standing still.
            // ...and the point of a stalagmite, which is stood on for the
            // same reason (`dripstone::body`). Not a stalactite: its box is at
            // the top of its cell, and a player whose feet are level with one
            // is beside it in the air.
            Some(block)
                if is_collidable(block)
                    || primitive_shared::types::is_branch(block)
                    || primitive_shared::types::block_kind(block) == primitive_shared::types::BLOCK_STALAGMITE =>
            {
                return Some(true)
            }
            // **...and whatever a body is stopped by in that cell without
            // its id saying so**: the snow a tuft, a stool or a fence stands
            // in, which is read off the snow round it (`drift::drift_in`),
            // and the snow in a lip's hollow (`drift::fill_from`). "При
            // попытке зайти на слой снега всё дёргается и меня кикает": the
            // client walks on that snow and so does this server's own
            // collision (`geometry::for_each_block_box`), but this probe
            // asked the id alone, saw a tuft of grass, and called every step
            // up onto a snowed meadow a flight -- a rubber band a step,
            // eleven in half a minute where seven cells in ten hold a plant.
            // Asked of the same boxes the body is, so the two cannot
            // disagree about what is stood on.
            Some(block) if stands_in_its_cell(world, block, cell) => return Some(true),
            Some(_) => known = true,
            None => {}
        }
    }
    // **...and a body's legs, out over the next cell.** A body lies along its
    // cell and out of it (`corpse`), and is stood on where it lies: a player
    // on its head or its feet has air in the cell under them, and was a hover
    // cheat for standing on a corpse.
    if known {
        let look = |x: i32, y: i32, z: i32| world.cached_block(x, y, z);
        let drop = |x: i32, y: i32, z: i32, body: primitive_shared::types::BlockId| {
            primitive_shared::geometry::standing_rest(body, |dx, dy, dz| {
                world.cached_block(x + dx, y + dy, z + dz).unwrap_or(primitive_shared::types::BLOCK_AIR)
            })
        };
        // ...and a carcass, out over the next cell the same way (`carcass`)
        // -- asked of the whole footprint and not its corners, because a
        // carcass is narrower than a player: a beaver lying along a row is a
        // strip half a block wide that a player stands astride with all four
        // corners over the grass either side of it.
        let foot_box = ((x - f64::from(half), z - f64::from(half)), (x + f64::from(half), z + f64::from(half)));
        for level in [foot, foot + 1] {
            if primitive_shared::carcass::carcass_under(foot_box, level, look).is_some_and(|top| f64::from(top) > y - 0.15) {
                return Some(true);
            }
        }
        for (dx, dz) in [(-half, -half), (half, -half), (-half, half), (half, half)] {
            let corner = (x + f64::from(dx), z + f64::from(dz));
            for level in [foot, foot + 1] {
                if primitive_shared::corpse::body_under(corner, level, look, drop).is_some_and(|top| f64::from(top) > y - 0.15) {
                    return Some(true);
                }
            }
        }
    }
    known.then_some(false)
}

/// How fast the water at the body is carrying it, in blocks a second: the
/// generator's river (`WorldGen::river_current`) and whatever the flow
/// simulation is moving through the cell (`fluid::running`), read at the
/// feet and the cell over them as the client's collider reads them.
///
/// Nought out of water, and nought where the chunk is not cached -- the
/// allowance is a thing the server has to be able to see, never a benefit
/// of the doubt.
fn water_carries(world: &World, x: f64, y: f64, z: f64) -> f32 {
    let (cx, feet, cz) = (x.floor() as i32, y.floor() as i32, z.floor() as i32);
    let wet = |cy: i32| world.cached_block(cx, cy, cz).is_some_and(primitive_shared::types::is_liquid);
    if !wet(feet) && !wet(feet + 1) {
        return 0.0;
    }
    let river = world.generator().river_current(x as f32, y as f32, z as f32);
    let running = [feet, feet + 1]
        .into_iter()
        .map(|cy| primitive_shared::fluid::running(cx, cy, cz, &|x, y, z| world.cached_block(x, y, z)))
        .find(|push| *push != (0.0, 0.0))
        .map_or((0.0, 0.0), primitive_shared::fluid::running_velocity);
    let speed = river.0.hypot(river.1) + running.0.hypot(running.1);
    if speed.is_finite() { speed } else { 0.0 }
}

impl AntiCheat {
    pub fn new(cfg: AntiCheatSettings, view_distance_chunks: i32, spawn: (f64, f64, f64)) -> Self {
        let now = Instant::now();
        Self {
            flying: false,
            mounted: false,
            mount_budget: TokenBucket::new(MOUNTED_SPEED, 1.5, now),
            move_budget: TokenBucket::new(cfg.max_horizontal_speed, 1.5, now),
            crawl_budget: TokenBucket::new(cfg.max_horizontal_speed * FASTEST_CRAWL, 1.5, now),
            crawling: false,
            crouch_budget: TokenBucket::new(cfg.max_horizontal_speed * FASTEST_CROUCH, 1.5, now),
            crouching: false,
            rooted_budget: TokenBucket::new(cfg.max_horizontal_speed * ROOTED_SHARE, 1.5, now),
            rooted: false,
            facing: None,
            backing_budget: TokenBucket::new(BACKING_SPEED, 1.5, now),
            msg_bucket: TokenBucket::new(cfg.max_messages_per_sec, 2.0, now),
            edit_bucket: TokenBucket::new(cfg.max_block_edits_per_sec, 2.0, now),
            chunk_bucket: TokenBucket::new(cfg.max_chunk_requests_per_sec, 3.0, now),
            transform_bucket: TokenBucket::new(cfg.max_transform_updates_per_sec, 2.0, now),
            chat_bucket: TokenBucket::new(cfg.max_chat_per_sec, 3.0, now),
            dug_until: None,
            ground_seen: None,
            cfg,
            view_distance_chunks,
            wrap: primitive_shared::wrap::Wrap::PLANE,
            last_pos: Some(spawn),
            fence: None,
            last_update: now,
            last_sequence: None,
            ascent_run: 0.0,
            airborne_since: None,
            score: 0.0,
            last_decay: now,
            total_violations: 0,
            last_reason: None,
        }
    }

    /// The same judge for a world that closes round a lap: a block a stride
    /// east over the date line is a stride away, not a lap.
    pub fn with_wrap(mut self, wrap: primitive_shared::wrap::Wrap) -> Self {
        self.wrap = wrap;
        self
    }

    /// How the world closes east to west, as this judge was told.
    pub fn wrap(&self) -> primitive_shared::wrap::Wrap {
        self.wrap
    }

    /// **The thresholds this player is judged by, to change.** For a Rust
    /// mod's `judge_move` (`rustmod`): a mod that lets a body jump higher
    /// raises the climb it may make in the air for the call it wraps, and
    /// puts it back after. Each player has their own copy, so a mod may
    /// also change one player's for good.
    pub fn settings_mut(&mut self) -> &mut AntiCheatSettings {
        &mut self.cfg
    }

    pub fn score(&self) -> f32 {
        self.score
    }

    pub fn known_position(&self) -> Option<(f64, f64, f64)> {
        self.last_pos
    }

    fn decay(&mut self, now: Instant) {
        let dt = now.saturating_duration_since(self.last_decay).as_secs_f32();
        if dt > 0.0 {
            self.score = (self.score - dt * self.cfg.violation_decay_per_sec).max(0.0);
            self.last_decay = now;
        }
    }

    /// Records a violation and decides whether it's still survivable.
    fn flag(&mut self, weight: f32, reason: impl Into<String>) -> Verdict {
        let reason = reason.into();
        self.score += weight;
        self.total_violations += 1;
        self.last_reason = Some(reason.clone());
        if self.score >= self.cfg.violation_kick_threshold {
            Verdict::Kick(format!("{reason} (score {:.1})", self.score))
        } else {
            Verdict::Reject {
                reason,
                correction: self.last_pos,
            }
        }
    }

    /// Global per-connection message rate limit, checked before anything
    /// else looks at the message.
    pub fn check_message(&mut self) -> Verdict {
        if !self.cfg.enabled {
            return Verdict::Allow;
        }
        let now = Instant::now();
        self.decay(now);
        if !self.msg_bucket.take(1.0, now) {
            return self.flag(W_RATE_LIMIT, "message rate limit exceeded");
        }
        Verdict::Allow
    }

    pub fn check_transform(
        &mut self,
        x: f64,
        y: f64,
        z: f64,
        on_ground: bool,
        sequence: u32,
        world: &World,
    ) -> Verdict {
        if !self.cfg.enabled {
            self.last_pos = Some((x, y, z));
            return Verdict::Allow;
        }

        let now = Instant::now();
        self.decay(now);

        // --- sanity: never negotiable ---
        if !x.is_finite() || !y.is_finite() || !z.is_finite() {
            return Verdict::Kick("non-finite position".to_string());
        }
        // **On a planet the border is the planet's**: x is kept in one lap
        // (`primitive_shared::wrap`) and z runs from pole to pole, which on
        // the Earth's lap is ten million blocks from the equator -- five
        // times the plane's border, which kicked a player for walking to
        // Africa. A lap either way is still a border a forged packet cannot
        // pass, and no honest client comes near it.
        let wrap = world.wrap();
        let border = match wrap.circumference() {
            Some(lap) => f64::from(self.cfg.world_border).max(f64::from(lap)),
            None => f64::from(self.cfg.world_border),
        };
        if x.abs() > border || z.abs() > border || y < -256.0 || y > (CHUNK_SIZE_Y as f64 + 256.0) {
            return Verdict::Kick(format!("position outside world bounds ({x:.0},{y:.0},{z:.0})"));
        }
        // **A globe ends at its poles** (`Wrap::poles`): past the end of the
        // polar tube there is no row of the planet, only the least ring
        // repeated for as long as the lap border above lets z run -- a
        // quarter of the equator's lap of ice that is nowhere on the ball.
        // A wall, not a kick: the walk there is honest, and the player is
        // put back where they stood, with nothing on the score -- as a move
        // from before a teleport is (`fence`). Flying does not pass it.
        if let Some((north, south)) = wrap.poles() {
            if z < north || z > south {
                return Verdict::Reject { reason: "past the pole".to_string(), correction: self.last_pos };
            }
        }

        if !self.transform_bucket.take(1.0, now) {
            return self.flag(W_RATE_LIMIT, "movement update rate limit exceeded");
        }

        // Out-of-order or replayed updates: cheap to detect, and they
        // would otherwise corrupt the speed budget below.
        if let Some(previous) = self.last_sequence {
            if sequence <= previous && previous.wrapping_sub(sequence) < u32::MAX / 2 {
                return self.flag(W_REPLAY, "out-of-order movement update");
            }
        }
        self.last_sequence = Some(sequence);

        // **A transform from before the teleport is not a move.** See
        // `TELEPORT_FENCE`: answered with the place the teleport named, as
        // a correction, and nothing added to the score -- the client was
        // honest, only late.
        if let Some(fence) = self.fence {
            if (wrap.kept_east_of(fence.0, Row::of(fence.2), x, Row::of(z)) as f32).hypot((z - fence.2) as f32) > TELEPORT_FENCE {
                return Verdict::Reject {
                    reason: "sent from before the teleport".to_string(),
                    correction: Some(fence),
                };
            }
            self.fence = None;
        }

        let dt = now
            .saturating_duration_since(self.last_update)
            .as_secs_f32()
            .clamp(0.0, 1.0);
        self.last_update = now;

        // Granted flight: everything from here down measures movement
        // against what a body on the ground can do, and this player has
        // been told they are not one. See the `flying` field for what is
        // *still* checked.
        if self.flying {
            self.move_budget.refill(now);
            self.ascent_run = 0.0;
            self.airborne_since = None;
            self.last_pos = Some((x, y, z));
            return Verdict::Allow;
        }

        let Some((px, py, pz)) = self.last_pos else {
            self.last_pos = Some((x, y, z));
            return Verdict::Allow;
        };

        // The move in `f64` and only then narrowed: two positions a million
        // blocks out differ by a stride, and each alone has sixteenths
        // between its neighbours in `f32`.
        //
        // **East the short way round on a planet**: a step over the date line
        // is from the east end of the range to the west end, a lap in the
        // numbers and a stride on the ground. Measured the long way it was
        // a teleport of forty million blocks and a kick at the seam.
        let dx = wrap.kept_east_of(px, Row::of(pz), x, Row::of(z)) as f32;
        let dy = (y - py) as f32;
        let dz = (z - pz) as f32;
        let horizontal = (dx * dx + dz * dz).sqrt();

        // --- teleport ---
        let total = (dx * dx + dy * dy + dz * dz).sqrt();
        if total > self.cfg.max_teleport_distance {
            return self.flag(W_TELEPORT, format!("teleport of {total:.1} blocks"));
        }

        // --- vertical speed ---
        if dt > 0.0 && dy.abs() / dt.max(0.05) > self.cfg.max_vertical_speed {
            return self.flag(
                W_SPEED,
                format!("vertical speed {:.1} b/s", dy.abs() / dt.max(0.05)),
            );
        }

        // --- horizontal speed, as a refillable budget ---
        //
        // A rider's against the horse's (`set_mounted`), a walker's against
        // their own.
        let (budget, limit) = if self.mounted {
            (&mut self.mount_budget, MOUNTED_SPEED.max(self.cfg.max_horizontal_speed))
        } else if self.rooted {
            (&mut self.rooted_budget, self.cfg.max_horizontal_speed * ROOTED_SHARE)
        } else if self.crawling {
            (&mut self.crawl_budget, self.cfg.max_horizontal_speed * FASTEST_CRAWL)
        } else if self.crouching {
            (&mut self.crouch_budget, self.cfg.max_horizontal_speed * FASTEST_CROUCH)
        } else {
            (&mut self.move_budget, self.cfg.max_horizontal_speed)
        };
        // **What the water moved is not what the arms did.** A crawl's budget
        // is a third of a walker's, and a river's rapid (up to 2.6 blocks a
        // second, more where two orders meet) with a cut pond running into it
        // (`fluid::RUNNING_SPEED_MAX`) carries a downed body faster than
        // that on its own -- and every transform past the budget put the
        // body back upstream, a correction a tick for as long as it lay in
        // the current. A walker never met this, with four times the room.
        // So a crawler is billed for the move less the drift the server
        // itself reads at the body: the client adds exactly that to its
        // velocity (`physics::Player::current`, `running_water`), and a
        // modified client gains nothing it could not get by lying in the
        // river honestly.
        // A crouch wading a ford is carried the same way, and with its third
        // of a walk's room it would meet the same correction a tick.
        let carried = if self.crawling || self.rooted || self.crouching { water_carries(world, x, y, z) * dt } else { 0.0 };
        budget.refill(now);
        if !budget.take((horizontal - carried).max(0.0), now) {
            return self.flag(W_SPEED, format!("sustained speed above {limit:.1} b/s"));
        }
        // --- the sprint is forwards (`BACKING_SPEED`) ---
        //
        // A walker's only: a rider's horse turns under them, and a crawl and
        // a rooted body are held far under a walk already.
        if !self.mounted && !self.crawling && !self.rooted {
            self.backing_budget.refill(now);
            if let Some(yaw) = self.facing {
                let ahead = dx * yaw.cos() + dz * yaw.sin();
                if horizontal > 1e-3 && ahead <= BACKING_ARC_COS * horizontal {
                    let drift = water_carries(world, x, y, z) * dt;
                    if !self.backing_budget.take((horizontal - drift).max(0.0), now) {
                        return self.flag(W_SPEED, format!("backing off above {BACKING_SPEED:.1} b/s"));
                    }
                }
            }
        }
        // Where the ground and the water are looked for: the hooves, for a
        // rider (`set_mounted`). **A name of its own and not `y` shadowed**:
        // it was shadowed, and the position kept for the next transform's
        // climb was then the hooves while the next transform named the
        // saddle -- every transform a rider sent in the air "climbed" the
        // horse's back again, and a jump was a flight by its fourth sample.
        let probe_y = if self.mounted { y - f64::from(primitive_shared::horse::RIDER_LIFT) } else { y };

        // --- water ---
        // Swimming upward is a sustained climb with no ground contact,
        // which is precisely the flight signature below. Without this
        // check, adding swimming to the game would start kicking anyone
        // who got into a lake. The world is authoritative here: we ask
        // whether there is actually water where the player claims to be,
        // so a cheat can't just assert "I'm swimming" in mid-air.
        //
        // How deep the water is, not merely whether the cell holds
        // some: a cell can hold an eighth now, and an eighth-deep film
        // is not something anybody swims in. Asking `is_liquid` would
        // hand the flight exemption to a player standing on the last
        // wet patch of a drained puddle, which is a place a cheat can
        // arrange to be.
        //
        // The cell above comes along for the same reason the drowning
        // check takes it: a full cell of water stops `SURFACE_DROP`
        // short of its ceiling, so the top twelfth of a *submerged* cell
        // would otherwise read as air. Here that meant a swimmer whose
        // sample points all happened to land in those bands losing the
        // buoyancy exemption for a tick and being read as flying, which
        // is the one thing this exemption exists to prevent.
        let in_water = [0.0f32, PLAYER_HEIGHT * 0.5, PLAYER_HEIGHT * 0.9]
            .iter()
            .any(|offset| {
                let height = probe_y + f64::from(*offset);
                let (cx, cy, cz) = (x.floor() as i32, height.floor() as i32, z.floor() as i32);
                // Through the water a cell holds (`World::wet_block`), as the
                // client's own swimming reads it: a body wading in a flooded
                // campfire's ring is in the water, on both sides of the wire.
                world.wet_block(cx, cy, cz).is_some_and(|id| {
                    let above = world
                        .wet_block(cx, cy + 1, cz)
                        .unwrap_or(primitive_shared::types::BLOCK_AIR);
                    primitive_shared::fluid::covers_with_above(
                        id,
                        above,
                        (height - height.floor()) as f32,
                    )
                })
            });

        // --- flight / hover ---
        // `below` is None when we simply don't have that chunk cached; in
        // that case we give the player the benefit of the doubt rather
        // than generating terrain to prove a point.
        let half = if self.mounted {
            primitive_shared::horse::HALF_WIDTH
        } else {
            primitive_shared::geometry::PLAYER_HALF_WIDTH
        };
        let below = ground_under(world, x, probe_y, z, half);
        self.ground_seen = below;

        if in_water {
            // Buoyancy legitimately holds a player up and lets them
            // climb, so the flight and hover runs simply don't apply.
            // Speed limits above still do -- water is not a licence to
            // move at 100 blocks a second.
            self.ascent_run = 0.0;
            self.airborne_since = None;
        } else if on_ground {
            // Claiming to stand on something *while climbing*, with air
            // demonstrably underneath, is the signature of a flight cheat
            // that lies about `on_ground` to dodge the ascent check below.
            if self.cfg.verify_ground && dy > 0.05 && below == Some(false) {
                return self.flag(W_FAKE_GROUND, "claimed ground contact while ascending over air");
            }
            // **Ground claimed over air is not ground for the climb** (the
            // audit's B1). The flag above wants a rise of a twentieth a
            // sample; a client that rose 0.049 a sample at forty a second
            // said "standing" under it and climbed two blocks a second for
            // as long as it liked, the run zeroed by every claim. Now the
            // run is reset by ground the server can see, and over air it is
            // carried net -- up and down together -- so a body bobbing on a
            // raft's deck or stood on another player's head, which claims
            // ground over air honestly, nets nothing, and a climb does.
            if self.cfg.verify_ground && below == Some(false) {
                self.ascent_run = (self.ascent_run + dy).max(0.0);
                if self.ascent_run > self.cfg.max_airborne_ascent {
                    self.ascent_run = 0.0;
                    return self.flag(W_FLIGHT, "climbed over air while claiming to stand");
                }
            } else {
                self.ascent_run = 0.0;
            }
            self.airborne_since = None;
        } else {
            if dy < -0.05 {
                // **A drop takes back what it drops, and no more** (the
                // audit's B1 again): the run was zeroed by any sample that
                // fell a twentieth, so 3.9 blocks up, 0.06 down and 3.9 up
                // again was a flight the four-block rule never saw. A hop
                // still comes down as far as it went up and nets nought.
                //
                // **...unless it is coming down onto ground the server can
                // see.** A player building a pillar under their own jump
                // goes up a block and a quarter and down a quarter onto the
                // block they laid, and the frame they land on is seldom one
                // that is sent: netted, every hop left a block on the run
                // and the fourth was a "flight"
                // (`a_player_laying_blocks_under_their_own_jump_rises_no_higher_than_the_jump`).
                // Ground a block and a half under the feet is a landing on
                // the way; a body climbing in the open has none under it.
                let landing = (0..=3).any(|step| ground_under(world, x, probe_y - 0.5 * f64::from(step), z, half) == Some(true));
                self.ascent_run = if landing { 0.0 } else { (self.ascent_run + dy).max(0.0) };
                // ...and the hover clock with it. **A player holding jump
                // touches the ground for one frame a hop**, and the client
                // sends a transform every few frames, so the landing is
                // seldom the frame that is sent: the clock ran on from the
                // first hop, and a few seconds into a run of hops any
                // sample taken at the top of one -- where a jump stops
                // rising and has not begun to fall -- read as "hovering in
                // mid-air" and put the player back. A body that has just
                // dropped is not hovering, whatever it claimed about ground.
                self.airborne_since = None;
            } else {
                self.ascent_run += dy.max(0.0);
            }
            if self.ascent_run > self.cfg.max_airborne_ascent {
                self.ascent_run = 0.0;
                return self.flag(
                    W_FLIGHT,
                    format!("climbed {:.1} blocks without ground contact", self.cfg.max_airborne_ascent),
                );
            }

            let airborne_since = *self.airborne_since.get_or_insert(now);
            // Hovering: airborne, not losing height, still moving around,
            // and we can see there's nothing underneath. The horizontal
            // requirement is what keeps a player standing on another
            // player's hitbox (legal in this game) from being flagged.
            if now.saturating_duration_since(airborne_since)
                > Duration::from_secs_f32(self.cfg.max_hover_seconds)
                && dy.abs() < 0.02
                && horizontal > 0.05
                && below == Some(false)
            {
                self.airborne_since = Some(now);
                return self.flag(W_HOVER, "hovering in mid-air");
            }
        }

        self.last_pos = Some((x, y, z));
        Verdict::Allow
    }

    /// **A swing at `was` with `tool` takes the time the game says it does**
    /// (`dig::swing_seconds_made`), or near it: the slice it takes off, or the
    /// block it breaks, is refused when it comes sooner than the digging
    /// before it could have been done.
    ///
    /// The audit's B2: the server timed nothing, and a break arrived as a
    /// `SetBlock` of air whenever the client sent one -- a modified client
    /// quarried as fast as the edit rate let it, sixty blocks a second of
    /// iron. The time is the client's own sum, read on the server's copy of
    /// the cell and the hand.
    ///
    /// **A clock and not a per-swing stopwatch.** The digging so far is
    /// owed until `dug_until`; each swing adds [`DIG_SHARE`] of its time, from
    /// that point or from as long before now as the player could have been
    /// working unseen -- [`DIG_BANK_SECONDS`], or the swing's own length --
    /// and is let through while it would be finished within
    /// [`DIG_LAG_SECONDS`] of now. Two swings that arrive together after a
    /// lag spike pass, because the time before them was banked; a stream of
    /// them faster than the tool runs out of bank in two seconds and is
    /// refused swing by swing, and nothing it was refused is charged.
    ///
    /// Rejected: **a per-cell start, timed from `Digging`.** The figure's
    /// flag names no cell -- it is a gesture for other people's screens --
    /// and a cell named for this would be one more thing a client could lie
    /// about. The clock needs nothing the client says but the swing itself.
    pub fn check_dig_time(&mut self, seconds: f32) -> Verdict {
        if !self.cfg.enabled || !seconds.is_finite() || seconds <= 0.0 {
            return Verdict::Allow;
        }
        let now = Instant::now();
        let cost = Duration::from_secs_f32(seconds * DIG_SHARE);
        let bank = Duration::from_secs_f32(DIG_BANK_SECONDS.max(seconds * DIG_SHARE));
        // **A player who has just come in has the whole bank**, not none
        // of it: started at the join, the first break of anything slower
        // than half a second was refused to anybody who swung in their
        // first second -- which the race tests, on a fresh player every
        // race, do every time.
        let banked = now.checked_sub(bank).unwrap_or(now);
        let start = self.dug_until.map_or(banked, |until| until.max(banked));
        let finish = start + cost;
        if finish > now + Duration::from_secs_f32(DIG_LAG_SECONDS) {
            return self.flag(W_RATE_LIMIT, format!("dug faster than the tool can ({seconds:.2} s a swing)"));
        }
        self.dug_until = Some(finish);
        Verdict::Allow
    }

    pub fn check_block_edit(&mut self, gx: i32, gy: i32, gz: i32, block: BlockId) -> Verdict {
        if !self.cfg.enabled {
            return Verdict::Allow;
        }
        let now = Instant::now();
        self.decay(now);

        if !self.edit_bucket.take(1.0, now) {
            return self.flag(W_RATE_LIMIT, "block edit rate limit exceeded");
        }

        if gy < 0 || gy as usize >= CHUNK_SIZE_Y {
            return self.flag(W_BAD_BLOCK, format!("block edit outside world height (y={gy})"));
        }

        // Air means "break"; anything else must be a block the game
        // actually offers. This is where a client asking to place an
        // invented block id, or water, gets refused.
        //
        // `is_known_block` as well as `is_placeable`, because the two
        // ask different things now that an id carries an orientation.
        // Placeable is about the *kind* -- a log may be placed -- and
        // the client picks the direction bits itself, so those have to
        // be checked separately: an axis of 3 means nothing, and a
        // rotated cobblestone would be a second id for a block that has
        // only one.
        // **A slice off a block is neither a break nor a placement**, and
        // `is_placeable` is the wrong question to ask about one: it says
        // whether a player may *put this down*, and nobody puts down three
        // quarters of a granite block -- an ore that cannot be placed at
        // all would have made every swing at a vein an anti-cheat flag.
        // What still has to hold is that the id is a real one, which is
        // where an invented face or a bite on something nobody quarries is
        // refused (`is_known_block`); the reach and the rate above are
        // asked of a dig exactly as of any other edit, which is the whole
        // reason a dig comes through here at all.
        if primitive_shared::dig::is_dug(block) {
            if !is_known_block(block) {
                return self.flag(W_BAD_BLOCK, format!("block id {block} is not a dig"));
            }
        } else if block != BLOCK_AIR && (!is_placeable(block) || !is_known_block(block)) {
            return self.flag(W_BAD_BLOCK, format!("block id {block} is not placeable"));
        }
        // **A wet id is a real placement now** (`wet`, "Put down wet"): a wet
        // log goes into the wall wet. What stops a client inventing the water
        // is not here but where the thing is spent (`net::connection`): the
        // slot has to hold it wet, so a dry log cannot be put down wet nor a
        // wet one dry. It used to be refused here, when the rule was that the
        // world held nothing wet.

        // ...and one variant bit that is legal on a block the *server*
        // writes and never on one a client asks for. A rack carries
        // "there is a skin on me" in the spare bit of the same field its
        // facing lives in (`types::RACK_LOADED`), and what is actually
        // on a rack is server state keyed by position -- so a placement
        // claiming a hide would draw one the player never had.
        if primitive_shared::types::rack_is_loaded(block) {
            // The condition above is true exactly when the client's
            // placement *claims a hide*, so the reason has to say that --
            // this string reaches the player verbatim (`edit refused:
            // {reason}` in `net::connection`) and used to claim the
            // opposite of what was refused, which told whoever read it
            // the wrong story about their own rejected edit.
            return self.flag(W_BAD_BLOCK, "a rack is placed already loaded".to_string());
        }
        // ...and the same bit on a bed means "the head half", which the
        // server writes behind the foot a client asks for. A client that
        // placed a head itself would be placing half a bed, or a second
        // one on top of the half the server is about to write.
        if primitive_shared::types::is_bed_head(block) {
            return self.flag(W_BAD_BLOCK, "a bed is placed by its foot".to_string());
        }
        // ...and a lean-to by its mouth, the one cell of fifteen with no part
        // bits (`lean_to::PARTS`): the server writes the other fourteen, and
        // a client that put down a wall would be building a hut round a
        // cell it chose.
        if primitive_shared::lean_to::is_lean_to(block) && primitive_shared::lean_to::part_of(block) != 0 {
            return self.flag(W_BAD_BLOCK, "a lean-to is placed by its mouth".to_string());
        }

        self.check_reach(gx, gy, gz)
    }

    /// **A stage of a wall laid in place** (`build::lay`): the rate, the
    /// height and the reach every edit is asked, and not the id.
    ///
    /// The id is the server's own answer to "what does this cell become when
    /// this is laid on it", worked out from the cell and the pack, so there is
    /// nothing a client claimed to check -- and the one question
    /// `check_block_edit` would ask of it is the wrong one: the fourth course
    /// of a mortared wall is `BLOCK_BRICKS`, which nobody may *place*, and
    /// asked as a placement it would flag every bricklayer at every fourth
    /// brick.
    pub fn check_build(&mut self, gx: i32, gy: i32, gz: i32) -> Verdict {
        if !self.cfg.enabled {
            return Verdict::Allow;
        }
        let now = Instant::now();
        self.decay(now);
        if !self.edit_bucket.take(1.0, now) {
            return self.flag(W_RATE_LIMIT, "block edit rate limit exceeded");
        }
        if gy < 0 || gy as usize >= CHUNK_SIZE_Y {
            return self.flag(W_BAD_BLOCK, format!("block edit outside world height (y={gy})"));
        }
        self.check_reach(gx, gy, gz)
    }

    fn check_reach(&mut self, gx: i32, gy: i32, gz: i32) -> Verdict {
        if let Some((px, py, pz)) = self.last_pos {
            let ex = px;
            let ey = py + f64::from(EYE_HEIGHT);
            let ez = pz;
            let dx = self.wrap.kept_east_of(ex, Row::of(ez), f64::from(gx) + 0.5, Row::of_block(gz)) as f32;
            let dy = (f64::from(gy) + 0.5 - ey) as f32;
            let dz = (f64::from(gz) + 0.5 - ez) as f32;
            let distance = (dx * dx + dy * dy + dz * dz).sqrt();
            if distance > self.cfg.max_reach {
                return self.flag(W_REACH, format!("reach of {distance:.1} blocks"));
            }
        }

        Verdict::Allow
    }

    pub fn check_chunk_request(&mut self, pos: ChunkPos) -> Verdict {
        if !self.cfg.enabled {
            return Verdict::Allow;
        }
        let now = Instant::now();
        self.decay(now);

        if !self.chunk_bucket.take(1.0, now) {
            return self.flag(W_RATE_LIMIT, "chunk request rate limit exceeded");
        }

        if let Some((x, _, z)) = self.last_pos {
            let player_chunk = ChunkPos::from_world(x, z);
            // +2 of slack: the player keeps moving while their request is
            // in flight.
            if self.wrap.chunk_distance(player_chunk, pos) > self.view_distance_chunks + 2 {
                return self.flag(
                    W_OUT_OF_RANGE_CHUNK,
                    "chunk request outside view distance",
                );
            }
        }
        Verdict::Allow
    }

    pub fn check_chat(&mut self) -> Verdict {
        if !self.cfg.enabled {
            return Verdict::Allow;
        }
        let now = Instant::now();
        self.decay(now);
        if !self.chat_bucket.take(1.0, now) {
            return self.flag(W_RATE_LIMIT, "chat rate limit exceeded");
        }
        Verdict::Allow
    }

    /// Called after a correction is sent, so the next update is measured
    /// against where we put the player rather than where they claimed.
    /// Grants or withdraws the exemption. See the [`flying`](Self::flying)
    /// field.
    ///
    /// Withdrawing resets the budgets rather than leaving them as flight
    /// left them: a player who has just been dropped out of the air is
    /// falling fast and through no fault of their own, and a stale
    /// ascent run or a spent movement budget would flag them for it.
    /// The server was not running; the time in the air it measured is
    /// the length of the pause, not a hover. See `PlayerHandle::forgive_pause`.
    pub fn forgive_pause(&mut self) {
        self.airborne_since = None;
    }

    pub fn set_flying(&mut self, flying: bool) {
        self.flying = flying;
        self.ascent_run = 0.0;
        self.airborne_since = None;
        if !flying {
            self.move_budget.refill(Instant::now());
        }
    }

    pub fn is_flying(&self) -> bool {
        self.flying
    }

    /// On a horse, or off it.
    ///
    /// **An allowance and not an exemption, which is the difference from
    /// `set_flying`.** Three things change for a rider and nothing else does:
    ///
    /// * the speed budget is a horse's (`MOUNTED_SPEED`), because a gallop is
    ///   eleven blocks a second and a man is not;
    /// * the ground and the water are looked for under the *horse's* hooves,
    ///   `horse::RIDER_LIFT` below the saddle the transform names -- measured
    ///   under the rider's own feet, every trot across a meadow was a player
    ///   hovering a block over the grass and every step up a hill a claim of
    ///   ground over air;
    /// * the ascent run, the hover clock, the vertical speed and the sanity
    ///   checks are exactly a walker's. A horse jumps a block and a quarter and
    ///   comes down; a saddle that climbs four blocks without touching
    ///   anything is a flying rider, and is caught by the rule that catches a
    ///   flying walker.
    ///
    /// Rejected: **pinning a rider's transforms like a rower's** and judging
    /// nothing. It is what the raft does, and the raft can afford it because a
    /// rower's client never says where it is. A rider's client does, twenty
    /// times a second, and a check that never looked at it would be a door a
    /// modified client could keep open for as long as it claimed to be on a
    /// horse.
    pub fn set_mounted(&mut self, mounted: bool) {
        self.mounted = mounted;
        self.ascent_run = 0.0;
        self.airborne_since = None;
        let now = Instant::now();
        self.mount_budget.refill(now);
        self.move_budget.refill(now);
    }

    /// The yaw the walker's next transform faces (`BACKING_SPEED`), in the
    /// radians the look is sent in: ahead is `(cos, sin)` on x and z. A
    /// client's non-finite yaw leaves the last one standing.
    pub fn set_facing(&mut self, yaw: f32) {
        if yaw.is_finite() {
            self.facing = Some(yaw);
        }
    }

    pub fn is_mounted(&self) -> bool {
        self.mounted
    }

    /// On the ground (`survival::Vitals::is_downed`), or up.
    ///
    /// **The crawl was a pace the client promised and nothing checked**:
    /// a modified client could crawl at a sprint to the fire or the river
    /// that raises it, and the thirty seconds of a bite were a walk home.
    /// Held to its own budget -- the walker's limit times [`FASTEST_CRAWL`]
    /// -- and nothing else changes: a crawl climbs and falls like a walk.
    /// Full on the way down, so the stride a body was in when it fell is
    /// the burst the budget's second and a half absorbs.
    pub fn set_crawling(&mut self, crawling: bool) {
        if self.crawling == crawling {
            return;
        }
        self.crawling = crawling;
        let now = Instant::now();
        self.crawl_budget = TokenBucket::new(self.cfg.max_horizontal_speed * FASTEST_CRAWL, 1.5, now);
        self.move_budget.refill(now);
    }

    /// Crouched, or not (`ClientMessage::Crouch`): held to [`FASTEST_CROUCH`]
    /// of the walker's limit while it is. Full on the way down, for the
    /// crawl's reason: the stride a body was in when it bent its knees is
    /// the burst the budget's second and a half absorbs. Mounted, crawling
    /// and rooted are all asked first, so a flag left standing under a
    /// rider or a downed body bills nothing it should not.
    pub fn set_crouching(&mut self, crouching: bool) {
        if self.crouching == crouching {
            return;
        }
        self.crouching = crouching;
        let now = Instant::now();
        self.crouch_budget = TokenBucket::new(self.cfg.max_horizontal_speed * FASTEST_CROUCH, 1.5, now);
        self.move_budget.refill(now);
    }

    /// Under more than a body can move with (`load::Burden::Immovable`), or
    /// not. Judged against [`ROOTED_SHARE`] of a walker's limit, the way a
    /// crawl is judged against its own; set by the server every time it
    /// weighs the pack. A rider is not rooted -- the horse carries the load,
    /// and the mounted budget is checked first.
    pub fn set_rooted(&mut self, rooted: bool) {
        if self.rooted == rooted {
            return;
        }
        self.rooted = rooted;
        let now = Instant::now();
        self.rooted_budget = TokenBucket::new(self.cfg.max_horizontal_speed * ROOTED_SHARE, 1.5, now);
        self.move_budget.refill(now);
    }

    /// **A knock the server handed out is not the player's running.** A blow
    /// that throws its victim back (`combat::KNOCKBACK`, `fight::BOAR_SHOVE`)
    /// moves a body a block and more that no key moved, and on top of a
    /// sprint that is past the walker's budget -- a fighter driven back while
    /// running at the other was corrected for speed, a rubber band in the
    /// middle of every fight. So the server pays for what it caused: the
    /// distance the shove can carry (`combat::shove_carries`) goes into every
    /// budget, over the cap, to be spent by the moves that follow. Credited
    /// and not exempted: the time after a blow is still measured, and a
    /// client that turned the knock into a dash runs out of it in a stride.
    pub fn credit_shove(&mut self, distance: f32) {
        self.move_budget.credit(distance);
        self.crawl_budget.credit(distance);
        self.crouch_budget.credit(distance);
        self.rooted_budget.credit(distance);
        self.mount_budget.credit(distance);
        self.backing_budget.credit(distance);
    }

    /// **Whether the last transform judged had ground under it that the
    /// server could see**, once: `Some(false)` is a claim of ground the
    /// world does not bear out. Taken rather than read, so a move judged by
    /// a mod that never asks `check_transform` is not answered with the
    /// ground under an older one.
    ///
    /// The audit's B1, its second half: the fall tracker (`Vitals::on_transform`)
    /// counted a fall only while the client *said* it was in the air, and a
    /// client that said "standing" all the way down a cliff landed from no
    /// height at all. The flight check guards a climb; this is what guards a
    /// drop.
    pub fn take_ground_seen(&mut self) -> Option<bool> {
        self.ground_seen.take()
    }

    pub fn reset_to(&mut self, pos: (f64, f64, f64)) {
        self.last_pos = Some(pos);
        self.ascent_run = 0.0;
        self.airborne_since = None;
    }

    /// `reset_to`, for a move the client is only *told* about -- `/tp`, a
    /// plugin's or a scenario's teleport, sent as a `PositionCorrection` --
    /// and so one the transforms already in the socket know nothing of.
    /// Until a transform arrives within [`TELEPORT_FENCE`] of `pos`, any
    /// other is from before it and is turned back there.
    ///
    /// Not every `reset_to` is one: a dismount, a seat or a raft's deck is
    /// a move the client makes with the server, from the same rule, and
    /// fencing those would correct the very step that agrees with it.
    pub fn teleported_to(&mut self, pos: (f64, f64, f64)) {
        self.reset_to(pos);
        self.fence = Some(pos);
    }
}

/// **How near the place a teleport named a transform has to be to be from
/// after it**, in blocks across the ground.
///
/// A teleport is a message; the client's transforms are already on their
/// way. The one sent from where the player *was* reached the judge after
/// `reset_to` and was measured from the new place -- and a teleport of
/// ten to eighteen blocks was a move the walker's budget (eighteen blocks
/// of burst) could pay for: **accepted**, the server's player put back
/// where they had been, and the client's first honest step from the new
/// place then billed for the same distance again, flagged as sustained
/// speed and corrected -- to the old place. The `/tp` was undone by the
/// transform it raced. A scenario's set-down of fourteen blocks on a busy
/// machine was where it was seen: the player stood back at the spawn and
/// walked up the wrong hill. Past the budget the stale transform was
/// refused and corrected to the new place, which was right, but scored as
/// a cheat; past `max_teleport_distance` scored heavier still.
///
/// Four blocks is a sprint for the longest round trip a playable link has
/// (half a second at eight blocks a second), and less than any teleport
/// the race could undo: a shorter one is two short moves the budget pays
/// for either way, and ends where it was sent.
const TELEPORT_FENCE: f32 = 4.0;

#[cfg(test)]
#[path = "anticheat_tests.rs"]
mod tests;
