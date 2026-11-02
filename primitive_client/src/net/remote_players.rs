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
/// PRIMITIVE_POSE_PHASE=spread   # or each figure a step further into it
/// PRIMITIVE_POSE_SIDE=1         # every figure side-on, the rank a film strip
/// PRIMITIVE_POSE_PITCH=-1.1     # where they look, radians, up positive
/// PRIMITIVE_POSE_CROUCH=1       # down at work at the feet, 0..1
/// ```
///
/// **A blow is read side-on and through the whole of it** ("игрок
/// сгибается назад, когда ломает"): a rank turned a quarter further round
/// each showed one phase from four sides, and a body that leans back over
/// the wind-up is a thing seen in profile and between two phases. With
/// `spread` and `SIDE` the rank is a film strip of one blow; with `PITCH`
/// and `CROUCH` it is the blow at a block by the feet, which is where the
/// player breaking ground is looking.
fn posed_arm(index: u32, count: u32) -> Option<Arm> {
    let phase = match std::env::var("PRIMITIVE_POSE_PHASE").as_deref() {
        Ok("spread") => index as f32 / count.max(1) as f32,
        _ => env_f32("PRIMITIVE_POSE_PHASE").unwrap_or(0.4),
    }
    .clamp(0.0, 1.0);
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
    /// **The horse under them as it was last drawn** (`mount`), handed to
    /// the body's clocks on the next frame (`Drive::seat`); nothing off one.
    seat: Option<crate::logic::player_pose::Seat>,
    /// **The raft under them as it was last drawn** (`ride`), handed to the
    /// body's clocks on the next frame; nothing off one. See `OnDeck`.
    deck: Option<OnDeck>,
}

/// **Somebody on a raft, as `RemotePlayers::ride` last put them on it**:
/// which way its bow faced, and how fast they went across its planks, in
/// the world's axes, blocks a second.
///
/// The body's stride is read off how far the figure goes (`follow`), and on
/// a deck the samples are where the server had them in the world -- which
/// the raft carries along. Taken as it came, a passenger standing still on
/// a raft at an oar's pace was a body walking: legs striding on the planks,
/// and the body turned briskly to wherever they looked, as a walker's is;
/// and the rower was turned to their look, not sat facing the bow -- the
/// fault `OwnBody::carried` took out of the player's own body, left in
/// everybody else's ("на плоту игрок не поворачивается вместе с ним").
/// Weighed:
///
/// * *The raft's own velocity taken off the samples'*: the samples are a
///   playback a tenth of a second behind the deck drawn, and a raft coming
///   about moves each place on it at a different speed -- a stern swinging
///   round at a fifth of a radian a second is a step a second in itself.
/// * **The walk is the change of the place on the deck** (chosen): what
///   `ride` already eases for drawing them, so it is zero for somebody
///   standing still however the raft goes, and a walk across the planks is
///   the walk it is.
///
/// A frame behind, since `ride` follows `tick`: a deck's pace changes over
/// seconds, not frames.
#[derive(Debug, Clone, Copy)]
struct OnDeck {
    yaw: f32,
    walked: glam::DVec3,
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
            seat: None,
            deck: None,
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
            // On a raft, the walk across its planks, not the raft's travel
            // (`OnDeck`).
            velocity = self.deck.map_or(moving, |deck| deck.walked);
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
            // working at a turf or a plant does. The crouch key's own crouch
            // is a posture (`Posture::Crouching`), drawn by `player_pose`'s
            // `sneaking`, not this squat.
            crouch: self.gesture.digging && self.pitch < -0.95,
            skin: self.skin,
            free_look: self.free_look,
            steer: None,
            seat: match self.posture {
                primitive_shared::protocol::Posture::Mounted => self.seat,
                // **Seated on a raft is at its oars, facing the bow** of the
                // raft as it was drawn (`OnDeck`), as the player's own rower
                // is (`own_body::fixed_facing`): the snapshot's yaw is the
                // rower's look (`PlayerRuntime::seat_facing` is a chair's),
                // and the hips followed it -- a rower who glanced over the
                // side was drawn sat across the stern.
                primitive_shared::protocol::Posture::Sitting => self.deck.map(|deck| crate::logic::player_pose::Seat { yaw: deck.yaw, stride: None }),
                _ => None,
            },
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
    riding: HashMap<PlayerId, (primitive_shared::protocol::EntityId, [f32; 3], f32)>,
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
    /// **The skin of every body this client watched somebody die into**, by
    /// its cell, so the body left behind when they get up again is the one
    /// that fell and not a stranger in the first skin. Kept by
    /// `keep_the_dead`. Only the skin: where the figure lies and which way is
    /// the cell's own (`corpse::lie_of`), and how is the fall's pose
    /// (`player_pose::lying_dead`) -- it used to be the whole figure as it lay, at the feet
    /// and the yaw it went down at, and that figure lay out of its box.
    laid: HashMap<(i32, i32, i32), u8>,
    /// **The whistles heard**, still marked at the edge of the screen
    /// (`ui::whistle`). Here because a whistle is somebody else calling --
    /// and this is where everybody else is kept, ticked and drawn from.
    pub whistles: crate::ui::whistle::Whistles,
}

/// How far above or below a dead player's feet their body may lie
/// (`primitive_server::corpse_cell`): two under and three over.
const BODY_BELOW: i32 = 2;
const BODY_ABOVE: i32 = 3;

/// How far under the floor of its cell a body lies: on the highest ground
/// under the whole of it (`geometry::standing_rest`, `corpse::rest_drop`) --
/// the height its box is aimed at and walked into, so the figure is drawn
/// there too.
pub(crate) fn body_rest(chunks: &crate::logic::chunk_manager::ChunkManager, (x, y, z): (i32, i32, i32)) -> f32 {
    let body = chunks.block_at(x, y, z).unwrap_or(primitive_shared::types::BLOCK_CORPSE);
    primitive_shared::geometry::standing_rest(body, |dx, dy, dz| {
        chunks.block_at(x + dx, y + dy, z + dz).unwrap_or(primitive_shared::types::BLOCK_AIR)
    })
}

/// **Where a dead player's figure lies on the body in `cell`, and which way**:
/// its feet in the world and its yaw, read off the body's own block
/// (`corpse::lie_feet`, `corpse::lie_yaw`) and lowered onto the lip it rests
/// on (`body_rest`). The box the body is walked into, stood on and outlined is
/// the same block's (`corpse::lie_box`), so the two are one answer.
pub(crate) fn body_lie(chunks: &crate::logic::chunk_manager::ChunkManager, cell: (i32, i32, i32)) -> (glam::DVec3, f32) {
    use primitive_shared::corpse;
    let block = chunks.block_at(cell.0, cell.1, cell.2).unwrap_or(primitive_shared::types::BLOCK_CORPSE);
    let lie = corpse::lie_of(block);
    let at = corpse::lie_feet(lie);
    let rest = body_rest(chunks, cell);
    let feet = glam::DVec3::new(
        f64::from(cell.0) + f64::from(at[0]),
        f64::from(cell.1) + f64::from(at[1] - rest),
        f64::from(cell.2) + f64::from(at[2]),
    );
    (feet, corpse::lie_yaw(lie))
}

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
                self.laid.insert(body.cell, player.skin);
            }
        }
        if let Some(own) = self.own_state.filter(|own| own.posture == Posture::Fallen) {
            if let Some(body) = body_under(chunks, glam::DVec3::new(own.x, own.y, own.z)) {
                self.laid.insert(body.cell, own.skin);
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
    /// **What the body's clocks are told is the walk across it** (`OnDeck`),
    /// never the raft's travel, and a rower sits facing its bow.
    pub fn ride(&mut self, decks: &[crate::logic::riding::RaftPose], dt: f32) {
        let ease = (INTERP_RATE_PER_SEC * dt).clamp(0.0, 1.0);
        for (id, player) in self.players.iter_mut() {
            let Some((raft, place)) = crate::logic::riding::deck_place(player.target_pos, decks) else {
                self.riding.remove(id);
                player.deck = None;
                continue;
            };
            let deck = decks.iter().find(|pose| pose.id == raft);
            let deck_yaw = deck.map_or(0.0, |pose| pose.now.yaw);
            let (eased, was) = match self.riding.get(id) {
                // A step of a block or more between snapshots is not a walk
                // across the deck; it is a player who has just boarded.
                Some(&(was_on, was, was_yaw)) if was_on == raft && (0..3).all(|a| (was[a] - place[a]).abs() < 1.0) => {
                    // ...and the figure comes about with the deck, as the
                    // player's own does (`Animator::carried_round`): it was
                    // carried round in place and left facing the old way.
                    player.animator.carried_round(crate::logic::player_pose::shortest_turn(was_yaw, deck_yaw));
                    ([0, 1, 2].map(|a| was[a] + (place[a] - was[a]) * ease), was)
                }
                _ => (place, place),
            };
            self.riding.insert(*id, (raft, eased, deck_yaw));
            if let Some(pose) = deck {
                player.interpolated_pos = glam::DVec3::from(pose.now.world_of(eased));
                // **The walk is across the planks, not with them** (`OnDeck`):
                // the place on the deck this frame against last frame's, both
                // on the deck as it is drawn now.
                let walked = if dt > 0.0 {
                    (glam::DVec3::from(pose.now.world_of(eased)) - glam::DVec3::from(pose.now.world_of(was))) / f64::from(dt)
                } else {
                    glam::DVec3::ZERO
                };
                player.deck = Some(OnDeck { yaw: deck_yaw, walked });
                // ...and a rower's hips on the bow drawn this frame, not last
                // frame's, as a rider's are on the horse (`mount`).
                if player.posture == primitive_shared::protocol::Posture::Sitting {
                    player.animator.sit(crate::logic::player_pose::Seat { yaw: deck_yaw, stride: None });
                }
            }
        }
    }

    /// Puts everyone on horseback onto the saddle of the horse as it is drawn
    /// (`Entities::ridden_horses`): their feet `horse::RIDER_LIFT` over its
    /// feet, facing its way. After `tick`, overruling it for riders: the
    /// server already put the rider on the horse, so only which horse is
    /// left to find -- the nearest with somebody on it, within `MOUNT_REACH`.
    ///
    /// **The hips on the horse's way, the look the rider's own.** This put
    /// the horse's yaw over the rider's look, a frame after the body had
    /// already been turned toward that look -- so the figure sat the horse
    /// sideways or backwards with its legs through it whenever its rider
    /// glanced round, and its head never turned at all. The seat goes to
    /// the body's clocks instead (`Animator::sit`, `Drive::seat`), and the
    /// look stays where they look.
    ///
    /// **...and up and down with the horse's back** (`Saddled::heave`): put
    /// on the horse's feet alone, a rider stayed level while the back under
    /// them came up and went down at a trot and a gallop, sinking into the
    /// saddle by a twelfth of a block twice a stride.
    pub fn mount(&mut self, horses: &[crate::logic::entities::Saddled]) {
        let lift = glam::DVec3::Y * f64::from(primitive_shared::horse::RIDER_LIFT);
        for player in self.players.values_mut() {
            if player.posture != primitive_shared::protocol::Posture::Mounted {
                player.seat = None;
                continue;
            }
            let under = player.target_pos - lift;
            let nearest = horses
                .iter()
                .map(|horse| (horse.feet.distance(under), horse))
                .filter(|&(apart, _)| apart < MOUNT_REACH)
                .min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((_, horse)) = nearest {
                player.interpolated_pos = horse.feet + lift + glam::DVec3::Y * f64::from(horse.heave);
                let seat = crate::logic::player_pose::Seat { yaw: horse.yaw, stride: horse.stride };
                player.seat = Some(seat);
                player.animator.sit(seat);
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
                    // ...nor is a crouch, which is a walk with the knees bent.
                    let swam = |posture| matches!(posture, Posture::Standing | Posture::Swimming | Posture::Crouching);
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
        self.whistles.tick(dt);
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
            let side_on = std::env::var_os("PRIMITIVE_POSE_SIDE").is_some();
            let yaw = if side_on {
                camera_yaw + std::f32::consts::FRAC_PI_2
            } else {
                camera_yaw + std::f32::consts::PI + index as f32 * std::f32::consts::FRAC_PI_2
            };
            let pitch = env_f32("PRIMITIVE_POSE_PITCH").unwrap_or(0.0);
            let phase = env_f32("PRIMITIVE_POSE_STRIDE").unwrap_or(index as f32 / count.max(1) as f32);
            let posture = match std::env::var("PRIMITIVE_POSE_POSTURE").as_deref() {
                Ok("sitting") => Posture::Sitting,
                Ok("lying") => Posture::Lying,
                Ok("mounted") => Posture::Mounted,
                Ok("swimming") => Posture::Swimming,
                Ok("crawling") => Posture::Crawling,
                Ok("crouching") => Posture::Crouching,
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
                arm: posed_arm(index, count),
                pitch,
                crouch: env_f32("PRIMITIVE_POSE_CROUCH").unwrap_or(0.0).clamp(0.0, 1.0),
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
                pitch,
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
    for body in chunks.into_iter().flat_map(|chunks| chunks.bodies()) {
        if dead_over(players, chunks, body.cell).is_some() {
            continue;
        }
        let first = vertices.len();
        let at = append_body(players, chunks, &body, origin, vertices, indices);
        let word = lit(at + glam::DVec3::Y * 0.3);
        for vertex in &mut vertices[first..] {
            vertex.light = word | (vertex.light & SKIN_BITS);
        }
    }
    for player in players.iter() {
        let first = vertices.len();
        let fallen = player.posture == Posture::Fallen;
        let feet = append_player(player, chunks, origin, vertices, indices);
        // A body on the ground is lit where it lies, not a metre over it.
        let word = lit(feet + glam::DVec3::Y * f64::from(if fallen { 0.3 } else { CHEST }));
        // Written after the figure is built rather than threaded through it:
        // the model is a table of boxes that knows nothing of the world, and
        // one light for a whole figure is what an animal gets too. The skin's
        // layer above the light is the model's, and kept.
        for vertex in &mut vertices[first..] {
            vertex.light = word | (vertex.light & SKIN_BITS);
        }
    }
}

/// The dead player lying over the body in `cell`, if somebody is: their
/// figure is that body, and the cell's own is not drawn.
fn dead_over<'a>(
    players: &'a RemotePlayers,
    chunks: Option<&crate::logic::chunk_manager::ChunkManager>,
    cell: (i32, i32, i32),
) -> Option<&'a RemotePlayer> {
    players.iter().find(|p| {
        p.posture == Posture::Fallen
            && chunks.and_then(|chunks| body_under(chunks, p.interpolated_pos)).is_some_and(|body| body.cell == cell)
    })
}

/// A body nobody is lying dead over, appended in the skin and clothes of the
/// player it was; answers the point under its middle.
fn append_body(
    players: &RemotePlayers,
    chunks: Option<&crate::logic::chunk_manager::ChunkManager>,
    body: &crate::logic::chunk_manager::Body,
    origin: Vec3,
    vertices: &mut Vec<ActorVertex>,
    indices: &mut Vec<u32>,
) -> glam::DVec3 {
    // **Lying the way its block says, on the real top of the ground under
    // it** (`body_lie`), which is where its box is walked into and aimed at.
    // The figure the player went down as -- the crawl gone still -- for every
    // body, seen fall or not: it was a stranger on their side at a turn
    // hashed from the cell when nobody here saw the fall, and the figure the
    // watcher remembered, at the feet and the yaw it went down at, when they
    // had; neither was where the box was.
    let (feet, yaw) = chunks.map_or((glam::DVec3::new(f64::from(body.cell.0) + 0.5, f64::from(body.cell.1), f64::from(body.cell.2) + 0.5), 0.0), |chunks| {
        body_lie(chunks, body.cell)
    });
    // **In the skin of the player whose body it is**: remembered from
    // when they lay in it, or the first skin for a body nobody here saw
    // -- the cell itself carries none, and a skin saved with the corpse
    // is a change to the world's file, for a body somebody walks past
    // once. The player's own counts: their line is not among `players`,
    // and their own body wore the first skin while they lay dead in it.
    let skin = players.laid.get(&body.cell).copied().unwrap_or(0);
    let pose = crate::logic::player_pose::lying_dead(Pose { skin, outfit: Outfit { worn: body.worn, ..Outfit::BARE }, ..Pose::default() }, yaw);
    let rig = crate::logic::player_pose::rig(&pose);
    crate::logic::player_model::append_rigged(&pose, &rig, (feet - origin.as_dvec3()).as_vec3(), [1.0, 1.0, 1.0], vertices, indices);
    feet
}

/// Somebody, appended where they are drawn; answers their feet as drawn.
fn append_player(
    player: &RemotePlayer,
    chunks: Option<&crate::logic::chunk_manager::ChunkManager>,
    origin: Vec3,
    vertices: &mut Vec<ActorVertex>,
    indices: &mut Vec<u32>,
) -> glam::DVec3 {
    let mut pose = player.pose();
    let mut feet = player.drawn_pos();
    let mut rig = player.rig;
    if player.posture == Posture::Fallen {
        // **Dead, and drawn once, as themselves.** The body their death
        // left lies in their own column (`corpse_cell` on the server) and
        // is not drawn by itself (`dead_over`); this figure is it, in the
        // clothes the body has on...
        if let Some(body) = chunks.and_then(|chunks| body_under(chunks, player.interpolated_pos)) {
            pose.outfit.worn = body.worn;
            // ...and **lying on it, the way it lies** (`body_lie`): at its
            // rest and not at the feet, along its cell and not at the yaw
            // they faced. The body goes a cell up or down from the feet to
            // find a floor (`corpse_cell`): a player who drowned with their
            // feet in the water over the bed lay floating a block over the
            // body that was aimed at. And it lay from the feet at the way they
            // faced, hip where the feet were, while the box was the cell of
            // the feet: "коллайдер за спиной". The cell's own figure lies
            // there already (`append_body`); this is the same answer for the
            // minutes before they get up.
            if let Some((lie, yaw)) = chunks.map(|chunks| body_lie(chunks, body.cell)) {
                // **Eased there while they fall** (`DYING_SECONDS`), with the
                // pose: the turn is at most an eighth of a circle from the
                // way they faced and the slide under a block, and a figure
                // that jumped them at the moment of death would be the cut the
                // fall was eased to remove.
                let k = match pose.from {
                    Some((from, t)) if from != Posture::Fallen && t < 1.0 => {
                        let t = t.clamp(0.0, 1.0);
                        f64::from(t * t * (3.0 - 2.0 * t))
                    }
                    _ => 1.0,
                };
                let turn = (yaw - pose.yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
                pose = crate::logic::player_pose::lying_dead(pose, pose.yaw + turn * k as f32);
                feet = feet.lerp(lie, k);
                rig = crate::logic::player_pose::rig(&pose);
            }
        }
    }
    crate::logic::player_model::append_rigged(
        &pose,
        &rig,
        (feet - origin.as_dvec3()).as_vec3(),
        // White: the skin is drawn as it should look, and a tint is
        // a multiplier.
        [1.0, 1.0, 1.0],
        vertices,
        indices,
    );
    feet
}

/// **The box each body's figure is drawn in**, by the body's cell and
/// measured from that cell's corner: the figures `build_actor_mesh_into`
/// draws, built by the same functions and measured, so what is aimed at
/// (`ChunkManager::body_figures`) is what is on screen and cannot drift from
/// it when the drawing changes.
///
/// From the cell and not from the world's origin because these are `f32`:
/// on a planet drawn one to one a body twenty million blocks out has a world
/// position that is two blocks between neighbouring floats, and a box that
/// coarse is not where anybody is lying.
///
/// Rejected: a box written down beside the figure -- two blocks long, half
/// a block wide, turned by the yaw. It would be right for the figure of the
/// day it was written, and the figure has been redrawn three times (on its
/// side at a hashed turn, the crawl gone still, the hip where the feet
/// were), each time moving where its head is; the next would have left the
/// box behind without a test noticing. Measuring costs a figure's boxes a
/// body a frame, and there are seldom more than one or two bodies loaded.
pub fn body_figures(
    players: &RemotePlayers,
    chunks: &crate::logic::chunk_manager::ChunkManager,
) -> crate::logic::chunk_manager::BodyFigures {
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    let mut figures = HashMap::new();
    for body in chunks.bodies() {
        vertices.clear();
        indices.clear();
        let corner = Vec3::new(body.cell.0 as f32, body.cell.1 as f32, body.cell.2 as f32);
        match dead_over(players, Some(chunks), body.cell) {
            Some(player) => {
                append_player(player, Some(chunks), corner, &mut vertices, &mut indices);
            }
            None => {
                append_body(players, Some(chunks), &body, corner, &mut vertices, &mut indices);
            }
        }
        if vertices.is_empty() {
            continue;
        }
        let bounds = vertices.iter().fold(([f32::MAX; 3], [f32::MIN; 3]), |(mut min, mut max), v: &ActorVertex| {
            for axis in 0..3 {
                min[axis] = min[axis].min(v.position[axis]);
                max[axis] = max[axis].max(v.position[axis]);
            }
            (min, max)
        });
        figures.insert(body.cell, bounds);
    }
    figures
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
#[path = "remote_players_tests.rs"]
mod tests;
