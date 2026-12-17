//! The animals: where they come from, what they do, and what is left
//! when they stop.
//!
//! ## Why they are here and not in a mob framework
//!
//! There are four of them and they do eight things: stand about, walk
//! somewhere, drift back to their own kind, feed where there is
//! something to eat, run away, and -- for the two that fight -- stop and
//! watch, run somebody down, and commit to a charge. A behaviour tree for
//! that would be more code than the behaviour, and every line of it would
//! be about the tree.
//!
//! What is here instead is the same shape the dropped items have, one
//! size up: a list of things with positions, a physics step that is
//! gravity and a box against the world, and a state per entity that is
//! an enum with four values. `items` is worth reading first -- this is
//! that file with a mind.
//!
//! ## The rules, and why each one is a rule
//!
//! * **They spawn near players and are forgotten far from them.** An
//!   animal nobody can see is a position update nobody needs. The cap is
//!   per player rather than per world, so a server with forty people on
//!   it has animals everywhere rather than a herd around whoever logged
//!   in first.
//! * **They spawn on grass, in the open, at any hour.** Not because
//!   night is safe -- it is where the animals are easiest to catch --
//!   but because a deer that appears in the tunnel you are digging is a
//!   deer that came from nowhere, and the whole of what makes an animal
//!   feel like part of a world is that it was already there. (This note
//!   used to say "in daylight" and the spawner never checked the clock;
//!   the note was wrong, not the code, and what the clock *does* reach
//!   is `graze`, where a settled herd keeps different hours from a
//!   grazing one.)
//! * **They look before they run.** A bolt is aimed down a heading the
//!   animal has actually probed -- see `open_heading` -- so a deer with
//!   its back to a cliff swerves along it instead of over it. What it
//!   is deliberately not is a pathfinder: an animal that could find its
//!   way out of a pit is an animal a player cannot trap.
//! * **They notice each other.** Same species only, and two facts
//!   apiece: where the rest of the herd is, and whether one of them has
//!   just bolted. The second is why a meadow empties rather than
//!   surrendering one deer at a time. See `Neighbours`.
//! * **A beaten one runs.** Below a third of its health an animal breaks
//!   off, grudge and all, which is what turns the end of a fight with a
//!   boar into a chase rather than an execution.
//! * **Something hunts something else.** A wolf hunts hares and deer,
//!   and they run from it exactly as they run from a person -- see
//!   `Species::hunts` and `Neighbours::quarry`. Until this existed every
//!   animal here knew about precisely one thing in the world, the
//!   player, so a wolf walked past a deer and a deer grazed beside a
//!   wolf. No amount of cleverness about fleeing *people* covers that
//!   up; it is the thing that makes the animals look like scenery with
//!   legs.
//! * **A kill leaves nothing and feeds the pack.** What the wolf gets is
//!   four minutes of not being hungry (`Species::fed_seconds`), which is
//!   also what stops a pack from clearing every deer in the spawn radius.
//!   See `Animals::settle_bites` for why there is no carcass.
//! * **A chase steers and a charge does not**, and both exist for that
//!   reason. See `Mind::Chase`.
//! * **They never dig, build or open anything.** An animal that
//!   can change the world is an animal that can wreck a player's house
//!   while they are asleep, and there is no version of that which is
//!   worth the deer. (This used to say "swim" as well, and nothing on four
//!   legs does; the two that swim are the next rule.)
//!
//!   **One exception, written down where the rule is: the beaver**
//!   (`woods`, `Species::Beaver`). It lays sticks on water that is moving
//!   -- and in a world where water only moves because somebody let it out,
//!   that is a drain cut from a pond or a trench led to a field, never a
//!   house. What the rule protects against is a player's work undone while
//!   they sleep; what a beaver does is close a leak, in the open, where the
//!   player can see which animal did it and take the dam apart. The same
//!   goes for the bear eating a wild hive or a berry bush bare and the fox
//!   eating into a carcass left lying: things the world grew, or a player
//!   left out, and never anything built.
//! * **A fish lives in the water and nowhere else.** `Species::swims` sends
//!   it down a second, smaller path: `think_fish` for the mind (drift with
//!   the school, bolt from a swimmer, dive), `swim` for the body (a depth
//!   it is making for instead of gravity, and no step that leaves liquid),
//!   `gasp` for the one hazard (air), and `populate_water` for where it
//!   comes from -- against its own cap, near a player, in water deep
//!   enough for its kind. Two paths rather than a `swims` test inside
//!   every rule of `think` and `walk`, because nearly every rule there is
//!   about ground: pasture, cover, cliffs, thirst, a bank to climb out
//!   over. A fish asked any of those questions gets a wrong answer, and
//!   the first one somebody forgets to guard is a fish that walks.
//! * **Only the boar hits back**, and it hits the player rather than the
//!   world. See `Species::damage`.
//! * **Prey runs for cover, and stops once it is out of sight.** A bolt
//!   is aimed at the nearest wood rather than straight away from you,
//!   and a deer that has been out of your line of sight for a few
//!   seconds gives up running and grazes where it is -- see
//!   `cover_heading` and `sees`. What was there before was a deer that
//!   ran in a straight line across open ground until you caught it,
//!   which is a chase with one correct answer (sprint). Now the wood is
//!   where you lose it and the meadow's edge is where you wait for it.
//! * **They remember where they were hurt.** A place an animal or its
//!   herd was struck is avoided for a few minutes, and a herd struck
//!   twice in the same place moves its range -- see `Animal::dangers`.
//!   A hunter who camps one meadow empties it; moving on is the
//!   decision.
//! * **A pack comes from two sides, and not past a fire.** The second
//!   wolf circles to the side opposite the first before it commits,
//!   nothing in a pack closes on a lit fire after dark, and a wolf below
//!   half its health backs off to twelve blocks and *shadows* rather
//!   than leaving. See `flank`, `lit_fire_near` and `shadow`.
//! * **The night is worse than the day.** A fire is seen from far off after
//!   dark (`FIRE_SEEN_AT_NIGHT`) and a hunter that sees one comes to the edge
//!   of its light and circles there (`FIRE_EDGE`); a sleeper in the dark is
//!   the one person a lone wolf will come at (`think_hunter`'s `sleeper`);
//!   and the night that is skipped while everybody sleeps is asked whether
//!   it would have found them (`Animals::find_the_sleeper`).
//! * **They get thirsty, and water is a place rather than a wall.** An
//!   animal with nothing else to do and a couple of minutes' thirst on
//!   it walks to the nearest open water, stands on the bank and drinks
//!   -- and getting chased makes it thirsty three times as fast. What
//!   that buys is a *reason to be somewhere*: the river is where the
//!   deer will be, so the hunter who fluffed the stalk in the meadow
//!   knows where to wait. Anything at all -- a person, a wolf, a fight
//!   -- outranks it, because it is reached from `graze` and `graze` is
//!   only called when nothing is happening. See `THIRSTY_AT`,
//!   `water_near` and `Mind::Drink`.
//! * **And an animal that is *in* the water heads for the shore.** The
//!   rule above it -- nothing walks into a lake voluntarily -- is what
//!   stops animals floating out of reach, and it said nothing at all
//!   about one that was pushed, spawned or chased in: it wandered on
//!   whatever heading it last had until it happened to drift against a
//!   bank. Now it looks for the nearest dry footing and climbs out over
//!   the bank, which needed both a decision (`shore_heading`) and the
//!   step-up in `walk` to stop insisting the animal be standing on
//!   something first. See the `wading` clause there.
//! * **Nothing sprints for ever.** Every animal has a wind
//!   (`Species::stamina_seconds`), spends it while it runs and gets it
//!   back while it stands; a blown one keeps going at `BLOWN_SPEED`
//!   rather than stopping. That is what turns a chase from a comparison
//!   of two constants -- which always had exactly one answer, decided
//!   before the chase began -- into a race with an end in it. The wolf's
//!   wind is *shorter* than the deer's on purpose, so a hunt is won by
//!   the stalk that got it close and not by arithmetic.
//! * **A bird lives somewhere.** Everything else here is wherever it
//!   wandered to; a bird keeps a nest -- one `worldgen` put in a canopy,
//!   or a crown it has adopted for want of one -- forages within sight
//!   of it, hops between perches round it, and flies back to it when a
//!   fright has carried it off. That is six states over the ones
//!   everything already has and one new one (`Mind::Homing`), and the
//!   only new world lookup is a search a bird pays for at most once every
//!   eight seconds and never again once it has a nest. See the table at
//!   `HOME_RANGE` and the cost at `NEST_SCAN_INTERVAL`.
//! * **A charge is a straight line.** Once a boar is at speed it can
//!   barely turn; it runs through where you were, and the second it
//!   spends turning round is the second its back is to you -- see
//!   `CHARGE_TURN_RATE` and `Animal::exposed_back`.
//! * **They hear, see and smell, and each sense is answered differently.**
//!   Hearing is distance and how loud you are being, through leaves and
//!   round corners; sight needs a line, a cone and light; scent needs the
//!   wind. A sound at the edge of hearing lifts a head before it sends
//!   anything running. See `perceive` and the section above `Gait`.
//! * **A flight looks where it is going and remembers what it ran from.**
//!   Sixteen headings weighed, not the first open one; and a deer that has
//!   lost you grazes warily, away from where you were. See `escape_heading`
//!   and `WARY_SECONDS`.
//! * **A herd has a leader and a pack has a ring.** Followers go with the
//!   oldest of them and keep a body apart; a pack that has found a person
//!   walks round them and comes when their back is turned; a bear keeps its
//!   ground and goes home past the edge of it. See `Neighbours::leader`,
//!   `STALK_RADIUS` and `TERRITORY_RADIUS`.
//! * **A bird banks.** The flight is still a target altitude and a heading,
//!   met through a turn, a flap and a climb that are rate-limited like a
//!   body's -- see the section above `AIR_TURN_ACCEL`.
//!
//! ## What crosses the wire
//!
//! A position, a facing and a species -- the same contract a dropped
//! item has, plus a hurt flash. Everything else is here. A client is
//! never told an animal's health, because a client that knows would draw
//! a health bar over every rabbit, and a world of health bars is a world
//! of interface rather than of animals.

use primitive_shared::animals::{
    blocks_sight, is_cover, Grouping, Species, DESPAWN_DISTANCE, MAX_ANIMALS, MAX_ANIMALS_PER_PLAYER, MAX_KEPT,
    MAX_FISH, MAX_FISH_PER_PLAYER, MAX_SEABIRDS_PER_PLAYER,
};
use primitive_shared::protocol::{
    entity_id, EntityId, EntityKind, EntitySource, EntityState, PlayerId,
};
use primitive_shared::notice::{
    Notice,
};
/// How high an animal stands on this cell.
///
/// **`collision_height`, plus foliage.** Leaves stopped being solid when
/// the player was allowed to push through a thicket
/// (`types::is_collidable`), and that is right for a player and wrong
/// for everything that lives in a tree: a bird came down to perch on the
/// canopy and fell through it to the ground, and a deer that made for
/// the trees walked into the middle of one.
///
/// So the two questions are separated here rather than in the shared
/// crate, because they really are two questions. What a *player* meets
/// is a bush to push through; what an *animal* meets is a branch. The
/// same block, honestly, is both.
///
/// **And a door is a wall while it is shut and a gap while it is open.**
/// An animal meets whole cells (`fits`), and a door is three sixteenths of
/// one: read as its row it would be a wall open or shut, and a wolf could
/// never follow a player through a door somebody forgot to close -- which
/// is the whole of what an open door should cost. Open, the cell is passed
/// through with the boards along its side; shut, the cell is a wall, the
/// sixteenths in front of the boards included. Nothing here opens one.
fn stand_height(id: primitive_shared::types::BlockId) -> f32 {
    if primitive_shared::types::is_canopy(id) {
        return 1.0;
    }
    if primitive_shared::types::door_is_open(id) {
        return 0.0;
    }
    primitive_shared::types::collision_height(id)
}

/// The boxes of a step at `cell`, shaped by its neighbours as the player's
/// collider shapes it (`geometry::step_boxes`), or `None` for anything
/// else -- which an animal still meets as a whole cell `stand_height` tall.
///
/// Only steps, and not every shape `geometry` knows: an animal meets whole
/// cells on purpose (see `stand_height`), and a step is the one partial
/// block an animal is *meant* to walk on -- a flight of them is a way up,
/// and read as a cube each one stood a body on its riser over a tread with
/// half a block of air under it.
fn step_boxes_at(
    world: &dyn BlockWorld,
    block: primitive_shared::types::BlockId,
    (x, y, z): (i32, i32, i32),
) -> Option<primitive_shared::geometry::StepBoxes> {
    primitive_shared::types::is_step(block).then(|| {
        primitive_shared::geometry::step_boxes(block, |dx, dy, dz| {
            world.block(x + dx, y + dy, z + dz).unwrap_or(primitive_shared::types::BLOCK_AIR)
        })
    })
}

use primitive_shared::types::{
    can_grow_on, is_burning, is_liquid, is_lit_torch, BLOCK_GRASS, CHUNK_SIZE_Y,
};

use crate::logic::falling::BlockWorld;

mod woods;
pub use woods::Edit;
// Where it was struck, and what that does to it. See `wounds`.
mod wounds;
pub use wounds::{Pose, Wounds};
// **The squirrel, the turtle, the snakes and the ostrich**, each a few
// decisions over the shared body, for `woods`' reason: see each module's doc.
mod hoard;
mod ostrich;
mod snakes;
// **A fright from outside its own senses**: a shot herd-mate, an arrow
// landing beside it. See `fright`.
mod fright;
pub use fright::Startle;
pub(crate) use snakes::{Held, GRIP_HOLD};
use primitive_shared::horse;
use primitive_shared::husbandry;
use primitive_shared::youth;
use crate::logic::rng::Rng;

// The rest of the animals, a file each, by what they settle. They were
// one file of twelve thousand lines; they still share one namespace,
// because the rules lean on each other everywhere (a thought reads the
// senses, the senses read the body, the body reads the constants
// above): each module starts with `use super::*`, and this one
// glob-imports each back -- publicly where a module holds something
// public -- so `animals::Tended`, `animals::is_night` and the rest are
// where callers always found them. `herd` needs no import: it is all
// methods on `Animals`.
//
//   herd     -- `impl Animals`: making, stepping and striking the herd
//   keeping  -- kept animals, the horse and its rider, the herd file
//   mind     -- what one animal decides, and the senses it decides with
//   hunter   -- the wolf's pack and the boar's charge
//   motion   -- a body walking, steering, swimming, drowning, lying still
//   flight   -- the birds: the air, the nest, the gull
//   fish     -- the water's animals
//   woods, wounds, hoard, ostrich, snakes -- declared above, each its own note
mod fish;
mod flight;
mod herd;
mod hunter;
mod keeping;
mod mind;
mod motion;
pub use {keeping::*, mind::*};
use {fish::*, flight::*, hunter::*, motion::*};

const GRAVITY: f32 = -22.0;
const TERMINAL_VELOCITY: f32 = -30.0;

/// How fast `species` goes flat out when it means to: on its wings if it has
/// them (`Species::flight_speed`), on its legs if not. A bird does not run
/// from anything; it flies, and on the ground it runs only the few steps of a
/// take-off, which `TAKE_OFF_ACCEL` paces.
fn flat_out(species: Species) -> f32 {
    if species.flies() {
        species.flight_speed()
    } else {
        species.run_speed()
    }
}

/// **How steeply a bird with no reason to be up comes down**, as blocks of
/// height per block it flies across: a glide, about three to one, which is
/// what a grouse's bowed wings give it.
///
/// "Птицы падают." A fright that ended in mid-air handed the bird back to
/// `graze`, which knows nothing about air: the bird was set to wander, its
/// wings were drawn folded because only the three flying thoughts opened them
/// (`Animal::wings_open`), and it came down at whatever its speed allowed --
/// across at one in one (`STEEPEST_GLIDE`), a block and a half a second
/// slower every second as the minimum airspeed let go of it. Measured off
/// `probe_a_chased_bird`: two and a half blocks of folded bird in a second
/// and a quarter, a stone with feathers on. Now it glides down at this,
/// wings out, at its stall or faster, and touches down through the flare.
const LET_DOWN_SLOPE: f32 = 0.35;

/// How high an animal will climb without jumping, in blocks.
///
/// The same as a player's reach, and for the same reason: terrain is
/// full of single-block benches, and anything that has to path around
/// them spends its life walking into walls. Anything taller is a wall to
/// an animal, which is what makes a fenced-in pen possible without a
/// fence block existing.
const STEP_HEIGHT: f32 = 1.05;

/// The shortest way round from one angle to another, capped.
///
/// Shortest, which is the whole of it: an animal told to face the
/// opposite way must turn through a half circle in *some* direction and
/// not wind the long way round through five quarters of one, and an
/// animal at 359 degrees told to face 1 must move two degrees rather
/// than 358.
fn turn_towards(from: f32, to: f32, most: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    let delta = (to - from).rem_euclid(TAU);
    let delta = if delta > PI { delta - TAU } else { delta };
    // **Wrapped, not just turned.** `from` used to be carried forward
    // unwrapped -- every call added a small delta to whatever the
    // previous call returned, for as long as the animal lived. A yaw
    // that only ever turns toward fresh, bounded targets stays small in
    // practice, but an animal that keeps the same heading for a long
    // time (a wander that happens to bend the same way for minutes, or
    // a wolf that circles a kill) drives it past the point where an f32
    // can tell one radian from the next: past roughly eight hundred
    // thousand, adding `TURN_RATE * dt` stops changing the value by a
    // predictable amount and starts changing it by whatever the rounding
    // does, which reads as an animal that spins in place at a speed
    // nothing asked for. Wrapping the *result* into a single lap keeps
    // every future call working from a small number, so the error never
    // has anywhere to accumulate. See
    // `a_yaw_that_has_turned_the_same_way_for_a_long_time_does_not_lose_its_bearings`.
    (from + delta.clamp(-most, most)).rem_euclid(TAU)
}

/// How fast an animal turns, in radians per second.
///
/// About two hundred degrees a second: a quarter turn takes a fifth of a
/// second. Fast enough to look decisive, slow enough that a decision
/// which reverses the facing reads as the animal turning round rather
/// than as it being replaced by one pointing the other way.
const TURN_RATE: f32 = 3.5;

// ---- how a body on legs comes round ----
//
// **A turn used to be a rate switched on and off.** `TURN_RATE` was the
// whole of it: from not turning to two hundred degrees a second between one
// tick and the next, held at a run exactly as at a walk, and stopped dead
// on the new heading. Constant angular speed at constant speed is a
// perfect circle, and a body that starts and stops rotating without ever
// gathering or shedding it is a turret -- which is the owner's "the boar
// turns round on a perfect arc and strikes while turning like a robot,
// and the others do the same". Three things replace it (`motion::turn`):
//
// * **The turn is gathered and shed** (`GROUND_TURN_ACCEL`): angular speed
//   is something a body has, and it takes a moment to get and a moment to
//   lose. It comes onto the new heading easing off, on the profile that
//   stops it exactly there, rather than arriving at full rate and halting.
// * **The feet set the radius** (`GROUND_GRIP`): the faster it goes, the
//   wider it has to turn, and a body that is braking hard has spent its
//   grip on the braking and has none left to turn with -- so a boar that
//   has run past you stops first and comes round after, rather than
//   carrying its speed round an arc.
// * **It slows for a sharp turn** (`BRAKE_FROM`): a walker asked to go back
//   the way it came stops and turns where it stands; a runner checks to the
//   speed it can make the turn at.
//
// Rejected: **easing on the client.** The client already follows the sent
// yaw no faster than `entities::WHIRL`, and that hides a snap, but
// the arc is in the *path*, which the server owns -- a smoother picture of
// a body still steered like a turret is the same turret. Rejected too:
// **a path planner** (turn on the spot, then a straight line, always): it
// is what the boar wants after a charge and what a deer drifting across a
// meadow does not, and the three rules above give both from one body.

/// How fast a body on its feet gathers or sheds a turn, in radians a second
/// a second, for an animal of `nimbleness` one; scaled by it and by the
/// urgency of what it is doing (`motion::turn`).
///
/// Sixteen gets a deer (nimbleness 0.8) to its full walking turn in about a
/// fifth of a second and a hare well inside a tenth: quick enough that a
/// turn still reads as decided, slow enough that it reads as a body coming
/// round rather than a heading changing. A quarter turn takes a deer about
/// seven tenths of a second where it took a little over a half.
const GROUND_TURN_ACCEL: f32 = 16.0;

/// How hard a body's feet can push it sideways, in blocks per second per
/// second, for an animal of `nimbleness` one: the turn at speed `v` is at
/// most this over `v`, and what braking uses comes out of it first.
///
/// About one g (a block is a metre). A deer at its full run turns at about
/// a radian a second -- a circle six blocks across -- and at a walk as fast
/// as its body comes round. The old turn had the same deer pulling two and
/// a half times its own weight sideways at a full run, which is the arc
/// that looked drawn with compasses.
const GROUND_GRIP: f32 = 10.0;

/// How far off where it wants to go an animal can be before it eases off to
/// turn, in radians, and where the easing is complete (`BRAKE_FULL`).
///
/// About thirty-five degrees: a wander's bend, a herd's drift and a chase's
/// re-aim are all inside it and lose nothing. Past a right angle a walker has
/// stopped and is turning where it stands; a runner has checked to
/// `RUN_BRAKE_FLOOR` of its pace.
const BRAKE_FROM: f32 = 0.6;
const BRAKE_FULL: f32 = 1.6;

/// The share of its pace a running animal keeps through the sharpest turn.
///
/// Not nought: a deer bolting from a wolf that stopped dead to turn would be
/// a deer the wolf eats, and the hunt's margins are designed numbers (see
/// `TURN_COST`). A third is enough that its grip will carry the turn tight.
const RUN_BRAKE_FLOOR: f32 = 0.35;

/// How nearly a hostile animal has to be facing a person to land a blow, in
/// radians off its nose (`hunter::gore`) -- about twenty-six degrees,
/// against the sixty of `GORE_ARC`.
///
/// **A blow is aimed.** `GORE_ARC` alone let a boar that was swinging round
/// land its tusks as soon as the person was inside sixty degrees of its
/// nose: the gore came off the side of a turn, which is the owner's "it hits
/// while it is still turning". `GORE_ARC` still decides what *behind* is
/// (`Animal::exposed_back`), which is a question about the back and not
/// about the tusks.
const STRIKE_AIM: f32 = 0.45;

/// ...and how slowly it has to be turning, in radians a second: settled on
/// the person, not passing across them.
const STRIKE_SETTLED: f32 = 1.0;

/// How fast it climbs one, in blocks per second.
///
/// **A step used to be instant** -- the whole block, in the tick the
/// animal met it -- and at twenty ticks a second with a client
/// interpolating between them, that is not a step, it is a deer
/// appearing a metre higher up. Four blocks a second spreads a full
/// block over about a fifth of a second, which reads as scrambling up.
///
/// It is deliberately faster than gravity is at that height, or an
/// animal would spend the climb falling back down it.
const CLIMB_SPEED: f32 = 4.0;

/// How long a climb up a step takes, in seconds, with gravity pulling on it
/// every tick: the block at `CLIMB_SPEED` less a tick's fall. What `walk`
/// looks ahead by to start one before the riser is reached.
const CLIMB_SECONDS: f32 = 0.4;

/// How far a head has to reach past the footprint before it is asked about
/// (`nose_in_a_wall`), in blocks: a hare's or a frog's is inside its own
/// collider to all intents, and asking would cost a box test for nothing.
const NOSE_SHORT: f32 = 0.2;

/// How often an animal reconsiders what it is doing, in seconds.
///
/// Once a second, not once a tick. The whole cost of the mind is paid
/// here, and a deer that re-derives its opinion of the world twenty
/// times a second is nineteen wasted opinions -- and, visibly, a deer
/// that jitters between two decisions instead of committing to one.
const THINK_INTERVAL: f32 = 1.0;

/// How far apart two animals of a kind still count as together, in
/// blocks.
///
/// Twelve, which is about as far as one deer is visible to another
/// across a meadow and comfortably inside the distance a player can see
/// both of them at once -- a herd that only forms at forty blocks is a
/// herd nobody ever sees form.
const HERD_RADIUS: f32 = 12.0;

/// How close to the middle of its herd an animal is content, in blocks.
///
/// Inside this it wanders as it likes; outside it drifts back. Five,
/// so a herd is a loose scatter of animals in the same field rather
/// than a stack of them standing on one another -- the failure mode of
/// making this small is not a herd, it is a heap.
const HERD_COMFORT: f32 = 5.0;

/// How far a bolting animal's panic carries to its own kind, in blocks.
///
/// **The whole reason a herd is worth having.** One deer sees the
/// player, and the field empties: the others never saw anything, they
/// saw the first one leave. It is shorter than `HERD_RADIUS`, so a herd
/// scatters from the middle outward rather than every animal in it
/// starting at once.
const ALARM_RADIUS: f32 = 9.0;

/// How far ahead an animal looks before committing to a heading, in
/// blocks.
///
/// Three, which at a run is about half a second: far enough to see the
/// cliff or the lake it was about to bolt into, near enough that the
/// probe is a handful of block lookups rather than a pathfinder. See
/// `open_heading`.
const LOOK_AHEAD: f32 = 3.0;

/// The headings an animal will settle for, either side of the one it
/// wants, in radians.
///
/// Nearest first, and it gives up at a right angle: past that it is no
/// longer running away from anything, and an animal that would rather
/// run *toward* the player than into a wall is worse than one that is
/// cornered. Being cornered is a real outcome here.
const SWERVES: [f32; 4] = [0.45, 0.9, 1.25, 1.57];

/// How soon an animal that walked into something reconsiders, in
/// seconds.
///
/// A third, because the alternative is what it used to do: the collision
/// zeroes the velocity, and the animal then stands with its nose against
/// the rock until its next scheduled thought -- which, in the middle of
/// a bolt, is two and a half seconds of a deer pressed against a wall
/// while a player walks up to it.
const BLOCKED_RETHINK: f32 = 0.33;

/// Below this fraction of its health, an animal stops fighting.
///
/// A third. What it buys is the end of the one thing a boar did that
/// nothing alive does: fight to the death, every time, whatever it
/// costs. A wounded one breaks off and runs, which turns the fight into
/// something a player can *win* rather than merely survive -- and turns
/// the last of it into a chase, which is the same verb the rest of the
/// hunting in this world uses.
const BREAKS_OFF_BELOW: f32 = 0.34;

/// How hard a landed blow shoves an animal, in blocks per second.
///
/// Enough to be seen and not enough to move it out of reach: a boar
/// knocked a metre back is a boar you have to step toward again, which
/// is a fight rather than a queue. It is applied to the velocity rather
/// than to the position, so the collider still decides where it ends up
/// -- a shove must not put anything inside a wall.
const KNOCKBACK: f32 = 3.5;

/// How long a bolt lasts before an animal looks up again.
///
/// The hare's whole design: it is faster than a sprinting player and it
/// stops. Without the stop it is uncatchable and therefore pointless;
/// with it, catching one is cutting it off rather than outrunning it.
const FLEE_SECONDS: f32 = 2.5;

/// How close a boar has to be to land a blow, in blocks.
const GORE_RANGE: f32 = 1.8;

/// ...and how nearly in front of it the player has to be, as the cosine
/// of the angle off its nose.
///
/// A half is sixty degrees either side: wide enough that a boar does not
/// have to be aimed like a rifle, narrow enough that standing behind one
/// is standing behind it.
///
/// **What a hunter's bite on its quarry and the backstab still read.** A
/// blow on a person is narrower now (`STRIKE_AIM`); the bite on a running
/// deer is not, because that is a snap at whatever flank is in reach and
/// the hunt's margins were tuned with it.
const GORE_ARC: f32 = 0.5;

/// ...and how long between blows.
///
/// Two seconds, so a player caught by one is losing health steadily
/// rather than instantly -- long enough to decide to run, which is the
/// decision a boar exists to force.
const GORE_INTERVAL: f32 = 2.0;

/// How long the red flash on a struck animal lasts, in seconds.
const HURT_SECONDS: f32 = 0.4;

/// How far a head turns off the body at the most, in radians: a little over
/// sixty degrees. See `Animal::glance`.
const GLANCE_MOST: f32 = 1.1;

/// How much of the turn still to make the head is already round by, and the
/// most it leads by, in radians (`Animal::glance`). Two thirds, out to a
/// little over thirty degrees: ahead of the body enough to read, and not so
/// far that a deer pivoting looks back over its own shoulder.
const HEAD_LEAD: f32 = 0.66;
const HEAD_LEAD_MOST: f32 = 0.55;

/// How long a killed animal takes to go down, in seconds: the time between
/// the blow and the carcass.
///
/// **The body is kept for this long, and it has to be.** A killed deer used to
/// be removed in the tick that killed it and a carcass block written into the
/// cell under it -- so on screen a running animal became a block lying on its
/// side between two frames, which reads as the game swapping one thing for
/// another rather than as anything dying. Kept as an entity for a little
/// under a second (`Animals::falling`), still carried by its last shove and by
/// gravity, with `Attitude::Dying` on the wire so every client rolls it over
/// (`animal_model::Motion::fallen`); and *then* the carcass is laid, in the
/// cell the body came to rest in rather than the one it was struck in.
///
/// Under a second, because it is a moment and not a scene: long enough for
/// the roll to read, short enough that a player walking up to their kill
/// never has to wait for it.
pub const FALL_SECONDS: f32 = primitive_shared::protocol::DEATH_FALL_SECONDS;

/// How fast a falling body's last shove bleeds off, a second: a knocked-down
/// deer slides a little and stops, rather than skating to where its run was
/// taking it.
const FALL_DRAG: f32 = 6.0;

/// How long one charge runs for: the ends of the range it is rolled in.
///
/// Under two seconds, which at a boar's speed is about nine metres --
/// far enough to cross the distance it starts one at, short enough that
/// a player who steps aside is out of it rather than merely delaying it.
const CHARGE_SECONDS: (f32, f32) = (1.2, 1.8);

/// ...and how long it stands blown afterwards.
///
/// The window the whole fight happens in: this is when you hit it. A
/// boar with no recovery is a boar you can only run from.
const RECOVER_SECONDS: (f32, f32) = (0.9, 1.6);

/// How long a hostile animal flinches for after a blow.
///
/// A third of a second: long enough to read as a flinch, short enough
/// that the boar is coming back before the player has finished
/// congratulating themselves. Everything that runs uses `FLEE_SECONDS`
/// instead, which is a bolt rather than a flinch.
const FLINCH_SECONDS: f32 = 0.35;

/// How nearly a charging animal has to be facing its target before it
/// runs, in radians.
///
/// A quarter of a radian is about fifteen degrees. See the wind-up in
/// `walk` for what it is for.
const CHARGE_AIM: f32 = 0.25;

/// How far past its target a charge is aimed, in blocks.
const CHARGE_OVERSHOOT: f32 = 3.0;

/// How quickly an animal reaches the speed it is asking for, per second.
///
/// Three, so a charge takes about a third of a second to wind up and as
/// long again to bleed off. That delay is what a sidestep is spent
/// against.
const ACCELERATION: f32 = 3.0;

/// How much of a running body's speed goes into turning it across its own
/// momentum, at a quarter turn off.
///
/// A third, and not more: the number is bounded above by the hunt. A deer
/// flees in bursts that bend round cover (`escape_heading`) and a wolf chases
/// by re-aiming every tick, so the cost is paid more often by the animal
/// running away than by the one behind it -- push it past a third and a wolf
/// catches everything, which is the opposite of the failure it was added to
/// fix. Held by `a_running_animal_that_turns_hard_loses_speed_doing_it` and by
/// the hunt tests either side of it.
const TURN_COST: f32 = 0.33;

/// How quick a body is: how fast it comes round, and how fast it gets going.
///
/// From its width, because width is the cheapest honest stand-in for how much
/// of the animal there is -- a hare is a third of a block across and a bear
/// is most of one, and the mass goes as the cube of that. Clamped at both
/// ends: below eight tenths a bear is a barge nobody can escape by walking
/// away from, and above one and four fifths a hare is a mosquito.
///
/// Rejected: **a table per species**, which is the same eleven numbers
/// written down where they can go stale against the sizes they describe.
/// Rejected too: **deriving it from the mass** -- `Species` has no mass, and
/// inventing one to feed a steering coefficient is a second body model.
fn nimbleness(species: Species) -> f32 {
    // **A sidler turns as fast as it likes, and its width is beside the
    // point.** Everything else here has to swing a body round to go a new
    // way, which is why the number is read off how wide that body is; a crab
    // is already pointing every way at once (`Species::sidles`), so the
    // question does not apply to it. Without this the widest animal in the
    // world would have been the slowest to change its mind, which is the
    // opposite of what a crab on a beach does -- and what a player would
    // have seen is a thing that took half a second to decide which rock to
    // go under, standing still in a hand's reach.
    if species.sidles() {
        return 1.8;
    }
    (0.6 / species.width()).clamp(0.8, 1.8)
}

/// Below this, in blocks per second, a stopping animal is stopped.
///
/// The exponential decay in `walk` never reaches zero on its own. Half a
/// block a second is under a tenth of a walk and well below anything a
/// player could see as motion -- but it is *not* below what the client's
/// walk cycle can see, which is why this is here rather than being left
/// as a rounding detail.
const STANDING_STILL: f32 = 0.5;

/// How much of that it has in the air. A quarter: an animal that steers
/// freely while falling is a helicopter.
const AIR_CONTROL: f32 = 0.25;

/// How far an animal will step down without minding, in blocks.
///
/// Three, which is exactly the drop a *player* takes for free. An animal
/// that refused to walk down anything a player walks down would pen
/// itself into the terrain.
const SAFE_STEP_DOWN: f32 = 3.0;

/// Upward pull on a body in water, and the fastest it rises.
///
/// None of the three swims. What this buys is that they do not drown
/// standing up either: an animal that falls in floats back to the
/// surface and walks out, instead of sinking to the bed and pacing about
/// down there where nobody can see it.
const BUOYANCY: f32 = 26.0;
const SWIM_RISE: f32 = 2.2;

/// How hard a floating body is drawn back to its float line -- its middle on
/// the water's drawn surface (`float_line`) -- in blocks a second of rise for
/// every block it is off it.
///
/// **The water used to be a switch**, and a floating body was a bang-bang
/// oscillator: `BUOYANCY` while its middle was in a liquid cell, gravity (or
/// a bird's landing sink) the tick it was not. So nothing ever floated -- a
/// duck on a still pond bounced four tenths of a block at nearly two beats a
/// second, and every bounce took it out of `afloat` for a few ticks, so what
/// it sent the client flickered between `Swimming` and whatever it had been
/// thinking. That is the "утки дёргаются" the owner saw, and it was there
/// before anybody walked up to the pond.
///
/// Now it is a rise *toward a line*: the further under, the faster up, and
/// the same pull through the line and down onto it from above, so it comes
/// to rest rather than through. The gain is held under `BUOYANCY / SWIM_RISE`
/// (about twelve): above that the pull cannot slow a body arriving at the
/// line at `SWIM_RISE` in time, and it overshoots out of the water again.
///
/// **On the drawn surface and not on the cell's top**, which is what keeps
/// the middle "in the water" at rest: that is asked of the cell the middle is
/// in, and an open surface is drawn a twelfth under the top of its cell
/// (`fluid::SURFACE_DROP`). Under ice it is not, and `walk` holds the middle
/// inside the cell there by hand. A tenth of a block under it was tried
/// first and sat a duck in the water to its back, a bird drawn wading.
const FLOAT_GAIN: f32 = 6.0;
/// How far over the surface a floating body's top is held at the least, in
/// blocks: past the hair `suffocate` takes off the top before it asks
/// whether the head is under, so floating is never drowning.
const FLOAT_HEAD: f32 = 0.08;

/// What fraction of its speed an animal keeps while it is in water.
///
/// A third. An animal that wandered in anyway -- or was driven in --
/// should visibly struggle to get out rather than skating across the
/// surface at a run, which is what it did when buoyancy was the only
/// thing water changed.
const WADE_SPEED: f32 = 0.35;

// ---- thirst, the water's edge, and the way out of it ----
//
// Water used to be one thing to an animal: a wall it stopped at (see
// `footing`) and, if it ever got in, a fluid that pushed it upward
// (`BUOYANCY`). Both are still true and both were half the story. An
// animal has a *reason* to walk to a lake and a *reason* to get out of
// one, and neither existed: a herd grazed past a river for an hour
// without ever looking at it, and one that was driven in milled about
// in the shallows until the player lost interest.

/// How long an animal goes before it wants a drink, in seconds.
///
/// Two minutes of play at a standstill, and a good deal less if it has
/// been running (`RUNNING_THIRST`). Long enough that drinking is
/// something a player notices a herd doing rather than something the
/// herd is always doing -- at thirty seconds every animal in sight
/// would be walking to water at any given moment, and the meadow would
/// read as a queue at a trough. Short enough that a river bank is a
/// place worth waiting at, which is the whole point of the mechanic:
/// it tells a hunter *where the animals will be*.
const THIRSTY_AT: f32 = 120.0;

/// How much faster thirst grows while an animal is actually running.
///
/// Three times. What this buys is the one interesting interaction the
/// mechanic has: a herd that has been chased across a meadow goes to
/// water sooner than one nobody bothered, so the hunter who failed the
/// first stalk knows where to be for the second.
const RUNNING_THIRST: f32 = 3.0;

/// How fast drinking puts thirst back, in seconds of thirst per second.
///
/// Forty, so a full drink is three seconds and change from the
/// threshold. Counted rather than cleared on arrival on purpose: an
/// animal startled off the water halfway through has had *half* a
/// drink and comes back for the rest, which is what makes standing
/// between a herd and the river work at all.
const SLAKED_PER_SECOND: f32 = 40.0;

/// The longest thirst an animal accumulates, as a multiple of
/// `THIRSTY_AT`.
///
/// Twice. Without a cap an animal penned away from water for ten
/// minutes arrives with six hundred seconds of thirst and stands at the
/// edge drinking for a quarter of a minute, which reads as a stuck
/// animal rather than a thirsty one.
const THIRST_CAP: f32 = THIRSTY_AT * 2.0;

/// How long one pull at the water lasts, in seconds.
///
/// **A pull, not the whole drink.** It was the whole drink -- three and a
/// half to five and a half seconds of head-down with no thought in between --
/// and that is exactly as long as the animal could not look up for. A thought
/// is what reads `Neighbours::threat`, so a deer at the bank did not know a
/// wolf existed until its drink was over; what a player saw was a deer a wolf
/// walked the length of a meadow up to and bit, with the deer's nose in the
/// water throughout. `a_thirsty_animal_runs_from_a_wolf_rather_than_finishing_its_drink`
/// was passing on the timing of one seed.
///
/// A second or so is a mouthful, and the drink goes on across as many of them
/// as the thirst needs: `graze` walks straight back into `Mind::Drink` while
/// there is thirst left and the water is still in reach, so what changes is
/// not how long the animal stands there -- `SLAKED_PER_SECOND` and the thirst
/// decide that -- but that its head comes up between gulps. Which is what an
/// animal at a waterhole does, and the same shape the feeding bout has.
const DRINK_SECONDS: (f32, f32) = (0.8, 1.4);

/// How near the water an animal has to be to be drinking from it, in
/// blocks, measured to the middle of the water cell.
///
/// One and a half, which is a body's length short of the edge: the
/// animal stands on the bank with its nose over the water. Nearer and
/// the approach would have to end *inside* the cell it is aiming at,
/// which `walk` refuses to walk into (and rightly -- see the liquid
/// check there), so the animal would circle the pond it means to drink
/// from for ever.
const DRINK_REACH: f32 = 1.5;

/// How far a thirsty animal looks for water, in blocks.
///
/// Twelve: about a deer's awareness, so the water an animal goes to is
/// water it could plausibly have known was there. Further and a thirsty
/// herd sets off on a cross-country march to a lake the player never
/// saw, which reads as animals leaving rather than animals drinking.
const WATER_RANGE: f32 = 12.0;

/// How often one animal may pay for a water search, in seconds.
///
/// **This is the whole cost argument for the mechanic.** The search is
/// twelve spokes sampled every block and a half out to `WATER_RANGE`
/// -- ninety-six columns of three lookups, so about three hundred block
/// reads, the same order as `lit_fire_near` -- and it is paid only by
/// an animal that is *already thirsty* and has no water in mind, at
/// most once every four seconds. At the cap of a hundred and twenty
/// animals, all of them thirsty at once, that is thirty scans a second:
/// nine thousand block reads, against the six hundred and ninety
/// thousand a scan on every tick for every animal would have cost. A
/// lake scan per animal per tick was never affordable and this is why
/// there is a timer rather than a flag.
const WATER_SCAN_INTERVAL: f32 = 4.0;

/// How far an animal that has ended up in water looks for a way out, in
/// blocks.
///
/// Eight, and shorter than `WATER_RANGE` because the question is
/// different: the nearest dry ground, not the nicest. An animal in the
/// middle of an ocean finds nothing and goes on floating, which is the
/// honest answer -- nothing here swims.
const SHORE_RANGE: f32 = 8.0;

/// What fraction of its run a blown animal has left.
///
/// Three fifths. Two numbers decide it. A blown deer has to be
/// *catchable* -- three and three quarters against a player's walk of
/// five and a half, so the chase that went on long enough ends with the
/// player closing rather than with a deer that is merely slower. And it
/// has to stay above `COMMITTED_FRACTION`, or a blown boar would never
/// count as committed to its own charge: the turn cap would come off
/// mid-run and the overshoot that ends a burst would stop firing, so a
/// tired boar would quietly become the homing missile the charge was
/// rebuilt to stop being.
const BLOWN_SPEED: f32 = 0.6;

/// How fast wind comes back, in seconds of run per second of not
/// running.
///
/// Half. An animal that recovers as fast as it spends can chase in
/// alternate bursts for ever, which is a chase with no end in it; at a
/// half a wolf that has run its dinner down and lost it has to spend
/// twice as long walking before it can try that again.
const STAMINA_RECOVERS: f32 = 0.5;

/// How far from a player an animal may appear.
///
/// Beyond the near distance so nothing pops into existence in front of
/// somebody, inside the interest radius so it is replicated the moment
/// it exists rather than wandering unseen.
///
/// **Pushed out from twenty-four when the animals were made rare.** The
/// two go together and the reason is what a player sees rather than what
/// the numbers are: at twenty-four blocks a fresh deer is inside the
/// distance you can pick one out at, so a rationed world would have
/// spent its ration arriving in plain view -- three animals a player
/// watched appear. Thirty-six is past that, and seventy-two is still
/// well inside `DESPAWN_DISTANCE`, so nothing is spawned only to be
/// forgotten a few seconds later. What this buys is that the three
/// animals a player is allowed were *already there* when they walked
/// over the rise, which is the whole of what makes one an encounter.
const SPAWN_MIN: f32 = 36.0;
const SPAWN_MAX: f32 = 72.0;

/// The country a world that cannot say which biome it is gets taken for.
///
/// **A temperate meadow**, because that is what every such world has always
/// spawned: the test meadows, and any host a mod builds on `BlockWorld`
/// without a generator behind it. Taking "cannot say" as "anywhere" would
/// put lions in all of them; taking it as "nowhere" would empty them.
const UNKNOWN_COUNTRY: primitive_shared::worldgen::Biome = primitive_shared::worldgen::Biome::Plains;

/// How far from the first of a group the rest of it stands.
///
/// Close enough that they can see each other -- the alarm that makes a
/// herd a herd reaches about this far (see `Neighbours`) -- and far
/// enough that they read as several animals rather than as one animal
/// drawn four times.
const GROUP_SPREAD: f32 = 6.0;

/// How often a flock of ostriches spawned in the spring or the summer has a
/// nest with it: most of the time, so that a savanna in the breeding months
/// has eggs in it to be found, and not always, so that a flock is still a
/// flock and not a nest with legs.
const OSTRICH_NESTS: f32 = 0.7;

/// How often the spawner tries at all, in seconds.
///
/// Every twelve seconds rather than every tick, and it was every four.
///
/// **This is the number that decides whether an animal is an event.**
/// The cap (`MAX_ANIMALS_PER_PLAYER`) says how many may stand near a
/// player at once; this says how quickly the world refills the one that
/// was just eaten. At four seconds a hunter who took a deer had another
/// group within half a minute, so the cap read as a queue rather than as
/// scarcity -- rarity you can wait out is not rarity. At twelve, a
/// cleared valley stays cleared for a few minutes, and going *somewhere
/// else* is the answer to having hunted here.
///
/// It is not longer than that because an attempt is not a spawn: it
/// fails on unloaded ground, on rock, on a bear that wanted a wood and
/// found a meadow. Twelve seconds of failures in a stony place is
/// already several minutes of nothing, and a player who has walked into
/// a valley should not have to camp it before it has anything alive in
/// it.
///
/// Left at twelve when the allowance went up to five
/// (`MAX_ANIMALS_PER_PLAYER`): the world was too empty because too few
/// animals were allowed at once, not because the empty ones refilled
/// slowly, and a hunted valley staying hunted is the half of rarity that
/// was right.
///
/// Eight since the allowance went to eight (`MAX_ANIMALS_PER_PLAYER`),
/// on the owner's «животных сделай чаще»: at twelve the larger allowance
/// took a quarter of an hour to fill around a player who kept moving.
const SPAWN_INTERVAL: f32 = 8.0;

// ---- cover, memory, the pack and the charge ----
//
// The numbers behind the four behaviours the module doc lists last.
// Each is a distance or a time a player can *feel*, and each doc says
// which way it fails if it is moved.

/// How far a fleeing animal looks for somewhere to hide, in blocks.
///
/// Sixteen: a bit further than a deer notices a person, so a deer
/// startled at the edge of a meadow can see the wood on the far side of
/// it. Much further and every bolt is a cross-country run to a forest
/// the player never saw; much nearer and cover is only ever a thing the
/// deer was already standing in.
const COVER_RANGE: f32 = 16.0;

/// How near a remembered patch of cover an animal has to be to count as
/// having reached it, in blocks.
///
/// Once there it is *in* the trees, and the next bolt looks for the next
/// trees rather than steering at the trunk it is standing beside --
/// which is what a deer did in the first version: it arrived, aimed at
/// the same column again, and ran into it.
const COVER_REACHED: f32 = 1.5;

/// How long a fleeing animal has to be out of the threat's sight before
/// it stops running, in seconds.
///
/// Three. A deer that relaxed the instant a trunk passed between it and
/// you would stop every time you blinked, and one that needed thirty
/// seconds would be out of your awareness long before it mattered. Three
/// is about a burst and a bit -- long enough that a player who keeps
/// coming through the trees keeps the deer moving, short enough that
/// one who stops at the edge of the wood gets a deer that stops too.
const HIDDEN_SECONDS: f32 = 3.0;

/// How often a fleeing animal checks whether it can still be seen, in
/// ticks.
///
/// Every tenth tick, so a line-of-sight ray -- a couple of dozen block
/// lookups -- is paid twice a second per *fleeing* animal and never for
/// a grazing one. Once a tick would be twenty rays a second per animal
/// for a fact that changes at the pace a person walks. The count is
/// staggered by id (see `spawn`) so a herd that bolts together does not
/// all look on the same tick.
const LOOK_EVERY: u8 = 10;

/// How far off the flight line a hare's burst is aimed, in radians,
/// alternating sides every burst.
///
/// About thirty-five degrees. The hare's whole design is that it cannot
/// be run down and it stops; what this adds is that where it *goes* is
/// not the straight line a player can pre-aim down. Wider and the
/// zig-zag costs it enough ground that a sprinting player closes on it
/// anyway, which would take away the one thing the animal is.
const HARE_DODGE: f32 = 0.6;

/// How long an animal remembers a place it was hurt, in seconds.
///
/// Five minutes of play. Long enough that a hunter who stands in one
/// spot and takes one deer after another finds the meadow empty, short
/// enough that the meadow is a meadow again by the time they come back
/// with the second hide cured. Struck twice in the same place, the
/// memory is held twice as long -- see `Animal::remember_danger`.
const DANGER_MEMORY: f32 = 300.0;

/// How near a remembered danger a grazing animal will not stay, in
/// blocks.
///
/// Ten, which is about a herd's width: inside it the animal walks out,
/// and the herd-centre pull (see `graze`) then brings the rest after it.
/// Smaller and the herd shuffles one step sideways and carries on being
/// shot at; larger and one strike clears a whole valley, which is a
/// hunter who cannot hunt.
const DANGER_RADIUS: f32 = 10.0;

/// Two blows nearer together than this, in blocks, are the *same*
/// place, and the second lengthens the memory rather than adding one.
const SAME_PLACE: f32 = 6.0;

/// How many places one animal keeps in mind.
///
/// Four, and the freshest win. It is a `Vec` so that an animal nobody
/// has ever hit -- nearly all of them -- carries a null pointer and not
/// an array; the cap is what keeps a long fight from growing it.
const DANGERS_REMEMBERED: usize = 4;

/// How near a lit fire a wolf will not come after dark, in blocks.
///
/// Five. Inside a campfire's own light; outside it a pack still stands
/// in the dark and watches, which is the thing a fire at night is *for*:
/// not safety, but a circle you can see the edge of. Held torches count
/// through `Animals::carrying_fire`, so walking home is walking a circle
/// of five blocks through the wood.
const FIRE_RADIUS: f32 = 5.0;

/// Where a night hunter that has come to a fire waits: the ring it walks
/// round the fire, in blocks from it.
///
/// **Three past the circle it will not enter**, which is about where a
/// campfire's light has fallen off to a glow: near enough that a player at
/// the fire sees shapes moving at the edge of it, far enough that the
/// shapes are never inside a spear's reach of somebody sitting by the
/// flames. It used to stand wherever it happened to notice the camp from --
/// thirty blocks off, in the dark, where nobody could see it -- and a pack
/// that is kept at bay and never seen is not a pack at all, it is a rule.
/// Now it comes to the edge and circles, which is the picture: the fire, and
/// the dark round it with something walking in it.
const FIRE_EDGE: f32 = FIRE_RADIUS + 3.0;

/// The share of its thoughts at the edge of a fire that a hunter spends
/// stopped and looking in, rather than walking the ring. A third: enough
/// that a player at the fire catches one standing and staring, not so much
/// that the ring stops moving.
const FIRE_EDGE_PAUSE: f32 = 0.3;

/// How much further a person beside a lit fire is seen after dark than a
/// person on a walk by day.
///
/// **Two: a fire is the brightest thing in the night**, brighter than the
/// torch in a hand (`TORCH_AT_NIGHT`, 1.3), and it does not move with you.
/// A player sitting still by a campfire is seen by a wolf from about
/// twenty blocks (its eighteen, times two, times a stand's 0.6) against
/// about five in the dark with no fire at all (times `DARKNESS`). **That is
/// the price of the fire and the whole of the decision it makes**: lit, the
/// night knows where you are and comes to look, and cannot come in; dark,
/// you are nearly invisible and nothing keeps anything off you.
const FIRE_SEEN_AT_NIGHT: f32 = 2.0;

/// How often, in seconds, whether a player is sitting by a fire is looked
/// at again. The look is `lit_fire_near`'s disc -- a few hundred block
/// reads -- and a fire does not light or go out twenty times a second, so
/// a second's staleness costs nothing a player could notice.
const FIRE_LOOK_EVERY: f32 = 1.0;

/// How far from a bed the pack that finds a sleeper is put down, in blocks.
///
/// **Two seconds of a wolf's run.** They come in at once (`FOUND_GRUDGE`),
/// so the distance *is* the warning: at ten to twelve blocks and a run of
/// six a second, the waking player has about the time it takes to read the
/// notice, stand, and choose -- the torch in the hand, the spear, a wall at
/// the back. Put down in a bite, the waking would be the death; put down at
/// twenty, it would be a howl nobody had to answer.
const SLEEPER_FOUND_DISTANCE: (f32, f32) = (10.0, 12.0);

/// How long the pack that finds a sleeper comes on regardless, in seconds.
///
/// **They came for somebody, and they know where.** Without it the pair was
/// put down at ten blocks from a person standing still in the dark -- whom
/// a wolf sees at five (`DARKNESS`) -- and half the time they lost the
/// player they had just found and wandered off grazing: a night that woke
/// you for nothing. With it they come in as a wolf that has been struck
/// comes in (`angry_for`, which reaches past noticing), and it runs out:
/// twelve seconds is the run-in and a bite or two, and after that the pair
/// is an ordinary pack with the ordinary rules -- a player who broke away
/// and kept moving has lost them. **A fire still wins**: the fire rule in
/// `think_hunter` is asked before any grudge, so a torch lit in the first
/// second of waking is the circle they stop at.
const FOUND_GRUDGE: f32 = 12.0;

/// The radius the second wolf circles at while it works round to the
/// far side of you, in blocks.
///
/// Five: inside its own provoking range, so it is committed, and outside
/// a bite, so it is not a bite yet. See `flank`.
///
/// **The ring is not what the wolf's first leg holds to**, and it is
/// worth knowing which way that fails. A circling wolf begins pointing
/// wherever it happened to be pointing and turns onto its aim while it
/// is already accelerating, so the ground it covers before it is
/// actually on the arc is drift straight across the circle -- and that
/// drift is a fraction of its run. Widening this does not buy it back
/// (tried at five and a half: the dip moved by a tenth of a block,
/// because the drift is set by the turn and not by the radius). What
/// bounds it is the wolf's own bite range, which the first leg stays a
/// body clear of; `the_second_wolf_comes_from_the_other_side` states it
/// that way rather than as a fraction of this number.
const CIRCLE_RADIUS: f32 = 5.0;

/// How nearly opposite its packmate a circling wolf has to be before it
/// comes in, in radians.
///
/// Half a radian is about thirty degrees off exactly behind you -- close
/// enough that facing one wolf has the other out of the corner of your
/// eye, loose enough that it does not orbit for ever chasing a mate that
/// keeps moving.
const FLANK_TOLERANCE: f32 = 0.5;

/// Below this fraction of its health a wolf stops closing and shadows.
///
/// A half, which is above the third at which everything else breaks
/// off, because a wolf that is losing does not leave: it falls back and
/// waits for you to bleed, be tired, or turn your back. See `shadow`.
const WOLF_SHADOWS_BELOW: f32 = 0.5;

/// How far off a wounded wolf keeps while it shadows, in blocks.
///
/// Twelve: inside its awareness so it never loses you, outside a
/// spear's throw so you cannot finish it, and near enough to be seen
/// at the edge of a torch's light, which is the point.
const SHADOW_DISTANCE: f32 = 12.0;

/// How fast an animal that is already *at speed* in a charge can turn,
/// in radians per second.
///
/// About thirty-five degrees a second, against two hundred for anything
/// on its feet. A charge used to be aimed at a point and then steered
/// toward that point at the ordinary rate, which is nearly straight but
/// not quite: a boar that ran past you turned back within half a second.
/// This is the rest of the commitment -- once running, it goes where it
/// is pointed, and a sidestep at the last moment is a clean miss with a
/// second of the boar's back to look at. The wind-up before the run is
/// not capped (see `walk`), or the boar could never aim in the first
/// place.
const CHARGE_TURN_RATE: f32 = 0.6;

/// How much of its run speed a charging animal has to be doing before
/// it counts as committed and the turn cap applies.
const COMMITTED_FRACTION: f32 = 0.5;

/// How much harder a blow lands on a hostile animal's back while it is
/// turning round -- the second after a charge has passed you.
///
/// Half again. The sidestep is the skill, and this is what it pays: a
/// player who reads the charge gets the boar's flank and a better blow;
/// one who stands and swings gets the tusks. See `Animal::exposed_back`.
const BACKSTAB: f32 = 1.5;

// ---- the senses: what a person is doing, and how far off it tells ----
//
// **Awareness used to be a radius.** A deer noticed a person at twelve
// blocks if a ray reached them, and a wolf at eighteen whether or not
// anything did -- so a player standing still in the grass at dusk and one
// sprinting across the meadow at noon were the same fact to every animal
// alive, and the stalk was a line of sight and nothing else. The numbers
// below are what replaced it; the species' own numbers are in the shared
// crate (`Species::awareness`, `hearing`, `nose`, `view_cone`), and the
// arithmetic that combines them is `perceive`.
//
// Three shapes were weighed:
//
// * **A single radius scaled by the player's speed.** Cheap, and it fixes
//   the sprint -- but it has no *direction*: a person behind a wall would be
//   noticed exactly as one in the open, a wind would mean nothing, and the
//   deer grazing with its back to you would see you as well as one looking
//   at you. Every choice a hunter makes about *where* would still be
//   invisible.
// * **A stimulus field** -- noise and scent spread through the blocks by a
//   flood fill, the way light is. Right in principle and absurd in cost: a
//   flood per player per tick for a question sixty animals ask once a
//   second.
// * **Three senses with three reaches, each answered by a different
//   choice**, which is what is here. Hearing is distance only (through
//   leaves, round corners) and scales with what the person is doing;
//   sight needs a ray, a cone and light; scent needs the wind. The ray is
//   the only expensive part, so it is cast last, only when the cheap senses
//   have not already answered, and against a per-tick budget
//   (`RAYS_PER_TICK`).

/// How the person is moving, as an ear and an eye take it.
///
/// **Read off where they are, not off a flag they send.** The server
/// already has every player's position every tick; the gait is how far it
/// moved over the last `GAIT_WINDOW`, which is a fact a client cannot leave
/// unset. The quietest a person can be is *slow* -- a thumb eased onto the
/// stick, stop-start steps, or the crouch key, whose third of a walk is
/// always a creep (`geometry::CROUCH_SPEED_SHARE`) -- and still, which is
/// quieter than slow and easier to see. A crouch is quieter again, but that
/// is the posture's (`PlayerSign::low`), not the gait's: the pace is read off
/// the positions, the bent back off the flag the anticheat bills.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gait {
    Still,
    Creeping,
    Walking,
    Running,
}

impl Gait {
    /// From a speed over the ground, in blocks a second.
    ///
    /// The lines sit between the speeds a player actually has: under
    /// `CREEPING_BELOW` is a stalk, the walk is 4.3 and the sprint 6.45
    /// (`animals::NOMINAL_SPRINT_SPEED`), and `RUNNING_ABOVE` splits them.
    pub fn of_speed(speed: f32) -> Gait {
        if speed < STILL_BELOW {
            Gait::Still
        } else if speed < CREEPING_BELOW {
            Gait::Creeping
        } else if speed <= RUNNING_ABOVE {
            Gait::Walking
        } else {
            Gait::Running
        }
    }

    /// How far a person moving like this carries, as a share of a walk.
    ///
    /// **A sprint is twice a walk and a creep under a third of one**, and
    /// the ratio is the mechanic --
    /// `a_running_player_is_noticed_at_more_than_twice_the_distance_of_a_creeping_one`.
    /// Standing still makes no sound at all, which is why the way to get
    /// near a deer that has lifted its head is to stop.
    fn loudness(self) -> f32 {
        match self {
            Gait::Still => 0.0,
            Gait::Creeping => 0.3,
            Gait::Walking => 1.0,
            Gait::Running => 2.0,
        }
    }

    /// How easy a person moving like this is to pick out, as a share of a
    /// walk in plain view.
    ///
    /// **Low and slow, or not at all.** Movement is what catches an eye, so a
    /// creep and a stand are both seen at six tenths of a walk -- and no less,
    /// because a person standing in a meadow is still a person in a meadow.
    /// It was seven and a half tenths for a creep at first, and that made the
    /// eye the sense that decided every stalk: a lion saw a creeper at eleven
    /// blocks and heard a sprinter at twenty-two, so going slowly bought less
    /// than half. The sprint is a little more than a walk and no more:
    /// running is loud, not large.
    fn visibility(self) -> f32 {
        match self {
            Gait::Still => 0.6,
            Gait::Creeping => 0.6,
            Gait::Walking => 1.0,
            Gait::Running => 1.15,
        }
    }
}

/// What the tick loop knows about a player that the animals may use: which
/// way they face, whether they are working, in the air, low, or hurt.
///
/// **Handed in, like `carrying_fire`, rather than looked up**, for the reason
/// `step` takes positions instead of the registry: this file must not be
/// able to open a player's inventory or health. Five facts, each a choice a
/// player makes that an animal can answer. A player the loop said nothing
/// about is facing nowhere in particular, idle, standing and whole.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerSign {
    pub who: PlayerId,
    /// The player's yaw, in the same convention as an animal's (x = cos,
    /// z = sin) -- `Camera::forward`'s.
    pub facing: f32,
    /// Swinging at a block, or has just broken, placed or struck something.
    pub working: bool,
    /// Off the ground on their own legs: a jump, and the landing after it.
    pub airborne: bool,
    /// Sitting, lying down or crouched.
    pub low: bool,
    /// Under half their health. What a wolf pack waits for.
    pub wounded: bool,
    /// In a bed. **Not the same as `low`**, which a stool also sets: a
    /// sleeper cannot see anything coming, and after dark that is what a
    /// lone wolf waits for (`think_hunter`).
    pub asleep: bool,
    /// What is in their hand, if anything: feed held out is a lure to an
    /// animal that eats it (`lure`).
    pub held: Option<primitive_shared::types::BlockId>,
    /// How far their smell carries against a person's, from what they wear
    /// (`equipment::reek`): one, or a tarred coat's half again.
    pub reek: f32,
}

/// Under this, in blocks a second, a person is standing still.
const STILL_BELOW: f32 = 0.35;
/// Under this, creeping: about half a walk.
const CREEPING_BELOW: f32 = 2.2;
/// Over this, running: between the walk's 4.3 and the sprint's 6.45.
const RUNNING_ABOVE: f32 = 5.0;

/// How long a player's movement is averaged over before its gait is read,
/// in seconds.
///
/// **Not one tick.** A client sends its position at its own rate, not the
/// server's, so the per-tick distance is a sawtooth of nothing and a jump --
/// a walking player read one tick at a time is alternately still and
/// sprinting. Four tenths of a second holds several updates and is still
/// quicker than anybody goes from a walk to a creep.
const GAIT_WINDOW: f32 = 0.4;

/// How loud work is, against a walk: breaking stone, chopping, a swing. It
/// rings out further than a sprint, which is what makes felling a tree in a
/// wood with a pack in it a decision.
const WORKING_LOUDNESS: f32 = 2.2;

/// How loud a jump is, against a walk: the thump of the landing.
const AIRBORNE_LOUDNESS: f32 = 1.5;

/// How much sitting, lying down or crouching takes off being seen and heard.
///
/// **The crouch shares it**, and with the creep it is always walked at
/// (three tenths of a walk's loudness, `Gait::loudness`) a crouched stalker
/// is heard at a fifth of a walker's distance: a deer that hears a walker
/// at eleven blocks hears a crouch at two, and sees it at its sight times
/// six tenths times six tenths -- the stalk the key was asked for.
const LOW_POSTURE: f32 = 0.6;

/// How much standing in tall grass, a bush or a canopy takes off being
/// seen. A half: cover shortens the stalk, it does not end it.
const IN_COVER: f32 = 0.5;

/// How much the dark takes off being seen -- and what a lit torch in a hand
/// makes of it instead: the brightest thing in a dark wood is the person
/// carrying the fire, which is the price of the circle it keeps the wolves
/// out of (`FIRE_RADIUS`).
const DARKNESS: f32 = 0.5;
const TORCH_AT_NIGHT: f32 = 1.3;

/// Anything this near is noticed, whatever it is doing and wherever the
/// animal is looking, in blocks. Breath, the ground giving under a foot, a
/// shadow: nothing stands at arm's length from a wild animal unnoticed.
const PRESENCE: f32 = 2.5;

/// How much sharper a wary animal's senses are -- one that has lifted its
/// head at a sound, is running, or has lately been run off -- and it looks
/// all the way round while it is.
const KEEN: f32 = 1.25;

/// How long an animal stays wary after it has lost what it fled from, in
/// seconds.
///
/// **What "grazes warily" is made of.** A deer that has run and stopped is
/// back at the grass, and for forty seconds it hears and sees a quarter
/// further (`KEEN`), stands with its head up for shorter spells, and drifts
/// away from where the threat last was. The player who follows straight in
/// finds a deer that is harder to reach than the first time; the one who
/// waits a minute finds the first deer again.
const WARY_SECONDS: f32 = 40.0;

/// The outer share of a sound's or a smell's reach in which a cue is a
/// *maybe*.
///
/// **Out there, prey lifts its head rather than bolting** (`Mind::Watch`,
/// facing the cue): it has heard something. If it is still there at the next
/// thought, it goes. This is the stalker's warning -- the head coming up --
/// and the answer to it is to stop, which silences a sound (a still person
/// makes none) and does not silence a scent (the wind decides that). A sight
/// or a touch is never a maybe.
const ALERT_BAND: f32 = 0.6;

/// How much of a nose's reach still air leaves, how much a wind adds or
/// takes per unit of its strength along the line from the person, and the
/// least and most any wind makes of it.
///
/// **Still air under half, and the wind moves it both ways**: a gale from
/// the person to the animal carries the scent the whole way and a little
/// more, and the same gale the other way leaves a tenth -- the upwind
/// approach, which is how a hunter gets within a spear of a deer.
const SCENT_STILL: f32 = 0.45;
const SCENT_CARRY: f32 = 0.75;
const SCENT_RANGE: (f32, f32) = (0.1, 1.2);

/// How many line-of-sight rays the whole population may cast in one tick.
///
/// **The one expensive sense, rationed.** A ray is up to forty block reads
/// (`sees`), and it is cast only when touch, hearing and scent have not
/// already settled the matter and the person is inside the eye's reach and
/// cone. Sixteen a tick is three hundred and twenty a second: every one of
/// sixty animals looking twice a second, with room over. An animal whose
/// look the budget refuses asks again next tick (`Perception::Deferred`)
/// rather than deciding it saw nothing.
const RAYS_PER_TICK: u32 = 16;

/// What an animal made of a person this thought.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Perception {
    Nothing,
    /// Something is out there, not sure what: prey lifts its head.
    Maybe,
    /// Seen, touched, or heard or smelled close.
    Sure,
    /// Would have needed a ray, and the tick has none left.
    Deferred,
}

/// A player as the animals take them this tick.
#[derive(Debug, Clone, Copy)]
struct Figure {
    who: PlayerId,
    at: (f32, f32, f32),
    /// Loudness against a walk, everything folded in.
    loudness: f32,
    /// Visibility against a walk in daylight in the open, everything folded
    /// in: gait, cover, darkness, a torch, posture.
    visibility: f32,
    /// Which way they face, if the tick loop said.
    facing: Option<f32>,
    wounded: bool,
    /// In a bed: see `PlayerSign::asleep`.
    asleep: bool,
    /// What is in their hand: see `PlayerSign::held`.
    held: Option<primitive_shared::types::BlockId>,
    /// How far their smell carries: see `PlayerSign::reek`.
    reek: f32,
    /// Up on a horse this tick (`Ride`): see `snakes::within_coils`.
    mounted: bool,
}

/// At the date line one player has two longitudes. Looking up an existing
/// target by id alone picked the first (canonical) copy even if the animal
/// had noticed the other copy a stride away. The two differ only in x.
fn target_copy<T>(list: &[T], who: PlayerId, x: f64, key: impl Fn(&T) -> (PlayerId, f32)) -> Option<&T> {
    list.iter().filter(|v| key(v).0 == who).min_by(|a, b| {
        (f64::from(key(a).1) - x).abs().total_cmp(&(f64::from(key(b).1) - x).abs())
    })
}

/// One player's movement over the running `GAIT_WINDOW`.
#[derive(Debug, Clone, Copy)]
struct Track {
    who: PlayerId,
    anchor: (f32, f32, f32),
    age: f32,
    speed: f32,
    /// Sitting by a lit fire, as of the last look (`FIRE_LOOK_EVERY`).
    by_fire: bool,
    /// Seconds to the next look.
    fire_look_in: f32,
}

/// How far a player may move in one tick and still be moving rather than
/// put somewhere -- a respawn, a bed, a command -- in blocks. A teleport is
/// not a sprint, and a deer that bolted from a respawn two hundred blocks
/// off would be a deer that heard a number.
const TELEPORT: f32 = 8.0;

// ---- fleeing that looks where it is going ----

/// How far down each heading an escape looks, in blocks.
///
/// **Eight, where the old probe looked three.** Three blocks is half a
/// second at a run: enough to see a cliff edge and not that the gap along a
/// wall is a dead end, so a deer swerved along a wall into its corner and
/// stood there. Eight sees round a short wall and past a pond's end. It is
/// still a probe down a line and not a search -- see `open_heading` for why
/// an animal must not find its way out of a pit.
const ESCAPE_PROBE: f32 = 8.0;

/// How many headings an escape weighs, evenly round: one every twenty-two
/// and a half degrees, fine enough to find the end of a wall eight off.
const ESCAPE_HEADINGS: usize = 16;

/// The weights an escape heading is scored on.
///
/// * `AWAY` -- straight away from the threat. Headings pointing back toward
///   it are not taken at all (`ESCAPE_TOWARD`).
/// * `WANTED` -- toward what the animal was making for: its cover, or its
///   zig-zag. Heavier than `AWAY`, so a deer that has picked a wood runs for
///   the wood.
/// * `KEEP` -- the heading it is already running on. **What stops the
///   circle**: re-scored every burst from a threat that keeps moving, the
///   best heading shifted a little each time and the bursts bent round into
///   a loop back past the player.
/// * `HERD` -- toward its own herd, for a herd animal, when the herd is not
///   the way the threat is: the middle of a herd is where a zebra is safe.
/// * `CLEAR` -- the share of `ESCAPE_PROBE` it could actually run. The
///   heaviest, because a heading into a wall is not an escape however well
///   it scores on the rest.
const ESCAPE_AWAY: f32 = 1.0;
const ESCAPE_WANTED: f32 = 1.2;
const ESCAPE_KEEP: f32 = 0.5;
const ESCAPE_HERD: f32 = 0.5;
const ESCAPE_CLEAR: f32 = 3.0;

/// The most a heading may point back toward the threat and still be taken,
/// as a cosine: a little past a right angle. Sideways along a wall is an
/// escape; back past the person is not, and an animal with nothing else
/// open is cornered, which is a real outcome here.
const ESCAPE_TOWARD: f32 = -0.15;

// ---- herds and packs ----

/// How close to another of its herd an animal stands before it steps away,
/// in blocks: a body and a half. A herd, not a heap.
const PERSONAL_SPACE: f32 = 1.6;

/// How far behind its leader a herd animal lets itself fall while the
/// leader is on the move, in blocks -- and a pack animal, which ranges
/// wider.
const HERD_FOLLOW: f32 = 4.0;
const PACK_FOLLOW: f32 = 5.0;

/// How near the middle of its kind a loose group keeps, in blocks. Twice a
/// herd's: two hares in one meadow are not a herd, and pulling them together
/// as hard as deer made them one.
const LOOSE_COMFORT: f32 = 10.0;

/// ...and a pack, between the two.
const PACK_COMFORT: f32 = 6.0;

/// The ring a pack that has found a person walks round them on while it
/// waits for an opening, in blocks.
///
/// **Nine: out of a spear's reach and well inside a wolf's hearing.** A pack
/// used to stand and watch until somebody came within six blocks and then
/// come all at once, which is two outcomes and no decision. Now it circles,
/// and what it waits for is on the player's side of the ring: turn your back
/// on a wolf and it comes (`BACK_TURNED`), be hurt and they all do. Keeping
/// them in front of you, a wall at your back, is the answer.
const STALK_RADIUS: f32 = 9.0;

/// How far a stalking pack comes from to take an opening, as a share of a
/// wolf's sight.
const OPENING_FRACTION: f32 = 0.65;

/// When a player has their back to an animal: the cosine between where they
/// face and where the animal is. Under this it is behind their shoulders.
const BACK_TURNED: f32 = -0.2;

/// How far a bear's ground reaches from its den, in blocks. Walk inside it
/// and a bear that knows you are there comes, after one look
/// (`Mind::Watch`) -- however far off it was.
const TERRITORY_RADIUS: f32 = 10.0;

/// How far a bear follows anybody from its den before it turns back, in
/// blocks -- a grudge included.
///
/// **The bear's way out.** It is faster than a sprint and its grudge is the
/// longest in the world, so the only answer to a bear used to be never to
/// have met one. Now it is to get off its ground: a bear drives you out and
/// goes home.
const TERRITORY_LEASH: f32 = 24.0;

/// What an animal is doing.
///
/// Seven states. The three the boar added are the reason it stopped
/// being a homing missile. `Charge` used to be entered the moment a
/// player came within seven metres and left only when they left --
/// which meant a boar tracked you like a cursor, hit you every two
/// seconds whatever you did, and made the wood it stood in a place you
/// simply could not go.
///
/// What a boar actually does is *notice*, *commit* and *recover*, and
/// those are the three states: it stops and watches you at a distance,
/// it runs at where you were and cannot correct mid-run, and then it has
/// to turn round. All three are what make it dodgeable, and being
/// dodgeable is what makes it worth fighting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mind {
    /// Standing about. Most of an animal's life.
    Idle,
    /// Walking somewhere for no particular reason.
    Wander,
    /// Running away from something.
    Flee,
    /// Stopped, facing somebody, deciding nothing. What a boar does at
    /// six metres, and the state a player should be able to walk away
    /// from.
    Watch,
    /// Committed to a run at a point on the ground. **The point, not
    /// the player**: a charge that steers is a charge nobody can
    /// sidestep. See `Animal::charge_at`.
    Charge,
    /// Running *after* something, re-aiming as it goes.
    ///
    /// **The opposite of `Charge`, and the difference is the whole
    /// reason both exist.** A charge is a commitment: it is aimed once,
    /// it cannot be corrected, and stepping out of the way beats it --
    /// which is what makes a boar fair. A chase is the other thing:
    /// it steers, so it cannot be dodged, only outrun.
    ///
    /// Only a hunter after an animal ever enters it. Aimed at a player,
    /// a state that steers and runs at full speed would be the homing
    /// missile the boar was rebuilt to stop being; aimed at a deer, it is
    /// the only way a wolf ever catches anything, because a deer that has
    /// seen it runs at six metres a second and a stalk does not.
    ///
    /// **...and the monkey, which is the one thing here that chases a
    /// person** (`raid`). It is allowed the homing missile's steering for
    /// the reason the boar is not: what arrives is not a blow. A monkey that
    /// reaches you takes what is in your hand and runs, and every one of the
    /// things that make a charge fair -- see it coming, step aside, back
    /// away -- are answers to it as well; the difference is that ignoring it
    /// costs a dinner rather than a quarter of your health. It is also
    /// slower than a sprinting player (`Species::run_speed`), which a wolf
    /// is not.
    Chase,
    /// Blown, turning round, deciding whether to go again.
    Recover,
    /// Standing at the water's edge with its head down.
    ///
    /// **Standing**, and that is the whole of what the state does to the
    /// body: `walk` gives it no speed, so an animal that has reached the
    /// bank stays on the bank. Nothing of it crosses the wire -- a client
    /// is told a position and a facing (see the module doc) -- so what a
    /// player sees is an animal that walked to the river, stopped there
    /// for four seconds facing the water, and went back to grazing, which
    /// is what drinking looks like from thirty blocks away.
    ///
    /// It is entered only out of `graze`, which is to say only when
    /// nothing else is happening: a thirsty deer with a wolf in sight is
    /// a deer that runs. See `THIRSTY_AT`.
    Drink,
    /// **Flying somewhere on purpose.** The bird's state, and the only
    /// one in this list that is about *going* rather than about
    /// reacting.
    ///
    /// It is `Flee` with the fright taken out, and the three differences
    /// are the whole reason it is not `Flee`. It spends no wind, because
    /// a bird crossing a meadow to its own tree is not bolting and a bird
    /// that arrived home blown would then be caught on the ground. It
    /// costs a cruise rather than a run (`CRUISE_FRACTION`), so the
    /// flight reads as travel. And -- the one that would have been a bug
    /// -- it does not set off the alarm: `survey` startles a covey off
    /// any neighbour in `Flee`, so a bird flying home on `Flee` would
    /// have scattered every bird that could see it, every time, for no
    /// reason any of them could have named.
    ///
    /// Where it is going is `Animal::home`. It ends by *landing*: the
    /// state drops to `Idle` on arrival and `walk`'s altitude spring
    /// (see `FLIGHT_HEIGHT`) puts the bird down on whatever is under it
    /// -- the ground, a canopy, a roof somebody built. Only a species
    /// that `flies` is ever put in it.
    Homing,
    /// **Circling high over a shore.** The gull's state, and the one thing
    /// in this list that is neither going somewhere nor reacting: it is
    /// being somewhere, in the air.
    ///
    /// `Homing` with no destination, and the difference is the steering:
    /// `walk` flies a circle of `SOAR_RADIUS` round `Animal::bound_for`
    /// every tick (`circling`) at a cruise, `SOAR_HEIGHT` over the sand or
    /// the sea. Like `Homing` it spends no wind and sets off no alarm. It
    /// ends when `seabird` picks somewhere to land, or when a dive
    /// (`Animal::dive_for`) takes the bird down to the water and back.
    Soar,
}

/// Health a second while fly agaric is working.
///
/// Two thirds of a point, for the five seconds the paste lasts: about
/// three and a half points in all, which is roughly a third of what
/// the thrust that delivered it does. That is the shape of the thing
/// -- poison shortens a fight, it does not win one -- and it is why
/// two toadstools are worth spending rather than hoarding.
const POISON_PER_SECOND: f32 = 0.66;

/// What one animal can see of its own kind, as of the start of the tick.
///
/// Two facts, and each is one behaviour: where the herd is, so an animal
/// that has drifted out of it comes back, and whether anything nearby
/// has bolted, so a field of deer empties when the first one sees you
/// rather than one deer at a time as the player walks closer.
///
/// Same species only. A hare that scattered because a boar did would be
/// a hare that can read minds across the species barrier, and a boar
/// that drifted toward a herd of deer would be a boar in a herd of deer.
struct Neighbours {
    /// The middle of the animals of this kind within `HERD_RADIUS`, if
    /// there are any.
    centre: Option<(f32, f32)>,
    /// The nearest animal this one *hunts*, and where it is.
    ///
    /// `Species::hunts` decides what counts. This is the whole of the
    /// ecosystem: without it a wolf walks past a deer, because the only
    /// thing any animal here ever knew about was the player.
    quarry: Option<(EntityId, (f32, f32, f32))>,
    /// The nearest animal that hunts *this* one, if it is close enough
    /// to matter -- which is a shorter distance than the hunter's own
    /// reach, because prey notices a predator late. That is what being
    /// prey is.
    threat: Option<(f32, f32, f32)>,
    /// How many of them there are, not counting this one.
    ///
    /// Only the wolf reads it, and for the wolf it is the whole animal:
    /// one alone keeps its distance and three come at you. See
    /// `think_hunter`.
    company: usize,
    /// Which way the nearest bolting neighbour inside `ALARM_RADIUS` is
    /// running, if one is.
    ///
    /// The *heading*, not the threat: a herd runs the same way, and the
    /// animal at the back never has to have seen what the one at the
    /// front saw. Which is also the truth about herds.
    alarm: Option<f32>,
    /// The nearest animal of its own kind inside `HERD_RADIUS`, if
    /// there is one: who it is and where.
    ///
    /// Only the wolf reads it, and only to decide which side of you to
    /// come from -- see `flank`. `centre` is not enough for that: the
    /// middle of a pack of two is halfway between them, which is on
    /// nobody's side.
    packmate: Option<(EntityId, (f32, f32, f32))>,
    /// The one this animal follows, if it is in a herd or a pack and is not
    /// the one in front: where it is, which way it is heading, and whether it
    /// is on the move.
    ///
    /// **The lowest id within `HERD_RADIUS`**, which is the oldest of them --
    /// the first of a spawned group, and the next one along when that one is
    /// eaten. Chosen rather than elected so that every animal in a herd
    /// agrees who leads without asking each other, and so that it never
    /// changes while the herd stands together. What it replaced is a herd
    /// whose every member drifted toward the middle of all the others, which
    /// is a herd that moves only by accident and never *somewhere*.
    leader: Option<Leader>,
    /// For a wild herd's stallion only: the mare furthest out past `STRAY`,
    /// on the ground. See `Animal::stallion`.
    straggler: Option<(f32, f32)>,
}

/// What a follower reads off its leader. See `Neighbours::leader`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Leader {
    at: (f32, f32, f32),
    heading: f32,
    moving: bool,
}

/// A place an animal was hurt, and how long it will go on minding.
///
/// Two coordinates rather than three because the memory is of a
/// *meadow*, not a cell: a deer shot from the top of a bank remembers
/// the bank, and a deer that only remembered the exact block would walk
/// back to the block beside it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Danger {
    at: (f32, f32),
    /// Seconds until it is forgotten. Counts down every tick -- see
    /// `think` -- and the entry goes when it reaches zero.
    left: f32,
}

pub struct Animal {
    pub id: EntityId,
    pub species: Species,
    /// Feet, in world space, at the centre of the collider's base.
    ///
    /// **`f64`, and only moved in `f64`.** The feet were an `f32`, and a deer a
    /// million blocks out walked in sixteenths: it stood still for a tick and
    /// jumped the next, and at ten million it moved a whole block or nothing
    /// and could be put inside the wall it was walking along. Where it goes
    /// and what it bumps into are worked out on this (`walk`, `swim`, `fits`);
    /// what it *decides* reads [`Animal::at`], because a choice of where to
    /// run is not changed by a sixteenth.
    pub position: (f64, f64, f64),
    velocity: (f32, f32, f32),
    /// Which way it is facing, in radians. Kept rather than derived from
    /// velocity, because an animal that has stopped is still looking
    /// somewhere and a box that snaps to face north when it halts reads
    /// as a bug.
    yaw: f32,
    /// Which way it *wants* to be facing.
    ///
    /// Two fields rather than one because a turn takes time: decisions
    /// write this one, and `walk` moves `yaw` toward it at `TURN_RATE`.
    /// Writing the facing directly is what made an animal change
    /// orientation in a single frame.
    wants_yaw: f32,
    health: f32,
    /// This animal's own pace, as a multiplier on its species' speed.
    ///
    /// **A herd that moves in lockstep is a herd of one animal drawn
    /// several times.** Every deer walked at exactly 1.9 blocks a
    /// second, turned at exactly the same rate and stopped at the same
    /// moment; what a player saw was a formation. A tenth either way is
    /// enough to break that up and small enough that nothing about
    /// catching one changes.
    pace: f32,
    /// How much its heading wanders while it walks, in radians a second.
    ///
    /// Re-rolled at every thought. A wander used to be a dead straight
    /// line held for up to five seconds, which reads as a thing on
    /// rails; a line that bends slightly reads as an animal picking its
    /// way.
    drift: f32,
    mind: Mind,
    /// Seconds until it thinks again.
    next_thought: f32,
    /// Whoever it is running from or at, and how sure it is.
    target: Option<primitive_shared::protocol::PlayerId>,
    /// Seconds since it was struck, for the flash the client draws.
    hurt_for: f32,
    /// Seconds until it can gore somebody again.
    gore_cooldown: f32,
    // After making contact a wolf stays on its victim instead of running
    // boar charge arcs past a person who has not moved.
    biting_player: Option<PlayerId>,
    /// Where a charge is aimed, on the ground.
    ///
    /// Fixed at the moment the charge starts and not touched again,
    /// which is the whole mechanic: the boar runs *through* the place
    /// you were standing, and stepping out of the way works.
    charge_at: Option<(f32, f32)>,
    /// Seconds of anger left. Set by being hit, and counted down
    /// wherever the boar happens to be -- see `Species::grudge_seconds`.
    ///
    /// **A monkey spends it the other way round**, staying away instead of
    /// coming at you, and it is the same fact about the animal: this person
    /// and I have had words. See `raid`.
    angry_for: f32,
    /// Whose dinner it has just taken, for the tick loop to settle against
    /// their pack (`Animals::take_thefts`).
    ///
    /// **Here rather than a blow.** A theft is not damage and must not go
    /// through `Blow`: what it touches is an inventory, which the animals
    /// module has never been given and is not being given now (see the note
    /// on `Neighbours::centre` about mechanics that can reach everything).
    /// It is drained the way dung and a dead horse's bags are, which is the
    /// pattern this module already has for "something happened that the
    /// server has to finish".
    stole_from: Option<PlayerId>,
    /// Seconds until it is hungry again. Only a predator ever has any.
    ///
    /// A stomach rather than an appetite: a wolf that has eaten stops
    /// hunting outright -- it does not hunt *less* -- which is what
    /// keeps a pack from clearing every deer inside the spawn radius and
    /// then standing about in an empty field. See
    /// `Species::fed_seconds`.
    fed_for: f32,
    /// What it is hunting, when that is an animal rather than a person.
    ///
    /// Separate from `target`, which is a `PlayerId`. Both can be set --
    /// a wolf that has been speared while chasing a deer has a grudge
    /// and a dinner -- and the player wins, because the thing that is
    /// hitting you is more urgent than the thing you were eating.
    quarry: Option<EntityId>,
    on_ground: bool,
    /// Highest point reached since it was last on the ground. `None`
    /// while standing on something -- the same shape `Vitals::fall_peak_y`
    /// carries for a player, and read the same way: a landing with a
    /// peak on record is a fall, and one without is just a step.
    fall_peak_y: Option<f32>,
    /// Seconds of breath left, counted down while its head is under
    /// water. The animal counterpart of `Vitals::breath` -- these
    /// species do not swim, so buoyancy alone gets them back to the
    /// surface after almost any dip, and this is what charges the ones
    /// that cannot get there: a body of water with no air pocket over
    /// it, or a ceiling that traps them under the surface.
    breath: f32,
    /// The patch of cover a fleeing animal is making for, on the
    /// ground, if it has picked one. See `bolt` and `cover_heading`.
    ///
    /// Kept between bursts rather than re-derived at each, so a deer
    /// that chose a wood keeps running at *that* wood -- a search that
    /// re-ran every two and a half seconds picked a different, nearer
    /// tree each time and the deer described an arc through the meadow
    /// instead of leaving it. Cleared when it arrives, when it stops,
    /// and when it is hit (a blow means the plan was wrong).
    cover: Option<(f32, f32)>,
    /// How long it has been out of its pursuer's sight while fleeing,
    /// in seconds. Zero whenever it has just been seen. See `sees` and
    /// `HIDDEN_SECONDS`.
    hidden_for: f32,
    /// Ticks, for rate-limiting the line-of-sight check -- see
    /// `LOOK_EVERY`. Seeded from the id so a herd does not all look on
    /// the same tick. Wraps; only ever compared modulo `LOOK_EVERY`.
    looks: u8,
    /// Which side of the flight line the next burst is aimed at: plus
    /// or minus one. Flipped every bolt. Only a hare reads it -- see
    /// `HARE_DODGE`.
    dodge: f32,
    /// Where it, or its herd, was hurt, and for how much longer it
    /// minds. Empty for nearly every animal that ever lives; see
    /// `Danger` and `remember_danger`.
    dangers: Vec<Danger>,
    /// Seconds of thirst it has built up. Grows every tick, faster while
    /// it is running (`RUNNING_THIRST`), and falls while it drinks.
    ///
    /// A meter rather than a flag, for the reason `fed_for` is one: a
    /// yes-or-no thirst is an animal that is either at the water or
    /// walking away from it, and the interesting state is the one in
    /// between -- half slaked, startled off the bank, and coming back.
    thirst: f32,
    /// The water it is making for, on the ground, if it has found any.
    ///
    /// Kept between thoughts rather than searched for at each, exactly as
    /// `cover` is and for the same reason: a search re-run every second
    /// picks a slightly different cell of the same lake each time, and
    /// the animal walks a curve to a pond that is straight ahead of it.
    water: Option<(f32, f32)>,
    /// Seconds until it may pay for a water search again. See
    /// `WATER_SCAN_INTERVAL`, which is where the cost of the whole
    /// mechanic is argued.
    next_water_scan: f32,
    /// Where its nest is, on the ground. Only a bird ever has one.
    ///
    /// Two coordinates, exactly as `cover` and `water` are, and for the
    /// same reason: how high it is is not a decision, it is whatever
    /// `walk`'s altitude spring finds under that column. So a nest in a
    /// canopy and a perch on the turf are one field.
    ///
    /// **Kept for life once it is found.** A nest a player has chopped
    /// down is a place the bird still flies back to, sits at, and forages
    /// round -- which is a bird returning to where its nest was, and is
    /// both what a bird does and cheaper than re-checking the column
    /// every thought. What it is *not* allowed to be is stale in a way
    /// that costs anything: nothing reads it but `homing`, and `homing`
    /// only ever steers.
    home: Option<(f32, f32)>,
    /// Where the flight it is on is aimed, if it is on one.
    ///
    /// **Separate from `home`, and the hop is why.** The nest is the
    /// anchor -- what the bird comes back to and forages round -- and
    /// this is the destination of whichever leg it is flying now: the
    /// nest itself, a nest it has just found, or a perch a few blocks
    /// off (`HOP_RANGE`). Folding the two into one field was the first
    /// shape, and it made hops impossible: the bird set off on a hop, and
    /// its very next thought found it was away from home and turned it
    /// round, so every hop was a flight of one thought that ended where
    /// it started.
    bound_for: Option<(f32, f32)>,
    /// The surface the current flight is *aimed at the top of*, in
    /// blocks, taken once when the flight is planned.
    ///
    /// **A bird has to be above the tree before it gets to the tree.**
    /// Flight height is otherwise measured from whatever is directly
    /// under the animal (`FLIGHT_HEIGHT` over `surface_under`), which is
    /// the meadow -- so a bird whose nest was in a crown five blocks up
    /// crossed the field at three and a half, arrived *underneath* its
    /// own tree, could not climb through the leaves, and came down on the
    /// turf in its shade. Every trip. Holding the destination's height
    /// for the length of the flight makes the bird climb over the wood
    /// while it is still over open ground, which is also what a bird
    /// does.
    ///
    /// One `surface_under` at the destination column per flight -- a
    /// couple of dozen block reads every few seconds for a bird that is
    /// actually going somewhere, which is a rounding error beside the
    /// search at `NEST_SCAN_INTERVAL`. It is only read while
    /// `Mind::Homing`; a
    /// fright still climbs to `FLIGHT_HEIGHT` over whatever is below,
    /// because a flushed bird has no destination to be above.
    flight_ceiling: f32,
    /// Seconds until it may pay for a nest search again. See
    /// `NEST_SCAN_INTERVAL`, which is where that cost is argued.
    next_home_scan: f32,
    /// Seconds of running it has left before it is blown.
    ///
    /// Counted down while it is actually running and back up while it is
    /// not (`STAMINA_RECOVERS`); at zero it keeps running at
    /// `BLOWN_SPEED` rather than stopping, because an animal that halts
    /// dead in front of a wolf is a corpse and an animal that slows is a
    /// chase with an end to it. See `Species::stamina_seconds`.
    stamina: f32,
    /// The bearing round the player a circling wolf is working toward,
    /// in radians, while it is circling. See `flank`.
    ///
    /// Chosen once, when the engagement starts, and held until it
    /// charges. The first version re-derived it every thought from
    /// wherever the packmate was *now* -- and the packmate is a wolf
    /// that charges through you and out the other side every three
    /// seconds, so "opposite it" flipped sides every three seconds and
    /// the follower ran back and forth along an arc and never came in.
    flank_to: Option<f32>,
    /// Seconds of fly agaric still working, and how much of it is left
    /// to give.
    ///
    /// **A countdown rather than a wound**, because that is what a
    /// poison is: the spear did its damage when it landed and this is
    /// the part that arrives afterwards. Ticked in `think`, which every
    /// animal runs anyway, so a poisoned animal costs one subtract a
    /// tick and an unpoisoned one costs one compare.
    poison_for: f32,
    /// Where it has been struck, and what that is still doing: a lame leg,
    /// a stunned head, a bleeding flank. See `wounds`.
    wounds: wounds::Wounds,
    /// Seconds left of a gull's dive at the water. Only a species that
    /// `soars` is ever given any; `walk` reads it to aim the altitude spring
    /// at the top of the sea instead of `SOAR_HEIGHT` over it.
    dive_for: f32,
    /// Seconds spent coming in to land, for `LANDING_GIVE_UP_SECONDS`.
    /// Counted in the tick, not in a thought, and zero in any other state.
    homing_for: f32,
    /// The height a swimming body is making for, as the y of its feet.
    /// Only a species that `swims` reads it.
    ///
    /// **A target rather than gravity**, the bird's trick under water: a
    /// fish neither sinks nor floats, it holds a depth, and a depth it is
    /// pulled toward at a capped rate is a whole vertical behaviour in one
    /// number -- a school drifting up over a reef, diving when a swimmer
    /// comes down on it -- without a buoyancy model to keep in step with the
    /// player's. Chosen by `think_fish`, inside the water column the fish is
    /// in, and reset to where it is whenever the floor or the surface
    /// refuses the move (`swim`).
    swim_depth: f32,
    /// Seconds of wariness left: see `WARY_SECONDS`. Set when a flight ends
    /// and when prey lifts its head at a maybe; while it lasts the senses are
    /// `KEEN` and the eyes look all the way round.
    wary_for: f32,
    /// Where it last knew the thing it ran from to be, on the ground.
    ///
    /// **Remembered, because running away from where the threat is *now* is
    /// a thing only an animal that can still see it can do.** A deer that had
    /// lost you used to have no idea which way was away; its next wander was
    /// as likely to walk it back to you as not. Kept through the wary spell,
    /// so grazing drifts off from here.
    threat_at: Option<(f32, f32)>,
    /// How fast its yaw is turning, in radians a second, for a bird in the
    /// air. See `AIR_ROLL`: a wing banks into a turn and out of it, so the
    /// rate itself cannot jump.
    turn_rate: f32,
    /// Where this bird is in its own climb-and-glide, in seconds, wrapped
    /// into `AIR_CYCLE`. Advanced only while it is in the air.
    ///
    /// **Per bird and not per world**, and that is the whole of what makes a
    /// flock read as a flock rather than as one bird drawn six times: a clock
    /// everything shared would have every gull over the beach topping its
    /// climb on the same tick. Seeded from the ordinal the way `thirst` and
    /// `next_home_scan` are, so a seeded world still plays out the same.
    ///
    /// Only while it is up: a bird standing on the sand does not resume its
    /// glide half way through when it takes off again, it starts a fresh
    /// climb, which is what a take-off is.
    air_phase: f32,
    /// How long it has been opening its wings for a take-off, in seconds, up
    /// to `WINGS_OPEN_SECONDS`: see there.
    spreading: f32,
    /// Whether any of it was in water at its last step. A duck sitting on a
    /// pond bobs, and at the top of each bob it is neither on the ground nor
    /// `afloat` (see `woods::plunge`): wings drawn open whenever the feet
    /// left the ground flickered open on every bob.
    wet: bool,
    /// What its body is doing, for everybody who can see it. See
    /// [`primitive_shared::protocol::Attitude`], which carries the argument.
    ///
    /// **A field rather than a function of `mind`**, because the two are not
    /// the same question and the cases that differ are the interesting ones:
    /// `Mind::Idle` is a deer with its head in the grass, a deer with its head
    /// up between mouthfuls, and a deer asleep at three in the morning, and
    /// those are three pictures. Written where the decision is made -- `graze`
    /// knows what it is standing in, `think_hunter` knows it is stalking --
    /// and read once a tick by `state`.
    attitude: primitive_shared::protocol::Attitude,
    /// How grown it is: nought at birth, `youth::GROWN` for an adult, which
    /// is what the spawner makes. Everything a young animal does differently
    /// reads this through `primitive_shared::youth` -- see that module for
    /// why a fawn is a deer with a number rather than a species.
    growth: f32,
    /// Its mother, while it is young. See `keep_family`.
    ///
    /// **Both ends of the link are kept**, the young's here and the mother's
    /// in `young`, because each end asks a different question every tick --
    /// "where is she" and "where is it" -- and a search of the whole list for
    /// the other end is what the link exists to avoid. A link to somebody who
    /// is gone (killed, forgotten) simply resolves to nobody in `family`, and
    /// is cut when it next grows or gives birth.
    mother: Option<EntityId>,
    /// Her young, while it is young.
    young: Option<EntityId>,
    /// In-game days before she can give birth again: `youth::BIRTH_REST_DAYS`
    /// after each birth.
    birth_rest: f32,
    /// The most it may run this tick, in blocks a second: infinite except for
    /// a mother keeping to her young's pace. Written by `keep_family` every
    /// tick, read by `walk`.
    speed_cap: f32,
    /// Seconds of its fall left, once it is dead. See `FALL_SECONDS`; only a
    /// body in `Animals::falling` has any.
    dying_for: f32,
    /// What people have done to it: `None` for every wild animal nobody has
    /// fed. See `husbandry::Keeping` -- and `forget_the_distant`, which parks
    /// an animal with one of these instead of forgetting it.
    keep: Option<husbandry::Keeping>,
    /// **The herd's stallion**: one of each wild herd of horses, the last of
    /// the group to be spawned. It fetches back a mare that has strayed
    /// (`Neighbours::straggler`), which is what "a stallion keeps the herd"
    /// means on the ground -- a herd that drifts apart over a quarter of an
    /// hour is a herd with no stallion. Meaningless once it is tamed.
    stallion: bool,
    /// A kept horse's saddle, bags and breaking (`horse::Gear`). Boxed because
    /// one animal in a hundred has any, and the bags are an inventory.
    gear: Option<Box<horse::Gear>>,
    /// Somebody on its back, and the body their reins move. See `carry`.
    ride: Option<Ride>,
    /// Seconds before a gentled horse that has just thrown somebody lets
    /// anybody try its back again (`husbandry::SETTLE_SECONDS`).
    settle_for: f32,
    /// **In the water on purpose**, as of the last `walk`: an elk standing
    /// in the bog, a duck on the pond, a beaver swimming its stream. Read by
    /// `attitude_now` (the body swims) and by `think` (the shore is not
    /// where it is hurrying). Only a species that `takes_to_water` is ever
    /// set; anything else in the water is `wading` and making for the bank.
    afloat: bool,
    /// Seconds it still needs to get up, when something finds it lying down.
    /// See `RISING_SECONDS`: nought for anything on its feet.
    rising_for: f32,
    /// Seconds it stays frozen, head up, before it decides. See
    /// `FREEZE_SECONDS`.
    freeze_for: f32,
    /// What a fox has in its jaws, if anything: the kill it is taking home,
    /// or a piece of meat off the ground. See `woods::struck` -- hit on the
    /// way, it drops it.
    carrying: Option<woods::Carried>,
    /// Seconds a beaver or a frog stays under after it dived. See `dive`.
    under_for: f32,
    /// Seconds before a beaver next looks at its stream for somewhere to put
    /// a stick. See `build_dam`.
    dam_for: f32,
    /// **A bear asleep in its den for the winter.** See `hibernate`: it does
    /// not move, it does not notice much, and what wakes it is a blow or a
    /// person standing over it.
    denned: bool,
    /// Seconds a woken bear is still half asleep: slow, and then very angry.
    /// See `woods::GROGGY_SECONDS`.
    groggy_for: f32,
    /// Seconds a bear goes on minding the food it ate at: see `woods::forage`.
    guard_for: f32,
    /// Seconds a cobra has held its hood up at the person in front of it: see
    /// `snakes::COBRA_PATIENCE`.
    warned_for: f32,
    /// A python's hold on somebody: see `snakes::hold`.
    grip: Option<snakes::Grip>,
    /// Seconds before a python that has let go takes hold again.
    grip_rest: f32,
    /// An ostrich's share of a nest: see `ostrich::Watch`.
    nest: Option<ostrich::Watch>,
    /// Whether it is an ostrich on its watch at the nest, as of its last
    /// thought: what its temper reads (`ostrich::guarding`).
    watching: bool,
    /// How many caches a squirrel has laid, and the seconds to its next
    /// cache or dig: see `hoard`.
    caches: u8,
    cache_for: f32,
    /// Seconds of nobody near before a turtle in its shell comes out: see
    /// `hoard::PEEK_SECONDS`.
    peek_for: f32,
    /// A fright it has been told of and has not reacted to yet: see
    /// `fright`, where the reaction delay is argued.
    fright: Option<fright::Fright>,
    /// Seconds of having been shot at, or of a herd that was: see
    /// `fright::ALARMED_SECONDS`. While it lasts the eyes reach
    /// `fright::ALARMED_SIGHT` further and a flight runs to `safe_at`.
    alarmed_for: f32,
    /// How far from `threat_at` a frightened animal means to be before it
    /// stops running, in blocks: see `fright::flight_distance`.
    safe_at: f32,
}

/// A horse with a rider: the body `horse::step` moves, and what the reins
/// last said.
///
/// **The body is its own and not the animal's `position`**, for the raft's
/// reason: it is the thing the rider's client predicts with the same
/// numbers, and `walk`'s collider -- the animals' own, with its step and its
/// swim -- is not. So a ridden horse is moved by `carry` alone, and its
/// position is copied out of this every tick.
#[derive(Debug, Clone, Copy)]
struct Ride {
    rider: PlayerId,
    body: horse::Mount,
    reins: horse::Reins,
    /// Seconds since the reins were last sent. See `REINS_TIMEOUT`.
    reins_age: f32,
    /// Seconds a jump asked for is still waiting to be taken.
    ///
    /// **Latched, and not read off the latest reins**, because a jump is a
    /// press and the reins are a state: the client sends "jump" on the frame
    /// the key goes down and "no jump" on the next, and both arrive inside one
    /// tick -- so a server that read the reins as they stood at its tick never
    /// jumped at all, while the rider's own horse cleared the ditch and the
    /// server's fell into it. Held for `JUMP_LATCH` and spent by the jump.
    jump_for: f32,
}

/// How long a jump asked for waits for the horse's feet to be under it.
///
/// A little over two ticks: long enough that a press between two ticks is
/// taken, short enough that a jump asked in mid-air is not a second jump on
/// landing that nobody asked for then.
const JUMP_LATCH: f32 = 0.12;

/// What a dead horse left, and where: see `Animals::take_spilled`.
pub type Spilled = ((f64, f64, f64), Vec<(primitive_shared::types::BlockId, u32, u32)>);

/// **An animal nobody keeps any more drops what it was wearing**, where it
/// stands, as a dead horse does (`Animals::fell`). The herd file is every
/// animal with a keeping (`Animals::save_herd`), so a horse starved wild
/// under its saddle and loaded bags used to take the tack and the load out
/// of the world at the next save -- or the moment it wandered far enough to
/// be despawned as the wild horse it now was.
fn shed_the_tack(animal: &mut Animal, spilled: &mut Vec<Spilled>) {
    if let Some(gear) = animal.gear.take() {
        let left = gear.left_behind();
        if !left.is_empty() {
            spilled.push((animal.position, left));
        }
    }
}

/// How long a rider's last reins keep asking without another.
///
/// The client sends them every quarter second while the horse is asked to
/// move. A second of silence is a client that went away mid-gallop, and a
/// horse that galloped on across the plain with nobody asking would be the
/// raft's ghost at the oars (`rafts::OARS_TIMEOUT`) with legs.
const REINS_TIMEOUT: f32 = 1.0;

/// How far off a stallion notices one of its mares has strayed, in blocks.
const STALLION_RANGE: f32 = 26.0;

/// How far from the stallion a mare is before it goes and fetches her.
///
/// **Past the herd's own comfort and short of its radius**, so the rules
/// hand over rather than fight: inside `HERD_COMFORT` the mare's own herd
/// rules keep her, and a mare wandering out toward `HERD_RADIUS` -- where
/// no herd rule reaches -- is the one the stallion goes for.
const STRAY: f32 = 9.0;

/// What a horse brings to a ride, off its keeping and its gear: see
/// `horse::Fettle`.
fn fettle_of(keep: Option<&husbandry::Keeping>, gear: Option<&horse::Gear>) -> horse::Fettle {
    horse::Fettle {
        most_wind: keep.map_or(horse::GALLOP_SECONDS, |k| k.most_wind()),
        // **Saddled and fed.** Bareback is a walk and a trot (`Gear::saddle`),
        // and a hungry horse is the same (`Keeping::will_gallop`).
        will_gallop: gear.is_some_and(|g| g.saddle) && keep.is_none_or(|k| k.will_gallop()),
        load_kg: gear.map_or(0.0, |g| g.load_kg()),
    }
}

/// Where one of an animal's own family is, as of the start of the tick.
///
/// Worked out for everybody before anything moves, for `Neighbours`' reason:
/// a mother read while the list is being walked is a mother in two places.
#[derive(Debug, Clone, Copy)]
struct Kin {
    at: (f32, f32, f32),
    /// Running from something: see `keep_family`.
    fleeing: bool,
    /// Charging, chasing, squaring up -- a mother in a fight, whose young
    /// looks after itself rather than following her into it.
    fighting: bool,
    /// Which way it is going, in radians, off its velocity.
    heading: f32,
    /// How fast it can run, in blocks a second, with its youth and its own
    /// pace in it.
    run: f32,
}

/// An animal's family: its mother if it is young, its young if it is a
/// mother. Both `None` for almost every animal alive.
#[derive(Debug, Clone, Copy, Default)]
struct Family {
    mother: Option<Kin>,
    young: Option<Kin>,
}

/// The size of the box an animal is, for the collision tests.
///
/// **A size rather than a species**, because a young animal is its species at
/// `youth::size` of it: `fits` asked the species and every fawn collided as a
/// full-grown deer -- it could not go under anything its mother could not,
/// and it stood a full body's width off its neighbours. `From<Species>` keeps
/// every caller that has only a species (the spawner, the tests) as it was.
#[derive(Debug, Clone, Copy)]
struct Frame {
    width: f32,
    height: f32,
}

impl From<Species> for Frame {
    fn from(species: Species) -> Frame {
        Frame { width: species.width(), height: species.height() }
    }
}

/// One animal's bite landing on another.
///
/// Collected during the tick and applied after it, for the reason the
/// blows on players are: the loop holds `&mut` on the animal doing the
/// biting, and the one being bitten is in the same list.
#[derive(Debug, Clone, Copy)]
struct Bite {
    at: EntityId,
    /// Who bit: a fox that kills takes the body away (`settle_bites`).
    by: EntityId,
    damage: f32,
    /// Where it came from, so the bitten animal knows which way to run.
    from: (f32, f32, f32),
}



impl Animal {
    /// Where the feet are, narrowed for the decisions: see `position`.
    #[inline]
    pub fn at(&self) -> (f32, f32, f32) {
        primitive_shared::geometry::narrow(self.position)
    }

    /// How big it is, as a fraction of its species: `youth::size`.
    #[inline]
    fn size(&self) -> f32 {
        youth::size(self.growth)
    }

    /// The box it collides as: its species', at its size. See `Frame`.
    #[inline]
    fn frame(&self) -> Frame {
        Frame { width: self.species.width() * self.size(), height: self.species.height() * self.size() }
    }

    /// Does it fight, rather than run?
    ///
    /// **Its species, unless it is young.** A piglet is a boar's young and
    /// not a boar: it has no tusks to speak of and no business charging a
    /// person, so it runs like a deer (and its mother is the one who fights
    /// -- see `strike`). Everything in `think` that used to ask the species
    /// asks this, so a young boar takes the prey's path through every rule.
    #[inline]
    fn fights(&self) -> bool {
        // **The animal's temper as it is today, not the species' table**
        // (`woods::provoke_range`): a cow elk with her calf fights and one
        // without does not, and a bear asleep in its den fights nobody until
        // it is woken.
        woods::provoke_range(self) > 0.0 && !youth::is_young(self.growth)
    }

    pub fn state(&self) -> EntityState {
        EntityState {
            id: self.id,
            kind: EntityKind::Animal {
                species: self.species,
                yaw: self.yaw,
                hurt: (self.hurt_for / HURT_SECONDS).clamp(0.0, 1.0),
                attitude: self.attitude_now(),
                growth: youth::to_wire(self.growth),
                tack: self.tack(),
                glance: self.glance(),
            },
            x: f64::from(self.at().0),
            // The *centre* of the animal, which is what the client draws
            // a box around -- the same convention a dropped item uses.
            // Sending the feet would mean every client had to know every
            // species' height to put the box in the right place, which is
            // a second copy of a number that already crosses the wire as
            // the species.
            y: f64::from(self.at().1 + self.frame().height * 0.5),
            z: f64::from(self.at().2),
        }
    }

    /// Which way its head is turned off its body, for the wire: see
    /// `EntityKind::Animal::glance`.
    ///
    /// **At whatever it last placed a threat**, while it is standing, watching
    /// or walking and not running from it: a running animal looks where it is
    /// going, and a head turned back over the shoulder of a bolting deer
    /// would be a deer that runs into trees. Clamped to what a neck does,
    /// `GLANCE_MOST` either way -- past that the animal turns its body, which
    /// is `think`'s business and not the neck's.
    fn glance(&self) -> i8 {
        // **Otherwise the head goes first into a turn.** A body coming round
        // to a new heading is led by its head, which is already looking where
        // the body is going -- the one thing about a turn that tells a player
        // it was meant, a beat before the body says so. Without it the head
        // was set dead on the body's line through every turn, and the whole
        // animal swung as one piece, which is half of what "turns like a
        // robot" looked like. A share of the turn left, so a small bend
        // barely moves it and a pivot has the head round well ahead; a bird
        // in the air is left alone, since its bank is its lead.
        let lead = || {
            if self.species.flies() && !self.on_ground {
                return 0;
            }
            let off = motion::turn_left(self) * HEAD_LEAD;
            (off.clamp(-HEAD_LEAD_MOST, HEAD_LEAD_MOST) * 100.0).round() as i8
        };
        if matches!(self.mind, Mind::Flee | Mind::Charge | Mind::Chase | Mind::Homing | Mind::Soar) {
            return lead();
        }
        let Some((tx, tz)) = self.threat_at else {
            return lead();
        };
        let (x, _, z) = self.at();
        let mut off = (tz - z).atan2(tx - x) - self.yaw;
        off = (off + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
        (off.clamp(-GLANCE_MOST, GLANCE_MOST) * 100.0).round() as i8
    }

    /// The `horse::TACK_*` bits for everybody who can see it.
    fn tack(&self) -> u8 {
        let tame = self.keep.is_some_and(|k| k.tame);
        self.gear.as_ref().map_or(0, |g| g.tack())
            | if self.ride.is_some() { horse::TACK_RIDDEN } else { 0 }
            | if tame { horse::TACK_HALTER } else { 0 }
            | if self.stallion && !tame { horse::TACK_STALLION } else { 0 }
            | if self.shorn() { horse::TACK_SHORN } else { 0 }
            | if self.carrying.is_some() { horse::TACK_CARRYING } else { 0 }
    }

    /// A sheep with its fleece off and not yet grown back: what the model
    /// draws close-cropped (`horse::TACK_SHORN`) and what a carcass gives no
    /// wool for (`Animals::kill`'s drops).
    fn shorn(&self) -> bool {
        self.species == Species::Sheep && self.keep.is_some_and(|k| !k.fleece_ready())
    }

    /// What its body is doing right now, as [`Animal::attitude`] says, with
    /// the one override that cannot be left to the decision sites.
    ///
    /// **An animal that is moving is not grazing, whatever its last thought
    /// said.** `graze` writes `Feeding` and then something startles the herd
    /// two ticks later through `bolt`, which is reached from five places and
    /// would have had to clear the field in every one of them; forget it in
    /// one and a deer runs across the meadow with its nose in the grass. The
    /// test is speed rather than `mind`, for the reason the charge's commit
    /// test is speed: it is the physical fact, and it cannot be out of step
    /// with a state list somebody adds to later.
    ///
    /// The floor is the client's own (`animal_model::STANDING`): below it the
    /// legs are not swinging either, so the two agree about what standing is.
    fn attitude_now(&self) -> primitive_shared::protocol::Attitude {
        use primitive_shared::protocol::Attitude;
        let moving = self.velocity.0.hypot(self.velocity.2) > STANDING_STILL;
        match self.attitude {
            Attitude::Dying => Attitude::Dying,
            // **A python's coils are round somebody in the water too**, and
            // outrank its being afloat: shown swimming, a python holding a
            // person at the edge of a pond was drawn as a snake lying beside
            // them, nobody heard it take hold (`posing_cry` is on the
            // attitude), and the friend who came to help saw nothing to hit.
            // See `a_python_holding_somebody_in_the_water_is_shown_holding_them`.
            Attitude::Gripping => Attitude::Gripping,
            // **...and a frog's hush is a frog's hush in the water**, for the
            // chorus's reason: the client sings every frog not shown `Alert`
            // (`soundscape::calls`), and shown `Swimming` a frog the server
            // had hushed sang on in the pond with a player standing over it --
            // the silence that says something is on the bank lost wherever
            // the frogs were in the water. See
            // `a_frog_in_the_pond_goes_quiet_when_a_player_walks_up_at_night`.
            Attitude::Alert if self.species == Species::Frog => Attitude::Alert,
            // **Wings open**: off the ground, or on it opening them to go
            // (`WINGS_OPEN_SECONDS`). Before the water, so a duck taking off
            // from a pond spreads on the pond.
            _ if self.wings_open() => Attitude::Flying,
            // **A duck with its head under is still a duck on the water**, and
            // it is the one feeding the client draws tail-up: the dabble.
            Attitude::Feeding if self.afloat && self.species == Species::Duck => Attitude::Feeding,
            // Afloat outranks the rest: an elk in the bog is swimming whatever
            // its last thought said, and a head-down pose drawn in water is a
            // drowned animal.
            _ if self.afloat => Attitude::Swimming,
            Attitude::Feeding | Attitude::Drinking | Attitude::Dozing | Attitude::Resting | Attitude::Startled if moving => {
                Attitude::Easy
            }
            other => other,
        }
    }

    /// Whether a bird's wings are out: flying -- its feet off the ground and
    /// off the water in one of the three thoughts that fly (`walk`'s
    /// `aloft`) -- or opening for a take-off. See `Attitude::Flying`.
    ///
    /// **Not every moment its feet are off the ground.** A duck bobbing on
    /// its pond, or one dropped a tenth of a block onto it, is off the ground
    /// and not afloat for a tick at a time, and wings drawn open whenever the
    /// feet were up flicked open and shut on the water all afternoon.
    ///
    /// **...and every moment it is coming down through the air under its own
    /// wings**, whatever it is thinking. A fright that ends in mid-air leaves
    /// the bird to `graze`, and a bird whose nest flight has arrived lets the
    /// spring take it the last two blocks; both were drawn with their wings
    /// shut, falling ("птицы падают"). What tells a bird letting itself down
    /// from a duck bobbing a tenth of a block off its pond is that it is
    /// *going* somewhere: across or down at more than a duck's bob.
    fn wings_open(&self) -> bool {
        let up = !self.on_ground && !self.afloat && !self.wet;
        let flying = matches!(self.mind, Mind::Flee | Mind::Homing | Mind::Soar) && up;
        let gliding = up && (self.velocity.1 < -WINGS_UNDER_SINK || self.velocity.0.hypot(self.velocity.2) > WINGS_UNDER_SPEED);
        self.species.flies() && (flying || gliding || self.spreading > 0.0)
    }

    /// Where a swing at this animal has to land -- centre and radius.
    pub fn hit_box(&self) -> ((f32, f32, f32), f32) {
        (
            (
                self.at().0,
                self.at().1 + self.frame().height * 0.5,
                self.at().2,
            ),
            self.frame().height.max(self.frame().width) * 0.5,
        )
    }

    /// How far a point is from this animal's *box*, in its own frame.
    ///
    /// Zero inside it. **The box rather than a sphere, and the animal's
    /// frame rather than the world's**, because these creatures are all
    /// about twice as long as they are wide: a sphere big enough to hold
    /// a deer end to end is also that wide, and one sized to its width
    /// leaves its head and tail outside. The client aims at the drawn
    /// silhouette (see `entities::aimed_at`), so a swing at a deer's
    /// flank connected on screen and missed on the wire.
    ///
    /// The box comes from `Species::half_extents`, which is the shared
    /// answer both sides use.
    fn distance_to_box(&self, from: (f32, f32, f32)) -> f32 {
        let (half_x, half_y, half_z) = self.species.half_extents();
        // ...at its size: a fawn is not hit a foot beside itself.
        let (half_x, half_y, half_z) = (half_x * self.size(), half_y * self.size(), half_z * self.size());
        // Centred where the client draws it: on the position the
        // snapshot carries, which is the animal's own middle in the
        // model's frame (see `animal_model::append_part`). The two have
        // to be the same box or a swing lands on one side and not the
        // other.
        let centre = (self.at().0, self.at().1 + self.frame().height * 0.5, self.at().2);
        let (dx, dy, dz) = (from.0 - centre.0, from.1 - centre.1, from.2 - centre.2);
        // Into the animal's frame: turn the offset by minus its yaw, so
        // "along" is always the same axis whichever way it is facing.
        let (sin, cos) = (-self.yaw).sin_cos();
        let along = dx * cos - dz * sin;
        let across = dx * sin + dz * cos;
        let outside = (
            (along.abs() - half_z).max(0.0),
            (dy.abs() - half_y).max(0.0),
            (across.abs() - half_x).max(0.0),
        );
        (outside.0 * outside.0 + outside.1 * outside.1 + outside.2 * outside.2).sqrt()
    }

    /// Where it looks from: nine tenths of the way up, in the middle.
    ///
    /// Used at both ends of a line of sight -- what an animal sees from,
    /// and (for a player, with `EYE_HEIGHT` instead) what it looks at.
    /// The feet would put the ray through every tuft of grass on the
    /// meadow; the top of the head would see over a wall the animal's
    /// eyes are below.
    fn eye(&self) -> (f32, f32, f32) {
        (
            self.at().0,
            self.at().1 + self.frame().height * 0.9,
            self.at().2,
        )
    }

    /// Writes down a place it was hurt.
    ///
    /// **A second blow near an old one lengthens the memory rather than
    /// adding a second entry.** That is what "struck twice at the same
    /// water" means to the herd: one strike is bad luck and the meadow
    /// is worth coming back to in five minutes; two is a hunter who has
    /// found a spot, and the herd moves its range for twice as long.
    /// The `min` keeps a long fight from making a place taboo for an
    /// hour -- an animal that never forgets is one the player has to
    /// kill to be rid of (compare `Species::grudge_seconds`).
    fn remember_danger(&mut self, at: (f32, f32)) {
        let same = self
            .dangers
            .iter_mut()
            .find(|d| (d.at.0 - at.0).hypot(d.at.1 - at.1) <= SAME_PLACE);
        if let Some(danger) = same {
            danger.left = (danger.left + DANGER_MEMORY).min(DANGER_MEMORY * 2.0);
            return;
        }
        if self.dangers.len() >= DANGERS_REMEMBERED {
            // The one it minds least makes room.
            if let Some((index, _)) = self
                .dangers
                .iter()
                .enumerate()
                .min_by(|a, b| a.1.left.total_cmp(&b.1.left))
            {
                self.dangers.swap_remove(index);
            }
        }
        self.dangers.push(Danger { at, left: DANGER_MEMORY });
    }

    /// The remembered danger nearest to where it is standing, as an
    /// offset from it, if one is inside `DANGER_RADIUS`.
    fn danger_underfoot(&self) -> Option<(f32, f32)> {
        self.dangers
            .iter()
            .map(|d| (d.at.0 - self.at().0, d.at.1 - self.at().2))
            .filter(|(dx, dz)| dx * dx + dz * dz <= DANGER_RADIUS * DANGER_RADIUS)
            .min_by(|a, b| (a.0 * a.0 + a.1 * a.1).total_cmp(&(b.0 * b.0 + b.1 * b.1)))
    }

    /// Is this a hostile animal in the second after a charge -- blown,
    /// and turning round?
    ///
    /// **Public, and pure**, so that whoever works out what a blow is
    /// worth (`lib::hunting_damage` and its caller) can ask the same
    /// question `strike` already answers for itself through
    /// `exposed_back`. `Recover` is the only state it is true in: a
    /// charge that is still running is a straight line moving away from
    /// you at speed, and a watching boar is facing you.
    pub fn is_turning(&self) -> bool {
        self.species.is_hostile() && self.mind == Mind::Recover
    }

    /// Is `from` behind this animal while it is turning round?
    ///
    /// Behind is the mirror of `GORE_ARC`: more than a hundred and
    /// twenty degrees off the nose, so the sixty degrees either side of
    /// its tail. The moment it exists for is the one after a sidestep --
    /// the boar has run through where you were and has its back to
    /// where you are -- and `strike` charges `BACKSTAB` for it. A player
    /// standing beside a turning boar is not behind it; a player it has
    /// already turned to face is not either, which is why the window is
    /// about a second long and not the whole of `Recover`.
    pub fn exposed_back(&self, from: (f32, f32, f32)) -> bool {
        if !self.is_turning() {
            return false;
        }
        let (dx, dz) = (from.0 - self.at().0, from.2 - self.at().2);
        let flat = (dx * dx + dz * dz).sqrt();
        if flat < 1e-4 {
            return false;
        }
        let (sin, cos) = self.yaw.sin_cos();
        (dx * cos + dz * sin) / flat < -GORE_ARC
    }
}

/// A blow an animal landed on somebody.
///
/// Carries the species because the message a player reads has to name
/// the animal that killed them, and the tick loop has no other way to
/// find out which one it was: by the time it reads this list the
/// simulation has moved on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Blow {
    pub victim: primitive_shared::protocol::PlayerId,
    pub damage: f32,
    pub species: Species,
    /// Where the animal was when it struck: what a raised shield is asked
    /// about (`fight::shield_takes`), and which way an ostrich's kick
    /// throws a person (the tick loop's `KICK_SHOVE`).
    pub from: (f32, f32, f32),
}

/// What happened to an animal that was struck.
#[derive(Debug, Clone, PartialEq)]
pub enum Struck {
    /// Nothing there, or out of reach.
    Missed,
    /// Hurt, and still standing.
    Hurt,
    /// Dead. Carries *what* died and where, and nothing about what to
    /// leave on the ground: that is decided by whoever handles the death
    /// (`lib::lay_carcass`), because it depends on the cell it fell
    /// in -- a carcass where there is ground for one, the old heap of
    /// meat over water. This used to carry `Species::drops` directly,
    /// which made the heap the only possible outcome.
    Killed { species: Species, at: (f32, f32, f32) },
}

/// One living animal's feet, for the prints it leaves (`Animals::walkers`).
#[derive(Debug, Clone, Copy)]
pub struct Walking {
    pub id: EntityId,
    pub species: Species,
    pub growth: f32,
    pub feet: (f64, f64, f64),
    pub on_ground: bool,
}

/// Everything alive in the world.
pub struct Animals {
    /// Actions between ticks need the same date line as the simulation.
    pub(crate) wrap: primitive_shared::wrap::Wrap,
    animals: Vec<Animal>,
    /// How many animals have ever been born here. **Not the id they are
    /// replicated under** -- see `protocol::EntitySource` -- and
    /// deliberately still the number `spread` is hashed from, so that
    /// giving ids a source did not quietly re-roll the pace and the
    /// drift of every animal in every seeded world.
    next_ordinal: u64,
    /// Seconds until the spawner tries again.
    next_spawn: f32,
    /// No wild births either: see `hold_spawning`.
    births_held: bool,
    spawned: u64,
    killed: u64,
    despawned: u64,
    rng: Rng,
    /// Who appeared and who went, since the tick loop last asked.
    ///
    /// **A queue rather than a callback**, and that is the whole of why
    /// it exists. Spawning and despawning both happen inside `step`,
    /// with this structure's mutex held, and nothing may call into a mod
    /// with a lock held (see `logic::mods`). So the ids are written down
    /// here and the tick loop drains them once the lock is gone, which
    /// is the same shape the blows already use.
    births: Vec<(EntityId, (f32, f32, f32))>,
    deaths: Vec<EntityId>,
    /// Deaths the world dealt rather than anybody's blow: a fall, a fire,
    /// held breath, the last of a poisoned spear's paste. See
    /// `take_fallen`.
    fallen: Vec<Death>,
    /// Where a body was driven onto sharpened stakes this step, for the tick
    /// loop to tell everybody near (`ServerMessage::Staked`) -- drained like
    /// `births`, and for their reason: the step holds this lock, and the
    /// telling takes the registry's.
    staked: Vec<(f64, f64, f64)>,
    /// The dead, going down: bodies kept for `FALL_SECONDS` after the blow,
    /// moved by nothing but gravity and their last shove, and sent with
    /// `Attitude::Dying`. **A list of their own**, and that is what makes a
    /// dying body inert without a test in every rule: nothing that walks the
    /// living -- `survey`, `strike`, `within`, the spawner's ceiling -- ever
    /// sees one. When the fall is over the body goes into `fallen` with the
    /// place it came to rest, which is where its carcass is laid.
    falling: Vec<Animal>,
    /// The world's day count as the tick loop last gave it (`calendar`), and
    /// the days that have gone by since the step last used them. `None` until
    /// the loop says: an `Animals` nobody gives a calendar to -- most tests --
    /// has no young growing and none born.
    calendar: Option<f32>,
    days_pending: f32,
    /// The season, off the same calendar: young come in the spring.
    season: primitive_shared::season::Season,
    /// Who is holding a lit torch, as of the last time the tick loop
    /// said. See `carrying_fire`.
    fire_bearers: Vec<PlayerId>,
    /// What the tick loop last said about each player -- facing, working,
    /// posture, health. See `PlayerSign` and `player_signs`.
    signs: Vec<PlayerSign>,
    /// Who has a shield up, and which way they face. See
    /// `wounds::circles_the_guard`.
    guards: Vec<(PlayerId, f32)>,
    /// Every player's movement, for their gait. See `Track` and `GAIT_WINDOW`.
    tracks: Vec<Track>,
    /// The wind, as (x, z) scaled by its strength -- `raft::Wind::vector`.
    /// Calm until the tick loop says otherwise (`feel_wind`).
    wind: (f32, f32),
    /// **Kept animals nobody is near**, with the world day each was left on.
    ///
    /// Out of the simulation, off the wire, and not forgotten: see
    /// `forget_the_distant`, which puts them here, and `unpark`, which brings
    /// them back when somebody comes within `UNPARK_DISTANCE` -- with the
    /// days they were alone in them (`Keeping::pass_days`), so a flock left
    /// for a week is a flock that was not fed for a week.
    parked: Vec<(Animal, f32)>,
    /// Where a kept animal left a pat of dung this step, for the tick loop to
    /// write into the world -- this file cannot (see `staked` for the shape).
    dung: Vec<(f64, f64, f64)>,
    /// A bite out of the haystack in this cell, one entry a bite, for the
    /// tick loop to take out of the world (see `dung` for why this file
    /// cannot). See `Keeping::winter_through`.
    hay_eaten: Vec<(i32, i32, i32)>,
    /// Counts `keep_the_kept`'s calls, so a hungry animal with no stack in
    /// reach looks for one every `MANGER_LOOK_EVERY` of them and not every
    /// tick. See `stacks_in_reach`.
    manger_clock: u32,
    /// The night a raid on the pens was last rolled for: see `raid_the_pens`.
    raided: Option<i64>,
    /// The night a sleeper was last found: see `find_the_sleeper`.
    found_sleeper: Option<i64>,
    /// What `find_the_sleeper`'s dice show instead of a roll, for a
    /// scenario that has to know what the night will do. **The dice, not the
    /// odds**: a rigged roll of nought still finds nobody by a fire, whose
    /// odds are nought, so a test that rigs it is still asking the bed. A
    /// hook, not a setting: nothing but a test sets it.
    sleeper_dice: Option<f32>,
    /// What dead horses left on the ground this step -- saddle, bags and the
    /// load in them (`horse::Gear::left_behind`) -- for the tick loop to throw
    /// down as items, which this file cannot do (see `staked`).
    spilled: Vec<Spilled>,
    /// Who a monkey robbed this step, and which monkey did it, for the tick
    /// loop to take out of their pack -- this file has no inventories. See
    /// `raid` and `take_thefts`.
    thefts: Vec<(PlayerId, EntityId)>,
    /// Whether it is raining on the world, for the kept horses standing out
    /// in it (`husbandry::EXPOSED_CONDITION_PER_DAY`). Told by the tick loop.
    raining: bool,
    /// Meat lying on the ground, handed in by the tick loop for the foxes
    /// (`meat_lying`).
    meat_lying: Vec<(f32, f32, f32)>,
    /// Water that moved lately, and how many seconds more it is remembered,
    /// for the beavers (`hear_running_water`).
    running_water: Vec<((i32, i32, i32), f32)>,
    /// What the animals did to the world this tick (`take_edits`).
    edits: Vec<woods::Edit>,
    /// Who a python has hold of this tick, and where they are held
    /// (`take_holds`).
    holds: Vec<snakes::Held>,
    /// Foxes with their jaws on meat, and where it lay (`take_meat_taken`).
    meat_taken: Vec<(EntityId, (f32, f32, f32))>,
    /// Line-of-sight rays cast since the world started. Test-only, for the
    /// budget test.
    #[cfg(test)]
    rays_cast: u64,
    /// How many times `survey` has done its full O(n) neighbour scan --
    /// herd centre, quarry, threat -- since the world started, rather
    /// than just the alarm check every animal gets every tick.
    ///
    /// Test-only, and it exists to prove that scan is actually being
    /// skipped for animals that are not about to think this tick (see
    /// `survey`'s doc comment) rather than merely being documented to.
    #[cfg(test)]
    full_neighbour_scans: u64,
}

impl Default for Animals {
    fn default() -> Self {
        Self::new()
    }
}

/// A death nobody swung for: what died, and where it fell.
///
/// The same two facts `Struck::Killed` carries, for the same reason:
/// what a death leaves behind is the caller's decision, not the
/// animal's. It used to be a list of stacks with a position each,
/// which baked "a heap of meat" into the only place a mod could kill
/// something from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Death {
    pub species: Species,
    pub at: (f32, f32, f32),
    /// How grown it was: a young one leaves a small heap rather than its
    /// species' carcass (`youth::leaves_carcass`).
    pub growth: f32,
    /// A sheep killed with its fleece off (`Animal::shorn`): its carcass is
    /// laid with the fleece already taken, so it gives no wool.
    ///
    /// **The wool came off the knife twice before.** A ewe sheared this
    /// morning and butchered this afternoon gave the two of the shearing and
    /// then three more off the carcass -- which made shearing a sheep and
    /// then eating it strictly better than either, and the regrowth that is
    /// the whole reason to keep her (`husbandry`) worth nothing.
    pub shorn: bool,
    /// Which way it faced as it went down, in radians: the carcass lies along
    /// the quarter nearest it (`carcass::choose`), so the body the client
    /// rolls over is already lying where the block will draw it.
    pub yaw: f32,
    /// Which animal it was, for the arrows still in it: they go into the
    /// carcass where they went into the animal (`Arrows::into_carcass`).
    /// `None` for a body nobody had an id for -- a fox's kill, dropped.
    pub body: Option<EntityId>,
}

#[cfg(test)]
#[path = "animals_tests.rs"]
mod tests;
