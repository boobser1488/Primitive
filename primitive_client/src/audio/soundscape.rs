//! What the *game* sounds like, as opposed to what the speaker does.
//!
//! [`Audio`] can play a sound. This decides which sounds a world makes
//! while nobody is doing anything in particular: the footfalls, the fire
//! two rooms away, the rain on the roof, and which mood the composer
//! should be in.
//!
//! ## Why it is a module and not six fields in the frame loop
//!
//! Almost everything in here is a *timer with an opinion*. A footstep is
//! not an event the game already has -- there is no "the player took a
//! step" anywhere, because walking is a continuous change of position --
//! so it has to be reconstructed from distance travelled. The same is
//! true of swimming strokes, of the rhythm a pick makes, of a fire
//! crackling and of rain. Six of those live here rather than as six
//! more `let mut` in a four-thousand-line `run`.
//!
//! The events that *are* events -- a block broken, a hit taken, a menu
//! clicked -- are played straight from where they happen. There is
//! nothing for this module to add to them, and routing them through it
//! would only put distance between the cause and the sound.
//!
//! ## The rule about the server
//!
//! Nothing here decides anything. A footstep is played because the
//! player has moved, and the player has moved because physics said so.
//! If the client is wrong about where it is, the sound is wrong in
//! exactly the same way and for exactly one round trip, which is the
//! correct amount of wrong.

use glam::Vec3;

use primitive_shared::animals::Species;
use primitive_shared::horse::Gait;
use primitive_shared::worldgen::Biome;
use primitive_shared::raft;
use primitive_shared::protocol::{Attitude, EntityId};
use primitive_shared::types::{self, BlockId, CHUNK_SIZE_Y};
use primitive_shared::weather::Weather;

use super::bank::{self, crumble_of, voice_of, Cry, Footing, Impact, Material, Sfx};
use super::music::Mood;
use super::Audio;
use crate::engine::camera::Camera;
use crate::engine::sky::Sky;
use crate::logic::chunk_manager::ChunkManager;
use crate::logic::physics::Player;
use crate::audio::clip::Rng;

/// How far a player walks between footfalls, in blocks.
///
/// Measured off the animation rather than chosen: the view bob in
/// `logic::shake` is a cycle of about this length, so a step lands with
/// the bottom of the bob. Getting this wrong is very noticeable and very
/// hard to name -- it reads as the sound being slightly late.
///
/// **One number with the legs of everybody else**, `player_model::STEP_BLOCKS`:
/// the figure's stride used to be its own 2.2 read upside down, and walked
/// ten steps to every footfall.
const STRIDE: f32 = crate::logic::player_model::STEP_BLOCKS;

/// Below this there is no walking going on, only drift and
/// collision-resolution jitter.
const WALK_THRESHOLD: f32 = 0.6;

/// The quietest a footfall gets walking slowly, as a share of a sprint's.
///
/// A quarter. Moving slowly is one way to move quietly, and this is what
/// it buys: a creep against a sprint is two full stops of difference,
/// which is about what it is in a room. Silence was rejected -- a player
/// who cannot hear their own feet cannot tell walking from being stuck
/// against a wall.
const CREEP_EFFORT: f32 = 0.25;

/// **A crouched footfall**, as a share of what the same pace walked
/// upright would be: a third, and never more than [`CROUCHED_MOST`] of a
/// sprint. The crouch key's whole promise is "slow but quiet"
/// (`physics::Player::crouched`), and the foot that is felt for before the
/// weight goes on it is the quietest step a body takes -- still heard, for
/// the creep's reason: a player who cannot hear their own feet cannot tell
/// a stalk from a body stuck on a stone.
const CROUCHED_SHARE: f32 = 1.0 / 3.0;
const CROUCHED_MOST: f32 = 0.1;

/// How often a foot finds a dry stick where the canopy is closed, and
/// how loud that is against a whole branch coming down.
///
/// A fifth of the steps under a full canopy, scaled by how much of the
/// survey came back leaves -- so a meadow never cracks and a thicket
/// does most of the time. Loud enough to be startling and quiet enough
/// not to sound like the player broke something: this is a *fifth* of
/// the gain the same clip gets when a tree is felled.
const TWIG_CHANCE: f32 = 0.2;
const TWIG_GAIN: f32 = 0.22;

/// **The shortest time between one swimming stroke and the next**: the
/// figure's fastest stroke (`player_pose::swim_strokes_per_second` at a
/// swim's top speed), which the stroke clock below keeps to.
///
/// **A stroke has to finish before the next one starts.** It was 0.55 to
/// 0.8 s, with a splash effect under half a second long: three slaps
/// every two seconds, which reads as a machine gun rather than as arms.
/// The strokes are recordings of a person swimming now, up to a second
/// each, and `recorded` holds the clips to this.
///
/// **And on the figure's own stroke, not on a clock of the sound's.** The
/// splash used to come every 1.05 to 1.45 seconds, at random, whatever the
/// arms did. The arms went over to a dolphin's stroke with a long glide in
/// it -- one every 1.8 seconds at the top of a swim, four treading water --
/// and a random splash every 1.25 was a second pair of arms nobody could
/// see. So the sound counts strokes at the rate the figure does
/// (`Soundscape::swim_stroke`) and splashes once a stroke, as the hands
/// catch the water and the pull begins (`player_pose::SWIM_GLIDE`).
/// Rejected: reading the drawn figure's own phase -- the figure of the
/// player's own body is only there when it is drawn
/// (`own_body::OwnBody`), and a player with it off still swims and must
/// still hear it.
///
/// Asked only by the tests that hold the clips and the clock to it: the
/// clock itself needs no floor, since it is the figure's rate.
#[cfg(test)]
pub(super) fn shortest_swim_gap() -> f32 {
    1.0 / crate::logic::player_pose::swim_strokes_per_second(f32::MAX)
}

// The rhythm of a swing that is still going is the arm's own -- see
// `Soundscape::digging`: the knock is the blow coming down
// (`Frame::landed`).
//
// It was a constant of its own here, 0.26 against an arm at 0.28, so the
// knock walked a fiftieth of a second further off the blow with every
// swing and was landing on the backswing within seven -- a rhythm that
// sounds and looks out of step without anybody being able to say which
// is wrong. Then it was `hand::SWING_SECONDS`, which was right until a
// blow's length started depending on what is in the hand, and then
// `hand::dig_seconds(held)`, right until the blows were fitted to the
// block being dug. Now there is no second clock to walk off the first.

/// Landing softer than this makes no sound at all -- it is walking off a
/// kerb.
const LANDING_THRESHOLD: f32 = 3.4;

/// The speed a landing is at its loudest. Above it the sound stops
/// getting worse and the damage takes over.
const LANDING_FULL: f32 = 14.0;

/// What a landing hard enough to hear plays, as `(sound, gain, pitch)`:
/// `hardness` is nought at `LANDING_THRESHOLD` and one at `LANDING_FULL`.
///
/// **The ground is the landing, and the body is a murmur under it.** This
/// used to be `Sfx::Land` at 0.35 to 1.0 with the ground's footstep at 0.4
/// to 0.8 on top -- and `Sfx::Land` *is* a recording of a boot on soil
/// (`recorded::RECORDINGS`, trimmed at 0.6 against a footstep's 0.34). Laid
/// over each other at those numbers the soil came out between one and a
/// half and two and a quarter times as loud as the ground actually landed
/// on, so a jump onto bare rock, sand, snow or a plank floor all thudded
/// into the same dirt: "замени звук приземления на звук блока".
///
/// Now the ground's own footstep carries it, its *set-down* -- the heavier
/// report of the same material, a stone put down, a board dropped -- comes
/// in with the hardness, and the soil thud is kept only as the body's
/// weight, a quarter of a hard landing at most, so that it never outweighs
/// the material. Rejected: dropping the body sound altogether. A fall from
/// a height onto snow is still a person hitting the ground, and with
/// nothing under the crunch it sounds like one more footstep.
/// `a_landing_sounds_like_the_ground_it_lands_on` weighs every pair by the
/// recordings' own trims, which is where the old balance went wrong.
pub(crate) fn landing_sounds(material: Material, hardness: f32) -> [(Sfx, f32, f32); 3] {
    let hardness = hardness.clamp(0.0, 1.0);
    [
        (Sfx::Material(Impact::Step, material), 0.65 + 0.35 * hardness, 1.0 - hardness * 0.1),
        // Pitched down: weight lowers a report, and it keeps the set-down
        // from reading as a block being put under the player's feet.
        (Sfx::Material(Impact::Place, material), 0.8 * hardness, 0.85),
        (Sfx::Land, 0.25 * hardness, 1.0 - hardness * 0.2),
    ]
}

/// How far to look for something burning.
const FIRE_RANGE: i32 = 8;

/// Height above the player's head that counts as "there is a roof".
const ROOF_PROBE: i32 = 48;

/// How close a fire has to be to be the fire you are sitting at.
///
/// Five blocks rather than [`FIRE_RANGE`]'s eight: a fire you can hear
/// through a wall is atmosphere, and a fire you are sitting at is a
/// room. The music only agrees to be a hearth for the second one.
const HEARTH_RANGE: f32 = 5.0;

/// How much of a ring of probes has to come back water before the
/// player counts as being out on it, and leaves before the player
/// counts as being under them. See `look_around`.
///
/// **Both are well over half on purpose.** A pond in a meadow and a
/// copse beside a field are not a sea and a forest, and a mood that
/// triggers on either would leave a player who cannot work out why the
/// music keeps changing.
const AT_SEA: f32 = 0.65;
const IN_FOREST: f32 = 0.6;

/// Seconds between one look at what is around the player and the next.
const SURVEY_INTERVAL: f32 = 1.5;

/// One animal, as the soundscape hears it: who, what, where, and how fast.
///
/// Built by the frame loop out of the entity list (`Entities::heard`) and
/// handed in, for the reason `Frame` borrows rather than reaches: this
/// module decides what is heard and nothing about what exists.
#[derive(Debug, Clone, Copy)]
pub struct Heard {
    pub id: EntityId,
    pub species: Species,
    pub at: glam::DVec3,
    pub speed: f32,
    /// The flash of a blow, as the server sends it: above zero for a
    /// moment after every hit. What a wound is heard from -- see [`Voices`].
    pub hurt: f32,
    /// What the body is doing, as the server says and the head is drawn by
    /// (`animal_model::head_carried`). Two things are heard off it:
    ///
    /// * `Stalking` -- low and circling, a hunter walking the ring round
    ///   somebody or round the edge of a fire's light -- is what makes a
    ///   night hunter howl close ([`STALKING_HOWL`]);
    /// * `Alert` on a frog is the server's hush (its `frog`, `HUSH_SECONDS`):
    ///   a frog that heard something near and has stopped, and a frog that
    ///   has stopped does not sing ([`calls`]).
    ///
    /// **The byte as it came, rather than a flag for each**, because it is
    /// the one thing about an animal's mind the wire already carries, and
    /// every question the soundscape asks of it is a question about the same
    /// body. A `stalking: bool` was here first; a `hushed: bool` beside it
    /// would have been a second copy of one byte, drifting.
    pub attitude: Attitude,
}

impl Heard {
    /// Low and circling. See `attitude`.
    pub fn stalking(&self) -> bool {
        self.attitude == Attitude::Stalking
    }
}

/// Is a bird in the air, from its speed and whether it was a moment ago?
///
/// **Two thresholds either side of the model's own**
/// (`animal_model::AIRBORNE_SPEED`), because one flickers: a bird coming in
/// to land slows through it, and a single line would play its take-off
/// every time a snapshot put its speed a hair either side.
pub fn in_the_air(speed: f32, was: bool) -> bool {
    let line = crate::logic::animal_model::AIRBORNE_SPEED;
    if was {
        speed > line * 0.6
    } else {
        speed > line * 1.4
    }
}

/// Everything a frame needs to tell the soundscape.
///
/// A struct rather than fourteen arguments, and borrowed rather than
/// copied, because most of it is the world.
pub struct Frame<'a> {
    pub dt: f32,
    pub player: &'a Player,
    pub camera: &'a Camera,
    pub chunks: &'a ChunkManager,
    pub sky: &'a Sky,
    pub weather: Weather,
    /// **What the sky lets fall here is snow** (`weather::Precipitation`):
    /// a wet sky over cold country. Snow makes no sound coming down, and
    /// what it does to everything else is take the edge off it -- so
    /// under a snowfall there is no rain bed, no patter and no drip, only
    /// the wind, which is the hush a player stands in. It played the rain,
    /// whole, over a blizzard.
    pub snowing: bool,
    /// 0..1. Drives [`Mood::Peril`] and nothing else.
    pub health_fraction: f32,
    /// False on the menus, where there is no world to make noises.
    pub in_world: bool,
    /// The cell currently coming apart under the crosshair, if the
    /// player is actually swinging at it.
    pub digging: Option<(i32, i32, i32)>,
    /// The button is down and there is nothing under it. A miss is a
    /// different sound from a blow, and a player who cannot hear the
    /// difference thinks the game is ignoring them.
    pub swinging: bool,
    /// What is in the hand.
    ///
    /// **Two things read it, and both of them are the blow.** A heavy
    /// head swings slower (`hand::dig_seconds`), so the knock has to
    /// keep the arm's time rather than a constant's; and the blow itself
    /// is two materials meeting, not one -- a copper axe on stone is a
    /// different noise from a flint one, and before this the tool was
    /// silent and only the rock was heard.
    pub held: Option<BlockId>,
    /// Whether the arm's blow came down this frame (`hand::Hand::struck_now`):
    /// the knock, which is the blow, and the block giving on it.
    pub landed: bool,
}

/// The timers, and what they were last frame.
pub struct Soundscape {
    /// Health lost since the last hurt sound, and when that sound was. See
    /// `on_hurt`.
    hurt_owed: f32,
    hurt_at: Option<std::time::Instant>,
    /// Distance walked since the last footfall.
    walked: f32,
    was_grounded: bool,
    /// How hard the player arrived at the floor this frame, 0..1, if
    /// they did -- see [`Soundscape::take_landing`].
    landing: Option<f32>,
    /// The fastest the player was falling while airborne. Reset on
    /// landing, which is what makes a landing's loudness the height of
    /// the fall rather than the speed at the moment of contact -- those
    /// differ by a frame of the collision response, and the difference
    /// is most of the impact.
    fall_speed: f32,
    /// Seconds until a plunge is heard from under the water (`body`), or
    /// nought when there is none coming.
    plunged: f32,
    was_submerged: bool,
    was_in_water: bool,

    /// How far through a stroke the swimmer is, 0..1, on the figure's
    /// clock: see [`shortest_swim_gap`].
    swim_stroke: f32,
    bubble_left: f32,
    fire_left: f32,
    /// Seconds until the next piece of the rain bed is laid, and until the
    /// next drip under shelter.
    rain_left: f32,
    drip_left: f32,
    /// Seconds until the next drop of the rain's own patter round the
    /// feet. See [`patter_heard`].
    patter_left: f32,
    /// Which bed the last piece of rain was, so walking under a roof hands
    /// over at once rather than a whole piece later.
    rain_shelter: Shelter,
    /// Seconds until the next gust, and the wind's three beds -- see
    /// [`Winds`].
    wind_left: f32,
    winds: Winds,
    /// Seconds since the weather was last wet, for the drops still coming
    /// off the leaves after a shower (see [`after_rain`]).
    since_rain: f32,
    /// Seconds until the next drop off a wet cave's ceiling.
    cave_drip_left: f32,
    thunder_left: f32,
    /// Bolts that have flashed and not yet been heard: where each one
    /// fell, and how long the noise still has to travel
    /// (`lightning::thunder_delay`).
    ///
    /// **The crack is the distance**, and it is the only part of the
    /// mechanic a player can measure. The flash is instant and the sound
    /// is three seconds to the kilometre, so counting between the two is
    /// how far off the storm is -- a fact nobody has to be told and
    /// everybody already knows. A bolt played the moment the message
    /// landed would throw that away and, worse, would make every strike
    /// sound as though it were overhead.
    cracks: Vec<(glam::DVec3, f32)>,
    /// Seconds until the next frog in the chorus calls.
    frog_left: f32,
    /// What every animal near the player is saying -- see [`Voices`].
    voices: Voices,
    /// The player pushing through leaves, and each animal doing it.
    brush: Brush,
    brushes: Vec<(EntityId, Brush)>,
    /// Animals' rustles that may still be spent -- see `RUSTLES_PER_SECOND`.
    rustle_budget: f32,
    /// Where the ears are and whether it is dark, as of this frame's
    /// `update` -- for `wildlife`, which is called after it.
    ear: glam::DVec3,
    night: bool,
    /// ...and until the hum of the bees round a hive is heard again.
    bee_left: f32,
    /// ...and until the next flutter of a bat's wings.
    bat_left: f32,
    /// Which birds near the player were in the air last frame -- what a
    /// take-off is read from. See `wildlife`.
    aloft: Vec<(EntityId, bool)>,
    /// Seconds until the next piece of the crickets' bed, how far round the
    /// player they have fallen silent, and where the ears were when that
    /// was last asked. See `cricket_chorus` and `cricket_hush`.
    cricket_left: f32,
    hush: f32,
    cricket_ear: glam::DVec3,
    /// The sun's height and whether it is raining, as of this frame's
    /// `update` -- for the crickets in `wildlife`.
    sun: f32,
    wet: bool,
    /// ...and whether it is before noon, and how old the world is, which
    /// is where the season comes from. See [`Air`].
    morning: bool,
    world_days: f32,

    /// The three beds the weather is not: the cicadas in the heat, the
    /// birds at either end of the day, and the water off the eaves in a
    /// thaw. Each is a level that is only ever eased ([`Level`]) and a
    /// timer that lays pieces or calls against it.
    cicada: Level,
    cicada_left: f32,
    birds: Level,
    bird_left: f32,
    thaw: Level,
    thaw_left: f32,
    /// Every horse's feet near the player. See [`Hoofbeats`].
    hooves: Hoofbeats,

    /// Whether the sky is visible from where the player stands, and when
    /// that was last established. Answering it costs a column of block
    /// lookups, and it cannot change in less than the time it takes to
    /// walk out of a cave.
    outdoors: bool,
    /// ...and, established with it, how the rain reaches the player.
    shelter: Shelter,
    roof_left: f32,

    /// What the last look around found: how much of the ring came back
    /// water, how much of it came back leaves, and whether there is a
    /// fire close enough to be sitting at. See `look_around`.
    water_share: f32,
    leaf_share: f32,
    /// How much of the ring came back anything growing at all, from the
    /// ground up: a crown, a bush, a tuft, a turf. What the critters sing
    /// from -- see [`vegetation`].
    green_share: f32,
    fire_near: bool,
    survey_left: f32,
    /// The water the last look around found at the surface: the nearest
    /// point of it, how much of the ring it was, and whether any of it was
    /// running. What [`water_bed`] decides from.
    water_near: Option<glam::DVec3>,
    surface_share: f32,
    running_water: bool,
    /// The country under the player, as the critters last read it -- a
    /// swamp's pools are still water, not a brook. See [`water_bed`].
    biome: Option<Biome>,
    water_left: f32,

    /// What the music is being asked for, and how long the *candidate*
    /// mood has held. A mood is not sent until it has been true for a
    /// moment: walking under an overhang is not a cave, and one bad hit
    /// is not peril.
    mood: Mood,
    candidate: Mood,
    candidate_held: f32,

    rng: Rng,
}

impl Default for Soundscape {
    fn default() -> Self {
        Self::new()
    }
}

/// The least time between two hurt sounds, in seconds: about as fast as a
/// wolf bites, and slower than any drain ticks.
const HURT_GAP_SECONDS: f32 = 0.7;

/// A single loss this big is a blow, and is heard without waiting for a
/// whole point to be owed.
const HURT_BLOW: f32 = 0.5;

/// How loud a quarter of a block coming away is, against the 0.45 the same
/// crumble plays at under a whole block breaking (`on_block_broken`): a
/// little under it, because a quarter is less debris -- and not much under
/// it, because here there is no break on top to be heard with, and a
/// crumble at a quarter of a break's weight was lost under the swing's own
/// knock. See `Soundscape::on_slice_taken`.
const SLICE_GAIN: f32 = 0.38;

impl Soundscape {
    pub fn new() -> Soundscape {
        Soundscape {
            hurt_owed: 0.0,
            hurt_at: None,
            walked: 0.0,
            was_grounded: true,
            landing: None,
            fall_speed: 0.0,
            plunged: 0.0,
            was_submerged: false,
            was_in_water: false,
            swim_stroke: 0.0,
            bubble_left: 0.0,
            fire_left: 0.0,
            rain_left: 0.0,
            drip_left: 0.0,
            patter_left: 0.0,
            rain_shelter: Shelter::Open,
            wind_left: 0.0,
            winds: Winds::default(),
            since_rain: AFTER_RAIN,
            cave_drip_left: 0.0,
            thunder_left: 0.0,
            cracks: Vec::new(),
            frog_left: 0.0,
            voices: Voices::new(),
            brush: Brush::new(),
            brushes: Vec::new(),
            rustle_budget: RUSTLE_BURST,
            ear: glam::DVec3::ZERO,
            night: false,
            bee_left: 0.0,
            bat_left: 0.0,
            aloft: Vec::new(),
            cricket_left: 0.0,
            hush: CRICKET_NEAREST,
            cricket_ear: glam::DVec3::ZERO,
            sun: 1.0,
            wet: false,
            morning: true,
            world_days: 0.0,
            cicada: Level::default(),
            cicada_left: 0.0,
            birds: Level::default(),
            bird_left: 0.0,
            thaw: Level::default(),
            thaw_left: 0.0,
            hooves: Hoofbeats::new(),
            outdoors: true,
            shelter: Shelter::Open,
            roof_left: 0.0,
            water_share: 0.0,
            leaf_share: 0.0,
            green_share: 0.0,
            fire_near: false,
            survey_left: 0.0,
            water_near: None,
            surface_share: 0.0,
            running_water: false,
            biome: None,
            water_left: 0.0,
            mood: Mood::Menu,
            candidate: Mood::Menu,
            candidate_held: 0.0,
            rng: Rng::new(0xF007_5735),
        }
    }

    /// Everything a frame of standing about makes noise about.
    pub fn update(&mut self, audio: &Audio, frame: &Frame<'_>) {
        // The listener first, so anything played below is placed against
        // where the camera is *now* rather than where it was last frame.
        audio.set_listener(frame.camera.eye(), frame.camera.right_horizontal());
        audio.set_submerged(frame.in_world && frame.player.submerged);
        self.ear = frame.camera.eye();
        self.night = frame.sky.sun_elevation() <= 0.0;
        self.sun = frame.sky.sun_elevation();
        self.wet = frame.weather.is_wet();
        // 0.5 is noon, so anything under it is on the way up. Read from
        // the clock rather than from the sun's height changing between
        // frames, which would answer "morning" for a whole frame after
        // every `TimeSync` eased the clock backwards.
        self.morning = frame.sky.time_of_day < 0.5;
        self.world_days = frame.sky.world_days();

        if !frame.in_world {
            self.push_mood(audio, Mood::Menu, frame.dt);
            // Everything below is about a body in a world. The menus get
            // the music and nothing else.
            self.was_grounded = true;
            self.fall_speed = 0.0;
            return;
        }

        self.roof_left -= frame.dt;
        if self.roof_left <= 0.0 {
            self.shelter = shelter_at(frame.chunks, frame.player.position.as_vec3());
            self.outdoors = matches!(self.shelter, Shelter::Open | Shelter::Canopy);
            self.roof_left = 0.45;
        }

        self.survey_left -= frame.dt;
        if self.survey_left <= 0.0 {
            self.look_around(frame);
            self.survey_left = SURVEY_INTERVAL;
        }

        self.body(audio, frame);
        self.digging(audio, frame);
        self.ambience(audio, frame);
        self.water(audio, frame);
        self.push_mood(audio, mood_for(self.surroundings(frame)), frame.dt);
    }

    // ------------------------------------------------------------- body

    /// Footsteps, jumping, landing, and being in water.
    fn body(&mut self, audio: &Audio, frame: &Frame<'_>) {
        let player = frame.player;
        let feet = player.position;
        let horizontal = player.velocity.with_y(0.0).length();

        // ---- entering and leaving water ----
        if player.in_water && !self.was_in_water {
            // Loud in proportion to how hard the surface was hit. Wading
            // in off a beach should not sound like a dive.
            //
            // **...and deeper, too** -- "проработай падение в воду". The
            // same three recordings are a plop from the bank and a burst
            // from a cliff by their pitch as well as their loudness: a
            // bigger body of water thrown up is a lower, longer sound, the
            // way a stone and a boulder into a pond differ. A third higher
            // at a step, a quarter lower from a cliff.
            let speed = self.fall_speed.max(horizontal);
            let gain = (0.25 + speed / 14.0).min(1.0);
            let hard = (speed / crate::engine::particles::PLUNGE_SPEED).clamp(0.0, 2.0);
            let pitch = 1.3 - 0.27 * hard;
            audio.play_flat(Sfx::Splash, gain, pitch * self.jitter(0.08));
            // **A plunge is heard from under the water too**: the body going
            // on down after the surface, a dull push of water and the air
            // knocked out of the clothes -- the bubbles, low and many, under
            // the muffle the head is about to be in (`set_submerged`).
            if hard >= 1.0 {
                self.plunged = 0.12;
            }
            self.fall_speed = 0.0;
        }
        if self.plunged > 0.0 {
            self.plunged -= frame.dt;
            if self.plunged <= 0.0 && player.submerged {
                audio.play_flat(Sfx::Material(Impact::Step, Material::Dirt), 0.5, 0.45 * self.jitter(0.1));
                audio.play_flat(Sfx::Bubble, 0.85, 0.6 * self.jitter(0.1));
                audio.play_flat(Sfx::Bubble, 0.6, 0.75 * self.jitter(0.1));
                self.bubble_left = self.bubble_left.max(0.6);
            }
        }
        self.was_in_water = player.in_water;
        self.was_submerged = player.submerged;

        if player.submerged {
            // Air, leaving. Irregular on purpose: a bubble every 1.4
            // seconds exactly is a metronome.
            self.bubble_left -= frame.dt;
            if self.bubble_left <= 0.0 {
                audio.play_flat(Sfx::Bubble, self.rng.range(0.4, 0.8), self.jitter(0.2));
                self.bubble_left = self.rng.range(1.1, 3.2);
            }
        } else {
            self.bubble_left = self.bubble_left.min(1.5);
        }

        if player.swimming {
            if self.swim_stroke_due(frame.dt, horizontal) {
                // Harder strokes for a swimmer going somewhere; a paddle
                // to stay put is barely a sound.
                let effort = (horizontal / 3.0).clamp(0.5, 1.0);
                audio.play_flat(Sfx::Swim, 0.5 * effort, self.jitter(0.08));
            }
            // A swimmer has no feet on anything.
            self.walked = 0.0;
            self.was_grounded = false;
            return;
        }

        // ---- pushing through leaves ----
        //
        // By distance moved through them, like a footstep, and at any
        // height: dropping through a canopy brushes it as much as walking
        // into a bush does.
        let speed = player.velocity.length();
        let thickness = foliage_around(frame.chunks, feet.as_vec3(), 1.8);
        if let Some(gain) = self.brush.advance(speed * frame.dt, speed, thickness) {
            audio.play_flat(Sfx::Rustle, RUSTLE_GAIN * gain, self.jitter(0.08));
        }

        // ---- jumping and falling ----
        if player.jumped {
            audio.play_flat(Sfx::Jump, 0.5, self.jitter(0.1));
        }
        if !player.grounded {
            self.fall_speed = self.fall_speed.max(-player.velocity.y);
        }

        if player.grounded && !self.was_grounded {
            let material = self.ground_material(frame.chunks, feet.as_vec3());
            if self.fall_speed >= LANDING_THRESHOLD {
                let hardness = ((self.fall_speed - LANDING_THRESHOLD)
                    / (LANDING_FULL - LANDING_THRESHOLD))
                    .clamp(0.0, 1.0);
                // **The same number the view is jolted by.** The thump
                // and the jolt are one event, and letting the camera
                // decide for itself what counted as a hard landing would
                // be two thresholds to keep in step -- and a fall that
                // shook the screen without a sound under it.
                self.landing = Some(hardness);
                for (sfx, gain, pitch) in landing_sounds(material, hardness) {
                    let pitch = pitch * self.jitter(0.1);
                    audio.play_flat(sfx, gain, pitch);
                }
            } else if self.fall_speed > 1.0 {
                // A hop, or a step off something low.
                audio.play_flat(
                    Sfx::Material(Impact::Step, material),
                    0.45,
                    self.jitter(0.1),
                );
            }
            self.fall_speed = 0.0;
            // Landing is a footfall, so the next one is a full stride
            // away rather than immediately.
            self.walked = 0.0;
        }
        self.was_grounded = player.grounded;

        // ---- walking ----
        if player.grounded && horizontal > WALK_THRESHOLD {
            self.walked += horizontal * frame.dt;
            if self.walked >= STRIDE {
                self.walked -= STRIDE;
                let material = self.ground_material(frame.chunks, feet.as_vec3());
                let sfx = stride_sound(player.in_water, material);
                // Quieter when creeping, louder at a run: the same clip,
                // and the difference is entirely in these two numbers.
                //
                // Creeping is walking slowly, and the floor of it is a
                // quarter of a sprint's loudness, measured against the
                // sprint (`animals::NOMINAL_SPRINT_SPEED`) rather than
                // against a 6.0 nobody could say the origin of. **A crouch
                // goes under that floor** (`CROUCHED_SHARE`): it was "there
                // is no crouch key in this game" here until there was one,
                // and the key that promises quiet has to sound it -- the
                // animals hear it at a fifth of a walk on the server
                // (`PlayerSign::low`), and the player's own ears are told
                // the same.
                let walked = (horizontal / primitive_shared::animals::NOMINAL_SPRINT_SPEED).clamp(CREEP_EFFORT, 1.15);
                let effort = if player.crouched { (walked * CROUCHED_SHARE).min(CROUCHED_MOST) } else { walked };
                audio.play_flat(sfx, 0.55 * effort, self.jitter(0.12));
                self.underfoot(audio, material, effort);
            }
        } else {
            // Stopping resets the stride, so setting off again starts
            // with a step rather than finishing the one from before.
            self.walked = self.walked.min(STRIDE * 0.5);
        }
    }

    /// The small thing that goes under the boot with the step.
    ///
    /// **Why a step needs a second sound at all.** A footfall is one
    /// clip per material, and twenty minutes of walking is that clip
    /// several thousand times; what makes a wood sound like a wood
    /// rather than like a loop is that now and then something *else*
    /// happens -- a dry stick gives, a stem is pushed aside. Neither is
    /// a new recording: a twig is a very small branch breaking
    /// (`Impact::Break` on wood, at a fifth of the gain a felled tree
    /// gets), and the litter it lies in is the reason it only happens
    /// where there are trees.
    ///
    /// **Read off `leaf_share`**, which the survey already measures for
    /// the wind and the music -- a player in a meadow never steps on a
    /// branch, and one under a canopy does about every fifth step.
    /// Rejected: a block lookup for deadfall under the foot. There is no
    /// such block, and adding one to carry a sound would be a change to
    /// the world for a change to the ear.
    fn underfoot(&mut self, audio: &Audio, ground: Material, effort: f32) {
        // Only what a wood's floor is made of. A branch does not lie on
        // rock, in sand or in a stream, and one snapping on a plank
        // floor is a board giving way, which is a different report.
        if !matches!(ground, Material::Grass | Material::Dirt | Material::Snow) {
            return;
        }
        if self.rng.range(0.0, 1.0) > TWIG_CHANCE * self.leaf_share {
            return;
        }
        // A twig under a creeping foot still cracks -- that is the
        // point of it, and the reason it is not scaled all the way down
        // by the effort: the one sound a player cannot be quiet about.
        audio.play_flat(
            Sfx::Material(Impact::Break, Material::Wood),
            TWIG_GAIN * (0.7 + 0.3 * effort),
            self.jitter(0.25),
        );
    }

    /// How hard the player arrived at the floor this frame, 0..1, taken
    /// once.
    ///
    /// **Here rather than in the frame loop** because the thresholds a
    /// landing is measured against are this module's
    /// ([`LANDING_THRESHOLD`] and [`LANDING_FULL`]), and the thump and
    /// the jolt have to be one event. The frame loop hands it to
    /// `Shake::on_landing` and does not otherwise know what a hard
    /// landing is.
    pub fn take_landing(&mut self) -> Option<f32> {
        self.landing.take()
    }

    // ---------------------------------------------------------- digging

    /// The rhythm of a swing that has not finished yet, whether or not
    /// it is hitting anything.
    fn digging(&mut self, audio: &Audio, frame: &Frame<'_>) {
        // **On the arm's blow itself** (`Frame::landed`), and not on a clock
        // of its own beside it. It was the arm's rhythm counted again here
        // (`hand::dig_seconds`), which was right while every blow at a block
        // was that long; the blows are fitted to the block now
        // (`hand::dig_blow_seconds`), and a knock counted at the natural
        // rhythm walked off them within two -- the same bug the note above
        // `shortest_swim_gap` describes from the first time it happened.
        if (frame.digging.is_none() && !frame.swinging) || !frame.landed {
            return;
        }

        let Some(cell) = frame.digging else {
            // Air, or something a bare hand will never get through. The
            // arm still moves.
            audio.play_flat(Sfx::Swing, 0.4, self.jitter(0.12));
            return;
        };
        let Some(block) = frame.chunks.block_at(cell.0, cell.1, cell.2) else {
            return;
        };
        // The owner's hook hears the blow here, on the knock it is heard by:
        // one clock for the arm, the sound and the rule (`game::blow_landed`).
        crate::game::blow_landed(cell, block);
        let jitter = self.jitter(0.14);
        for (sfx, gain, pitch) in blow_sounds(block, frame.held).into_iter().flatten() {
            audio.play_at_block(sfx, cell, gain, pitch * jitter);
        }
    }

    // -------------------------------------------------------- ambience

    /// Fire, rain, wind and thunder.
    fn ambience(&mut self, audio: &Audio, frame: &Frame<'_>) {
        // ---- anything burning nearby ----
        //
        // **A bed, laid end over end**: each piece starts where the last
        // one's crossfade does (`bank::FIRE_SECONDS - FIRE_FADE`), so the
        // fire is one continuous sound rather than a crackle every second
        // or so -- which, with a clip of snaps, was a string of snaps with
        // gaps in it. No pitch jitter on top of the mixer's own three per
        // cent: a piece played slower is a piece that ends later than its
        // neighbour starts fading in.
        self.fire_left -= frame.dt;
        if self.fire_left <= 0.0 {
            if let Some((cell, gain)) = nearest_fire(frame.chunks, frame.player.position.as_vec3()) {
                audio.play_at_block(Sfx::FireCrackle, cell, gain, 1.0);
                self.fire_left = (self.fire_left + bank::FIRE_SECONDS - bank::FIRE_FADE).max(0.2);
            } else {
                self.fire_left = 1.0;
            }
        }

        // **Worked out here rather than handed in.** The wind is a pure
        // function of the world's age and the weather -- that is the
        // whole design of `raft::wind`, and the reason nothing about it
        // goes over the network -- and this module is already given
        // both of its arguments. A field on `Frame` carrying it would
        // be the frame loop passing in something the soundscape can
        // work out itself, and a second place for the two to disagree
        // about which wind it is. The renderer computes the same
        // number the same way, a few lines from where it draws the
        // rain, and the point of this change is that the ear and the
        // eye agree.
        let wind = raft::wind(frame.sky.world_days(), frame.weather).strength;

        // ---- the wind itself ----
        //
        // **A bed and gusts, where it used to be gusts alone.** Every
        // wind was a three-and-a-half-second recording played whole every
        // ten to forty seconds at up to 0.46 -- a burst of air at -32 dBFS
        // over footsteps whose walking level is -48, so that the one thing
        // a player was meant to stop noticing was the loudest thing in a
        // meadow, and it arrived like a door opening. Now the air is three
        // beds laid quietly end over end and eased like the crickets (the
        // open-ground air, the leaves of a wood, the moan of a ridge or a
        // storm), with a gust on top now and then in one of several
        // characters. See [`Winds`] and [`wind_beds`].
        let storm = matches!(frame.weather, Weather::Storm);
        let height = frame.player.position.y as f32;
        let beds = wind_beds(wind, height, self.leaf_share, storm, self.outdoors, self.shelter);
        self.winds.hear(audio, frame.dt, beds, self.ear, &mut self.rng);

        self.wind_left -= frame.dt;
        if self.wind_left <= 0.0 {
            let (gap, gain) = gusting(wind);
            self.wind_left = self.rng.range(gap * 0.7, gap * 1.4);
            if let Some(gust) = gust_for(beds, self.rng.unit(), self.rng.unit()) {
                // From a side, a few steps off: a gust arrives from
                // somewhere, and a flat one is a gust inside the head.
                let angle = self.rng.range(0.0, std::f32::consts::TAU);
                let at = self.ear
                    + glam::DVec3::new(f64::from(angle.cos() * 2.5), 1.0, f64::from(angle.sin() * 2.5));
                audio.play_at(gust.sfx, at, gain * gust.gain, gust.pitch);
            }
        }

        // ---- the crack of a bolt that has already flashed ----
        //
        // **Above the dry-sky return**, and that is not tidiness: a
        // bolt at the tail of a squall flashes while it is still
        // raining and is heard three seconds later, which may be after
        // the sky has cleared -- and an operator's `/lightning` happens
        // under whatever sky there is. A crack that was dropped because
        // the weather had moved on would be a flash with no thunder,
        // which is the one thing a player would report as broken.
        let ear = frame.camera.eye();
        let jitter = self.jitter(0.05);
        self.cracks.retain_mut(|(at, left)| {
            *left -= frame.dt;
            if *left > 0.0 {
                return true;
            }
            let distance = (*at - ear).length() as f32;
            // Where it fell, not flat: a bolt is the one weather sound
            // that comes from somewhere, and a player who turns towards
            // it is turning towards the fire it started.
            audio.play_at(
                Sfx::Thunder,
                *at,
                primitive_shared::lightning::thunder_gain(distance),
                jitter,
            );
            false
        });

        // **A snowfall is quiet** (`Frame::snowing`): the rain's beds, its
        // patter and its drips are all water landing on something, and
        // none of it lands. What is left is the wind, the same as under a
        // clear sky.
        if !frame.weather.is_wet() || frame.snowing {
            self.rain_left = 0.0;
            self.since_rain += frame.dt;
            // ---- the leaves still dripping after a shower ----
            let left = after_rain(self.since_rain, self.shelter);
            if left > 0.0 {
                self.drip_left -= frame.dt;
                if self.drip_left <= 0.0 {
                    self.drip_left = self.rng.range(DRIP_EVERY.0, DRIP_EVERY.1) / left;
                    self.drip(audio, 0.35 * left);
                }
            }
            // ---- a wet cave ----
            self.cave_drip_left -= frame.dt;
            if self.cave_drip_left <= 0.0 {
                self.cave_drip_left = self.rng.range(CAVE_DRIP_EVERY.0, CAVE_DRIP_EVERY.1);
                if self.shelter == Shelter::Enclosed && self.water_share > 0.0 {
                    self.drip(audio, 0.3);
                }
            }
            return;
        }
        self.since_rain = 0.0;

        let intensity = frame.weather.intensity();
        let rainfall = raining(intensity, wind);

        // ---- rain ----
        //
        // **A bed, not drops.** This was a few dozen thirty-millisecond
        // ticks a second placed round the player, defended here as "what
        // rain *is*" -- and what the player heard was a click at every
        // drop. The rain is now pieces of a continuous band of noise laid
        // end over end (see `bank::rain`), one bed under the sky and a
        // duller one under a roof, and what thins it under shelter is
        // which bed plays and how loud, plus the odd drip off the eaves.
        // Deep in a cave, nothing: rain you cannot see the way out to is
        // not rain you hear.
        let heard = rain_heard(self.shelter);
        if self.shelter != self.rain_shelter {
            // Walking in under a roof: hand over now, not a piece later.
            // The new piece fades in over the old one's tail.
            self.rain_left = self.rain_left.min(0.15);
            self.rain_shelter = self.shelter;
        }
        self.rain_left -= frame.dt;
        if self.rain_left <= 0.0 {
            self.rain_left = (self.rain_left + bank::BED_SECONDS - bank::BED_FADE).max(0.2);
            if let Some((bed, loudness, _)) = heard {
                audio.play_flat(bed, rainfall.gain * loudness, 1.0);
            }
        }
        if let Some((_, _, drips)) = heard.filter(|(_, _, drips)| *drips > 0.0) {
            self.drip_left -= frame.dt;
            if self.drip_left <= 0.0 {
                // **A drop every second or two, not two a second.** Under
                // a canopy in a storm this used to be 82 drops in 36
                // seconds at 0.8 of the rain's own gain -- a tap left
                // running on top of the bed that already *is* the rain.
                self.drip_left = self.rng.range(DRIP_EVERY.0, DRIP_EVERY.1) / (rainfall.drips * drips).max(0.05);
                self.drip(audio, rainfall.gain * 0.45);
            }
        }
        // **The patter: drops landing round the feet, a few a second.**
        // With the bed turned down and its hiss taken off, what says
        // "rain" up close is single drops on the ground -- the owner's
        // "quieter, less noisy, more drops". A few a second and soft, not
        // the few dozen a second the rain once was: that many is a click
        // at every drop, this many is drops.
        let patter = patter_heard(self.shelter);
        if patter > 0.0 {
            self.patter_left -= frame.dt;
            if self.patter_left <= 0.0 {
                self.patter_left = self.rng.range(PATTER_EVERY.0, PATTER_EVERY.1) / (rainfall.drips * patter).max(0.05);
                self.patter(audio, rainfall.gain * PATTER_GAIN);
            }
        }

        // ---- thunder ----
        //
        // Storms only. Rain that thunders every twenty seconds is a
        // storm the weather system did not agree to.
        self.thunder_left -= frame.dt;
        if self.thunder_left <= 0.0 {
            self.thunder_left = self.rng.range(18.0, 55.0);
            if matches!(frame.weather, Weather::Storm) {
                // Muffled indoors rather than absent: a roof is not a
                // reason not to hear thunder.
                let gain = if self.outdoors { 0.85 } else { 0.45 };
                audio.play_flat(Sfx::Thunder, gain, self.jitter(0.1));
            }
        }
    }

    // -------------------------------------------------------- wildlife

    /// What the animals and the small life near the player sound like.
    ///
    /// **Its own call rather than more of `Frame`**, because only the frame
    /// loop in a world has animals to hand it, and the menu's soundscape --
    /// which builds a `Frame` too -- has none.
    ///
    /// Three things, each read off what the client already has:
    ///
    /// * **a bird going up** is a bird whose speed crossed into flight
    ///   since last frame (`in_the_air`). It is the sound of a covey
    ///   flushed by a wolf the player has not seen -- the server now puts
    ///   every bird up off anything hostile -- so it is played wherever the
    ///   bird is, not only where the player is looking;
    /// * **every animal's voice** -- a sheep bleating, a boar grunting as it
    ///   roots, a deer's blow as it bolts, a wolf's snarl as it comes, the
    ///   squeal of a wound and the last cry of a kill -- is decided by
    ///   [`Voices`], from nothing but what was drawn. The gulls' calls are
    ///   in there now too, as a gull's calm voice;
    /// * **something pushing through a bush** is heard from wherever it is,
    ///   by the same measure as the player's own (`Brush`);
    /// * **the frogs** call from wherever a frog the server sent is sitting
    ///   at ease on a warm evening ([`calls`]) -- and a frog the server has
    ///   hushed, because something moved near it, is a gap in the chorus.
    ///   The silence is decided there, for every player at the pond alike,
    ///   and only heard here;
    /// * **bees** hum from wherever one is flying round a hive. A clip of
    ///   swarm laid over itself a little before the last one ends, from a
    ///   bee picked at random, so the hum is where the cloud is and a robbed
    ///   hive -- twice the bees -- is heard as the louder one;
    /// * **bats** flutter from wherever one is on the wing;
    /// * **crickets** sing in the grass on a warm night, from wherever the
    ///   chorus is -- which is not within a few steps of a player who is
    ///   moving (`cricket_chorus`, `cricket_hush`). `air` is the country
    ///   under the player and how warm it is now, from `Critters`, which
    ///   already asks the generator for its own small life -- and the frogs
    ///   sing by the same number;
    /// * **hooves** drum under every horse that is going somewhere, ridden
    ///   or not ([`Hoofbeats`]).
    ///
    /// One slice per kind of small life rather than a struct of them: each is
    /// a list `Critters` hands over as it is, and a struct built only to pass
    /// them in would be a type with one caller.
    #[allow(clippy::too_many_arguments)]
    pub fn wildlife(
        &mut self,
        audio: &Audio,
        dt: f32,
        chunks: &ChunkManager,
        animals: &[Heard],
        buzzing: &[Vec3],
        flapping: &[Vec3],
        air: Option<(Biome, f32)>,
    ) {
        let mut aloft = Vec::with_capacity(self.aloft.len());
        for animal in animals.iter().filter(|a| a.species.flies()) {
            let was = self.aloft.iter().find(|(id, _)| *id == animal.id).map(|&(_, up)| up);
            let up = in_the_air(animal.speed, was.unwrap_or(false));
            if was == Some(false) && up {
                // The wings only: the cry that goes up with them is the
                // bird's alarm, and `Voices` has it.
                audio.play_at(Sfx::WingBeats, animal.at, 0.7, self.jitter(0.1));
            }
            aloft.push((animal.id, up));
        }
        self.aloft = aloft;

        for cry in self.voices.hear(dt, animals, self.ear, self.night, &mut self.rng) {
            // The size first and the jitter on it, as the rustle below does:
            // a fox is a fox a few per cent either way, never a wolf.
            let pitch = cry.pitch * self.jitter(0.05);
            audio.play_at(cry.sfx, cry.at, cry.gain, pitch);
        }

        // Anything within earshot pushing through leaves. Birds in the air
        // and fish are not in a bush. Nearest first, against a budget --
        // see `RUSTLES_PER_SECOND`.
        self.rustle_budget = (self.rustle_budget + RUSTLES_PER_SECOND * dt).min(RUSTLE_BURST);
        let mut brushes = Vec::with_capacity(self.brushes.len());
        let ear = self.ear;
        let mut nearest: Vec<&Heard> = animals.iter().collect();
        nearest.sort_by(|a, b| (a.at - ear).length_squared().total_cmp(&(b.at - ear).length_squared()));
        for animal in nearest {
            if animal.species.swims() || (animal.species.flies() && animal.speed > crate::logic::animal_model::AIRBORNE_SPEED) {
                continue;
            }
            if (animal.at - self.ear).length_squared() > f64::from(BRUSH_HEARING * BRUSH_HEARING) {
                continue;
            }
            let mut brush = self
                .brushes
                .iter()
                .find(|(id, _)| *id == animal.id)
                .map(|&(_, brush)| brush)
                .unwrap_or_else(Brush::new);
            let height = animal.species.height();
            let feet = animal.at.as_vec3() - Vec3::Y * (height * 0.5);
            let thickness = foliage_around(chunks, feet, height);
            if let Some(gain) = brush.advance(animal.speed * dt, animal.speed, thickness) {
                if self.rustle_budget >= 1.0 {
                    self.rustle_budget -= 1.0;
                    // A bear through a thicket is louder than a hare through
                    // grass: the same clip, at the animal's size.
                    let size = (height / 1.5).clamp(0.4, 1.2);
                    let pitch = self.jitter(0.08) / size.sqrt();
                    audio.play_at(Sfx::Rustle, animal.at, RUSTLE_GAIN * gain * size, pitch);
                }
            }
            brushes.push((animal.id, brush));
        }
        self.brushes = brushes;

        // ---- the chorus ----
        //
        // **One croak at a time from a frog picked among the singers**, as
        // it was when the frogs were the client's own: a chorus is many
        // small calls, and the part of the pond that has gone quiet is heard
        // as the calls coming only from the other side.
        self.frog_left -= dt;
        if self.frog_left <= 0.0 {
            self.frog_left = self.rng.range(0.3, 1.1);
            let hour = self.world_days.rem_euclid(1.0);
            let warmth = air.map(|(_, warmth)| warmth);
            let ear = self.ear;
            let singing: Vec<glam::DVec3> = animals
                .iter()
                .filter(|frog| (frog.at - ear).length() < f64::from(crate::audio::HEARING))
                .filter(|frog| calls(frog, hour, self.wet, warmth))
                .map(|frog| frog.at)
                .collect();
            if !singing.is_empty() {
                let at = singing[self.rng.below(singing.len())];
                audio.play_at(Sfx::FrogCroak, at, 0.45, self.jitter(0.12));
            }
        }

        self.bee_left -= dt;
        if self.bee_left <= 0.0 {
            self.bee_left = self.rng.range(0.9, 1.3);
            if !buzzing.is_empty() {
                let at = buzzing[self.rng.below(buzzing.len())];
                let loud = (0.12 * buzzing.len() as f32).min(0.6);
                audio.play_at(Sfx::Swarm, at.as_dvec3(), loud, self.jitter(0.05));
            }
        }

        // **A bat is the bird's wingbeats, smaller**: the same shove of air
        // off something flat, raised half as much again for a wing a tenth
        // the size and played quiet. Not a clip of its own, because what an
        // ear names first in a colony going up is the flutter, and the bank
        // already makes a flutter that is not a note (`bank::WingBeats`). The
        // squeak was rejected outright: a bat's call is above hearing, and
        // one a player could hear would be a whistle -- a note.
        self.bat_left -= dt;
        if self.bat_left <= 0.0 {
            self.bat_left = self.rng.range(0.35, 0.9);
            if !flapping.is_empty() {
                let at = flapping[self.rng.below(flapping.len())];
                let loud = (0.08 * flapping.len() as f32).min(0.4);
                audio.play_at(Sfx::WingBeats, at.as_dvec3(), loud, 1.5 * self.jitter(0.1));
            }
        }

        self.biome = air.map(|(biome, _)| biome);

        // ---- crickets ----
        //
        // **A bed, from somewhere in the grass.** Pieces laid end over end
        // like the rain, but each from its own spot a little way off
        // rather than in the ears, because a chorus is a field of singers
        // and the nearest of them is where the ear places it. The spot is
        // outside the hush, so a player walking through the meadow hears
        // the singing stop round them and start again behind.
        let moved = (self.ear - self.cricket_ear).with_y(0.0).length() as f32;
        self.cricket_ear = self.ear;
        let moving = dt > 0.0 && moved / dt > CRICKET_STILL && moved < 5.0;
        self.hush = cricket_hush(self.hush, moving, dt);
        self.cricket_left -= dt;
        if self.cricket_left <= 0.0 {
            self.cricket_left = (self.cricket_left + bank::BED_SECONDS - bank::BED_FADE).max(0.2);
            let loud = vegetation(self.green_share) * air.map_or(0.0, |(biome, warmth)| {
                cricket_chorus(&Night {
                    sun: self.sun,
                    warmth,
                    biome,
                    wet: self.wet,
                    shelter: self.shelter,
                    at_sea: self.water_share > AT_SEA,
                })
            });
            if loud > 0.02 {
                let angle = self.rng.range(0.0, std::f32::consts::TAU);
                let distance = self.hush + self.rng.range(1.0, 5.0);
                let at = self.ear
                    + glam::DVec3::new(f64::from(angle.cos() * distance), -1.3, f64::from(angle.sin() * distance));
                audio.play_at(Sfx::Crickets, at, loud, self.jitter(0.04));
            }
        }

        // ---- the country's own bed ----
        //
        // Three of them, and all three read the same `Air`: the heat of
        // the day, the hour, and which way the year is going. See the
        // section that defines them for why the season arrives as a
        // temperature and never as an enum.
        if let Some((biome, warmth)) = air {
            let here = Air {
                sun: self.sun,
                morning: self.morning,
                warmth,
                thaw: thawing(self.world_days),
                biome,
                wet: self.wet,
                shelter: self.shelter,
                at_sea: self.water_share > AT_SEA,
            };
            self.cicadas(audio, dt, &here);
            self.birdsong(audio, dt, &here);
            self.thaw_drip(audio, dt, &here);
        } else {
            // No chunk under the player yet, so there is no country to
            // sing. Eased down rather than cut, or walking out of a
            // world's edge would click.
            self.cicada.ease(0.0, dt);
            self.birds.ease(0.0, dt);
            self.thaw.ease(0.0, dt);
        }

        // ---- hooves ----
        let mut horses: Vec<Hoof> = animals
            .iter()
            .filter(|a| a.species == Species::Horse && (a.at - self.ear).length() < f64::from(HOOF_HEARING))
            .map(|a| {
                let feet = a.at.as_vec3() - Vec3::Y * (a.species.height() * 0.5);
                let wading = chunks
                    .block_at(feet.x.floor() as i32, (feet.y + 0.1).floor() as i32, feet.z.floor() as i32)
                    .is_some_and(types::is_liquid);
                Hoof {
                    id: a.id,
                    at: a.at,
                    speed: if wading { 0.0 } else { a.speed },
                    footing: Footing::of(self.ground_material(chunks, feet)),
                }
            })
            .collect();
        let ear = self.ear;
        horses.sort_by(|a, b| (a.at - ear).length_squared().total_cmp(&(b.at - ear).length_squared()));
        horses.truncate(HOOVES_HEARD);
        for beat in self.hooves.hear(dt, &horses) {
            audio.play_at(beat.sfx, beat.at, beat.gain, beat.pitch);
        }
    }

    // ------------------------------------------- the country's own bed

    /// The cicadas: the crickets' recording, played high and fast, laid
    /// end over end through the heat of the day.
    ///
    /// The interval is divided by [`CICADA_PITCH`] because a piece
    /// played faster *ends* earlier: laid at the crickets' spacing it
    /// would be a wall of sound with a hole in every second of it.
    fn cicadas(&mut self, audio: &Audio, dt: f32, air: &Air) {
        let loud = self.cicada.ease(cicada_chorus(air) * vegetation(self.green_share), dt);
        self.cicada_left -= dt;
        if self.cicada_left > 0.0 {
            return;
        }
        self.cicada_left =
            ((bank::BED_SECONDS - bank::BED_FADE) / CICADA_PITCH).max(0.2);
        if loud <= BED_FLOOR {
            return;
        }
        // Out in the grass rather than in the player's ears, and level
        // with the head: a cicada is in a tree or a stem, not underfoot
        // the way a cricket is.
        let angle = self.rng.range(0.0, std::f32::consts::TAU);
        let distance = self.rng.range(3.0, 9.0);
        let at = self.ear
            + glam::DVec3::new(
                f64::from(angle.cos() * distance),
                f64::from(self.rng.range(-0.5, 2.5)),
                f64::from(angle.sin() * distance),
            );
        // The pitch jitter rides *on* the shift rather than replacing
        // it, so two pieces are never quite the same insect and the
        // spacing above still holds to within a few per cent.
        audio.play_at(Sfx::Crickets, at, loud * 0.85, CICADA_PITCH * self.jitter(0.03));
    }

    /// The birds at either end of the day: single calls from all round
    /// the player, as often as the chorus is loud.
    ///
    /// **The fowl's own voice, and nothing was downloaded for this.**
    /// Same argument as the monkey's (`bank::voice_of`): what that clip
    /// *is* is a small warm-blooded thing calling in short repeated
    /// bursts from a hedge, which is what a bird in a hedge is. Played
    /// high and quiet and from a long way off, which is the difference
    /// between a hen in the yard and a thrush four gardens away.
    fn birdsong(&mut self, audio: &Audio, dt: f32, air: &Air) {
        let loud = self.birds.ease(dawn_chorus(air) * vegetation(self.green_share), dt);
        self.bird_left -= dt;
        if self.bird_left > 0.0 {
            return;
        }
        if loud <= BED_FLOOR {
            // Asked again shortly rather than never: the window opens
            // over a couple of minutes and a timer set for the gap at
            // silence would miss the first half of it.
            self.bird_left = 1.0;
            return;
        }
        let gap = BIRD_GAP.1 + (BIRD_GAP.0 - BIRD_GAP.1) * loud;
        self.bird_left = self.rng.range(gap * 0.5, gap * 1.6);
        let Some(sfx) = voice_of(Species::Fowl, Cry::Idle) else {
            return;
        };
        let angle = self.rng.range(0.0, std::f32::consts::TAU);
        let distance = self.rng.range(6.0, 22.0);
        let at = self.ear
            + glam::DVec3::new(
                f64::from(angle.cos() * distance),
                f64::from(self.rng.range(1.0, 6.0)),
                f64::from(angle.sin() * distance),
            );
        audio.play_at(sfx, at, 0.16 + 0.24 * loud, self.rng.range(1.25, 1.65));
    }

    /// The thaw: water off an edge, every second or so, while the year
    /// is warming and there is still something up there to melt.
    fn thaw_drip(&mut self, audio: &Audio, dt: f32, air: &Air) {
        let loud = self.thaw.ease(eaves_drip(air), dt);
        self.thaw_left -= dt;
        if self.thaw_left > 0.0 {
            return;
        }
        if loud <= BED_FLOOR {
            self.thaw_left = 1.0;
            return;
        }
        let gap = DRIP_GAP.1 + (DRIP_GAP.0 - DRIP_GAP.1) * loud;
        self.thaw_left = self.rng.range(gap * 0.4, gap * 1.8);
        // **The rain's own tick, from above the head.** A drop off an
        // eave and a drop out of a cloud are the same event, and the
        // difference an ear can name is where it comes from: the rain's
        // drips are placed at shoulder height round the player, and
        // these come off whatever is over them.
        let angle = self.rng.range(0.0, std::f32::consts::TAU);
        let distance = self.rng.range(1.0, 4.5);
        let at = self.ear
            + glam::DVec3::new(
                f64::from(angle.cos() * distance),
                f64::from(self.rng.range(0.8, 2.2)),
                f64::from(angle.sin() * distance),
            );
        audio.play_at(Sfx::RainTick, at, 0.18 + 0.22 * loud, self.rng.range(0.85, 1.25));
    }

    /// One drop of rain landing near the feet: low, close, and smaller
    /// than a drop off an eave -- higher, because a drop's size is its
    /// pitch (`recorded`, the drips).
    fn patter(&mut self, audio: &Audio, gain: f32) {
        let angle = self.rng.range(0.0, std::f32::consts::TAU);
        let distance = self.rng.range(1.0, 3.5);
        let at = self.ear
            + glam::DVec3::new(
                f64::from(angle.cos() * distance),
                f64::from(self.rng.range(-1.6, -0.6)),
                f64::from(angle.sin() * distance),
            );
        let pitch = self.rng.range(1.15, 1.6);
        audio.play_at(Sfx::RainTick, at, gain, pitch);
    }

    /// One drop off something over the player's head, a step or three
    /// away -- the rain's leaves, a wet cave's ceiling. Placed, because a
    /// drop is a thing that happens somewhere.
    fn drip(&mut self, audio: &Audio, gain: f32) {
        let angle = self.rng.range(0.0, std::f32::consts::TAU);
        let distance = self.rng.range(1.5, 5.0);
        let at = self.ear
            + glam::DVec3::new(
                f64::from(angle.cos() * distance),
                f64::from(self.rng.range(0.5, 2.0)),
                f64::from(angle.sin() * distance),
            );
        let pitch = self.jitter(0.2);
        audio.play_at(Sfx::RainTick, at, gain, pitch);
    }

    // ------------------------------------------------------------ mood

    /// Everything the choice of mood is made of, and nothing else.
    ///
    /// **A struct of facts rather than the whole `Frame`.** What the
    /// music should be doing when a player is bleeding out in a
    /// thunderstorm under a roof is a question about six booleans, and
    /// answering it in a test should not require a camera, a chunk
    /// manager and a sky. Pulling the facts out here is what lets
    /// [`mood_for`] be a function anybody can call with a literal.
    fn surroundings(&self, frame: &Frame<'_>) -> Surroundings {
        Surroundings {
            health_fraction: frame.health_fraction,
            outdoors: self.outdoors,
            height: frame.player.position.y as f32,
            weather: frame.weather,
            night: frame.sky.sun_elevation() <= 0.0,
            fire_near: self.fire_near,
            water_share: self.water_share,
            leaf_share: self.leaf_share,
            afloat: frame.player.in_water || frame.player.swimming,
        }
    }

    /// Re-reads what is around the player, now and then.
    ///
    /// **A sample rather than a survey.** Eight directions at four
    /// distances, one probe each: thirty-two lookups against the
    /// thousands a radius would cost, answered every second and a half
    /// rather than every frame. What it is deciding is which of two
    /// pieces of background music plays, and being a second and a half
    /// late to a coastline is not something anybody can notice -- the
    /// composer takes three seconds to believe a mood anyway.
    fn look_around(&mut self, frame: &Frame<'_>) {
        let at = frame.player.position;
        let mut water = 0;
        let mut leaves = 0;
        let mut green = 0;
        let mut probes = 0;
        let mut surface = 0;
        let mut nearest_flow = None;
        let coast = matches!(self.biome, Some(Biome::Ocean | Biome::Beach));
        let mut nearest: Option<(f32, glam::DVec3)> = None;
        for step in 0..8 {
            let angle = step as f32 * std::f32::consts::TAU / 8.0;
            for distance in [3.0f32, 7.0, 12.0, 18.0] {
                let x = (at.x + f64::from(angle.cos() * distance)).floor() as i32;
                let z = (at.z + f64::from(angle.sin() * distance)).floor() as i32;
                probes += 1;
                // The water's surface, from a little above the feet to a
                // few blocks below them: a stream down a bank or the sea
                // under a low cliff is still heard, a lake at the foot of a
                // mountain is not. The top liquid with no liquid over it.
                let feet = at.y.floor() as i32;
                for y in ((feet - 5).max(0)..=(feet + 1)).rev() {
                    let Some(block) = frame.chunks.block_at(x, y, z) else {
                        break;
                    };
                    if !types::is_liquid(block) {
                        // Ground: whatever water is under it is a cave's,
                        // and not heard from up here.
                        if types::is_collidable(block) {
                            break;
                        }
                        continue;
                    }
                    surface += 1;
                    // Depth isn't speed: a full cell can feed a lower one,
                    // and a shallow pond can be perfectly still.
                    if !coast
                        && nearest_flow.is_none_or(|(d, _)| distance < d)
                        && audible_current((x, y, z), block, |x, y, z| frame.chunks.block_at(x, y, z))
                    {
                        nearest_flow = Some((distance, glam::DVec3::new(f64::from(x) + 0.5, f64::from(y) + 0.9, f64::from(z) + 0.5)));
                    }
                    if nearest.is_none_or(|(d, _)| distance < d) {
                        nearest = Some((distance, glam::DVec3::new(f64::from(x) + 0.5, f64::from(y) + 0.9, f64::from(z) + 0.5)));
                    }
                    break;
                }
                // Water at the player's own level, because that is what
                // "out on the water" means -- a lake seen from a cliff
                // is scenery, not a crossing.
                if let Some(block) = frame.chunks.block_at(x, at.y.floor() as i32, z) {
                    if types::is_liquid(block) {
                        water += 1;
                    }
                }
                // Leaves anywhere from head height up: a canopy is
                // overhead by definition, and the trunks are not what
                // makes a forest sound like one.
                let head = (at.y + 2.0).floor() as i32;
                for y in head..(head + 6).min(CHUNK_SIZE_Y as i32 - 1) {
                    if frame.chunks.block_at(x, y, z).is_some_and(types::is_leafy) {
                        leaves += 1;
                        break;
                    }
                }
                // Anything growing, from a few steps below the feet to the
                // crowns: the ground a cricket or a cicada sits in.
                let feet = at.y.floor() as i32;
                if ((feet - 3).max(0)..(head + 6).min(CHUNK_SIZE_Y as i32 - 1))
                    .any(|y| frame.chunks.block_at(x, y, z).is_some_and(grows))
                {
                    green += 1;
                }
            }
        }
        self.water_share = water as f32 / probes as f32;
        self.leaf_share = leaves as f32 / probes as f32;
        self.green_share = green as f32 / probes as f32;
        self.surface_share = surface as f32 / probes as f32;
        self.running_water = nearest_flow.is_some();
        // Don't play a distant brook at the edge of a quiet pond.
        self.water_near = nearest_flow.or(nearest).map(|(_, at)| at);
        self.fire_near = nearest_fire(frame.chunks, at.as_vec3()).is_some_and(|((x, y, z), _)| {
            let dx = x as f32 + 0.5 - at.x as f32;
            let dy = y as f32 + 0.5 - at.y as f32;
            let dz = z as f32 + 0.5 - at.z as f32;
            dx * dx + dy * dy + dz * dz <= HEARTH_RANGE * HEARTH_RANGE
        });
    }

    /// Water that is not the player's own: a stream or a shore from where
    /// the last look around found it, or the murmur under the surface.
    ///
    /// **Laid like the crickets**, a piece every `BED_SECONDS - BED_FADE`,
    /// and **placed at the water**, so the mixer's own fall-off with
    /// distance is the whole of how loud it is: a brook three blocks off is
    /// near, the sea eighteen off is a wash behind the meadow, and walking
    /// away from either lets it go without a number here deciding when.
    /// Before these the water made no sound at all unless the player was in
    /// it -- a river was a picture.
    fn water(&mut self, audio: &Audio, frame: &Frame<'_>) {
        self.water_left -= frame.dt;
        if self.water_left > 0.0 {
            return;
        }
        self.water_left = (self.water_left + bank::BED_SECONDS - bank::BED_FADE).max(0.2);
        if frame.player.submerged {
            // In the ears and nowhere else: under water the surface beds
            // are what is above, and the mixer already muffles them.
            audio.play_flat(Sfx::Underwater, 0.8, self.jitter(0.03));
            return;
        }
        let Some(at) = self.water_near else {
            return;
        };
        if let Some(bed) = water_bed(self.surface_share, self.running_water, self.biome) {
            let gain = if bed == Sfx::Surf {
                // This clip already contains a whole breaker. Cross-fading
                // the next one over its tail made every beach a constant roar.
                self.water_left += bank::BED_FADE + self.rng.range(2.0, 5.0);
                0.55
            } else { 0.9 };
            audio.play_at(bed, at, gain, self.jitter(0.03));
        }
    }

    /// Sends a mood only once it has been true for a moment.
    ///
    /// Three seconds of hysteresis, because every one of the tests above
    /// can flicker: walking under a tree, a health bar hovering on the
    /// threshold, the sun sitting exactly on the horizon. Without this
    /// the composer would be told to fade out and start again every few
    /// frames, and the music would never actually play.
    fn push_mood(&mut self, audio: &Audio, wanted: Mood, dt: f32) {
        if wanted == self.mood {
            self.candidate = wanted;
            self.candidate_held = 0.0;
            return;
        }
        if wanted == self.candidate {
            self.candidate_held += dt;
            if self.candidate_held >= 3.0 {
                self.mood = wanted;
                self.candidate_held = 0.0;
                audio.set_mood(wanted);
            }
        } else {
            // The frame a candidate first appears counts towards its
            // own hold. Starting the clock at zero instead would make
            // the threshold depend on the frame rate, which is exactly
            // the sort of thing that works on the machine it was
            // written on.
            self.candidate = wanted;
            self.candidate_held = dt;
        }
    }

    // ----------------------------------------------------------- pieces

    /// A pitch multiplier within `spread` either side of unity.
    ///
    /// Applied to nearly everything. Three recorded variants stop the
    /// ear finding a loop; a per-play pitch shift stops it finding the
    /// three.
    fn jitter(&mut self, spread: f32) -> f32 {
        1.0 + self.rng.range(-spread, spread)
    }

    /// What the player is standing on.
    ///
    /// Looks down rather than at one cell, because what is under the
    /// feet is often not what is being stood on: a tuft of grass, a
    /// pebble or a layer of snow occupies the cell the feet are in, and
    /// the ground is the next one down. Three cells is enough for any of
    /// those and cheap enough to do on every footfall.
    fn ground_material(&self, chunks: &ChunkManager, feet: Vec3) -> Material {
        let x = feet.x.floor() as i32;
        let z = feet.z.floor() as i32;
        // Start slightly below the feet: exactly at `feet.y` is the
        // boundary, and floating-point puts it on either side of it.
        let from = (feet.y - 0.05).floor() as i32;
        for y in (from - 2..=from).rev() {
            let Some(block) = chunks.block_at(x, y, z) else {
                continue;
            };
            if types::is_air(block) || types::is_liquid(block) {
                continue;
            }
            return Material::of(block);
        }
        // Nothing under the feet at all -- a chunk that has not arrived,
        // or the moment of stepping off the edge of the world. Soil is
        // the least surprising thing to be wrong about.
        Material::Dirt
    }

    // ------------------------------------------------- one-off events
    //
    // These are here rather than at their call sites only because they
    // want the pitch jitter, which needs the generator this owns.

    /// A block finished coming apart. `was` is what used to be there.
    ///
    /// **Two sounds, not one, where the material has debris to shed.** The
    /// break is the blow that finished it; the crumble laid under it is
    /// what falls afterwards -- scree off the face of a cut, soil off a
    /// bank, a board cracking through. Without it a pick through a cliff
    /// was a series of clean taps, which is what a hammer on a worktop
    /// sounds like and not what a mine does. It is quiet (the recordings
    /// are trimmed low and this is quieter again), it is only the five
    /// materials that have one (`bank::CRUMBLES` says why glass and metal
    /// do not), and it is pitched apart from the break so the two do not
    /// read as one longer knock.
    pub fn on_block_broken(&mut self, audio: &Audio, cell: (i32, i32, i32), was: BlockId) {
        let material = Material::of(was);
        audio.play_at_block(Sfx::Material(Impact::Break, material), cell, 1.0, self.jitter(0.1));
        // Turf has no crumble of its own and sheds the soil under it
        // (`bank::sod_of`): a sod lifted out of a meadow was a handful of
        // dry leaves and no earth at all.
        if let Some(crumble) = crumble_of(material).or_else(|| bank::sod_of(was).and_then(crumble_of)) {
            audio.play_at_block(crumble, cell, 0.45, self.jitter(0.12) + 0.1);
        }
    }

    /// Something let go: a roof nobody was holding up, a column of sand
    /// peeling away, a board that had burned through. `block` is what is
    /// falling.
    ///
    /// **The crumble on its own and at full weight.** A break has a blow
    /// in front of it and this has nothing -- the world simply gave way --
    /// so what the player hears is the debris, and it has to be loud
    /// enough to be a warning rather than a texture: the whole reason to
    /// carry logs into a mine is that a gallery might come down, and a
    /// collapse nobody heard is a mechanic that only exists in the death
    /// screen. A material with no crumble (an ingot dislodged, a pot off a
    /// shelf) falls quietly, which is what it would do.
    pub fn on_gave_way(&mut self, audio: &Audio, at: glam::DVec3, block: BlockId) {
        if let Some(crumble) = crumble_of(Material::of(block)) {
            audio.play_at(crumble, at, 1.0, self.jitter(0.1));
        }
    }

    /// A quarter came off a block somebody is digging
    /// (`dig::took_a_slice`).
    ///
    /// **The debris and not a second blow.** Every swing already knocks
    /// (`Impact::Dig`, played by the hand that swung); what a quarter coming
    /// away adds is the stuff falling off the face -- scree off rock, a
    /// shovelful of soil, gravel running, sand pouring -- which is exactly
    /// what [`crumble_of`] already holds for those four materials. So the
    /// crumble, quieter than under a break (it is a quarter of the block)
    /// and pitched a little up for the same reason.
    ///
    /// Rejected: **four new recordings of "a chunk coming off"**. They would
    /// be the same four materials giving way, which the crumbles already
    /// are, and the recordings are held to a budget
    /// (`the_recordings_stay_a_modest_download`); reusing them costs nothing.
    /// Turf borrows soil's (`bank::slice_of`); a material with nothing to shed
    /// -- none of the ones that dig in slices, and
    /// `every_block_that_digs_in_slices_has_a_sound_for_a_quarter_coming_off`
    /// holds that -- would fall silent rather than play something wrong.
    pub fn on_slice_taken(&mut self, audio: &Audio, cell: (i32, i32, i32), was: BlockId) {
        if let Some(crumble) = crate::audio::bank::slice_of(Material::of(was)) {
            audio.play_at_block(crumble, cell, SLICE_GAIN, self.jitter(0.12) + 0.15);
        }
    }

    /// The grass cut off a turf (`garden::MOWN`).
    ///
    /// **The sound of a tuft being pulled**, because that is what came off:
    /// the mow takes a tuft's time (`garden::mow_seconds`) for the same
    /// reason. It arrives as a turf turning into the same turf with one bit
    /// set, and it went down the placement path -- so a player cutting a
    /// meadow heard a block of turf being *set down* on every swing, which is
    /// half of why the cut did not register at all.
    pub fn on_mown(&mut self, audio: &Audio, cell: (i32, i32, i32)) {
        let material = Material::of(types::BLOCK_TALL_GRASS);
        audio.play_at_block(Sfx::Material(Impact::Break, material), cell, 1.0, self.jitter(0.1));
    }

    /// A block appeared.
    pub fn on_block_placed(&mut self, audio: &Audio, cell: (i32, i32, i32), block: BlockId) {
        audio.play_at_block(
            Sfx::Material(Impact::Place, Material::of(block)),
            cell,
            0.85,
            self.jitter(0.1),
        );
    }

    /// The player lost `amount` of health.
    ///
    /// **A blow is heard; a drain is not a drum roll.** Every drop in health
    /// played the heavy punch, and health also goes to illness, cold, thirst
    /// and a bleeding cut a crumb a tick -- so a sick player heard a punch a
    /// dozen times a second ("звук урона слишком быстрый"). Now the crumbs are
    /// owed up to a whole point before they are heard, and nothing is heard
    /// more often than `HURT_GAP_SECONDS`. A real blow (`HURT_BLOW` or more)
    /// is heard at once, gap permitting.
    pub fn on_hurt(&mut self, audio: &Audio, amount: f32) {
        if self.hurt_due(amount, std::time::Instant::now()) {
            audio.play_flat(Sfx::Hurt, 0.8, self.jitter(0.08));
        }
    }

    /// Whether a swimming stroke's splash is due this frame: once a stroke,
    /// as the stroke clock -- the figure's, `swim_strokes_per_second` at
    /// this pace -- reaches the catch (`SWIM_GLIDE`), and only for a swimmer
    /// going somewhere. See [`shortest_swim_gap`].
    pub(super) fn swim_stroke_due(&mut self, dt: f32, horizontal: f32) -> bool {
        use crate::logic::player_pose::{swim_strokes_per_second, SWIM_GLIDE};
        let before = self.swim_stroke;
        self.swim_stroke = (before + dt * swim_strokes_per_second(horizontal)).rem_euclid(1.0);
        before < SWIM_GLIDE && self.swim_stroke >= SWIM_GLIDE && horizontal > 0.3
    }

    /// Whether a loss of `amount` now is heard, and the owing that goes with
    /// it. Split out so the rule can be tested without an audio device.
    fn hurt_due(&mut self, amount: f32, now: std::time::Instant) -> bool {
        self.hurt_owed += amount.max(0.0);
        let rested = self
            .hurt_at
            .is_none_or(|at| now.saturating_duration_since(at).as_secs_f32() >= HURT_GAP_SECONDS);
        if rested && (amount >= HURT_BLOW || self.hurt_owed >= 1.0) {
            self.hurt_owed = 0.0;
            self.hurt_at = Some(now);
            true
        } else {
            false
        }
    }

    /// **A bolt of lightning came down there.** The flash is the sky's
    /// (`engine::sky::Sky::strike`); what is queued here is the noise,
    /// to be played when it arrives -- see `cracks`.
    ///
    /// The delay is worked out from where the player is *now* rather
    /// than where they will be when it lands, which is wrong by the
    /// width of a few paces and right by the whole of what matters: a
    /// player running from a storm is not outrunning its sound.
    pub fn lightning(&mut self, at: glam::DVec3, ear: glam::DVec3) {
        let distance = (at - ear).length() as f32;
        if distance > primitive_shared::lightning::HEARD_WITHIN {
            return;
        }
        self.cracks
            .push((at, primitive_shared::lightning::thunder_delay(distance)));
    }

    /// A swing that landed on something alive.
    pub fn on_strike(&mut self, audio: &Audio, connected: bool) {
        if connected {
            audio.play_flat(Sfx::Hit, 0.7, self.jitter(0.1));
        } else {
            audio.play_flat(Sfx::Swing, 0.5, self.jitter(0.12));
        }
    }
}

/// How hard it is raining, as the ear hears it.
#[derive(Debug, Clone, Copy)]
struct Rainfall {
    /// How loud the bed plays.
    gain: f32,
    /// Drips a second off the eaves, where there are eaves.
    drips: f32,
}

/// How hard it is raining, from the weather and the wind.
///
/// **The same curve the rain on the screen uses.** The particles are
/// dropped at `weather.intensity() * (0.65 + 0.5 * wind.strength)` (see
/// `lib.rs`, where the rain is emitted), and rain that thickens in the
/// window while the sound of it stays exactly level is worse than
/// either alone -- the eye and the ear disagreeing is the kind of wrong
/// nobody can name and everybody notices.
///
/// **A squall multiplies it; a calm does not switch it off.** Rain with
/// no wind in it is still rain, and the quiet end of this is two thirds
/// of a squall's loudness -- steadier, not absent. Weather that is not wet
/// at all is the caller's business: this is never asked.
///
/// This used to answer drops a second and a gain per drop, when the rain
/// was drops. The bed has no drops to count, so what the squall now moves
/// is the loudness of the band and how often the eaves drip.
///
/// **About half what it was.** At `0.45 + 0.4 x intensity` an open-sky
/// shower rendered at -22.5 dBFS, a storm at -20.4 -- twenty-five dB over
/// a footstep on grass, so that a drizzle drowned the player's own feet.
/// The owner's word was "too loud and too noisy"; the measurement is
/// `measure_the_rain_as_heard`, and the ceiling it is now held to is
/// `open_rain_is_a_murmur_with_drops_in_it_and_a_roof_is_where_it_drums`.
fn raining(intensity: f32, wind: f32) -> Rainfall {
    let wind = wind.clamp(0.0, 1.0);
    let squall = 0.65 + 0.5 * wind;
    Rainfall {
        gain: (0.26 + 0.24 * intensity.clamp(0.0, 1.0)) * squall,
        drips: (0.6 + 1.4 * intensity.clamp(0.0, 1.0)) * squall,
    }
}

/// How the rain reaches the player where they stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shelter {
    /// Nothing overhead.
    Open,
    /// Leaves overhead and sky through them: the rain, and drops falling
    /// off the canopy.
    Canopy,
    /// A roof or an overhang, with open sky a few steps away.
    Roofed,
    /// No sky anywhere near: deep in a house, a mine, a cave.
    Enclosed,
}

/// Where the rain can be heard from, a few steps from the player, and at
/// what reach.
const SHELTER_PROBES: [f32; 2] = [3.0, 6.0];

/// How the rain reaches a player at `position`.
///
/// **Three questions, cheapest first**: is there sky straight up; if so,
/// is some of what is up there leaves; if not, is there sky a few steps
/// away in any direction. The last is sixteen columns, and it is asked
/// only under a roof, every half a second.
fn shelter_at(chunks: &ChunkManager, position: Vec3) -> Shelter {
    let overhead = sky_visible(chunks, position);
    let leaves = overhead && canopy_over(chunks, position);
    let open_nearby = if overhead {
        0
    } else {
        let mut open = 0;
        for step in 0..8 {
            let angle = step as f32 * std::f32::consts::TAU / 8.0;
            for reach in SHELTER_PROBES {
                let probe = position + Vec3::new(angle.cos() * reach, 0.0, angle.sin() * reach);
                if sky_visible(chunks, probe) {
                    open += 1;
                }
            }
        }
        open
    };
    shelter_from(overhead, leaves, open_nearby)
}

/// The decision [`shelter_at`] makes, out of the facts it gathers -- apart,
/// so it can be asked with literals.
fn shelter_from(overhead: bool, leaves: bool, open_nearby: usize) -> Shelter {
    match (overhead, leaves) {
        (true, true) => Shelter::Canopy,
        (true, false) => Shelter::Open,
        (false, _) if open_nearby > 0 => Shelter::Roofed,
        (false, _) => Shelter::Enclosed,
    }
}

/// Any leaves in the column over the player's head?
fn canopy_over(chunks: &ChunkManager, position: Vec3) -> bool {
    let x = position.x.floor() as i32;
    let z = position.z.floor() as i32;
    let head = (position.y + 1.6).floor() as i32;
    let top = (head + ROOF_PROBE).min(CHUNK_SIZE_Y as i32 - 1);
    ((head + 1)..=top).any(|y| chunks.block_at(x, y, z).is_some_and(types::is_leafy))
}

/// Which rain bed a shelter hears, how loud against the open sky, and how
/// much of the rain's dripping reaches it.
///
/// **Under a roof the rain is the other bed, not the same one quieter.**
/// Turning the open-sky rain down leaves its hiss in, and a hiss is what
/// says "outside". What a roof leaves is the patter on it and a dull
/// rush, and the odd heavy drop off the edge -- which is only noticed
/// because the bed has gone quiet enough to notice one.
///
/// **The rain is loudest where it lands on something over you.** Under
/// open sky it is a murmur off a distance with drops near the feet; under
/// leaves it is the leaves; under a roof it is the roof, at the bed's
/// full level -- the other way round from how it was, when the open sky
/// was the loudest place to stand and the roof three quarters of it.
/// What a player listens to in rain is the thing they are under.
fn rain_heard(shelter: Shelter) -> Option<(Sfx, f32, f32)> {
    match shelter {
        Shelter::Open => Some((Sfx::Rain, 0.85, 0.0)),
        Shelter::Canopy => Some((Sfx::Rain, 1.0, 1.4)),
        Shelter::Roofed => Some((Sfx::RainSheltered, 1.0, 0.5)),
        Shelter::Enclosed => None,
    }
}

/// How much of the rain's patter round the feet a shelter hears: all of
/// it under open sky, some under leaves (the canopy catches most of the
/// drops and lets them fall as drips, [`rain_heard`]), none under a roof,
/// whose bed already *is* the patter on it.
fn patter_heard(shelter: Shelter) -> f32 {
    match shelter {
        Shelter::Open => 1.0,
        Shelter::Canopy => 0.4,
        Shelter::Roofed | Shelter::Enclosed => 0.0,
    }
}

/// How strong the wind has to be before it howls anywhere.
const HOWLING: f32 = 0.8;

/// How far above the sea the ground counts as high, for the wind.
///
/// Forty blocks: the height at which a hill stops being a rise in a meadow
/// and becomes somewhere the wind has nothing in its way.
const HIGH_GROUND: f32 = primitive_shared::worldgen::SEA_LEVEL as f32 + 40.0;

/// How loud each of the wind's three beds should be, 0..1, before
/// [`WIND_BED_GAIN`].
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct WindBeds {
    /// The air itself over open ground: the steady breeze.
    pub air: f32,
    /// The leaves of a wood, moved by it.
    pub leaves: f32,
    /// The moan round a ridge, or round the walls in a storm.
    pub howl: f32,
}

/// Where each bed sits against the others, as gains on a clip already
/// levelled by `recorded`.
///
/// **Measured against a footstep, which is the point.** Walking on bare
/// ground is -49 dBFS over a stretch; a background has to sit under that
/// or it is a foreground. With these, in a wind of 0.65
/// (`scenario::ambience_tests`): the wind over a meadow averages -53 with
/// its loudest half second at -46, where the gusts alone used to reach
/// -38; a wood's leaves -58 with a top of -51 (was -38); a storm's wind at
/// most -40 (was -31), under a rain bed of -24. Twice these was tried
/// first and put the meadow's wind level with the footsteps.
const WIND_BED_GAIN: [f32; 3] = [0.055, 0.05, 0.045];

#[inline]
fn smoothstep(low: f32, high: f32, x: f32) -> f32 {
    let t = ((x - low) / (high - low)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The wind's three beds, from how hard it blows and where the player is.
///
/// **A wood is a level, not a count.** `leaf_share` is the share of a ring
/// of probes that came back leaves, and it is put through a curve that is
/// full by half: a dense forest and a thin one sound the same *size*, and
/// only the thin one lets the open-ground air through as well. The leaves
/// were once a kind of gust that a wood made come oftener (a gap times
/// 0.6); nothing about that stopped a wood in a gale being a wall.
///
/// **A calm is nearly silent, not silent**: a breath of leaves in a wood,
/// nothing at all in the open. The air comes in from a strength of about
/// a tenth and is full by two thirds; the howl wants a storm, a gale, or
/// a fair wind on high ground. Indoors, only a storm's howl is heard, and
/// only under a roof with the open a few steps off.
pub fn wind_beds(strength: f32, height: f32, leaf_share: f32, storm: bool, outdoors: bool, shelter: Shelter) -> WindBeds {
    let strength = if strength.is_finite() { strength.clamp(0.0, 1.0) } else { 0.0 };
    let breath = smoothstep(0.1, 0.65, strength);
    let ridge = smoothstep(HIGH_GROUND - 12.0, HIGH_GROUND + 8.0, height);
    let howling = if storm { 1.0 } else { smoothstep(HOWLING - 0.2, HOWLING, strength).max(ridge * smoothstep(0.3, 0.6, strength)) };
    if !outdoors {
        let howl = if shelter == Shelter::Roofed { 0.35 * howling * strength } else { 0.0 };
        return WindBeds { air: 0.0, leaves: 0.0, howl };
    }
    let wood = smoothstep(0.1, 0.5, if leaf_share.is_finite() { leaf_share } else { 0.0 });
    WindBeds {
        // Trees take most of the wind off the ground under them, and
        // where it howls the howl is what the air has become.
        air: breath * (1.0 - 0.7 * wood) * (1.0 - 0.6 * howling),
        leaves: wood * (0.15 + 0.85 * breath) * (1.0 - 0.4 * howling),
        // A wood breaks a gale too: under trees the moan is overhead and
        // a little away, not round the head.
        howl: howling * (0.4 + 0.6 * strength) * (1.0 - 0.4 * wood),
    }
}

/// One gust: which recording, how much of the gust's gain, at what pitch.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gust {
    pub sfx: Sfx,
    pub gain: f32,
    pub pitch: f32,
}

/// What kind of gust comes, given the beds and two random numbers.
///
/// **Several characters from four recordings of each**, by the cheapest
/// variation there is -- the rate they are played at. A gust slowed to
/// three quarters is a deep push of air through the whole valley; at
/// speed it is a sharp short one; the howl played a fifth high is the
/// whistle round a ridge's rocks; and in a wood the gust is the leaves
/// surging rather than the air. Picked by where the beds are, so a gust
/// belongs to the place it is heard in. None in a calm.
pub fn gust_for(beds: WindBeds, roll: f32, colour: f32) -> Option<Gust> {
    let total = beds.air + beds.leaves + beds.howl;
    if total < 0.08 {
        return None;
    }
    let pick = roll.clamp(0.0, 1.0) * total;
    let colour = colour.clamp(0.0, 1.0);
    Some(if pick < beds.howl {
        if colour < 0.5 {
            Gust { sfx: Sfx::WindHowl, gain: 0.9, pitch: 1.15 + 0.2 * colour }
        } else {
            Gust { sfx: Sfx::WindHowl, gain: 1.0, pitch: 0.8 + 0.2 * colour }
        }
    } else if pick < beds.howl + beds.leaves {
        Gust { sfx: Sfx::WindBreeze, gain: 0.9, pitch: 0.9 + 0.2 * colour }
    } else if colour < 0.4 {
        Gust { sfx: Sfx::Wind, gain: 1.1, pitch: 0.72 + 0.15 * colour }
    } else {
        Gust { sfx: Sfx::Wind, gain: 1.0, pitch: 0.9 + 0.3 * (colour - 0.4) }
    })
}

/// The wind's three beds, laid end over end, each eased like the
/// crickets so that walking into a wood or up onto a ridge is a crossfade
/// of three seconds and never a switch.
///
/// **Pieces at a pitch drawn fresh each time, from four recordings never
/// played twice running**, at an interval drawn fresh each time: there is
/// no period anywhere for a loop to have.
#[derive(Debug, Clone, Copy, Default)]
pub struct Winds {
    levels: [Level; 3],
    left: [f32; 3],
}

/// How long each bed's recordings run, in seconds -- `recorded` has them
/// at 3.4 to 3.6, 3.0 and 3.5 -- less the swell each fades in and out
/// over, so a piece starts as the last one leaves.
const WIND_PIECE: [f32; 3] = [2.7, 2.3, 2.8];

impl Winds {
    pub fn hear(&mut self, audio: &Audio, dt: f32, beds: WindBeds, ear: glam::DVec3, rng: &mut Rng) {
        let wanted = [beds.air, beds.leaves, beds.howl];
        let sounds = [Sfx::Wind, Sfx::WindBreeze, Sfx::WindHowl];
        for bed in 0..3 {
            let level = self.levels[bed].ease(wanted[bed], dt);
            self.left[bed] -= dt;
            if self.left[bed] > 0.0 {
                continue;
            }
            let pitch = rng.range(0.85, 1.12);
            // A piece played faster ends sooner: the spacing follows it,
            // or the bed has holes (see `CICADA_PITCH`).
            self.left[bed] = WIND_PIECE[bed] / pitch * rng.range(0.85, 1.0);
            if level <= BED_FLOOR {
                continue;
            }
            // Round the player rather than in the ears, a step or two off
            // on a side drawn fresh, so the bed moves about the head the
            // way air does -- and within `NEAR`, so placing it costs it
            // nothing of its level.
            let angle = rng.range(0.0, std::f32::consts::TAU);
            let at = ear + glam::DVec3::new(f64::from(angle.cos() * 2.0), 1.5, f64::from(angle.sin() * 2.0));
            audio.play_at(sounds[bed], at, level * WIND_BED_GAIN[bed], pitch);
        }
    }
}

/// How thick the foliage is around a body standing at `feet` and
/// `height` tall: one for leaves, about half for tall stems at the feet,
/// nothing for open air.
///
/// **What can be pushed through, not what is green.** A leaf block is
/// `Slow, not solid` (see `types::is_collidable`); so are grasses, reeds
/// and crops. Turf is solid and is walked *on*, and a block of snow is
/// not a bush.
fn foliage_around(chunks: &ChunkManager, feet: Vec3, height: f32) -> f32 {
    let x = feet.x.floor() as i32;
    let z = feet.z.floor() as i32;
    let bottom = (feet.y + 0.05).floor() as i32;
    let top = (feet.y + height.max(0.5) - 0.05).floor() as i32;
    let mut thickest = 0.0f32;
    for y in bottom..=top {
        if let Some(block) = chunks.block_at(x, y, z) {
            thickest = thickest.max(brushes(block));
        }
    }
    thickest
}

/// How much one block brushes against a body pushing through it.
fn brushes(block: BlockId) -> f32 {
    if types::is_leafy(block) {
        return 1.0;
    }
    if types::is_air(block) || types::is_liquid(block) || types::is_collidable(block) {
        return 0.0;
    }
    // **Ankle-high grass makes no noise.** Every plant of grass material
    // used to rustle, and a meadow is grass in nearly every cell: walking
    // anywhere in the open was a continuous swish that said nothing about
    // where the player was. What a body actually pushes through is a plant
    // it meets with its shins or higher -- the two-cell plants (reeds,
    // nettle, bracken, fireweed, cattail) and the big grasses that stand
    // as tall. A tuft brushed by a boot is below the noise floor of the
    // footstep that is already playing over it.
    let kind = types::block_kind(block);
    //
    // **And the tall ones softly.** At 0.55 of a bush, a stride through
    // elephant grass was five rustles a second ten decibels over the
    // footsteps under them: a meadow walked through was a roar of dry
    // leaves. Grass is soft and bends away; a bush's twigs are what crack.
    if types::is_tall_plant(block)
        || matches!(kind, types::BLOCK_ELEPHANT_GRASS | types::BLOCK_TUSSOCK_GRASS | types::BLOCK_REEDS)
    {
        0.3
    } else {
        0.0
    }
}

/// Blocks moved through foliage between one rustle and the next.
///
/// A little under a stride: a body in a thicket is in contact with it the
/// whole time, and a rustle per footstep left gaps a bush does not have.
///
/// **It was 0.8**, which at a walk is five rustles a second against two
/// footsteps -- the rustle, not the step, set the rhythm of walking
/// through anything. A stride and a bit keeps a body in a thicket in
/// contact with it and lets the step be the beat.
pub const BRUSH_STRIDE: f32 = 1.1;

/// How loud the player's own rustle is, at full thickness and speed.
///
/// Five-eighths of the 0.8 it was: with the stride above, a walk through
/// tall grass now sits at about the level of the footsteps under it
/// rather than ten decibels over them (`scenario::ambience_tests`).
const RUSTLE_GAIN: f32 = 0.5;

/// Animals' rustles a second, across everything in earshot, and how many
/// may come at once.
///
/// **A budget, as the cries have** (see [`CRIES_PER_SECOND`]). Every body
/// in a bush rustled on its own stride with nothing over them, so a herd
/// of deer moving through a wood was a dozen rustles a second -- the same
/// sum-without-a-cap the cries were given a budget for. The nearest are
/// asked first, so what is spent is spent on what is close.
const RUSTLES_PER_SECOND: f32 = 3.0;
const RUSTLE_BURST: f32 = 3.0;

/// Slower than this, pushing through leaves makes no sound: standing in a
/// hedge, swaying.
pub const BRUSH_SPEED: f32 = 0.4;

/// The speed a rustle is at its loudest. Through leaves at a third of a
/// walk that is barely reached, which is right: forcing through a bush is
/// loud, easing through it is not.
pub const BRUSH_LOUD: f32 = 3.0;

/// One body pushing through foliage.
///
/// **By distance, like a footstep**, so a run through a thicket rustles
/// oftener than a creep through it -- and loudness by speed, so it also
/// rustles harder. Entering is heard at once: the first leaves touched are
/// the ones that say there is a bush there.
#[derive(Debug, Clone, Copy)]
pub struct Brush {
    travelled: f32,
}

impl Brush {
    pub fn new() -> Brush {
        Brush { travelled: BRUSH_STRIDE }
    }

    /// `moved` blocks at `speed` through foliage `thickness` thick (see
    /// [`foliage_around`]). A gain when this movement rustles.
    pub fn advance(&mut self, moved: f32, speed: f32, thickness: f32) -> Option<f32> {
        if thickness <= 0.0 {
            // Out of it: the next leaf touched is heard straight away.
            self.travelled = BRUSH_STRIDE;
            return None;
        }
        if speed < BRUSH_SPEED {
            return None;
        }
        self.travelled += moved;
        if self.travelled < BRUSH_STRIDE {
            return None;
        }
        self.travelled = 0.0;
        Some(thickness * (speed / BRUSH_LOUD).clamp(0.25, 1.0))
    }
}

impl Default for Brush {
    fn default() -> Self {
        Brush::new()
    }
}

/// How far away an animal pushing through a bush is heard.
const BRUSH_HEARING: f32 = 20.0;

// ------------------------------------------------------------- voices

/// Cries a second, on average, across every animal in earshot -- and how
/// many may come at once.
///
/// **A budget, because a herd is many throats.** Twenty sheep calling at
/// their own rates is a wall of bleating, and a herd bolting is twenty
/// alarms in one frame. One and a half a second, three at once, keeps a
/// meadow a meadow; a wound and a death are not charged to it, because
/// those are the answer to something the player did and have to be heard.
const CRIES_PER_SECOND: f32 = 1.5;
const CRY_BURST: f32 = 3.0;

/// After one of a species raises the alarm, how long the rest of its herd
/// is taken to be saying the same thing.
const HERD_ALARM: f32 = 1.2;

/// How long after a blow an animal that vanishes is taken to have died of
/// it, rather than to have walked out of range.
///
/// Snapshots arrive twenty times a second and a carcass replaces a dead
/// animal in the next one; a second and a half is room for a slow link and
/// no room for a hare that was struck, fled and was then forgotten at the
/// edge of the interest radius.
const DEATH_WINDOW: f32 = 1.5;

/// How far a calm call is listened for. A hunter's cry and a wound carry to
/// the edge of hearing; grazing does not need to.
const IDLE_RANGE: f32 = 32.0;

/// How close a charge has to start to be a threat to *you*.
const THREAT_RANGE: f32 = 20.0;

/// How often a night hunter that is *stalking* -- circling a person, or the
/// edge of a fire -- is picked to howl, against its calm night rate
/// (`idle_chance`, 0.15 for a wolf).
///
/// **The warning is the sound.** A pack circling a camp in the dark is two
/// shapes nobody can see, and the only way a player at the fire knows the
/// ring is there -- and that it is *closing*, as the howls come from nearer
/// -- is to hear it. At the calm rate a pair walking the ring said something
/// once a minute, which is no warning; at this it is every few seconds from
/// somewhere round the dark, and the one that falls silent is the one
/// coming in (a charge is `Cry::Threat`, not a howl).
///
/// Rejected: *eyes that glint at the edge of the light.* It is the picture
/// everybody has, and the renderer has no cheap way to draw a lit point on
/// an animal the night has darkened: the animal models are lit as the world
/// is, and a pair of unlit texels would need a second pass or a new vertex
/// flag through every model. A voice needed a byte the wire already had.
const STALKING_HOWL: f32 = 0.7;

/// ...and how far off a stalking hunter is listened for: the whole of
/// hearing, where a calm call stops at `IDLE_RANGE`. The ring round a fire
/// is inside either; a pack working round a sleeper from further off is the
/// one worth hearing at the edge of it.
const STALKING_RANGE: f32 = crate::audio::HEARING;

/// Blocks from the ears at which an animal that minds company is walked up to.
const APPROACHED: f64 = 4.0;

/// Does this animal say something when somebody walks up to it? See `hear`.
fn snorts_at_company(species: Species) -> bool {
    species == Species::Horse
}

/// How often one of a species, picked while calm, actually says something.
///
/// **By what it is, and by the hour.** A sheep and a hen talk all day; a
/// deer barely does; a wolf howls after dark and not before; a lion roars
/// at night and only now and then by day. A hare and a fish say nothing
/// calm at all, and have no calm voice to say it with.
fn idle_chance(species: Species, night: bool) -> f32 {
    match species {
        Species::Sheep => 0.5,
        Species::Fowl => 0.55,
        Species::Boar => 0.35,
        Species::Deer => 0.12,
        Species::Zebra => 0.25,
        // A herd blowing and snorting as it grazes. The whinny is its alarm
        // now that it has a voice of its own; a calm horse is the snort, and
        // that is how a player on a hill learns there are horses below
        // without the herd sounding frightened.
        Species::Horse => 0.2,
        Species::Antelope => 0.08,
        Species::Bear => 0.12,
        Species::Gull => 0.7,
        Species::Wolf => {
            if night {
                0.15
            } else {
                0.0
            }
        }
        Species::Lion => {
            if night {
                0.2
            } else {
                0.03
            }
        }
        // **The one animal that is louder at night than by day**, and the
        // only reason it has a calm voice at all: a rat is the thing you
        // hear and cannot see. By day it is out of the walls and running,
        // and running animals here say nothing calm.
        Species::Rat => {
            if night {
                0.45
            } else {
                0.0
            }
        }
        // **The loudest calm animal in the world, and the point of it.** A
        // troop in the crowns chatters at each other all day about nothing,
        // and a player who has learned the sound knows there is a grove over
        // the dune before they can see one. What it *also* means -- because
        // the same voice is the alarm (`bank::voice_of`) -- is that a troop going
        // off all at once is something under the trees that is not you, and
        // there is no other warning of that on a coast with no wolves.
        Species::Monkey => 0.6,
        // **A flock on a pond talks the whole time it is feeding**, and it is
        // how a player finds water in a wood before they see it -- and a
        // pond gone quiet with the ducks still on it is a flock that is
        // watching something.
        Species::Duck => {
            if night {
                0.15
            } else {
                0.45
            }
        }
        // The bark of a fox at night -- a short string of them from the
        // dark, a few times a night and never by day. The wolf's bark,
        // higher (`bank::throat_of`, where the scream is argued out).
        Species::Fox => {
            if night {
                0.08
            } else {
                0.0
            }
        }
        // A grunt now and then from the willows. The rut's bellow is the
        // autumn's, and the soundscape does not know the season -- so the
        // calm voice is the quiet one.
        Species::Elk => 0.05,
        // **The frog's calm voice is the chorus, and only the chorus.** A
        // frog is the loudest thing in a marsh after dark, and what makes it a
        // mechanic rather than an ambience is that it stops (`Attitude::Alert`
        // on the wire, from the server's hush) -- which is `calls`, fed to the
        // chorus in `wildlife`. A chance here as well would voice every frog
        // twice, once through a slot it does not have (`voice_of` gives it no
        // idle) and once as the croak.
        Species::Frog
        // A crab says nothing, ever. It has no voice at all, and what a
        // beach at night sounds like is the surf.
        | Species::Crab
        // A beaver has no calm voice a player hears over the water: what it
        // has is the tail, and that is its alarm (`bank::voice_of`).
        | Species::Beaver
        | Species::Hare
        | Species::Fish
        | Species::Cod
        | Species::Trout
        | Species::Pike
        | Species::Herring => 0.0,
        // **A squirrel scolds the wood all day**, and like the monkey's chatter
        // its calm voice and its alarm are one clip (`bank::throat_of`): a
        // squirrel overhead going on and on is one that has seen something,
        // and often that something is you.
        Species::Squirrel => {
            if night {
                0.0
            } else {
                0.35
            }
        }
        // **The ostrich's boom**: the cock's call across the dry grass, mostly
        // at the ends of the day and after dark, and so like a lion's at a
        // distance that people have mistaken one for the other for as long as
        // both have been heard (`bank::throat_of`).
        Species::Ostrich => {
            if night {
                0.12
            } else {
                0.05
            }
        }
        // A turtle and a snake say nothing calm: what a snake has is the hiss,
        // and the hiss is a warning (`Cry::Threat`), not a conversation.
        Species::Turtle
        | Species::GrassSnake
        | Species::Adder
        | Species::SandViper
        | Species::Cobra
        | Species::Python
        | Species::RatSnake => 0.0,
    }
}

/// One cry, to be played.
#[derive(Debug, Clone, Copy)]
pub struct Utterance {
    pub sfx: Sfx,
    pub at: glam::DVec3,
    pub gain: f32,
    /// The playback rate the cry is asked at before the jitter: a borrowed
    /// throat at the animal's own size (`bank::voice_pitch`), and one for
    /// every animal that has recordings of its own.
    pub pitch: f32,
}

/// What the soundscape remembers about one animal between frames.
#[derive(Debug, Clone, Copy)]
struct Known {
    id: EntityId,
    species: Species,
    at: glam::DVec3,
    hurt: f32,
    running: bool,
    /// When it was last struck, on [`Voices`]' clock.
    wounded_at: f32,
    /// It says nothing calm before this.
    quiet_until: f32,
    /// ...and raises no alarm before this. Apart from the calm hush on
    /// purpose: a boar that grunted a moment ago still snarls when it
    /// charges.
    cried_until: f32,
    /// Within a few steps of the ears. See `snorts_at_company`.
    near: bool,
    /// As it was last drawn: see `Heard::attitude`.
    stalking: bool,
    /// In its own pose when last heard -- a turtle in its shell, a cobra
    /// reared, a python holding on: see `posing_cry`.
    posing: bool,
}

/// **The one sound an animal makes going into its own pose**: a cobra
/// rearing hisses and a python taking hold breathes out at whoever it has
/// (`Cry::Threat`), and a turtle going into its shell hisses as it empties its
/// lungs to make room (`Cry::Alarm`). The edge is the attitude arriving on
/// the wire (`Attitude::Warning`, `Gripping`, `Hiding`), so it is heard once
/// as the pose begins -- a cobra that went on hissing for as long as it was
/// reared would be a kettle, not a warning.
fn posing_cry(attitude: Attitude) -> Option<Cry> {
    match attitude {
        Attitude::Warning | Attitude::Gripping => Some(Cry::Threat),
        Attitude::Hiding => Some(Cry::Alarm),
        _ => None,
    }
}

/// Every animal's voice, read off what was drawn.
///
/// **Nothing about an animal's mind is sent, and nothing is sent for
/// this.** The server knows whether a boar is fleeing or charging; the
/// client knows where it was drawn last frame and this frame, how fast, and
/// whether the flash of a blow went up. That is enough:
///
/// * **a wound** is the flash rising -- the same edge `Entities::apply`
///   draws blood on;
/// * **a death** is an animal that was wounded a moment ago and is no longer
///   in the snapshot (a carcass is a block, not an entity);
/// * **an alarm** is the moment it breaks from a walk into a run, and **a
///   threat** is the same moment for a hunter whose run is pointed at the
///   player;
/// * **a calm call** is one animal, picked now and then among the calm ones
///   nearby, speaking at its species' own rate.
///
/// Rejected: sending the server's state for sound's sake. A sound is a
/// drawing of something, like blood is; a field on the wire for it is a
/// protocol change for every client to decide nothing, and a boar that
/// visibly breaks into a run at you *is* a charge, whatever the server
/// called it.
pub struct Voices {
    clock: f32,
    known: Vec<Known>,
    idle_left: f32,
    budget: f32,
    /// Which species last raised an alarm, and when.
    herd_alarm: Vec<(Species, f32)>,
}

impl Default for Voices {
    fn default() -> Self {
        Voices::new()
    }
}

impl Voices {
    pub fn new() -> Voices {
        Voices { clock: 0.0, known: Vec::new(), idle_left: 1.0, budget: CRY_BURST, herd_alarm: Vec::new() }
    }

    fn spend(&mut self) -> bool {
        if self.budget >= 1.0 {
            self.budget -= 1.0;
            true
        } else {
            false
        }
    }

    /// One frame of listening: what the animals in `animals` say, given
    /// what they were doing last frame.
    pub fn hear(&mut self, dt: f32, animals: &[Heard], ear: glam::DVec3, night: bool, rng: &mut Rng) -> Vec<Utterance> {
        self.clock += dt;
        self.budget = (self.budget + dt * CRIES_PER_SECOND).min(CRY_BURST);
        let clock = self.clock;
        let mut said = Vec::new();
        let mut known = Vec::with_capacity(animals.len());

        for animal in animals {
            let before = self.known.iter().find(|k| k.id == animal.id).copied();
            let mut now = before.unwrap_or(Known {
                id: animal.id,
                species: animal.species,
                at: animal.at,
                hurt: animal.hurt,
                running: false,
                wounded_at: f32::NEG_INFINITY,
                // A herd walking into earshot does not all speak at once.
                quiet_until: clock + rng.range(0.0, 4.0),
                cried_until: clock,
                near: false,
                stalking: animal.stalking(),
                posing: posing_cry(animal.attitude).is_some(),
            });

            // ---- a wound ----
            if let Some(before) = before {
                if animal.hurt > before.hurt + 1e-3 {
                    // Not twice for one blow arriving over two snapshots.
                    if clock - before.wounded_at > 0.3 {
                        if let Some(sfx) = voice_of(animal.species, Cry::Hurt) {
                            let pitch = bank::voice_pitch(animal.species, Cry::Hurt);
                            said.push(Utterance { sfx, at: animal.at, gain: 0.85, pitch });
                        }
                    }
                    now.wounded_at = clock;
                    // The squeal is the alarm: no snort on top of it as it
                    // turns to run.
                    now.quiet_until = now.quiet_until.max(clock + 1.0);
                    now.cried_until = now.cried_until.max(clock + 1.0);
                }
            }

            // ---- breaking into a run ----
            let walk = animal.species.walk_speed();
            let running = if now.running { animal.speed > walk * 1.2 } else { animal.speed > walk * 1.6 };
            if running && !now.running && before.is_some() {
                let heading = (animal.at - now.at).as_vec3().with_y(0.0).normalize_or_zero();
                let to_ear = (ear - animal.at).as_vec3().with_y(0.0);
                let charging = voice_of(animal.species, Cry::Threat).is_some()
                    && to_ear.length() < THREAT_RANGE
                    && heading.dot(to_ear.normalize_or_zero()) > 0.6;
                let cry = if charging { Cry::Threat } else { Cry::Alarm };
                let herd_spoke = cry == Cry::Alarm
                    && self
                        .herd_alarm
                        .iter()
                        .any(|&(species, when)| species == animal.species && clock - when < HERD_ALARM);
                if clock >= now.cried_until && !herd_spoke && (animal.at - ear).length() < f64::from(crate::audio::HEARING) && self.spend() {
                    if let Some(sfx) = voice_of(animal.species, cry) {
                        let gain = if cry == Cry::Threat { 0.9 } else { 0.7 };
                        let pitch = bank::voice_pitch(animal.species, cry);
                        said.push(Utterance { sfx, at: animal.at, gain, pitch });
                        now.cried_until = clock + 2.5;
                        now.quiet_until = now.quiet_until.max(clock + 2.5);
                        if cry == Cry::Alarm {
                            self.herd_alarm.retain(|(species, _)| *species != animal.species);
                            self.herd_alarm.push((animal.species, clock));
                        }
                    }
                }
            }

            // ---- walked up to ----
            //
            // **A horse snorts at somebody coming up to it**: the blow down
            // the nose that is a horse taking the measure of what is at its
            // head. The one calm sound here that answers the player rather
            // than the clock, and it answers "will it let me near" before
            // the right click does. Not every calm animal: a sheep walked
            // up to walks off, and the alarm already says so.
            let distance = (animal.at - ear).length();
            let near = if now.near { distance < APPROACHED * 1.5 } else { distance < APPROACHED };
            if near
                && !now.near
                && before.is_some()
                && !running
                && snorts_at_company(animal.species)
                && clock >= now.cried_until
                && self.spend()
            {
                if let Some(sfx) = voice_of(animal.species, Cry::Idle) {
                    let pitch = bank::voice_pitch(animal.species, Cry::Idle);
                    said.push(Utterance { sfx, at: animal.at, gain: 0.6, pitch });
                    now.quiet_until = now.quiet_until.max(clock + 6.0);
                }
            }
            now.near = near;

            // ---- into its own pose ----
            let cry = posing_cry(animal.attitude);
            if let (Some(cry), true) = (cry, !now.posing && before.is_some()) {
                if (animal.at - ear).length() < f64::from(crate::audio::HEARING) && self.spend() {
                    if let Some(sfx) = voice_of(animal.species, cry) {
                        let pitch = bank::voice_pitch(animal.species, cry);
                        said.push(Utterance { sfx, at: animal.at, gain: 0.8, pitch });
                        now.cried_until = now.cried_until.max(clock + 2.5);
                        now.quiet_until = now.quiet_until.max(clock + 2.5);
                    }
                }
            }
            now.posing = cry.is_some();

            now.running = running;
            now.at = animal.at;
            now.hurt = animal.hurt;
            now.stalking = animal.stalking();
            known.push(now);
        }

        // ---- a death ----
        for gone in &self.known {
            if animals.iter().any(|a| a.id == gone.id) {
                continue;
            }
            if clock - gone.wounded_at < DEATH_WINDOW && (gone.at - ear).length() < f64::from(crate::audio::HEARING) {
                if let Some(sfx) = voice_of(gone.species, Cry::Death) {
                    let pitch = bank::voice_pitch(gone.species, Cry::Death);
                    said.push(Utterance { sfx, at: gone.at, gain: 0.9, pitch });
                }
            }
        }
        self.known = known;

        // ---- calm ----
        self.idle_left -= dt;
        if self.idle_left <= 0.0 {
            self.idle_left = rng.range(0.8, 2.0);
            // A night hunter on the ring howls as a stalker, anything else
            // as itself: see `STALKING_HOWL`.
            let stalker = |k: &Known| night && k.stalking && idle_chance(k.species, true) > 0.0;
            let calm: Vec<usize> = (0..self.known.len())
                .filter(|&i| {
                    let k = &self.known[i];
                    let range = if stalker(k) { STALKING_RANGE } else { IDLE_RANGE };
                    !k.running
                        && clock >= k.quiet_until
                        && (k.at - ear).length() < f64::from(range)
                        && idle_chance(k.species, night) > 0.0
                        && voice_of(k.species, Cry::Idle).is_some()
                })
                .collect();
            // **The ring first.** A stalker in earshot is picked before a
            // grazing sheep, or the pack round the camp would be waiting its
            // turn behind the flock in the pen.
            let stalking: Vec<usize> = calm.iter().copied().filter(|&i| stalker(&self.known[i])).collect();
            let pool = if stalking.is_empty() { &calm } else { &stalking };
            if !pool.is_empty() {
                let i = pool[rng.below(pool.len())];
                let species = self.known[i].species;
                let ringing = stalker(&self.known[i]);
                let chance = if ringing { STALKING_HOWL } else { idle_chance(species, night) };
                if rng.chance(chance) && self.spend() {
                    if let Some(sfx) = voice_of(species, Cry::Idle) {
                        let gain = if ringing { 0.75 } else { 0.55 };
                        let pitch = bank::voice_pitch(species, Cry::Idle);
                        said.push(Utterance { sfx, at: self.known[i].at, gain, pitch });
                        self.known[i].quiet_until = clock + if ringing { rng.range(3.0, 6.0) } else { rng.range(5.0, 12.0) };
                    }
                }
            }
        }
        said
    }
}

// ------------------------------------------------------------ the frogs

/// Degrees over freezing the air has to be for a frog to sing.
///
/// **Eight, and it was four**, measured against the day's warmth alone and
/// only on the frame a frog appeared, when the frogs were the client's own
/// (`engine::critters`). "лягушки игнорируют температуру и сезон": a chorus
/// that came out on a mild autumn afternoon sang on through the frost that
/// night, because nothing asked again, and four degrees over the day's peak
/// is a night well under freezing. Frogs wake at about eight; below that
/// they are in the mud. Asked of the air *now*, every call, with the
/// night's cooling taken off (`Critters::air_here`).
///
/// The server keeps a frog out of the world for the winter (its
/// `in_season`), but a frog alive on a cold spring night is still silent,
/// and that is this.
const CHORUS_WARMTH_C: f32 = 8.0;

/// When the frogs call: from the evening to the small hours.
///
/// **By the hour, where the crickets go by the sun**, because it is the
/// hour the frogs always went by and a chorus starting while the sun is
/// still up over the reeds is what a marsh sounds like -- a frog does not
/// wait for the dark the way a cricket's wing waits for the cool.
fn chorus_hour(hour: f32) -> bool {
    !(0.27..0.7).contains(&hour)
}

/// Is this animal a frog singing in the chorus now?
///
/// **A frog the server sent, at ease, in its hour, in warm air.** The
/// server's frog goes quiet for a quarter of a minute when anything moves
/// near it -- a player heard at their own loudness, a hunter it has seen --
/// and the quiet reaches this side as `Attitude::Alert`. So the silence on
/// one side of a marsh at night is the *server's* hush, and every player at
/// that pond hears the same gap in the same place: a friend by the fire
/// hears the frogs stop where you are creeping, and nobody hears them stop
/// for a wolf the other one cannot see.
///
/// A frog running is a frog going into the water, and that is its alarm
/// (`bank::voice_of`, the plop), not a song. **Everything but the three
/// that mean something is wrong is at ease** -- `Alert` (hushed), `Startled`
/// (the freeze before a bolt) and `Dying` -- rather than a list of the calm
/// ones, because a frog sitting in the water (`Swimming`) or resting sings,
/// and an attitude the server grows later for some other animal should not
/// silence every marsh in the world.
///
/// Rain calls them out at any hour, as it always did.
///
/// Rejected: keeping the client's own pond of decorative frogs beside the
/// server's. The day a frog became something a player can catch and put on
/// a hook, two frogs sat at every pond -- one that could be caught and one
/// that sang -- and they disagreed: the singer hushed for a wolf the
/// catchable one ignored, and a player who took every frog off the bank
/// for bait still had a full chorus. See `engine::critters`' module doc.
pub fn calls(frog: &Heard, hour: f32, wet: bool, warmth: Option<f32>) -> bool {
    frog.species == Species::Frog
        && !matches!(frog.attitude, Attitude::Alert | Attitude::Startled | Attitude::Dying)
        && frog.speed <= Species::Frog.walk_speed() * 1.6
        && (chorus_hour(hour) || wet)
        && warmth.is_some_and(|warmth| warmth >= CHORUS_WARMTH_C)
}

// ------------------------------------------------------------ crickets

/// What the night is like where the player stands, as far as a cricket
/// cares. A struct of facts for the reason `Surroundings` is one: whether
/// the grass sings is a question a test should answer with a literal.
#[derive(Debug, Clone, Copy)]
pub struct Night {
    /// `Sky::sun_elevation`: 1 at noon, 0 on the horizon, -1 at midnight.
    pub sun: f32,
    /// Degrees over freezing here and now, the night's cooling taken off
    /// (`Critters::air_here`) -- the number the frogs wake by.
    pub warmth: f32,
    pub biome: Biome,
    pub wet: bool,
    pub shelter: Shelter,
    /// Out on the water: the look around came back mostly water.
    pub at_sea: bool,
}

/// Degrees over freezing the grass has to be for a cricket to sing at all,
/// and for the whole field to. **Measured against the night, not the day**:
/// a cricket is cold-blooded and its song slows and stops with the air it
/// is in, so a mild autumn afternoon followed by a frost is a chorus that
/// thins through the evening and is gone by midnight. The frogs learned
/// this the hard way (`CHORUS_WARMTH_C`, "лягушки игнорируют
/// температуру"), and the floor is theirs: below eight the grass is silent.
const CRICKET_COLD: f32 = 8.0;
const CRICKET_WARM: f32 = 16.0;

/// How loud the crickets are, 0 to 1.
///
/// **Grass, warmth and dark, and any one of them can silence it**, so the
/// answer is a product:
///
/// * **the dark** -- a fade in from just before sunset to just after, and
///   out again at dawn, so the evening has a moment where the day is over
///   and the field has not yet started;
/// * **the warmth** -- nothing below eight degrees over freezing and the
///   whole field above sixteen, which is what makes winter, a cold spring
///   and the north silent without a word about seasons here;
/// * **the country** -- a meadow, a steppe and a savanna are the grass
///   crickets live in; a wood sings less (its floor is litter, not grass), a
///   marsh somewhat, a desert and a beach a little; the sea, the tundra and
///   the peaks not at all;
/// * **the weather and the roof** -- rain silences a field (a wet wing does
///   not ring, and the rain is louder anyway); under a roof with the sky a
///   step away the field is heard through the wall, and deep in a cave or a
///   mine it is not heard at all.
///
/// Rejected: a clock ("crickets from nine till four"). A day is twenty
/// minutes and the sun is what a player reads the evening by; a chorus that
/// started by a clock would start on a bright horizon at midsummer.
pub fn cricket_chorus(night: &Night) -> f32 {
    let dark = ((0.08 - night.sun) / 0.2).clamp(0.0, 1.0);
    let warm = ((night.warmth - CRICKET_COLD) / (CRICKET_WARM - CRICKET_COLD)).clamp(0.0, 1.0);
    let grass = match night.biome {
        Biome::Plains | Biome::Steppe | Biome::Savanna | Biome::Hills => 1.0,
        Biome::Swamp | Biome::Bog | Biome::River => 0.55,
        Biome::Forest | Biome::BirchForest | Biome::DeadForest => 0.4,
        Biome::Taiga | Biome::Desert | Biome::Beach => 0.25,
        Biome::Mountains => 0.15,
        Biome::Ocean | Biome::Tundra | Biome::SnowyPeaks | Biome::IceSheet => 0.0,
    };
    if night.wet || night.at_sea {
        return 0.0;
    }
    dark * warm * grass * heard_through(night.shelter)
}

/// How far round a moving player the crickets fall silent, in blocks. A
/// cricket stops when the grass near it shakes, and it is the one thing in
/// the night that tells a player they are being loud: walk and a ring of
/// quiet walks with you, stand still and the field closes in again.
const CRICKET_HUSH: f32 = 7.0;
/// ...and where the nearest start again when nothing moves.
const CRICKET_NEAREST: f32 = 1.5;
/// Blocks a second the silence closes back in: several seconds of standing
/// still before the near ones trust it.
const CRICKET_TRUST: f32 = 0.8;
/// Faster than this across the ground, in blocks a second, is moving --
/// under a creep, because crickets do not know about sneaking.
const CRICKET_STILL: f32 = 0.5;

/// The hush after one frame: out at once when something moves, back slowly
/// when it stops.
pub fn cricket_hush(hush: f32, moving: bool, dt: f32) -> f32 {
    if moving {
        CRICKET_HUSH
    } else {
        (hush - CRICKET_TRUST * dt).max(CRICKET_NEAREST)
    }
}

// ------------------------------------------------ the country's own bed
//
// **Three beds the weather is not.** Rain, wind and thunder are what is
// *falling*; these are what is *living* where the player is standing, at
// this hour of this year. Before them a meadow at noon in July and the
// same meadow at noon in February were the same silence with a different
// colour of grass in it.
//
// **The season reaches all three as a temperature and as a direction,
// never as an enum.** `Season::at` is a step function -- one frame it is
// autumn and the next it is winter -- and a bed whose loudness was read
// off it would change by a whole step between two frames, which is the
// one thing a continuous sound must never do. The crickets already
// learned this ("what makes winter, a cold spring and the north silent
// without a word about seasons here"); what the two new beds needed on
// top of warmth was a way to tell a thaw from a freeze at the same six
// degrees, and that is [`thawing`], which is a sine and not a step.

/// What the air round the player is doing, as far as anything that sings
/// in it cares.
///
/// A struct of facts for the reason [`Night`] is one: whether the steppe
/// rings at noon is a question a test should answer with a literal
/// rather than with a chunk manager and a sky.
#[derive(Debug, Clone, Copy)]
pub struct Air {
    /// `Sky::sun_elevation`: 1 at noon, 0 on the horizon, -1 at midnight.
    pub sun: f32,
    /// Before noon. What makes the morning's birds louder than the
    /// evening's -- see [`dawn_chorus`].
    pub morning: bool,
    /// Degrees over freezing here and now, the same number the crickets
    /// and the frogs wake by (`Critters::air_here`). **This is where the
    /// season is**: midsummer is [`primitive_shared::season::SUMMER_PEAK_C`]
    /// warmer than the generator's climate and midwinter ten colder.
    pub warmth: f32,
    /// How hard the year is warming, 0..1 -- see [`thawing`].
    pub thaw: f32,
    pub biome: Biome,
    pub wet: bool,
    pub shelter: Shelter,
    /// Out on the water: the look around came back mostly water.
    pub at_sea: bool,
}

/// How hard the year is warming at `world_time`, 0..1: nothing at either
/// solstice, one at the steepest part of the climb out of winter.
///
/// **A sine of the day of the year, clamped at zero.** The warming half
/// of the year is midwinter to midsummer, and its steepest point is the
/// spring equinox -- which is what a thaw is, and what tells spring from
/// an autumn at the same temperature. The other half comes out negative
/// and is clamped away: nothing drips in October.
///
/// Rejected: `Season::at(t) == Season::Spring`. It is a step, and a bed
/// whose level stepped would click on the stroke of a season -- the one
/// artefact that makes a generated ambience sound like a recording being
/// switched on. See `no_bed_ever_jumps_over_a_whole_year`.
pub fn thawing(world_time: f32) -> f32 {
    use primitive_shared::season::{day_of_year, MIDWINTER_DAY_OF_YEAR, YEAR_DAYS};
    if !world_time.is_finite() {
        return 0.0;
    }
    let phase = (day_of_year(world_time) - MIDWINTER_DAY_OF_YEAR) / YEAR_DAYS;
    (std::f32::consts::TAU * phase).sin().max(0.0)
}

/// Whether a block is something growing, to the critters: a crown, a
/// bush, a tuft, a turf, a cactus. What lies in the sea does not count --
/// a cricket does not sing from kelp.
pub fn grows(block: BlockId) -> bool {
    use primitive_shared::blocks::{definition, Matter, Work};
    let def = definition(block);
    types::is_leafy(block)
        || primitive_shared::ground::is_grass(block)
        || types::block_kind(block) == types::BLOCK_GRASS
        || types::block_kind(block) == types::BLOCK_DRY_TURF
        || (def.work == Work::Plant && def.matter != Matter::Liquid)
}

/// How much of a critter bed the ground round the player can carry, 0..1,
/// from the share of the survey that found anything growing.
///
/// **The country said how loud, and the country was a map's word for a
/// place, not what stood in it.** A desert is cicadas at 0.8 of a steppe's
/// and birds at dawn, so a dune sea with nothing on it for a hundred
/// blocks sang like scrub -- a crackle out of the empty sand and a wood's
/// birds over it: «в пустыне, где нет ничего, звук треска деревьев и
/// леса». The biome still sets the kind of chorus; *this* says whether
/// there is anything for it to sit in. Full by a quarter of the ring, so a
/// meadow or a thin scrub is a whole chorus and only bare ground is
/// silent; the wood's own beds (the leaves in the wind, a twig underfoot)
/// already follow the leaves the survey found and are unchanged.
pub fn vegetation(green_share: f32) -> f32 {
    smoothstep(0.03, 0.25, if green_share.is_finite() { green_share } else { 0.0 })
}

/// Degrees over freezing before the cicadas start, and where the whole
/// field is going.
///
/// **Twenty and twenty-eight, against the crickets' eight and sixteen**,
/// and the gap is the point: a cricket sings on a mild evening anywhere
/// with grass in it, and a cicada is a *hot* sound. Twenty over freezing
/// is a summer noon in the temperate middle of the map and is never
/// reached at all in the taiga; twenty-eight belongs to the steppe and
/// the savanna in the middle of summer. So the same code gives a meadow
/// a few cicadas on the hottest days of July and gives the steppe a
/// solid wall of them, without a word about latitude here.
const CICADA_COLD: f32 = 20.0;
const CICADA_WARM: f32 = 28.0;

/// How loud the cicadas are, 0 to 1.
///
/// A product, like [`cricket_chorus`], and for the same reason -- any
/// one of these can silence a field:
///
/// * **the sun** -- the mirror of the crickets. A cicada sings in the
///   heat of the day and stops at dusk, so this fades in as the sun
///   climbs clear of the horizon rather than as it drops below it. The
///   two beds therefore hand over at twilight, which is what an evening
///   in a hot place actually sounds like;
/// * **the heat** -- see [`CICADA_COLD`]. This is the season, arriving
///   as a temperature;
/// * **the country** -- dry open grass and scrub. A steppe or a savanna
///   is what this sound *is*; a wood has some, a marsh a few, the taiga
///   nearly none, and the sea, the tundra and the peaks none at all;
/// * **the weather and the roof** -- rain silences it outright, and a
///   wall muffles it, exactly as for the crickets.
pub fn cicada_chorus(air: &Air) -> f32 {
    // Clear of the horizon, not merely up: the first hour of daylight is
    // the birds' and not the cicadas'.
    let day = ((air.sun - 0.12) / 0.25).clamp(0.0, 1.0);
    let hot = ((air.warmth - CICADA_COLD) / (CICADA_WARM - CICADA_COLD)).clamp(0.0, 1.0);
    let country = match air.biome {
        Biome::Steppe | Biome::Savanna => 1.0,
        Biome::Desert => 0.8,
        Biome::Plains | Biome::Hills => 0.65,
        Biome::Forest | Biome::BirchForest => 0.5,
        Biome::DeadForest | Biome::Beach => 0.3,
        Biome::Swamp | Biome::Bog | Biome::River => 0.35,
        Biome::Taiga | Biome::Mountains => 0.1,
        Biome::Ocean | Biome::Tundra | Biome::SnowyPeaks | Biome::IceSheet => 0.0,
    };
    if air.wet || air.at_sea {
        return 0.0;
    }
    day * hot * country * heard_through(air.shelter)
}

/// Degrees over freezing the birds need. Much lower than the cicadas'
/// and a little over the crickets': a bird is warm-blooded and sings on
/// a cold April morning, and what actually stops it is a hard frost.
const BIRD_COLD: f32 = 3.0;
const BIRD_WARM: f32 = 11.0;
/// How near the horizon the sun has to be for the birds to be at it, in
/// the units `Sky::sun_elevation` reports.
///
/// A quarter either way, which at this day length is roughly the hour
/// before and after sunrise and the same at sunset. **Wider than the
/// crickets' fade** (0.2 from full to nothing), because a dawn chorus is
/// not an on-off: it starts in the dark, peaks as the light comes, and
/// thins out as the day gets on.
const BIRD_TWILIGHT: f32 = 0.25;
/// How much of the morning's chorus the evening gets.
///
/// **Not the same, and this is the one asymmetry in the module.** Birds
/// sing hardest at dawn -- it is territory, and it is settled at first
/// light -- and the evening is a handful of calls going to roost. Equal
/// mornings and evenings would throw away the one thing this bed can
/// tell a player who has lost track of the clock underground: which end
/// of the day they have come up into.
const BIRD_EVENING: f32 = 0.45;

/// How loud the birds are at this hour, 0 to 1.
///
/// **The hour either side of sunrise and sunset**, which is where a
/// chorus is; and warm enough that there is something to sing about,
/// which is what keeps a midwinter morning silent without naming a
/// season. Rain thins it rather than stopping it -- birds do sing in
/// drizzle, and the rain is louder anyway.
pub fn dawn_chorus(air: &Air) -> f32 {
    let twilight = (1.0 - air.sun.abs() / BIRD_TWILIGHT).clamp(0.0, 1.0);
    let mild = ((air.warmth - BIRD_COLD) / (BIRD_WARM - BIRD_COLD)).clamp(0.0, 1.0);
    // Hedges, wood edges and meadows. A desert, a peak and the open sea
    // have birds and they are not a chorus.
    let country = match air.biome {
        Biome::Forest | Biome::BirchForest => 1.0,
        Biome::Plains | Biome::Hills | Biome::River => 0.8,
        Biome::Swamp | Biome::Bog => 0.6,
        Biome::Taiga | Biome::Steppe | Biome::Savanna => 0.5,
        Biome::DeadForest => 0.25,
        Biome::Beach => 0.3,
        Biome::Desert | Biome::Mountains | Biome::Tundra => 0.15,
        Biome::Ocean | Biome::SnowyPeaks | Biome::IceSheet => 0.0,
    };
    if air.at_sea {
        return 0.0;
    }
    let hour = if air.morning { 1.0 } else { BIRD_EVENING };
    let dry = if air.wet { 0.4 } else { 1.0 };
    twilight * mild * country * hour * dry * heard_through(air.shelter)
}

/// The window, in degrees over freezing, where there is both ice left to
/// melt and enough warmth to melt it.
///
/// **Both ends matter.** At or under freezing nothing runs, and eight
/// degrees into a thaw the snow that was on the roof has been gone for a
/// day. The drip is the *edge* of winter, which is the point of it: it
/// is the sound of the season turning, and it is over in a few days.
const THAW_COLD: f32 = 0.5;
const THAW_WARM: f32 = 8.0;

/// How much is running off the eaves, 0 to 1.
///
/// **The one bed that needs to know which way the year is going**, and
/// the reason [`thawing`] exists: six degrees over freezing in a warming
/// year is a thaw and in a cooling one is a wet November, and no
/// temperature can tell them apart.
///
/// Loudest under a roof or a canopy, because that is what a drip *is* --
/// water leaving an edge above your head. Out in the open there is some
/// of it off whatever is standing about; underground there is none, and
/// rain drowns the lot.
pub fn eaves_drip(air: &Air) -> f32 {
    if air.wet || air.at_sea {
        return 0.0;
    }
    let melting = if air.warmth <= THAW_COLD {
        0.0
    } else {
        // Up fast and down slowly: the first degree over freezing is
        // most of the effect, and what takes the rest of it away is the
        // snow running out.
        let t = ((air.warmth - THAW_COLD) / (THAW_WARM - THAW_COLD)).clamp(0.0, 1.0);
        (1.0 - t) * (1.0 - t) * 4.0 * t
    };
    // Where there was snow to begin with. A desert does not drip.
    let country = match air.biome {
        Biome::Taiga | Biome::SnowyPeaks | Biome::IceSheet | Biome::Tundra | Biome::Mountains => 1.0,
        Biome::Forest | Biome::BirchForest | Biome::DeadForest => 0.8,
        Biome::Plains | Biome::Hills | Biome::River | Biome::Swamp | Biome::Bog => 0.7,
        Biome::Steppe => 0.5,
        Biome::Beach | Biome::Savanna => 0.25,
        Biome::Desert | Biome::Ocean => 0.0,
    };
    let under = match air.shelter {
        Shelter::Roofed | Shelter::Canopy => 1.0,
        // **Nothing in the open.** This was 0.55 -- "off whatever is
        // standing about" -- and what that came to was a drop every second
        // or two out of a clear sky in the middle of a meadow, all spring:
        // the drip the owner kept hearing and could not find. A drop is
        // water leaving an edge, and in the open there is no edge.
        Shelter::Open => 0.0,
        // Deep underground. There is no sky for the snow to have been on.
        Shelter::Enclosed => 0.0,
    };
    air.thaw * melting * country * under
}

/// How much of what is going on outside is heard through whatever is
/// over the player's head.
///
/// The crickets' numbers, pulled out because three beds now want them
/// and three copies is three chances to disagree about what a roof is.
fn heard_through(shelter: Shelter) -> f32 {
    match shelter {
        Shelter::Open | Shelter::Canopy => 1.0,
        Shelter::Roofed => 0.45,
        Shelter::Enclosed => 0.0,
    }
}

/// How fast an ambient level is allowed to change, per second.
///
/// **The whole of "no bed ever clicks".** Every one of the functions
/// above is a product of things that can move quickly -- the player
/// walks under a roof, crosses a biome edge, steps out of the rain --
/// and a bed whose gain followed them frame for frame would jump. A
/// third of the way a second means a bed takes about three seconds to
/// come up or go down: slower than one piece of it is long
/// (`bank::BED_SECONDS` less its crossfade), so two consecutive pieces
/// are never more than a fraction apart and the seam between them cannot
/// be heard.
///
/// Rejected: an exponential follow (`level += (wanted - level) * k`). It
/// never actually arrives, so a bed that should be silent goes on
/// playing pieces at a millionth of full gain for ever, and every one of
/// them is a voice the mixer has spent.
const BED_SLEW: f32 = 0.34;

/// A level that is only ever eased toward what the world asks for.
///
/// One field and one method, and it exists so that "the background does
/// not click" is a property of a *type* rather than a thing three call
/// sites each remember to do.
#[derive(Debug, Clone, Copy, Default)]
pub struct Level(f32);

impl Level {
    /// Moves one frame toward `wanted` and returns where it got to.
    pub fn ease(&mut self, wanted: f32, dt: f32) -> f32 {
        let wanted = if wanted.is_finite() { wanted.clamp(0.0, 1.0) } else { 0.0 };
        let step = BED_SLEW * dt.clamp(0.0, 0.25);
        self.0 += (wanted - self.0).clamp(-step, step);
        self.0 = self.0.clamp(0.0, 1.0);
        self.0
    }
}

/// Under this a bed is not laid at all.
///
/// A voice at a fiftieth of full gain is inaudible and costs the mixer
/// exactly as much as a loud one. The slew above guarantees a level
/// actually reaches zero, so this is a floor and not a fudge.
const BED_FLOOR: f32 = 0.02;

/// How much faster the cicadas' bed runs than the crickets'.
///
/// **The crickets' own recording, played high.** A cicada and a cricket
/// are the same event -- a file on one wing drawn across a scraper on
/// the other -- at different sizes, and what separates them to an ear is
/// rate and pitch. The alternative was a download, and it would have
/// been a download of very nearly this.
///
/// **A pitched bed is a shorter bed**, which is the trap here: the
/// pieces are laid end over end against `bank::BED_SECONDS`, and a piece
/// played half again as fast ends half again as early. The interval is
/// divided by this, or the wall of sound comes out as a wall with gaps
/// in it -- the exact fault the fire's comment warns about, arrived at
/// from the other direction.
const CICADA_PITCH: f32 = 1.5;

/// Seconds between one bird and the next at a full chorus, and at the
/// thinnest one that is heard at all.
///
/// **Calls, not a bed.** A chorus laid end over end would be one
/// continuous sound, and what a dawn chorus is, is many small sounds
/// from many directions -- so this is a rate, and the level sets the
/// rate as well as the gain. At full it is about two a second from all
/// round the player; at the very edge of the window it is one every five
/// seconds from somewhere off in the trees.
const BIRD_GAP: (f32, f32) = (0.45, 5.0);

/// ...and the same for the thaw: a drip is a drip and never a bed.
///
/// **It was 0.35 to 3.5**, which at the height of a thaw is three drops a
/// second -- a leak, not an eave -- and it played in the open too.
const DRIP_GAP: (f32, f32) = (1.6, 7.0);

/// Seconds between drops under wet leaves, at the rain's own drip rate
/// of one (see [`raining`]): the rain's and the shower's after it.
const DRIP_EVERY: (f32, f32) = (1.2, 4.0);

/// Seconds between drops of the patter round the feet, at a drip rate of
/// one: about three a second in a storm with wind in it, one in a light
/// shower. See [`Soundscape::patter`].
const PATTER_EVERY: (f32, f32) = (0.15, 0.9);

/// How loud a drop of the patter is against the rain's own gain: soft,
/// because it is close and there are several a second.
const PATTER_GAIN: f32 = 0.5;

/// ...and off a cave's ceiling, where there is water in the cave.
const CAVE_DRIP_EVERY: (f32, f32) = (4.0, 12.0);

/// How long a canopy goes on dripping once the rain has stopped, in
/// seconds.
const AFTER_RAIN: f32 = 90.0;

/// How much is still coming off the leaves `since` seconds after the
/// rain stopped, 0..1: falling away over [`AFTER_RAIN`], and only under
/// leaves -- an open meadow does not drip, and a roof's gutter has
/// run off by the time anybody looks.
pub fn after_rain(since: f32, shelter: Shelter) -> f32 {
    if shelter != Shelter::Canopy || !since.is_finite() {
        return 0.0;
    }
    let left = 1.0 - (since / AFTER_RAIN).clamp(0.0, 1.0);
    left * left
}

// -------------------------------------------------------------- hooves

/// How far a horse's feet are heard, and how many horses at once. A herd
/// of twelve galloping by is heard as the nearest four: past that the drum
/// is one sound, and twelve beds of it are only twelve of the mixer's
/// voices spent.
const HOOF_HEARING: f32 = 40.0;
const HOOVES_HEARD: usize = 4;

/// Under this, in blocks a second, a horse is standing, and its feet say
/// nothing: shifting its weight is not a stride.
const HOOF_STANDING: f32 = 0.8;

/// Which pace a horse is going at, from how fast it is going.
///
/// **From the speed, the one thing the client sees of every horse**, ridden
/// or wild: a rider's gait is their reins, but a stranger's horse on a
/// server is a speed in a snapshot, and one rule for both is one rule that
/// cannot disagree with itself. The lines are halfway between the paces
/// `horse::Gait` holds a horse to, so a horse coming down from a gallop is
/// heard to trot when it has come most of the way down, not at the first
/// stride less.
pub fn pace_of(speed: f32) -> Option<Gait> {
    use primitive_shared::horse::{GALLOP, TROT, WALK};
    if speed < HOOF_STANDING {
        None
    } else if speed < (WALK + TROT) * 0.5 {
        Some(Gait::Walk)
    } else if speed < (TROT + GALLOP) * 0.5 {
        Some(Gait::Trot)
    } else {
        Some(Gait::Gallop)
    }
}

/// One horse, as its hooves need it.
#[derive(Debug, Clone, Copy)]
pub struct Hoof {
    pub id: EntityId,
    pub at: glam::DVec3,
    /// Along the ground; nought for a horse in water, which splashes rather
    /// than strikes.
    pub speed: f32,
    pub footing: Footing,
}

/// One piece of a pace, to be played.
#[derive(Debug, Clone, Copy)]
pub struct HoofBeat {
    pub sfx: Sfx,
    pub at: glam::DVec3,
    pub gain: f32,
    pub pitch: f32,
}

/// The hooves of every horse near the player.
///
/// **Pieces of a pace laid end over end, not a clop per stride.** The
/// recordings are a stride or two of a real horse at a walk, a trot or a
/// gallop (`bank::hoof_piece_seconds`), and each horse's next piece starts
/// as its last one ends. A clop per footfall timed from the speed was the
/// alternative, and it is a metronome: a walk is four beats in a lopsided
/// rhythm and a gallop is three in a rush and a gap, and that rhythm is
/// what a listener names the pace by. A change of pace plays at once
/// rather than when the old piece ends, because the moment a horse breaks
/// into a gallop is the moment worth hearing.
///
/// The rider's own horse is one of these like any other, heard from under
/// the saddle: the player's own footsteps are silent on horseback (the
/// body's velocity is nought there -- `lib.rs` puts it on the saddle), so
/// these are the only feet.
pub struct Hoofbeats {
    /// Each horse's pace, and seconds until its next piece.
    going: Vec<(EntityId, Gait, f32)>,
}

impl Default for Hoofbeats {
    fn default() -> Self {
        Hoofbeats::new()
    }
}

impl Hoofbeats {
    pub fn new() -> Hoofbeats {
        Hoofbeats { going: Vec::new() }
    }

    /// One frame of listening to `horses`.
    pub fn hear(&mut self, dt: f32, horses: &[Hoof]) -> Vec<HoofBeat> {
        let mut going = Vec::with_capacity(horses.len());
        let mut beats = Vec::new();
        for horse in horses {
            let Some(gait) = pace_of(horse.speed) else {
                continue;
            };
            let left = match self.going.iter().find(|(id, _, _)| *id == horse.id) {
                Some(&(_, was, left)) if was == gait => left - dt,
                _ => 0.0,
            };
            let left = if left <= 0.0 {
                // A little faster than the pace plays a little faster, within
                // the few per cent a recording stretches before it sounds
                // played rather than ridden.
                let pitch = (horse.speed / gait.speed()).clamp(0.9, 1.12);
                let gain = match gait {
                    Gait::Walk => 0.5,
                    Gait::Trot => 0.7,
                    Gait::Gallop => 0.9,
                };
                beats.push(HoofBeat { sfx: Sfx::Hoofs(gait, horse.footing), at: horse.at, gain, pitch });
                // The next piece starts as this one's last strike fades: the
                // pieces carry a 30 ms fade at each end.
                left + (bank::hoof_piece_seconds(gait) / pitch - 0.03).max(0.2)
            } else {
                left
            };
            going.push((horse.id, gait, left));
        }
        self.going = going;
        beats
    }
}

/// Seconds between gusts, and how loud one is.
///
/// **The gap matters more than the gain.** A gust is an event, and what
/// makes a squall a squall is that the events stop leaving room between
/// themselves: every forty seconds in a light air, every ten or so when
/// it is blowing hard. Scaling only the loudness would give a wind that
/// is always breathing at the same rate and merely leaning on it, which
/// is what a volume knob sounds like.
fn gusting(wind: f32) -> (f32, f32) {
    let wind = wind.clamp(0.0, 1.0);
    // Never zero in the denominator, and never faster than about one
    // every seven seconds at the top: a gust that arrives before the
    // last one has died is a loop.
    //
    // **Two fifths of what it was** (0.12 + 0.34 at the top): the gust
    // is now on top of a bed rather than the whole of the wind, and at
    // 0.46 it stood fifteen decibels over a walk.
    (24.0 / (0.35 + wind), 0.06 + 0.14 * wind)
}

/// Where the player is, as far as the music is concerned.
#[derive(Debug, Clone, Copy)]
pub struct Surroundings {
    pub health_fraction: f32,
    pub outdoors: bool,
    pub height: f32,
    pub weather: Weather,
    pub night: bool,
    /// A lit fire within [`HEARTH_RANGE`].
    pub fire_near: bool,
    /// What the ring of probes found -- see `look_around`.
    pub water_share: f32,
    pub leaf_share: f32,
    /// In the water, or swimming in it.
    pub afloat: bool,
}

/// Which mood the music should be in.
///
/// **The order is a priority and it is the whole of the design: the
/// most specific true thing wins.** Nearly dying beats everything; a
/// fire with a roof over it beats being underground, because a hearth
/// is a place you made and a cave is one you are in; underground beats
/// the weather, which beats where you are, which beats the hour.
///
/// The two arguable lines, written down because they *were* arguments:
///
/// * **the sea beats the night.** A crossing is the fact about a player
///   who is doing one, and it does not stop being the fact after dark;
/// * **the night beats the forest.** The trees are still there in the
///   morning, and what changes what a player does at dusk is the dark.
///   A forest is a daytime mood on purpose.
///
/// Four of these are new. Before them a thunderstorm and a drizzle were
/// the same piece of music, and a raft in the middle of the sea, a
/// clearing in a wood and a hut with a fire in it were all `Day`.
pub fn mood_for(place: Surroundings) -> Mood {
    if place.health_fraction < 0.35 {
        return Mood::Peril;
    }
    if place.fire_near && !place.outdoors {
        return Mood::Hearth;
    }
    if !place.outdoors && place.height < 58.0 {
        return Mood::Cave;
    }
    if matches!(place.weather, Weather::Storm) {
        return Mood::Storm;
    }
    if place.weather.is_wet() {
        return Mood::Rain;
    }
    // Being in the water counts for as much as being surrounded by it:
    // a swimmer in a channel is at sea, and a player on a raft in the
    // middle of a lake is surrounded by it without touching it.
    if place.outdoors && (place.water_share >= AT_SEA || (place.afloat && place.water_share > 0.35))
    {
        return Mood::Sea;
    }
    if place.night {
        return Mood::Night;
    }
    if place.leaf_share >= IN_FOREST {
        return Mood::Forest;
    }
    Mood::Day
}

/// Is there open sky above this position?
///
/// A column of lookups, stopping at the first thing light would not get
/// through. Capped at [`ROOF_PROBE`] rather than run to the top of the
/// world: past fifty blocks of clear air the answer stops changing, and
/// the cap is what keeps this affordable at all.
fn sky_visible(chunks: &ChunkManager, position: Vec3) -> bool {
    let x = position.x.floor() as i32;
    let z = position.z.floor() as i32;
    let head = (position.y + 1.6).floor() as i32;
    let top = (head + ROOF_PROBE).min(CHUNK_SIZE_Y as i32 - 1);
    for y in (head + 1)..=top {
        match chunks.block_at(x, y, z) {
            // A chunk that is not loaded is not a roof. Assuming the
            // opposite would put a player briefly in a cave every time
            // they outran the streamer.
            None => continue,
            Some(block) => {
                if types::is_opaque(block) {
                    return false;
                }
            }
        }
    }
    true
}

/// The nearest lit fire, hearth or kiln within [`FIRE_RANGE`].
///
/// A scan rather than an index, for the reason `main.rs` gives about
/// working range: keeping a list of "where are the fires" in step with
/// every block update is a structure to maintain, and this is answered
/// about once a second rather than once a frame.
///
/// Nearest rather than all of them: several fires in a room would
/// otherwise crackle in chorus, which sounds like a bug, and one that is
/// clearly in the right direction is what a player is actually listening
/// for.
fn nearest_fire(chunks: &ChunkManager, position: Vec3) -> Option<((i32, i32, i32), f32)> {
    let cx = position.x.floor() as i32;
    let cy = (position.y + 1.0).floor() as i32;
    let cz = position.z.floor() as i32;
    let mut best = None;
    for y in (cy - FIRE_RANGE)..=(cy + FIRE_RANGE) {
        if y < 0 || y >= CHUNK_SIZE_Y as i32 {
            continue;
        }
        for x in (cx - FIRE_RANGE)..=(cx + FIRE_RANGE) {
            for z in (cz - FIRE_RANGE)..=(cz + FIRE_RANGE) {
                let Some(block) = chunks.block_at(x, y, z) else {
                    continue;
                };
                if !types::is_burning(block) {
                    continue;
                }
                let dx = x - cx;
                let dy = y - cy;
                let dz = z - cz;
                let distance = dx * dx + dy * dy + dz * dz;
                if best.is_none_or(|(_, _, best_distance)| distance < best_distance) {
                    best = Some(((x, y, z), block, distance));
                }
            }
        }
    }
    best.map(|(cell, block, _)| {
        // Follow the same stage as the visible flame, including the last
        // stick burning low. A linear gain still lets the close snaps of
        // that small fire dominate the room. Kilns have no flame stages.
        let heat = primitive_shared::campfire::flame_of(block).map_or(1.0, |flame| flame.heat());
        (cell, 0.9 * heat * heat)
    })
}

/// What one stride sounds like.
///
/// Wading is a different noise from walking, whatever is under the water
/// -- and a different noise from swimming too. It played `Swim`, so every
/// stride along a shore was a swimmer's arm slapping the surface.
fn stride_sound(in_water: bool, ground: Material) -> Sfx {
    if in_water {
        Sfx::Wade
    } else {
        Sfx::Material(Impact::Step, ground)
    }
}

/// How loud the tool that struck a blow is heard under the block it
/// struck, and at what pitch -- `None` for a fist and for anything in
/// the hand that is not a tool.
///
/// **A second sound rather than a different one.** The alternative
/// considered was one recording per (tool material, block material)
/// pair, which is a hundred and forty-four downloads for a distinction
/// the bank already carries in twelve. What a blow actually is, is two
/// things meeting: the rock rings, and under it there is a hard edge of
/// copper or a lashed flake of flint. Both clips are already here, so
/// the pair costs a second voice and nothing else.
///
/// **Quiet, and quieter still for a light head.** The block is what the
/// player is working on and has to stay the loud half: a tool that
/// matched it would sound like two blocks being hit at once. A third of
/// the block's gain at the heavy end, an eighth at the light, so a flint
/// knife is nearly all rock and an iron pick is a ringing edge.
///
/// **Lower for a heavy head**, by up to a fifth -- which is the one
/// thing an ear reads mass by without being told. The same reasoning as
/// `hand::heft`, which is where the weight comes from.
///
/// **Only against something hard enough to ring it** ([`Footing::Hard`]:
/// rock, timber, metal, glass, pottery). Soil, sand, snow, turf, gravel and
/// cloth take the edge in and swallow it; nothing of the head is heard but
/// the stuff it moves. It used to sound under every blow whatever was
/// struck, so a copper shovel in a garden clinked like metal on metal, and
/// a stone axe (`Wood` then, by the work it does) knocked like a board into
/// the earth -- "копание земли звучит как дерево".
fn tool_voice(held: Option<BlockId>, struck: Material) -> Option<(Material, f32, f32)> {
    if Footing::of(struck) != Footing::Hard {
        return None;
    }
    let id = held?;
    // A held block is not a striking head: setting a slab of stone
    // against a rock face is not a blow with it. `heft` gives a block a
    // weight because it is carried; this asks a narrower question.
    primitive_shared::blocks::definition(types::block_kind(id)).tool?;
    let heft = crate::logic::hand::heft(held);
    Some((Material::of(id), 0.12 + 0.18 * heft, 1.08 - 0.2 * heft))
}

/// How much of the look-around ring has to come back water for the water
/// to be broad -- a sea, a lake -- rather than a channel: about ten of the
/// thirty-two probes, which a river two or three blocks wide crossing the
/// ring never reaches and a shore always does.
pub(crate) const OPEN_WATER: f32 = 0.3;

fn audible_current(at: (i32, i32, i32), water: types::BlockId, read: impl Fn(i32, i32, i32) -> Option<types::BlockId>) -> bool {
    primitive_shared::fluid::running(at.0, at.1, at.2, &|x, y, z| {
        if (x, y, z) == at { Some(water) } else { read(x, y, z) }
    }) != (0.0, 0.0)
}

/// Which bed the water around the player is, if any.
///
/// Surface area alone cannot distinguish a brook from a still pool. Only
/// a current or a river biome earns the stream recording; breaking waves
/// belong to open coastal water, not a large patch of inland lake.
pub(crate) fn water_bed(surface_share: f32, running: bool, biome: Option<Biome>) -> Option<Sfx> {
    if surface_share <= 0.0 {
        return None;
    }
    // Shore cells level out against the sand, but that little exchange
    // should never turn a coast into a close-miked brook.
    if matches!(biome, Some(Biome::Ocean | Biome::Beach)) {
        return (surface_share >= OPEN_WATER).then_some(Sfx::Surf);
    }
    if running || biome == Some(Biome::River) {
        return Some(Sfx::Stream);
    }
    None
}

/// Whether `held` is an axe: a tool whose work is timber.
fn is_axe(held: BlockId) -> bool {
    let def = primitive_shared::blocks::definition(types::block_kind(held));
    def.tool.is_some() && def.work == primitive_shared::blocks::Work::Wood
}

/// Everything one blow of a dig is heard as, at gains and pitches before
/// the blow's own jitter: the block, the soil under it if it is turf
/// (`bank::sod_of`), and the tool if it rings (`tool_voice`).
///
/// **A blow is two things meeting, and only one of them was ever heard**:
/// a flint axe, a copper one and a fist all made the same noise against
/// the same log, which is the whole of what a tool is, gone. So the tool's
/// own material is played under the block's, quiet and a little lower.
/// The sod is louder than the tool and under the rustle: a spade into a
/// meadow is mostly earth.
///
/// **An axe into timber is one recording, not a knock and a stone.** The
/// pair was what the owner called the axe's strange sound: Kenney's knock
/// on a board with a pick's clink under it. A chop is the blade biting --
/// the head is in it -- so it plays alone.
pub(crate) fn blow_sounds(block: BlockId, held: Option<BlockId>) -> [Option<(Sfx, f32, f32)>; 3] {
    let struck = Material::of(block);
    if struck == Material::Wood && held.is_some_and(is_axe) {
        return [Some((Sfx::Chop, 0.8, 1.0)), None, None];
    }
    [
        Some((Sfx::Material(Impact::Dig, struck), 0.8, 1.0)),
        bank::sod_of(block).map(|soil| (Sfx::Material(Impact::Dig, soil), 0.6, 0.95)),
        tool_voice(held, struck).map(|(tool, gain, pitch)| (Sfx::Material(Impact::Dig, tool), gain, pitch)),
    ]
}

#[cfg(test)]
#[path = "soundscape_tests.rs"]
mod tests;
