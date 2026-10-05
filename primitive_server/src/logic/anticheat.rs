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

/// **What a body under more than it can carry is allowed to drift**, as a
/// share of a walker's limit: a tenth, a block and a bit a second, with the
/// budget's second and a half of burst. The client stands such a body still
/// (`load::speed_scale` is zero past `CARRY_CAPACITY_KG`); this is the
/// server holding it there against a client that would not. Not zero,
/// because a knock from a boar or a slide off an edge still moves a body
/// nobody is walking -- and those are a block, not a stroll.
pub const ROOTED_SHARE: f32 = 0.1;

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
    /// See [`AntiCheat::set_rooted`].
    rooted_budget: TokenBucket,
    rooted: bool,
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

    msg_bucket: TokenBucket,
    edit_bucket: TokenBucket,
    chunk_bucket: TokenBucket,
    transform_bucket: TokenBucket,
    chat_bucket: TokenBucket,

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
fn ground_under(world: &crate::logic::world::World, x: f64, y: f64, z: f64, half: f32) -> Option<bool> {
    let foot = (y - 0.1).floor() as i32;
    let mut known = false;
    for (dx, dz) in [(-half, -half), (half, -half), (-half, half), (half, half)] {
        match world.cached_block((x + f64::from(dx)).floor() as i32, foot, (z + f64::from(dz)).floor() as i32) {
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
            Some(_) => known = true,
            None => {}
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
            rooted_budget: TokenBucket::new(cfg.max_horizontal_speed * ROOTED_SHARE, 1.5, now),
            rooted: false,
            msg_bucket: TokenBucket::new(cfg.max_messages_per_sec, 2.0, now),
            edit_bucket: TokenBucket::new(cfg.max_block_edits_per_sec, 2.0, now),
            chunk_bucket: TokenBucket::new(cfg.max_chunk_requests_per_sec, 3.0, now),
            transform_bucket: TokenBucket::new(cfg.max_transform_updates_per_sec, 2.0, now),
            chat_bucket: TokenBucket::new(cfg.max_chat_per_sec, 3.0, now),
            cfg,
            view_distance_chunks,
            wrap: primitive_shared::wrap::Wrap::PLANE,
            last_pos: Some(spawn),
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
        let dx = wrap.east_of(px, x) as f32;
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
        let carried = if self.crawling || self.rooted { water_carries(world, x, y, z) * dt } else { 0.0 };
        budget.refill(now);
        if !budget.take((horizontal - carried).max(0.0), now) {
            return self.flag(W_SPEED, format!("sustained speed above {limit:.1} b/s"));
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
                world.cached_block(cx, cy, cz).is_some_and(|id| {
                    let above = world
                        .cached_block(cx, cy + 1, cz)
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
            self.ascent_run = 0.0;
            self.airborne_since = None;
        } else {
            if dy < -0.05 {
                self.ascent_run = 0.0; // any real fall resets the run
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
            let dx = self.wrap.east_of(ex, f64::from(gx) + 0.5) as f32;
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
        self.rooted_budget.credit(distance);
        self.mount_budget.credit(distance);
    }

    pub fn reset_to(&mut self, pos: (f64, f64, f64)) {
        self.last_pos = Some(pos);
        self.ascent_run = 0.0;
        self.airborne_since = None;
    }
}

#[cfg(test)]
mod tests {
    // Cobblestone rather than stone: dressed stone stopped being
    // placeable when it stopped being breakable by hand, and these
    // tests need a block a player can actually put down.
    use super::*;
    use primitive_shared::types::{BLOCK_COBBLESTONE, BLOCK_WATER};

    fn cfg() -> AntiCheatSettings {
        AntiCheatSettings::default()
    }

    fn empty_world() -> World {
        // No chunks cached => every `cached_block` is None => the
        // world-aware checks stay neutral, which is what we want when
        // testing the purely kinematic rules.
        World::new(1, 64)
    }

    /// A world with a floor of cobble at y = 19 and one half-height
    /// block -- a campfire -- standing on it at x = 1.
    fn world_with_a_campfire() -> World {
        use primitive_shared::types::{Chunk, ChunkPos, BLOCK_AIR, BLOCK_CAMPFIRE, CHUNK_VOLUME};
        let world = World::new(1, 64);
        let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
        for z in 0..16 {
            for x in 0..16 {
                blocks[Chunk::index(x, 19, z)] = BLOCK_COBBLESTONE;
            }
        }
        blocks[Chunk::index(1, 20, 1)] = BLOCK_CAMPFIRE;
        world.insert(Chunk {
            pos: ChunkPos::new(0, 0),
            blocks,
        });
        world
    }

    /// A world with a floor of cobble at y = 19, sixteen blocks either way.
    fn a_floor() -> World {
        use primitive_shared::types::{Chunk, ChunkPos, BLOCK_AIR, CHUNK_VOLUME};
        let world = World::new(1, 64);
        for (cx, cz) in [(0, 0), (1, 0), (2, 0), (3, 0)] {
            let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
            for z in 0..16 {
                for x in 0..16 {
                    blocks[Chunk::index(x, 19, z)] = BLOCK_COBBLESTONE;
                }
            }
            world.insert(Chunk { pos: ChunkPos::new(cx, cz), blocks });
        }
        world
    }

    /// Transforms of a saddle going along x at `speed` and up at `climb`
    /// blocks a second, `n` of them about a twentieth of a second apart --
    /// **placed by the time that really passed**, because a sleep on Windows
    /// is a sixteenth of a second as often as a twentieth, and a path laid
    /// out by the count of sleeps is a slower path than it says.
    fn ride_along(ac: &mut AntiCheat, world: &World, speed: f32, climb: f32, n: u32) -> Vec<Verdict> {
        let saddle = 20.0 + f64::from(primitive_shared::horse::RIDER_LIFT);
        let start = Instant::now();
        (1..=n)
            .map(|i| {
                std::thread::sleep(Duration::from_millis(50));
                let t = start.elapsed().as_secs_f64();
                let x = 1.5 + f64::from(speed) * t;
                ac.check_transform(x, saddle + f64::from(climb) * t, 8.5, climb == 0.0, i, world)
            })
            .collect()
    }

    #[test]
    fn a_galloping_rider_and_one_catching_up_with_the_servers_horse_are_inside_the_mounted_allowance() {
        let world = a_floor();
        let saddle = 20.0 + f64::from(primitive_shared::horse::RIDER_LIFT);
        let mut riding = AntiCheat::new(cfg(), 8, (1.5, saddle, 8.5));
        riding.set_mounted(true);
        let gallop = primitive_shared::horse::GALLOP;
        let verdicts = ride_along(&mut riding, &world, gallop, 0.0, 40);
        assert!(verdicts.iter().all(Verdict::is_allowed), "a gallop was flagged: {:?}", riding.last_reason);
        // A prediction a round trip ahead of the server's horse, catching up:
        // faster than a walker is ever allowed, and a rider's slack.
        let fast = cfg().max_horizontal_speed + 2.0;
        assert!(fast < MOUNTED_SPEED);
        let mut catching_up = AntiCheat::new(cfg(), 8, (1.5, saddle, 8.5));
        catching_up.set_mounted(true);
        let verdicts = ride_along(&mut catching_up, &world, fast, 0.0, 40);
        assert!(verdicts.iter().all(Verdict::is_allowed), "a rider catching up was flagged: {:?}", catching_up.last_reason);
    }

    /// **A knock the server handed out is paid for.** A stride past the whole
    /// of a walker's budget is flagged; the same stride after a blow the
    /// server says carries two blocks is not -- and the credit is spent, not
    /// kept: a second one like it straight after is flagged again.
    #[test]
    fn a_knock_the_server_handed_out_is_paid_for_and_not_billed_as_speed() {
        let world = a_floor();
        let past = f64::from(cfg().max_horizontal_speed * 1.5) + 0.6;
        let mut unknocked = AntiCheat::new(cfg(), 8, (1.5, 20.0, 8.5));
        std::thread::sleep(Duration::from_millis(20));
        assert!(
            !unknocked.check_transform(1.5 + past, 20.0, 8.5, true, 1, &world).is_allowed(),
            "a stride past the whole budget was let through without a knock"
        );
        let mut knocked = AntiCheat::new(cfg(), 8, (1.5, 20.0, 8.5));
        knocked.credit_shove(2.0);
        std::thread::sleep(Duration::from_millis(20));
        let verdict = knocked.check_transform(1.5 + past, 20.0, 8.5, true, 1, &world);
        assert!(verdict.is_allowed(), "a body knocked back by the server was corrected: {verdict:?}");
        std::thread::sleep(Duration::from_millis(20));
        assert!(
            !knocked.check_transform(1.5 + 2.0 * past, 20.0, 8.5, true, 2, &world).is_allowed(),
            "the credit of one knock paid for a second stride"
        );
    }

    #[test]
    fn a_rider_whose_saddle_climbs_into_the_sky_is_caught_as_a_flyer() {
        let world = a_floor();
        let saddle = 20.0 + f64::from(primitive_shared::horse::RIDER_LIFT);
        let mut riding = AntiCheat::new(cfg(), 8, (1.5, saddle, 8.5));
        riding.set_mounted(true);
        // Two blocks a second upward at a trot, claiming no ground: a horse
        // jumps a block and a quarter and comes down.
        let verdicts = ride_along(&mut riding, &world, 6.0, 2.0, 60);
        assert!(verdicts.iter().any(|v| !v.is_allowed()), "a flying rider was never caught");
        // ...and one galloping at forty blocks a second is not on a horse.
        let mut racing = AntiCheat::new(cfg(), 8, (1.5, saddle, 8.5));
        racing.set_mounted(true);
        let verdicts = ride_along(&mut racing, &world, 40.0, 0.0, 60);
        assert!(verdicts.iter().any(|v| !v.is_allowed()), "a saddle at forty blocks a second passed");
    }

    #[test]
    fn stepping_onto_a_campfire_is_not_a_flight_cheat() {
        // **The bug this test exists for.** Half-height blocks arrived in
        // 1.5 and with them, for the first time, something a player can
        // step *onto*. The client raises the player before it moves them
        // horizontally into the block's column -- so for a frame they are
        // above the ground they are leaving, rising, and honestly
        // reporting that they are standing on something. That is the
        // exact signature of the flight cheat this check hunts, and
        // every player who tried to stand on their own campfire was
        // kicked for it.
        //
        // The player's centre is deliberately still over the *empty*
        // column here: that is the frame that did it.
        let world = world_with_a_campfire();
        let mut ac = AntiCheat::new(cfg(), 8, (1.45, 20.0, 1.5));
        std::thread::sleep(Duration::from_millis(20));
        let verdict = ac.check_transform(1.45, 20.5, 1.5, true, 1, &world);
        assert!(
            verdict.is_allowed(),
            "stepping onto a campfire was refused: {verdict:?}"
        );
        assert_eq!(ac.total_violations, 0);
    }

    #[test]
    fn hovering_over_nothing_at_all_is_still_caught() {
        // The other half: widening the probe to the whole footprint must
        // not blind it. A player rising with air under every corner is
        // the cheat, and is still flagged.
        let world = world_with_a_campfire();
        let mut ac = AntiCheat::new(cfg(), 8, (8.5, 24.0, 8.5));
        std::thread::sleep(Duration::from_millis(20));
        let verdict = ac.check_transform(8.5, 24.4, 8.5, true, 1, &world);
        assert!(!verdict.is_allowed(), "a flight cheat was allowed");
    }

    /// **A walk over a planet's date line is a walk**: the transforms a
    /// client sends cross from the east end of the server's range to the
    /// west end, a lap in the numbers and a stride on the ground, and the
    /// judge sees a stride -- no teleport, no speed, no kick at the border --
    /// and a block a stride over the line is in reach, and a chunk over it
    /// is in view.
    #[test]
    fn walking_over_the_date_line_is_never_flagged() {
        use primitive_shared::worldgen::{PlanetSize, Preset, Scale, Zone};
        let world = World::with_planet(5, Preset::Normal, Zone::Temperate, Scale::Planet, PlanetSize::Small, 64);
        let wrap = world.wrap();
        let lap = f64::from(wrap.circumference().expect("a planet"));
        let east = wrap.wrap(-1.0) + lap / 2.0;
        let east = wrap.wrap(east.floor() - 0.5);
        let west_end = (east - lap / 2.0).floor();
        let start = wrap.wrap(west_end - 1.0);
        let mut ac = AntiCheat::new(cfg(), 8, (start, 80.0, 0.0)).with_wrap(wrap);
        let mut x = start;
        for seq in 1..40u32 {
            std::thread::sleep(Duration::from_millis(20));
            x = wrap.wrap(x + 0.11);
            let verdict = ac.check_transform(x, 80.0, 0.0, true, seq, &world);
            assert!(verdict.is_allowed(), "a step over the date line at {x} was flagged: {verdict:?}");
        }
        assert_eq!(ac.total_violations, 0);
        // The block a stride east of the line, named by its own x, is in reach
        // of a player a stride west of it...
        let block_x = wrap.wrap_block(x.floor() as i32 + 2);
        assert!(ac.check_reach(block_x, 81, 0).is_allowed(), "a block over the date line was out of reach");
        // ...and the chunk over the line is in view.
        let here = ChunkPos::from_world(x, 0.0);
        let over = ChunkPos::new(wrap.wrap_chunk(here.x - 3), 0);
        assert!(ac.check_chunk_request(over).is_allowed(), "a chunk over the date line was out of view");
    }

    #[test]
    fn normal_walking_is_never_flagged() {
        let world = empty_world();
        let mut ac = AntiCheat::new(cfg(), 8, (0.0, 30.0, 0.0));
        let mut x = 0.0f32;
        for seq in 1..40u32 {
            std::thread::sleep(Duration::from_millis(20));
            x += 0.11; // ~5.5 b/s at 50 ms per update
            let verdict = ac.check_transform(f64::from(x), 30.0, 0.0, true, seq, &world);
            assert!(verdict.is_allowed(), "walking flagged: {verdict:?}");
        }
        assert_eq!(ac.total_violations, 0);
    }

    /// A granted flyer climbing steadily is doing what they were told
    /// they may. Without the exemption this is the exact signature of
    /// the cheat the module exists to catch, so the first thing a
    /// flight mod would do is get its own players kicked.
    #[test]
    fn a_granted_flyer_is_not_flagged_for_flying() {
        let world = empty_world();
        let mut ac = AntiCheat::new(cfg(), 8, (0.0, 64.0, 0.0));
        ac.set_flying(true);
        let mut y = 64.0;
        for sequence in 1..60 {
            y += 0.5;
            let verdict = ac.check_transform(0.0, y, 0.0, false, sequence, &world);
            assert!(
                verdict.is_allowed(),
                "flagged at y={y}: {verdict:?}"
            );
        }
        assert_eq!(ac.score(), 0.0, "a granted flyer collected violations");
    }

    /// ...and the exemption is withdrawn with the grant, rather than
    /// leaving the player permanently unwatched.
    #[test]
    fn withdrawing_flight_puts_the_checks_back() {
        let world = empty_world();
        let mut ac = AntiCheat::new(cfg(), 8, (0.0, 64.0, 0.0));
        ac.set_flying(true);
        let mut y = 64.0;
        for sequence in 1..20 {
            y += 0.5;
            ac.check_transform(0.0, y, 0.0, false, sequence, &world);
        }
        ac.set_flying(false);
        assert!(!ac.is_flying());

        // Now climb far enough to trip the ascent run.
        let mut flagged = false;
        for sequence in 20..200 {
            y += 0.5;
            if !ac.check_transform(0.0, y, 0.0, false, sequence, &world).is_allowed() {
                flagged = true;
                break;
            }
        }
        assert!(flagged, "climbing was still unwatched after flight ended");
    }

    /// The exemption is not "the anti-cheat off". A position that is not
    /// a number is a kick whoever sent it.
    #[test]
    fn a_flyer_is_still_held_to_the_things_that_are_never_negotiable() {
        let world = empty_world();
        let mut ac = AntiCheat::new(cfg(), 8, (0.0, 64.0, 0.0));
        ac.set_flying(true);
        assert!(matches!(
            ac.check_transform(f64::from(f32::NAN), 64.0, 0.0, false, 1, &world),
            Verdict::Kick(_)
        ));
        assert!(matches!(
            ac.check_transform(0.0, 1.0e9, 0.0, false, 2, &world),
            Verdict::Kick(_)
        ));
    }

    #[test]
    fn teleporting_across_the_map_is_caught() {
        let world = empty_world();
        let mut ac = AntiCheat::new(cfg(), 8, (0.0, 30.0, 0.0));
        let verdict = ac.check_transform(5000.0, 30.0, 5000.0, true, 1, &world);
        assert!(!verdict.is_allowed(), "teleport was allowed");
        match verdict {
            Verdict::Reject { correction, .. } => {
                assert_eq!(correction, Some((0.0, 30.0, 0.0)), "must rubber-band back");
            }
            other => panic!("expected a rejection, got {other:?}"),
        }
    }

    #[test]
    fn a_crawling_body_is_held_to_a_crawl_and_a_walk_still_passes_on_its_feet() {
        // Every crawl in the table is under the share the budget allows.
        for cause in primitive_shared::downed::Cause::ALL {
            if let Some(profile) = cause.profile() {
                assert!(profile.crawl <= FASTEST_CRAWL, "{cause:?} crawls faster than the anticheat allows");
            }
        }
        // Paced on the clock, as `sustained_speedhack_exhausts_the_budget`
        // is and for its reason: a sleep is not a duration on a busy machine.
        let world = empty_world();
        let pace = 8.0f32; // a hurried walk, well inside a walker's twelve
        let run = |crawling: bool| {
            let mut ac = AntiCheat::new(cfg(), 8, (0.0, 30.0, 0.0));
            ac.set_crawling(crawling);
            let mut x = 0.0f32;
            let begun = std::time::Instant::now();
            let mut last = begun;
            let mut seq = 0u32;
            while begun.elapsed() < Duration::from_secs(4) {
                std::thread::sleep(Duration::from_millis(20));
                let now = std::time::Instant::now();
                x += (pace * now.duration_since(last).as_secs_f32()).min(2.0);
                last = now;
                seq += 1;
                if !ac.check_transform(f64::from(x), 30.0, 0.0, true, seq, &world).is_allowed() {
                    return true;
                }
            }
            false
        };
        assert!(!run(false), "a player on their feet was flagged at {pace} b/s");
        assert!(run(true), "a downed body crawled at {pace} b/s and nothing noticed");
    }

    #[test]
    fn a_body_under_more_than_it_can_carry_is_held_where_it_stands_and_let_go_when_it_is_not() {
        // A client that ignored `load::speed_scale` and walked off with a
        // quarter of a tonne: an ordinary walk, caught once rooted, passed
        // once the pack is light again.
        let world = empty_world();
        let pace = 4.3f32;
        let run = |rooted: bool| {
            let mut ac = AntiCheat::new(cfg(), 8, (0.0, 30.0, 0.0));
            ac.set_rooted(rooted);
            let mut x = 0.0f32;
            let begun = std::time::Instant::now();
            let mut last = begun;
            let mut seq = 0u32;
            while begun.elapsed() < Duration::from_secs(4) {
                std::thread::sleep(Duration::from_millis(20));
                let now = std::time::Instant::now();
                x += (pace * now.duration_since(last).as_secs_f32()).min(2.0);
                last = now;
                seq += 1;
                if !ac.check_transform(f64::from(x), 30.0, 0.0, true, seq, &world).is_allowed() {
                    return true;
                }
            }
            false
        };
        assert!(run(true), "a body under more than it can carry walked at {pace} b/s and nothing noticed");
        assert!(!run(false), "a light walker was flagged at {pace} b/s");
    }

    #[test]
    fn a_downed_body_carried_by_running_water_is_not_pulled_back_upstream() {
        // **The rubber band in the river.** A floor at y = 19, a wall at
        // z = 7 and a row of full water at z = 8 spilling into the air at
        // z = 9: every cell of the row is handing on four eighths a step,
        // which carries a body at two blocks a second (`fluid::running`).
        // The body goes along it at 5.5 -- over a crawl's 4.2, under the
        // crawl plus the water -- and must not be put back; the same pace on
        // the dry floor beside it still must.
        use primitive_shared::types::{Chunk, ChunkPos, BLOCK_AIR, CHUNK_VOLUME};
        let world = World::new(1, 64);
        for cx in 0..4 {
            let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
            for z in 0..16 {
                for x in 0..16 {
                    blocks[Chunk::index(x, 19, z)] = BLOCK_COBBLESTONE;
                }
                blocks[Chunk::index(z, 20, 7)] = BLOCK_COBBLESTONE;
                blocks[Chunk::index(z, 20, 8)] = BLOCK_WATER;
            }
            world.insert(Chunk { pos: ChunkPos::new(cx, 0), blocks });
        }
        assert!(water_carries(&world, 3.5, 20.0, 8.5) >= 1.9, "the test's water is not running");
        let pace = 5.5f32;
        assert!(pace > cfg().max_horizontal_speed * FASTEST_CRAWL);
        let flagged = |z: f64| {
            let mut ac = AntiCheat::new(cfg(), 8, (0.5, 20.0, z));
            ac.set_crawling(true);
            let mut x = 0.5f32;
            let begun = std::time::Instant::now();
            let mut last = begun;
            let mut seq = 0u32;
            // Six seconds: 1.3 b/s over the crawl has to outlast the budget's
            // 6.3 blocks of burst before the dry run can be caught at all.
            while begun.elapsed() < Duration::from_secs(6) {
                std::thread::sleep(Duration::from_millis(20));
                let now = std::time::Instant::now();
                x += (pace * now.duration_since(last).as_secs_f32()).min(2.0);
                last = now;
                seq += 1;
                if !ac.check_transform(f64::from(x), 20.0, z, true, seq, &world).is_allowed() {
                    return Some(ac.last_reason.clone());
                }
            }
            None
        };
        assert_eq!(flagged(8.5), None, "a body the water was carrying was put back");
        assert!(flagged(4.5).is_some(), "the water's allowance reached a crawl on dry ground");
    }

    #[test]
    fn sustained_speedhack_exhausts_the_budget() {
        let world = empty_world();
        let mut ac = AntiCheat::new(cfg(), 8, (0.0, 30.0, 0.0));
        let mut x = 0.0f32;
        let mut rejected = false;
        // **Paced on the clock rather than on the sleep.** This moved two
        // blocks per twenty-millisecond sleep and called that 100 b/s --
        // which it is only while the sleep is twenty milliseconds. On a
        // machine busy compiling, each sleep stretched towards 150 ms,
        // the real speed fell to thirteen blocks a second against a
        // legal twelve, the budget took fourteen seconds to drain and
        // thirty-nine updates were six: the test went red with the rule
        // working. Each step is now what 100 b/s covers in the time that
        // actually passed, kept under the teleport distance so a long
        // stall is still measured as speed and not flagged as a jump.
        let mut last = std::time::Instant::now();
        for seq in 1..400u32 {
            std::thread::sleep(Duration::from_millis(20));
            let now = std::time::Instant::now();
            x += (100.0 * now.duration_since(last).as_secs_f32()).min(20.0);
            last = now;
            if !ac.check_transform(f64::from(x), 30.0, 0.0, true, seq, &world).is_allowed() {
                rejected = true;
                break;
            }
        }
        assert!(rejected, "a 100 b/s speedhack was never flagged");
    }

    #[test]
    fn a_lag_burst_is_tolerated() {
        // Four updates arriving back-to-back after a stall: each covers a
        // legal distance, they just arrive with almost no `dt` between
        // them. A naive distance/dt check would kick here.
        let world = empty_world();
        let mut ac = AntiCheat::new(cfg(), 8, (0.0, 30.0, 0.0));
        std::thread::sleep(Duration::from_millis(400));
        let mut x = 0.0f32;
        for seq in 1..5u32 {
            x += 0.5;
            assert!(
                ac.check_transform(f64::from(x), 30.0, 0.0, true, seq, &world).is_allowed(),
                "honest player punished for a lag burst"
            );
        }
    }

    #[test]
    fn climbing_forever_while_airborne_is_flight() {
        let world = empty_world();
        let mut ac = AntiCheat::new(cfg(), 8, (0.0, 30.0, 0.0));
        let mut y = 30.0f32;
        let mut flagged = false;
        for seq in 1..30u32 {
            std::thread::sleep(Duration::from_millis(10));
            y += 0.4;
            if !ac.check_transform(0.0, f64::from(y), 0.0, false, seq, &world).is_allowed() {
                flagged = true;
                break;
            }
        }
        assert!(flagged, "unbounded ascent was never flagged as flight");
    }

    /// A world with water filling y = 20..=40 in the chunk at the origin.
    ///
    /// The chunk has to be *cached* for `cached_block` to see it -- an
    /// edit alone only goes into the overlay, and the anti-cheat
    /// deliberately never generates terrain just to answer a question.
    fn flooded_world() -> World {
        let world = World::new(1, 64);
        let chunk = world.generate(ChunkPos::new(0, 0));
        world.insert(chunk);
        for y in 20..=40 {
            world.set_block(0, y, 0, BLOCK_WATER);
        }
        world
    }

    #[test]
    fn swimming_upward_is_not_flight() {
        // Regression guard for the whole water feature: buoyancy means a
        // long climb with no ground contact, which is exactly the flight
        // signature. Without the water check, adding swimming would have
        // started kicking anyone who jumped in a lake.
        let world = flooded_world();
        let mut ac = AntiCheat::new(cfg(), 8, (0.5, 22.0, 0.5));
        let mut y = 22.0f32;
        for seq in 1..40u32 {
            std::thread::sleep(Duration::from_millis(10));
            y += 0.15; // steady swim upward
            let verdict = ac.check_transform(0.5, f64::from(y), 0.5, false, seq, &world);
            assert!(verdict.is_allowed(), "swimming flagged at y={y}: {verdict:?}");
        }
        assert_eq!(ac.total_violations, 0);
    }

    #[test]
    fn claiming_to_swim_in_mid_air_is_still_flight() {
        // The world decides, not the client: the same ascent away from
        // the water must still be caught.
        let world = flooded_world();
        let mut ac = AntiCheat::new(cfg(), 8, (60.0, 22.0, 60.0));
        let mut y = 22.0f32;
        let mut flagged = false;
        for seq in 1..40u32 {
            std::thread::sleep(Duration::from_millis(10));
            y += 0.15;
            if !ac.check_transform(60.0, f64::from(y), 60.0, false, seq, &world).is_allowed() {
                flagged = true;
                break;
            }
        }
        assert!(flagged, "ascent outside water should still be flight");
    }

    #[test]
    fn an_ordinary_jump_is_not_flight() {
        let world = empty_world();
        let mut ac = AntiCheat::new(cfg(), 8, (0.0, 30.0, 0.0));
        // Client physics: jump 8.0 m/s, gravity -22 => apex ~1.45 blocks.
        let arc = [0.35, 0.30, 0.24, 0.16, 0.07, -0.07, -0.16, -0.24, -0.30, -0.35];
        let mut y = 30.0f32;
        for (i, dy) in arc.iter().enumerate() {
            std::thread::sleep(Duration::from_millis(10));
            y += dy;
            let verdict = ac.check_transform(0.0, f64::from(y), 0.0, false, i as u32 + 1, &world);
            assert!(verdict.is_allowed(), "a normal jump was flagged: {verdict:?}");
        }
    }

    #[test]
    fn reach_is_measured_from_the_last_known_position() {
        let mut ac = AntiCheat::new(cfg(), 8, (0.0, 30.0, 0.0));
        assert!(ac.check_block_edit(2, 30, 0, BLOCK_COBBLESTONE).is_allowed());
        let far = ac.check_block_edit(400, 30, 0, BLOCK_COBBLESTONE);
        assert!(!far.is_allowed(), "a 400-block reach was allowed");
    }

    #[test]
    fn placing_an_impossible_block_is_refused() {
        let mut ac = AntiCheat::new(cfg(), 8, (0.0, 30.0, 0.0));
        assert!(!ac.check_block_edit(1, 30, 0, 60000).is_allowed(), "unknown id");
        assert!(!ac.check_block_edit(1, 30, 0, BLOCK_WATER).is_allowed(), "water");
        // Breaking (placing air) stays legal.
        assert!(ac.check_block_edit(1, 30, 0, BLOCK_AIR).is_allowed());
    }

    #[test]
    fn a_chest_may_be_put_down_facing_any_of_the_four_ways() {
        // The client turns a chest toward whoever placed it, so the id
        // that arrives carries a facing three times out of four. This
        // refused all three of those, and each refusal was a quarter of
        // a kick.
        use primitive_shared::types::{faced, Facing, BLOCK_CHEST, BLOCK_KILN};
        let mut ac = AntiCheat::new(cfg(), 8, (0.0, 30.0, 0.0));
        for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
            for kind in [BLOCK_CHEST, BLOCK_KILN] {
                let verdict = ac.check_block_edit(1, 30, 0, faced(kind, facing));
                assert!(
                    verdict.is_allowed(),
                    "a {kind} facing {facing:?} was refused: {verdict:?}"
                );
            }
        }
    }

    #[test]
    fn a_rack_cannot_be_placed_with_a_hide_already_on_it() {
        // What is on a rack is server state keyed by position; the bit
        // in the id only says how to draw it. A client that set it would
        // be drawing a skin it never had.
        use primitive_shared::types::{faced, rack_with_hide, Facing, BLOCK_DRYING_RACK};
        let mut ac = AntiCheat::new(cfg(), 8, (0.0, 30.0, 0.0));
        let empty = faced(BLOCK_DRYING_RACK, Facing::South);
        assert!(ac.check_block_edit(1, 30, 0, empty).is_allowed());
        let loaded = rack_with_hide(empty, true);
        assert!(!ac.check_block_edit(1, 30, 0, loaded).is_allowed());
    }

    #[test]
    fn the_rack_refusal_names_the_fault_that_actually_happened() {
        // `edit refused: {reason}` is what a player and an operator both
        // read (see `net::connection`, which sends this string straight
        // back over the wire). The check fires when the placed rack
        // *claims a hide*, so a reason claiming the opposite -- "placed
        // empty" -- tells whoever reads it the wrong story: it says the
        // rack is missing something the client actually over-claimed.
        use primitive_shared::types::{faced, rack_with_hide, Facing, BLOCK_DRYING_RACK};
        let mut ac = AntiCheat::new(cfg(), 8, (0.0, 30.0, 0.0));
        let loaded = rack_with_hide(faced(BLOCK_DRYING_RACK, Facing::South), true);
        let Verdict::Reject { reason, .. } = ac.check_block_edit(1, 30, 0, loaded) else {
            panic!("a loaded rack placement was not refused at all");
        };
        assert!(
            !reason.contains("empty"),
            "the rack was refused for claiming a hide, not for being empty: {reason:?}"
        );
    }

    #[test]
    fn a_slice_off_a_rock_is_let_through_and_an_invented_bite_is_not() {
        // A dig writes a block id into the world on every swing, so it
        // comes through the same door every other edit does -- and the
        // question asked of it cannot be `is_placeable`: nobody puts down
        // three quarters of a granite block, and an ore that cannot be
        // placed at all would have made every swing at a vein a violation.
        // What still has to hold is that the id names a real bite, which
        // is what stops a client claiming the last quarter on the first
        // swing or a bite on a block nobody quarries.
        use primitive_shared::dig;
        let mut ac = AntiCheat::new(cfg(), 8, (0.0, 30.0, 0.0));
        let slice = dig::next_bite(primitive_shared::types::BLOCK_STONE, dig::Side::PosX).unwrap();
        assert!(ac.check_block_edit(1, 30, 0, slice).is_allowed(), "an honest swing was refused");
        // A face of six that names nothing, and a bite on planks. (Not on
        // a log any more: on a log that bit is the water in it, and a wet
        // log is a real placement -- `wet`, "Put down wet".)
        assert!(!ac
            .check_block_edit(1, 30, 0, primitive_shared::types::BLOCK_STONE | dig::DUG | (7 << primitive_shared::types::VARIANT_SHIFT))
            .is_allowed());
        assert!(!ac
            .check_block_edit(1, 30, 0, primitive_shared::types::BLOCK_PLANKS | dig::DUG)
            .is_allowed());
        // ...and a dig across the valley is still a dig across the valley.
        assert!(!ac.check_block_edit(400, 30, 400, slice).is_allowed(), "reach is not asked of a dig");
    }

    #[test]
    fn chunk_requests_far_from_the_player_are_refused() {
        let mut ac = AntiCheat::new(cfg(), 8, (0.0, 30.0, 0.0));
        assert!(ac.check_chunk_request(ChunkPos::new(3, 3)).is_allowed());
        assert!(!ac.check_chunk_request(ChunkPos::new(9999, 0)).is_allowed());
    }

    #[test]
    fn flooding_block_edits_hits_the_rate_limit_then_the_kick_threshold() {
        let mut ac = AntiCheat::new(cfg(), 8, (0.0, 30.0, 0.0));
        let mut kicked = false;
        for _ in 0..200 {
            if let Verdict::Kick(_) = ac.check_block_edit(1, 30, 0, BLOCK_COBBLESTONE) {
                kicked = true;
                break;
            }
        }
        assert!(kicked, "an unlimited edit flood never resulted in a kick");
    }

    #[test]
    fn violations_decay_so_a_bad_second_is_survivable() {
        let mut settings = cfg();
        settings.violation_decay_per_sec = 100.0;
        let mut ac = AntiCheat::new(settings, 8, (0.0, 30.0, 0.0));
        let world = empty_world();
        let _ = ac.check_transform(500.0, 30.0, 0.0, true, 1, &world); // teleport
        assert!(ac.score() > 0.0);
        std::thread::sleep(Duration::from_millis(120));
        let _ = ac.check_message();
        assert_eq!(ac.score(), 0.0, "score should have decayed back to zero");
    }

    #[test]
    fn disabling_the_anticheat_allows_everything() {
        let mut settings = cfg();
        settings.enabled = false;
        let mut ac = AntiCheat::new(settings, 8, (0.0, 30.0, 0.0));
        let world = empty_world();
        assert!(ac.check_transform(99999.0, 30.0, 0.0, false, 1, &world).is_allowed());
        assert!(ac.check_block_edit(9999, 30, 0, BLOCK_COBBLESTONE).is_allowed());
    }
}
