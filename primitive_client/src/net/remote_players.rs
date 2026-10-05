//! Other connected players: interpolated toward the server's snapshots,
//! and treated as solid by the local physics.
//!
//! **What they look like is not here.** This file owns what the network
//! knows -- where somebody is, which way they face, whether their feet
//! are on anything, how far they have walked -- and `logic::player_model`
//! turns that into a figure. The two used to be one function, and the
//! result was a model nobody could change without reading interpolation
//! code.
//!
//! Changed this pass: the server no longer relays movement message by
//! message, it sends one interest-filtered `Snapshot` per tick. Two
//! consequences handled here:
//!
//! - A player can vanish from snapshots simply by walking out of interest
//!   range, with no `PlayerLeft` message. So each player carries a
//!   `last_seen` and is dropped after a timeout -- otherwise their box
//!   would hang frozen in the world forever, and worse, keep acting as a
//!   solid obstacle you'd walk into.
//! - A figure is played back between snapshots on the moment each place was
//!   true -- its sender's own clock, brought onto the server's -- a little
//!   behind the newest; see `PLAYBACK_MARGIN_MS` for the two chases this
//!   replaced, which moved legs twenty times a second and then stopped the
//!   whole figure dead on one frame in four.
//! - The body's own movement -- the stride, the work, a blow -- is clocked
//!   every frame by `player_pose::Animator` from the frame's own time.

use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

use bytemuck::{Pod, Zeroable};
use glam::Vec3;

use primitive_shared::lighting::LightMap;
use primitive_shared::protocol::{Outfit, PlayerId, PlayerState, Posture};

use crate::engine::item_model::ItemVertex;
use crate::engine::mesh::Vertex;
use crate::engine::texture::FaceLayers;
use crate::logic::player_model::WALKING;

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct ActorVertex {
    pub position: [f32; 3],
    pub color: [f32; 3],
    /// Face normal, so actors can be lit by the same sun as the terrain
    /// instead of being flat-shaded slabs.
    pub normal: [f32; 3],
    /// Where on the player skin this corner reads, or `UNTEXTURED`.
    ///
    /// **Two kinds of geometry ride this pipeline**: a player, who wears
    /// a picture, and the block outline and its cracks, which are lit
    /// lines with no picture anywhere (see `logic::mining`). Rather than
    /// a second pipeline for sixty triangles, a coordinate outside the
    /// sheet means "no texture, use the colour" -- the branch is on a
    /// value that is uniform across any one draw's worth of triangles
    /// and costs nothing measurable.
    pub uv: [f32; 2],
    /// The light where this figure stands, as the terrain's light word
    /// (`mesh::pack_light`): sky and block light at the player's chest.
    ///
    /// **It was not here, and a player was lit as though standing in the
    /// open** -- `actor.wgsl` said so in as many words and added a quarter
    /// of full brightness so nobody went black in a cave. A figure is lit by
    /// the ground's own `shade_lit` now (`vs_actor` in shader.wgsl), and that
    /// needs what the ground has: a mine has no sky and a camp has a fire,
    /// and without this somebody standing in either glowed like noon.
    pub light: u32,
}

/// The texture coordinate that means "this triangle has no picture".
///
/// Negative rather than, say, a fourth component or a flag byte: the
/// sampler's coordinates are a fraction of the sheet and can never be
/// negative honestly, so there is no value this can collide with.
pub const UNTEXTURED: [f32; 2] = [-1.0, -1.0];

/// The light word of something standing under open sky with no fire near:
/// `pack_light(15, 0, 3, 0)`, written out because a `const` cannot call it.
///
/// What a figure's vertices carry until `build_actor_mesh_into` says where
/// the figure is, and what the block outline carries for good -- the outline
/// is not lit by it (see `outline_colour` in shader.wgsl).
pub const OPEN_AIR: u32 = 15 | (3 << 8);

/// The bits of `ActorVertex::light` above the light word, which carry the
/// skin's layer (`player_model::SKIN_LAYER_SHIFT`).
pub(crate) const SKIN_BITS: u32 = !((1 << crate::logic::player_model::SKIN_LAYER_SHIFT) - 1);

impl ActorVertex {
    /// One corner of something that carries no picture: an outline, a
    /// crack, anything `logic::mining` draws.
    pub fn flat(position: [f32; 3], color: [f32; 3], normal: [f32; 3]) -> Self {
        ActorVertex {
            position,
            color,
            normal,
            uv: UNTEXTURED,
            light: OPEN_AIR,
        }
    }

    pub const ATTRS: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![
        0 => Float32x3,
        1 => Float32x3,
        2 => Float32x3,
        3 => Float32x2,
        4 => Uint32,
    ];

    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<ActorVertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &Self::ATTRS,
        }
    }
}

/// How quickly a rider's place on a deck chases the latest snapshot: see
/// `ride`, the one thing here still eased this way.
const INTERP_RATE_PER_SEC: f32 = 12.0;

/// **How a figure is played back between snapshots, and on whose clock.**
///
/// "модель игрока рендерится будто в 30 фпс", twice. The first time the
/// figure chased the latest snapshot at a fixed rate and its legs and head
/// were read straight off each one as it came, so everything moved twenty
/// times a second; that became the snapshots *played back* a tick and a half
/// late, on the tick each was built on. Measured with one perfect snapshot a
/// tick, it was smooth -- and that is the one thing a real connection never
/// delivers.
///
/// The second time ("и старая проблема -- анимация работает будто в 30 фпс и
/// с задержками") was the wire itself. A client sends its place on the first
/// frame a twentieth of a second has gone by, so every 50 to 67 ms; the
/// server snapshots whatever it last heard every 50 ms on a clock of its own.
/// One tick in four or so carried nothing new and the next carried two
/// sends' worth, and a playback on the *tick* moved the figure at nothing and
/// then at twice its pace: standing still on 8 to 22 frames a second, steps
/// up to 2.4 times the mean, at sixty and at a hundred and forty-four
/// (`what_another_player_s_walk_looks_like_over_the_wire`).
///
/// Three ways were weighed:
///
/// * *Send the place every tick, on the server's clock.* Two clocks still,
///   and the client cannot see the server's.
/// * *Smooth the playback with a spring.* It rounds the lurch off and adds
///   its own lag on top of the playback's; a figure walking a corner still
///   surges, softly.
/// * **Play the samples back on the clock they were taken on (chosen).** The
///   transform carries its sender's own clock (`UpdateTransform::sequence`),
///   the server carries it on, brought onto its own clock
///   (`PlayerState::moved_at`), and a snapshot that repeats the last place
///   is recognised as a repeat and not as the player standing still for a
///   tick. A place the server set itself -- a seat, a horse, a correction --
///   is stamped with the tick, which is what the old playback assumed of all
///   of them.
///
/// Each figure keeps its own playback clock, because each is on its own
/// sender's rhythm: `PLAYBACK_MARGIN_MS` behind the newest sample plus the
/// longest gap between samples lately seen (`Timeline::gap`), so the next
/// sample has nearly always arrived before the clock reaches it.
const PLAYBACK_MARGIN_MS: f64 = 45.0;

/// The gap between samples assumed before any have been seen, and the most a
/// gap is believed to be: past it the sender was standing still, and the gap
/// is not a rhythm to wait for (`Timeline::sample`).
const NOMINAL_GAP_MS: f64 = 60.0;
const LONGEST_GAP_MS: f64 = 160.0;

/// How much of the gap between the playback clock and where it should be is
/// made up in a second: gently, so a snapshot read a frame late is not a
/// reason to jump a figure a frame forward.
const CATCH_UP_PER_SEC: f64 = 2.5;

/// How far a figure's playback may be off before it is set rather than
/// eased: a new session, a stall, a server that stopped sending, in ms.
const SNAP_MS: f64 = 400.0;

/// How many samples each figure keeps.
const HISTORY: usize = 10;

/// A server tick, until the handshake has said: the default rate.
const NOMINAL_TICK_SECONDS: f64 = 0.05;

/// Further than this between two samples, per tick between them, is not a
/// walk: a respawn, a teleport, somebody coming back into range.
const MAX_STRIDE: f32 = 3.0;

/// How far a mounted player's snapshot seat may be from the horse they are
/// put on, in blocks (`RemotePlayers::mount`).
const MOUNT_REACH: f64 = 2.0;

/// How long, after the playback has run past the newest sample, the legs keep
/// the pace they had, in ms: a late snapshot holds the body where it was and
/// lets the stride carry on, rather than stopping the legs dead for the
/// moment it takes to arrive and starting them again.
const STRIDE_CARRIES_MS: f64 = 150.0;

/// One snapshot of one player, kept to be played back.
#[derive(Clone, Copy, Debug)]
struct Sample {
    /// When it was true, in ms on the playback's clock (`Timeline`).
    at_ms: f64,
    at: glam::DVec3,
    yaw: f32,
    pitch: f32,
    on_ground: bool,
}

/// One figure's clock, and the samples on it.
#[derive(Clone, Debug, Default)]
struct Timeline {
    samples: VecDeque<Sample>,
    /// The moment drawn, in ms on the samples' clock.
    playback: Option<f64>,
    /// How far `playback` was from where it should be when the last sample
    /// arrived, less what has been made up since.
    behind: f64,
    /// The last stamp heard, raw, to unwrap the next against.
    last_raw: Option<u32>,
    /// The longest gap between samples lately seen, in ms, decaying.
    gap: f64,
    /// The pace between the last two samples drawn, held for a moment when
    /// the playback outruns the newest (`STRIDE_CARRIES_MS`).
    velocity: glam::DVec3,
}

impl Timeline {
    /// A sample's moment on this clock: its stamp unwrapped against the
    /// last, or the tick's moment where the server stamped nothing.
    fn moment(&mut self, moved_at: u32, tick: u64, tick_seconds: f64) -> f64 {
        if moved_at == 0 {
            return tick as f64 * tick_seconds * 1000.0;
        }
        let at = match (self.last_raw, self.samples.back()) {
            (Some(raw), Some(last)) => last.at_ms + f64::from(moved_at.wrapping_sub(raw) as i32),
            _ => f64::from(moved_at),
        };
        self.last_raw = Some(moved_at);
        at
    }

    /// A new sample. Returns whether it was new at all: a snapshot repeating
    /// the last place at the last moment is the server saying nothing has
    /// arrived since, not the player standing still for a tick.
    fn sample(&mut self, sample: Sample) -> bool {
        if let Some(last) = self.samples.back().copied() {
            if sample.at_ms <= last.at_ms {
                return false;
            }
            let gap = sample.at_ms - last.at_ms;
            if gap > LONGEST_GAP_MS {
                // **A standstill ended**: the last sample is from before the
                // player stood still, and the walk began just before this
                // one. Held there until a send's worth before it, or the
                // whole of a long wait would be spent walking a step.
                self.samples.push_back(Sample { at_ms: sample.at_ms - NOMINAL_GAP_MS, ..last });
            } else {
                self.gap = self.gap.max(gap);
            }
        }
        self.samples.push_back(sample);
        while self.samples.len() > HISTORY {
            self.samples.pop_front();
        }
        let delay = self.gap.max(NOMINAL_GAP_MS * 0.5) + PLAYBACK_MARGIN_MS;
        let wanted = sample.at_ms - delay;
        match self.playback {
            Some(playback) if (wanted - playback).abs() <= SNAP_MS => self.behind = wanted - playback,
            _ => {
                self.playback = Some(wanted);
                self.behind = 0.0;
            }
        }
        true
    }

    /// Start over at one sample: a jump, a posture taken, somebody new --
    /// the clock as far behind it as it would be behind any.
    fn restart(&mut self, sample: Sample) {
        self.samples.clear();
        self.samples.push_back(sample);
        self.playback = Some(sample.at_ms - (self.gap.max(NOMINAL_GAP_MS * 0.5) + PLAYBACK_MARGIN_MS));
        self.behind = 0.0;
        self.velocity = glam::DVec3::ZERO;
    }

    /// The clock on by `dt`, and the moment it reaches: where, facing how,
    /// moving how fast. **Held, not guessed, outside the samples it has.**
    fn advance(&mut self, dt: f32) -> Option<(Sample, glam::DVec3)> {
        let playback = self.playback.as_mut()?;
        let made_up = self.behind * (1.0 - (-CATCH_UP_PER_SEC * f64::from(dt)).exp());
        *playback += f64::from(dt) * 1000.0 + made_up;
        self.behind -= made_up;
        // The gap believed decays toward what the sender is doing now.
        self.gap = (self.gap - f64::from(dt) * 40.0).max(NOMINAL_GAP_MS * 0.5);
        let playback = *playback;
        while self.samples.len() > 1 && self.samples[1].at_ms <= playback {
            self.samples.pop_front();
        }
        let from = *self.samples.front()?;
        let Some(&to) = self.samples.get(1).filter(|_| playback > from.at_ms) else {
            // Past the newest: held there, the stride carrying on for a
            // moment at the pace it had.
            let late = playback - from.at_ms;
            let velocity = if late < STRIDE_CARRIES_MS { self.velocity } else { glam::DVec3::ZERO };
            return Some((from, velocity));
        };
        let span = (to.at_ms - from.at_ms).max(1e-3);
        let t = ((playback - from.at_ms) / span).clamp(0.0, 1.0);
        self.velocity = (to.at - from.at) / (span / 1000.0);
        let yaw = from.yaw + crate::logic::player_pose::shortest_turn(from.yaw, to.yaw) * t as f32;
        Some((
            Sample {
                at_ms: playback,
                at: from.at.lerp(to.at, t),
                yaw,
                pitch: from.pitch + (to.pitch - from.pitch) * t as f32,
                on_ground: if t < 0.5 { from.on_ground } else { to.on_ground },
            },
            self.velocity,
        ))
    }
}

/// Drop a player we haven't heard about for this long.
const STALE_AFTER: Duration = Duration::from_secs(3);

/// How many players `pose_for_a_photograph` should stand in front of the
/// camera, if any. Read once and remembered: the environment is a lock and
/// a string parse that has no business in a frame loop.
fn posed_players() -> Option<u32> {
    static POSED: std::sync::OnceLock<Option<u32>> = std::sync::OnceLock::new();
    *POSED.get_or_init(|| {
        std::env::var("PRIMITIVE_POSE_PLAYERS")
            .ok()
            .and_then(|raw| raw.trim().parse::<u32>().ok())
            // Capped, because a typo with an extra zero fills the horizon.
            .map(|count| count.clamp(1, 16))
    })
}

/// One number out of the environment, for the pose knobs above.
fn env_f32(name: &str) -> Option<f32> {
    std::env::var(name).ok().and_then(|raw| raw.trim().parse::<f32>().ok()).filter(|v| v.is_finite())
}

/// What the posed rank is wearing and carrying, by block name:
///
/// ```text
/// PRIMITIVE_POSE_WEARING=iron_helm,iron_cuirass,iron_greaves,iron_boots
/// PRIMITIVE_POSE_HOLDING=stone_pickaxe
/// ```
///
/// A name nothing answers to is ignored rather than fatal: a typo in an
/// environment variable is not worth a crash in a frame loop.
fn posed_outfit() -> Outfit {
    static OUTFIT: std::sync::OnceLock<Outfit> = std::sync::OnceLock::new();
    *OUTFIT.get_or_init(|| {
        let by_name = |name: &str| -> Option<primitive_shared::types::BlockId> {
            let name = name.trim();
            primitive_shared::types::ALL_BLOCK_IDS.iter().find(|(_, known)| *known == name).map(|&(id, _)| id)
        };
        let mut outfit = Outfit::BARE;
        for name in std::env::var("PRIMITIVE_POSE_WEARING").unwrap_or_default().split(',') {
            let Some(block) = by_name(name) else { continue };
            if let Some(slot) = primitive_shared::equipment::slot_of(block) {
                outfit.worn[slot.index()] = block;
            }
        }
        if let Some(block) = by_name(&std::env::var("PRIMITIVE_POSE_HOLDING").unwrap_or_default()) {
            outfit.holding = block;
        }
        outfit
    })
}

/// What the posed rank's hands are doing, from the environment, frozen at a
/// phase so a before and an after are the same picture:
///
/// ```text
/// PRIMITIVE_POSE_GESTURE=dig|strike|place|eat|drink|cast|mow
/// PRIMITIVE_POSE_PHASE=0.4      # how far into it, 0..1
/// ```
fn posed_arm() -> Option<Arm> {
    let phase = env_f32("PRIMITIVE_POSE_PHASE").unwrap_or(0.4).clamp(0.0, 1.0);
    Some(match std::env::var("PRIMITIVE_POSE_GESTURE").as_deref() {
        Ok("dig") => Arm::Chop { phase, raised: 1.0 },
        Ok("strike") => Arm::Swing(phase),
        Ok("place") => Arm::Place(phase),
        Ok("eat") => Arm::Eat(phase),
        Ok("drink") => Arm::Drink(phase),
        Ok("cast") => Arm::Cast(phase),
        Ok("mow") => Arm::Mow(phase),
        _ => return None,
    })
}

use crate::logic::player_pose::{Animator, Arm, Drive, Pose, Rig};

pub struct RemotePlayer {
    /// What we're actually drawing and colliding against this frame: the
    /// samples played back (`Timeline`).
    pub interpolated_pos: glam::DVec3,
    /// Where the server last said they are. Not drawn -- the figure is played
    /// back behind it -- but what a rider's place on a deck is found from.
    pub target_pos: glam::DVec3,
    /// Facing and look as drawn this frame.
    pub yaw: f32,
    pub pitch: f32,
    pub username: Option<String>,
    pub last_seen: Instant,
    /// Whether their feet were on something, as played back.
    pub on_ground: bool,
    /// What they have on and what is in their hand, as the last snapshot
    /// said: taken outright, because a helmet is on or it is not.
    pub outfit: Outfit,
    /// Standing, sitting, lying, swimming... as the last snapshot said.
    pub posture: primitive_shared::protocol::Posture,
    /// What their hands are doing, as the last snapshot said.
    pub gesture: primitive_shared::protocol::Gesture,
    /// How badly they are limping, and on which leg.
    pub limp: f32,
    pub limp_left: bool,
    /// Looking about with the body held still (`PlayerState::free_look`).
    pub free_look: bool,
    /// A shield up or a bow drawn, as the last snapshot said.
    pub arms: primitive_shared::protocol::Arms,
    /// Which skin they chose.
    pub skin: u8,
    /// **The body's clocks** -- the stride, the work, the one-off under way,
    /// the turn of the body toward the look -- stepped every frame from the
    /// frame's own time. See `player_pose::Animator`.
    animator: Animator,
    /// The body drawn this frame, moved from the last by no more than a
    /// frame may move it (`Animator::shown`).
    pub rig: Rig,
    /// A posed figure's fixed pose (`pose_for_a_photograph`), drawn as it is.
    posed: Option<Pose>,
    timeline: Timeline,
    /// **Which way a dead body lies**, fixed the moment they fell. A dead
    /// player's client still sends where it looks -- the death screen has a
    /// mouse -- and a body that turned to follow it would be a corpse
    /// looking about.
    laid_yaw: Option<f32>,
    /// **Their steps, eased as the player's own view is**
    /// (`physics::StepEase`). Played back between snapshots a twentieth
    /// of a second apart, a step up was a figure lifted half a block in
    /// three frames -- put on each tread rather than walking up it. Only
    /// what is drawn trails: `interpolated_pos` is still where they are,
    /// for the aim, the collisions and the deck.
    step: crate::logic::physics::StepEase,
    /// The height the last played-back sample put them at, before a deck
    /// or a saddle moved them (`ride`, `mount`): the step is read between
    /// two samples, so a rider carried by a horse is never eased.
    sampled_y: f64,
}

impl RemotePlayer {
    fn new(state: &PlayerState, target: glam::DVec3, username: Option<String>, now: Instant) -> Self {
        RemotePlayer {
            interpolated_pos: target,
            target_pos: target,
            yaw: state.yaw,
            pitch: state.pitch,
            username,
            last_seen: now,
            on_ground: state.on_ground,
            outfit: state.outfit,
            posture: state.posture,
            gesture: state.gesture,
            limp: f32::from(state.limp) / 255.0,
            limp_left: state.limp_left,
            free_look: state.free_look,
            arms: primitive_shared::protocol::Arms::from_wire(state.arms),
            skin: state.skin,
            animator: Animator::new(),
            rig: Rig::default(),
            posed: None,
            timeline: Timeline::default(),
            laid_yaw: None,
            step: crate::logic::physics::StepEase::default(),
            sampled_y: target.y,
        }
    }

    /// What is in their hand, as a block or nothing.
    fn held(&self) -> Option<primitive_shared::types::BlockId> {
        (self.outfit.holding != primitive_shared::types::BLOCK_AIR).then_some(self.outfit.holding)
    }

    /// One frame: the playback on, and the body's clocks with it.
    /// Where the figure is drawn: where they are, less the trail of a step
    /// still being eased (`step`).
    pub fn drawn_pos(&self) -> glam::DVec3 {
        self.interpolated_pos - glam::DVec3::Y * f64::from(self.step.lag())
    }

    fn follow(&mut self, dt: f32) {
        let mut velocity = glam::DVec3::ZERO;
        if let Some((sample, moving)) = self.timeline.advance(dt) {
            // Only a change of height made on the ground is a step: one in
            // the air is a jump or a fall, and is drawn as it happens.
            let rise = (sample.at.y - self.sampled_y) as f32;
            self.sampled_y = sample.at.y;
            if sample.on_ground && self.on_ground && rise.abs() <= 2.0 * primitive_shared::geometry::PLAYER_STEP_HEIGHT {
                self.step.feet_moved(rise);
            }
            self.interpolated_pos = sample.at;
            self.yaw = sample.yaw;
            self.pitch = sample.pitch;
            self.on_ground = sample.on_ground;
            velocity = moving;
        }
        if self.posed.is_some() {
            return;
        }
        let lying = self.posture == primitive_shared::protocol::Posture::Lying;
        let fallen = self.posture == primitive_shared::protocol::Posture::Fallen;
        if !fallen {
            self.laid_yaw = None;
        }
        // The way the body faced as it went down, and still: see `laid_yaw`.
        let laid = fallen.then(|| *self.laid_yaw.get_or_insert_with(|| self.animator.pose().yaw));
        if laid.is_some() {
            velocity = glam::DVec3::ZERO;
        }
        let drive = Drive {
            // A sleeper's snapshot yaw is the way their head lies along the
            // bed, and the lying figure's head is laid out behind it -- see
            // `player_model::Figure` -- so it is turned half round.
            look_yaw: laid.unwrap_or(if lying { self.yaw + std::f32::consts::PI } else { self.yaw }),
            pitch: if fallen { 0.0 } else { self.pitch },
            velocity: glam::Vec2::new(velocity.x as f32, velocity.z as f32),
            rise: velocity.y as f32,
            on_ground: self.on_ground,
            posture: self.posture,
            outfit: self.outfit,
            working: self.gesture.digging,
            guard: self.arms.guard,
            shield: self.arms.shield(),
            draw: self.arms.draw,
            limp: self.limp,
            limp_left: self.limp_left,
            // **Down at the work when it is at their feet**: digging with the
            // look steeply down is crouching to it, which is what somebody
            // working at a turf or a plant does. The game has no crouch key,
            // so this is the one crouch a watcher can be shown.
            crouch: self.gesture.digging && self.pitch < -0.95,
            skin: self.skin,
            // Nobody measures the ground under another player's feet: they
            // stand where their collider does.
            ground: [0.0; 2],
            free_look: self.free_look,
            steer: None,
        };
        self.animator.step(dt, &drive);
        self.rig = self.animator.shown(dt);
        self.step.settle(dt);
    }

    /// What the model needs to know, out of what the network knows: the
    /// body's moment from its clocks, and what the last snapshot said they
    /// have on and how they hold themselves -- taken outright, so a helmet put
    /// on is on the next frame drawn and not the next frame stepped.
    pub fn pose(&self) -> Pose {
        if let Some(posed) = self.posed {
            return posed;
        }
        Pose {
            outfit: self.outfit,
            posture: self.posture,
            skin: self.skin,
            limp: self.limp,
            limp_left: self.limp_left,
            ..self.animator.pose()
        }
    }
}

#[derive(Default)]
pub struct RemotePlayers {
    players: HashMap<PlayerId, RemotePlayer>,
    names: HashMap<PlayerId, String>,
    /// Who is standing on a raft, and where on its deck, eased. See `ride`.
    riding: HashMap<PlayerId, (primitive_shared::protocol::EntityId, [f32; 3])>,
    /// The newest tick a snapshot has been applied for. One at or before it
    /// is a duplicate or was overtaken, and is dropped.
    newest_tick: Option<u64>,
    /// How long a server tick is, out of the handshake.
    tick_seconds: Option<f64>,
    /// The player's *own* gesture count, as the last snapshot carried it,
    /// and the one-off it last moved on for that nobody has taken yet: the
    /// first-person hand's way of knowing a mouthful went down. See
    /// `take_own_gesture`.
    own_count: Option<u8>,
    own_pending: Option<primitive_shared::protocol::Action>,
    /// **The player's own line, as everybody else is told it**
    /// (`ServerMessage::YourFigure`): what they wear and hold, their skin,
    /// their posture, their limp. The first-person body (`logic::own_body`)
    /// is dressed and posed from this rather than from the client's own
    /// pack, so the body the player looks down at is the body the others
    /// see -- and the skin is the server's to give, so there is nowhere
    /// else to have it from.
    own_state: Option<PlayerState>,
    /// **Every body this client watched somebody die into**, by its cell: the
    /// figure as it lay when they went (where, how, in what skin), so the body
    /// left behind when they get up again is the one that fell and not a
    /// stranger on its side in the first skin (`player_model::append_lying`).
    /// Kept by `keep_the_dead`; a body nobody here saw fall is drawn the old
    /// way, because there is nothing else to draw it from -- the cell carries
    /// no skin and no turn.
    laid: HashMap<(i32, i32, i32), Laid>,
}

/// A dead player's figure, remembered on the cell of their body. See
/// `RemotePlayers::laid`.
#[derive(Debug, Clone, Copy)]
struct Laid {
    skin: u8,
    /// Where the figure lay and how, if it was somebody else's -- the
    /// player's own has no figure here to remember (`logic::own_body`).
    figure: Option<(glam::DVec3, Pose, Rig)>,
}

/// How far above or below a dead player's feet their body may lie
/// (`primitive_server::corpse_cell`): two under and three over.
const BODY_BELOW: i32 = 2;
const BODY_ABOVE: i32 = 3;

/// The cell of the body lying in the column of `feet`, if there is one.
fn body_under(chunks: &crate::logic::chunk_manager::ChunkManager, feet: glam::DVec3) -> Option<crate::logic::chunk_manager::Body> {
    let (fx, fy, fz) = (feet.x.floor() as i32, feet.y.floor() as i32, feet.z.floor() as i32);
    if !chunks.body_in_column(fx, fz, fy - BODY_BELOW, fy + BODY_ABOVE) {
        return None;
    }
    chunks.bodies().find(|body| {
        let (x, y, z) = body.cell;
        x == fx && z == fz && (fy - BODY_BELOW..=fy + BODY_ABOVE).contains(&y)
    })
}

impl RemotePlayers {
    /// **Remembers how the dead lie**, once a frame, while they are there to
    /// be seen: each dead player over a body has their figure kept on its
    /// cell, and the player's own skin is kept on theirs. Forgets every body
    /// that is no longer in the world -- emptied, rotted to bones, or out of
    /// the loaded chunks. See `laid`.
    pub fn keep_the_dead(&mut self, chunks: &crate::logic::chunk_manager::ChunkManager) {
        for player in self.players.values() {
            if player.posture != Posture::Fallen {
                continue;
            }
            if let Some(body) = body_under(chunks, player.interpolated_pos) {
                let mut pose = player.pose();
                pose.outfit.worn = body.worn;
                let figure = Some((player.interpolated_pos, pose, player.rig));
                self.laid.insert(body.cell, Laid { skin: player.skin, figure });
            }
        }
        if let Some(own) = self.own_state.filter(|own| own.posture == Posture::Fallen) {
            if let Some(body) = body_under(chunks, glam::DVec3::new(own.x, own.y, own.z)) {
                self.laid.entry(body.cell).or_insert(Laid { skin: own.skin, figure: None }).skin = own.skin;
            }
        }
        if !self.laid.is_empty() {
            let bodies: std::collections::HashSet<_> = chunks.bodies().map(|body| body.cell).collect();
            self.laid.retain(|cell, _| bodies.contains(cell));
        }
    }

    /// Puts everyone standing on a raft onto the raft as it is drawn.
    ///
    /// **After `tick`, and it overrules it for riders.** A rider's place
    /// *on the deck* is what the snapshot says (`riding::deck_place`), and
    /// that place is eased instead -- so walking across a deck is smooth and
    /// standing still on one is still -- and put onto the deck being drawn.
    pub fn ride(&mut self, decks: &[crate::logic::riding::RaftPose], dt: f32) {
        let ease = (INTERP_RATE_PER_SEC * dt).clamp(0.0, 1.0);
        for (id, player) in self.players.iter_mut() {
            let Some((raft, place)) = crate::logic::riding::deck_place(player.target_pos, decks) else {
                self.riding.remove(id);
                continue;
            };
            let eased = match self.riding.get(id) {
                // A step of a block or more between snapshots is not a walk
                // across the deck; it is a player who has just boarded.
                Some(&(was_on, was)) if was_on == raft && (0..3).all(|a| (was[a] - place[a]).abs() < 1.0) => {
                    [0, 1, 2].map(|a| was[a] + (place[a] - was[a]) * ease)
                }
                _ => place,
            };
            self.riding.insert(*id, (raft, eased));
            if let Some(pose) = decks.iter().find(|pose| pose.id == raft) {
                player.interpolated_pos = glam::DVec3::from(pose.now.world_of(eased));
            }
        }
    }

    /// Puts everyone on horseback onto the saddle of the horse as it is drawn
    /// (`Entities::ridden_horses`): their feet `horse::RIDER_LIFT` over its
    /// feet, facing its way. After `tick`, overruling it for riders: the
    /// server already put the rider on the horse, so only which horse is
    /// left to find -- the nearest with somebody on it, within `MOUNT_REACH`.
    pub fn mount(&mut self, horses: &[(glam::DVec3, f32)]) {
        let lift = glam::DVec3::Y * f64::from(primitive_shared::horse::RIDER_LIFT);
        for player in self.players.values_mut() {
            if player.posture != primitive_shared::protocol::Posture::Mounted {
                continue;
            }
            let under = player.target_pos - lift;
            let nearest = horses
                .iter()
                .map(|&(feet, yaw)| (feet.distance(under), feet, yaw))
                .filter(|&(apart, _, _)| apart < MOUNT_REACH)
                .min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((_, feet, yaw)) = nearest {
                player.interpolated_pos = feet + lift;
                player.yaw = yaw;
            }
        }
    }

    /// Records how fast the server this session is connected to ticks, out
    /// of the handshake. A rate that is not a sane positive number is
    /// ignored rather than believed.
    pub fn set_tick_rate(&mut self, hz: f32) {
        if hz.is_finite() && hz > 0.0 {
            self.tick_seconds = Some((1.0 / hz as f64).clamp(0.001, 1.0));
        }
    }

    /// Applies one tick's worth of server truth: the snapshot built on
    /// server tick `tick`.
    ///
    /// **On the moment each place was true, not on the clock it was read
    /// at**: the client drains its whole queue in one frame, so two snapshots
    /// sent a twentieth of a second apart can be read a microsecond apart.
    pub fn apply_snapshot(&mut self, tick: u64, states: &[PlayerState], my_id: Option<PlayerId>) {
        if self.newest_tick.is_some_and(|newest| tick <= newest) {
            return;
        }
        self.newest_tick = Some(tick);
        let tick_seconds = self.tick_seconds.unwrap_or(NOMINAL_TICK_SECONDS);
        let now = Instant::now();
        for state in states {
            if Some(state.id) == my_id {
                // Not the first snapshot: a count already standing when the
                // session began is a gesture made before anybody here could
                // see it.
                if self.own_count.is_some_and(|count| count != state.gesture.count)
                    && state.gesture.last != primitive_shared::protocol::Action::Nothing
                {
                    self.own_pending = Some(state.gesture.last);
                }
                self.own_count = Some(state.gesture.count);
                continue;
            }
            let target = glam::DVec3::new(state.x, state.y, state.z);
            match self.players.get_mut(&state.id) {
                Some(p) => {
                    let at_ms = p.timeline.moment(state.moved_at, tick, tick_seconds);
                    let sample = Sample { at_ms, at: target, yaw: state.yaw, pitch: state.pitch, on_ground: state.on_ground };
                    let last = p.timeline.samples.back().copied();
                    // **A jump is not a walk, and lying down is not either.**
                    // Both start the figure over where the snapshot puts it:
                    // a respawn slid across the world is worse than a figure
                    // that is simply there. Into the water and out of it is
                    // not a jump: a wader crosses the line back and forth.
                    let swam = |posture| matches!(posture, Posture::Standing | Posture::Swimming);
                    let restart = (p.posture != state.posture && !(swam(p.posture) && swam(state.posture)))
                        || last.is_none_or(|s| {
                            let ticks = ((at_ms - s.at_ms) / (tick_seconds * 1000.0)).clamp(1.0, 20.0) as f32;
                            (target - s.at).length() > f64::from(MAX_STRIDE * ticks)
                        });
                    if restart {
                        p.timeline.restart(sample);
                        p.interpolated_pos = target;
                        p.yaw = state.yaw;
                        p.pitch = state.pitch;
                        p.on_ground = state.on_ground;
                    } else {
                        p.timeline.sample(sample);
                    }
                    p.target_pos = target;
                    p.outfit = state.outfit;
                    p.posture = state.posture;
                    p.limp = f32::from(state.limp) / 255.0;
                    p.limp_left = state.limp_left;
                    p.free_look = state.free_look;
                    p.arms = primitive_shared::protocol::Arms::from_wire(state.arms);
                    p.skin = state.skin;
                    // A new one-off, from its beginning. Not on the first
                    // snapshot of somebody: a count already standing when they
                    // came into view is a blow struck before anybody here could
                    // see it.
                    if state.gesture.count != p.gesture.count && state.gesture.last != primitive_shared::protocol::Action::Nothing {
                        let held = p.held();
                        p.animator.begin(state.gesture.last, held);
                    }
                    p.gesture = state.gesture;
                    p.last_seen = now;
                }
                None => {
                    let mut player = RemotePlayer::new(state, target, self.names.get(&state.id).cloned(), now);
                    let at_ms = player.timeline.moment(state.moved_at, tick, tick_seconds);
                    player.timeline.restart(Sample { at_ms, at: target, yaw: state.yaw, pitch: state.pitch, on_ground: state.on_ground });
                    self.players.insert(state.id, player);
                }
            }
        }
    }

    /// A one-off the server has confirmed the local player made since this
    /// was last asked, for the first-person hand to act out.
    pub fn take_own_gesture(&mut self) -> Option<primitive_shared::protocol::Action> {
        self.own_pending.take()
    }

    /// What the server last said everybody sees of the player themselves,
    /// or nothing before it has. See `own_state`.
    pub fn own_state(&self) -> Option<&PlayerState> {
        self.own_state.as_ref()
    }

    pub fn set_own_state(&mut self, state: PlayerState) {
        self.own_state = Some(state);
    }

    pub fn on_join(&mut self, id: PlayerId, username: String) {
        if let Some(player) = self.players.get_mut(&id) {
            player.username = Some(username.clone());
        }
        self.names.insert(id, username);
    }

    pub fn remove(&mut self, id: PlayerId) {
        self.players.remove(&id);
        self.names.remove(&id);
    }

    pub fn name_of(&self, id: PlayerId) -> Option<&str> {
        self.names.get(&id).map(|s| s.as_str())
    }

    /// Plays everybody on by one frame and forgets anyone who's gone quiet.
    pub fn tick(&mut self, dt: f32) {
        let dt = dt.max(0.0);
        let now = Instant::now();
        for p in self.players.values_mut() {
            p.follow(dt);
        }
        self.players.retain(|_, p| now.duration_since(p.last_seen) < STALE_AFTER);
    }

    /// **A rank of players standing in front of the camera, so the model
    /// can be photographed without a second person.**
    ///
    /// A player model is the one thing nobody can see in singleplayer, so
    /// checking a change to it meant two clients and a hand on each mouse --
    /// which is the situation this repository's rule covers: when something
    /// is only reachable by hand, the fix is the missing hook.
    ///
    /// ```text
    /// PRIMITIVE_POSE_PLAYERS=4     # four of them, each turned a quarter further
    /// PRIMITIVE_POSE_SPEED=0       # ...standing rather than walking
    /// PRIMITIVE_POSE_STRIDE=0.25   # ...all at one point in the stride
    /// PRIMITIVE_POSE_SKIN=3        # ...in one skin (else one each)
    /// ```
    ///
    /// **Every pose is fixed rather than running**, so a before-and-after
    /// pair of shots differs only by the change. Refreshed every frame
    /// because `tick` drops anyone who has gone quiet.
    pub fn pose_for_a_photograph(&mut self, feet: Vec3, camera_yaw: f32) {
        let Some(count) = posed_players() else {
            return;
        };
        const DISTANCE: f32 = 4.0;
        const SPACING: f32 = 1.4;
        let (sin, cos) = camera_yaw.sin_cos();
        let forward = Vec3::new(cos, 0.0, sin);
        let across = Vec3::new(-sin, 0.0, cos);
        let speed = env_f32("PRIMITIVE_POSE_SPEED").unwrap_or(WALKING);
        let now = Instant::now();
        for index in 0..count {
            let offset = (index as f32 - (count as f32 - 1.0) * 0.5) * SPACING;
            let at = feet + forward * DISTANCE + across * offset;
            // A quarter turn further round for each: the front, both profiles
            // and the back in one frame.
            let yaw = camera_yaw + std::f32::consts::PI + index as f32 * std::f32::consts::FRAC_PI_2;
            let phase = env_f32("PRIMITIVE_POSE_STRIDE").unwrap_or(index as f32 / count.max(1) as f32);
            let posture = match std::env::var("PRIMITIVE_POSE_POSTURE").as_deref() {
                Ok("sitting") => Posture::Sitting,
                Ok("lying") => Posture::Lying,
                Ok("mounted") => Posture::Mounted,
                Ok("swimming") => Posture::Swimming,
                Ok("crawling") => Posture::Crawling,
                _ => Posture::Standing,
            };
            let outfit = posed_outfit();
            let skin = env_f32("PRIMITIVE_POSE_SKIN").map_or(index as u8, |skin| skin as u8);
            let pose = Pose {
                yaw: if posture == Posture::Lying { yaw + std::f32::consts::PI } else { yaw },
                phase,
                speed,
                outfit,
                posture,
                arm: posed_arm(),
                heft: crate::logic::hand::heft((outfit.holding != primitive_shared::types::BLOCK_AIR).then_some(outfit.holding)),
                skin,
                ..Pose::default()
            };
            let state = PlayerState {
                id: PlayerId::MAX - index as u64,
                x: f64::from(at.x),
                y: f64::from(at.y),
                z: f64::from(at.z),
                yaw,
                pitch: 0.0,
                on_ground: true,
                outfit,
                posture,
                gesture: Default::default(),
                limp: 0,
                limp_left: false,
                arms: 0,
                moved_at: 0,
                skin,
                free_look: false,
            };
            let mut posed = RemotePlayer::new(&state, at.as_dvec3(), Some(format!("pose{index}")), now);
            posed.rig = crate::logic::player_pose::rig(&pose);
            posed.posed = Some(pose);
            // Counting down from the top of the range: a real id comes from
            // the server and starts at one, so these cannot collide.
            self.players.insert(PlayerId::MAX - index as u64, posed);
        }
    }

    /// Where everyone who can be walked into is: not a sleeper, the dead or
    /// the downed -- a body lying on the ground is not an upright box.
    pub fn iter_positions(&self) -> impl Iterator<Item = glam::DVec3> + '_ {
        self.players
            .values()
            .filter(|p| !matches!(p.posture, Posture::Lying | Posture::Fallen | Posture::Crawling))
            .map(|p| p.interpolated_pos)
    }

    /// Whether this player is on the ground and not yet dead -- the one a
    /// right click can help up (`ClientMessage::HelpUp`).
    pub fn is_down(&self, id: PlayerId) -> bool {
        self.players.get(&id).is_some_and(|p| p.posture == Posture::Crawling)
    }

    /// Everyone, whole.
    pub fn iter(&self) -> impl Iterator<Item = &RemotePlayer> + '_ {
        self.players.values()
    }

    /// Who is under the crosshair, and how far off: the nearest one the ray
    /// reaches, drawn against the *played-back* position, because the
    /// crosshair has to agree with what is on screen.
    pub fn aimed_at(&self, eye: glam::DVec3, dir: Vec3, range: f32) -> Option<(PlayerId, f32)> {
        self.players
            .iter()
            // A dead player cannot be struck -- the server refuses it.
            .filter(|(_, player)| player.posture != Posture::Fallen)
            .filter_map(|(&id, player)| {
                primitive_shared::geometry::ray_hits_player(eye.into(), (dir.x, dir.y, dir.z), player.interpolated_pos.into(), range)
                    .map(|distance| (id, distance))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// Somebody was struck (`ServerMessage::Flinch`): their figure jerks the
    /// part away. A blow the shield took rocks the shield arm instead.
    pub fn flinch(&mut self, id: PlayerId, part: primitive_shared::injury::Part, blocked: bool) {
        if let Some(player) = self.players.get_mut(&id) {
            let part = if blocked { primitive_shared::injury::Part::LeftArm } else { part };
            player.animator.flinch(part);
        }
    }

    /// Whether nobody is drawn at all.
    pub fn is_empty(&self) -> bool {
        self.players.is_empty()
    }

    pub fn len(&self) -> usize {
        self.players.len()
    }
}

/// One combined mesh for every remote player's hitbox, in a single
/// vertex/index buffer -- cheap enough to rebuild every frame at the
/// player counts a single client can actually see.
#[cfg(test)]
pub fn build_actor_mesh(players: &RemotePlayers) -> (Vec<ActorVertex>, Vec<u32>) {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    build_actor_mesh_into(players, None, Vec3::ZERO, &LightMap::new(), &mut vertices, &mut indices);
    (vertices, indices)
}

/// How far above the feet a figure's light is taken: the chest, so that
/// `entities::sampled_light`'s pair of cells is the two a standing player
/// fills.
const CHEST: f32 = 0.9;

/// The same mesh, appended to buffers the caller keeps.
///
/// Rebuilt every frame because the players move every frame; reusing the
/// storage means it does not also allocate every frame.
///
/// **What a player looks like is not decided here.** The shape, the
/// skin and the gait are a table in `logic::player_model`; this file
/// owns what the *network* knows -- where somebody is, which way they
/// face, how far they have walked -- and hands it over. The two used to
/// be one function, and the result was a model nobody could edit
/// without reading interpolation code.
///
/// `light` is the world's light map: a figure is lit where it stands, the
/// way an animal is -- see `ActorVertex::light`.
pub fn build_actor_mesh_into(
    players: &RemotePlayers,
    chunks: Option<&crate::logic::chunk_manager::ChunkManager>,
    origin: Vec3,
    light: &LightMap,
    vertices: &mut Vec<ActorVertex>,
    indices: &mut Vec<u32>,
) {
    let lit = |at: glam::DVec3| {
        let (sky, block) = crate::logic::entities::sampled_light(at, light);
        crate::engine::mesh::pack_light(sky, block, 3, 0)
    };
    // Every body lying in the loaded world, in the skin and the clothes of
    // the player it was. See `player_model::append_lying` for why a body is
    // drawn here and not in the chunk mesh.
    //
    // **A body somebody is lying dead over is that somebody's figure**, drawn
    // in the loop below in their own skin, in the pose their death eased into
    // out of whatever they were doing (`player_pose`'s `Fallen`), and wearing
    // what the body wears -- a dead player's own line has nothing on any
    // more, it is all in the body. Once they have got up again, the body
    // keeps that figure for as long as this client remembers it (`laid`).
    // Only a body nobody here saw fall is the old one: on its side, turned by
    // the cell's hash so the cracks of `mining` still land on it.
    let dead_over = |cell: (i32, i32, i32)| {
        players.iter().any(|p| {
            p.posture == Posture::Fallen
                && chunks.and_then(|chunks| body_under(chunks, p.interpolated_pos)).is_some_and(|body| body.cell == cell)
        })
    };
    for body in chunks.into_iter().flat_map(|chunks| chunks.bodies()) {
        if dead_over(body.cell) {
            continue;
        }
        let (x, y, z) = body.cell;
        let first = vertices.len();
        let laid = players.laid.get(&body.cell);
        if let Some((feet, pose, rig)) = laid.and_then(|laid| laid.figure) {
            let pose = Pose { outfit: Outfit { worn: body.worn, ..pose.outfit }, ..pose };
            crate::logic::player_model::append_rigged(&pose, &rig, (feet - origin.as_dvec3()).as_vec3(), [1.0, 1.0, 1.0], vertices, indices);
            let word = lit(feet + glam::DVec3::Y * 0.3);
            for vertex in &mut vertices[first..] {
                vertex.light = word | (vertex.light & SKIN_BITS);
            }
            continue;
        }
        let ground = Vec3::new(x as f32 + 0.5, y as f32, z as f32 + 0.5);
        // **In the skin of the player whose body it is**: remembered from
        // when they lay in it, or the first skin for a body nobody here saw
        // -- the cell itself carries none, and a skin saved with the corpse
        // is a change to the world's file, for a body somebody walks past
        // once. The player's own counts: their line is not among `players`,
        // and their own body wore the first skin while they lay dead in it.
        let skin = laid.map_or(0, |laid| laid.skin);
        crate::logic::player_model::append_lying(
            ground - origin,
            crate::logic::animal_model::carcass_yaw(x, y, z),
            &body.worn,
            skin,
            vertices,
            indices,
        );
        let word = lit(glam::DVec3::new(f64::from(x) + 0.5, f64::from(y) + 0.3, f64::from(z) + 0.5));
        for vertex in &mut vertices[first..] {
            vertex.light = word | (vertex.light & SKIN_BITS);
        }
    }
    for player in players.iter() {
        let first = vertices.len();
        let fallen = player.posture == Posture::Fallen;
        // A body on the ground is lit where it lies, not a metre over it.
        let word = lit(player.drawn_pos() + glam::DVec3::Y * f64::from(if fallen { 0.3 } else { CHEST }));
        let mut pose = player.pose();
        if fallen {
            // **Dead, and drawn once, as themselves.** The body their death
            // left lies in their own column (`corpse_cell` on the server) and
            // is not drawn above (`dead_over`); this figure is it, in the
            // clothes the body has on.
            if let Some(body) = chunks.and_then(|chunks| body_under(chunks, player.interpolated_pos)) {
                pose.outfit.worn = body.worn;
            }
        }
        crate::logic::player_model::append_rigged(
            &pose,
            &player.rig,
            (player.drawn_pos() - origin.as_dvec3()).as_vec3(),
            // White: the skin is drawn as it should look, and a tint is
            // a multiplier.
            [1.0, 1.0, 1.0],
            vertices,
            indices,
        );
        // Written after the figure is built rather than threaded through it:
        // the model is a table of boxes that knows nothing of the world, and
        // one light for a whole figure is what an animal gets too. The skin's
        // layer above the light is the model's, and kept.
        for vertex in &mut vertices[first..] {
            vertex.light = word | (vertex.light & SKIN_BITS);
        }
    }
}

/// What everybody nearby is carrying, appended to the meshes the world
/// is drawn with.
///
/// **Not part of `build_actor_mesh_into`, and the reason is the
/// pipeline.** The actor pass samples one 64x32 player skin and nothing
/// else -- see `vs_actor` in `engine/shader.wgsl` -- so it has no way to put the
/// picture of a pickaxe on anything. A carried thing therefore rides
/// exactly where a dropped one does: a sprite with a thickness in the
/// item pass, or a cube in the terrain pass, both of which already
/// address the block atlas and are already lit and fogged by the world.
///
/// The alternative -- widening the actor pipeline to reach the atlas as
/// well -- was rejected because it makes one shader answer two questions
/// about which texture a vertex means, to save a function call.
#[allow(clippy::too_many_arguments)]
pub fn build_held_items_into(
    players: &RemotePlayers,
    origin: Vec3,
    layers: &FaceLayers,
    light: &LightMap,
    models: Option<&crate::engine::texture::TextureManager>,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    item_vertices: &mut Vec<ItemVertex>,
    item_indices: &mut Vec<u32>,
) {
    for player in players.iter() {
        crate::logic::player_model::append_held_rigged(
            &player.pose(),
            &player.rig,
            // The world position, not the one measured from the render
            // origin: the hand's light is sampled where the hand
            // actually is, and `append_held` does the subtraction
            // itself for the geometry.
            player.drawn_pos(),
            origin,
            layers,
            light,
            models,
            vertices,
            indices,
            item_vertices,
            item_indices,
        );
        // ...and a shield held up in the other hand.
        crate::logic::player_model::append_shield(
            &player.pose(),
            &player.rig,
            player.drawn_pos(),
            origin,
            layers,
            light,
            models,
            item_vertices,
            item_indices,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **Somebody walking a long way out is drawn walking, not stepping.**
    /// The other player's feet were an `f32` from the snapshot on, so a player
    /// ten million blocks out was drawn a whole block at a time and a million
    /// out on a grid of sixteenths. The same snapshots, played back to the
    /// same moment, have to put the figure the same distance along -- and its
    /// mesh, measured from an origin a few blocks off, has to be the same mesh.
    #[test]
    fn a_player_far_from_zero_is_played_back_and_drawn_as_at_home() {
        let run = |base: glam::DVec3| {
            let mut players = RemotePlayers::default();
            for tick in 0..6u64 {
                let x = base.x + 0.3 + tick as f64 * 0.137;
                players.apply_snapshot(tick + 1, &[PlayerState { x, y: base.y + 30.0, z: base.z + 0.61, ..state(7, 0.0) }], None);
                players.tick(0.021);
            }
            let feet = players.iter().next().expect("the player").interpolated_pos - base;
            let origin = (base + glam::DVec3::new(2.0, 28.0, -1.0)).as_vec3();
            let (mut vertices, mut indices) = (Vec::new(), Vec::new());
            build_actor_mesh_into(&players, None, origin, &LightMap::new(), &mut vertices, &mut indices);
            (feet, vertices.iter().map(|v| Vec3::from(v.position)).collect::<Vec<_>>())
        };
        let (home_feet, home) = run(glam::DVec3::ZERO);
        assert!(home_feet.x > 0.3, "the figure at home never moved: {home_feet}");
        for base in [glam::DVec3::new(1_000_000.0, 0.0, 1_000_000.0), glam::DVec3::new(-10_000_000.0, 0.0, -10_000_000.0)] {
            let (feet, far) = run(base);
            assert!((feet - home_feet).abs().max_element() < 1e-6, "played back to {feet} out at {base}, {home_feet} at home");
            assert_eq!(far.len(), home.len());
            for (i, (a, b)) in home.iter().zip(&far).enumerate() {
                assert!((*a - *b).abs().max_element() < 1e-5, "vertex {i} at {base}: {a} at home and {b} out there");
            }
        }
    }

    fn state(id: PlayerId, x: f32) -> PlayerState {
        PlayerState {
            id,
            x: f64::from(x),
            y: 30.0,
            z: 0.0,
            yaw: 0.0,
            pitch: 0.0,
            on_ground: true,
            outfit: Outfit::BARE,
            posture: primitive_shared::protocol::Posture::Standing,
            gesture: primitive_shared::protocol::Gesture::default(),
            limp: 0,
            limp_left: false,
            arms: 0, moved_at: 0, skin: 0, free_look: false,
        }
    }

    /// **A figure is lit by where it stands.** The actor shader used to light
    /// every player as though standing in the open, and added a quarter of
    /// full brightness besides, so somebody down a mine glowed like noon
    /// beside walls lit by nothing. Lit by the ground's `shade_lit` now, a
    /// figure needs the ground's light: every corner of one standing in a
    /// sealed pocket of rock says there is no sky, and every corner of one
    /// in the open says there is all of it.
    #[test]
    fn a_figure_is_lit_by_the_place_it_stands_in_and_not_by_open_sky() {
        use primitive_shared::types::{Chunk, ChunkPos, BLOCK_AIR, BLOCK_STONE, CHUNK_VOLUME};
        assert_eq!(OPEN_AIR, crate::engine::mesh::pack_light(15, 0, 3, 0));
        let pos = ChunkPos::new(0, 0);
        let mut blocks = vec![BLOCK_STONE; CHUNK_VOLUME];
        for x in 7..=9 {
            for y in 29..=32 {
                for z in 7..=9 {
                    blocks[Chunk::index(x, y, z)] = BLOCK_AIR;
                }
            }
        }
        let mut chunks = crate::logic::chunk_manager::ChunkManager::new(4);
        chunks.insert(Chunk { pos, blocks });
        let mut sealed = LightMap::new();
        sealed.load_chunk(&chunks, pos);

        let mut players = RemotePlayers::default();
        players.apply_snapshot(1, &[PlayerState { x: 8.5, y: 29.0, z: 8.5, ..state(7, 0.0) }], None);
        for (light, sky) in [(&sealed, 0), (&LightMap::new(), 15)] {
            let (mut vertices, mut indices) = (Vec::new(), Vec::new());
            build_actor_mesh_into(&players, None, Vec3::ZERO, light, &mut vertices, &mut indices);
            assert!(!vertices.is_empty());
            for vertex in &vertices {
                assert_eq!(vertex.light & 15, sky, "a corner of the figure carries sky {}", vertex.light & 15);
            }
        }
    }

    #[test]
    fn everything_a_snapshot_says_about_somebody_reaches_the_pose_they_are_drawn_from() {
        // **The check nobody was doing.** `PlayerState` grew a field at a
        // time -- what they have on, what their hands are doing, whether they
        // are sitting, lying, dead or swimming, and now how badly they are
        // walking -- and every one of those was added because it had been
        // known to the server and invisible to everybody else. This is the
        // test that says the next one will not be: it sets each of them to
        // something that is not the default and asks the pose.
        let mut players = RemotePlayers::default();
        players.set_tick_rate(20.0);
        let mut worn = Outfit::BARE;
        worn.holding = primitive_shared::types::BLOCK_STONE;
        worn.worn[primitive_shared::equipment::Slot::Chest.index()] =
            primitive_shared::types::BLOCK_LEATHER_TUNIC;
        let said = PlayerState {
            yaw: 0.9,
            pitch: -0.4,
            on_ground: false,
            outfit: worn,
            posture: primitive_shared::protocol::Posture::Sitting,
            gesture: primitive_shared::protocol::Gesture {
                digging: true,
                ..primitive_shared::protocol::Gesture::default()
            },
            limp: 170,
            limp_left: true,
            ..state(7, 0.0)
        };
        players.apply_snapshot(1, &[said], None);
        // One frame, so the digging arm has begun to come up: it is eased
        // rather than snapped (see `dig_raise`).
        players.tick(0.1);
        let pose = players.players.get(&7).expect("the player").pose();
        assert_eq!(pose.outfit, worn, "what they have on never reached the model");
        assert_eq!(pose.posture, primitive_shared::protocol::Posture::Sitting, "they were drawn standing");
        // (Off the ground is a standing figure's: see
        // `a_player_off_the_ground_is_drawn_in_the_air`.)
        assert!((pose.pitch - (-0.4)).abs() < 1e-6, "they were drawn looking somewhere else");
        assert!(
            matches!(pose.arm, Some(crate::logic::player_model::Arm::Chop { .. })),
            "somebody swinging at a block was drawn with their arm down"
        );
        assert!(
            (pose.limp - 170.0 / 255.0).abs() < 0.01,
            "the limp on the wire arrived as {:.2}",
            pose.limp
        );
        assert!(pose.limp_left, "a broken left leg arrived as a limp on the right");
        // ...and a sound player is a sound pose, so the field cannot be a
        // constant that happens to look right.
        players.apply_snapshot(2, &[PlayerState { limp: 0, ..state(7, 0.0) }], None);
        assert_eq!(players.players.get(&7).expect("the player").pose().limp, 0.0);
        // ...and the side follows the snapshot back to the right.
        players.apply_snapshot(3, &[PlayerState { limp: 170, limp_left: false, ..state(7, 0.0) }], None);
        assert!(!players.players.get(&7).expect("the player").pose().limp_left, "the left stuck");
    }

    /// **A remote player breaking a block is drawn with an arm that moves.**
    ///
    /// The report was "не видно как игрок ломает": the snapshot said nothing
    /// about a swing, so the figure beside a block coming apart stood still
    /// until the block vanished. A second of frames, stepped the way the frame
    /// loop steps them, against the same second of somebody standing there.
    #[test]
    fn a_remote_player_breaking_a_block_is_drawn_with_an_arm_that_moves() {
        let arm_travel = |digging: bool| {
            let mut players = RemotePlayers::default();
            let mut digger = state(7, 0.0);
            players.apply_snapshot(1, &[digger], None);
            digger.gesture.digging = digging;
            players.apply_snapshot(2, &[digger], None);
            let (mut low, mut high) = (f32::MAX, f32::MIN);
            for _ in 0..60 {
                players.tick(1.0 / 60.0);
                let figure = players.iter().next().expect("the digger is there");
                // What the eye follows: the haft in the hand.
                let angle = crate::logic::player_pose::haft_angle(&figure.rig);
                low = low.min(angle);
                high = high.max(angle);
            }
            high - low
        };
        let digging = arm_travel(true);
        assert!(digging > 0.8, "a player digging moved the haft {digging} radians in a second");
        let standing = arm_travel(false);
        assert!(standing < 0.1, "a player standing still moved their arm {standing} radians");
    }

    /// A blow seen on somebody else starts when the snapshot's count moves on,
    /// is a thrust with a spear and a swing without, lasts as long as it does
    /// in the striker's own hand, and is not drawn for a count that was
    /// already standing when they came into view.
    #[test]
    fn a_blow_seen_on_another_player_is_their_weapons_own_length_and_starts_on_the_count() {
        use crate::logic::player_model::Arm;
        use primitive_shared::protocol::Action;
        use primitive_shared::types::BLOCK_FLINT_SPEAR;

        let mut players = RemotePlayers::default();
        let mut striker = state(3, 0.0);
        striker.outfit.holding = BLOCK_FLINT_SPEAR;
        striker.gesture.made(Action::Strike);
        players.apply_snapshot(1, &[striker], None);
        players.tick(0.0);
        let arm = |players: &RemotePlayers| players.iter().next().expect("the striker").pose().arm;
        assert_eq!(arm(&players), None, "a blow struck before they came into view was drawn");

        striker.gesture.made(Action::Strike);
        players.apply_snapshot(2, &[striker], None);
        assert!(matches!(arm(&players), Some(Arm::Thrust(_))), "a spear was not thrust: {:?}", arm(&players));
        let dt = 1.0 / 60.0;
        let mut seconds = 0.0;
        while arm(&players).is_some() {
            players.tick(dt);
            seconds += dt;
            assert!(seconds < 3.0, "a thrust never ended");
        }
        let expected = primitive_shared::combat::swing_seconds(Some(BLOCK_FLINT_SPEAR));
        assert!(
            (seconds - expected).abs() < 2.0 * dt,
            "a thrust lasted {seconds}s on another screen and {expected}s in the hand"
        );

        striker.outfit.holding = primitive_shared::types::BLOCK_AIR;
        striker.gesture.made(Action::Strike);
        players.apply_snapshot(3, &[striker], None);
        assert!(matches!(arm(&players), Some(Arm::Swing(_))), "a fist was not swung: {:?}", arm(&players));
    }

    #[test]
    fn your_own_state_is_ignored() {
        let mut players = RemotePlayers::default();
        players.apply_snapshot(1, &[state(1, 0.0), state(2, 5.0)], Some(1));
        assert_eq!(players.len(), 1, "should not render yourself as a remote box");
    }

    #[test]
    fn a_figure_is_drawn_between_the_two_snapshots_either_side_of_the_moment_shown() {
        // A walker a fifth of a block a tick, a frame a tick. Played back a
        // gap and a margin behind the newest (`PLAYBACK_MARGIN_MS`), the frame
        // after the sixth snapshot shows a moment between two of them --
        // neither of them, and not the newest.
        let mut players = RemotePlayers::default();
        players.set_tick_rate(20.0);
        for tick in 1..=6u64 {
            players.apply_snapshot(tick, &[state(2, 0.2 * tick as f32)], Some(1));
            players.tick(0.05);
        }
        let x = players.iter_positions().next().unwrap().x;
        assert!(x > 0.8 && x < 1.19, "expected a place behind the newest snapshot and past the fourth, got {x}");
        assert!(((x / 0.2).fract() - 0.5).abs() < 0.45, "the figure stands on a snapshot at {x}");

        // ...and a respawn a field away is not slid across the field.
        players.apply_snapshot(7, &[state(2, 60.0)], Some(1));
        players.tick(0.05);
        assert_eq!(players.iter_positions().next().unwrap().x, 60.0, "a jump was eased across the world");

        // A snapshot that was overtaken changes nothing.
        players.apply_snapshot(5, &[state(2, -40.0)], Some(1));
        players.tick(0.05);
        assert_eq!(players.iter_positions().next().unwrap().x, 60.0, "an old snapshot was drawn");
    }

    /// A standing player off the ground is drawn in the air: legs drawn up,
    /// not walking.
    #[test]
    fn a_player_off_the_ground_is_drawn_in_the_air() {
        let mut players = RemotePlayers::default();
        players.set_tick_rate(20.0);
        players.apply_snapshot(1, &[PlayerState { on_ground: false, ..state(7, 0.0) }], None);
        players.apply_snapshot(2, &[PlayerState { on_ground: false, y: 30.3, ..state(7, 0.0) }], None);
        for _ in 0..12 {
            players.tick(1.0 / 60.0);
        }
        let figure = players.iter().next().expect("the jumper");
        assert!(figure.pose().air > 0.5, "a player off the ground was drawn with their feet down");
    }

    /// What each frame drew of a player walking along x at a walking pace and
    /// turning, with snapshots at the server's twenty a second, applied the
    /// way the frame loop applies them -- the socket drained, then `tick` --
    /// and drawn through the frame's own rebuild rule.
    struct Walk {
        frames: u32,
        legs: u32,
        turns: u32,
        pictures: u32,
        steps: Vec<f32>,
    }

    fn walk_past(fps: f32, seconds: f32) -> Walk {
        use crate::logic::player_pose::{joint_angle, Joint};
        const SNAPSHOT: f32 = 0.05;
        let frame = 1.0 / fps;
        let mut players = RemotePlayers::default();
        players.set_tick_rate(1.0 / SNAPSHOT);
        let (mut clock, mut next, mut tick) = (0.0f32, 0.0f32, 0u64);
        let gate = Instant::now();
        let mut last_rebuild: Option<Instant> = None;
        let mut last: Option<(glam::DVec3, f32, f32)> = None;
        let mut shown: Option<(glam::DVec3, f32, f32)> = None;
        let mut walk = Walk { frames: 0, legs: 0, turns: 0, pictures: 0, steps: Vec::new() };
        let mut index = 0u32;
        while clock < seconds {
            while next <= clock {
                tick += 1;
                let mut walker = state(7, WALKING * next);
                walker.yaw = next * 1.5;
                players.apply_snapshot(tick, &[walker], None);
                next += SNAPSHOT;
            }
            players.tick(frame);
            let figure = players.iter().next().expect("the walker");
            let pose = figure.pose();
            let here = (figure.interpolated_pos, joint_angle(Joint::LegRight, &pose), pose.yaw);
            // Half a second in, when the gait has come up to pace.
            if clock >= 0.5 {
                walk.frames += 1;
                if let Some(before) = last {
                    walk.legs += u32::from((here.1 - before.1).abs() > 1e-6);
                    walk.turns += u32::from((here.2 - before.2).abs() > 1e-6);
                    walk.steps.push((here.0.x - before.0.x) as f32);
                }
                let now = gate + Duration::from_secs_f32(frame * index as f32);
                let due = crate::dynamic_rebuild_due(false, false, last_rebuild, now);
                if due {
                    last_rebuild = Some(now);
                }
                if crate::figures_rebuild_due(due, !players.is_empty()) {
                    walk.pictures += u32::from(shown != Some(here));
                    shown = Some(here);
                }
            }
            last = Some(here);
            clock += frame;
            index += 1;
        }
        walk
    }

    /// **What a remote player's figure does frame by frame.**
    ///
    /// ```text
    /// cargo test -p primitive_client --lib \
    ///     what_a_walking_remote_player_looks_like_frame_by_frame -- --ignored --nocapture
    /// ```
    ///
    /// Before the playback, the same walk (paced against the wall clock,
    /// because the old gait measured its speed on it):
    ///
    /// ```text
    /// 75 fps:  legs move on 20/s, yaw on 20/s, pictures 75/s, step 0.0416/0.0573/0.0755 m, cv 0.19
    /// 144 fps: legs move on 20/s, yaw on 20/s, pictures 72/s, step 0.0212/0.0298/0.0391 m, cv 0.18
    /// ```
    #[test]
    #[ignore = "a measurement"]
    fn what_a_walking_remote_player_looks_like_frame_by_frame() {
        for fps in [75.0f32, 144.0] {
            let walk = walk_past(fps, 2.5);
            let seconds = walk.frames as f32 / fps;
            let mean = walk.steps.iter().sum::<f32>() / walk.steps.len() as f32;
            let (lo, hi) = walk.steps.iter().fold((f32::MAX, f32::MIN), |(a, b), &s| (a.min(s), b.max(s)));
            let cv = (walk.steps.iter().map(|s| (s - mean).powi(2)).sum::<f32>() / walk.steps.len() as f32).sqrt() / mean;
            println!(
                "[remote] {fps} fps: legs move on {:.0}/s, yaw on {:.0}/s, pictures of the figure {:.0}/s, step min/mean/max {:.4}/{:.4}/{:.4} m, cv {:.3}",
                walk.legs as f32 / seconds,
                walk.turns as f32 / seconds,
                walk.pictures as f32 / seconds,
                lo,
                mean,
                hi,
                cv
            );
        }
    }

    #[test]
    fn a_walking_player_is_drawn_moving_on_every_frame_and_not_on_every_snapshot() {
        // **"модель игрока рендерится будто в 30 фпс".** With snapshots at
        // twenty a second the legs and the head moved on twenty frames a
        // second at any frame rate, the body surged on every snapshot (a
        // stride of 0.021 to 0.039 m a frame at 144), and at 144 the figure
        // was drawn anew on only 72 of the frames. See the measurement above.
        for fps in [75.0f32, 144.0] {
            let walk = walk_past(fps, 2.5);
            // Every frame counted is compared with the one before it, the
            // first of them included.
            let moved = walk.frames;
            assert_eq!(walk.legs, moved, "at {fps} fps the legs moved on {} of {moved} frames", walk.legs);
            assert_eq!(walk.turns, moved, "at {fps} fps the head turned on {} of {moved} frames", walk.turns);
            assert_eq!(walk.pictures, walk.frames, "at {fps} fps the figure was drawn on {} of {} frames", walk.pictures, walk.frames);
            let mean = walk.steps.iter().sum::<f32>() / walk.steps.len() as f32;
            let worst = walk.steps.iter().map(|s| (s - mean).abs() / mean).fold(0.0f32, f32::max);
            assert!(worst < 0.1, "at {fps} fps a frame's stride was {:.0}% off the walking pace", worst * 100.0);
        }
    }

    /// **What the other players cost a frame now that they are drawn on every
    /// one**: playing them back, and building their figures and what they hold.
    ///
    /// ```text
    /// cargo test --release -p primitive_client --lib \
    ///     what_drawing_other_players_costs_a_frame -- --ignored --nocapture
    /// ```
    #[test]
    #[ignore = "a measurement: run in release"]
    fn what_drawing_other_players_costs_a_frame() {
        use primitive_shared::lighting::LightMap;
        use primitive_shared::types::BLOCK_STONE_PICKAXE;
        let light = LightMap::new();
        let layers = FaceLayers::empty_for_test();
        for count in [1u64, 4, 10, 16] {
            let mut players = RemotePlayers::default();
            let states: Vec<PlayerState> = (0..count)
                .map(|i| {
                    let mut someone = state(i + 2, i as f32 * 2.0);
                    someone.outfit.holding = BLOCK_STONE_PICKAXE;
                    someone
                })
                .collect();
            players.apply_snapshot(1, &states, Some(1));
            let (mut vertices, mut indices) = (Vec::new(), Vec::new());
            let (mut held, mut held_indices, mut items, mut item_indices) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
            const ROUNDS: u32 = 4000;
            let started = Instant::now();
            for _ in 0..ROUNDS {
                players.tick(1.0 / 144.0);
                vertices.clear();
                indices.clear();
                held.clear();
                held_indices.clear();
                items.clear();
                item_indices.clear();
                build_actor_mesh_into(&players, None, Vec3::ZERO, &light, &mut vertices, &mut indices);
                build_held_items_into(&players, Vec3::ZERO, &layers, &light, None, &mut held, &mut held_indices, &mut items, &mut item_indices);
            }
            println!(
                "[remote] {count} player(s): {:.3} ms a frame to play back and build",
                started.elapsed().as_secs_f64() * 1e3 / ROUNDS as f64
            );
        }
    }

    #[test]
    fn a_player_who_walks_out_of_range_is_forgotten() {
        // No PlayerLeft arrives in this case -- they simply stop appearing
        // in snapshots -- so the timeout is the only thing stopping a
        // ghost hitbox from blocking the path forever.
        let mut players = RemotePlayers::default();
        players.apply_snapshot(1, &[state(2, 0.0)], Some(1));
        assert_eq!(players.len(), 1);

        if let Some(p) = players.players.get_mut(&2) {
            p.last_seen = Instant::now() - Duration::from_secs(10);
        }
        players.tick(0.016);
        assert_eq!(players.len(), 0);
    }

    /// Every player is closed geometry, and every player costs the same.
    ///
    /// **It used to say "one box each", and that stopped being true**
    /// when a player became six of them -- a head, a torso, two arms
    /// and two legs. What the test was actually holding down is worth
    /// keeping and is not the number one: that the mesh is closed
    /// (six faces of four corners, six indices a face, per part), and
    /// that two players cost exactly twice one. An open box shows the
    /// inside of a player from behind, and a per-player cost that is
    /// not flat is a field of players that gets slower for a reason
    /// nobody notices until it is a room full.
    #[test]
    fn every_player_is_closed_geometry_and_costs_the_same_as_the_last() {
        let mut players = RemotePlayers::default();
        players.apply_snapshot(1, &[state(2, 0.0)], Some(1));
        let (one_v, one_i) = build_actor_mesh(&players);

        let parts = crate::logic::player_model::PARTS.len();
        assert_eq!(one_v.len(), parts * 24, "6 faces x 4 corners per part");
        assert_eq!(one_i.len(), parts * 36, "two triangles a face");

        players.apply_snapshot(2, &[state(2, 0.0), state(3, 4.0)], Some(1));
        let (two_v, two_i) = build_actor_mesh(&players);
        assert_eq!(two_v.len(), 2 * one_v.len(), "the second player cost a different amount");
        assert_eq!(two_i.len(), 2 * one_i.len());
    }

    /// What the snapshot says somebody is wearing is what the model is
    /// asked to draw.
    ///
    /// The seam this file exists to keep honest: the network knows what
    /// a player has on, the model knows how to draw it, and the only
    /// thing joining them is `pose()`. A field added to the wire and not
    /// passed on is a change that compiles, runs, and does nothing.
    #[test]
    fn what_a_player_is_wearing_reaches_the_model_that_draws_them() {
        use primitive_shared::equipment::Slot;
        use primitive_shared::types::{BLOCK_AIR, BLOCK_LEATHER_BOOTS, BLOCK_STONE_PICKAXE};

        let mut dressed = state(2, 0.0);
        dressed.outfit.worn[Slot::Feet.index()] = BLOCK_LEATHER_BOOTS;
        dressed.outfit.holding = BLOCK_STONE_PICKAXE;

        let mut players = RemotePlayers::default();
        players.apply_snapshot(1, &[dressed], Some(1));
        let pose = players.iter().next().expect("the player").pose();
        assert_eq!(pose.outfit.worn_in(Slot::Feet), BLOCK_LEATHER_BOOTS);
        assert_eq!(pose.outfit.holding, BLOCK_STONE_PICKAXE);

        // ...and taking them off arrives too. A snapshot is the whole
        // truth about a player every tick, so an update that only ever
        // added would leave somebody visibly shod after they had put
        // their boots in a chest.
        players.apply_snapshot(2, &[state(2, 0.0)], Some(1));
        let pose = players.iter().next().expect("the player").pose();
        assert_eq!(pose.outfit.worn_in(Slot::Feet), BLOCK_AIR);
        assert!(pose.outfit.is_bare());
    }

    /// A dressed player costs more geometry than a bare one, and a
    /// carried thing is drawn.
    ///
    /// Deliberately weak about the *shape* -- that is
    /// `player_model`'s to state -- and specific about the seam: the
    /// mesh builders here have to hand the outfit on, and a builder
    /// that quietly dropped it would leave every test in `player_model`
    /// green and every player in the world naked.
    #[test]
    fn a_dressed_player_reaches_the_meshes_this_file_builds() {
        use primitive_shared::equipment::Slot;
        use primitive_shared::lighting::LightMap;
        use primitive_shared::types::{BLOCK_DIRT, BLOCK_IRON_CUIRASS};

        let mut players = RemotePlayers::default();
        players.apply_snapshot(1, &[state(2, 0.0)], Some(1));
        let (bare, _) = build_actor_mesh(&players);

        let mut dressed = state(2, 0.0);
        dressed.outfit.worn[Slot::Chest.index()] = BLOCK_IRON_CUIRASS;
        dressed.outfit.holding = BLOCK_DIRT;
        players.apply_snapshot(2, &[dressed], Some(1));
        let (worn, _) = build_actor_mesh(&players);
        // A garment is worn on the body, in the garments' picture: the same
        // boxes, some of them in another layer (`player_model::COVERS`).
        let garment = |vertices: &[ActorVertex]| {
            vertices.iter().filter(|v| v.light >> crate::logic::player_model::SKIN_LAYER_SHIFT == crate::logic::player_model::GARMENT_LAYER).count()
        };
        assert_eq!(garment(&bare), 0);
        assert!(garment(&worn) > 0, "the cuirass was never drawn");

        // ...and the block in their hand goes down the world's own
        // pipeline rather than the actor one, which cannot reach the
        // block atlas at all.
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        let (mut item_vertices, mut item_indices) = (Vec::new(), Vec::new());
        build_held_items_into(
            &players,
            Vec3::ZERO,
            &FaceLayers::empty_for_test(),
            &LightMap::new(),
            None,
            &mut vertices,
            &mut indices,
            &mut item_vertices,
            &mut item_indices,
        );
        assert_eq!(vertices.len(), 24, "the block in their hand was not drawn");
    }

    /// The posed rank stands in front of the camera and stays there.
    ///
    /// The hook is how every picture of a player model in this
    /// repository is taken, and a hook that quietly stops working takes
    /// the evidence with it. Two things are worth holding: the figures
    /// are in front of the camera rather than behind it, and `tick` --
    /// which drops anybody who has gone quiet -- does not take them.
    #[test]
    fn a_posed_rank_stands_in_front_of_the_camera_and_does_not_go_stale() {
        // The environment decides whether this runs at all, and a test
        // must not set one: the whole process shares it, and the other
        // tests in this binary run at the same time.
        let Some(count) = posed_players() else {
            return;
        };
        let mut players = RemotePlayers::default();
        let feet = Vec3::new(10.0, 64.0, -3.0);
        players.pose_for_a_photograph(feet, 0.0);
        assert_eq!(players.len() as u32, count);
        for p in players.iter() {
            assert!(
                p.interpolated_pos.x > f64::from(feet.x),
                "a yaw of zero looks along +X and the rank is at {}",
                p.interpolated_pos,
            );
        }
        players.tick(0.016);
        assert_eq!(players.len() as u32, count, "the rank went stale in one frame");
    }

    /// **Somebody who dies is seen lying down, once.** A dead player stood
    /// over their own body on every other screen. Now a death that left a
    /// body is drawn as that body alone -- the standing figure is gone, and
    /// nobody walks into it or aims at it -- and a death that left nothing
    /// is the figure itself fallen where it stood, lower than a standing
    /// one and as long as it was tall.
    #[test]
    fn a_dead_player_is_drawn_lying_down_once_and_not_standing() {
        use primitive_shared::protocol::Posture;
        use primitive_shared::types::{Chunk, ChunkPos, BLOCK_AIR, BLOCK_CORPSE, CHUNK_VOLUME};
        let height = |vertices: &[ActorVertex]| {
            let low = vertices.iter().map(|v| v.position[1]).fold(f32::MAX, f32::min);
            vertices.iter().map(|v| v.position[1]).fold(f32::MIN, f32::max) - low
        };
        let mut players = RemotePlayers::default();
        let dead = PlayerState { x: 8.5, y: 30.0, z: 8.5, posture: Posture::Fallen, ..state(7, 0.0) };
        players.apply_snapshot(1, &[dead], None);
        assert_eq!(players.iter_positions().count(), 0, "a body is still a pillar to walk into");
        assert!(players.aimed_at((Vec3::new(4.0, 31.0, 8.5)).as_dvec3(), Vec3::X, 10.0).is_none(), "a body can be struck");

        // Nothing left behind: the figure falls where it stood.
        for _ in 0..60 {
            players.tick(1.0 / 60.0);
        }
        let mut chunks = crate::logic::chunk_manager::ChunkManager::new(4);
        chunks.insert(Chunk { pos: ChunkPos::new(0, 0), blocks: vec![BLOCK_AIR; CHUNK_VOLUME] });
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        build_actor_mesh_into(&players, Some(&chunks), Vec3::ZERO, &LightMap::new(), &mut vertices, &mut indices);
        assert!(!vertices.is_empty(), "a player who died with nothing vanished");
        assert!(height(&vertices) < 0.8, "the dead player stands {} tall", height(&vertices));

        // A body in their column a cell below the feet: that is them.
        chunks.apply_block_update(8, 29, 8, BLOCK_CORPSE);
        for _ in 0..60 {
            players.tick(1.0 / 60.0);
        }
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        build_actor_mesh_into(&players, Some(&chunks), Vec3::ZERO, &LightMap::new(), &mut vertices, &mut indices);
        assert_eq!(vertices.len(), crate::logic::player_model::PARTS.len() * 24, "not exactly one body is drawn");
        assert!(height(&vertices) < 0.8);
    }

    /// **A death is the crawl going still, in the dying player's own skin
    /// and clothes** -- "при смерти модель резко меняется, хотя до этого
    /// игрок ползал, текстура также меняется". The figure that crawled is the
    /// figure that dies: no frame moves any corner of it further than a
    /// frame of easing may, it wears the skin it crawled in and what the body
    /// has on, and when they get up somewhere else the body they left is
    /// still that figure, where it lay.
    #[test]
    fn a_player_who_dies_crawling_lies_still_as_themselves_and_their_body_stays_so() {
        use crate::logic::player_model::{skin_layer, GARMENT_LAYER, SKIN_LAYER_SHIFT};
        use primitive_shared::equipment::Slot;
        use primitive_shared::types::{Chunk, ChunkPos, BLOCK_AIR, BLOCK_CORPSE, BLOCK_LEATHER_TUNIC, CHUNK_VOLUME};
        let mut chunks = crate::logic::chunk_manager::ChunkManager::new(4);
        chunks.insert(Chunk { pos: ChunkPos::new(0, 0), blocks: vec![BLOCK_AIR; CHUNK_VOLUME] });
        let mut tunic = Outfit::BARE;
        tunic.worn[Slot::Chest.index()] = BLOCK_LEATHER_TUNIC;
        let crawler = PlayerState { x: 8.5, y: 30.0, z: 8.5, posture: Posture::Crawling, skin: 3, outfit: tunic, ..state(7, 0.0) };
        let mut players = RemotePlayers::default();
        let draw = |players: &RemotePlayers, chunks: &crate::logic::chunk_manager::ChunkManager| {
            let (mut vertices, mut indices) = (Vec::new(), Vec::new());
            build_actor_mesh_into(players, Some(chunks), Vec3::ZERO, &LightMap::new(), &mut vertices, &mut indices);
            vertices
        };
        let mut tick = 1;
        for _ in 0..60 {
            players.apply_snapshot(tick, &[crawler], None);
            tick += 1;
            players.tick(1.0 / 60.0);
        }
        let mut last = draw(&players, &chunks);
        // Dead: the body in their column, wearing the tunic, and the line
        // the server sends of them bare -- everything went into the body.
        chunks.apply_block_update(8, 30, 8, BLOCK_CORPSE);
        chunks.note_body_worn((8, 30, 8), tunic.worn);
        let dead = PlayerState { posture: Posture::Fallen, outfit: Outfit::BARE, ..crawler };
        let mut largest = 0.0f32;
        for _ in 0..90 {
            players.apply_snapshot(tick, &[dead], None);
            tick += 1;
            players.tick(1.0 / 60.0);
            players.keep_the_dead(&chunks);
            let now = draw(&players, &chunks);
            assert_eq!(now.len(), last.len(), "the figure became another figure as it died");
            for (a, b) in last.iter().zip(&now) {
                largest = largest.max((Vec3::from(a.position) - Vec3::from(b.position)).length());
            }
            last = now;
        }
        assert!(largest < 0.12, "a corner of the dying figure jumped {largest:.2} blocks in one frame");
        let layers: Vec<u32> = last.iter().map(|v| v.light >> SKIN_LAYER_SHIFT).collect();
        assert!(layers.contains(&skin_layer(3)), "the dead figure is not in the skin they crawled in");
        assert!(layers.contains(&GARMENT_LAYER), "the dead figure lost the tunic the body wears");
        assert!(layers.iter().all(|&l| l == skin_layer(3) || l == GARMENT_LAYER), "the dead figure wears another skin");
        // Up again, a long way off: the body is the figure that lay there.
        let lying = last.clone();
        let risen = PlayerState { x: 300.5, posture: Posture::Standing, outfit: Outfit::BARE, ..crawler };
        players.apply_snapshot(tick, &[risen], None);
        players.tick(1.0 / 60.0);
        players.keep_the_dead(&chunks);
        let after: Vec<ActorVertex> =
            draw(&players, &chunks).into_iter().filter(|v| Vec3::from(v.position).x < 50.0).collect();
        assert_eq!(after.len(), lying.len(), "the body left behind is another figure");
        for (a, b) in lying.iter().zip(&after) {
            assert!((Vec3::from(a.position) - Vec3::from(b.position)).length() < 1e-3, "the body moved when its player got up");
            assert_eq!(a.light >> SKIN_LAYER_SHIFT, b.light >> SKIN_LAYER_SHIFT, "the body changed skin when its player got up");
        }
    }

    /// **The local player's hand hears about the mouthful the server let
    /// them take**, once, and not about one made before the session began.
    #[test]
    fn the_local_players_own_confirmed_gesture_is_handed_to_their_hand_once() {
        use primitive_shared::protocol::Action;
        let mut players = RemotePlayers::default();
        let mut me = state(3, 0.0);
        me.gesture.made(Action::Strike);
        players.apply_snapshot(1, &[me], Some(3));
        assert_eq!(players.take_own_gesture(), None, "a gesture from before the session was replayed");
        me.gesture.made(Action::Eat);
        players.apply_snapshot(2, &[me], Some(3));
        players.apply_snapshot(3, &[me], Some(3));
        assert_eq!(players.take_own_gesture(), Some(Action::Eat));
        assert_eq!(players.take_own_gesture(), None);
        assert!(players.is_empty(), "the local player was drawn as somebody else");
    }

    #[test]
    fn a_rider_is_drawn_on_the_saddle_of_the_horse_as_it_is_drawn_and_nobody_else_is() {
        use primitive_shared::horse::RIDER_LIFT;
        let mut players = RemotePlayers::default();
        players.set_tick_rate(20.0);
        let lift = f64::from(RIDER_LIFT);
        // Their snapshot has them a little behind the horse under them --
        // the two are eased at different rates -- and a second horse with a
        // rider on it stands a block and a half away.
        let rider = PlayerState { posture: primitive_shared::protocol::Posture::Mounted, y: 30.0 + lift, ..state(1, 10.3) };
        let walker = state(2, 10.3);
        players.apply_snapshot(1, &[rider, walker], None);
        players.tick(0.05);
        let under = glam::DVec3::new(10.0, 30.0, 0.0);
        let neighbour = glam::DVec3::new(10.0, 30.0, 1.5);
        players.mount(&[(neighbour, 2.0), (under, 0.7)]);

        let drawn = &players.players[&1];
        assert!(
            (drawn.interpolated_pos - (under + glam::DVec3::Y * lift)).length() < 1e-9,
            "the rider was drawn at {:?}, not on the saddle of the horse under them",
            drawn.interpolated_pos
        );
        assert!((drawn.yaw - 0.7).abs() < 1e-6, "the rider faces {:.2} on a horse facing 0.70", drawn.yaw);
        // Somebody standing beside a ridden horse is not put on it.
        let beside = &players.players[&2];
        assert!(beside.interpolated_pos.y < 30.5, "a player on their feet was lifted onto a horse");
    }

    /// What one frame of a watcher's screen drew of somebody walking past, on
    /// a connection with real clocks in it. See `walk_over_the_wire`.
    pub(crate) struct Wire {
        /// How far the figure moved on each frame, in blocks.
        pub(crate) steps: Vec<f32>,
        /// How far behind the walker the figure was drawn, in seconds.
        pub(crate) lags: Vec<f32>,
    }

    /// A deterministic wobble in -1..1, so a measurement is the same twice.
    fn wobble(seed: &mut u64) -> f64 {
        *seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        ((*seed >> 33) as f64 / f64::from(1u32 << 31)) * 2.0 - 1.0
    }

    /// **Somebody walking past, over a connection with three clocks in it.**
    ///
    /// `walk_past` hands the figure one perfect snapshot a tick, and that is
    /// the one thing a real connection never does. Here the walker's client
    /// runs at `sender_fps`, each frame a little longer or shorter than the
    /// last, and sends its place on the first frame a twentieth of a second
    /// has gone by since the last time (`maybe_send_transform`); the server
    /// ticks twenty times a second on its own clock, out of phase with that,
    /// and snapshots whatever it last heard; and the snapshots reach the
    /// watcher a network's delay later, a little more or less each time, where
    /// the frame loop drains them and calls `tick`, as `lib.rs` does.
    pub(crate) fn walk_over_the_wire(sender_fps: f64, watcher_fps: f64, seconds: f64) -> Wire {
        walk_over_the_wire_stamped(sender_fps, watcher_fps, seconds, true)
    }

    /// `walk_over_the_wire`, told whether the server carries the walker's own
    /// clock on (`PlayerState::moved_at`) or sends a zero -- which plays the
    /// samples back on the tick, as everything was before, and is how one
    /// binary measures both.
    pub(crate) fn walk_over_the_wire_stamped(sender_fps: f64, watcher_fps: f64, seconds: f64, stamped: bool) -> Wire {
        const TICK: f64 = 0.05;
        const SEND: f64 = 0.05;
        let pace = f64::from(WALKING);
        let mut seed = 7u64;
        // The walker's frames, and a transform on each one a twentieth of a
        // second has passed since the last: (sent at, where).
        let mut sent: Vec<(f64, f64)> = Vec::new();
        let (mut t, mut last) = (0.0f64, None::<f64>);
        while t < seconds + 1.0 {
            if last.is_none_or(|l| t - l >= SEND) {
                sent.push((t, pace * t));
                last = Some(t);
            }
            t += (1.0 + 0.04 * wobble(&mut seed)) / sender_fps;
        }
        // Thirty milliseconds to the server, give or take ten.
        let heard: Vec<(f64, f64, f64)> = sent.iter().map(|&(at, x)| (at + 0.03 + 0.01 * wobble(&mut seed), at, x)).collect();
        // The server's ticks, on a clock of its own: what it last heard, sent
        // on, forty milliseconds to the watcher give or take fifteen -- with
        // the moment it was taken brought onto the server's clock as
        // `players::Moved` brings it (milliseconds, from a thousand so no
        // stamp is the zero that means "the tick").
        let mut snapshots: Vec<(f64, u64, f64, u32)> = Vec::new();
        let (mut tick, mut at) = (0u64, 0.017f64);
        let mut moved = primitive_server_like::Moved::default();
        while at < seconds + 1.0 {
            tick += 1;
            if let Some(&(arrived, sent_at, x)) = heard.iter().rfind(|h| h.0 <= at) {
                let stamp = moved.heard((sent_at * 1000.0) as u32 + 1000, (arrived * 1000.0) as u32 + 1000);
                snapshots.push((at + 0.04 + 0.015 * wobble(&mut seed), tick, x, if stamped { stamp } else { 0 }));
            }
            at += TICK;
        }
        snapshots.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut players = RemotePlayers::default();
        players.set_tick_rate((1.0 / TICK) as f32);
        let mut wire = Wire { steps: Vec::new(), lags: Vec::new() };
        let (mut clock, mut next, mut drawn) = (0.0f64, 0usize, None::<f64>);
        while clock < seconds {
            while next < snapshots.len() && snapshots[next].0 <= clock {
                let (_, tick, x, moved_at) = snapshots[next];
                let walker = PlayerState { x, moved_at, ..state(7, 0.0) };
                players.apply_snapshot(tick, &[walker], None);
                next += 1;
            }
            let dt = (1.0 + 0.04 * wobble(&mut seed)) / watcher_fps;
            players.tick(dt as f32);
            clock += dt;
            if let Some(figure) = players.iter().next() {
                let x = figure.interpolated_pos.x;
                if clock > 1.0 {
                    if let Some(before) = drawn {
                        wire.steps.push((x - before) as f32);
                    }
                    wire.lags.push(((pace * clock - x) / pace) as f32);
                }
                drawn = Some(x);
            }
        }
        wire
    }

    /// The server's half of `PlayerState::moved_at`, as the measurement needs
    /// it: the smallest gap between a transform being taken and arriving is
    /// what brings the sender's clock onto the server's. A copy of
    /// `primitive_server::net::players::Moved::heard` in miniature -- the
    /// client cannot see the server's crate -- pinned to it by
    /// `another_player_walks_on_every_frame_over_a_real_connection` agreeing
    /// with the server's own test of the same.
    mod primitive_server_like {
        #[derive(Default)]
        pub(super) struct Moved {
            offset: Option<i64>,
        }
        impl Moved {
            pub(super) fn heard(&mut self, sent: u32, now: u32) -> u32 {
                let gap = i64::from(now) - i64::from(sent);
                let offset = self.offset.map_or(gap, |o| o.min(gap));
                self.offset = Some(offset);
                (i64::from(sent) + offset) as u32
            }
        }
    }

    /// **Another player walks on every frame, over a real connection**: at
    /// sixty and at a hundred and forty-four, with the walker at either, the
    /// figure stands still on no more than one frame in two hundred while
    /// they walk -- a snapshot the network held up longer than the playback
    /// waits -- and no frame's step is more than half again the mean, where
    /// the tick-by-tick playback stood still on 8 to 22 frames a second and
    /// stepped up to 2.4 times the mean ("анимация работает будто в 30 фпс").
    #[test]
    fn another_player_walks_on_every_frame_over_a_real_connection() {
        for (sender, watcher) in [(60.0, 60.0), (60.0, 144.0), (144.0, 144.0), (144.0, 60.0)] {
            let wire = walk_over_the_wire(sender, watcher, 6.0);
            let mean = wire.steps.iter().sum::<f32>() / wire.steps.len() as f32;
            let still = wire.steps.iter().filter(|&&s| s < mean * 0.25).count();
            let mut sorted = wire.steps.clone();
            sorted.sort_by(|a, b| a.total_cmp(b));
            let nearly_worst = sorted[sorted.len() * 99 / 100];
            assert!(still * 200 <= wire.steps.len(), "walker at {sender}, watcher at {watcher}: the figure stood still on {still} frames of {}", wire.steps.len());
            assert!(nearly_worst < mean * 1.5, "walker at {sender}, watcher at {watcher}: one frame in a hundred stepped {:.2} of the mean", nearly_worst / mean);
            let lag = wire.lags.iter().sum::<f32>() / wire.lags.len() as f32;
            assert!(lag < 0.25, "the figure is drawn {:.0} ms behind the walker", lag * 1e3);
        }
    }

    /// **What another player's walk looks like over a real connection.**
    ///
    /// ```text
    /// cargo test -p primitive_client --lib \
    ///     what_another_player_s_walk_looks_like_over_the_wire -- --ignored --nocapture
    /// ```
    #[test]
    #[ignore = "a measurement"]
    fn what_another_player_s_walk_looks_like_over_the_wire() {
        for ((sender, watcher), stamped) in [(60.0, 60.0), (60.0, 144.0), (144.0, 144.0), (144.0, 60.0)]
            .into_iter()
            .flat_map(|rates| [(rates, false), (rates, true)])
        {
            let wire = walk_over_the_wire_stamped(sender, watcher, 6.0, stamped);
            print!("{} ", if stamped { "after: " } else { "before:" });
            let n = wire.steps.len() as f32;
            let mean = wire.steps.iter().sum::<f32>() / n;
            let (lo, hi) = wire.steps.iter().fold((f32::MAX, f32::MIN), |(a, b), &s| (a.min(s), b.max(s)));
            let stalls = wire.steps.iter().filter(|&&s| s < mean * 0.25).count();
            let cv = (wire.steps.iter().map(|s| (s - mean).powi(2)).sum::<f32>() / n).sqrt() / mean;
            let lag = wire.lags.iter().sum::<f32>() / wire.lags.len() as f32;
            println!(
                "[wire] walker {sender} fps, watcher {watcher} fps: step min/mean/max {lo:.4}/{mean:.4}/{hi:.4} m, cv {cv:.2}, frames standing still {stalls} of {n} ({:.1}/s), drawn {:.0} ms behind",
                stalls as f32 / (n / watcher as f32),
                lag * 1e3
            );
        }
    }

    /// **What another player's arm does while they dig, frame by frame**:
    /// how far it is raised at the most and the least, the most it turns in
    /// one frame, and where the haft in the hand points at the top of the
    /// blow -- in degrees from straight down, forward positive.
    ///
    /// ```text
    /// cargo test -p primitive_client --lib \
    ///     what_another_player_s_arm_does_while_they_dig -- --ignored --nocapture
    /// ```
    #[test]
    #[ignore = "a measurement"]
    fn what_another_player_s_arm_does_while_they_dig() {
        use primitive_shared::protocol::Action;
        for (what, held, strike) in [
            ("digging, a stone pick", primitive_shared::types::BLOCK_STONE_PICKAXE, false),
            ("digging, an iron pick", primitive_shared::types::BLOCK_IRON_PICKAXE, false),
            ("striking, a stone axe", primitive_shared::types::BLOCK_STONE_AXE, true),
        ] {
            for fps in [60.0f32, 144.0] {
                let mut players = RemotePlayers::default();
                players.set_tick_rate(20.0);
                let mut digger = state(7, 0.0);
                digger.outfit.holding = held;
                players.apply_snapshot(1, &[digger], None);
                digger.gesture.digging = !strike;
                let (mut low, mut high, mut jump) = (f32::MAX, f32::MIN, 0.0f32);
                let (mut haft_low, mut haft_high) = (f32::MAX, f32::MIN);
                let mut last: Option<f32> = None;
                let mut tick = 1u64;
                let mut clock = 0.0f32;
                let mut next_strike = 0.0f32;
                while clock < 3.0 {
                    if strike && clock >= next_strike {
                        digger.gesture.made(Action::Strike);
                        next_strike += primitive_shared::combat::swing_seconds(Some(held));
                    }
                    tick += 1;
                    players.apply_snapshot(tick, &[digger], None);
                    let frames = (0.05 * fps).round() as u32;
                    for _ in 0..frames {
                        players.tick(1.0 / fps);
                        clock += 1.0 / fps;
                        // The arm as drawn this frame: the shoulder, and the
                        // haft in the hand that the eye follows.
                        let rig = players.iter().next().expect("the digger").rig;
                        let angle = rig.shoulder[0][0];
                        let haft = crate::logic::player_pose::haft_angle(&rig);
                        if clock > 0.5 {
                            low = low.min(angle);
                            high = high.max(angle);
                            haft_low = haft_low.min(haft);
                            haft_high = haft_high.max(haft);
                            if let Some(before) = last {
                                jump = jump.max((haft - before).abs());
                            }
                        }
                        last = Some(haft);
                    }
                }
                println!(
                    "[arm] {what} at {fps} fps: the shoulder between {:.0} and {:.0} degrees; the haft between {:.0} and {:.0} degrees from straight down, at most {:.1} degrees in one frame",
                    low.to_degrees(),
                    high.to_degrees(),
                    haft_low.to_degrees(),
                    haft_high.to_degrees(),
                    jump.to_degrees(),
                );
            }
        }
    }
}
