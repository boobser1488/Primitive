//! Falling blocks (sand).
//!
//! Runs on the server, because the world is the server's: a client
//! simulating its own sand would disagree with everyone else's within a
//! second, and any client could then claim sand had landed wherever it
//! liked.
//!
//! ## Shape of the simulation
//!
//! A work queue of coordinates to re-examine, and a short list of
//! blocks currently in the air. A block edit pushes the cells that
//! could newly be unsupported; each tick pops a bounded number of them,
//! and any that turn out to be floating sand leave the grid. Leaving
//! pushes the cell above (whatever was resting on it is now unsupported
//! too), so a whole column peels away over several ticks -- one block
//! per tick per column -- rather than all at once.
//!
//! Two properties this shape buys:
//!
//! * **Bounded work per tick.** A player hollowing out a desert can't
//!   stall the tick loop; the queue just drains over more ticks.
//! * **Nothing is lost.** A block is in the grid or it is in the air,
//!   never neither. A chunk evicted mid-fall leaves the block waiting
//!   in the air until the chunk comes back (see `land`), and a save
//!   finishes every fall before it writes (see `ground_all`) -- both
//!   because the alternative, taken twice by earlier versions of this
//!   file, is a block that simply stops existing.
//!
//! ## Falling blocks are entities
//!
//! A block that starts falling is removed from the world and becomes a
//! **falling-block entity**: a position and a velocity, integrated every
//! tick and replicated to nearby clients, which draw it smoothly between
//! ticks. When it lands it turns back into a block.
//!
//! The earlier version teleported the block down one cell every few
//! ticks. That reads as stuttering, and it also meant the block existed
//! in the world grid the whole way down, so it briefly blocked whatever
//! was below it. An entity has neither problem: the grid cell is empty
//! while it's in the air, and the client interpolates the motion.
//!
//! ## Rock that has been let go of
//!
//! Sand falls because the table says it falls. Stone does not, and must
//! not: a cave roof the generator made has to stay up forever with
//! nobody holding it. And yet a roof somebody has *dug out from under*
//! should come down, because the whole reason to carry logs into a mine
//! is that it might. The two are reconciled by asking the question only
//! at the moment a block is removed. `on_block_changed` records the
//! changed cell as a possible **hole**; if it is air when it is examined,
//! the cell above it is judged by `is_unsupported`, and a cell that fails
//! is let go exactly the way sand is -- it leaves the grid and becomes
//! the same kind of entity. Nothing else is touched: the stone next to
//! it that nobody dug under is never asked, which is the whole of why an
//! untouched cavern is safe to walk into.
//!
//! What "unsupported" means is `Looseness`. How far a collapse may
//! spread from the cell that was dug is `MAX_COLLAPSE_REACH`. What a
//! block does to whoever is standing under it is `strikes`. And what a
//! player carries into a mine to stop all of it is a pit prop, whose
//! reach up the column it stands in is `PROP_REACH`.

use std::collections::VecDeque;

use primitive_shared::protocol::{
    entity_id, BlockChange, EntityId, EntityKind, EntitySource, EntityState,
};
use primitive_shared::types::{
    block_kind, block_weight, can_be_displaced_by_falling, is_affected_by_gravity, is_air,
    is_collidable, is_partial, merge_layers, with_layers, BlockId, BLOCK_AIR, BLOCK_CLAY,
    BLOCK_COAL_ORE, BLOCK_COBBLESTONE, BLOCK_COPPER_ORE, BLOCK_DIRT, BLOCK_GRANITE, BLOCK_GRASS,
    BLOCK_IRON_ORE, BLOCK_LIMESTONE, BLOCK_SANDSTONE, BLOCK_STONE, BLOCK_TIN_ORE, CHUNK_SIZE_Y,
};

/// Cells examined per pass. Generous -- the check is a couple of cached
/// block lookups -- but finite.
pub const MAX_CHECKS_PER_PASS: usize = 512;
/// Gravity for falling entities, blocks per second squared.
const GRAVITY: f32 = -24.0;
/// Terminal speed, so a block dropped from the sky doesn't tunnel
/// through the ground between ticks.
const MAX_FALL_SPEED: f32 = -18.0;
/// A block never falls further than this in one tick, whatever the
/// timestep -- the guarantee that the landing check can't be skipped.
const MAX_STEP: f32 = 0.9;
/// Hard cap on the queue. A pathological edit pattern should degrade
/// into "some sand doesn't fall" rather than into unbounded memory.
const MAX_QUEUE: usize = 64 * 1024;

/// How many cells *sideways* a collapse may spread from the cell that
/// was dug. Zero would drop only the cell directly over the hole; this
/// lets the roof around it follow, one ring per tick, and then stop.
///
/// The count is of horizontal hops only. A vacated cell asking about
/// the cell above it inherits the hop count rather than spending one,
/// so a free-standing pillar whose base is knocked out comes all the
/// way down instead of losing two blocks and hanging there -- a stone
/// column floating in a cave being the kind of thing a player
/// photographs and posts. What bounds the *upward* chain is not this
/// number but the order of work: the cell above a vacated one is judged
/// while the ring around it is still in place, so it sees a span of one
/// and holds. Only a genuine stub -- fewer neighbours than
/// `Looseness::min_neighbours` -- keeps going up, and a stub is finite.
///
/// Two is the figure because it is the smallest that reads as a
/// collapse rather than a single block dropping out of the roof, and
/// with it the most a single dig can bring down is the thirteen roof
/// cells within two hops (a Manhattan ball of radius two). A player
/// who keeps digging under a wide roof restarts the count with every
/// block, which is exactly the decision the mechanic is there to put in
/// front of them; a mountain does not get to make it on its own.
pub const MAX_COLLAPSE_REACH: u8 = 2;

/// Health taken per unit of block weight per block fallen (see
/// `crush_damage`). Health runs to twenty. Stone weighs 2.4, so a
/// roof cell dropping onto a player's head from directly above -- the
/// commonest case, and the one that counts as a fall of one -- takes
/// about a sixth of their health, and the same stone from three cells
/// up takes half. A block of dirt from one cell is under two, which is
/// a sting and a warning rather than an injury.
const CRUSH_DAMAGE_PER_WEIGHT_PER_BLOCK: f32 = 1.4;
/// Every blow counts as having fallen at least this far. A roof cell
/// let go from directly above a player's head has travelled a fifth of
/// a block by the time it touches them, and a stone that weighs 2.4 and
/// hurts for nought point three is not a stone landing on a head.
const MIN_CRUSH_FALL: f32 = 1.0;
/// The most one block can take. Two short of full health, so a single
/// block from the roof of a tall cavern leaves a healthy player alive
/// and a second one does not: a collapse kills, one rock does not, and
/// the player who was hurt gets to decide whether to stay under it.
const MAX_CRUSH_DAMAGE: f32 = 18.0;

/// How readily a kind of rock lets go once something has been dug out
/// from under it.
///
/// Two grades rather than a number per block, because the question a
/// player asks at a face is "is this dirt or is this stone" and the
/// answer has to be the same one the rule gives. The figures are the
/// mechanic: **a two-wide tunnel holds in anything, a three-wide one
/// falls in dirt, a five-wide one falls in stone**, and a log standing
/// floor to ceiling anywhere along the width resets the count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Looseness {
    /// Boards and brick: what a player put up themselves.
    ///
    /// **The grade that was deliberately missing, and now is not.** The
    /// rule used to end at rock, on the argument that a plank roof is a
    /// thing a player built to *stop* a collapse -- which made a
    /// floating floor thirty boards wide, held up by nothing, the
    /// cheapest structure in the game. Timber holds far better than
    /// stone and it does not hold forever: six clear cells of board
    /// span themselves, and the seventh wants a post under it or a peg
    /// through it.
    ///
    /// A pegged board is not on this list at all (see
    /// `types::is_pegged`): it is fastened, so it holds whatever the
    /// span, which is the whole of what a peg buys.
    Built,
    /// Stone, ore, cobble and the sedimentary stones.
    Firm,
    /// Dirt and clay.
    Loose,
}

impl Looseness {
    /// A roof cell with fewer solid neighbours than this at its own
    /// height is a stub sticking out over the hole, and drops however
    /// short the span. Two for stone means a corner holds and a lone
    /// tongue does not; three for dirt means the corner of a dirt cliff
    /// slides off when you dig under it, which is what dirt does.
    fn min_neighbours(self) -> usize {
        match self {
            // One for timber, and that is the difference between a
            // board and a rock: a plank nailed to one neighbour is a
            // cantilever and stays up, which is why a porch roof can
            // stick out over a doorway at all. A board with *nothing*
            // beside it is a board lying in the air.
            Looseness::Built => 1,
            Looseness::Firm => 2,
            Looseness::Loose => 3,
        }
    }

    /// The widest open span, measured the *short* way across, whose
    /// roof holds itself up. One more and it comes down.
    ///
    /// The short way, because that is how a roof works: a corridor one
    /// wide and forty long is held by the two walls a metre apart, and
    /// measuring it the long way would drop the roof of every tunnel
    /// anyone dug for more than five blocks -- which was the first
    /// version, and it made mining impossible rather than dangerous.
    fn max_span(self) -> i32 {
        match self {
            // Six: a room six across can be roofed in boards with
            // nothing in the middle of it, which is a hut, and the
            // seventh cell is where a post or a peg becomes the
            // decision. Deliberately wider than stone -- a beam spans
            // and a rock arch does not -- and deliberately finite, so
            // that a hall is something a player has to *engineer*.
            Looseness::Built => 6,
            Looseness::Firm => 4,
            Looseness::Loose => 2,
        }
    }

    /// How well this grade carries *other* material laid under it, as a
    /// number that only ever gets compared. Timber over rock over
    /// earth, which is the order of `max_span` and not an accident: a
    /// thing that spans further is a thing that bears better. See
    /// `bears_over`, the only caller.
    fn strength(self) -> u8 {
        match self {
            Looseness::Built => 3,
            Looseness::Firm => 2,
            Looseness::Loose => 1,
        }
    }
}

/// The materials that can be let go of, and how loose each is.
///
/// The one list, so that "what collapses" is answered in one place.
/// **Sand and gravel are not in it and do not need to be**: the block
/// table already has them falling the moment their floor goes, which is
/// a stricter rule than any here. Leaves, snow and the rest are not
/// structure at all. Anything absent is never let go, which is the safe
/// direction -- a material that should collapse and does not is a
/// missing feature; one that collapses and should not is a lost house.
///
/// **Boards and brick were added in 1.5** and are the reason this is no
/// longer called `rock_looseness`. Until then the only thing that fell
/// was the world, and everything a player put up stood on nothing
/// forever; a floor could be run out over a canyon a board at a time.
/// Timber is generous (see `Looseness::Built`) and it is not free, and
/// what makes it free is a peg or a post -- which is a decision at
/// every joint rather than a number going up.
///
/// **A pegged board is deliberately not on the list.** Neither is a
/// log, which is the post itself, nor the workbench, chest, kiln and
/// the rest of the built furniture: a thing you put in a room is not
/// the room.
pub fn material_looseness(block: BlockId) -> Option<Looseness> {
    // **A rotten board holds like earth**, pegged or not: a peg in punk
    // holds nothing, and a span of it wants something under it every other
    // cell. Asked first, because a pegged board is otherwise not on this
    // list at all. See `primitive_shared::weathering` -- the three stages
    // before this are the warning that it is coming.
    if primitive_shared::weathering::is_rotten(block) {
        return Some(Looseness::Loose);
    }
    // **The ground's rocks, rubble and soils hold as what they stand in for**
    // (`ground::as_common`): a new rock is stone, a rock's cobble is cobble,
    // a soil is dirt -- except the soils that hold a wall (laterite, frozen
    // earth), which are firm, as their rows say by not falling.
    let kind = block_kind(block);
    if kind >= 512 {
        if primitive_shared::ground::is_soil(kind) && !primitive_shared::blocks::definition(kind).falls {
            return Some(Looseness::Firm);
        }
        let common = primitive_shared::ground::as_common(kind);
        if common != kind {
            return material_looseness(common);
        }
        if primitive_shared::ground::rock_of(kind).is_some() {
            return Some(Looseness::Firm);
        }
        if primitive_shared::wood::is_planks(kind) {
            return Some(Looseness::Built);
        }
    }
    match block_kind(block) {
        BLOCK_STONE | BLOCK_COBBLESTONE | BLOCK_SANDSTONE | BLOCK_LIMESTONE | BLOCK_GRANITE
        | BLOCK_COAL_ORE | BLOCK_COPPER_ORE | BLOCK_TIN_ORE | BLOCK_IRON_ORE => {
            Some(Looseness::Firm)
        }
        BLOCK_DIRT | BLOCK_GRASS | BLOCK_CLAY => Some(Looseness::Loose),
        // Dry turf is turf: loose earth under a dry skin. So is turf torn
        // at a slope's crown and earth split by a drought (`upheaval`,
        // `drought`): a picture changed, not the ground.
        primitive_shared::types::BLOCK_DRY_TURF
        | primitive_shared::types::BLOCK_CRACKED_TURF
        | primitive_shared::types::BLOCK_CRACKED_EARTH => Some(Looseness::Loose),
        primitive_shared::types::BLOCK_PLANKS
        | primitive_shared::types::BLOCK_BIRCH_PLANKS
        | primitive_shared::types::BLOCK_FIR_PLANKS
        | primitive_shared::types::BLOCK_SAXAUL_PLANKS
        | primitive_shared::types::BLOCK_BRICKS => Some(Looseness::Built),
        _ => None,
    }
}

/// Does a block laid *in* a roof carry the run of `grade` under it?
///
/// **Something that cannot be let go at all does**: a log, a pegged
/// board, a chest, a pillar of anything the collapse rule has never
/// heard of. That is the beam a player lays across a gallery, and it is
/// the older half of this rule.
///
/// **So does anything stronger than what is being measured**, which is
/// the half that arrived when boards became structural. A plank beam in
/// a rock roof still ends a rock run -- timber spans further than stone
/// and always did -- but a rock lintel does not end a *plank* run, and
/// a seam of dirt in a stone roof never ended one either. Without the
/// comparison a plank in a stone roof stopped supporting it the moment
/// planks could fall, which is a mining mechanic quietly deleted by a
/// building one.
fn bears_over(block: BlockId, grade: Looseness) -> bool {
    match material_looseness(block) {
        None => true,
        Some(other) => other.strength() > grade.strength(),
    }
}

/// What counts as holding a roof up, whether standing under the open
/// span or sitting beside a roof cell.
///
/// Any full solid cube, not only wood. A log is what a player *carries*
/// into a mine, and props are the decision this mechanic exists to
/// create -- but a pillar of stone left standing when the room was dug
/// holds the roof just as well, and a rule that said otherwise would
/// have the roof fall on a player who had been careful. Water, a torch,
/// a tuft of grass and a dropped stack hold nothing, and neither does a
/// layer of snow, which is not a cube.
fn holds_a_roof(block: BlockId) -> bool {
    is_collidable(block)
}

/// A cell that changed and may now be air with rock over it.
#[derive(Debug, Clone, Copy)]
struct Hole {
    x: i32,
    y: i32,
    z: i32,
    /// Horizontal hops from the cell that was dug. See
    /// `MAX_COLLAPSE_REACH`.
    hops: u8,
}

/// Which table a struck body's id belongs to.
///
/// Players and animals are numbered by different authorities and a
/// player's id can equal an animal's, so an id alone is not an identity
/// and a block that hit player three must not think it has already hit
/// animal three.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyKind {
    Player,
    Animal,
}

/// Something a falling block can land on. The caller says who is where;
/// the simulation says what fell through them.
#[derive(Debug, Clone, Copy)]
pub struct Body {
    pub kind: BodyKind,
    pub id: u64,
    /// The bottom centre of the box, as a player's position is.
    pub feet: (f32, f32, f32),
    pub half_width: f32,
    pub height: f32,
}

/// A block hit somebody. Data rather than an effect, for the same reason
/// block changes are: what a blow *does* -- the armour, the death
/// screen, the carcass -- belongs to the tick loop.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Blow {
    pub kind: BodyKind,
    pub id: u64,
    pub block: BlockId,
    /// Blocks fallen before it touched them, after the floor of
    /// `MIN_CRUSH_FALL`.
    pub fallen: f32,
    pub damage: f32,
}

/// How much a block hurts, from what it weighs and how far it fell.
///
/// Weight times distance, because those are the two things a player
/// can see: a big rock from high up is the one to be afraid of. The
/// weight is the table's, which is the same figure the fall-damage maths
/// charges a player for carrying it -- so a block hurts the same whether
/// it lands on you or you land with it. The cap and the floor are
/// `MAX_CRUSH_DAMAGE` and `MIN_CRUSH_FALL`.
pub fn crush_damage(block: BlockId, fallen: f32) -> f32 {
    (block_weight(block) * fallen.max(MIN_CRUSH_FALL) * CRUSH_DAMAGE_PER_WEIGHT_PER_BLOCK)
        .min(MAX_CRUSH_DAMAGE)
}

/// What the death screen says. Rock crushes, boards come in, and
/// everything else that falls -- sand, gravel, dirt, clay -- buries.
pub fn crush_cause(block: BlockId) -> &'static str {
    match material_looseness(block) {
        Some(Looseness::Firm) => "was crushed by falling rock",
        // A roof of boards landing on someone is neither rock nor
        // earth, and the death screen saying so is most of what tells
        // a player that their own house did it.
        Some(Looseness::Built) => "was crushed by a collapsing roof",
        _ => "was buried under falling earth",
    }
}

/// The world operations the simulation needs. A trait so the logic can
/// be tested against a plain HashMap instead of a live sharded world.
pub trait BlockWorld {
    /// `None` means "not loaded" -- the simulation then leaves the cell
    /// alone rather than generating terrain to answer.
    fn block(&self, gx: i32, gy: i32, gz: i32) -> Option<BlockId>;
    fn set(&self, gx: i32, gy: i32, gz: i32, block: BlockId);

    /// **The water a cell holds beside its block** (`primitive_shared::held`),
    /// in eighths, or `None` where it is not loaded -- what the water reads of
    /// a hollow log. A world that keeps no such layer holds none, and its
    /// holders are dry walls with ends.
    fn held(&self, gx: i32, gy: i32, gz: i32) -> Option<u8> {
        self.block(gx, gy, gz).map(|_| 0)
    }

    /// Writes it. A world that keeps no such layer drops the write -- so the
    /// water's arithmetic never puts water into a holder in one (`logic::water`
    /// asks [`BlockWorld::keeps_held`] first).
    fn set_held(&self, _gx: i32, _gy: i32, _gz: i32, _depth: u8) {}

    /// Does this world keep held water at all? Where it does not, a holder is
    /// a wall to the water, open ends and all, so water is never written into
    /// a layer that would lose it.
    fn keeps_held(&self) -> bool {
        false
    }

    /// Which biome a column is, if this world can say.
    ///
    /// **Only the animals ask**, and they ask once per spawn attempt: a
    /// savanna is not on the blocks -- its turf is a meadow's turf and its
    /// trees are two hundred and forty columns apart -- so the spawner has
    /// to ask the generator which country a spot is in (see
    /// `Species::lives_in`). The server's `World` answers from its
    /// generator; everything else keeps the default and is taken for a
    /// meadow (`logic::animals::UNKNOWN_COUNTRY`).
    ///
    /// **A default method on the trait the animals already hold**, and the
    /// two alternatives were worse. A closure passed to `Animals::step` is a
    /// fourth argument threaded through a hundred test calls and every host
    /// a mod builds, for one question asked every few seconds. Reading the
    /// country off the blocks -- the way `wooded` reads a forest -- cannot
    /// be done at all, for the reason above.
    fn biome(&self, _gx: i32, _gz: i32) -> Option<primitive_shared::worldgen::Biome> {
        None
    }

    /// How warm and how wet this cell is, 0..1, if this world can say.
    ///
    /// **Only the wildfire asks**, and it asks one question of it: is the
    /// weather over this fire water or is it a desert's dust
    /// (`weather::Precipitation`). A storm that put out a fire in the
    /// middle of the sand because a shower was falling in a marsh forty
    /// chunks away is the bug this exists to prevent.
    ///
    /// A default method for `biome`'s reason -- a closure threaded
    /// through every test world and every mod's host, for a question
    /// asked of a cell that is already on fire. `None` is temperate: the
    /// answer every test world gives and the one that keeps the rain
    /// behaving as it always did.
    fn climate(&self, _gx: i32, _gy: i32, _gz: i32) -> Option<(f32, f32)> {
        None
    }

    /// How this world closes east to west (`primitive_shared::wrap`): what
    /// every simulation that moves a thing takes its x back into the range
    /// with after the move, so an animal that trots over the date line is
    /// at the west end of the range and not a stride past the east end.
    ///
    /// A default method for `biome`'s reason: every test world and every
    /// mod's host is a plane, and the server's `World` is the one that can
    /// be a planet.
    fn wrap(&self) -> primitive_shared::wrap::Wrap {
        primitive_shared::wrap::Wrap::PLANE
    }

    /// How hard a drought is biting this cell now, 0..1 (`drought::severity`).
    ///
    /// **On the trait the fire, the field and the herd already hold**, for
    /// `climate`'s reason: each of them asks it of a cell it is already
    /// looking at, and a drought threaded through each of their steps as an
    /// argument would be a fourth parameter on a hundred test calls. The
    /// server's `World` answers from the seed, its clock and the place;
    /// everything else -- every test world -- has no drought, which keeps
    /// every rule exactly as it was without one.
    fn drought(&self, _gx: i32, _gy: i32, _gz: i32) -> f32 {
        0.0
    }
}


/// A block in mid-air.
#[derive(Debug, Clone)]
pub struct FallingEntity {
    pub id: EntityId,
    pub block: BlockId,
    /// Position of the block's minimum corner.
    ///
    /// **x and z in `f64`**, because they are a column and a column is a
    /// whole number: an `f32` holds every whole number to sixteen million and
    /// every other one past it, and on an Earth-sized planet the server keeps
    /// x out to twenty million (`primitive_shared::wrap`). A grain of sand
    /// let go at an odd column out there landed in the even one beside it. y
    /// is the height of a world two hundred and fifty-six tall, and stays.
    pub x: f64,
    pub y: f32,
    pub z: f64,
    pub velocity_y: f32,
    /// Where it started falling from, for how hard it hits.
    pub start_y: f32,
    /// Where it was at the end of the previous tick. The sweep between
    /// that and `y` is what `strikes` tests, because a block moving
    /// nearly a whole cell a tick can cross a crouching player between
    /// two positions without being *at* either of them.
    prev_y: f32,
    /// Who it has already hit. A block takes several ticks to fall
    /// through a body and hits it once.
    struck: Vec<(BodyKind, u64)>,
}

impl FallingEntity {
    /// A block that has just left the cell `(gx, gy, gz)`.
    pub fn new(id: EntityId, block: BlockId, gx: i32, gy: i32, gz: i32) -> Self {
        Self {
            id,
            block,
            x: f64::from(gx),
            y: gy as f32,
            z: f64::from(gz),
            velocity_y: 0.0,
            start_y: gy as f32,
            prev_y: gy as f32,
            struck: Vec::new(),
        }
    }

    pub fn state(&self) -> EntityState {
        EntityState {
            id: self.id,
            kind: EntityKind::FallingBlock { block: self.block },
            x: self.x,
            y: f64::from(self.y),
            z: self.z,
        }
    }

    /// Everybody this block's movement since the last tick passed
    /// through, hit once each.
    fn strike(&mut self, bodies: &[Body], blows: &mut Vec<Blow>) {
        // Narrowed for the test against the bodies, which are narrowed the
        // same way (`geometry::narrow`): a decision, not a place.
        let (gx, gz) = (self.x.floor() as f32, self.z.floor() as f32);
        let low = self.y.min(self.prev_y);
        let high = self.y.max(self.prev_y) + 1.0;
        for body in bodies {
            if self.struck.contains(&(body.kind, body.id)) {
                continue;
            }
            let (bx, by, bz) = body.feet;
            // Strict on every side, the same test `crush_anyone_under`
            // uses for a felled trunk: a player standing on the block
            // that left from under their feet is *touching* it and is
            // not under it.
            let hit = bx + body.half_width > gx
                && bx - body.half_width < gx + 1.0
                && bz + body.half_width > gz
                && bz - body.half_width < gz + 1.0
                && high > by
                && low < by + body.height;
            if !hit {
                continue;
            }
            self.struck.push((body.kind, body.id));
            let fallen = (self.start_y - self.y).max(MIN_CRUSH_FALL);
            blows.push(Blow {
                kind: body.kind,
                id: body.id,
                block: self.block,
                fallen,
                damage: crush_damage(self.block, fallen),
            });
        }
    }
}

#[derive(Default)]
pub struct FallingBlocks {
    queue: VecDeque<(i32, i32, i32)>,
    /// Cells that changed and may be holes with rock over them. Kept
    /// apart from `queue` because the two ask different questions of a
    /// cell: `queue` asks "are *you* sand with nothing under you", this
    /// asks "is the cell *above* you rock with nothing under it" -- and
    /// only of a cell that is air, which is how a placed block and a
    /// removed one are told apart without `on_block_changed` having to
    /// be told which it was.
    holes: VecDeque<Hole>,
    entities: Vec<FallingEntity>,
    /// Blocks that came to rest during the last `advance_entities`,
    /// kept until `strikes` has looked at them. A block that lands in
    /// the same tick it passes through a player would otherwise be gone
    /// before anyone asked whether it hit them -- and the roof cell
    /// directly over a player's head lands within a tick or two.
    landed: Vec<FallingEntity>,
    /// This simulation's own count of the blocks it has put in the air.
    /// **Not the id it replicates them under** -- see
    /// `protocol::EntitySource` for the collision that distinction
    /// exists to prevent.
    next_ordinal: u64,
    dropped: u64,
}

impl FallingBlocks {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn pending(&self) -> usize {
        self.queue.len() + self.holes.len()
    }

    /// Whether `strikes` could have anything to say: something is in
    /// the air, or landed since the last step. Lets the tick loop skip
    /// gathering every player's position on the ticks -- nearly all of
    /// them -- when nothing is falling.
    pub fn may_strike(&self) -> bool {
        !self.entities.is_empty() || !self.landed.is_empty()
    }

    /// Total blocks that have finished falling, for `/stats`.
    pub fn dropped(&self) -> u64 {
        self.dropped
    }

    pub fn entities(&self) -> &[FallingEntity] {
        &self.entities
    }

    pub fn entity_count(&self) -> usize {
        self.entities.len()
    }

    /// Entity snapshots within `radius` blocks of a point -- the same
    /// interest filtering players get, so a distant sandslide costs a
    /// player nothing.
    pub fn nearby_states(&self, centre: (f32, f32, f32), radius: f32) -> Vec<EntityState> {
        let radius_squared = radius * radius;
        self.entities
            .iter()
            .filter(|e| {
                let (dx, dy, dz) =
                    ((e.x - f64::from(centre.0)) as f32, e.y - centre.1, (e.z - f64::from(centre.2)) as f32);

                dx * dx + dy * dy + dz * dz <= radius_squared
            })
            .map(|e| e.state())
            .collect()
    }

    /// Call after any block change. Queues the cell itself (it may be
    /// sand that can now fall) and the cell above it (whatever was
    /// resting on the old block may now be unsupported) -- and the cell
    /// itself once more as a possible hole, in case it is now air with
    /// rock over it.
    ///
    /// Every change, not only removals, because the caller does not say
    /// which it was and nothing here can tell from a coordinate. The
    /// hole check settles it later by looking: a cell that is not air
    /// when examined was not dug out, and is dropped without its roof
    /// ever being asked about. That is what keeps a torch placed under a
    /// natural cave roof from bringing the roof down -- the changed
    /// cell holds a torch, so it is no hole.
    pub fn on_block_changed(&mut self, gx: i32, gy: i32, gz: i32) {
        self.push(gx, gy, gz);
        // **Every cell a prop in this one could have been holding**, not
        // only the one directly over it (`PROP_REACH`). A prop broken out
        // of a gallery has to drop the sand two cells over its head in the
        // same breath, and the cell that sand is in is not adjacent to
        // anything that changed. Two extra cells on the queue per edit,
        // each answered by one lookup and `is_affected_by_gravity` saying
        // no -- which is the whole of what it costs.
        //
        // **Cells and not holes.** A hole pushed up the column would ask
        // the *rock* roof three cells over any dug cell whether it is still
        // supported, and a natural chamber's roof is wider than anything
        // holds itself up over: digging the floor of a cave you had walked
        // through would bring its ceiling down on you. Only a block that
        // falls of its own accord -- sand, gravel, a spadeful of earth --
        // is let go this way, and that is a block that was already
        // unsupported the moment the post went.
        for step in 1..=PROP_REACH {
            self.push(gx, gy + step, gz);
        }
        self.push_hole(gx, gy, gz, 0);
    }

    /// **Earth going over the edge of a slope** (`logic::upheaval`): the
    /// block at `from` leaves the grid, and goes into the air one column out
    /// -- in the open cell at `over`, the same height -- to fall down the face
    /// and lie wherever it lands, on whatever is there.
    ///
    /// Sideways and then down, rather than down where it stood, because a
    /// slide is earth leaving a hillside: dropped in its own column it would
    /// land on the cell under it, which is the hill, and nothing would have
    /// moved. What it carries is `carried` -- a torn sod comes down as earth,
    /// not as a sod.
    ///
    /// Refused (and nothing changes) if `over` is not a cell a falling block
    /// can be in, or either cell is not loaded: the slope keeps that cell,
    /// which is the direction every refusal in this file goes.
    pub fn throw_over<W: BlockWorld + ?Sized>(
        &mut self,
        world: &W,
        from: (i32, i32, i32),
        over: (i32, i32),
        carried: BlockId,
    ) -> Vec<BlockChange> {
        let (gx, gy, gz) = from;
        if world.block(gx, gy, gz).is_none() || !world.block(over.0, gy, over.1).is_some_and(can_be_displaced_by_falling) {
            return Vec::new();
        }
        world.set(gx, gy, gz, BLOCK_AIR);
        self.next_ordinal += 1;
        self.entities.push(FallingEntity::new(
            entity_id(EntitySource::FallingBlock, self.next_ordinal),
            carried,
            over.0,
            gy,
            over.1,
        ));
        // What rested on it, and the rock it may have been under, by the
        // ordinary rules -- the slope's own cell is a hole like any other.
        self.push(gx, gy + 1, gz);
        self.push_hole(gx, gy, gz, 0);
        vec![BlockChange { global_x: gx, global_y: gy, global_z: gz, block_id: BLOCK_AIR }]
    }

    /// **A roof that has sagged as far as it will** (`logic::upheaval`): the
    /// roof cell at `at` is let go exactly as if the cell under it had just
    /// been dug -- the same entity, the same ring of neighbours asked after
    /// it (`MAX_COLLAPSE_REACH`), the same crush for whoever is under. A
    /// sagging roof is a dig nobody made, and the rule that already decides
    /// what follows a dig decides what follows this.
    ///
    /// Refused if the cell is not roof material (`material_looseness`), if a
    /// post now stands under it, or if it is not loaded: a player who heard
    /// the creak and set a prop has been heard.
    pub fn let_go_roof<W: BlockWorld + ?Sized>(&mut self, world: &W, at: (i32, i32, i32)) -> Vec<BlockChange> {
        let (gx, gy, gz) = at;
        let Some(roof) = world.block(gx, gy, gz) else {
            return Vec::new();
        };
        if material_looseness(roof).is_none() || propped_from_below(world, gx, gy, gz) {
            return Vec::new();
        }
        if !world.block(gx, gy - 1, gz).is_some_and(is_air) {
            return Vec::new();
        }
        let mut changes = Vec::new();
        self.let_go(world, gx, gy, gz, roof, 0, &mut changes);
        changes
    }

    fn push(&mut self, gx: i32, gy: i32, gz: i32) {
        if gy < 0 || gy >= CHUNK_SIZE_Y as i32 || self.pending() >= MAX_QUEUE {
            return;
        }
        self.queue.push_back((gx, gy, gz));
    }

    fn push_hole(&mut self, x: i32, y: i32, z: i32, hops: u8) {
        // The roof is the cell above, so a hole in the top layer of the
        // world has none. The cap is `MAX_QUEUE` across *both* queues
        // -- `pending` is their sum -- so that what the simulation can
        // be made to hold did not double the day holes were added.
        if y < 0 || y + 1 >= CHUNK_SIZE_Y as i32 || self.pending() >= MAX_QUEUE {
            return;
        }
        self.holes.push_back(Hole { x, y, z, hops });
    }

    /// Advances the simulation by `dt` seconds.
    ///
    /// Two halves: cells to re-examine (does anything start falling?)
    /// and entities already in the air (do they land?).
    pub fn step<W: BlockWorld + ?Sized>(&mut self, world: &W, dt: f32) -> Vec<BlockChange> {
        self.step_budgeted(world, dt, MAX_CHECKS_PER_PASS)
    }

    /// The same, with the number of cells to examine handed in.
    ///
    /// The budget is the whole of what makes this safe to run on a tick
    /// loop, so it belongs to the caller: when several mechanics share
    /// a tick they have to share the work as well (see
    /// `logic::simulation`). `step` keeps the figure this simulation
    /// ran at on its own for its whole life.
    pub fn step_budgeted<W: BlockWorld + ?Sized>(
        &mut self,
        world: &W,
        dt: f32,
        budget: usize,
    ) -> Vec<BlockChange> {
        // A quarter of the budget to holes. A hole costs more to judge
        // than a cell of sand -- up to two runs of ten lookups each --
        // and there are far fewer of them: one per edit against the
        // sand queue's two, and most are answered by the first lookup
        // (not air, or nothing above that can fall). Sharing the budget
        // rather than adding to it keeps the tick's ceiling where it was.
        let hole_budget = (budget / 4).max(1);
        let mut changes = self.spawn_new_falls(world, budget.saturating_sub(hole_budget).max(1));
        changes.extend(self.let_go_roofs(world, hole_budget));
        changes.extend(self.advance_entities(world, dt));
        changes
    }

    /// Everything that fell through somebody since the last step, each
    /// body hit once per block. Call after `step`, with where everyone
    /// is; landings from that step are looked at too and then forgotten.
    pub fn strikes(&mut self, bodies: &[Body]) -> Vec<Blow> {
        let mut blows = Vec::new();
        let mut landed = std::mem::take(&mut self.landed);
        if bodies.is_empty() {
            return blows;
        }
        for entity in self.entities.iter_mut().chain(landed.iter_mut()) {
            entity.strike(bodies, &mut blows);
        }
        blows
    }

    /// Finishes every fall that is still in progress, right now.
    ///
    /// **The world is saved as blocks, and a block in mid-air is not
    /// one.** A save taken while a dune was collapsing wrote the cell
    /// the sand had left -- that edit is in the overlay, it was
    /// broadcast, it is real -- and nothing at all about the sand,
    /// which existed only as an entity in memory. Load the world again
    /// and that block is simply not there. `/save`, an operator
    /// stopping the server and a player leaving a singleplayer world
    /// all go through the same routine, so all three lost it.
    ///
    /// The alternative was to teach the save format about things in
    /// mid-air. That is a format change, and worse, it is a second
    /// place a falling block can be wrong -- one that only shows up
    /// after a restart, which is the hardest kind of bug to be handed.
    /// Running the fall out instead costs a few dozen passes over a
    /// handful of entities and leaves the sand exactly where it was
    /// going.
    ///
    /// Blocks whose column is not in the cache stay in the air, because
    /// there is no cell to write them into: `World::set` on an
    /// uncached chunk does nothing. That is the one case this cannot
    /// rescue, and it is the same one `land` cannot.
    pub fn ground_all<W: BlockWorld + ?Sized>(&mut self, world: &W) -> Vec<BlockChange> {
        let mut changes = Vec::new();
        // A block moves at most `MAX_STEP` per pass however large the
        // timestep, so the height of the world divided by that is the
        // most passes any fall can need. Bounded by the clamp rather
        // than by an optimistic guess.
        let passes = (CHUNK_SIZE_Y as f32 / MAX_STEP) as usize + 2;
        for _ in 0..passes {
            if self.entities.is_empty() {
                break;
            }
            changes.extend(self.advance_entities(world, 1.0));
        }
        changes
    }

    /// Looks at queued cells and turns unsupported blocks into entities.
    fn spawn_new_falls<W: BlockWorld + ?Sized>(
        &mut self,
        world: &W,
        budget: usize,
    ) -> Vec<BlockChange> {
        let mut changes = Vec::new();
        let checks = self.queue.len().min(budget);

        for _ in 0..checks {
            let Some((gx, gy, gz)) = self.queue.pop_front() else {
                break;
            };

            let Some(block) = world.block(gx, gy, gz) else {
                continue; // chunk not loaded; forget it rather than guess
            };
            // **A bite does not survive the fall.** A block somebody has
            // been quarrying carries which face they were working and how
            // far in they had got (`dig`), and neither means anything once
            // the cell it was cut in is three cells above: the shape would
            // land bitten out of a face that is now somewhere else, and
            // sitting in the air beside it. A shovelful of half-cut earth
            // that loses its footing collapses into a shovelful of earth.
            //
            // Taken here rather than where it lands, so that everything
            // downstream -- the entity, the block it writes back, the drop
            // if it cannot land -- sees one whole block.
            // ...and **what lands is what there was** (`dig::settled`): a
            // bite that loses its footing comes to rest as a heap of the
            // quarters it still had. It used to fall whole, and once a
            // handful could be heaped a handful over a hole fell as a block
            // and dug out as four.
            let block = primitive_shared::dig::settled(block);
            if !is_affected_by_gravity(block) {
                continue;
            }
            if gy == 0 {
                continue; // bedrock floor
            }

            let Some(below) = world.block(gx, gy - 1, gz) else {
                continue;
            };
            if !can_be_displaced_by_falling(below) {
                continue; // supported
            }
            // **A pit prop holds what is over it**, and it holds it from
            // the floor of the gallery rather than from the cell directly
            // under the roof (`propped_from_below`, `PROP_REACH`).
            //
            // This used to read `is_prop(below)` and it never once fired: a
            // prop is a whole cube by its row (`blocks`), so
            // `can_be_displaced_by_falling` had already answered "supported"
            // a line above and the roof of a one-cell gallery was held by
            // the ordinary floor rule. What was actually broken is the
            // gallery a player can *walk down*: two cells high, the prop on
            // the floor, the sand two cells over its head -- and nothing
            // between them, so the sand came down on the post as if it were
            // not there. A pit prop is a post cut to the height of the
            // gallery; here it is one cell of block and its reach is what
            // says how tall a gallery it was cut for.
            if propped_from_below(world, gx, gy, gz) {
                continue;
            }

            // Leave the grid and become an entity.
            world.set(gx, gy, gz, BLOCK_AIR);
            changes.push(BlockChange {
                global_x: gx,
                global_y: gy,
                global_z: gz,
                block_id: BLOCK_AIR,
            });

            self.next_ordinal += 1;
            self.entities.push(FallingEntity::new(
                entity_id(EntitySource::FallingBlock, self.next_ordinal),
                block,
                gx,
                gy,
                gz,
            ));

            // Whatever was resting on it is now unsupported -- and the
            // cell it left is a hole under whatever *rock* was resting
            // on it: sand under a stone shelf sliding away is a dig
            // nobody made with a pick, and the shelf is asked the same
            // question.
            self.push(gx, gy + 1, gz);
            self.push_hole(gx, gy, gz, 0);
        }

        changes
    }

    /// Looks at queued holes and lets go of any roof cell over one that
    /// has nothing left holding it.
    fn let_go_roofs<W: BlockWorld + ?Sized>(
        &mut self,
        world: &W,
        budget: usize,
    ) -> Vec<BlockChange> {
        let mut changes = Vec::new();
        let checks = self.holes.len().min(budget);

        for _ in 0..checks {
            let Some(hole) = self.holes.pop_front() else {
                break;
            };
            // Air, and only air. Not "anything a block can fall through":
            // a torch under the roof is a change to that cell and not a
            // hole in it, and water that has run into a real hole is
            // examined a tick later than it would have been, once, in
            // the direction that keeps roofs up.
            if !world.block(hole.x, hole.y, hole.z).is_some_and(is_air) {
                continue;
            }
            let roof_y = hole.y + 1;
            let Some(roof) = world.block(hole.x, roof_y, hole.z) else {
                continue;
            };
            let Some(looseness) = material_looseness(roof) else {
                continue;
            };
            if !is_unsupported(world, hole.x, roof_y, hole.z, looseness) {
                continue;
            }
            self.let_go(world, hole.x, roof_y, hole.z, roof, hole.hops, &mut changes);
        }

        changes
    }

    /// Takes a roof cell out of the grid and puts it in the air, then
    /// queues what its going may have undone.
    #[allow(clippy::too_many_arguments)]
    fn let_go<W: BlockWorld + ?Sized>(
        &mut self,
        world: &W,
        gx: i32,
        gy: i32,
        gz: i32,
        block: BlockId,
        hops: u8,
        changes: &mut Vec<BlockChange>,
    ) {
        world.set(gx, gy, gz, BLOCK_AIR);
        changes.push(BlockChange {
            global_x: gx,
            global_y: gy,
            global_z: gz,
            block_id: BLOCK_AIR,
        });
        self.next_ordinal += 1;
        self.entities.push(FallingEntity::new(
            entity_id(EntitySource::FallingBlock, self.next_ordinal),
            block,
            gx,
            gy,
            gz,
        ));

        // Sand that was resting on it, by the ordinary rule.
        self.push(gx, gy + 1, gz);
        // The cell it left is a hole under whatever is above *that*.
        // Same hop count: going up is free (see `MAX_COLLAPSE_REACH`).
        self.push_hole(gx, gy, gz, hops);
        // And the four roof cells beside it now edge a wider opening.
        // Pushed *after* the cell above, so that when the cell above is
        // judged the ring is still in place and it sees a span of one:
        // the order is what stops a collapse climbing.
        if hops < MAX_COLLAPSE_REACH {
            for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                self.push_hole(gx + dx, gy - 1, gz + dz, hops + 1);
            }
        }
    }

    /// Integrates entities and lands the ones that hit something.
    fn advance_entities<W: BlockWorld + ?Sized>(&mut self, world: &W, dt: f32) -> Vec<BlockChange> {
        let mut changes = Vec::new();
        // (index, the cell that stopped it). Keeping the blocking cell
        // rather than re-deriving it later is what makes the resting
        // position exact -- see `land`.
        let mut landed: Vec<(usize, i32)> = Vec::new();
        // Last tick's landings have had their chance to be asked about
        // (see `strikes`); anything still here is from a caller that
        // never asks, and must not accumulate.
        self.landed.clear();

        for (index, entity) in self.entities.iter_mut().enumerate() {
            entity.prev_y = entity.y;
            entity.velocity_y = (entity.velocity_y + GRAVITY * dt).max(MAX_FALL_SPEED);
            // Clamping the step is what makes the landing check sound:
            // without it a fast block could pass through a floor between
            // two ticks and keep going.
            let step = (entity.velocity_y * dt).max(-MAX_STEP);
            let next_y = entity.y + step;

            let cell_below = next_y.floor() as i32;
            let blocked = cell_below < 0
                || world
                    .block(entity.x.floor() as i32, cell_below, entity.z.floor() as i32)
                    .map(|id| !can_be_displaced_by_falling(id))
                    .unwrap_or(true); // unloaded: stop rather than fall into the unknown

            if blocked {
                landed.push((index, cell_below));
            } else {
                entity.y = next_y;
            }
        }

        // Take them out back-to-front so the indices stay valid, then
        // settle them lowest first.
        //
        // The order matters. A collapsing column becomes several
        // entities, and they can be blocked on the same tick; if the
        // upper one is placed first it takes the cell the lower one was
        // going to occupy, and the lower one then has to search *up*
        // past it. Settling from the bottom means each block lands where
        // it actually fell to, and the stack keeps its original order.
        let mut settling: Vec<(FallingEntity, i32)> = landed
            .into_iter()
            .rev()
            .map(|(index, cell_below)| (self.entities.swap_remove(index), cell_below))
            .collect();
        settling.sort_by(|a, b| a.0.y.total_cmp(&b.0.y));

        for (mut entity, cell_below) in settling {
            if let Some(rest_y) = self.land(world, &mut entity, cell_below, &mut changes) {
                // Kept for `strikes`, with its position brought to the
                // cell it was written into so the sweep it is judged by
                // ends where the block actually is.
                entity.y = rest_y as f32;
                self.landed.push(entity);
                continue;
            }
            // **It could not be put down, so it stays in the air.**
            // The only two reasons `land` refuses are a column that is
            // not in the cache and a column with no room in it, and
            // neither is a reason to destroy a block: the entity asks
            // again next tick, and lands the moment the chunk comes
            // back or somebody digs the cell out. Before this it was
            // simply dropped, which is the "the sand just vanished"
            // half of the bug report.
            //
            // The speed goes with it. It has stopped -- against a wall
            // of stone or against a chunk that has not arrived -- and
            // resuming a fall at terminal velocity because it hovered
            // for a minute would put it through the first floor it met.
            entity.velocity_y = 0.0;
            self.entities.push(entity);
        }

        changes
    }

    /// Turns a stopped entity back into a block.
    ///
    /// The resting cell is the one *above* whatever stopped it, which is
    /// not always the cell the entity's own position is in: between the
    /// two, `cell_below + 1` is the authority, because a block may have
    /// been placed under the entity (or another falling block may have
    /// landed there) since its position was last validated.
    ///
    /// If that cell is occupied the search continues upward. That case is
    /// the whole reason this isn't a one-liner: without it, a column of
    /// sand collapsing loses every block but the first, because each one
    /// lands into the cell the one below it just filled and is silently
    /// discarded.
    /// Loose material lands *into* a shallower drift of the same
    /// material rather than on top of it, which is the one thing that
    /// makes layers behave like material rather than like small blocks.
    /// Sand poured onto a half-filled cell fills it; whatever does not
    /// fit carries on up to the next one, exactly as the column search
    /// already did for whole blocks.
    ///
    /// ## It either lands or it waits; it is never destroyed
    ///
    /// `Some(y)` is the cell it was written into. `None` means "not
    /// yet" -- the caller keeps the entity in the air and asks again
    /// next tick. Two things say it:
    ///
    /// * **A cell that is not loaded.** This used to step over such a
    ///   cell and carry on upward, which is wrong twice: it can put the
    ///   block *above* a cell it was entitled to, and when the whole
    ///   column is out of the cache -- a chunk evicted while the block
    ///   was in the air, which is exactly what happens when a player
    ///   mines under a dune and walks away -- every cell answered
    ///   "unknown" and the block was quietly deleted. `set` on an
    ///   uncached chunk does nothing anyway, so there was never a cell
    ///   to land in; waiting is the only answer that keeps the sand.
    /// * **A column with no room in it**, all the way to the roof of
    ///   the world. Then the block hangs where it stopped, which is
    ///   ugly and honest, and it settles the moment anything opens up.
    ///
    /// ## Why the search is no longer bounded
    ///
    /// It used to give up after eight cells and drop the block on the
    /// floor, on the argument that searching further is O(height²) when
    /// a tall tower lands, and that a block which cannot find a home
    /// within a few cells is in a pocket somebody sealed on purpose.
    ///
    /// The first half of that is wrong: the search stops at the *first*
    /// opening, and for a tower landing on its own stack that is one
    /// cell up. The whole column is only walked when the whole column
    /// is solid, which is the case that used to lose the block. The
    /// second half is a preference, and it was paid for in blocks that
    /// ceased to exist -- a price the rest of this file (see
    /// `nothing_is_created_or_destroyed_by_falling`) refuses to pay.
    /// Resting on top of a pillar you built is surprising; a desert
    /// that evaporates when disturbed is a bug.
    fn land<W: BlockWorld + ?Sized>(
        &mut self,
        world: &W,
        entity: &mut FallingEntity,
        cell_below: i32,
        changes: &mut Vec<BlockChange>,
    ) -> Option<i32> {
        let gx = entity.x.floor() as i32;
        let gz = entity.z.floor() as i32;
        // The search starts at the cell that *stopped* it, not above
        // it: loose material lands into a shallower drift of the same
        // material, and that drift is exactly the thing that stopped
        // it. Anything it cannot merge with is stepped over by the loop
        // below, so a block landing on stone still comes to rest on top
        // of the stone as it always did.
        let start = cell_below.max(0);
        let mut carried = entity.block;

        for gy in start..CHUNK_SIZE_Y as i32 {
            let Some(occupant) = world.block(gx, gy, gz) else {
                // Not loaded, so not a cell anything can be written
                // into -- and not a cell that may be stepped over
                // either, because the answer might have been "yes".
                // Wait for the chunk instead, carrying whatever is
                // left after any partial fill on the way up.
                entity.block = carried;
                return None;
            };

            // **A layer of fallen snow is pressed out by what lands on it**,
            // as a block a player sets on it is (`types::layer_placement`).
            // Stepped over like stone, the sand of a collapse, the earth of
            // a thaw's landslide or a quake's rock came to rest in the cell
            // over the drift -- hanging up to three quarters of a block in
            // the air over the snow, and over the ground once it thawed.
            // Not in `can_be_displaced_by_falling` itself: that is also the
            // list the water reads as "water may be here", and a stream
            // must not wash a snowdrift away cell by cell.
            let landed = if can_be_displaced_by_falling(occupant) || primitive_shared::dig::is_snow_layer(occupant) {
                carried
            } else if let Some((merged, spilled)) =
                is_partial(occupant).then(|| merge_layers(occupant, carried)).flatten()
            {
                if spilled > 0 {
                    // Fill this cell and take the rest upward.
                    world.set(gx, gy, gz, merged);
                    changes.push(BlockChange {
                        global_x: gx,
                        global_y: gy,
                        global_z: gz,
                        block_id: merged,
                    });
                    self.push(gx, gy, gz);
                    carried = with_layers(carried, spilled);
                    continue;
                }
                merged
            } else {
                continue; // something solid and unrelated; keep looking up
            };

            world.set(gx, gy, gz, landed);
            self.dropped += 1;
            // **And a lip under it is packed whole** (`types::packs_a_lip`),
            // as under a block a player sets there or a felled trunk: the
            // spoil of a landslide comes down a slope of lips, and every
            // block of it stood a quarter or more over the turf with
            // daylight under it. After the write, so a lip under a block
            // that did not land stays a lip.
            if let Some(packed) = world.block(gx, gy - 1, gz).and_then(|under| primitive_shared::types::packs_a_lip(landed, under)) {
                world.set(gx, gy - 1, gz, packed);
                changes.push(BlockChange { global_x: gx, global_y: gy - 1, global_z: gz, block_id: packed });
            }
            // It may itself be unsupported (a block was mined out from
            // under it mid-fall), and whatever is above it now has
            // something to rest on.
            self.push(gx, gy, gz);
            self.push(gx, gy + 1, gz);
            changes.push(BlockChange {
                global_x: gx,
                global_y: gy,
                global_z: gz,
                block_id: landed,
            });
            return Some(gy);
        }

        // Solid from here to the roof of the world. Nothing to do but
        // hold on to it -- see this function's doc comment. What it
        // holds is what is left: a landing that filled two cells on its
        // way up and ran out of column would otherwise put the whole
        // original block back in the air and quietly mint material.
        entity.block = carried;
        None
    }
}

/// How far over a pit prop the thing it holds may be, in cells.
///
/// **Three: a gallery a player walks down with a pack on, and its roof.**
/// A prop is one cell of block and a real pit prop is a post cut to the
/// height of the working, so the reach is what says how tall a working one
/// post was cut for. Two would hold nothing but a crawl; four and a
/// chamber a player can jump in is held up by a stick on the floor, which
/// is the point at which a post stops being a decision. Past three the
/// answer is a pillar -- props stack, and a stack of them is a pillar
/// (`types::BLOCK_PROP`).
pub const PROP_REACH: i32 = 3;

/// Is `(gx, gy, gz)` standing over a pit prop, with nothing but air
/// between them?
///
/// Air and only air: anything else in the column is either holding the
/// cell up by itself or is a roof of its own, and in both cases the post
/// under it is not what the question is about. Unloaded stops the walk for
/// the reason everything in this file stops at unloaded -- the other guess
/// drops rock on the strength of a chunk nobody can see.
fn propped_from_below<W: BlockWorld + ?Sized>(world: &W, gx: i32, gy: i32, gz: i32) -> bool {
    for step in 1..=PROP_REACH {
        match world.block(gx, gy - step, gz) {
            Some(block) if primitive_shared::types::is_prop(block) => return true,
            Some(block) if is_air(block) => {}
            _ => return false,
        }
    }
    false
}

/// Whether a roof cell -- rock at `(gx, gy, gz)` with a hole under it
/// -- has lost what was holding it up.
///
/// Two ways to fail, either of which is enough. **Too few neighbours**:
/// fewer than `Looseness::min_neighbours` solid cells beside it at its
/// own height, so it is a stub hanging out over the hole. **Too wide a
/// span**: the open run under the roof through the hole, measured the
/// short way across, is wider than `Looseness::max_span`.
///
/// Anything not loaded counts as support. The other guess drops rock
/// on the strength of a chunk nobody can see, and a chunk that arrives
/// later and turns out to have been solid cannot put it back.
fn is_unsupported<W: BlockWorld + ?Sized>(
    world: &W,
    gx: i32,
    gy: i32,
    gz: i32,
    looseness: Looseness,
) -> bool {
    // **A post under it holds it, whatever its neighbours are doing.** The
    // span test below would agree -- a propped run is one cell wide -- but
    // the neighbour test would not: a single cell of roof over a post at
    // the end of a working has no neighbours at all, and it is the one
    // cell most obviously being held up.
    if propped_from_below(world, gx, gy, gz) {
        return false;
    }
    let neighbours = [(1, 0), (-1, 0), (0, 1), (0, -1)]
        .into_iter()
        .filter(|&(dx, dz)| {
            world
                .block(gx + dx, gy, gz + dz)
                .is_none_or(holds_a_roof)
        })
        .count();
    if neighbours < looseness.min_neighbours() {
        return true;
    }
    let span = span_under(world, gx, gy, gz, 1, 0, looseness)
        .min(span_under(world, gx, gy, gz, 0, 1, looseness));
    span > looseness.max_span()
}

/// **How hard a roof cell is working**, for the slow sag
/// (`upheaval::roof_strain`): `None` for a cell that will stand for ever --
/// not roof material, timber a player put up (judged when it was built, and
/// never again on a clock), propped from below, or a span short of the
/// limit -- and the strain otherwise.
///
/// The roof cell is `(gx, gy, gz)` and the open cell under it must be air;
/// the span is measured exactly as the collapse measures it (`span_under`),
/// so "holds today" and "creaks tomorrow" are one ruler with one mark moved.
pub fn roof_strain_at<W: BlockWorld + ?Sized>(world: &W, gx: i32, gy: i32, gz: i32) -> Option<u8> {
    let roof = world.block(gx, gy, gz)?;
    let looseness = material_looseness(roof)?;
    if looseness == Looseness::Built {
        return None;
    }
    if !world.block(gx, gy - 1, gz).is_some_and(is_air) || propped_from_below(world, gx, gy, gz) {
        return None;
    }
    let span = span_under(world, gx, gy, gz, 1, 0, looseness).min(span_under(world, gx, gy, gz, 0, 1, looseness));
    primitive_shared::upheaval::roof_strain(span, looseness.max_span())
}

/// How many open cells in a row lie under continuous rock along one
/// axis, through the cell beneath the roof cell `(gx, gy, gz)`.
///
/// The run continues while the cell at the hole's height can be fallen
/// through and nothing over it is *bearing*. Either kind of support
/// ends it: a log (or a pillar of anything solid) standing floor to
/// ceiling stops it from below, and a plank or a log laid *in* the roof
/// stops it from above -- which is what makes a beam every few blocks
/// as good as a pillar every few blocks, and the two together the
/// mining a player learns to do.
///
/// Rock over a run cell does not end it, being the very thing in
/// question, and **neither does a gap where the roof has already
/// gone**. The first version stopped the run at a gap, reading "no
/// rock above" as "no roof to hold up", and a collapse then never
/// spread: the roof cell beside the one that had just dropped measured
/// its span up to the hole and found it short. A hole in the roof is
/// the opposite of a support.
///
/// Never looks further than one past the widest span anything holds:
/// the answer beyond that is the same, and a run measured to the end
/// of a long gallery on every edit would be the mechanic's whole cost.
fn span_under<W: BlockWorld + ?Sized>(
    world: &W,
    gx: i32,
    gy: i32,
    gz: i32,
    dx: i32,
    dz: i32,
    looseness: Looseness,
) -> i32 {
    let far_enough = Looseness::Firm.max_span() + 1;
    let mut run = 1;
    for sign in [1, -1] {
        for step in 1..=far_enough {
            let (x, z) = (gx + dx * step * sign, gz + dz * step * sign);
            // ...and a run cell with a post standing under it is not
            // open: the prop ends the span exactly as a pillar of stone
            // does, from wherever in the gallery it was set
            // (`propped_from_below`).
            let open = world.block(x, gy - 1, z).is_some_and(can_be_displaced_by_falling)
                && !propped_from_below(world, x, gy, z);
            // Unloaded counts as bearing, as everywhere in this file.
            let bearing_above = world
                .block(x, gy, z)
                .is_none_or(|b| holds_a_roof(b) && bears_over(b, looseness));
            if !open || bearing_above {
                break;
            }
            run += 1;
        }
    }
    run
}

#[cfg(test)]
#[path = "falling_tests.rs"]
pub(crate) mod tests;

