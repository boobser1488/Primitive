//! The small life round a player: butterflies over the flowers by day,
//! fireflies on a warm evening, bees round a wild hive, and bats in the
//! dark under the ground.
//!
//! ## Why these are the client's, and the gull is the server's
//!
//! Three places a living thing could be, and each was weighed:
//!
//! * **An animal on the server** (`logic::animals`) is a slot in the
//!   entity list, a position in every snapshot to every player near it, a
//!   thought and a physics step per tick, and a row in the species table
//!   that every exhaustive match in three crates has to name. That is the
//!   right price for something a player can *do* something to -- strike,
//!   butcher, be startled by alongside a friend -- and it is why the gull
//!   is one: two people on one beach must see the same flock go up. A
//!   butterfly is none of those things. Forty fireflies on a summer night
//!   as server animals would be forty entity updates a tick, for light.
//! * **A particle** (`engine::particles`) has no mind: it is thrown and it
//!   falls. A bat that goes up round a torch has to know where the torch is,
//!   and a butterfly that comes back to *its* flower has to remember the
//!   flower.
//! * **This**: a small pool beside the particles with a mind per critter,
//!   drawn into the particle buffer, costing no network, no save and no
//!   server time. What it gives up is that two players see different
//!   butterflies -- which nobody can tell, because a butterfly is not
//!   anywhere in particular. The day one of these becomes something a
//!   player can catch or eat, it moves to the server.
//!
//! ## Where the frog went
//!
//! **That day came for the frog.** It lived here -- a pool of frogs at the
//! bank of any fresh water, hopping in when a wolf came near, falling silent
//! round anything that meant harm -- until a frog became something a player
//! catches by hand and puts on a hook for a pike (`Species::Frog`,
//! `fishing::Bait::Frog`). Then there were two frogs at every pond, and they
//! disagreed: the one that could be caught was the server's, and the one
//! that sang was this one, which hushed for a wolf the server's frog did not
//! know about, kept singing when a player had taken every real frog off the
//! bank for bait, and went quiet for one player and not for the friend
//! beside them. A mechanic two people hear differently is not a mechanic.
//!
//! So it went, all of it: the spawner at the water, the hop, the hush, the
//! drawing. The server's frog hushes now (its `frog`, `HUSH_SECONDS`), for a
//! player heard at their own loudness and for a hunter it has seen, and the
//! quiet reaches every client as `Attitude::Alert`; the chorus is sung by
//! the frogs the server sent (`soundscape::calls`), in their hours and in
//! warm air -- the eight degrees that were learned here, "лягушки
//! игнорируют температуру и сезон", went with it (`soundscape::CHORUS_WARMTH_C`). What
//! stayed is the air: `air_here` is still asked here, once a frame, and the
//! crickets and the frogs both sing by it.
//!
//! ## What each is for
//!
//! **A mechanic should create a decision, not a chore**, and scenery is
//! neither -- so each of them carries one small true thing:
//!
//! * a **butterfly** says the ground here is in flower, and it keeps its
//!   distance from anybody who runs at it, so walking up on one is slower
//!   than walking past;
//! * **fireflies** say this is a warm evening in a wet place, which is the
//!   one time of the year the swamp is kind;
//! * **bees** are the hive's warning, and its season: a hive with bees about
//!   it is a hive that stings (`primitive_shared::bees`), a robbed one has
//!   twice as many and they come at anybody who stands close, and a hive with
//!   nothing flying is a cold day on which a raid costs nothing. The stings
//!   are the server's; what is drawn here is only what they look like
//!   before they happen;
//! * **bats** are the dark's own, and they say two things. Under the ground
//!   a colony hangs in the black and goes up round anybody who comes near --
//!   further off from a torch (`BAT_WARY_OF_A_TORCH`) -- so a cave that
//!   erupts in wings is a cave with a hollow in it big enough to roost in.
//!   And at dusk they pour out of the mouth of a cave into the open
//!   (`bat_dusk`): a stream of bats over a hillside at sunset is a cave the
//!   player has not found yet, and it is shown where it is.
//!
//! (The frogs were the fifth, and the one that was information; see above
//! for where they went.)
//!
//! ## What was rejected, and why
//!
//! Songbirds flushing from bushes are the server's fowl already, and the
//! warning they give is now the server's too (`logic::animals::survey`
//! flushes a bird off any hostile animal). Fish jumping are the sea's
//! (`Species::Fish`).
//!
//! **Bats were on this list and are not any more.** The note said they
//! "want caves this world does not mark and would be fireflies in a darker
//! coat". Both halves were answered rather than argued with: the world does
//! not mark a cave, but the light map does -- a hollow with no sky light and
//! three blocks of ground over it is a cave by any definition a bat has
//! (`hollow`), and the way out of one is the first cell along it that the
//! sky reaches (`way_out`). And what makes a bat not a firefly is the two
//! true things above: where the colony is, and where the cave mouth is at
//! dusk. Falling leaves were on it too, as decoration; they are the wind's
//! now, and say what season and what wood it is (`engine::breeze`). Tracks in snow or
//! mud were the most interesting and the least honest here: a track worth
//! following leads to an animal *outside* the interest radius, which the
//! client has never been told about, so the tracks it could draw would all
//! lead to animals already in plain view.

use glam::Vec3;

use primitive_shared::lighting::LightMap;
use primitive_shared::types::{self, BlockId, BLOCK_REEDS};
use primitive_shared::worldgen::Biome;

use crate::engine::mesh::pack_light;
use crate::engine::particles::ParticleVertex;
use crate::engine::texture::{FaceLayers, EXTRA_SNOW};
use crate::logic::chunk_manager::ChunkManager;

/// The most butterflies alive round one player.
///
/// Eight: a meadow in flower with something moving over it, not a swarm.
/// The spawner only puts one where a flower is, so a meadow with three
/// flowers in it has at most three places to put one anyway.
pub const MAX_BUTTERFLIES: usize = 8;

/// The most fireflies drawn at once: the glades nearest the player
/// (`MAX_GLADES_LIT`, and the few the edge is easing past), each with at
/// most `GLADE_FLIES.1`. Each is two quads.
pub const MAX_FIREFLIES: usize = (MAX_GLADES_LIT + GLADE_EDGE_SLACK) * GLADE_FLIES.1 as usize;

/// **Fireflies belong to places, not to the player.**
///
/// "светлячки появляются только возле игрока и это прям заметно": they used
/// to be put down like the butterflies, a few at a time in a ring six to
/// twenty-two blocks round wherever the player stood, and forgotten past
/// thirty. Walking along a river at dusk, the lights walked with the walker
/// -- a lit ring that kept its distance, empty ahead until it was nearly
/// underfoot and empty behind as soon as it was passed; and the same bank
/// had its fireflies in different places every time it was looked at.
///
/// Now the ground is cut into squares `GLADE_SIDE` across, and each square
/// either is a glade or is not, by a hash of where it is and what is there
/// (`survey`): a bank or a stand of reeds out of the dry belt, or a clearing
/// in a wet wood. A glade's fireflies are a function of the glade and the
/// clock (`glade_flies`) -- where each hangs, how it drifts, when it blinks
/// and when in the evening it comes out -- so the same reeds light up every
/// evening, walking past them moves none of them, and they are there from
/// across the meadow as well as from the bank, fading in with distance
/// (`GLADE_FULL` to `GLADE_REACH`) instead of starting at a ring.
///
/// Rejected: **the old spawner with a wider ring**, which moves the ring
/// out without making a place of anything; and **fireflies as remembered
/// critters seeded at their glade**, which would still need a mind and a
/// pool slot each and still disperse differently on every visit, for no more
/// than a drift that a sum of slow sines draws as well.
const GLADE_SIDE: i32 = 8;
/// Within this many blocks of the player a glade is surveyed and drawn, and
/// within `GLADE_FULL` its fireflies are as bright as they will be. Between
/// them they fade with distance: from the far side of a meadow a bank is a
/// few faint sparks that come up as it is walked towards.
const GLADE_REACH: f32 = 44.0;
const GLADE_FULL: f32 = 28.0;
/// How far the presence fades in over, in blocks, below the glade that is
/// one too many (`MAX_GLADES_LIT`): the cap moves the edge in rather than
/// cutting a glade off.
const GLADE_FADE_SPAN: f32 = 12.0;
/// The most glades drawn at once, nearest first -- give or take the few the
/// edge is still easing past (`GLADE_EDGE_PACE`, `GLADE_EDGE_SLACK`).
const MAX_GLADES_LIT: usize = 10;
/// **How fast the cap's edge moves**, blocks a second, and how many glades
/// past the cap may still be drawn while it does. The edge is where the
/// first glade too many is; it moves no faster than a player runs, except
/// when a square is surveyed or a glade comes out, and then it would jump --
/// and every glade between where it was and where it went would go out on
/// one frame. Eased, they fade.
const GLADE_EDGE_PACE: f32 = 8.0;
const GLADE_EDGE_SLACK: usize = 4;
/// How long a glade takes to come up the first time it is seen, seconds:
/// a square surveyed for the first time near the player -- arriving in a
/// world, or the feet gone up a cliff (`GLADE_RESURVEY_CLIMB`) -- fades its
/// fireflies in rather than lighting them on the frame it was read.
const GLADE_FIRST_SEEN: f32 = 1.5;
/// How many fireflies rise from a glade, at least and at most.
const GLADE_FLIES: (u32, u32) = (3, 6);
/// How many squares are surveyed a frame, nearest first. Sixty-four columns
/// a square, each read from `GLADE_BAND` over the player's feet down to the
/// first thing that is not air: a few thousand reads a frame, for about a
/// second after arriving somewhere, and then nothing until a square comes
/// into reach.
const GLADE_SURVEYS_A_FRAME: usize = 2;
/// How far above and below the player's feet a square's ground is looked
/// for; and how far the feet go up or down before every square is surveyed
/// again in the new band (a glade under a cliff the player has climbed is
/// not a glade they can see).
const GLADE_BAND: i32 = 24;
const GLADE_RESURVEY_CLIMB: i32 = 12;
/// The share of squares with a bank or reeds in them that are glades, and
/// of squares of open wet wood: a pond has its lights on most evenings'
/// walks, and a forest is not one lit carpet.
const GLADE_BANK_CHANCE: f32 = 0.75;
const GLADE_WOODS_CHANCE: f32 = 0.22;

/// The most bees round one player, over every hive in reach.
///
/// Eighteen: a robbed hive's swarm and a calm one's handful at once. Each is
/// a box and two wings, eight quads.
pub const MAX_BEES: usize = 18;

/// How many bees fly round a full hive, and round one that has been robbed.
///
/// **The count is the anger** (`bees::stings` has one sting more for every
/// comb missing), so it is drawn: a player walking back to a hive they
/// raided an hour ago sees twice the bees before they reach for it.
const BEES_CALM: usize = 4;
const BEES_ANGRY: usize = 8;

/// How often the hives near the player are looked for, in seconds, and how
/// far round the player, in blocks.
///
/// **A box and not a column a look**, which is what everything else here
/// is found with, because a hive is one cell in a wood of hundreds of trunks:
/// a look at eight columns a second would find the hive a player is standing
/// under a minute after they walked up. Twenty-five across and eleven high
/// every two seconds is some three thousand reads a second -- a fraction of
/// a millisecond, and the bees are there before the player is.
const HIVE_LOOK_EVERY: f32 = 2.0;
const HIVE_REACH: i32 = 12;
const HIVE_BELOW: i32 = 4;
const HIVE_ABOVE: i32 = 6;

/// How near a player comes to a robbed hive before its bees come out at them,
/// in blocks. Nearer than the reach a hive can be raided from, so the swarm
/// is what a raider walks into, not a thing that chases a passer-by.
const BEE_ANGRY_REACH: f32 = 3.5;

/// How often the pool looks for somewhere to put a new critter, in
/// seconds.
///
/// **One column a look**, about eight a second, and each look is at most
/// `PROBE_UP + PROBE_DOWN` block reads -- so the whole of the searching
/// costs under a hundred and fifty reads a second however much of the
/// world is loaded. Scanning a disc round the player once a second would
/// be fifteen hundred columns for the same answer arriving a little sooner.
const LOOK_EVERY: f32 = 0.12;

/// The ring a new critter is put in, in blocks from the player.
///
/// Outside six so nothing appears at arm's length; inside twenty-two so
/// it is near enough to be seen arriving at the flower rather than blinking
/// into being in the middle distance.
const NEAREST: f32 = 6.0;
const FURTHEST: f32 = 22.0;

/// Beyond this a critter is forgotten, as `DESPAWN_DISTANCE` forgets an
/// animal. Past `FURTHEST`, so nothing is put down and taken away again in
/// the same few steps.
const FORGET_BEYOND: f32 = 30.0;

/// How far above and below the player's feet a look reads a column.
const PROBE_UP: i32 = 8;
const PROBE_DOWN: i32 = 10;

/// Faster than this, in blocks a second, the player is running -- and
/// everything small notices them from further off (`RUNNING_WARINESS`).
///
/// Between the walk (4.3) and the sprint (6.45), so walking is walking.
const RUNNING: f32 = 5.0;

/// How much further off a running player is noticed.
///
/// **The reason walking up to a butterfly is different from running at it**:
/// a player who wants to see one stands still in the meadow, and one who
/// sprints through it sees wings going up. The frogs shared it once; the
/// server's frog hears a player by their gait (`Gait::loudness`) instead.
const RUNNING_WARINESS: f32 = 1.8;

/// How near a walking player comes before a butterfly takes flight, in
/// blocks.
const BUTTERFLY_WARY: f32 = 2.2;

/// Degrees over freezing each needs before it is out at all.
///
/// Measured against the climate, the season *and the hour* (`warmth_now`),
/// so a swamp in winter is as empty as a tundra in summer and a cold spring
/// night is silent. Fireflies last, because they are the height of summer
/// and nothing else. (The frogs' eight, and the story of how it was learned,
/// went to the soundscape with them: `soundscape::CHORUS_WARMTH_C`.)
const BUTTERFLY_WARMTH_C: f32 = 10.0;
const FIREFLY_WARMTH_C: f32 = 14.0;

/// The most bats round one player: two small colonies, or one and the
/// stream leaving a cave mouth. Each is a box and two wings.
pub const MAX_BATS: usize = 14;

/// How many go up together.
const BAT_COLONY: (usize, usize) = (3, 6);

/// How often the rock round the player is searched for hollows, in seconds,
/// and how far.
///
/// **A box, like the hives, and not a column a look.** A hollow a bat roosts
/// in is a few dozen cells in a cube of ten thousand, and one column in a
/// ring would find the cave the player is standing in a minute after they
/// walked out of it. Twenty-five across and fifteen high every three seconds
/// is three thousand reads a second, most of them stone that is not asked
/// anything more; only air in the dark goes on to count its roof.
const BAT_SEARCH_EVERY: f32 = 3.0;
const BAT_REACH: i32 = 12;
const BAT_BELOW: i32 = 10;
const BAT_ABOVE: i32 = 4;
/// How many hollows are remembered from a search.
const BAT_HOLLOWS_KEPT: usize = 48;

/// What counts as dark: sky light at most this (of fifteen) and block light
/// at most `BAT_DARK_BLOCK`.
///
/// **Four and not nought**, so the back of a short cave counts: sky light
/// falls a level a block from the mouth, and a bat roosts a dozen blocks in,
/// not only where no daylight has ever reached. Block light three, so a torch
/// on the wall -- which is fourteen at the flame -- clears a colony out of
/// every cell it lights, and one burning at the far end of a long gallery does
/// not.
const BAT_DARK_SKY: u8 = 4;
const BAT_DARK_BLOCK: u8 = 3;

/// How many solid cells, in the eight over a hollow, make it *under the
/// ground* rather than under a roof.
///
/// Three: a hut's roof is one course, and a player's dark barn is not a cave
/// -- nor is the shade under the canopy of a wood.
const BAT_ROOF: usize = 3;
const BAT_ROOF_LOOK: i32 = 8;

/// Sky light that is the open air at a cave's mouth, for `way_out`, and how
/// far along a gallery the way out is looked for.
const BAT_MOUTH_SKY: u8 = 12;
const BAT_WAY_OUT: i32 = 16;

/// Sky light at the player's head at or under which they are *in* the dark
/// themselves, and a colony may be found round them.
///
/// **Colonies are only put down round a player who is underground.** A cave
/// ten blocks under a meadow is a hollow by every rule here, and a colony
/// roosting in it would be wingbeats coming up out of the grass. The dusk
/// stream is the one way a bat is seen from the open, and it is the one that
/// comes *to* the open.
const BAT_PLAYER_IN_THE_DARK: u8 = 10;

/// How near a player comes before a colony goes up, in blocks -- and how
/// near with a lit torch in their hand. Twice as far: a bat's whole life is
/// keeping out of the light.
const BAT_WARY: f32 = 5.0;
const BAT_WARY_OF_A_TORCH: f32 = 10.0;

/// How fast a bat flies, and flees, in blocks a second.
const BAT_SPEED: f32 = 3.4;
const BAT_FLEEING: f32 = 6.0;

/// **How far apart two bats hang from one roof**, in blocks: a folded bat
/// is six hundredths across (`build_into`), so this is a body's width of
/// roof between each and the next -- a row of dark drops, not one.
const BAT_HANG_APART: f32 = 0.16;

/// **How close one bat lets another come in flight**, in blocks, and how
/// hard it turns off when one does.
///
/// "летучие мыши скапливаются в одном пикселе": a colony flying in a gallery
/// too narrow for most of the points it wandered toward fell back, bat after
/// bat, on the one point every refused wander fell back to -- its home -- and
/// there it hung, five bats in one place, drawn as one dark speck with
/// wings. Measured over five minutes of night in the gallery the test uses,
/// two bats were within an eighth of a block of each other in 8117 frames of
/// 9000, and the colony drew in to a hundredth of a block about its middle.
/// A real colony in flight is a swirl that never touches: each keeps clear
/// of the next by echo, which is this.
const BAT_ROOM: f32 = 0.9;
const BAT_SHY: f32 = 9.0;

/// How long a bat that has come out of a cave at dusk hunts over the open
/// before it is out of sight, in seconds.
const BAT_HUNTS: (f32, f32) = (22.0, 40.0);

/// How long between the groups a cave mouth lets out at dusk, in seconds.
const BAT_STREAM_EVERY: (f32, f32) = (4.0, 9.0);

/// What a critter is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Butterfly,
    Firefly,
    Bee,
    Bat,
}

/// What it is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// On its flower, or hanging from the roof of its cave.
    Resting,
    /// Flying about its flower, or drifting.
    Flying,
    /// Getting away from somebody.
    Fleeing,
    /// A bat on its way out of a cave at dusk: to the mouth (`via`), then
    /// out to `home` over the open, then hunting round it.
    Emerging,
}

#[derive(Debug, Clone, Copy)]
struct Critter {
    /// For tests, which have to follow one critter through a `retain`.
    id: u32,
    kind: Kind,
    position: glam::DVec3,
    velocity: Vec3,
    /// The flower, the patch of air over the grass, the hive, or the
    /// point over the open a bat hunts round.
    home: Vec3,
    /// Where a flight is aimed.
    target: Vec3,
    facing: f32,
    state: State,
    /// Seconds left of whatever `state` is doing.
    timer: f32,
    /// Seconds until a flying butterfly picks a new point near its flower.
    retarget: f32,
    /// Seconds of life, for the wingbeat and the blink.
    phase: f32,
    /// Which colour, and each firefly's own blink period.
    shade: u8,
    /// 0..1: how much of it is there. Fades in on arrival and out on
    /// leaving, so nothing blinks into or out of the world.
    fade: f32,
    /// Its hour is over and it is going.
    leaving: bool,
    /// A bee from a robbed hive, out for whoever comes near; a bat that
    /// has reached the open and is hunting.
    calling: bool,
    /// The mouth of the cave an emerging bat is making for.
    via: Vec3,
}

/// What the pool needs to know about the world this frame.
///
/// Borrowed, like `Soundscape`'s `Frame`, because most of it is the world.
pub struct Surroundings<'a> {
    pub chunks: &'a ChunkManager,
    /// The player's feet.
    pub player: Vec3,
    /// The world's age in days, with the hour in the fraction -- the clock
    /// the seasons run on (`Sky::world_days`).
    pub world_time: f32,
    /// Raining or snowing.
    pub wet: bool,
    /// The biome of a column, its climate temperature (the generator's 0..1)
    /// and its share of the year's swing (`season::seasonal_swing`), at a
    /// cell. A closure so the tests can say "a warm swamp" without a
    /// generator, and the game can ask its own `WorldGen`.
    pub country: &'a dyn Fn(i32, i32, i32) -> (Biome, f32, f32),
    /// The world's light, which is how a bat knows a cave: see `hollow`.
    pub light: &'a LightMap,
    /// A lit torch in the player's hand. See `BAT_WARY_OF_A_TORCH`.
    pub lantern: bool,
}

/// The pool.
pub struct Critters {
    live: Vec<Critter>,
    seed: u32,
    next_id: u32,
    look_in: f32,
    /// Degrees over freezing at the player this frame (`warmth_now`), which
    /// every creature near enough to be alive is also standing in.
    warm_here: f32,
    /// ...and the country the player is in, asked in the same call. Both
    /// are handed to the soundscape for the crickets (`air_here`).
    biome_here: Option<Biome>,
    last_player: Option<Vec3>,
    /// The wild hives near the player at the last look, and what was in them.
    hives: Vec<((i32, i32, i32), BlockId)>,
    hive_look_in: f32,
    /// Dark hollows under the ground near the player at the last search.
    hollows: Vec<(i32, i32, i32)>,
    bat_search_in: f32,
    /// Seconds until a cave mouth lets the next group out, at dusk.
    bat_stream_in: f32,
    /// Every square within reach that has been surveyed, glade or not
    /// (`survey`), and the height of the feet it was surveyed from.
    glades: std::collections::HashMap<(i32, i32), Option<Glade>>,
    glades_from_y: i32,
    /// The square the player was in when every square round it had been
    /// surveyed: nothing to look for until they leave it.
    surveyed_round: Option<(i32, i32)>,
    /// Seconds of the pool's life, the clock the fireflies drift and blink
    /// by. Double, because a session is long and a sine of a large float
    /// steps.
    clock: f64,
    /// How dry the evening is, eased: rain puts the fireflies out over a
    /// second or two rather than at once.
    firefly_air: f32,
    /// The fireflies drawn this frame.
    shown: Vec<Firefly>,
    /// Where the presence of the glades reaches nothing, eased
    /// (`GLADE_EDGE_PACE`).
    glade_edge: f32,
}

/// **A glade**: where its fireflies rise from, the climate there, and how
/// many. See `GLADE_SIDE`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Glade {
    /// The middle of the top of the ground cell they rise from.
    at: glam::DVec3,
    /// The generator's climate there and its share of the year's swing:
    /// how warm the glade is now is `warmth_now` of these.
    climate: (f32, f32),
    flies: u32,
    /// Every firefly of it is drawn from this.
    seed: u32,
    /// The pool's clock when it was surveyed (`GLADE_FIRST_SEEN`).
    seen_at: f64,
}

/// **A firefly, this frame**: which glade's and which of it, where, how much
/// of it is there (`presence`: the evening, the weather, the warmth and the
/// distance) and how lit it is in its blink.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Firefly {
    id: (u32, u32),
    position: glam::DVec3,
    presence: f32,
    blink: f32,
}

impl Default for Critters {
    fn default() -> Self {
        Self::new()
    }
}

impl Critters {
    pub fn new() -> Self {
        Self {
            live: Vec::with_capacity(MAX_BUTTERFLIES + MAX_FIREFLIES + MAX_BEES + MAX_BATS),
            seed: 0x51A5_F00D,
            next_id: 0,
            look_in: 0.0,
            warm_here: f32::INFINITY,
            biome_here: None,
            last_player: None,
            hives: Vec::new(),
            hive_look_in: 0.0,
            hollows: Vec::new(),
            bat_search_in: 0.0,
            bat_stream_in: 0.0,
            glades: std::collections::HashMap::new(),
            glades_from_y: 0,
            surveyed_round: None,
            clock: 0.0,
            firefly_air: 0.0,
            shown: Vec::with_capacity(MAX_FIREFLIES),
            glade_edge: GLADE_REACH,
        }
    }

    /// How many are alive, for the F3 panel's sort of question: the pool's,
    /// and the fireflies drawn.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn len(&self) -> usize {
        self.live.len() + self.shown.len()
    }

    /// Beside `len` because clippy asks for the pair, and read by nothing yet.
    #[allow(dead_code)]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The country under the player and how warm the air is there now, in
    /// degrees over freezing -- for the crickets (`soundscape::cricket_chorus`)
    /// and the frogs (`soundscape::calls`), which sing by the same air. `None`
    /// before the first frame in a world.
    pub fn air_here(&self) -> Option<(Biome, f32)> {
        self.biome_here.map(|biome| (biome, self.warm_here))
    }

    /// Where the bats on the wing are, for the soundscape's wingbeats.
    pub fn flapping(&self) -> Vec<Vec3> {
        self.live
            .iter()
            .filter(|c| c.kind == Kind::Bat && c.state != State::Resting && !c.leaving)
            .map(|c| c.position.as_vec3())
            .collect()
    }

    /// Where the bees that are flying are, for the soundscape's hum.
    pub fn buzzing(&self) -> Vec<Vec3> {
        self.live.iter().filter(|c| c.kind == Kind::Bee && !c.leaving).map(|c| c.position.as_vec3()).collect()
    }

    fn random(&mut self) -> f32 {
        // xorshift32, as `Particles` uses: a scatter nobody replays.
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        (self.seed >> 8) as f32 / (1 << 24) as f32
    }

    fn between(&mut self, low: f32, high: f32) -> f32 {
        low + self.random() * (high - low)
    }

    /// One frame: look for somewhere to put something, then let everything
    /// alive do what it does.
    pub fn update(&mut self, around: &Surroundings<'_>, dt: f32) {
        // A hitch of a whole second must not throw a bat through the rock.
        let dt = dt.clamp(0.0, 0.1);
        let running = match self.last_player {
            Some(last) if dt > 0.0 => (around.player - last).length() / dt > RUNNING,
            _ => false,
        };
        self.last_player = Some(around.player);
        let hour = around.world_time.rem_euclid(1.0);
        // **Asked every frame, not only when something appears.** Everything
        // alive here is within `FORGET_BEYOND` of the player, so the air at
        // the player is the air they are in; one closure call a frame, where
        // a call per critter would be forty.
        let (biome, temperature, swing) =
            (around.country)(around.player.x.floor() as i32, around.player.y.floor() as i32, around.player.z.floor() as i32);
        self.warm_here = warmth_now(temperature, around.world_time, swing);
        self.biome_here = Some(biome);

        self.look_in -= dt;
        while self.look_in <= 0.0 {
            self.look_in += LOOK_EVERY;
            self.look(around, hour);
        }

        self.hive_look_in -= dt;
        if self.hive_look_in <= 0.0 {
            self.hive_look_in = HIVE_LOOK_EVERY;
            self.look_for_hives(around);
        }
        self.send_out_bees(around, hour);

        self.bat_search_in -= dt;
        if self.bat_search_in <= 0.0 {
            self.bat_search_in = BAT_SEARCH_EVERY;
            self.search_for_hollows(around);
        }
        self.bat_stream_in -= dt;
        self.rouse_bats(around, hour);

        self.clock += f64::from(dt);
        self.keep_glades(around);
        self.light_glades(around, hour, dt);

        let wariness = if running { RUNNING_WARINESS } else { 1.0 };
        for index in 0..self.live.len() {
            let mut critter = self.live[index];
            let keep = if (critter.position.as_vec3() - around.player).length() > FORGET_BEYOND {
                false
            } else {
                match critter.kind {
                    Kind::Butterfly => self.butterfly(&mut critter, around, hour, wariness, dt),
                    // Never in the pool: a glade's (`light_glades`).
                    Kind::Firefly => false,
                    Kind::Bee => self.bee(&mut critter, around, hour, dt),
                    Kind::Bat => self.bat(&mut critter, around, hour, dt),
                }
            };
            critter.phase += dt;
            if !keep {
                critter.fade = -1.0;
            }
            self.live[index] = critter;
        }
        self.live.retain(|c| c.fade >= 0.0);
    }

    fn count(&self, kind: Kind) -> usize {
        if kind == Kind::Firefly {
            return self.shown.len();
        }
        self.live.iter().filter(|c| c.kind == kind).count()
    }

    /// **The squares round the player, surveyed nearest first**, a few a
    /// frame (`GLADE_SURVEYS_A_FRAME`), and those out of reach forgotten.
    /// A square in a chunk not loaded yet is left for a later frame rather
    /// than remembered as nothing.
    fn keep_glades(&mut self, around: &Surroundings<'_>) {
        let feet_y = around.player.y.floor() as i32;
        if (feet_y - self.glades_from_y).abs() > GLADE_RESURVEY_CLIMB {
            self.glades.clear();
            self.glades_from_y = feet_y;
            self.surveyed_round = None;
        }
        let player = around.player.as_dvec3();
        let square = glade_square(player);
        let out = f64::from(GLADE_REACH) + f64::from(GLADE_SIDE);
        self.glades.retain(|&at, _| glade_square_distance(at, player) <= out);
        if self.surveyed_round == Some(square) {
            return;
        }
        let reach = (GLADE_REACH / GLADE_SIDE as f32).ceil() as i32 + 1;
        let mut wanted: Vec<(f64, (i32, i32))> = Vec::new();
        for dz in -reach..=reach {
            for dx in -reach..=reach {
                let at = (square.0 + dx, square.1 + dz);
                let distance = glade_square_distance(at, player);
                if distance <= out && !self.glades.contains_key(&at) {
                    wanted.push((distance, at));
                }
            }
        }
        wanted.sort_by(|a, b| a.0.total_cmp(&b.0));
        // **Past the squares not loaded yet**, which are asked again next
        // frame: the nearest unsurveyed squares of a player at the edge of
        // what is loaded are the unloaded ones, and taken in order they held
        // back every loaded square behind them. A square is half a chunk
        // and never straddles two, so asking one that is not loaded costs a
        // single chunk lookup.
        let (mut surveyed, mut unknown) = (0, false);
        for &(_, at) in &wanted {
            if surveyed >= GLADE_SURVEYS_A_FRAME {
                unknown = true;
                break;
            }
            match survey(around.chunks, around.country, at, self.glades_from_y) {
                Some(glade) => {
                    let clock = self.clock;
                    self.glades.insert(at, glade.map(|glade| Glade { seen_at: clock, ..glade }));
                    surveyed += 1;
                }
                None => unknown = true,
            }
        }
        if !unknown {
            self.surveyed_round = Some(square);
        }
    }

    /// **This frame's fireflies**, from the glades nearest the player: each
    /// where its glade and the clock put it (`glade_flies`), as present as the
    /// evening, the rain, the glade's warmth and its distance let it be.
    fn light_glades(&mut self, around: &Surroundings<'_>, hour: f32, dt: f32) {
        let wanted_air = if around.wet { 0.0 } else { 1.0 };
        // Out in the rain as the old ones left (six tenths a second), back
        // over a second.
        let rate = if wanted_air < self.firefly_air { 0.6 } else { 1.0 };
        self.firefly_air += (wanted_air - self.firefly_air).clamp(-rate * dt, rate * dt);
        self.shown.clear();
        if self.firefly_air <= 0.0 || !firefly_hour(hour) {
            return;
        }
        let player = around.player.as_dvec3();
        // The glades warm enough to have anything out, nearest first.
        let mut lit: Vec<(f32, f32, Glade)> = self
            .glades
            .values()
            .flatten()
            .filter_map(|glade| {
                let warm = warmth_now(glade.climate.0, around.world_time, glade.climate.1);
                // A degree either side of the line, so a cooling night puts
                // them out one by one rather than all on one frame.
                let warmth = ((warm - FIREFLY_WARMTH_C + 1.0) / 2.0).clamp(0.0, 1.0);
                let distance = (glade.at - player).with_y(0.0).length() as f32;
                (warmth > 0.0 && distance < GLADE_REACH).then_some((distance, warmth, *glade))
            })
            .collect();
        lit.sort_by(|a, b| a.0.total_cmp(&b.0));
        // **The cap moves the edge in, it does not cut a glade off**: with
        // more lit glades than are drawn, the first one left out is where
        // the presence reaches nothing, so a glade crossing the cap's line
        // is dark on both sides of it. Eased, because the line jumps when a
        // square is surveyed (`GLADE_EDGE_PACE`).
        let wanted_edge = lit.get(MAX_GLADES_LIT).map_or(GLADE_REACH, |&(distance, _, _)| distance.min(GLADE_REACH));
        self.glade_edge += (wanted_edge - self.glade_edge).clamp(-GLADE_EDGE_PACE * dt, GLADE_EDGE_PACE * dt);
        let edge = self.glade_edge;
        let full = GLADE_FULL.min(edge - GLADE_FADE_SPAN).max(0.0);
        for &(distance, warmth, glade) in lit.iter().take(MAX_GLADES_LIT + GLADE_EDGE_SLACK) {
            let near = 1.0 - smoothstep(full, edge, distance);
            let first_seen = ((self.clock - glade.seen_at) as f32 / GLADE_FIRST_SEEN).clamp(0.0, 1.0);
            let presence = self.firefly_air * warmth * near * first_seen;
            if presence <= 0.0 {
                continue;
            }
            for fly in glade_flies(&glade, self.clock, hour) {
                let presence = presence * fly.presence;
                // Not asked whether it drifted into the bank: a speck a texel
                // into a face is hidden by the face, and one taken away for
                // it would be a light going out for no reason a player sees.
                if presence <= 0.0 {
                    continue;
                }
                // **Parted round the player**, as the drifting ones were pushed
                // off: as far as the player is inside the room they keep, out
                // along the line from the chest -- a displacement, not a
                // push, so nothing is remembered and the fly is back where its
                // glade has it the moment the player has gone by.
                let chest = player + glam::DVec3::Y;
                let off = fly.position - chest;
                let apart = off.length();
                let position = if apart < f64::from(FIREFLY_ROOM) {
                    fly.position + off.normalize_or(glam::DVec3::Y) * (f64::from(FIREFLY_ROOM) - apart)
                } else {
                    fly.position
                };
                self.shown.push(Firefly { position, presence, ..fly });
            }
        }
    }

    /// One column, and the butterfly it will hold. (Fireflies were put down
    /// here too, in the same ring; they are a glade's now: `GLADE_SIDE`.)
    fn look(&mut self, around: &Surroundings<'_>, hour: f32) {
        let angle = self.between(0.0, std::f32::consts::TAU);
        let distance = self.between(NEAREST, FURTHEST);
        let x = (around.player.x + angle.cos() * distance).floor() as i32;
        let z = (around.player.z + angle.sin() * distance).floor() as i32;
        let Some(spot) = look_at(around.chunks, x, z, around.player.y.floor() as i32) else {
            return;
        };
        let (_, temperature, swing) = (around.country)(x, spot.ground_y, z);
        let warm = warmth_now(temperature, around.world_time, swing);
        let top = Vec3::new(x as f32 + 0.5, spot.ground_y as f32 + 1.0, z as f32 + 0.5);

        // Every flower, the four new ones too (`types::is_flower`): a
        // butterfly over a drift of poppies is the steppe in May.
        if spot.plant.is_some_and(types::is_flower)
            && butterfly_hour(hour)
            && !around.wet
            && warm >= BUTTERFLY_WARMTH_C
            && self.count(Kind::Butterfly) < MAX_BUTTERFLIES
        {
            let flower = top + Vec3::new(0.0, 0.35, 0.0);
            let shade = (self.random() * 4.0) as u8;
            let timer = self.between(1.0, 4.0);
            self.add(Critter {
                kind: Kind::Butterfly,
                position: (flower + Vec3::new(0.0, 1.5, 0.0)).as_dvec3(),
                home: flower,
                target: flower,
                state: State::Flying,
                timer,
                shade,
                fade: 0.0,
                ..self.blank(flower)
            });
        }
    }

    /// Every wild hive in the box round the player. See `HIVE_LOOK_EVERY`.
    fn look_for_hives(&mut self, around: &Surroundings<'_>) {
        self.hives.clear();
        let (px, py, pz) = (
            around.player.x.floor() as i32,
            around.player.y.floor() as i32,
            around.player.z.floor() as i32,
        );
        for y in py - HIVE_BELOW..=py + HIVE_ABOVE {
            for z in pz - HIVE_REACH..=pz + HIVE_REACH {
                for x in px - HIVE_REACH..=px + HIVE_REACH {
                    if let Some(block) = around.chunks.block_at(x, y, z).filter(|&b| primitive_shared::bees::is_hive(b)) {
                        self.hives.push(((x, y, z), block));
                    }
                }
            }
        }
    }

    /// One more bee round any hive that has fewer than it should, if the
    /// bees are out at all: by day, dry, and warm enough to fly
    /// (`bees::BEES_FLY_C`, the line the server stings by).
    fn send_out_bees(&mut self, around: &Surroundings<'_>, hour: f32) {
        if !bee_hour(hour) || around.wet {
            return;
        }
        for index in 0..self.hives.len() {
            if self.count(Kind::Bee) >= MAX_BEES {
                return;
            }
            let ((x, y, z), block) = self.hives[index];
            let (_, temperature, swing) = (around.country)(x, y, z);
            if warmth(temperature, around.world_time, swing) < primitive_shared::bees::BEES_FLY_C {
                continue;
            }
            let hive = Vec3::new(x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5);
            let wanted = if primitive_shared::bees::honey_in(block) < primitive_shared::bees::HIVE_FULL {
                BEES_ANGRY
            } else {
                BEES_CALM
            };
            let here = self.live.iter().filter(|c| c.kind == Kind::Bee && c.home == hive && !c.leaving).count();
            if here >= wanted {
                continue;
            }
            // Out of the underside, where the comb is open.
            let at = hive + Vec3::new(self.between(-0.3, 0.3), -0.6, self.between(-0.3, 0.3));
            let shade = (self.random() * 255.0) as u8;
            self.add(Critter {
                kind: Kind::Bee,
                position: at.as_dvec3(),
                home: hive,
                target: at,
                state: State::Flying,
                shade,
                calling: wanted == BEES_ANGRY,
                fade: 0.0,
                ..self.blank(at)
            });
        }
    }

    fn blank(&self, at: Vec3) -> Critter {
        Critter {
            id: 0,
            kind: Kind::Firefly,
            position: at.as_dvec3(),
            velocity: Vec3::ZERO,
            home: at,
            target: at,
            facing: 0.0,
            state: State::Resting,
            timer: 0.0,
            retarget: 0.0,
            phase: 0.0,
            shade: 0,
            fade: 1.0,
            leaving: false,
            calling: false,
            via: at,
        }
    }

    fn add(&mut self, mut critter: Critter) {
        self.next_id = self.next_id.wrapping_add(1);
        critter.id = self.next_id;
        self.live.push(critter);
    }

    fn butterfly(&mut self, c: &mut Critter, around: &Surroundings<'_>, hour: f32, wariness: f32, dt: f32) -> bool {
        if !butterfly_hour(hour) || around.wet || self.warm_here < BUTTERFLY_WARMTH_C {
            c.leaving = true;
        }
        if c.leaving {
            // Up and away over a couple of seconds, thinning as it goes.
            c.velocity = c.velocity.lerp(Vec3::new(c.velocity.x, 1.2, c.velocity.z), (dt * 2.0).min(1.0));
            c.position += (c.velocity * dt).as_dvec3();
            c.fade -= dt * 0.5;
            return c.fade > 0.0;
        }
        c.fade = (c.fade + dt * 2.0).min(1.0);

        let near = nearest(c.position.as_vec3(), std::slice::from_ref(&around.player));
        if near.0 < BUTTERFLY_WARY * wariness && c.state != State::Fleeing {
            let away = (c.position.as_vec3() - near.1).with_y(0.0).normalize_or(Vec3::X);
            c.state = State::Fleeing;
            c.timer = 2.5;
            c.target = c.position.as_vec3() + away * 5.0 + Vec3::new(0.0, 1.5, 0.0);
        }

        match c.state {
            State::Resting => {
                c.velocity = Vec3::ZERO;
                c.position = c.home.as_dvec3();
                c.timer -= dt;
                if c.timer <= 0.0 {
                    c.state = State::Flying;
                    c.timer = self.between(3.0, 8.0);
                    c.retarget = 0.0;
                }
            }
            _ => {
                c.timer -= dt;
                c.retarget -= dt;
                if c.state == State::Flying {
                    if c.timer <= 0.0 {
                        // Back to the flower, and down on it once there.
                        c.target = c.home;
                        if (c.position.as_vec3() - c.home).length() < 0.3 {
                            c.state = State::Resting;
                            c.timer = self.between(2.0, 6.0);
                            return true;
                        }
                    } else if c.retarget <= 0.0 {
                        c.retarget = self.between(0.5, 1.2);
                        c.target = c.home
                            + Vec3::new(self.between(-2.5, 2.5), self.between(0.3, 1.6), self.between(-2.5, 2.5));
                    }
                } else if c.timer <= 0.0 {
                    c.state = State::Flying;
                    c.timer = self.between(3.0, 6.0);
                }
                let speed = if c.state == State::Fleeing { 3.0 } else { 1.4 };
                let wanted = (c.target - c.position.as_vec3()).normalize_or_zero() * speed;
                // **A flutter, not a flight line.** A butterfly that flew
                // straight at its target would be a small bird.
                let flutter = Vec3::new(self.between(-1.0, 1.0), self.between(-1.0, 1.0), self.between(-1.0, 1.0));
                c.velocity += flutter * 6.0 * dt;
                c.velocity = c.velocity.lerp(wanted, (dt * 3.0).min(1.0));
                let next = c.position + (c.velocity * dt).as_dvec3();
                if solid(around.chunks, next.as_vec3()) {
                    c.velocity.y = 1.0;
                    c.position.y += f64::from(dt);
                } else {
                    c.position = next;
                }
                if c.velocity.length_squared() > 1e-4 {
                    c.facing = c.velocity.z.atan2(c.velocity.x);
                }
            }
        }
        true
    }

    /// A bee: darting round its hive, and at the nearest player if the hive
    /// was robbed and they are standing at it.
    ///
    /// `calling` is borrowed for "this hive is angry", which a bee has no
    /// voice for otherwise; it is set when the bee comes out and read here.
    fn bee(&mut self, c: &mut Critter, around: &Surroundings<'_>, hour: f32, dt: f32) -> bool {
        let hive_cell = (c.home.x.floor() as i32, c.home.y.floor() as i32, c.home.z.floor() as i32);
        let hive_there = self.hives.iter().any(|&(at, _)| at == hive_cell);
        if !bee_hour(hour) || around.wet || !hive_there {
            c.leaving = true;
        }
        if c.leaving {
            // Back into the comb, or -- the hive gone -- off and away.
            let home = if hive_there { c.home } else { c.position.as_vec3() + Vec3::Y };
            c.position = c.position.lerp(home.as_dvec3(), f64::from((dt * 2.0).min(1.0)));
            c.fade -= dt * 0.8;
            return c.fade > 0.0;
        }
        c.fade = (c.fade + dt * 2.0).min(1.0);
        c.timer -= dt;
        if c.timer <= 0.0 {
            c.timer = self.between(0.15, 0.45);
            let head = around.player + Vec3::new(0.0, 1.5, 0.0);
            let at_the_hive = (head - c.home).length() < BEE_ANGRY_REACH;
            c.target = if c.calling && at_the_hive {
                head + Vec3::new(self.between(-0.5, 0.5), self.between(-0.4, 0.4), self.between(-0.5, 0.5))
            } else {
                c.home + Vec3::new(self.between(-1.3, 1.3), self.between(-1.2, 0.6), self.between(-1.3, 1.3))
            };
        }
        let wanted = (c.target - c.position.as_vec3()).normalize_or_zero() * 2.6;
        c.velocity = c.velocity.lerp(wanted, (dt * 6.0).min(1.0));
        let next = c.position + (c.velocity * dt).as_dvec3();
        if solid(around.chunks, next.as_vec3()) {
            c.velocity = -c.velocity * 0.5;
            c.timer = 0.0;
        } else {
            c.position = next;
        }
        if c.velocity.length_squared() > 1e-4 {
            c.facing = c.velocity.z.atan2(c.velocity.x);
        }
        true
    }

    /// Every dark hollow under the ground in the box round the player, or a
    /// fair sample of them. See `BAT_SEARCH_EVERY`.
    fn search_for_hollows(&mut self, around: &Surroundings<'_>) {
        self.hollows.clear();
        let (px, py, pz) = (
            around.player.x.floor() as i32,
            around.player.y.floor() as i32,
            around.player.z.floor() as i32,
        );
        let mut seen = 0usize;
        for y in py - BAT_BELOW..=py + BAT_ABOVE {
            for z in pz - BAT_REACH..=pz + BAT_REACH {
                for x in px - BAT_REACH..=px + BAT_REACH {
                    if !hollow(around.chunks, around.light, x, y, z) {
                        continue;
                    }
                    seen += 1;
                    // **A reservoir, so every hollow in the box has the same
                    // chance of being kept** -- the first forty-eight found
                    // would be the bottom layer of the box every time, and
                    // every colony would roost at the floor of the search.
                    if self.hollows.len() < BAT_HOLLOWS_KEPT {
                        self.hollows.push((x, y, z));
                    } else {
                        let slot = (self.random() * seen as f32) as usize;
                        if slot < BAT_HOLLOWS_KEPT {
                            self.hollows[slot] = (x, y, z);
                        }
                    }
                }
            }
        }
    }

    /// Puts a colony down in a hollow near a player who is underground, or --
    /// at dusk -- lets a group out of a hollow that has a way out.
    fn rouse_bats(&mut self, around: &Surroundings<'_>, hour: f32) {
        if self.hollows.is_empty() || self.count(Kind::Bat) + BAT_COLONY.1 > MAX_BATS {
            return;
        }
        let slot = ((self.random() * self.hollows.len() as f32) as usize).min(self.hollows.len() - 1);
        let pick = self.hollows[slot];
        let roost = Vec3::new(pick.0 as f32 + 0.5, pick.1 as f32 + 0.5, pick.2 as f32 + 0.5);
        let few = BAT_COLONY.0 + ((self.random() * (BAT_COLONY.1 - BAT_COLONY.0 + 1) as f32) as usize).min(BAT_COLONY.1 - BAT_COLONY.0);

        if bat_dusk(hour) {
            if self.bat_stream_in > 0.0 {
                return;
            }
            self.bat_stream_in = self.between(BAT_STREAM_EVERY.0, BAT_STREAM_EVERY.1);
            let Some((mouth, out)) = way_out(around.chunks, around.light, pick) else {
                return;
            };
            for _ in 0..few {
                let at = roost + Vec3::new(self.between(-0.3, 0.3), self.between(-0.2, 0.2), self.between(-0.3, 0.3));
                let home = out + Vec3::new(self.between(-3.0, 3.0), self.between(-1.0, 2.0), self.between(-3.0, 3.0));
                let timer = self.between(BAT_HUNTS.0, BAT_HUNTS.1);
                let shade = (self.random() * 255.0) as u8;
                self.add(Critter {
                    kind: Kind::Bat,
                    position: at.as_dvec3(),
                    home,
                    via: mouth,
                    target: mouth,
                    state: State::Emerging,
                    timer,
                    shade,
                    fade: 0.0,
                    ..self.blank(at)
                });
            }
            return;
        }

        let head = around.player + Vec3::Y * 1.5;
        let in_the_dark = sky_light(around.light, head).is_some_and(|sky| sky <= BAT_PLAYER_IN_THE_DARK);
        if !in_the_dark {
            return;
        }
        // One colony to a hollow: not a second put down on top of the first.
        if self.live.iter().any(|c| c.kind == Kind::Bat && c.state != State::Emerging && (c.home - roost).length() < 8.0) {
            return;
        }
        let hang = ceiling_over(around.chunks, pick);
        for _ in 0..few {
            let jitter = Vec3::new(self.between(-0.35, 0.35), 0.0, self.between(-0.35, 0.35));
            let shade = (self.random() * 255.0) as u8;
            let timer = self.between(2.0, 5.0);
            let spot = hang.filter(|_| bat_roosting_hour(hour)).and_then(|hang| self.free_hang(hang, u32::MAX));
            let (position, state) = match spot {
                Some(spot) => (spot, State::Resting),
                None => (roost + jitter, State::Flying),
            };
            self.add(Critter {
                kind: Kind::Bat,
                position: position.as_dvec3(),
                home: roost,
                target: roost,
                state,
                timer,
                shade,
                fade: 0.0,
                ..self.blank(position)
            });
        }
    }

    /// **A place on the roof at `hang` that no bat but `me` hangs within
    /// `BAT_HANG_APART` of**: the nearest free one of a grid across the
    /// cell's ceiling, `None` when every one is taken.
    ///
    /// A spot a random step from the middle was two bats in one place often
    /// enough to be seen -- a colony of six on a roof two thirds of a block
    /// across -- and a bat coming home after dark went to the same roof as
    /// every other.
    fn free_hang(&mut self, hang: Vec3, me: u32) -> Option<Vec3> {
        const STEPS: i32 = 2;
        let spots: Vec<Vec3> = (-STEPS..=STEPS)
            .flat_map(|i| (-STEPS..=STEPS).map(move |j| hang + Vec3::new(i as f32, 0.0, j as f32) * BAT_HANG_APART * 1.1))
            .collect();
        // Nearest the middle first, ties broken at random so a colony is not
        // always the same shape.
        let nudge: Vec<f32> = (0..spots.len()).map(|_| self.random() * 0.05).collect();
        let mut order: Vec<usize> = (0..spots.len()).collect();
        order.sort_by(|&a, &b| ((spots[a] - hang).length() + nudge[a]).total_cmp(&((spots[b] - hang).length() + nudge[b])));
        let taken: Vec<Vec3> = self
            .live
            .iter()
            .filter(|o| o.kind == Kind::Bat && o.id != me && o.state == State::Resting)
            .map(|o| o.position.as_vec3())
            .collect();
        order.into_iter().map(|k| spots[k]).find(|spot| taken.iter().all(|t| (*t - *spot).length() >= BAT_HANG_APART))
    }

    /// A bat: hanging in its hollow by day, flitting about it by night, up
    /// and away from anybody who comes near, and out of the cave at dusk.
    fn bat(&mut self, c: &mut Critter, around: &Surroundings<'_>, hour: f32, dt: f32) -> bool {
        if c.leaving {
            c.velocity = c.velocity.lerp(c.velocity.normalize_or(Vec3::X) * BAT_SPEED, (dt * 2.0).min(1.0));
            let next = c.position + (c.velocity * dt).as_dvec3();
            if !solid(around.chunks, next.as_vec3()) {
                c.position = next;
            }
            c.fade -= dt * 0.6;
            return c.fade > 0.0;
        }
        c.fade = (c.fade + dt * 1.5).min(1.0);
        let wary = if around.lantern { BAT_WARY_OF_A_TORCH } else { BAT_WARY };
        let head = around.player + Vec3::Y * 1.5;
        let from_player = (c.position.as_vec3() - head).length();
        let home = (c.home.x.floor() as i32, c.home.y.floor() as i32, c.home.z.floor() as i32);

        match c.state {
            State::Emerging => {
                c.timer -= dt;
                if c.timer <= 0.0 {
                    c.leaving = true;
                    return true;
                }
                if !c.calling {
                    // Along the gallery to the mouth, then out to the open.
                    if c.target == c.via && (c.position.as_vec3() - c.via).length() < 1.2 {
                        c.target = c.home;
                    } else if c.target == c.home && (c.position.as_vec3() - c.home).length() < 2.0 {
                        c.calling = true;
                    }
                } else {
                    // Out: hunting in loops over the ground by the cave.
                    c.retarget -= dt;
                    if c.retarget <= 0.0 {
                        c.retarget = self.between(0.4, 1.0);
                        c.target =
                            c.home + Vec3::new(self.between(-8.0, 8.0), self.between(-1.5, 3.0), self.between(-8.0, 8.0));
                    }
                }
            }
            State::Resting => {
                c.velocity = Vec3::ZERO;
                let lit = !hollow(around.chunks, around.light, home.0, home.1, home.2);
                if from_player < wary || lit || !bat_roosting_hour(hour) {
                    c.state = State::Flying;
                    c.timer = self.between(3.0, 6.0);
                    c.retarget = 0.0;
                }
                if lit {
                    c.leaving = true;
                }
                return true;
            }
            _ => {
                // **A torch where the colony roosts sends it away for good**:
                // the hollow is not dark any more, and nothing comes back.
                if !hollow(around.chunks, around.light, home.0, home.1, home.2) {
                    c.leaving = true;
                    return true;
                }
                if from_player < wary && c.state != State::Fleeing {
                    let away = (c.position.as_vec3() - head).normalize_or(Vec3::X);
                    let refuge = c.position.as_vec3() + away * 6.0;
                    c.state = State::Fleeing;
                    c.timer = 2.5;
                    c.target = if hollow_at(around, refuge) { refuge } else { c.home };
                }
                c.timer -= dt;
                c.retarget -= dt;
                if c.state == State::Fleeing {
                    if c.timer <= 0.0 {
                        c.state = State::Flying;
                        c.timer = self.between(3.0, 6.0);
                    }
                } else if c.timer <= 0.0 && bat_roosting_hour(hour) && from_player >= wary {
                    if let Some(hang) = ceiling_over(around.chunks, home) {
                        if (c.position.as_vec3() - hang).length() < 1.5 {
                            // A place of its own on the roof, or another
                            // turn about the hollow until one is free.
                            if let Some(spot) = self.free_hang(hang, c.id) {
                                c.state = State::Resting;
                                c.position = spot.as_dvec3();
                                return true;
                            }
                            c.timer = self.between(1.0, 3.0);
                        }
                        c.target = hang;
                    }
                } else if c.retarget <= 0.0 {
                    c.retarget = self.between(0.3, 0.9);
                    // **A few tries before home, and home is not one point.**
                    // A gallery two wide refuses most of a box ten wide round
                    // its colony, and the first refusal used to send every
                    // bat to `c.home` itself -- see `BAT_ROOM`.
                    let mut wander = None;
                    for _ in 0..4 {
                        let at = c.home + Vec3::new(self.between(-5.0, 5.0), self.between(-2.0, 2.0), self.between(-5.0, 5.0));
                        if hollow_at(around, at) {
                            wander = Some(at);
                            break;
                        }
                    }
                    let near_home = c.home + Vec3::new(self.between(-0.8, 0.8), self.between(-0.4, 0.4), self.between(-0.8, 0.8));
                    c.target = wander.unwrap_or(if hollow_at(around, near_home) { near_home } else { c.home });
                }
            }
        }

        let speed = if c.state == State::Fleeing { BAT_FLEEING } else { BAT_SPEED };
        let wanted = (c.target - c.position.as_vec3()).normalize_or_zero() * speed;
        // **A jink, not a glide.** A bat changes its line several times a
        // second after insects; one that flew straight at its target would
        // be a swallow in the wrong place.
        let jink = Vec3::new(self.between(-1.0, 1.0), self.between(-1.0, 1.0), self.between(-1.0, 1.0));
        c.velocity += jink * 14.0 * dt;
        c.velocity = c.velocity.lerp(wanted, (dt * 4.0).min(1.0));
        // Clear of the others, after the pull home so the pull cannot undo
        // it (`BAT_ROOM`). Harder the closer: a bat an inch off is turned
        // away at once, one at the edge of the room barely at all.
        let me = c.position.as_vec3();
        let mut clear = Vec3::ZERO;
        for other in self.live.iter().filter(|o| o.kind == Kind::Bat && o.id != c.id && o.state != State::Resting && !o.leaving) {
            let off = me - other.position.as_vec3();
            let apart = off.length();
            if apart < BAT_ROOM {
                // Exactly on top of each other: apart along whichever way
                // the ids say, so the pair never agree on the same escape.
                let away = if apart > 1e-4 {
                    off / apart
                } else {
                    Vec3::new((c.id as f32).cos(), 0.3, (c.id as f32).sin()).normalize()
                };
                clear += away * (1.0 - apart / BAT_ROOM);
            }
        }
        c.velocity += clear * BAT_SHY * BAT_SPEED * dt;
        let next = c.position + (c.velocity * dt).as_dvec3();
        // A bat that is not on its way out keeps to the dark it lives in, so
        // it never wanders out of a cave by day on a jink.
        let too_light = c.state != State::Emerging
            && sky_light(around.light, next.as_vec3()).is_some_and(|sky| sky > BAT_DARK_SKY + 2);
        if solid(around.chunks, next.as_vec3()) || too_light {
            c.velocity = -c.velocity * 0.5;
            c.retarget = 0.0;
            if too_light {
                c.target = c.home;
            }
        } else {
            c.position = next;
        }
        if c.velocity.length_squared() > 1e-4 {
            c.facing = c.velocity.z.atan2(c.velocity.x);
        }
        true
    }

    /// Everything alive, into the particle buffer.
    ///
    /// Measured from the render origin, as `Particles::build_into` is --
    /// `view_proj` is built about it, and a critter written in world
    /// coordinates is drawn the player's own altitude up in the sky.
    ///
    /// `light` is the world's light map, and everything but a firefly is lit
    /// from it -- see the note over `lit`.
    #[allow(clippy::too_many_arguments)]
    pub fn build_into(
        &self,
        origin: Vec3,
        right: Vec3,
        up: Vec3,
        layers: &FaceLayers,
        light: &LightMap,
        vertices: &mut Vec<ParticleVertex>,
        indices: &mut Vec<u32>,
    ) {
        // The snowflake: a round blob with a soft edge, which is what a
        // wing is at this size -- and no new layer, for the reason blood
        // and smoke wear it (see `particles::Look::Blood`).
        //
        // **Every body and every wing a whole number of texels** (`T`), as
        // everything else in the world is (`logic::voxel_grid`): a bee was a
        // box half a texel across and its wings three fifths of one, a bat's
        // wing a trapezoid of fractions -- specks finer than the pixels of
        // the leaf they flew past. A bee is one texel now, a bat's body two
        // long, its wing two along and three out; smaller than a texel there
        // is nothing to draw.
        let blob = layers.extra(EXTRA_SNOW);
        let whole = (0.0, 0.0, 1.0, 1.0);
        // The solid middle of the flake: a flat colour, all of it tint.
        let flat = (7.5 / 16.0, 7.5 / 16.0, 8.5 / 16.0, 8.5 / 16.0);
        for fly in &self.shown {
            let glow = fly.blink * fly.presence;
            if glow < 0.02 {
                continue;
            }
            let at = (fly.position - origin.as_dvec3()).as_vec3();
            // Lit by itself, like an ember: it is the light. The body a
            // texel across; the halo round it is light, not a thing, and is
            // as big as a glow is.
            let own = pack_light(15, 15, 3, 0);
            for (size, alpha) in [(0.5 * T, glow), (0.11, glow * 0.35)] {
                let (a, b) = (right * size, up * size);
                quad(vertices, indices, [at - a + b, at + a + b, at + a - b, at - a - b], whole, blob, own, [0.82, 1.0, 0.38, alpha]);
            }
        }
        for c in &self.live {
            let at = (c.position - origin.as_dvec3()).as_vec3();
            // **Lit by the cell it sits in, as a thrown chip or a drop of
            // blood is** (`Particles::build_into`, `entities::sampled_light`).
            // Every critter used to carry `pack_light(15, 0, ..)` -- full sky,
            // written as a constant because butterflies were only ever out at
            // noon -- and the frogs inherited it: "лягушки игнорируют
            // освещение", a pond's edge at midnight with bright green frogs
            // on it, glowing under a bush and in the mouth of a cave. The
            // shader already darkens the sky nibble with the hour, so the
            // cell's own sky and block light is the whole of the fix; a
            // firefly is the exception, below, because it is the light.
            let lit = {
                let (sky, block) = crate::logic::entities::sampled_light(c.position, light);
                pack_light(sky, block, 3, 0)
            };
            match c.kind {
                Kind::Butterfly => {
                    let forward = Vec3::new(c.facing.cos(), 0.0, c.facing.sin());
                    let side = Vec3::new(-forward.z, 0.0, forward.x);
                    let open = if c.state == State::Resting {
                        0.25 + 0.9 * (0.5 + 0.5 * (c.phase * std::f32::consts::TAU * 0.7).sin())
                    } else {
                        0.5 + 0.9 * (c.phase * std::f32::consts::TAU * 9.0 + c.id as f32).sin()
                    };
                    let [r, g, b] = BUTTERFLY_COLOURS[c.shade as usize % BUTTERFLY_COLOURS.len()];
                    let tint = [r, g, b, c.fade.clamp(0.0, 1.0)];
                    for sign in [1.0f32, -1.0] {
                        let out = side * (sign * open.cos()) + up * open.sin();
                        // Two texels along the body and two out: a wing.
                        let front = at + forward * T;
                        let back = at - forward * T;
                        quad(
                            vertices,
                            indices,
                            [front, front + out * 2.0 * T, back + out * 2.0 * T, back],
                            whole,
                            blob,
                            lit,
                            tint,
                        );
                    }
                }
                // A glade's, drawn below; never in the pool.
                Kind::Firefly => {}
                Kind::Bee => {
                    let forward = Vec3::new(c.facing.cos(), 0.0, c.facing.sin());
                    let side = Vec3::new(-forward.z, 0.0, forward.x);
                    let fade = c.fade.clamp(0.0, 1.0);
                    // A dark gold body, a shade apart from bee to bee.
                    let tone = 0.9 + 0.2 * (c.shade as f32 / 255.0);
                    let body = [BEE_BODY[0] * tone, BEE_BODY[1] * tone, BEE_BODY[2] * tone];
                    push_box(vertices, indices, at, [0.5 * T; 3], forward, side, body, flat, blob, lit);
                    // Wings a blur: a pale texel each side, beating too fast
                    // to be anything but a flicker in its alpha.
                    let beat = 0.25 + 0.2 * (c.phase * 90.0 + c.id as f32).sin();
                    for sign in [1.0f32, -1.0] {
                        let out = side * sign * T;
                        let half = forward * (0.5 * T);
                        quad(
                            vertices,
                            indices,
                            [at + half, at + half + out, at - half + out, at - half],
                            whole,
                            blob,
                            lit,
                            [0.92, 0.94, 0.96, beat * fade],
                        );
                    }
                }
                Kind::Bat => {
                    let forward = Vec3::new(c.facing.cos(), 0.0, c.facing.sin());
                    let side = Vec3::new(-forward.z, 0.0, forward.x);
                    let fade = c.fade.clamp(0.0, 1.0);
                    let tone = 0.85 + 0.3 * (c.shade as f32 / 255.0);
                    let body = [BAT_BODY[0] * tone, BAT_BODY[1] * tone, BAT_BODY[2] * tone];
                    if c.state == State::Resting {
                        // Hanging from the roof, wings wrapped: a dark drop.
                        push_box(vertices, indices, at, [0.5 * T, T, 0.5 * T], forward, side, body, flat, blob, lit);
                        continue;
                    }
                    push_box(vertices, indices, at, [0.5 * T, 0.5 * T, T], forward, side, body, flat, blob, lit);
                    // Wings wider than the body is long, beating fast and
                    // deep -- the flicker of a bat against a dusk sky.
                    let open = 0.95 * (c.phase * std::f32::consts::TAU * 7.0 + c.id as f32).sin();
                    let [r, g, b] = BAT_WING;
                    for sign in [1.0f32, -1.0] {
                        let out = side * (sign * open.cos()) + up * open.sin();
                        quad(
                            vertices,
                            indices,
                            [at + forward * T, at + forward * T + out * 3.0 * T, at - forward * T + out * 3.0 * T, at - forward * T],
                            flat,
                            blob,
                            lit,
                            [r * tone, g * tone, b * tone, fade],
                        );
                    }
                }
            }
        }
    }
}

/// A texel: a sixteenth of a block.
const T: f32 = 1.0 / 16.0;

/// A cabbage white, a brimstone, a blue and a small copper.
const BUTTERFLY_COLOURS: [[f32; 3]; 4] = [
    [0.96, 0.95, 0.86],
    [0.98, 0.84, 0.30],
    [0.52, 0.66, 0.98],
    [0.86, 0.42, 0.18],
];

/// A honeybee, at the size it is drawn: the gold and the black stripes are
/// one dark amber at a pixel.
const BEE_BODY: [f32; 3] = [0.52, 0.38, 0.08];

/// A bat's fur, and the thinner, browner skin of its wings.
const BAT_BODY: [f32; 3] = [0.17, 0.14, 0.13];
const BAT_WING: [f32; 3] = [0.24, 0.19, 0.17];

/// Degrees over freezing, here and now: the climate, and the season scaled
/// to the latitude's share of it -- the same scaling the snow line takes
/// (`season::falls_as_snow_with_swing`), so a firefly is never out on a
/// night the snow says is winter.
fn warmth(climate_temperature: f32, world_time: f32, swing: f32) -> f32 {
    (climate_temperature - primitive_shared::worldgen::CLIMATE_FREEZING) * primitive_shared::season::CLIMATE_SPAN_C
        + primitive_shared::season::ambient_offset_c(world_time) * swing
}

/// How much colder than the day's warmth the air is at this hour, at most.
///
/// The server's night is `climate::NIGHT_DROP_C` (seventeen) damped by
/// humidity to between seven and seventeen; the client is not told the
/// humidity of a column, so it takes twelve, the middle. A number of its own
/// rather than a shared one because the server's also carries shelter and a
/// pre-dawn chill that a firefly over a ditch has no use for -- this only has
/// to put the silence on the right side of a cold night.
const NIGHT_COOLING_C: f32 = 12.0;

/// `warmth`, with the night taken off it: what anything cold-blooded out in
/// the open feels now -- a firefly here, and a frog or a cricket in the
/// soundscape (`air_here`).
fn warmth_now(climate_temperature: f32, world_time: f32, swing: f32) -> f32 {
    let hour = world_time.rem_euclid(1.0);
    // 1 at noon, 0 at midnight -- the server's own curve.
    let sun = 0.5 - 0.5 * (std::f32::consts::TAU * hour).cos();
    warmth(climate_temperature, world_time, swing) - NIGHT_COOLING_C * (1.0 - sun)
}

/// From an hour after dawn to dusk: when a bee forages.
fn bee_hour(hour: f32) -> bool {
    (0.25..0.78).contains(&hour)
}

/// Mid-morning to mid-afternoon: the warm of the day.
fn butterfly_hour(hour: f32) -> bool {
    (0.3..0.7).contains(&hour)
}

/// From dusk until well into the night. The server's night is from 0.75.
fn firefly_hour(hour: f32) -> bool {
    !(0.2..0.74).contains(&hour)
}

/// When a colony pours out of its cave: from sunset into the first of the
/// dark. The server's night is from 0.75.
fn bat_dusk(hour: f32) -> bool {
    (0.72..0.84).contains(&hour)
}

/// When a bat hangs in its roost: the day.
fn bat_roosting_hour(hour: f32) -> bool {
    (0.25..0.72).contains(&hour)
}

/// The sky light at a point, or `None` where the light map has not reached
/// the chunk -- which is not dark, whatever a zero would say.
fn sky_light(light: &LightMap, at: Vec3) -> Option<u8> {
    light
        .is_lit(primitive_shared::types::ChunkPos::from_world(at.x, at.z))
        .then(|| light.sky(at.x.floor() as i32, at.y.floor() as i32, at.z.floor() as i32))
}

/// Is this cell a dark hollow under the ground: air, no daylight to speak
/// of, no lamp, and `BAT_ROOF` courses of solid ground over it?
///
/// **Asked of the light map, not of the generator**, because the generator
/// does not know what a player has dug: a mine a player has cut is a cave,
/// and the colony finds it; a torch put up in it is light, and the colony
/// leaves.
fn hollow(chunks: &ChunkManager, light: &LightMap, x: i32, y: i32, z: i32) -> bool {
    if !chunks.block_at(x, y, z).is_some_and(types::is_air) {
        return false;
    }
    if !light.is_lit(primitive_shared::types::ChunkPos::from_world(x as f32, z as f32)) {
        return false;
    }
    if light.sky(x, y, z) > BAT_DARK_SKY || light.block(x, y, z) > BAT_DARK_BLOCK {
        return false;
    }
    (1..=BAT_ROOF_LOOK).filter(|dy| chunks.block_at(x, y + dy, z).is_some_and(types::is_collidable)).count() >= BAT_ROOF
}

fn hollow_at(around: &Surroundings<'_>, at: Vec3) -> bool {
    hollow(around.chunks, around.light, at.x.floor() as i32, at.y.floor() as i32, at.z.floor() as i32)
}

/// Where a bat hangs over a hollow: just under the first solid cell above it.
fn ceiling_over(chunks: &ChunkManager, (x, y, z): (i32, i32, i32)) -> Option<Vec3> {
    (1..=BAT_ROOF_LOOK)
        .find(|dy| chunks.block_at(x, y + dy, z).is_some_and(types::is_collidable))
        .map(|dy| Vec3::new(x as f32 + 0.5, (y + dy) as f32 - 0.12, z as f32 + 0.5))
}

/// The way out of a hollow, if it has one in a straight line: the mouth --
/// the first cell along a gallery that the sky reaches (`BAT_MOUTH_SKY`) --
/// and a point in the open air past it.
///
/// **Straight lines along the four ways, and not a search through the
/// cave.** A walk that followed every bend would find the way out of any cave
/// with one, at the price of a flood fill each dusk; this finds the mouths of
/// galleries that run into a hillside, which is most of the mouths a player
/// on the surface can see bats come out of. A cave whose only way out is a
/// shaft or a bend lets nothing out at dusk -- which nobody can tell from a
/// cave with no colony in it.
fn way_out(chunks: &ChunkManager, light: &LightMap, (x, y, z): (i32, i32, i32)) -> Option<(Vec3, Vec3)> {
    let centre = |x: i32, y: i32, z: i32| Vec3::new(x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5);
    let air = |x: i32, y: i32, z: i32| chunks.block_at(x, y, z).is_some_and(types::is_air);
    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        for k in 1..=BAT_WAY_OUT {
            let (mx, mz) = (x + dx * k, z + dz * k);
            if !air(mx, y, mz) {
                break;
            }
            if light.sky(mx, y, mz) < BAT_MOUTH_SKY {
                continue;
            }
            let mouth = centre(mx, y, mz);
            let mut out = mouth + Vec3::new(dx as f32, 0.0, dz as f32) * 3.0;
            for j in 1..=6 {
                let (ox, oz) = (mx + dx * j, mz + dz * j);
                if !air(ox, y, oz) {
                    break;
                }
                if light.sky(ox, y, oz) >= 15 {
                    out = centre(ox, y, oz);
                    break;
                }
            }
            return Some((mouth, out + Vec3::Y * 3.0));
        }
    }
    None
}

/// How near a firefly lets the player's chest come, in blocks, before it is
/// parted round it (`light_glades`).
const FIREFLY_ROOM: f32 = 1.4;

/// The square a point is in (`GLADE_SIDE`).
fn glade_square(at: glam::DVec3) -> (i32, i32) {
    ((at.x / f64::from(GLADE_SIDE)).floor() as i32, (at.z / f64::from(GLADE_SIDE)).floor() as i32)
}

/// How far across the ground from `from` the middle of a square is.
fn glade_square_distance((sx, sz): (i32, i32), from: glam::DVec3) -> f64 {
    let half = f64::from(GLADE_SIDE) * 0.5;
    let middle = glam::DVec2::new(f64::from(sx * GLADE_SIDE) + half, f64::from(sz * GLADE_SIDE) + half);
    (middle - glam::DVec2::new(from.x, from.z)).length()
}

fn smoothstep(low: f32, high: f32, x: f32) -> f32 {
    if high <= low {
        return if x < low { 0.0 } else { 1.0 };
    }
    let t = ((x - low) / (high - low)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// **A number that is a function of where, and of nothing else**: the same
/// square gives the same number in every session and on every machine, which
/// is what makes a glade the same glade every evening. (The pool's own
/// `random` is a scatter nobody replays, and is the wrong tool for it.)
fn place_hash(a: i32, b: i32, k: u32) -> u32 {
    let mix = |mut h: u32| {
        h ^= h >> 16;
        h = h.wrapping_mul(0x7FEB_352D);
        h ^= h >> 15;
        h = h.wrapping_mul(0x846C_A68B);
        h ^ (h >> 16)
    };
    mix(mix(mix(a as u32 ^ 0x9E37_79B9).wrapping_add(b as u32)) ^ k.wrapping_mul(0x85EB_CA6B))
}

/// A hash as a share, 0..1.
fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / (1 << 24) as f32
}

/// **Whether a square is a glade, and where in it**, read off the ground as
/// it is: `None` while any of it is in a chunk not loaded, `Some(None)` for a
/// square with no firefly in it.
///
/// **Fireflies want warm, wet and still**: the swamp, the wood, the river
/// bank, or reeds wherever they stand -- **but not in dry country, whatever
/// water is in it.** "откуда светлячки в саванне?" The water and the reeds
/// used to count anywhere, and a savanna has both: a river crosses it and a
/// waterhole sits in it, and its bank is asked as savanna (a bank belongs to
/// the country it runs through, `WorldGen::biome_from`) -- so every warm
/// night in the dry belt lit a ditch up like a marsh. A firefly is a creature
/// of damp ground and leaf litter that stays wet all summer; a hole the herds
/// drink from in a sea of straw grass is not that, and a sea shore is salt.
/// So the dry belt (`Zone::DryBelt`: desert and savanna) and the coast get
/// none, a pond in a meadow still does, and the wet woods do without water.
/// Rejected: dropping water from the rule altogether, which empties the
/// meadow pond and the river through a plain -- the one place a player
/// walking home at dusk actually sees them.
///
/// **Every column of the square, not one at random**: a pond's bank is a
/// ring one column wide, and a square that sampled a few of its columns
/// missed it as often as not. A wood's glade is a clearing -- a column
/// under a canopy reads nothing (`look_between`) -- or its edge.
fn survey(chunks: &ChunkManager, country: &dyn Fn(i32, i32, i32) -> (Biome, f32, f32), (sx, sz): (i32, i32), feet_y: i32) -> Option<Option<Glade>> {
    let (x0, z0) = (sx * GLADE_SIDE, sz * GLADE_SIDE);
    let (mut damp, mut ground) = (Vec::new(), Vec::new());
    for z in z0..z0 + GLADE_SIDE {
        for x in x0..x0 + GLADE_SIDE {
            chunks.column(x, z)?;
            // Solid at the top of the band is the inside of a hill, not its
            // turf: nothing is known of where its top is.
            let Some(spot) = look_between(chunks, x, z, feet_y + GLADE_BAND, feet_y - GLADE_BAND).filter(|spot| spot.ground_y < feet_y + GLADE_BAND) else {
                continue;
            };
            let at = (x, spot.ground_y, z);
            if spot.water.is_some() || spot.plant.is_some_and(|p| types::block_kind(p) == BLOCK_REEDS) {
                damp.push(at);
            }
            ground.push(at);
        }
    }
    // The country once a square, at its middle: a square is smaller than any
    // country, and a closure call a column was sixty-four calls into the
    // generator for one answer.
    let middle = ground.get(ground.len() / 2).copied().unwrap_or((x0 + GLADE_SIDE / 2, feet_y, z0 + GLADE_SIDE / 2));
    let (biome, temperature, swing) = country(middle.0, middle.1, middle.2);
    let wet_woods = matches!(biome, Biome::Swamp | Biome::Bog | Biome::Forest | Biome::BirchForest | Biome::River);
    let dry_or_salt = matches!(biome, Biome::Desert | Biome::Savanna | Biome::Beach | Biome::Ocean);
    let roll = unit(place_hash(sx, sz, 1));
    let (from, chance) = if !damp.is_empty() && !dry_or_salt {
        (&damp, GLADE_BANK_CHANCE)
    } else if wet_woods && !ground.is_empty() {
        (&ground, GLADE_WOODS_CHANCE)
    } else {
        return Some(None);
    };
    if roll >= chance {
        return Some(None);
    }
    let (x, y, z) = from[place_hash(sx, sz, 2) as usize % from.len()];
    let seed = place_hash(sx, sz, 3);
    let flies = GLADE_FLIES.0 + seed % (GLADE_FLIES.1 - GLADE_FLIES.0 + 1);
    Some(Some(Glade { at: glam::DVec3::new(f64::from(x) + 0.5, f64::from(y) + 1.0, f64::from(z) + 0.5), climate: (temperature, swing), flies, seed, seen_at: 0.0 }))
}

/// **A glade's fireflies at a moment**: where each hangs over its glade,
/// drifting on slow sines of the clock; how far into its own evening it is
/// (each comes out at its own minute after dusk and goes in at its own
/// before dawn); and where in its blink. A function of the glade, the clock
/// and the hour only -- nothing about who is looking. Presence here is the
/// evening's share; the distance and the weather are `light_glades`'s.
fn glade_flies(glade: &Glade, clock: f64, hour: f32) -> impl Iterator<Item = Firefly> + '_ {
    // Into the firefly night (`firefly_hour`): 0 at its start, 0.46 at its end.
    let night = (hour - 0.74).rem_euclid(1.0);
    (0..glade.flies).map(move |i| {
        let h = |k: u32| unit(place_hash(glade.seed as i32, i as i32, k));
        let home = glade.at + glam::DVec3::new(f64::from(h(1) * 3.0 - 1.5), f64::from(0.4 + h(2) * 1.8), f64::from(h(3) * 3.0 - 1.5));
        // Slow and incommensurate, so the drift never visibly repeats: a
        // fifth to a half of a radian a second, under a block either way.
        let w = |k: u32| f64::from(0.2 + 0.3 * h(k));
        let p = |k: u32| f64::from(h(k)) * std::f64::consts::TAU;
        let drift = glam::DVec3::new(
            0.7 * (w(4) * clock + p(5)).sin() + 0.2 * (2.3 * w(4) * clock + p(6)).sin(),
            0.3 * (w(7) * clock + p(8)).sin(),
            0.7 * (w(9) * clock + p(10)).cos() + 0.2 * (1.9 * w(9) * clock + p(11)).cos(),
        );
        let out_at = h(12) * 0.04;
        let in_at = 0.42 + h(13) * 0.04;
        let evening = smoothstep(out_at, out_at + 0.01, night) * (1.0 - smoothstep(in_at - 0.01, in_at, night));
        // The blink as it always was: a short pulse in a period of its own.
        let period = 2.2 + h(14) * 2.0;
        let into = ((clock / f64::from(period) + f64::from(h(15))).fract()) as f32;
        let blink = if into < 0.18 { (into / 0.18 * std::f32::consts::PI).sin() } else { 0.0 };
        Firefly { id: (glade.seed, i), position: home + drift, presence: evening, blink }
    })
}

/// The nearest of some points, and how far.
fn nearest(at: Vec3, points: &[Vec3]) -> (f32, Vec3) {
    points
        .iter()
        .map(|&p| ((p - at).length(), p))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .unwrap_or((f32::INFINITY, at))
}

fn solid(chunks: &ChunkManager, at: Vec3) -> bool {
    chunks
        .block_at(at.x.floor() as i32, at.y.floor() as i32, at.z.floor() as i32)
        .is_some_and(types::is_collidable)
}

/// What one column near the player holds.
struct Spot {
    /// The cell of the ground block itself.
    ground_y: i32,
    /// What grows in the cell over it, if anything does.
    plant: Option<BlockId>,
    /// A column beside it whose cell at the ground's level is water: the
    /// bank of something.
    water: Option<(i32, i32)>,
}

/// Reads one column from a few blocks over the player's feet downward.
///
/// `None` for water, leaves, unloaded ground and nothing at all: none of
/// the three lives on top of a lake or a canopy.
fn look_at(chunks: &ChunkManager, x: i32, z: i32, from_y: i32) -> Option<Spot> {
    look_between(chunks, x, z, from_y + PROBE_UP, from_y - PROBE_DOWN)
}

/// `look_at` between two heights, from `high` down to `low`.
fn look_between(chunks: &ChunkManager, x: i32, z: i32, high: i32, low: i32) -> Option<Spot> {
    let mut plant = None;
    for y in (low..=high).rev() {
        let block = chunks.block_at(x, y, z)?;
        if types::is_air(block) {
            continue;
        }
        if types::is_liquid(block) || types::is_leafy(block) {
            return None;
        }
        // **What is walked through is a plant; what is stood on is the
        // ground.** Asked of the collider rather than of `is_foliage`, which
        // is a grazing animal's word -- it says what a deer puts its head
        // down for, turf included -- and taking the turf for a plant read
        // every bank a cell too low, where there is no water beside it.
        if !types::is_collidable(block) {
            if plant.is_none() {
                plant = Some(block);
            }
            continue;
        }
        let water = [(1, 0), (-1, 0), (0, 1), (0, -1)]
            .into_iter()
            .map(|(dx, dz)| (x + dx, z + dz))
            .find(|&(wx, wz)| chunks.block_at(wx, y, wz).is_some_and(types::is_liquid));
        return Some(Spot { ground_y: y, plant, water });
    }
    None
}

/// One quad, both windings, as `Particles::build_into` writes them. The
/// breeze draws with it too (`engine::breeze`).
pub(crate) fn quad(
    vertices: &mut Vec<ParticleVertex>,
    indices: &mut Vec<u32>,
    corners: [Vec3; 4],
    (u0, v0, u1, v1): (f32, f32, f32, f32),
    layer: u32,
    light: u32,
    tint: [f32; 4],
) {
    let base = vertices.len() as u32;
    for (corner, uv) in corners.iter().zip([[u0, v0], [u1, v0], [u1, v1], [u0, v1]]) {
        vertices.push(ParticleVertex {
            position: [corner.x, corner.y, corner.z],
            uv,
            packed: (layer << 16) | light,
            tint,
        });
    }
    indices.extend_from_slice(&[
        base,
        base + 1,
        base + 2,
        base,
        base + 2,
        base + 3,
        base,
        base + 2,
        base + 1,
        base,
        base + 3,
        base + 2,
    ]);
}

/// A small box, turned to face `forward`, its faces shaded by hand.
///
/// **Shaded in the tint rather than by the light word**: the particle
/// shader lights a quad as a speck with no face to it, so a box whose six
/// sides came out the same colour would be a green silhouette. Top full,
/// sides three quarters, underneath a half -- the terrain's own rule of
/// thumb for which way a face points.
#[allow(clippy::too_many_arguments)]
fn push_box(
    vertices: &mut Vec<ParticleVertex>,
    indices: &mut Vec<u32>,
    centre: Vec3,
    half: [f32; 3],
    forward: Vec3,
    side: Vec3,
    colour: [f32; 3],
    uv: (f32, f32, f32, f32),
    layer: u32,
    light: u32,
) {
    let (x, y, z) = (side * half[0], Vec3::Y * half[1], forward * half[2]);
    let corner = |sx: f32, sy: f32, sz: f32| centre + x * sx + y * sy + z * sz;
    let shade = |amount: f32| [colour[0] * amount, colour[1] * amount, colour[2] * amount, 1.0];
    let faces: [([Vec3; 4], f32); 6] = [
        ([corner(-1., 1., -1.), corner(1., 1., -1.), corner(1., 1., 1.), corner(-1., 1., 1.)], 1.0),
        ([corner(-1., -1., -1.), corner(1., -1., -1.), corner(1., -1., 1.), corner(-1., -1., 1.)], 0.5),
        ([corner(1., -1., -1.), corner(1., 1., -1.), corner(1., 1., 1.), corner(1., -1., 1.)], 0.78),
        ([corner(-1., -1., -1.), corner(-1., 1., -1.), corner(-1., 1., 1.), corner(-1., -1., 1.)], 0.78),
        ([corner(-1., -1., 1.), corner(1., -1., 1.), corner(1., 1., 1.), corner(-1., 1., 1.)], 0.7),
        ([corner(-1., -1., -1.), corner(1., -1., -1.), corner(1., 1., -1.), corner(-1., 1., -1.)], 0.7),
    ];
    for (corners, amount) in faces {
        quad(vertices, indices, corners, uv, layer, light, shade(amount));
    }
}

#[cfg(test)]
#[path = "critters_tests.rs"]
mod tests;
