//! The birds: flight, the nest, and the gull.
//!
//! Every other animal is wherever it wandered to; a bird has a place --
//! a nest it goes home to, a coast it patrols -- and a body that is in
//! the air as often as on the ground. The constants of flight (lift,
//! glide, the landing and the soar) are here beside the only code that
//! reads them, and so is the question every flying thing keeps asking:
//! what is under it, and is the air ahead clear.

use super::*;

/// How high above the ground a flying animal holds itself, in blocks.
///
/// **Ten: over the trees, where a flushed grouse goes.** It was three and a
/// half -- "over a fence, under the canopy, low enough to be speared, which is
/// the whole reason a player cares" -- and that reason was the fault: a bird
/// at three and a half blocks is a bird a player's fist reaches from the
/// ground (an eye at one and a half, an arm of three), and with the bird no
/// faster than a sprint the hunt was to run under it and punch ("летают
/// слишком низко, их можно поймать рукой"). A grouse put up goes steeply to
/// the height of the wood round it and then away; a duck higher still. Ten is
/// out of every reach this world has, a spear's included
/// (`combat::SPEAR_REACH`), and still near enough to be plainly a bird and not
/// a speck. What a hunter does about a bird now is what one does: comes on it
/// unseen, or takes it in the moment it opens its wings
/// (`WINGS_OPEN_SECONDS`), or waits by its nest for it to come down. A hop
/// between two perches never climbs this high -- the glide path holds a
/// short flight low (`GLIDE_SLOPE`).
pub(super) const FLIGHT_HEIGHT: f32 = 10.0;

/// How hard a flier is pulled toward that height, per block of error.
pub(super) const FLIGHT_CLIMB: f32 = 3.0;

/// The fastest it climbs or drops, in blocks a second. A bird that
/// snapped to its altitude would read as a lift rather than as a bird.
pub(super) const FLIGHT_SPEED: f32 = 7.0;

// ---- coming down, and going up ----
//
// **A landing is a descent, not a drop.** It used to be the spring above
// and nothing else: a gull flew in at nine blocks, `seabird` called it
// arrived the moment it was over the spot, and with no reason left to be up
// the spring pulled it straight down at `FLIGHT_SPEED` while its forward
// speed bled off in a third of a second. The client draws wings from
// *horizontal* speed (`animal_model::AIRBORNE_SPEED`), so what a player saw
// was a gull standing on nothing, wings folded, falling nine blocks onto the
// sand -- reported as "gulls just fall when they land". A grouse did the
// same from its three and a half.
//
// Three shapes were weighed:
//
// * **A landing state**, with its own physics. Rejected for the reason
//   `walk`'s altitude spring exists: a second flight mode is a second thing
//   to keep in step with the walking one, and every place that asks "is it
//   in the air" would have to learn it.
// * **Tell the client it is flying** and let it hold the wings open.
//   Rejected: it dresses the drop and keeps it. The bird still comes down
//   vertically nine blocks, which is what a falling thing does.
// * **Shape the spring**, which is what is here. The height a homing bird
//   holds falls with the distance left (`GLIDE_SLOPE`), so it is low by the
//   time it is over the spot; nothing comes down steeper than it is flying
//   across (`STEEPEST_GLIDE`); the last block is taken slowly
//   (`LANDING_SINK`); and arriving needs it low as well as near
//   (`ARRIVAL_HEIGHT`). Take-off is the same spring the other way round, at
//   `CALM_CLIMB`.

/// How much height a homing bird holds per block it still has to go: the
/// glide path, down to the spot. Six tenths is a gull coming in off nine
/// blocks over fifteen -- a line a player can follow to where it lands.
pub(super) const GLIDE_SLOPE: f32 = 0.6;

/// The steepest a bird comes down, as blocks of height per block it flies
/// across, above `FLARE_HEIGHT`. One: never steeper than it is flying, which
/// is the line between a glide and a fall. Where the glide path asks for
/// steeper -- a spot chosen close under it -- the bird overshoots and comes
/// round lower, which is also what a bird does.
pub(super) const STEEPEST_GLIDE: f32 = 1.0;

/// How far above what it is coming down on a bird starts to flare.
pub(super) const FLARE_HEIGHT: f32 = 1.0;

/// The fastest a bird sinks through the last `FLARE_HEIGHT`, in blocks a
/// second: touching down, not arriving. It is also the floor under
/// `STEEPEST_GLIDE`, so a bird that has slowed to nothing still comes down.
pub(super) const LANDING_SINK: f32 = 1.2;

/// How high over the spot a homing bird may be and still call itself
/// arrived. Near is not enough: a bird that is near and six blocks up has
/// not landed, it has flown over, and ending the flight there is the drop
/// this section replaced.
pub(super) const ARRIVAL_HEIGHT: f32 = 2.5;

/// **A bird coming in to land slows as it comes**, down to this share of its
/// cruise over the spot itself. At a cruise it crossed the arrival disc
/// (`HOME_REACH` round the spot) in well under a second, too fast to sink the
/// last blocks, turned wider than the disc and came round again -- measured on
/// `a_flying_gull_never_falls_through_or_tunnels_into_terrain`, a gull that
/// spent 5218 of 6000 ticks "coming down" and never landed or fished once.
pub(super) const APPROACH_SLOWEST: f32 = 0.3;

/// ...and a landing that still has not happened after this long is given up
/// for the sky. Whatever shape of shore makes a spot unreachable -- a ledge
/// under an overhang, a column the glide cannot meet -- a bird circling it
/// for ever is a bird that has stopped being a bird.
pub(super) const LANDING_GIVE_UP_SECONDS: f32 = 20.0;

// ---- a wing, not a rotor ----
//
// **"Birds fly like FPV drones, and sometimes they just fall."** Both were
// the same fact: the flight was a target altitude and a heading, each met as
// fast as the numbers allowed. The heading turned at a walking animal's rate
// (two hundred degrees a second, more for something small and running); the
// vertical speed was *set* from a spring every tick, so it went from a full
// climb to a full sink between two ticks; a take-off rose at seven blocks a
// second with no speed across; a bird that met a branch stopped dead in the
// air; and a bird whose fright ended over a meadow came down at whatever its
// speed allowed -- up to seven a second along a straight line into the
// ground -- or, where the column under it could not be read, under gravity.
//
// Two shapes were weighed. **A proper flight model** -- lift, drag, a pitch
// -- is a second physics, and every rule in this file that asks where a bird
// is going would have to learn to fly it. **Rate limits on the one there
// is**, which is what is here: the same altitude and the same heading, met
// through a banked turn (`AIR_TURN_ACCEL`, `AIR_ROLL`), a flap
// (`WING_ACCEL`), a climb that needs speed (`CLIMB_PER_SPEED`), a vertical
// speed that changes at `LIFT_ACCEL`, and an airspeed that does not fall
// under its stall (`min_airspeed`) until the flare. `a_bird_in_flight_never_jerks_pivots_or_falls`
// samples a flight and holds all of it.

/// The sideways pull a banked wing can make, in blocks a second squared: a
/// turn's rate is this over the airspeed, so a slow bird turns tight and a
/// fast one sweeps.
///
/// **Twenty-two, a little over two g**, which is what a pigeon or a grouse
/// pulls in a hard turn. It was nine, tuned when a grouse flew at five; at
/// the speed a bird really flies (`Species::flight_speed`) nine is a circle
/// forty blocks across, and a flushed bird that could not turn inside a
/// meadow was a bird flying off the edge of the world before it found its
/// way home.
pub(super) const AIR_TURN_ACCEL: f32 = 22.0;

/// The fastest a bird in the air turns at all, in radians a second, however
/// slow it is going: about a hundred and forty degrees.
pub(super) const AIR_TURN_MOST: f32 = 2.5;

/// How hard a bird turns toward the heading it wants, per radian off it,
/// before `AIR_TURN_ACCEL` caps it: the difference between rolling out onto
/// a line and swinging past it.
pub(super) const AIR_TURN_GAIN: f32 = 2.5;

/// How fast the rate of a turn itself can change, in radians a second
/// squared: banking into a turn and out of it. Without it a bird reversed a
/// turn between two ticks, which is exactly the flick that reads as a drone.
pub(super) const AIR_ROLL: f32 = 6.0;

/// How fast a flapping bird gains or loses airspeed, in blocks a second
/// squared: from a cruise to flat out in a little under half a second. It was
/// six, for a bird whose flat out was five.
pub(super) const WING_ACCEL: f32 = 10.0;

/// **The slowest a bird flies while it is above the flare**, as a share of
/// its flight (`Species::flight_speed`): its stall, near enough.
///
/// "Птицы тормозят в воздухе." It was two blocks a second for every bird --
/// under the line the client draws a flight at (`animal_model::AIRBORNE_SPEED`)
/// -- so a bird coming in, or one whose fright had passed, slowed to a walk
/// in mid-air and hung there with its wings held still. A wing holds a bird
/// up by going: a grouse cannot fly at a walk any more than it can stand on
/// air. Four tenths is a grouse at five and a half and a gull, which can
/// hang on a wind, at a little under five. Through the flare it is let go
/// (`FLARE_HEIGHT`), which is where a bird does stop -- feet first.
pub(super) const MIN_AIRSPEED_SHARE: f32 = 0.4;

/// The slowest `species` flies above the flare. See `MIN_AIRSPEED_SHARE`.
pub(super) fn min_airspeed(species: Species) -> f32 {
    species.flight_speed() * MIN_AIRSPEED_SHARE
}

/// The hardest a bird on its feet accelerates into a take-off, in blocks a
/// second squared.
///
/// **Thirty, three g: a grouse explodes off the ground.** It was ten, which
/// with a third of a second of wings opening first (`WINGS_OPEN_SECONDS`) let
/// a player sprinting in at it close two blocks before the bird had made one
/// -- and a bird flushed from five blocks off was in a fist's reach at the top
/// of its first second. Twenty still left it at a player's face for half a
/// second after its feet left the turf (`a_bird_in_the_air_cannot_be_run_down_and_struck`).
/// A real flush is the loudest, fastest thing in a wood: past a running man's
/// pace in a quarter of a second.
pub(super) const TAKE_OFF_ACCEL: f32 = 30.0;

/// **How long a bird stands with its wings opening before it goes**, in
/// seconds.
///
/// "Птицы складывают и раскрывают крылья не в момент посадки и взлёта": the
/// client drew the wings from the speed, so a flushed grouse was off the
/// ground and a block up before it was fast enough to have any, and a gull
/// coming in slowed under the line in the air and dropped the last of the way
/// shut. A bird opens its wings *and then* jumps; so it does here: an animal
/// that wants the air (`Mind::Flee`, `Homing`, `Soar`) and has its feet down
/// spends this long on them with its wings going out -- `Attitude::Flying`
/// from the first tick of it -- before the lift and the run begin. A third
/// of a second: long enough for the client to open them before the feet
/// leave the ground (`entities::WINGS_OPEN`), short enough that a grouse
/// flushed from under a player's feet still bursts.
///
/// What it costs is that third of a second, and it is a true one: a bird on
/// the ground is caught in the moment it spreads to go.
pub(super) const WINGS_OPEN_SECONDS: f32 = 0.3;

/// How fast a bird on the ground with its wings opening turns, in radians a
/// second: about round in the time the wings take (`WINGS_OPEN_SECONDS`).
pub(super) const WINDING_TURN: f32 = 11.0;

/// **A bird off the ground and going somewhere has its wings out**, in blocks
/// a second: sinking faster than this, or going across faster than that. See
/// `Animal::wings_open`. Over a duck's bob on its pond, which is the one
/// time a bird's feet leave what holds it up without it flying; under the
/// slowest a bird lets itself down (`LANDING_SINK`).
pub(super) const WINGS_UNDER_SINK: f32 = 0.6;
pub(super) const WINGS_UNDER_SPEED: f32 = 2.0;

/// How fast a bird's climb or sink can change, in blocks a second squared --
/// and a gull's plunge, which is a fold of the wings and far harder.
pub(super) const LIFT_ACCEL: f32 = 9.0;
pub(super) const DIVE_ACCEL: f32 = 40.0;

/// The climb a wing makes with no speed across, and what each block a second
/// of airspeed adds to it. A grouse bursting off the ground at two, rising at
/// six once it is going.
pub(super) const CLIMB_BASE: f32 = 2.0;
pub(super) const CLIMB_PER_SPEED: f32 = 0.8;

/// **A flush is a burst straight up**, and these are its climb with no speed
/// across and how hard it gets to it, in blocks a second and blocks a second
/// squared -- in place of `CLIMB_BASE` and `LIFT_ACCEL` while a frightened
/// bird is still low (`FLUSH_HEIGHT`).
///
/// A grouse put up from under somebody's feet goes up nearly vertically for
/// the first two metres, on wings that are a blur, and only then leans into
/// its flight. The calm climb's two blocks a second from a standstill, met at
/// `LIFT_ACCEL`, held it at the height of a player's face for most of a second
/// after it left the ground -- the second in which it was punched out of the
/// air. Measured off `probe_a_chased_bird` before: a bird put up a block and a
/// third from the eye was still inside a fist's reach eight tenths of a second
/// after its feet left the turf. The take-off itself, wings opening on the
/// ground (`WINGS_OPEN_SECONDS`), is still the moment a hand can have it.
pub(super) const FLUSH_CLIMB: f32 = 6.0;
pub(super) const FLUSH_ACCEL: f32 = 32.0;

/// How high over what is under it a flush is a burst, in blocks: the height
/// of a man and a half, over which the bird climbs as any bird does.
pub(super) const FLUSH_HEIGHT: f32 = 3.0;

/// How fast a bird climbs when nothing is after it, in blocks a second.
/// Under `FLIGHT_SPEED`, which a fright keeps: a flushed grouse bursts up
/// and that is right, but a gull going up of its own accord at seven blocks
/// a second leaves the sand like a thing on a rope.
pub(super) const CALM_CLIMB: f32 = 3.0;

// ---- the air is not still, and a bird does not fly a ruler line ----
//
// **"Птицы летают как деревяшки."** Everything above had already stopped the
// bird flying like a drone; what was left was that it flew like a *plank*. A
// gull held nine blocks exactly, at one speed exactly, along a heading it was
// handed twice a second -- so a flock over a beach was a set of identical
// discs sliding round at one altitude, and a grouse crossing a clearing drew
// a ruler line from tree to tree. Nothing in it was wrong and none of it was
// alive.
//
// What a bird actually does is trade height for speed and back again, all
// day: it beats up a little, glides down a little, goes faster on the way
// down and slower on the way up, and lets the air do the rest where the air
// is going up. Three numbers here, all of them reading state that is already
// on the animal, and **no scan, no search and no extra block read** -- the
// slope comes out of the look-ahead column `flight_floor` was already taking.
//
// Rejected: **a wind field**, which is a second world to keep in step with
// the first and a thing a player cannot see the cause of. Rejected too:
// **randomising the altitude per thought**, which is a bird that teleports
// up and down every second rather than one that climbs and glides.

/// How long one climb-and-glide takes, in seconds.
///
/// Seven: slow enough to read as a bird working the air rather than as a
/// bobbing float, and long enough that two birds spread over it
/// (`Animal::air_phase`) are plainly not in step.
pub(super) const AIR_CYCLE: f32 = 7.0;

/// How far above and below its cruise that cycle carries a bird, in blocks.
///
/// A block and a half. It is deliberately smaller than `AIR_CLIMB_REACH`, so
/// the cycle never argues with the look-ahead that keeps a bird off a canopy:
/// what clears a tree is still the floor, and this rides on top of it.
pub(super) const CYCLE_LIFT: f32 = 1.5;

/// How much of the rise in the ground ahead a bird gets for nothing, as
/// height held and as blocks a second of extra climb.
///
/// **The slope's updraught, and it costs one subtraction.** `flight_floor`
/// already reads the column under the bird and the column
/// `AIR_LOOK_AHEAD` down its nose; the difference between them is how fast
/// the ground is coming up, and air pushed up a hillside is the one piece of
/// real aerodynamics a voxel world hands over free. What it buys is that a
/// bird crossing a ridge *rises before the ridge does* and tops it with room,
/// instead of scrabbling up the near face at the climb rate the spring
/// allows.
pub(super) const SLOPE_LIFT: f32 = 0.5;
pub(super) const SLOPE_CLIMB: f32 = 0.35;

/// How much airspeed a bird gains for each block a second it is sinking, and
/// loses for each block a second it is climbing.
///
/// **Height is speed.** A bird that climbed and sank at one airspeed was the
/// single loudest thing about the old flight: the wings said one thing and
/// the ground under them said another. Just under a half, so a gull dropping
/// at three is going a block and a third a second faster than one holding
/// its height, and one climbing at three is that much slower -- a difference
/// an eye reads at thirty blocks without being able to name it.
pub(super) const SPEED_PER_SINK: f32 = 0.45;

/// How far a cruising bird wanders either side of the straight line to where
/// it is going, in radians, and how many of those wanders there are to a
/// cycle.
///
/// **A quarter of a radian is a bird, a straight line is a dart.** The weave
/// is faded out on the approach (see `walk`), because a bird that wandered
/// while it was landing would miss the perch -- and it is added to the
/// *wanted* heading rather than to the yaw, so the bank that follows it is
/// the same banked turn everything else uses (`AIR_TURN_ACCEL`) and the
/// obstacle steering still has the last word (`air_heading`).
pub(super) const WEAVE: f32 = 0.26;
pub(super) const WEAVES_PER_CYCLE: f32 = 2.5;

/// How far out a cruising bird has to still be for the weave to be at full
/// width, in blocks: inside this it fades to nothing and the bird flies the
/// line in.
pub(super) const WEAVE_FADES_AT: f32 = 8.0;

// ---- the shore, and what a gull does over it ----
//
// **The fowl's body with a different life.** A grouse lives round a tree
// and flies when it must; a gull lives in the air over a stretch of coast
// and comes down when it chooses. Same collider, same altitude spring, same
// turning and the same fright -- and five states laid over them:
//
// | what it is doing | the state | what moves it on |
// |---|---|---|
// | on the sand, or sitting on the water | `Idle`/`Wander` | `TAKE_OFF_CHANCE`; somebody within `awareness` (`Flee`) |
// | circling over its shore | `Soar`, round `Animal::bound_for` | `LAND_CHANCE` finding a dry spot; nightfall |
// | fishing | `Soar`, with `Animal::dive_for` running | `DIVE_SECONDS` |
// | coming in to land | `Homing` at the spot | arriving: `Idle`, and the spring lets it down |
// | frightened | `Flee`, at `SOAR_HEIGHT` | the fright passing: back to `Soar` over home |
//
// `Animal::home` is the gull's stretch of shore rather than a nest, and it
// is kept for life for the nest's reason. What decides every rule below
// being the gull's alone is `Species::soars`.

/// How high a gull holds itself over the sea or the sand, in blocks.
///
/// **Fourteen: out of every reach this world has**, and that is the hunt. A
/// spear reaches four and a half (`combat::SPEAR_REACH`), so a gull in the air is
/// scenery and a gull on the sand is dinner, and what a player does about it
/// is watch where the flock comes down. Higher and a flock is specks against
/// the sky nobody can count; lower and it is a grouse over water.
///
/// It was nine, which was right while a grouse flew at three and a half; with
/// the grouse put up over the trees (`FLIGHT_HEIGHT`) a gull circling under
/// the height a grouse crosses a meadow at read as the lower of the two, and a
/// real gull works the air above the cliffs, not at the height of a roof.
pub(super) const SOAR_HEIGHT: f32 = 14.0;

/// The radius of the circle a soaring gull flies, in blocks.
///
/// Ten: wide enough that a flock over a beach is several birds sweeping
/// past rather than a ring spinning on the spot, and inside `GULL_RANGE`, so
/// a circle round the middle of its shore stays over its shore.
pub(super) const SOAR_RADIUS: f32 = 10.0;

/// How far from its shore a gull ranges, in blocks: where it circles, lands
/// and fishes.
///
/// Twenty -- a beach's length -- and not the nest's twelve: a grouse forages
/// round one tree, a gull works a coast.
pub(super) const GULL_RANGE: f32 = 20.0;

/// How likely a gull on the sand is to go up of its own accord, per
/// thought. By day only: a flock roosts through the dark.
///
/// About one thought in eight, so a gull stands about a quarter of a minute
/// on average -- long enough to be walked up on and counted, short enough
/// that a beach is always busy.
pub(super) const TAKE_OFF_CHANCE: f32 = 0.12;

/// How likely a soaring gull is to come down, per thought, when there is a
/// dry spot for it to come down on.
pub(super) const LAND_CHANCE: f32 = 0.18;

/// How likely a gull soaring over the sea is to dive at it, per thought.
pub(super) const DIVE_CHANCE: f32 = 0.15;

/// How long a dive lasts, in seconds: the plunge and the moment at the top
/// of the water. The climb back out is the spring's, after it.
pub(super) const DIVE_SECONDS: f32 = 1.6;

/// How fast a diving gull may drop, in blocks a second. Faster than
/// `FLIGHT_SPEED` -- a plunge that eased down at a grouse's pace is a bird
/// being lowered on a string.
pub(super) const DIVE_SPEED: f32 = 12.0;

/// How far over the water a dive bottoms out, in blocks: at the top of it
/// and not in it. Nothing here swims but a fish, and a gull under the sea
/// would have to be taught to come back out.
pub(super) const DIVE_SKIM: f32 = 0.35;

/// How much of its steering a gull keeps in the air, against a walking
/// animal's `AIR_CONTROL` of a quarter.
///
/// **A wing is a grip on the air.** A deer that has jumped off a bank
/// cannot steer and should not; a gull that could not was the first shape
/// of the circle, and at a quarter it lagged its own heading by a second
/// and a half and flew a slow spiral out to sea.
pub(super) const GLIDE_GRIP: f32 = 0.8;

/// What fraction of its awareness a gull on the sand keeps after dark.
///
/// **Four tenths, and it is the hunt's other door.** By day a gull goes up
/// at nine blocks and a spear reaches four and a half; at night it goes up
/// at three and a half, so a hunter who walks the dark beach softly is
/// inside a thrust before the flock notices. It is the one time of day the
/// shore favours the player, which makes it a reason to be there then. It
/// was a half while a spear reached six; with the spear brought down to a
/// held haft's length a half would have put the flock's edge exactly at
/// the point, and the door would have been shut.
pub(super) const ROOSTING_WARINESS: f32 = 0.4;

/// How many columns a gull deciding to land looks at for somewhere dry.
///
/// Three, of at most forty-eight reads each (`sea_or_ground_under`), paid
/// only on a thought where it has already decided to come down. A gull that
/// finds only sea keeps circling and asks again next thought.
pub(super) const LANDING_LOOKS: usize = 3;

/// How many bearings round a player the coast spawner asks the generator
/// about, at each of two distances.
///
/// **Sixteen biome lookups every `SPAWN_INTERVAL` per player, and no block
/// reads and no random draws at all when none of them is coast** -- which is
/// nearly everywhere, and is why a meadow's seeded animals behave exactly as
/// they did before there were gulls.
pub(super) const COAST_BEARINGS: usize = 8;

// ---- the nest, and the six things a bird does about it ----
//
// **Every other animal in this world is wherever it wandered to.** That
// is right for a deer, which lives in a herd and not in a place, and it
// was the whole of what made the birds look mindless: a covey drifted
// across a meadow at random, took off when you came near, landed
// somewhere else at random, and drifted on. Nothing it did referred to
// anything, so nothing it did could be read.
//
// A bird has a *home* -- the nest `worldgen::place_nests` put in a
// canopy, or, failing that, a canopy it has adopted -- and six states
// laid over the ones every animal already has:
//
// | what it is doing | the state | what moves it on |
// |---|---|---|
// | foraging | `Wander`/`Idle` (through `graze`) | `SETTLE_CHANCE`, or straying past `HOME_RANGE` |
// | at the nest | `Idle` | `HOP_CHANCE` (a hop), or the restless roll in `graze` (back to foraging) |
// | flying | `Homing` | coming within `HOME_REACH` of what it aimed at |
// | landing | the tail of `Homing`: `Idle`, still in the air | the altitude spring in `walk` puts it down |
// | looking for a nest site | no home, `next_home_scan` at zero | `nest_near` finds a nest or a canopy |
// | going home | `Homing` at `Animal::home` | as flying |
//
// and the seventh, which is not new: `Flee`. A frightened bird goes up
// on the state everything else runs on, and when the fright has passed
// it is somewhere it did not choose -- so the first thing it does is fly
// home, which is what "it comes back once you have gone" is made of.

/// How far from its nest a bird will forage before it turns back, in
/// blocks.
///
/// Twelve, which is a herd's width and about as far as one bird can see
/// another. Shorter and the nest is a tether -- a bird pacing a circle
/// six blocks across is a tethered goat; longer and the nest stops
/// meaning anything, because a bird forty blocks away is not at a nest,
/// it is somewhere else with a memory.
pub(super) const HOME_RANGE: f32 = 12.0;

/// How near its home a bird has to get before it has *arrived*, in
/// blocks.
///
/// A block and a half, the same figure `COVER_REACHED` uses and for the
/// same reason: an approach that has to end on the exact cell is an
/// approach that overshoots, comes back, overshoots, and never lands.
pub(super) const HOME_REACH: f32 = 1.5;

/// How far a bird without a nest looks for one, in blocks.
///
/// Fifteen: three spokes' worth (see `nest_near`) and about the distance
/// a bird would keep the tree in sight from. Further would find trees on
/// the far side of a valley, which reads as a bird leaving rather than
/// as a bird settling.
pub(super) const NEST_RANGE: f32 = 15.0;

/// How high above its own feet that search looks, in blocks.
///
/// Ten. A nest sits in a canopy and a canopy is above head height, so a
/// search at the bird's own level finds nothing at all; ten clears the
/// crown of every tree this generator makes that a bird could stand
/// under. It is also the depth of the per-column scan, which is what
/// makes the cost below a number rather than a guess.
pub(super) const NEST_LIFT: i32 = 10;

/// How often one bird may pay for that search, in seconds.
///
/// **This is the cost argument for the whole mechanic**, and it is the
/// same argument `WATER_SCAN_INTERVAL` makes. The search is three
/// distances on each of eight headings -- twenty-four columns -- and
/// each column is scanned downward from `NEST_LIFT` above the bird's
/// feet to a block below them, stopping at the first cell that is not
/// air. That is at most twelve reads a column and about eleven over open
/// ground (ten cells of sky, then the turf), so **roughly 264 block
/// reads, and never more than 288.**
///
/// It is paid only by a bird that has *no home*, is not frightened, is
/// not thirsty, and has not paid in the last eight seconds. A bird that
/// has found a nest never pays it again. Fowl are a minority of a
/// population now capped at three per player, so the realistic bill is
/// one scan every eight seconds for the first few seconds of a covey's
/// life: call it thirty-odd reads a second while a covey settles and
/// none at all afterwards, against the five thousand a second that
/// scanning once a tick per bird would have cost.
pub(super) const NEST_SCAN_INTERVAL: f32 = 8.0;

/// How likely a bird foraging inside `HOME_RANGE` is to break off and go
/// and sit on the nest itself, per thought.
///
/// **Without this the nest is a leash rather than a place.** The first
/// shape had one rule -- come back when you are more than twelve blocks
/// off -- and what it produced was a bird that circled its tree at ten
/// or eleven blocks for ever and never once went to it. A third of its
/// thoughts, so the cycle a player sees from the ground is: forage
/// across the clearing, fly up into the tree, sit, come down again.
pub(super) const SETTLE_CHANCE: f32 = 0.35;

/// How likely a bird that is *at* the nest is to hop to a nearby perch
/// instead of standing still, per thought.
///
/// A quarter. **What this exists for is that a bird should fly between
/// points rather than in one straight line to one point.** A bird that
/// only ever flew when it was frightened and only ever flew home was two
/// journeys; the hop is the third and it is the one a player watching a
/// tree actually sees -- up, across, down, again, all inside the nest's
/// own radius. Higher and the bird never settles; lower and it may as
/// well not have wings.
pub(super) const HOP_CHANCE: f32 = 0.25;

/// How far one hop goes, in blocks.
///
/// Six, comfortably inside `HOME_RANGE`, so a hop is never the thing
/// that strands a bird away from its nest.
pub(super) const HOP_RANGE: f32 = 6.0;

/// How far ahead of itself a flying bird reads the ground, in blocks.
///
/// **This is the fix for "они врезаются в листву".** The altitude spring
/// flies a bird `FLIGHT_HEIGHT` over whatever is *under* it, and a bird
/// crossing a meadow toward a wood is over the meadow right up until the
/// moment it is over the canopy -- so the first thing that told it a tree
/// was there was the tree. What a player saw was a grouse flying into the
/// side of a crown and scrabbling along it.
///
/// Five blocks is a second and a bit of a cruise at `CRUISE_FRACTION` of a
/// bird's run, which is time for the spring (`FLIGHT_CLIMB`, capped at
/// `CALM_CLIMB`) to lift it a canopy's worth. It costs one extra column
/// read a tick per bird in the air and nothing at all for everything that
/// walks -- see `flight_floor`, which is also where the "not while it is
/// landing" clause is argued.
pub(super) const AIR_LOOK_AHEAD: f32 = 5.0;

/// How many boxes the air ahead is tested at when a bird has to steer
/// round something, and how far apart they stand.
///
/// Three at a block and a half: four and a half blocks of clearance, which
/// is the same look-ahead a walking animal gets from `LOOK_AHEAD` and the
/// distance a cruising bird covers in a second. See `air_is_clear`.
pub(super) const AIR_PROBES: usize = 3;
pub(super) const AIR_PROBE_STEP: f32 = 1.5;

/// How much higher than itself a bird will climb for what is ahead, in
/// blocks.
///
/// Four: a canopy over a meadow, a wall, a roof. **A bird tops a tree, not a
/// hill.** Without a limit the look-ahead would hand the spring a cliff face
/// twenty blocks up as the floor it must clear, and what that produces is a
/// bird climbing at `CALM_CLIMB` for six seconds in a straight line -- a
/// balloon, and one that leaves its own wood. Anything taller than this is
/// terrain to go round, which is what `air_is_clear` and `steer_around`
/// are for.
pub(super) const AIR_CLIMB_REACH: f32 = 4.0;

/// How much height a bird gains the moment something stops it in mid-air,
/// in blocks a second.
///
/// A bird that meets a branch goes *over* it: that is what wings are for,
/// and the alternative -- the sideways slide `steer_around` gives a deer
/// against a rock -- is a bird crabbing along the edge of a crown, which
/// is the thing the player was looking at. Capped by the same
/// `CALM_CLIMB` the spring is, so a bird bumping a trunk does not shoot
/// up like a firework.
pub(super) const BUMP_CLIMB: f32 = CALM_CLIMB;

/// What fraction of its run a bird flies at when it is going somewhere
/// on purpose rather than getting away from something.
///
/// Seven tenths. A cruise is visibly not a bolt, which is what tells a
/// player at thirty blocks whether the bird they can see has been
/// startled by something they cannot.
pub(super) const CRUISE_FRACTION: f32 = 0.7;

pub(super) fn homing(animal: &mut Animal, world: &dyn BlockWorld, rng: &mut Rng, time_of_day: f32) -> bool {
    // **Thirst first, and it belongs to `graze`.** A bird that flew home
    // rather than drinking would be a bird that never drinks, because
    // being home is the state it spends its life in -- and the water is a
    // *place*, which is the one thing the nest and the river have in
    // common and the reason neither may swallow the other. See
    // `THIRSTY_AT`.
    //
    // **Only when there is water to go to**, and that clause is the
    // whole of the rule. Thirst never falls on its own -- only drinking
    // takes it down -- so a bird in a wood with no pond reached
    // `THIRSTY_AT` about two minutes into its life, handed every thought
    // after that to `graze`, and never went near its nest again: a
    // mechanic that switched itself off permanently the first time it
    // could not be satisfied. Now a bird that has looked and found
    // nothing gets on with living where it lives, and `graze` -- which
    // still runs on every thought this function declines -- goes on
    // paying for the water search on its own timer (`water_near`,
    // `WATER_SCAN_INTERVAL`) until there is somewhere to go.
    if animal.thirst >= THIRSTY_AT && animal.water.is_some() {
        animal.bound_for = None;
        return false;
    }

    /// Sets a bird flying at a point, and answers `true` because that is
    /// a decision.
    ///
    /// The heading is deliberately *not* passed through `open_heading`:
    /// that probe asks whether the animal could walk the next three
    /// blocks, and a bird three metres up does not care what is on the
    /// ground under it. Running the flight through the walker's opinion
    /// of the terrain was the first shape, and it turned a bird crossing
    /// a pond into a bird circling one.
    ///
    /// Re-aimed often -- sooner than a full thought -- for the reason the
    /// approach to water is: a cruise covers four blocks a second and
    /// `HOME_REACH` is a block and a half, so a heading held for a whole
    /// second flies past the tree it was aimed at and has to come back.
    fn fly_to(
        animal: &mut Animal,
        at: (f32, f32),
        world: &dyn BlockWorld,
        rng: &mut Rng,
    ) -> bool {
        animal.bound_for = Some(at);
        // How high the thing it is flying to stands. Taken once, here,
        // and held for the flight -- see `Animal::flight_ceiling` for the
        // bird-under-its-own-tree this stops.
        // **`perch_over` and not `surface_under`**: the destination of this
        // flight is very often a nest, and a nest is the one thing in the
        // world that hides the canopy it sits on from a scan that wants air
        // over footing. See `perch_over` for the bird that spent its life
        // standing under its own tree.
        animal.flight_ceiling = perch_over(
            world,
            at.0,
            animal.at().1 + NEST_LIFT as f32,
            at.1,
        )
        .map(|y| y as f32)
        .unwrap_or(f32::NEG_INFINITY);
        animal.mind = Mind::Homing;
        animal.wants_yaw = (at.1 - animal.at().2).atan2(at.0 - animal.at().0);
        animal.next_thought = rng.range(0.4, 0.8);
        true
    }

    /// How far, squared, an animal is from a point on the ground.
    fn short_of(animal: &Animal, at: (f32, f32)) -> f32 {
        let (dx, dz) = (at.0 - animal.at().0, at.1 - animal.at().2);
        dx * dx + dz * dz
    }

    // **In the air on a leg of a journey: hold it.** Before everything
    // else, so a hop is not turned round by the range test below on the
    // very next thought -- which is exactly what happened while `home`
    // and the destination were one field.
    if let Some(at) = animal.bound_for {
        // Near is not arrived while it is still well up over the spot: see
        // `still_up`. Asked second, so the column is only read once near.
        if animal.mind == Mind::Homing
            && (short_of(animal, at) > HOME_REACH * HOME_REACH || still_up(animal, world))
        {
            return fly_to(animal, at, world, rng);
        }
        // Arrived, or knocked out of the flight by something that
        // outranks it. Either way this leg is over.
        //
        // **Landing is not a state.** Dropping out of `Homing` is the
        // whole of it: `walk`'s altitude spring aims a bird with no
        // reason to be up at whatever is under it and lets it down the
        // last block at `LANDING_SINK`, having already glided most of the
        // way on `GLIDE_SLOPE`. What is under it may be the turf, the canopy
        // it nests in, or a roof somebody built -- `surface_under` does
        // not care which, which is why "it perches on things" needed no
        // code of its own.
        animal.bound_for = None;
    }

    let Some(home) = animal.home else {
        // **No nest: look for one, rarely.** The cost of this line is
        // argued at `NEST_SCAN_INTERVAL`; what matters here is that the
        // timer is charged whether or not anything is found, so a bird
        // over open steppe -- where there is no canopy for miles -- pays
        // once every eight seconds and not once a second.
        if animal.next_home_scan <= 0.0 {
            animal.next_home_scan = NEST_SCAN_INTERVAL;
            animal.home = nest_near(world, animal);
            if let Some(found) = animal.home {
                // It goes there now. A bird that noted a tree and then
                // wandered off would have found a nest it never used.
                return fly_to(animal, found, world, rng);
            }
        }
        // Still nothing. A bird with nowhere to go forages where it is,
        // which is also how it gets somewhere new to look from: the
        // search is re-run from wherever the wander left it.
        return false;
    };

    let out = short_of(animal, home);

    // **After dark a bird goes to roost, and then it stays there.**
    //
    // The player's "бездельничают" was two complaints in one sentence, and
    // this is the half about the night: a bird kept the same hours at
    // midnight as at noon -- hop, forage, hop -- so there was no hour at
    // which watching a tree told you anything. A roost is the cheapest
    // possible mechanic for it (one clock test, no state) and it is what
    // makes the dusk flight home worth seeing: the wood fills up at sunset
    // and empties at dawn, and a player who wants a bird after dark knows
    // exactly where every bird is.
    //
    // The leash is dropped for the trip home -- a bird caught out at dusk
    // flies back from wherever it is, not only from inside `HOME_RANGE` --
    // and `graze` is never reached at all while it is roosting, which is
    // what stops a roosting bird from wandering off its own branch.
    // Everything that outranks the nest still outranks the roost: this
    // function is only reached with nothing in sight (see `think`), so a
    // fright takes a bird off its perch at any hour.
    if is_night(time_of_day) {
        if out > HOME_REACH * HOME_REACH {
            return fly_to(animal, home, world, rng);
        }
        animal.mind = Mind::Idle;
        // Half-asleep: a look round now and then and nothing else. The
        // range is `graze`'s night pause, so a roosting bird and a settled
        // herd keep the same hours.
        if rng.chance(0.25) {
            animal.wants_yaw += rng.range(-0.8, 0.8);
        }
        animal.next_thought = rng.range(6.0, 12.0);
        return true;
    }

    if out > HOME_RANGE * HOME_RANGE {
        // **Going home.** The state a fright ends in: a bird flushed
        // across a meadow finds itself somewhere it did not choose, and
        // the first thing it does once nothing is in sight is fly back.
        return fly_to(animal, home, world, rng);
    }

    if out > HOME_REACH * HOME_REACH {
        // Near the nest and not on it: foraging. Sometimes it goes and
        // sits on it instead, and `SETTLE_CHANCE` is where that number
        // is argued -- without it the leash above is the only rule and a
        // bird orbits its own tree without ever landing in it.
        if rng.chance(SETTLE_CHANCE) {
            return fly_to(animal, home, world, rng);
        }
        return false;
    }

    if rng.chance(HOP_CHANCE) {
        // **A hop.** The bird picks another perch within sight of the
        // nest and flies to it, so what a player watching a tree sees is
        // a bird moving between points rather than a bird glued to one.
        // The target is a point, not a search: a hop that had to *find*
        // somewhere better would be the per-tick world scan this whole
        // design exists to avoid, and a hop that lands somewhere
        // uninteresting is still a hop.
        //
        // **Toward something to eat when there is any in sight**, which is
        // the other half of "бездельничают": a hop aimed at nothing is a
        // bird shuffling round its tree, and the same hop aimed at the
        // tussocks across the clearing is a bird going to feed -- and it
        // lands standing in food, where `graze` already keeps it with its
        // head down for `FEEDING_SECONDS`. It costs one `food_heading` on
        // the quarter of thoughts that hop, and the answer is only a
        // bearing: where it comes down is still a point and not a search.
        let bearing = food_heading(world, animal).unwrap_or_else(|| rng.range(0.0, std::f32::consts::TAU));
        let reach = rng.range(HOME_REACH * 2.0, HOP_RANGE);
        let (sin, cos) = bearing.sin_cos();
        let to = (home.0 + cos * reach, home.1 + sin * reach);
        return fly_to(animal, to, world, rng);
    }

    // Standing at the nest. Not `true`: a bird that is home with nothing
    // to do is an animal with nothing to do, and what an animal with
    // nothing to do does is forage, look about and stand -- which is
    // `graze`, written once, for everything that lives here.
    false
}

/// What a gull does with nothing in sight: the shore's `homing` and `graze`
/// in one. See the table at `SOAR_HEIGHT`.
///
/// Reached only from `think`'s "nothing in sight" branch, so a person on the
/// sand and a wolf on the dunes outrank every line of it, as they outrank the
/// nest -- and from nowhere else, so no other animal pays for any of it.
pub(super) fn seabird(
    animal: &mut Animal,
    players: &[(PlayerId, (f32, f32, f32))],
    seen: &Neighbours,
    world: &dyn BlockWorld,
    rng: &mut Rng,
    time_of_day: f32,
) {
    let night = is_night(time_of_day);
    // Its stretch of shore: where the flock was put, kept for life for the
    // reason a nest is (`Animal::home`). A gull a mod put down takes wherever
    // it first thinks as its shore.
    let home = *animal.home.get_or_insert((animal.at().0, animal.at().2));
    // **Where the rest of them are, when any of them are in sight.** A gull
    // comes down where the other gulls are, which is the whole of what makes
    // a roost on the sand a *flock* rather than a dozen birds who happen to
    // have been spawned together and have drifted apart ever since. Free:
    // `survey` has already worked the centre out for the herd rules, and a
    // landing is still `LANDING_LOOKS` columns round it rather than a point
    // every bird aims at -- a flock that converged on one cell would be a
    // heap.
    let about = seen.centre.unwrap_or(home);
    match animal.mind {
        Mind::Homing => {
            // A landing that will not happen is given up for the sky. See
            // `LANDING_GIVE_UP_SECONDS`.
            if animal.homing_for > LANDING_GIVE_UP_SECONDS {
                animal.mind = Mind::Soar;
                animal.bound_for = Some(home);
                animal.next_thought = rng.range(1.0, 2.5);
                return;
            }
            if let Some((tx, tz)) = animal.bound_for {
                let (dx, dz) = (tx - animal.at().0, tz - animal.at().2);
                // Over the spot and still high is a pass, not a landing: it
                // comes round and in again, lower. See `still_up`.
                if dx * dx + dz * dz > HOME_REACH * HOME_REACH || still_up(animal, world) {
                    // Re-aimed often, for `homing`'s reason: a cruise
                    // overshoots a block and a half in well under a second.
                    animal.wants_yaw = dz.atan2(dx);
                    animal.next_thought = rng.range(0.3, 0.6);
                    return;
                }
            }
            // Over the spot. **Landing is not a state** here either: out of
            // `Homing`, and `walk`'s spring lets it down onto whatever is
            // under it.
            animal.bound_for = None;
            animal.mind = Mind::Idle;
            animal.next_thought = rng.range(2.0, 5.0);
        }
        Mind::Soar | Mind::Flee => {
            // A fright that has passed, or a circle that has wandered off its
            // shore: back over home, and circling.
            let centre = animal.bound_for.unwrap_or(home);
            if animal.mind == Mind::Flee || (centre.0 - home.0).hypot(centre.1 - home.1) > GULL_RANGE {
                animal.mind = Mind::Soar;
                animal.bound_for = Some(home);
            }
            animal.next_thought = rng.range(1.0, 2.5);
            // **Fishing**: over the sea, by day, now and then. The draw first,
            // so the column is only read on a thought that would dive.
            if !night && animal.dive_for <= 0.0 && rng.chance(DIVE_CHANCE) && over_water(world, animal) {
                animal.dive_for = DIVE_SECONDS;
                return;
            }
            // **Down**: the dark brings a flock in, and by day it comes down
            // now and then -- where there is somewhere dry and nobody near.
            if night || rng.chance(LAND_CHANCE) {
                if let Some((x, y, z)) = landing_spot(world, animal, about, players, rng) {
                    animal.mind = Mind::Homing;
                    animal.bound_for = Some((x, z));
                    // Above what it lands on for the whole approach, for the
                    // reason `Animal::flight_ceiling` gives the grouse.
                    animal.flight_ceiling = y;
                    animal.wants_yaw = (z - animal.at().2).atan2(x - animal.at().0);
                    animal.next_thought = rng.range(0.3, 0.6);
                    return;
                }
            }
            // Otherwise the circle drifts along the shore a little, so a
            // flock works the coast rather than one patch of sky over it.
            //
            // **Drifting toward where the others are, not round the nest.**
            // The centre used to be drawn round `home` for every bird, so
            // six gulls held six independent circles that happened to share
            // a middle -- a flock by arithmetic and not by sight. Half way
            // to where it can see the rest of them (`about`, which `survey`
            // has already worked out and nothing here pays for) and a drift
            // on top puts their circles over one another without putting
            // them on one line: each bird still flies its own radius
            // (`circling`) and its own hand, which is what keeps the
            // formation loose. Held inside `GULL_RANGE` of home, or a flock
            // that kept following its own centre would walk itself off the
            // coast a few blocks a minute.
            if rng.chance(0.2) {
                let centre = (centre.0 * 0.35 + about.0 * 0.65, centre.1 * 0.35 + about.1 * 0.65);
                let bearing = rng.range(0.0, std::f32::consts::TAU);
                let reach = rng.range(0.0, GULL_RANGE * 0.3);
                let to = (centre.0 + bearing.cos() * reach, centre.1 + bearing.sin() * reach);
                let (out_x, out_z) = (to.0 - home.0, to.1 - home.1);
                let out = out_x.hypot(out_z);
                animal.bound_for = Some(if out > GULL_RANGE {
                    (home.0 + out_x / out * GULL_RANGE, home.1 + out_z / out * GULL_RANGE)
                } else {
                    to
                });
            }
        }
        _ => {
            // On the sand, or sitting on the water.
            if !night && rng.chance(TAKE_OFF_CHANCE) {
                animal.mind = Mind::Soar;
                animal.bound_for = Some(home);
                animal.next_thought = rng.range(4.0, 10.0);
                return;
            }
            if !night && animal.on_ground && rng.chance(0.3) {
                // A few steps along the tideline.
                animal.mind = Mind::Wander;
                animal.wants_yaw = open_heading(world, animal, rng.range(0.0, std::f32::consts::TAU));
                animal.next_thought = rng.range(0.8, 2.0);
            } else {
                animal.mind = Mind::Idle;
                if rng.chance(0.5) {
                    animal.wants_yaw += rng.range(-1.2, 1.2);
                }
                animal.next_thought = if night { rng.range(6.0, 12.0) } else { rng.range(1.5, 4.0) };
            }
        }
    }
}

/// How far off a gull notices a person, given where it is and the hour:
/// `reach` unchanged for everything else.
///
/// **Negative -- nobody at all -- while it is in the air**, because up there
/// it is out of everybody's reach and it knows it: a gull that bolted from a
/// person walking the beach nine blocks under it would spend its life fleeing
/// the people it circles over. What moves it in the air is its own thoughts
/// and its flock's alarm. On the sand or the water after dark, a half
/// (`ROOSTING_WARINESS`).
pub(super) fn seabird_reach(animal: &Animal, reach: f32, world: &dyn BlockWorld, time_of_day: f32) -> f32 {
    if !animal.species.soars() {
        return reach;
    }
    if !animal.on_ground && !in_liquid(world, animal.position, animal.species) {
        return -1.0;
    }
    if is_night(time_of_day) {
        reach * ROOSTING_WARINESS
    } else {
        reach
    }
}

/// Whether a homing bird near its spot is still too high to call itself
/// arrived: more than `ARRIVAL_HEIGHT` over the higher of what is under it
/// and what it is going to land on -- the floor `walk` flies it over.
///
/// **That floor and not the spot's height alone**, and the difference was a
/// gull that never landed again. Measured against the spot, a gull coming in
/// to the sand at the foot of a cliff passed the spot over the cliff top,
/// where it cannot sink lower than the rock, was "too high" on every pass, and
/// circled in `Homing` for the rest of its life without fishing once
/// (`a_flying_gull_never_falls_through_or_tunnels_into_terrain`). Against the
/// floor it has arrived there, and settles on the cliff top -- which is a
/// place a gull stands.
///
/// Never while it is standing on something, which is the one thing that
/// holds a bird up for good; and never for a spot whose height nobody could
/// measure (ground not loaded).
pub(super) fn still_up(animal: &Animal, world: &dyn BlockWorld) -> bool {
    if animal.on_ground || !animal.flight_ceiling.is_finite() {
        return false;
    }
    let (x, y, z) = animal.at();
    let under = if animal.species.soars() {
        sea_or_ground_under(world, x, y + 2.0, z)
    } else {
        perch_over(world, x, y + 2.0, z)
    };
    let floor = under.map_or(animal.flight_ceiling, |ground| (ground as f32).max(animal.flight_ceiling));
    y - floor > ARRIVAL_HEIGHT
}

/// Somewhere dry on its shore for a gull to come down, if one of
/// `LANDING_LOOKS` columns has it: sand, shingle, rock or turf -- not the
/// sea, not a canopy -- with room to stand, and further from every player
/// than the gull's own awareness. Nearer than that and it lands and goes
/// straight back up, which is a bird bouncing on the beach.
pub(super) fn landing_spot(
    world: &dyn BlockWorld,
    animal: &Animal,
    home: (f32, f32),
    players: &[(PlayerId, (f32, f32, f32))],
    rng: &mut Rng,
) -> Option<(f32, f32, f32)> {
    let wary = animal.species.awareness();
    for _ in 0..LANDING_LOOKS {
        let bearing = rng.range(0.0, std::f32::consts::TAU);
        // **Within half its range of where the others are**, not anywhere in
        // it. A flock comes down together, a few lengths apart; spots drawn
        // across the whole forty blocks of its shore put a resting flock
        // down as a gull every twenty blocks, and once the gulls flew at a
        // gull's speed (`Species::flight_speed`) and came straight in rather
        // than circling half a minute over the spot, a flock spent long
        // enough sitting that it measured as a coastline
        // (`a_flock_of_gulls_keeps_a_loose_formation`).
        let reach = rng.range(2.0, GULL_RANGE * 0.5);
        let (x, z) = (home.0 + bearing.cos() * reach, home.1 + bearing.sin() * reach);
        let Some(y) = sea_or_ground_under(world, x, animal.at().1 + 4.0, z) else {
            continue;
        };
        let Some(under) = world.block(x.floor() as i32, y - 1, z.floor() as i32) else {
            continue;
        };
        if is_liquid(under) || primitive_shared::types::is_leafy(under) {
            continue;
        }
        if players.iter().any(|&(_, at)| (at.0 - x).hypot(at.2 - z) <= wary) {
            continue;
        }
        if !fits(world, (f64::from(x), f64::from(y as f32), f64::from(z)), animal.frame()) {
            continue;
        }
        return Some((x, y as f32, z));
    }
    None
}

/// The heading that flies a circle of `SOAR_RADIUS` round a point, from
/// wherever the bird is: along the circle, bent in or out by how far off it
/// the bird has drifted.
///
/// Which way round is the bird's own, from its id, so a flock does not all
/// wheel one way like a mobile over a cot.
/// **Each bird on its own circle, not on one ring.** The radius is the
/// bird's own -- `SOAR_RADIUS` give or take a third, from the id -- which is
/// what turns a flock sharing a centre into a *loose* formation: they hold
/// together over the same stretch of shore and no two of them fly the same
/// line, which is the difference between a flock and a fairground ride. It
/// costs one more term out of the same id the hand already comes from.
pub(super) fn circling(animal: &Animal, centre: (f32, f32)) -> f32 {
    let (dx, dz) = (animal.at().0 - centre.0, animal.at().2 - centre.1);
    let distance = (dx * dx + dz * dz).sqrt();
    let around = dz.atan2(dx);
    let hand = if animal.id.is_multiple_of(2) { 1.0 } else { -1.0 };
    let radius = SOAR_RADIUS * (0.7 + 0.6 * spread(animal.id, 0x27D4_EB2F));
    // Past the circle, turned further in than a tangent; inside it, less.
    let bend = ((distance - radius) / radius).clamp(-0.8, 1.2);
    around + hand * (std::f32::consts::FRAC_PI_2 + bend)
}

/// Is the first thing under a flying bird the sea?
pub(super) fn over_water(world: &dyn BlockWorld, animal: &Animal) -> bool {
    let (x, z) = (animal.at().0.floor() as i32, animal.at().2.floor() as i32);
    sea_or_ground_under(world, animal.at().0, animal.at().1, animal.at().2)
        .and_then(|y| world.block(x, y - 1, z))
        .is_some_and(is_liquid)
}

/// The cell a body over this column comes to rest in -- on the ground or on
/// the top of the water -- looking down from `from_y`.
///
/// **`surface_under` with the sea counted as a floor**, which is the one
/// thing a gull needs that a grouse does not. `surface_under` asks for air
/// over something standable, so over a lake it looks straight through the
/// water, finds the cell over the bed full of water rather than air, and
/// answers nothing -- and a flier with nothing under it holds whatever height
/// it had, so a bird that flew off a cliff over the sea stayed at the
/// cliff's height for ever. A gull flies at its height *over the sea*, and
/// dives to the top of it.
///
/// Anything with no box -- a tuft, a flower -- is looked through, as air is.
/// Forty-eight cells at most, like `water_surface_under`, and `None` on
/// ground that has not loaded.
pub(super) fn sea_or_ground_under(world: &dyn BlockWorld, x: f32, from_y: f32, z: f32) -> Option<i32> {
    let (bx, bz) = (x.floor() as i32, z.floor() as i32);
    let start = (from_y.floor() as i32).min(CHUNK_SIZE_Y as i32 - 1);
    for y in ((start - 48).max(1)..=start).rev() {
        let here = world.block(bx, y, bz)?;
        if is_liquid(here) || stand_height(here) > 0.0 {
            return Some(y + 1);
        }
    }
    None
}

/// What a flying bird holds its height over: the higher of the ground
/// under it and the ground it is about to be over.
///
/// **A bird that only reads the column under itself flies into things**,
/// and that is exactly what the player saw: the spring is a target
/// altitude over what is below, a meadow is below a bird right up to the
/// moment a crown is, and by then the crown is in the way. One column
/// `AIR_LOOK_AHEAD` down the nose turns "it is over a tree" into "there is
/// a tree coming", which the climb has a second to do something about.
///
/// **Not while it is coming in to land**, and that clause is as
/// load-bearing as the look-ahead. A bird landing at a perch beside a tall
/// fir would read the fir as the floor it must clear, hold the fir's
/// height over the spot it wanted, and circle it for ever -- which is the
/// bug `still_up` records under a different name. So the probe is only
/// taken while the bird still has further to go than it can see: inside
/// that, the spot it is making for is the only ground that matters.
///
/// `None` only when there is nothing under the bird at all -- unloaded
/// ground -- which `walk` reads as "hold the flight level" rather than as
/// a reason to fall.
///
/// **The second number is the slope's updraught**: how far the ground ahead
/// stands above the ground below, in blocks, and never less than nought.
/// It is the subtraction between the two columns this function was already
/// reading, which is why `SLOPE_LIFT` costs nothing -- and it is nought
/// whenever the look-ahead is not taken at all, so a landing bird gets no
/// free lift from a hill it is not flying at.
pub(super) fn flight_floor(world: &dyn BlockWorld, animal: &Animal) -> Option<(f32, f32)> {
    // **Over water every bird's floor is the water** (`sea_or_ground_under`),
    // not only the gull's. This used to give a grouse and a duck what they
    // could *stand* on (`perch_over`), which over a pond is its bed -- so a
    // duck put up off a pond three deep held `FLIGHT_HEIGHT` over the mud,
    // which is half a block under the surface, and one put up off a pond six
    // deep flew three blocks down to the bed with its wings open and swam
    // up again when the fright passed. That was the duck that "dived for no
    // reason" as it fled. A flight is held over whatever is under the bird,
    // and a bird cannot fly through the top of a lake.
    let column = |x: f32, z: f32| sea_or_ground_under(world, x, animal.at().1 + 2.0, z);
    let (x, y, z) = animal.at();
    let under = column(x, z).map(|cell| cell as f32);
    // Landing, or standing about: what is under it is the whole answer.
    let landing = match animal.bound_for {
        Some((tx, tz)) => (tx - x).hypot(tz - z) <= AIR_LOOK_AHEAD,
        None => !matches!(animal.mind, Mind::Flee | Mind::Soar),
    };
    if landing || animal.on_ground {
        return under.map(|under| (under, 0.0));
    }
    // Down the nose rather than down the velocity: the nose is where the
    // wings are taking it (see the flight in `walk`), and a bird part-way
    // through a bank has a velocity pointing at where it has been.
    let (sin, cos) = animal.yaw.sin_cos();
    let ahead = column(x + cos * AIR_LOOK_AHEAD, z + sin * AIR_LOOK_AHEAD).map(|cell| cell as f32);
    // The higher of the two, and never higher than the bird could climb to
    // anyway -- a cliff twenty blocks up ahead is not a reason to fly at
    // twenty blocks now. Its own height plus a climb's worth is the limit,
    // which lets a bird top a canopy and not a mountain.
    let reach = y + AIR_CLIMB_REACH;
    match (under, ahead) {
        (Some(under), Some(ahead)) => Some((under.max(ahead.min(reach)), (ahead - under).max(0.0))),
        (under, _) => under.map(|under| (under, 0.0)),
    }
}

/// Could a bird fly `AIR_PROBES` steps along that heading without putting
/// its box inside anything?
///
/// **The flier's `way_is_open`.** The walker's asks `footing` -- is there
/// somewhere to put its feet a block along -- which is the wrong question
/// three blocks up: over a lake the answer is no and over a crown it is
/// yes, so a bird steered by it turns away from open water and into the
/// tree. This one asks the only question a bird has: is the air there.
pub(super) fn air_is_clear(world: &dyn BlockWorld, animal: &Animal, yaw: f32) -> bool {
    let (sin, cos) = yaw.sin_cos();
    let (x, y, z) = animal.at();
    (1..=AIR_PROBES).all(|step| {
        let reach = step as f32 * AIR_PROBE_STEP;
        let at = (
            f64::from(x + cos * reach),
            f64::from(y),
            f64::from(z + sin * reach),
        );
        fits(world, at, animal.frame())
    })
}

/// `open_heading` for a bird in the air: the nearest heading to the one it
/// wants with clear air down it.
pub(super) fn air_heading(world: &dyn BlockWorld, animal: &Animal, wanted: f32) -> f32 {
    if air_is_clear(world, animal, wanted) {
        return wanted;
    }
    for swerve in SWERVES {
        for side in [swerve, -swerve] {
            if air_is_clear(world, animal, wanted + side) {
                return wanted + side;
            }
        }
    }
    wanted
}

/// The nest, or failing that the canopy, a bird would take for a home --
/// if there is one within `NEST_RANGE`.
///
/// **A nest if it can find one and a tree if it cannot**, which is the
/// player's "creates or uses nests" answered with the half this file is
/// allowed to give. It does not *place* a `BLOCK_NEST`: the module's
/// oldest rule is that animals never change the world (see the doc at
/// the top -- an animal that can build is an animal that can wreck a
/// house while its owner sleeps), and a bird that adopts a crown and sits
/// in it is the same behaviour from the outside. The nests themselves
/// come from `worldgen::place_nests`, which is where a thing that writes
/// blocks belongs.
///
/// Eight headings by three distances, each column scanned downward from
/// `NEST_LIFT` above the bird's feet and stopped at the first cell that
/// is not air: at most twelve reads a column, twenty-four columns, so
/// **288 block reads at the very worst and about 264 over open ground**
/// -- paid at most once every `NEST_SCAN_INTERVAL` seconds by a bird
/// that has no nest at all.
///
/// A nest beats a bare canopy at any distance inside the range, and
/// among equals the nearer wins. That ordering is the mechanic: a bird
/// will cross the whole search radius to sit at a real nest rather than
/// settle for the tree it is already under.
pub(super) fn nest_near(world: &dyn BlockWorld, animal: &Animal) -> Option<(f32, f32)> {
    use primitive_shared::types::{
        block_kind, is_air, BLOCK_ACACIA_LEAVES, BLOCK_APPLE_LEAVES, BLOCK_APPLE_LEAVES_FRUIT,
        BLOCK_BIRCH_LEAVES, BLOCK_LEAVES, BLOCK_NEST, BLOCK_NEST_EGGS,
    };
    const HEADINGS: usize = 8;
    const STEP: f32 = 5.0;

    let feet = animal.at().1.floor() as i32;
    // Rank, then distance: a nest anywhere in range beats the crown the
    // bird is standing under. Lower is better in both.
    let mut best: Option<(u8, f32, (f32, f32))> = None;
    for point in 0..HEADINGS {
        let yaw = point as f32 / HEADINGS as f32 * std::f32::consts::TAU;
        let (sin, cos) = yaw.sin_cos();
        let mut distance = STEP;
        while distance <= NEST_RANGE {
            let (cx, cz) = (
                (animal.at().0 + cos * distance).floor() as i32,
                (animal.at().2 + sin * distance).floor() as i32,
            );
            // Down the column from the top of the window. The first thing
            // that is not air is the only thing in it worth knowing
            // about: a nest sits *on* a canopy, so a canopy with a nest
            // in it answers "nest" and one without answers "leaves".
            for y in (feet - 1..=feet + NEST_LIFT).rev() {
                let Some(block) = world.block(cx, y, cz) else {
                    break;
                };
                if is_air(block) {
                    continue;
                }
                let rank = match block_kind(block) {
                    BLOCK_NEST | BLOCK_NEST_EGGS => 0,
                    BLOCK_LEAVES | BLOCK_BIRCH_LEAVES | BLOCK_APPLE_LEAVES
                    | BLOCK_APPLE_LEAVES_FRUIT
                    // A fir and a saxaul are trees a bird nests in as well.
                    | primitive_shared::types::BLOCK_FIR_NEEDLES
                    | primitive_shared::types::BLOCK_SAXAUL_LEAVES
                    | primitive_shared::types::BLOCK_PINE_NEEDLES
                    | primitive_shared::types::BLOCK_WILLOW_LEAVES
                    // An acacia is the only tree on a plain, and a bird
                    // on a plain nests in the only tree.
                    | BLOCK_ACACIA_LEAVES
                    | primitive_shared::types::BLOCK_POPLAR_LEAVES
                    | primitive_shared::types::BLOCK_MAPLE_LEAVES => 1,
                    // Rock, turf, a wall: not a tree, and a bird that
                    // nested on the ground would be a bird a player
                    // trips over.
                    _ => break,
                };
                let here = (cx as f32 + 0.5, cz as f32 + 0.5);
                match best {
                    Some((best_rank, near, _))
                        if (best_rank, near) <= (rank, distance) => {}
                    _ => best = Some((rank, distance, here)),
                }
                break;
            }
            distance += STEP;
        }
    }
    best.map(|(_, _, at)| at)
}

/// A bird in the air, as a player chasing it or watching it sees it. See the
/// module note for why the flight tests in `tests` were not enough.
#[cfg(test)]
#[path = "flight_tests.rs"]
mod flight_tests;
