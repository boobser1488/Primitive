//! Fires in the ground: the pit kiln, the charcoal pit and the firepit,
//! brought across from TerraFirmaCraft -- and what both sides have to agree
//! on about them.
//!
//! ## What TerraFirmaCraft does
//!
//! Read off its field guide and its source (the 1.20 branch), because the
//! guide leaves out the rules that decide whether a structure works.
//!
//! * **The pit kiln** ([guide](https://terrafirmacraft.github.io/Field-Guide/en_us/getting_started/pit_kiln.html),
//!   `PitKilnBlockEntity`, `PitKilnBlock`). Up to four items are placed
//!   into a one-by-one hole; eight straw (or two thatch) go on them, then
//!   eight logs; the top is lit with a firestarter or a thrown torch. It
//!   burns for `pitKilnTicks`, which defaults to 8000 ticks -- eight
//!   in-game hours, fifty real seconds to the hour, so under seven real
//!   minutes -- heating what is inside towards `pitKilnTemperature`,
//!   1400 °C. `isValid` wants all four horizontal neighbours sturdy and
//!   *not flammable*, a sturdy block under it and nothing but air or fire
//!   over it. Invalid mid-burn, it empties its fuel and leaves the items
//!   as they were. The flame is a vanilla fire block on top of the kiln,
//!   and vanilla rain puts that out.
//! * **The firepit** ([guide](https://terrafirmacraft.github.io/Field-Guide/en_us/getting_started/firepit.html)).
//!   One log and three sticks -- and up to five pieces of kindling, each
//!   worth ten per cent more chance -- thrown onto one block and struck
//!   with a firestarter. Four fuel slots, a temperature, cooking; a
//!   ceramic pot or a wrought-iron grill can be set on it
//!   ([pot](https://terrafirmacraft.github.io/Field-Guide/en_us/food/pot.html):
//!   water and three to five foods boil into soup;
//!   [grill](https://terrafirmacraft.github.io/Field-Guide/en_us/food/grill.html):
//!   five cooking slots instead of one).
//! * **The charcoal pit** ([guide](https://terrafirmacraft.github.io/Field-Guide/en_us/metalworking/charcoal_pit.html),
//!   `BurningLogPileBlockEntity`, `BurningLogPileBlock`). Logs are laid as
//!   log piles with shift and right click, and more are pushed into a pile
//!   with a plain right click. Every face of every pile is covered with a
//!   solid, non-flammable block -- or another pile -- and one pile is lit
//!   and covered. A burning pile lights the piles beside it. After
//!   `charcoalTicks`, 18000 by default (eighteen in-game hours), a column
//!   of piles becomes charcoal piles holding `logs × (0.25..0.5)`
//!   charcoal, random, at most eight layers. A face left open sets fire to
//!   the air beside it, and the wood goes up as ordinary fire.
//!
//! ## What the player asked for, which wins
//!
//! > «Выкапывается 1 блок земли в глубину. Кладутся в низ предметы для
//! > обжога и кладётся 8 сена а сверху 8 брёвен. После поджигается и горит
//! > 1 час реального времени.»
//!
//! That is TerraFirmaCraft's kiln, with two things changed, and both of
//! them are the player's and not up for trade here:
//!
//! * **Fibre, not straw.** The player's first words said hay, and hay was
//!   built -- fibre dried on a rack -- and then the player said fibre ("нужно
//!   для печи использовать волокно а не сено"). Fibre is what pulling up
//!   grass gives, so eight of it is a meadow's walk and not eight minutes of
//!   a rack the tanner also wants; an item made only to be burnt in one place
//!   was a step between the meadow and the kiln that decided nothing.
//! * **Fifteen real minutes, not eight game hours.** [`PIT_KILN_SECONDS`].
//!   It was the player's hour first, and the hour was a plan on paper and a
//!   chore in play: the pots were the first clay a player fires, at the
//!   start of a world, and an hour of waiting for them was an hour of
//!   nothing else to do yet. Fifteen minutes is still long enough to be a
//!   plan -- light it and go for clay, flint or ore, and the pots are there
//!   when you come back -- and whether the sky will hold for a quarter of an
//!   hour is still a question you answer before you spend sixteen armfuls of
//!   fuel on it.
//!
//! ## Where this departs from TerraFirmaCraft, and why
//!
//! * **The pottery is fired at the end, not heated on the way.** TFC walks
//!   the items up a temperature curve because its heat is a number items
//!   carry about with them. Nothing here carries heat out of a hearth, and
//!   the player's rule is a sentence with a "then" in it: it burns its
//!   time, and then the pottery is fired. So a kiln that goes out at
//!   fourteen minutes has fired nothing.
//! * **Rain for [`RAIN_PUTS_OUT_SECONDS`], not the first drop.** TFC's
//!   flame is a fire block that rain removes on a random tick, which in
//!   practice is seconds. A short grace says the same thing and tells the
//!   player why: the kiln is announced as guttering before it is gone.
//! * **Flint lights it**, because flint is what lights every fire in this
//!   world (`logic::fire::STRIKER` on the server). There is no thrown
//!   torch: a torch here is lit *from* a fire, never the other way.
//! * **Covering the pit smothers it.** TFC's rule, kept: the cell over a
//!   kiln has to be open. A roof keeps the rain off as long as it is not
//!   lying on the logs -- two cells up is a roof, one cell up is a lid.
//! * **The charcoal pit burns as long as the kiln** ([`CHARCOAL_SECONDS`]),
//!   not TFC's 18:8 against it. At TFC's ratio a charcoal burn would take
//!   more than twice the kiln's, against a campfire that turns three logs
//!   into a lump of charcoal in seconds -- and nobody would dig the pit.
//!   What the pit is for is *yield*, not speed: see [`charcoal_from`].
//! * **Yield is half a charcoal a log, always.** TFC rolls between a
//!   quarter and a half. A roll a player cannot see is a roll they cannot
//!   plan around, and the one decision the pit is -- wood against time --
//!   needs a number to be made against. Half, because the campfire's
//!   recipe gives a third: the pit is the patient way and pays for it.
//! * **An open pile burns to ash** after [`OPEN_PILE_SECONDS`], rather than
//!   setting fire to the air beside it. There is no spreading fire block in
//!   this world, and a pile that quietly became charcoal with a face open
//!   would make covering it a chore with no consequence. Thirty seconds is
//!   the time to strike it on the open face and put the last block over.
//! * **A firepit always catches.** TFC's kindling is a chance, and a
//!   fire that fails at random is not a decision. Three sticks and a log
//!   lying on a cell, struck with flint, is a fire.
//! * **The pot and the grill are not here.** They would be the next thing,
//!   and they need a second kind of container on a hearth; see the report
//!   in `CHANGELOG.md`.
//!
//! ## Why the stage is in the block id and the contents are not
//!
//! Every stage of a kiln -- pottery, fibre, logs, alight -- has to be *seen*
//! by everybody near it, saved with the world and meshed by a client that
//! knows nothing but the chunk. The block id already does all three for
//! free, and its variant field has three bits, which is exactly one of the
//! eight counts. So the counts are ids: [`Stage`] is four kinds with a
//! number in each.
//!
//! What does *not* fit is which pieces of pottery are in the pit -- four
//! slots of four kinds is 256 answers, and a vessel, a mould, a jug and a
//! brick drawn exactly would need a hundred ids or a side channel into the
//! mesher. Three ways were weighed:
//!
//! * **A message of placed items the client meshes with.** Honest, and it
//!   reaches through the chunk streamer, the mesh job's inputs and the
//!   chunk manager, which is three files and a new failure (a chunk meshed
//!   before its pottery arrived) for a picture a player sees for the few
//!   seconds between laying the pots and covering them.
//! * **An id per mixture.** Seventy ids for four pieces of four kinds, each
//!   with a row, a picture entry and a name.
//! * **How many and whether fired, in the id; what, on the server
//!   (chosen).** The pit draws that many small pots, grey raw and red
//!   fired; the server's map holds the real pieces, gives back exactly
//!   those, and fires exactly those.

use crate::types::{
    block_kind, is_air, is_collidable, BlockId, BLOCK_AIR, BLOCK_ASH, BLOCK_BRICK,
    BLOCK_BRICK_RAW, BLOCK_CHARCOAL_PILE, BLOCK_FIBER, BLOCK_JUG, BLOCK_JUG_RAW,
    BLOCK_LOG_PILE, BLOCK_LOG_PILE_LIT, BLOCK_MOULD, BLOCK_MOULD_RAW, BLOCK_PIT_KILN,
    BLOCK_PIT_KILN_FIBRE, BLOCK_PIT_KILN_LIT, BLOCK_PIT_KILN_LOGS, BLOCK_VESSEL, BLOCK_VESSEL_RAW,
    CHUNK_SIZE_Y, VARIANT_SHIFT,
};

/// How many pieces one pit holds: eight, in two tiers of four.
///
/// **It was TerraFirmaCraft's four, and four made the pit a toy.** A player
/// wrote that the pit kiln was nice and useless, because the clay kiln fires
/// a pot in a hundred and ten seconds and the pit took a quarter of an hour
/// for four of them. The owner's answer was to split the work by what each
/// is *for*, as it is in life:
///
/// * **The pit is a bonfire firing**: no structure, a whole load at once,
///   cheap fuel (the same eight fibre and eight logs now fire eight pieces
///   where they fired four, so a piece costs half the wood), and slow and
///   open to the sky -- a quarter of an hour, and rain puts it out. It is
///   what a player with a lot of clay and no kiln does, and what a player
///   with a kiln still does when the load is a dozen pots and bricks and
///   they would rather spend an evening of errands than an evening of logs.
/// * **The kiln is controlled heat** (`hearth::CLAY_BATCH_SECONDS`): dry,
///   steady, one pot at a time in a small chamber, four minutes a piece and
///   a log in the fuel slot most of that time -- and the only thing that
///   gets hot enough for metal. Firing a dozen pots in it is most of an
///   hour at the fire; in a pit it is one load and a walk.
///
/// Rejected: twelve pieces, three tiers. The floor is sixteen sixteenths of
/// a block and a pot is six wide, so a third tier is a stack of pots
/// reaching the logs, and what would have to be drawn there is a heap a
/// player cannot count from the rim. Two tiers of four read as two rows of
/// pots; eight is also the fibre and the logs, so the three numbers on the
/// kiln's recipe are one number.
///
/// Rejected: more breakage in the pit, to pay for the capacity. A piece's
/// chance of cracking is already how wet it went in (`clay`), and the same
/// roll in both kilns is what makes "dry your pots first" one lesson. A flat
/// extra chance for the pit would be a roll a player cannot plan around.
pub const POTTERY_MAX: u8 = 8;
/// How many pieces stand on the floor of the pit, the lower tier. The rest
/// are stacked on those, in the same four places, in the order they went in:
/// the fifth on the first, the sixth on the second.
pub const POTTERY_TIER: u8 = 4;
/// **The second tier, in a spare bit of the id.** The variant field is
/// three bits and had them spent as two for how many (one to four) and one
/// for "fired"; eight pieces and fired or not is four bits. The bit above the
/// kind is free on this kind -- bits ten and eleven are a furniture's wood
/// and a hide frame, a rack and a log already borrow them for a state of
/// their own (`types::HIDE_CURED`) -- so an id with this bit set is the same
/// pit with four more pieces in it: `pieces - 1` is the variant's low two
/// bits, and this bit is the fifth to eighth.
///
/// **Chosen so that every id there has been still means what it meant.** The
/// first sketch put the count in all three variant bits and moved "fired" up
/// here, which read an old save's fired pit of two as a raw pit of six.
///
/// Rejected: a new kind for the second tier. Two of the last free kinds
/// (1006 and 1007, below the modders' 1008) would have gone to a flag, and a
/// fourth picture row, a name and a block definition with it.
pub const PIT_UPPER: BlockId = crate::types::HIDE_CURED;
/// «8 сена», and then fibre in its place -- see the module note.
pub const FIBRE_NEEDED: u8 = 8;
/// «а сверху 8 брёвен».
pub const LOGS_NEEDED: u8 = 8;

/// How long a lit pit kiln burns before its pottery is fired, in seconds.
///
/// **Fifteen minutes of real time.** It was «горит 1 час реального
/// времени», the player's number word for word, and the owner cut it to a
/// quarter after weighing the mechanics one against another: an hour of
/// waiting at the very start of a world, for the first pots, was a chore and
/// not a decision. Not TerraFirmaCraft's eight game hours either: see the
/// module note.
///
/// **Real time is time the server is running.** A multiplayer server
/// keeps running, so there it is the wall clock. A singleplayer server is
/// inside the game and stops when the game is closed, and the kiln stops
/// with it: the seconds left are saved (`logic::pits` on the server) and
/// counted down again from where they were. The rejected reading was the
/// wall clock across a closed game -- light the kiln, quit, come back in
/// a quarter of an hour to finished pots -- which makes the wait a thing you
/// sit out *without playing*, and is the one reading of it in which the
/// rain can never reach the kiln. **Not the game's clock either**: a night
/// slept through moves the sky to morning and not the kiln
/// (`pass_the_night` on the server steps nothing in the ground), so sleeping
/// is not a way to fire pots.
///
/// A double, because a float counting minutes down in twentieths of a
/// second loses whole seconds to rounding before it gets there.
pub const PIT_KILN_SECONDS: f64 = 900.0;

/// How long rain has to fall on an open pit kiln before it is out.
///
/// Long enough that the first drops are news rather than a verdict -- the
/// server says the kiln is getting wet -- and short enough that there is
/// no running for planks: the roof was the decision, and it was made when
/// the kiln was lit.
pub const RAIN_PUTS_OUT_SECONDS: f32 = 20.0;

/// How long a lit log pile takes to become charcoal, in seconds.
///
/// **The kiln's fifteen minutes**, and not TerraFirmaCraft's two and a
/// quarter times it. See the module note: the pit is the way to more
/// charcoal per log, not the way to charcoal soon. It was an hour, with the
/// kiln, and cut with it: iron wants charcoal by the score, and an hour a
/// burn made the pit the chore the campfire's third was supposed to be the
/// alternative to.
pub const CHARCOAL_SECONDS: f64 = 900.0;

/// How long a lit log pile may stand with a face open before it has burnt
/// to ash.
///
/// The pile has to be struck on a face that is open -- nothing reaches a
/// covered one -- so this is the time to strike it and put the last block
/// over. Thirty seconds is a spade of earth with time to spare, and not
/// long enough to burn half of it open and cover the rest.
pub const OPEN_PILE_SECONDS: f32 = 30.0;

/// The most logs one pile holds. One variant field's worth.
pub const PILE_LOGS_MAX: u8 = 8;

/// What a firepit is laid from: TerraFirmaCraft's three sticks and a log.
pub const FIREPIT_STICKS: u32 = 3;
pub const FIREPIT_LOGS: u32 = 1;

/// What firing makes of a piece of raw pottery, or `None` if it is not
/// something a pit kiln fires.
///
/// The same four the kiln fires, and the same answers: a raw vessel is a
/// vessel however it was fired, so what comes out of the ground goes into
/// every recipe the kiln's does.
pub fn fires_into(raw: BlockId) -> Option<BlockId> {
    Some(match block_kind(raw) {
        BLOCK_VESSEL_RAW => BLOCK_VESSEL,
        BLOCK_MOULD_RAW => BLOCK_MOULD,
        BLOCK_JUG_RAW => BLOCK_JUG,
        BLOCK_BRICK_RAW => BLOCK_BRICK,
        _ => return None,
    })
}

/// Is this something a pit kiln takes as pottery?
#[inline]
pub fn is_raw_pottery(block: BlockId) -> bool {
    fires_into(block).is_some()
}

/// Is this a log, for a kiln's fuel or a pile?
///
/// Any wood's log (`wood::is_log`). A stripped log is not: it is timber
/// that has been worked for something, and what the pit gives back when it
/// is broken open is what went in, so there is nothing to gain by taking it.
#[inline]
pub fn is_log(block: BlockId) -> bool {
    crate::wood::is_log(block)
}

/// Whether a thing lying on the ground with its middle at `at` lies in
/// `cell`, for a firepit laid there: in the cell's column of air, **or
/// spilled a hand's width over its edge.**
///
/// Things put down in one place make a heap (the server's `items::Heap`),
/// and a heap is wider than the middle of a cell: the third stick thrown on
/// two comes down on them and slides off, and the log after it does the
/// same. The middle of what slid can be over the line, and a fire laid with
/// three sticks and a log thrown on one spot was a fire short of a log. A
/// hand's width is what a heap spills by, and it does not reach anything
/// laid a cell further on. One answer, asked by the server that takes the
/// makings and by the client that decides whether flint is a strike.
pub fn lies_in(at: (f64, f64, f64), cell: (i32, i32, i32)) -> bool {
    const OVER: f64 = 0.35;
    let (x, z) = (f64::from(cell.0), f64::from(cell.2));
    at.1.floor() as i32 == cell.1 && at.0 >= x - OVER && at.0 < x + 1.0 + OVER && at.2 >= z - OVER && at.2 < z + 1.0 + OVER
}

/// Is this fibre?
#[inline]
pub fn is_fibre(block: BlockId) -> bool {
    block_kind(block) == BLOCK_FIBER
}

/// Where a pit kiln is in being built and burnt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// Pottery on the floor of the pit, one to eight pieces, raw or fired.
    Pottery { pieces: u8, fired: bool },
    /// That much fibre over it, one to eight.
    Fibre(u8),
    /// Eight fibre, and that many logs over it, one to eight.
    Logs(u8),
    /// Alight.
    Burning,
}

/// The variant field of an id, as a number.
#[inline]
fn variant(block: BlockId) -> u8 {
    ((block >> VARIANT_SHIFT) & 0b111) as u8
}

/// An id of this kind with this number in its variant field.
#[inline]
fn with_variant(kind: BlockId, value: u8) -> BlockId {
    kind | (BlockId::from(value & 0b111) << VARIANT_SHIFT)
}

impl Stage {
    /// What stage a block is, if it is a pit kiln at all.
    pub fn of(block: BlockId) -> Option<Stage> {
        let v = variant(block);
        Some(match block_kind(block) {
            BLOCK_PIT_KILN => Stage::Pottery {
                pieces: (v & 0b11) + 1 + if block & PIT_UPPER != 0 { POTTERY_TIER } else { 0 },
                fired: v & 0b100 != 0,
            },
            BLOCK_PIT_KILN_FIBRE => Stage::Fibre(v + 1),
            BLOCK_PIT_KILN_LOGS => Stage::Logs(v + 1),
            BLOCK_PIT_KILN_LIT => Stage::Burning,
            _ => return None,
        })
    }

    /// The id that draws this stage. Counts out of range are clamped
    /// rather than wrapped: a pit asked to show nine pots shows eight, and
    /// never one.
    pub fn block(self) -> BlockId {
        match self {
            Stage::Pottery { pieces, fired } => {
                let held = pieces.clamp(1, POTTERY_MAX) - 1;
                with_variant(BLOCK_PIT_KILN, (held % POTTERY_TIER) | if fired { 0b100 } else { 0 })
                    | if held >= POTTERY_TIER { PIT_UPPER } else { 0 }
            }
            Stage::Fibre(fibre) => with_variant(BLOCK_PIT_KILN_FIBRE, fibre.clamp(1, FIBRE_NEEDED) - 1),
            Stage::Logs(logs) => with_variant(BLOCK_PIT_KILN_LOGS, logs.clamp(1, LOGS_NEEDED) - 1),
            Stage::Burning => BLOCK_PIT_KILN_LIT,
        }
    }

    /// How much fibre is in a pit at this stage.
    pub fn fibre(self) -> u8 {
        match self {
            Stage::Pottery { .. } => 0,
            Stage::Fibre(fibre) => fibre,
            Stage::Logs(_) | Stage::Burning => FIBRE_NEEDED,
        }
    }

    /// ...and how many logs.
    pub fn logs(self) -> u8 {
        match self {
            Stage::Pottery { .. } | Stage::Fibre(_) => 0,
            Stage::Logs(logs) => logs,
            Stage::Burning => LOGS_NEEDED,
        }
    }
}

/// Is this cell a pit kiln, at any stage?
#[inline]
pub fn is_pit_kiln(block: BlockId) -> bool {
    Stage::of(block).is_some()
}

/// A pile of this many logs, unlit.
pub fn log_pile(logs: u8) -> BlockId {
    with_variant(BLOCK_LOG_PILE, logs.clamp(1, PILE_LOGS_MAX) - 1)
}

/// ...and the same pile alight. The count stays in the id, so a burning
/// pile knows its yield whoever is looking at it.
pub fn log_pile_lit(logs: u8) -> BlockId {
    with_variant(BLOCK_LOG_PILE_LIT, logs.clamp(1, PILE_LOGS_MAX) - 1)
}

/// How many logs a pile holds, lit or not; `None` for anything else.
pub fn pile_logs(block: BlockId) -> Option<u8> {
    matches!(block_kind(block), BLOCK_LOG_PILE | BLOCK_LOG_PILE_LIT).then(|| variant(block) + 1)
}

/// Is this a pile of logs, lit or not?
#[inline]
pub fn is_log_pile(block: BlockId) -> bool {
    pile_logs(block).is_some()
}

/// How thick one log of a pile is, in cells: a third, so three lie side by
/// side across the cell and three courses stand in its height.
///
/// **A third and not five sixteenths**, which would have been a whole number
/// to write: at five, a full pile stops a sixteenth under the top of its
/// cell, and the next pile stacked on it -- the charcoal pit is piles on
/// piles -- floats that sixteenth over it with a line of sky between.
pub const PILE_LOG: f32 = 1.0 / 3.0;

/// Where each log of an unlit pile lies, by the order it went on: the
/// corner of its end nearest the cell's origin, (x, y) in cells. Every log
/// runs the whole cell along z.
///
/// **Laid as a woodpile is laid**: three on the ground, the first in the
/// middle so one log is one log lying where it was put down; two in the
/// grooves between them, as round logs settle; three across the top. Three,
/// two, three is the eight a pile holds, and the top course is whole, so a
/// full pile is flat on top -- which is what lets another pile or a spade
/// of earth go on it (`types::has_full_top`).
pub const PILE_LOGS_AT: [[f32; 2]; PILE_LOGS_MAX as usize] = [
    [PILE_LOG, 0.0],
    [0.0, 0.0],
    [2.0 * PILE_LOG, 0.0],
    [0.5 * PILE_LOG, PILE_LOG],
    [1.5 * PILE_LOG, PILE_LOG],
    [PILE_LOG, 2.0 * PILE_LOG],
    [0.0, 2.0 * PILE_LOG],
    [2.0 * PILE_LOG, 2.0 * PILE_LOG],
];

/// The box each log of an unlit pile fills, in cell units: what the mesher
/// draws each log round (`mesh::log_pile_block`) and what a body walks into
/// (`geometry::for_each_block_box`). Nothing for anything else -- a pile
/// alight is drawn as its whole cell of fire, and collides as one.
///
/// **The box follows the count**, and that was a choice between three:
///
/// * *The whole cell, whatever is in it* -- what it was. One log on the
///   ground with a metre of invisible wall round it, which a player steps
///   onto a metre up and cannot see, and aims at a metre of air.
/// * *A height by courses, the whole cell across* -- one box, the collider's
///   cheap path. Still stands a player on air beside a lone log, and the
///   brick courses leave notches no single box has.
/// * *Each log's own box* (chosen). Eight at most, like the slices of a palm;
///   a player steps up one log at a time, walks over a single one, and
///   stands on a full pile as on any block. What a square box does not say
///   is the rounded corners (`mesh::log_pile_block` bevels them a
///   sixteenth) -- no body can get into a sixteenth.
pub fn pile_log_boxes(block: BlockId) -> impl Iterator<Item = ([f32; 3], [f32; 3])> {
    let logs = if block_kind(block) == BLOCK_LOG_PILE { pile_logs(block).unwrap_or(0) } else { 0 };
    PILE_LOGS_AT.iter().take(usize::from(logs)).map(|&[x, y]| ([x, y, 0.0], [x + PILE_LOG, y + PILE_LOG, 1.0]))
}

/// The box round every log of an unlit pile, in cell units: what a ray
/// stops at and the cracks are drawn on, and the height the server's ground
/// probe reads (`types::collision_height`). `None` for anything else.
pub fn pile_extent(block: BlockId) -> Option<([f32; 3], [f32; 3])> {
    pile_log_boxes(block).reduce(|(lo, hi), (from, to)| {
        (std::array::from_fn(|k| lo[k].min(from[k])), std::array::from_fn(|k| hi[k].max(to[k])))
    })
}

/// A heap of this much charcoal.
pub fn charcoal_pile(count: u8) -> BlockId {
    with_variant(BLOCK_CHARCOAL_PILE, count.clamp(1, 8) - 1)
}

/// How much charcoal a heap holds; `None` for anything else.
pub fn charcoal_in(block: BlockId) -> Option<u8> {
    (block_kind(block) == BLOCK_CHARCOAL_PILE).then(|| variant(block) + 1)
}

/// What a pile of this many logs leaves when it has burnt through under
/// cover: half a charcoal a log, rounded down.
///
/// **Against the campfire's third.** The "charcoal" recipe turns three
/// logs into one lump in eight seconds at any fire; the pit turns two into
/// one in a quarter of an hour, with nothing to watch. Wood against time, and the
/// answer depends on where the player lives -- a forest camp burns logs at
/// the fire, a steppe camp digs the pit. A single log gives nothing but
/// ash, which is what one log smothered in a hole gives.
pub fn charcoal_from(logs: u8) -> u8 {
    logs / 2
}

/// What a lit pile leaves when it has burnt through, covered or not.
pub fn burnt_pile(logs: u8, covered: bool) -> BlockId {
    let charcoal = charcoal_from(logs);
    if covered && charcoal > 0 {
        charcoal_pile(charcoal)
    } else {
        BLOCK_ASH
    }
}

/// Does this block give off smoke and sparks the way a hearth does?
///
/// For the client's particles, which look for lit hearths and would
/// otherwise draw a burning kiln as a pile of logs that happens to glow.
#[inline]
pub fn smokes(block: BlockId) -> bool {
    matches!(block_kind(block), BLOCK_PIT_KILN_LIT | BLOCK_LOG_PILE_LIT)
}

/// Can this block be the wall, floor or cover of a fire in the ground?
///
/// **TerraFirmaCraft's two words, "sturdy" and "not flammable".** Sturdy
/// is a whole cell, solid, with a full top -- earth, sand, gravel, stone,
/// brick. Not flammable rules out what fire eats: wood and what is made of
/// it, leaves and plants, anything the fuel table burns, and every stage of
/// the pits themselves (a kiln is not the wall of the kiln next to it).
pub fn is_fireproof(block: BlockId) -> bool {
    use crate::blocks::{definition, Shape, Work};
    let def = definition(block);
    is_collidable(block)
        && crate::types::has_full_top(block)
        && def.shape == Shape::Cube
        // Not `def.foliage`, which is "takes the biome tint" and so is true
        // of turf: it refused every pit dug in a meadow. Leaves are ruled
        // out already, by not being collidable.
        && !def.container
        && !matches!(def.work, Work::Wood | Work::Plant)
        // Turf is `Work::Any` -- it is dug, not cut -- so a pit in a meadow
        // has grass for walls, which is right: TerraFirmaCraft's grass is
        // sturdy and does not burn. Wool is the one whole cube that burns
        // and is not wood.
        && block_kind(block) != crate::types::BLOCK_WOOL
        && !crate::hearth::is_fuel(block)
        && !is_pit_kiln(block)
        && !is_log_pile(block)
        && block_kind(block) != BLOCK_CHARCOAL_PILE
        && !crate::types::is_hearth(block)
}

/// What is wrong with a pit, when something is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Breach {
    /// Nothing, or something that burns, under it.
    Floor,
    /// A side open, or made of something that burns.
    Wall,
    /// Something lying on it.
    Covered,
}

impl Breach {
    /// What the player is told.
    pub fn says(self) -> crate::notice::Notice {
        use crate::notice::Notice;
        match self {
            Breach::Floor => Notice::PitNeedsFloor,
            Breach::Wall => Notice::PitOpenAtSide,
            Breach::Covered => Notice::PitSmothered,
        }
    }
}

/// A neighbour nobody has loaded, so nothing can be said about it.
///
/// A type of its own rather than `()`, so the answer "I cannot see that
/// wall" has a name wherever it is matched -- and so it cannot be mistaken
/// for any other unit a caller happens to be carrying.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unseen;

/// Is the cell at `at` a pit a fire can burn in -- a floor, four walls and
/// nothing on top?
///
/// `look` answering `None` is a cell nobody has loaded, and that is
/// reported as [`Unseen`] rather than as a breach: a kiln in a chunk the
/// server has evicted must not be put out for a wall it cannot see.
pub fn breach(
    look: impl Fn(i32, i32, i32) -> Option<BlockId>,
    at: (i32, i32, i32),
) -> Result<Option<Breach>, Unseen> {
    let (x, y, z) = at;
    let floor = look(x, y - 1, z).ok_or(Unseen)?;
    if !is_fireproof(floor) {
        return Ok(Some(Breach::Floor));
    }
    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        if !is_fireproof(look(x + dx, y, z + dz).ok_or(Unseen)?) {
            return Ok(Some(Breach::Wall));
        }
    }
    if is_collidable(look(x, y + 1, z).ok_or(Unseen)?) {
        return Ok(Some(Breach::Covered));
    }
    Ok(None)
}

/// Would a piece of pottery held at the block `floor` go into a new pit
/// above it?
///
/// The client asks it to decide whether a right click is a use or nothing
/// at all, and the server asks it again before it believes one.
pub fn takes_pottery_above(look: impl Fn(i32, i32, i32) -> Option<BlockId>, floor: (i32, i32, i32)) -> bool {
    let above = (floor.0, floor.1 + 1, floor.2);
    look(above.0, above.1, above.2).is_some_and(is_air) && breach(&look, above) == Ok(None)
}

/// Can the rain reach this cell?
///
/// Straight up, and anything solid is a roof: the fires' rule
/// (`logic::fire::open_to_the_sky` on the server), so a shelter that keeps
/// a campfire alight keeps a kiln alight. Unloaded cells count as open,
/// for the fires' reason.
pub fn open_to_the_sky(look: impl Fn(i32, i32, i32) -> Option<BlockId>, at: (i32, i32, i32)) -> bool {
    let (x, y, z) = at;
    ((y + 1)..CHUNK_SIZE_Y as i32).all(|above| !look(x, above, z).is_some_and(is_collidable))
}

/// Is every face of a pile of logs covered -- by something fireproof, or by
/// another pile?
///
/// [`Unseen`] for a neighbour nobody has loaded, for `breach`'s reason.
pub fn pile_covered(look: impl Fn(i32, i32, i32) -> Option<BlockId>, at: (i32, i32, i32)) -> Result<bool, Unseen> {
    let (x, y, z) = at;
    for (dx, dy, dz) in [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)] {
        let next = look(x + dx, y + dy, z + dz).ok_or(Unseen)?;
        let fine = is_fireproof(next)
            || is_log_pile(next)
            || block_kind(next) == BLOCK_CHARCOAL_PILE;
        if !fine {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Can a pile of logs be laid in this cell?
///
/// Air, over a whole floor. Not only over a fireproof one: a pile is laid
/// first and walled afterwards, and a pile on a plank floor is a pile the
/// cover rule will burn to ash, which is the lesson and not a refusal.
///
/// **A pile goes on a pile only once the one under it is full.** A pile is
/// drawn and collided as the logs in it (`pile_log_boxes`), and a pile of
/// three is a third of a cell tall: another laid over it would hang in the
/// air two thirds of a cell above them. A full pile is flat on top and
/// answers `has_full_top` like any block; a pile alight is its whole cell.
pub fn pile_fits(look: impl Fn(i32, i32, i32) -> Option<BlockId>, at: (i32, i32, i32)) -> bool {
    let (x, y, z) = at;
    look(x, y, z).is_some_and(|here| block_kind(here) == BLOCK_AIR)
        && look(x, y - 1, z).is_some_and(crate::types::has_full_top)
}

/// The ids of every stage, for the tests and for the tables that list
/// blocks by kind.
pub const KINDS: [BlockId; 7] = [
    BLOCK_PIT_KILN,
    BLOCK_PIT_KILN_FIBRE,
    BLOCK_PIT_KILN_LOGS,
    BLOCK_PIT_KILN_LIT,
    BLOCK_LOG_PILE,
    BLOCK_LOG_PILE_LIT,
    BLOCK_CHARCOAL_PILE,
];

/// May an id of this kind carry a number in its variant field?
///
/// Every kind here but the burning kiln spends all eight values. See
/// `types::may_carry_variant`, which asks this.
pub fn carries_variant(kind: BlockId) -> bool {
    matches!(
        block_kind(kind),
        BLOCK_PIT_KILN | BLOCK_PIT_KILN_FIBRE | BLOCK_PIT_KILN_LOGS | BLOCK_LOG_PILE | BLOCK_LOG_PILE_LIT | BLOCK_CHARCOAL_PILE
    )
}

#[cfg(test)]
#[path = "pit_tests.rs"]
mod tests;
