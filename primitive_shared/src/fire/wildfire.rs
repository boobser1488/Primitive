//! Fire that gets loose, the smoke a fire makes indoors, and the torch you
//! stand up: the rules both sides have to agree on. The clocks are the
//! server's (`logic::wildfire` there); what is written here is what a block
//! does when it burns, how far a flame reaches, what fills a room and what
//! a sooty ceiling looks like.
//!
//! ## What the player asked for
//!
//! > «Обугленные текстуры для дерева и возможность его возгорания (например,
//! > костёр случайно поджигает доски).»
//!
//! and, in the same report, smoke that fills a room and soot on the ceiling
//! over a fire. Every one of those is a reason to think about *where* a
//! fire goes, which is the whole of what they are for: a hearth against a
//! plank wall is a risk, a hearth under a roof with no hole in it is a room
//! nobody can sleep in, and a hearth under a stone vault is a black ceiling
//! in a month and nothing worse.
//!
//! ## How a block catches: heat soaks in, and there are no dice
//!
//! The first design was TerraFirmaCraft's and Minecraft's: a chance a
//! second that a flame beside wood sets it alight. It was rejected for the
//! reason `pit` refuses TerraFirmaCraft's firepit dice -- a roll a player
//! cannot see is a roll they cannot plan around. "Is my wall safe beside this
//! hearth" has to have an answer, and with a chance a second the answer is
//! "for a while, probably", which is not one.
//!
//! What is here instead is **heat that soaks in**. Every cell of fuel a
//! flame licks gathers heat at a rate ([`HEARTH_HEAT`], [`BLAZE_HEAT`]),
//! more above a flame than beside it and more downwind than up, and loses it
//! again at [`COOLING_PER_SECOND`] when nothing is licking it. When what it
//! has gathered reaches what that fuel needs ([`Fuel::catch_heat`]) it is
//! alight. So a plank wall beside a campfire catches in about a minute and a
//! log wall in two and a half; a fire moved away after thirty seconds leaves
//! the boards warm, and they cool. A player who sees the wall start to smoke
//! -- the server says so -- has the rest of that minute to move the fire.
//!
//! **Not a perfect wave, though**: each cell's threshold is moved up or down
//! by a quarter by a hash of where it is ([`catch_threshold`]), so a burning
//! wall does not catch plank by plank in lockstep. The hash is of the place,
//! not of the moment, so the same wall catches in the same order every time
//! -- which is still a rule, just not a grid.
//!
//! ## What burns, and what it leaves
//!
//! * **Logs** of any wood, lying or standing ([`Fuel::Log`]): alight as
//!   `BLOCK_BURNING_LOG` for [`LOG_BURN_SECONDS`], then `BLOCK_CHARRED_LOG`.
//! * **Boards**, pegged or not ([`Fuel::Boards`]): `BLOCK_BURNING_PLANKS`,
//!   then `BLOCK_CHARRED_PLANKS`.
//! * **Leaves** ([`Fuel::Leaves`]): `BLOCK_BURNING_LEAVES` for
//!   [`CROWN_BURN_SECONDS`], then gone. **Wool** ([`Fuel::Tinder`]) and the
//!   undergrowth burn as `BLOCK_BURNING_GRASS` for
//!   [`UNDERGROWTH_BURN_SECONDS`]. Both give [`FLARE_HEAT`], more than a
//!   burning trunk: what is thin burns fast and hot.
//! * **Roofs** burn as what they are made of: a thatch is tinder, a roof of
//!   branches is leaves, a plank step is boards. Tiles do not burn, which is
//!   the reason to fire them. See [`fuel`].
//! * **The undergrowth** ([`Fuel::Grass`]) -- every tuft, fern, crop and
//!   bush -- catches in six seconds and leaves ash where it stood. It is the
//!   floor of the world and it is continuous, which is what makes a
//!   burning tree into a burning wood: the fire runs along the ground with
//!   the wind and climbs the next trunk it reaches. **How fast it catches
//!   is the year's answer** ([`seasoning`]): three fifths of the heat in
//!   high summer, half again as much at midwinter. Green timber and
//!   anything the rain has soaked take four times as long
//!   ([`damp_factor`]), which is the reason a wet wall is worth building.
//!
//! ## Why leaves and grass burn for a while, and why fire falls
//!
//! **They used to flash**: a leaf or a tuft that caught went straight to
//! air, and the cell counted as a flame for four seconds. That was twelve
//! of heat to the cell beside it -- about what a leaf needs in spring, so a
//! crown fire lit half its neighbours and died -- and twelve against a
//! trunk's hundred and fifty, so a grass fire could run to the foot of a
//! tree and never climb it, whatever the note above said. With nothing to
//! draw either, a bolt into a dry wood made some leaves vanish and nothing
//! else. Now a crown burns for half a minute and a tuft for twelve seconds,
//! as blocks that give light and carry a flame (`mesh::flame_block`).
//!
//! **And what burns drops** ([`fallen_on`]): a flame licks the first thing
//! under it -- the cell below if it touches, or whatever the burning
//! twigs and leaves land on through the air beneath. Flames used to reach
//! only sideways and up, which is right for a campfire on a plank floor
//! (and a hearth still does not burn down) but meant a crown could never
//! light the trunk it stood on, nor the grass under it, nor a bolt that lit
//! a trunk's top ever reach the rest of it.
//!
//! Char does not burn again. Neither does a hearth, a chest, a tool or
//! furniture: a table beside a fire is not what the player asked about, and
//! a model with no row of its own to burn into would need one per piece.
//!
//! ## Bounded, because a world is not kindling
//!
//! A wildfire that ate a forest while its player was away would be the
//! world punishing somebody for a campfire. Four limits, each a number:
//!
//! * only within [`NEAR_PLAYER`] blocks of somebody does anything soak,
//!   catch or burn down -- a fire nobody is near waits, like a crop;
//! * at most [`MAX_CATCHES_PER_STEP`] cells catch in a second;
//! * at most [`MAX_BURNING`] cells burn at once, and a fire at the cap
//!   spreads no further until something burns out;
//! * **the rain puts out** what it can reach: a burning block under open
//!   sky in rain goes out as char, and fuel under open sky in rain gathers
//!   no heat.
//!
//! ## Smoke, and why it is a room and not a cloud
//!
//! Real smoke would be a fluid. What a player needs to know about it is
//! simpler: **is this room vented**. So a fire's smoke is worked out as the
//! air it can reach going sideways and up ([`smoke_room`]) -- a flood fill
//! of at most [`ROOM_MAX_CELLS`] cells, and only when asked (every
//! [`SMOKE_STEP_SECONDS`]). Air that reaches [`ROOM_MAX_RISE`] blocks over
//! the fire, or more cells than that, has found the sky: the fire is vented
//! and there is no smoke. Air that does not is a room, and the room fills
//! towards a thickness set by how big it is ([`smoke_target`]). A window, a
//! door left open or a hole in the roof is a vent, which is the decision:
//! warmth kept in, or air let in.
//!
//! The rejected way was a smoke value per cell, spreading like water. It is
//! what a fluid simulation would do and it would be right in more places --
//! a long hall smoky at one end -- and it is a map of every cell of every
//! house near every fire, kept up to date every tick, to tell a player one
//! thing a whole room already tells them.
//!
//! ## Soot, and why it is on the block
//!
//! The ceiling straight over a fire -- the first block within
//! [`ROOM_MAX_RISE`] that the sky cannot pass -- blackens in three stages,
//! one every [`SOOT_STAGE_SECONDS`] of burning under it. The stage lives in
//! the block's variant field ([`with_soot`]), so it is saved, sent and meshed
//! for nothing, and it is drawn darker by the client's tint. Only on the
//! materials a ceiling is made of ([`may_carry_soot`]); a log's variant is
//! its axis, and a thatch of leaves is not a ceiling.

use crate::types::{
    block_axis, block_kind, blocks_the_sky, is_leafy, oriented, BlockId, BLOCK_AIR, BLOCK_BIRCH_PLANKS, BLOCK_BRICKS,
    BLOCK_BURNING_BOUGH, BLOCK_BURNING_GRASS, BLOCK_BURNING_LEAVES, BLOCK_BURNING_LOG, BLOCK_BURNING_PLANKS,
    BLOCK_BURNING_TWIG, BLOCK_CAMPFIRE_LIT, BLOCK_CHARRED_BOUGH, BLOCK_CHARRED_LOG, BLOCK_CHARRED_TWIG,
    BLOCK_CHARRED_PLANKS, BLOCK_COBBLESTONE, BLOCK_FIREPIT_LIT, BLOCK_PLANKS, BLOCK_STANDING_TORCH, BLOCK_STANDING_TORCH_LIT,
    BLOCK_STANDING_TORCH_OUT, BLOCK_WOOL, VARIANT_MASK, VARIANT_SHIFT,
};

/// How often the spread is worked out, in seconds.
///
/// Once a second, not once a tick. Heat soaking into a wall over a minute
/// does not need twenty looks a second, and the cost of the step is the
/// cells round every flame near every player.
pub const STEP_SECONDS: f32 = 1.0;

/// Heat a hearth's flame gives each fuel cell it licks, a second.
///
/// One, so a threshold reads as seconds of a campfire against it.
pub const HEARTH_HEAT: f32 = 1.0;

/// ...and what a block that is itself alight gives. Three times a hearth:
/// a burning wall is a great deal more fire than a ring of stones with
/// sticks in it, which is why a fire that has caught spreads faster than
/// the campfire that started it.
pub const BLAZE_HEAT: f32 = 3.0;

/// How much more the cell over a flame gathers than a cell beside it.
/// Heat rises; a shelf over a hearth is in more danger than the wall
/// behind it.
pub const RISING_FACTOR: f32 = 1.5;

/// How much the wind can add to or take from a cell downwind or upwind of
/// a flame, at a full gale (`raft::Wind::strength` of one).
///
/// Downwind at a gale a cell gathers two and a half times as fast, upwind
/// a tenth as fast (see [`draught`]). That is what makes the wind a thing to
/// look at before lighting a fire beside a wall -- the same wind that fills
/// a sail.
pub const WIND_FACTOR: f32 = 1.5;

/// How fast a warm cell cools when nothing is licking it, a second.
///
/// Twice the rate a hearth warms it, so a wall that had a fire beside it
/// for half a minute is cold again in a quarter of one: a fire moved in
/// time is a fire that did nothing.
pub const COOLING_PER_SECOND: f32 = 2.0;

/// How long a trunk burns before it is char, in seconds. Three minutes: a
/// log house on fire is a fire a player can fight -- break the burning logs
/// out, or let it go and save what is inside.
pub const LOG_BURN_SECONDS: f32 = 180.0;

/// ...and boards. Half a trunk's time, because boards are thin.
pub const BOARDS_BURN_SECONDS: f32 = 90.0;

/// How long a crown's leaves burn, in seconds.
///
/// Half a minute: long enough for a crown to be seen burning from across a
/// valley, and -- with [`FLARE_HEAT`] falling on the trunk under it -- long
/// enough to light that trunk in an ordinary season, which is how a crown
/// fire becomes standing trees burning rather than trees losing their
/// leaves. Rejected: ten seconds, the length of the flash it replaces once
/// heat is added. It lit the next leaf and nothing under it.
pub const CROWN_BURN_SECONDS: f32 = 30.0;

/// ...and the undergrowth, a fleece and a thatch. Twelve seconds: a tuft is
/// a handful of straw, and a grass fire is a line that moves, not a field
/// alight at once.
pub const UNDERGROWTH_BURN_SECONDS: f32 = 12.0;

/// Heat a burning crown or tuft gives each cell it licks, a second.
///
/// **Above a burning trunk's [`BLAZE_HEAT`]**, because thin fuel burns hot
/// and short: a leaf beside a burning leaf catches in a couple of seconds,
/// and a trunk under a burning crown gathers over the crown's half minute
/// more than it needs in summer and about what it needs in spring. A tuft
/// beside a log wall gives it a hundred: a grass fire scorches a wall in an
/// ordinary year and lights it in a dry one, which is the reason to scythe
/// round a house.
pub const FLARE_HEAT: f32 = 8.0;

/// How far burning leaves and twigs fall onto something, in blocks. A
/// crown stands over its own trunk's height; eight reaches the floor under
/// any tree the generator grows but the tallest pines.
pub const EMBER_FALL: i32 = 8;

/// What a fall of embers gives the thing it lands on, as a share of the
/// flame's heat, when it is not touching it. Half: what lands is a scatter
/// of burning bits, not the flame -- enough to light grass under a crown in
/// a few seconds, not a log in less than minutes.
pub const EMBER_SHARE: f32 = 0.5;

/// How close to a player anything happens, in blocks, horizontally.
///
/// Sixty-four, the radius a player can see smoke from (the particles'
/// reach) and more than a view distance of four chunks. A fire beyond it
/// is frozen as it is -- neither spreading nor burning down -- the way a
/// crop nobody is near does not grow.
pub const NEAR_PLAYER: i32 = 64;

/// The most cells that may catch in one step. See the module note.
pub const MAX_CATCHES_PER_STEP: usize = 8;

/// The most cells alight at once, over the whole world.
///
/// **Five hundred and twelve, and it was half that** while a crown and a
/// tuft flashed off the books in four seconds and only timber counted. Now
/// they burn as blocks, and one oak's crown is eighty of them: at 256 a
/// wood on fire filled the cap with its first few trees and its trunks,
/// which burn three minutes, held the slots while the fire front stood
/// still. A step costs a handful of reads a burning cell in a dry sky; the
/// rain's column walk is only asked when something wet is falling.
pub const MAX_BURNING: usize = 512;

/// The most cells the server keeps warming at once. Past it, a newly licked
/// cell gathers nothing until one cools off the list: a bound on memory,
/// never met by a hearth beside a wall.
pub const MAX_WARM_CELLS: usize = 4096;

/// What a block is, as something that burns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fuel {
    /// A trunk of any wood.
    Log,
    /// **A grown tree's trunk and limbs**: a bough of any bark
    /// (`types::is_bough`), eight sixteenths across and more. A log's
    /// numbers, burning in its own shape into a charred bough of the same
    /// width (`types::BLOCK_BURNING_TWIG` for why the shape is kept).
    ///
    /// Its own name rather than `Log`'s, because "is this a standing trunk"
    /// is asked of `Fuel::Log` by the resin tap and the bark mark, which are
    /// gestures on a cube of log and have never been asked of a limb.
    Bough,
    /// **A tree's twigs**: the thin ends of every limb, under eight
    /// sixteenths. They catch from a crown alight as the leaves round them
    /// do, burn a few breaths, and are gone -- which is what takes the
    /// leaves' hold away (`unsupported_leaves`).
    Twig,
    /// Boards of any wood, pegged or not.
    Boards,
    /// A canopy's leaves.
    Leaves,
    /// Wool: air held in a fleece, gone in a breath.
    Tinder,
    /// A rotten board (`weathering::is_rotten`): wet punk that smoulders a
    /// long while before it takes, and then burns as a board does.
    Punk,
    /// **Standing grass and the undergrowth**: a tuft, a fern, a crop, a
    /// berry bush -- anything a knife cuts that stands in its cell as two
    /// crossed planes.
    ///
    /// This is the one that makes a fire a *fire* rather than an accident
    /// with a wall. Everything else that burns is something a player
    /// built or a tree they walked under; grass is the floor of the
    /// world, it is continuous, and once it is alight the wind decides
    /// where the fire goes. It leaves ash where it stood, which is the
    /// mark a burnt-over meadow carries for a season and the dressing a
    /// field wants (`dressed`).
    Grass,
    /// **The meadow's own blades**: the open cell over a block of turf
    /// (`ground::is_turf`). Not a block -- the blades a meadow is drawn
    /// with are the client's (`meadow`), and a field of turf held no fuel
    /// at all: a bolt into a dry meadow lit the one tuft it hit, and the
    /// fire died with it, on ground every player would call grass. So the
    /// cell over turf burns as the undergrowth does, and leaves the turf
    /// scorched and ash on it. See [`fuel_at`].
    Turf,
}

impl Fuel {
    /// How much heat a cell of it gathers before it is alight. See
    /// `HEARTH_HEAT` for the unit: a campfire's seconds.
    pub fn catch_heat(self) -> f32 {
        match self {
            // Two and a half minutes of a campfire against a log wall.
            Fuel::Log | Fuel::Bough => 150.0,
            // **A leaf's and a half**: dead dry wood a finger thick, which
            // is what a fire is laid with. Under a burning crown -- eight a
            // second -- it takes in two seconds of summer, so the twigs go
            // up with the leaves they carry and not a minute after them.
            Fuel::Twig => 15.0,
            // A minute against boards.
            Fuel::Boards => 60.0,
            // Ten seconds of a campfire under a canopy. A tree over a
            // hearth is a tree on fire, and the player finds that out
            // quickly enough to learn it rather than slowly enough to miss.
            Fuel::Leaves => 10.0,
            Fuel::Tinder => 15.0,
            // A log's wait. Rot is soft, not dry: what has rotted a board
            // is the water still in it.
            Fuel::Punk => 150.0,
            // **Six seconds**, and the fastest thing in the table on
            // purpose. Dry grass is what a spark finds first: a campfire
            // left in a meadow in high summer has the tuft beside it
            // alight before a player has walked ten paces, which is the
            // whole of the "untended fire" the player asked for. In
            // midwinter the same tuft takes nearly three times as long
            // (`seasoning`), and wet (`damp_factor`) it does not get
            // there at all before whatever was licking it has burnt out.
            Fuel::Grass => 6.0,
            // **A hundred and forty: green turf is not straw.** One burning
            // cell gives its neighbour ninety-six over its burn, so a meadow
            // fire runs where a season or a drought brings this under that
            // -- high summer (84), any drought (spring in the worst, 84) --
            // and in an ordinary spring (186) it needs two burning cells
            // beside a third and creeps out at its corners and dies. The
            // rejected figure was the tuft's own six: every meadow would
            // burn to the horizon in March from one bolt.
            Fuel::Turf => 140.0,
        }
    }

    /// How long it burns, or `None` for what flashes away at once.
    pub fn burn_seconds(self) -> f32 {
        match self {
            Fuel::Log | Fuel::Bough => LOG_BURN_SECONDS,
            Fuel::Twig => TWIG_BURN_SECONDS,
            Fuel::Boards | Fuel::Punk => BOARDS_BURN_SECONDS,
            Fuel::Leaves => CROWN_BURN_SECONDS,
            Fuel::Tinder | Fuel::Grass | Fuel::Turf => UNDERGROWTH_BURN_SECONDS,
        }
    }

    /// Is this timber somebody built with or a tree stands on -- a trunk, a
    /// board -- rather than a crown or the floor of the world? Only these
    /// are told about in chat: a wood on fire is a thousand leaves catching,
    /// and one line each was a chat nobody could read.
    #[inline]
    pub fn is_timber(self) -> bool {
        matches!(self, Fuel::Log | Fuel::Boards | Fuel::Punk)
    }
}

/// How long a twig burns before it is gone, in seconds: a stick's burn in
/// a hearth is twenty-five, and a twig in open air with a crown burning
/// round it is a little less.
pub const TWIG_BURN_SECONDS: f32 = 20.0;

/// What this block is as fuel, or `None` if fire does nothing to it.
///
/// **By what the block is, not by a list of ids**, wherever that can be
/// said: a trunk is anything whose row is wood, lies along an axis and
/// fills its cell -- which is every log of every wood there is or will be,
/// and a stripped one. Boards are anything that can be pegged or has been
/// (`types::pegged_form`), which is every plank. A new wood is fuel the
/// moment it has those.
pub fn fuel(block: BlockId) -> Option<Fuel> {
    use crate::blocks::{definition, Shape, Work};
    let kind = block_kind(block);
    if matches!(
        kind,
        BLOCK_BURNING_LOG
            | BLOCK_BURNING_PLANKS
            | BLOCK_BURNING_LEAVES
            | BLOCK_BURNING_GRASS
            | BLOCK_CHARRED_LOG
            | BLOCK_CHARRED_PLANKS
            | BLOCK_BURNING_TWIG
            | BLOCK_BURNING_BOUGH
            | BLOCK_CHARRED_TWIG
            | BLOCK_CHARRED_BOUGH
    ) {
        return None;
    }
    // **A grown tree's own wood**, by the bark it is in: a piece is fuel when
    // the log of its bark is (`types::piece_log`), so a cactus's pieces burn
    // exactly when a cactus log does and a drowned snag -- whose bark is the
    // oak's, standing in a pool -- never, by `stands_in_water` below.
    if crate::types::is_twig(block) || crate::types::is_bough(block) {
        let burns = !crate::types::stands_in_water(block)
            && crate::types::piece_log(block).and_then(fuel) == Some(Fuel::Log);
        return burns.then_some(if crate::types::is_twig(block) { Fuel::Twig } else { Fuel::Bough });
    }
    let def = definition(block);
    if def.work == Work::Wood
        && def.orientable
        && def.shape == Shape::Cube
        && def.thickness == crate::types::LAYERS_PER_BLOCK
        && !def.container
        && def.tool.is_none()
    {
        return Some(Fuel::Log);
    }
    if crate::weathering::is_rotten(block) {
        return Some(Fuel::Punk);
    }
    if crate::types::pegged_form(block).is_some()
        || crate::types::is_pegged(block)
        || matches!(kind, BLOCK_PLANKS | BLOCK_BIRCH_PLANKS)
    {
        return Some(Fuel::Boards);
    }
    // **A roof burns as what it was made of.** Plank steps are boards --
    // and burn down into the burning plank's whole cell, a step's shape
    // given up for the fire's, because a second burning block per shape is
    // four more rows for a thing that lasts ninety seconds. A roof of
    // branches is the canopy it was cut from, and thatch is dry grass: it
    // takes from a spark as wool does and is gone in a breath, which is the
    // whole of why a thatched roof over a hearth is a decision and a tiled
    // one is not. Tiles and cobbles are not here: fired clay and stone.
    if kind == crate::types::BLOCK_PLANK_STAIRS {
        return Some(Fuel::Boards);
    }
    if matches!(kind, crate::types::BLOCK_BRANCH_ROOF | crate::types::BLOCK_BRANCH_SLAB) {
        return Some(Fuel::Leaves);
    }
    if matches!(kind, crate::types::BLOCK_THATCH_ROOF | crate::types::BLOCK_THATCH_SLAB) {
        return Some(Fuel::Tinder);
    }
    if is_leafy(block) {
        return Some(Fuel::Leaves);
    }
    // Wool, and the leaves lying on a wood's floor: a fire that reaches
    // them runs along the ground. See `types::BLOCK_LEAF_LITTER`.
    if kind == BLOCK_WOOL || kind == crate::types::BLOCK_LEAF_LITTER {
        return Some(Fuel::Tinder);
    }
    // **The undergrowth, by what it is**: work a knife does, standing in
    // the cell as two crossed planes. That is every tuft, every fern,
    // every standing crop and every berry bush there is or will be --
    // and it is the floor a fire runs across, which is what turns a
    // burning tree into a burning wood.
    //
    // **Except what stands in water** (`types::stands_in_water`): kelp,
    // reeds in the shallows, a waterlily. They are the same two planes
    // and a knife cuts them, and a burning lake is the one thing a fire
    // must never be. The test for it is the sea's own, so a plant added
    // to the shallows tomorrow is exempt without anybody remembering to
    // exempt it.
    if def.work == Work::Plant && def.shape == Shape::Cross && !crate::types::stands_in_water(block) {
        return Some(Fuel::Grass);
    }
    None
}

/// **What the cell at `at` is as fuel**, the cells round it considered:
/// [`fuel`] of its block, or [`Fuel::Turf`] for open air over turf.
///
/// The turf answers only for **a flame alight**, never a hearth
/// (`from_a_hearth`): the ring of stones a campfire stands in is its
/// firebreak, and a campfire set on a meadow -- which is where most of
/// them are set -- lighting the meadow in every summer would make the
/// commonest fire in the game a chore. A tuft beside it is still a tuft.
pub fn fuel_at(
    look: impl Fn(i32, i32, i32) -> Option<BlockId>,
    at: (i32, i32, i32),
    from_a_hearth: bool,
) -> Option<Fuel> {
    let block = look(at.0, at.1, at.2)?;
    fuel(block).or_else(|| {
        (!from_a_hearth
            && block_kind(block) == BLOCK_AIR
            && look(at.0, at.1 - 1, at.2).is_some_and(crate::ground::is_turf))
        .then_some(Fuel::Turf)
    })
}

/// What a burning block leaves when it has burnt through or is put out:
/// char for timber, nothing for a crown, and ash for the undergrowth when
/// `on_ground` -- the cell under it is something ash can lie on.
///
/// **Ash only from the undergrowth**, and the reason is where it would
/// land. Grass stands on the ground, so its ash lies on the ground -- a
/// burnt meadow is grey for as long as nobody digs it in, which is both the
/// scar a player reads and the dressing a field wants (`dressed`). A
/// canopy's leaves are six blocks up over more leaves; ash hanging in the
/// air there would be a grey block floating in a tree.
pub fn burnt(block: BlockId, on_ground: bool) -> Option<BlockId> {
    match block_kind(block) {
        // **A twig burns through**, where a bough chars: a finger of wood is
        // not there any more when its fire is done. That is what lets a
        // burnt crown come down -- the leaves it held lose their hold
        // (`unsupported_leaves`), and whatever it held up falls.
        BLOCK_BURNING_LEAVES | BLOCK_BURNING_TWIG => Some(BLOCK_AIR),
        BLOCK_BURNING_GRASS => Some(if on_ground { crate::types::BLOCK_ASH } else { BLOCK_AIR }),
        _ => charred(block),
    }
}

/// How much longer fuel takes to catch in the season the world is in.
///
/// **A multiplier on every threshold, and the reason a fire is a summer
/// problem.** The same campfire in the same meadow is a fire hazard in
/// August and a warm place to sit in March; a player who has learned
/// that has learned something about the world rather than about a
/// number. It reads the season off the world's own clock
/// (`season::ambient_offset_c`) rather than rolling for a "dryness",
/// because a dry spell that arrived on a coin is one nobody can plan
/// around -- the same argument `pit` makes against firepit dice and
/// `weather` makes against a season the sky rolls for.
///
/// Rejected: a wetness that falls with every shower and climbs back over
/// days. It is the honest model and it is a second climate to keep, save
/// and send, for a factor between two thirds and one and a half. The
/// rain already puts fires out and wets what it falls on
/// (`rained_on`); what was missing was the year, and the year is free.
pub fn seasoning(world_days: f32) -> f32 {
    // The offset runs from the winter trough to the summer peak; map it
    // to the two ends and lerp. Summer needs three fifths of the heat
    // that midwinter does, which is the difference between "the grass
    // caught" and "the grass smoked and went out".
    let offset = crate::season::ambient_offset_c(world_days);
    let span = crate::season::SUMMER_PEAK_C - crate::season::WINTER_TROUGH_C;
    let t = ((offset - crate::season::WINTER_TROUGH_C) / span).clamp(0.0, 1.0);
    WET_SEASON + (DRY_SEASON - WET_SEASON) * t
}

/// What high summer takes of the heat a cell needs to catch.
pub const DRY_SEASON: f32 = 0.6;
/// ...and what midwinter asks instead.
pub const WET_SEASON: f32 = 1.6;

/// How much longer fuel that is *itself* wet takes to catch.
///
/// Green timber and anything the rain has soaked (`wood::is_green`,
/// `wet::is_wet`): four times, which for a log is ten minutes of a
/// campfire against it and in practice means it does not catch at all
/// before the fire that was licking it has burnt out. It is the reason
/// to build the wet wall and the reason a sodden roof is worth having --
/// and it is the same fact the hearths already know, where green fuel
/// smokes instead of burning clean (`SMOULDER_SMOKE`).
pub fn damp_factor(block: BlockId) -> f32 {
    if crate::wet::is_wet(block) || crate::wood::is_green(block) {
        DAMP
    } else {
        1.0
    }
}

/// See `damp_factor`.
pub const DAMP: f32 = 4.0;

/// What a cell of fuel becomes the moment it catches: the burning block, or
/// air for what flashes away.
pub fn alight(block: BlockId) -> Option<BlockId> {
    Some(match fuel(block)? {
        Fuel::Log => oriented(BLOCK_BURNING_LOG, block_axis(block)),
        // The same piece, in the burning bark: its width and its joins are
        // the tree's, alight.
        Fuel::Bough | Fuel::Twig => crate::types::in_bark_of(block, BLOCK_BURNING_LOG),
        Fuel::Boards | Fuel::Punk => BLOCK_BURNING_PLANKS,
        Fuel::Leaves => BLOCK_BURNING_LEAVES,
        Fuel::Tinder | Fuel::Grass | Fuel::Turf => BLOCK_BURNING_GRASS,
    })
}

/// Is this a block that is alight -- one the spread burns down and gives
/// heat from? Not a hearth: those are the fire map's.
#[inline]
pub fn is_blazing(block: BlockId) -> bool {
    matches!(
        block_kind(block),
        BLOCK_BURNING_LOG
            | BLOCK_BURNING_PLANKS
            | BLOCK_BURNING_LEAVES
            | BLOCK_BURNING_GRASS
            | BLOCK_BURNING_TWIG
            | BLOCK_BURNING_BOUGH
    )
}

/// How much heat a block that is alight gives what it licks, a second:
/// [`FLARE_HEAT`] for a crown, a tuft or a twig, [`BLAZE_HEAT`] for timber.
#[inline]
pub fn blaze_heat(block: BlockId) -> f32 {
    if matches!(block_kind(block), BLOCK_BURNING_LEAVES | BLOCK_BURNING_GRASS | BLOCK_BURNING_TWIG) {
        FLARE_HEAT
    } else {
        BLAZE_HEAT
    }
}

/// Is the flame of this burning block drawn *in* its cell rather than on
/// top of it? The undergrowth: a tuft alight is a flame where the tuft was,
/// and one stood on the cell over it would be a fire floating a block over
/// the grass.
#[inline]
pub fn flames_in_its_cell(block: BlockId) -> bool {
    block_kind(block) == BLOCK_BURNING_GRASS
}

/// What a burning block leaves when it has burnt through, or is put out:
/// the char of what it was, lying the way it lay. `None` for anything that
/// is not alight.
pub fn charred(block: BlockId) -> Option<BlockId> {
    Some(match block_kind(block) {
        BLOCK_BURNING_LOG => oriented(BLOCK_CHARRED_LOG, block_axis(block)),
        BLOCK_BURNING_PLANKS => BLOCK_CHARRED_PLANKS,
        // A piece chars in its own shape: the burnt tree is the tree, black.
        BLOCK_BURNING_TWIG | BLOCK_BURNING_BOUGH => crate::types::in_bark_of(block, BLOCK_CHARRED_LOG),
        _ => return None,
    })
}

/// How long a burning block has left when a server finds one it has no
/// clock for -- a world saved alight by a build that did not keep one, or
/// written by a mod. The whole burn: a fire nobody timed is a fire that
/// started now.
pub fn burn_seconds_of(block: BlockId) -> Option<f32> {
    match block_kind(block) {
        BLOCK_BURNING_LOG | BLOCK_BURNING_BOUGH => Some(LOG_BURN_SECONDS),
        BLOCK_BURNING_TWIG => Some(TWIG_BURN_SECONDS),
        BLOCK_BURNING_PLANKS => Some(BOARDS_BURN_SECONDS),
        BLOCK_BURNING_LEAVES => Some(CROWN_BURN_SECONDS),
        BLOCK_BURNING_GRASS => Some(UNDERGROWTH_BURN_SECONDS),
        _ => None,
    }
}

/// Does this hearth's flame lick the cells round it?
///
/// **A campfire and a firepit, and nothing with walls.** A kiln's fire is
/// inside clay, a bloomery's inside a shaft, and a pit kiln's in a hole
/// whose walls it checks are fireproof (`pit::is_fireproof`); a flame you
/// cannot put your hand to is a flame that does not reach the wall beside
/// it.
#[inline]
pub fn licks_as_a_hearth(block: BlockId) -> bool {
    matches!(block_kind(block), BLOCK_CAMPFIRE_LIT | BLOCK_FIREPIT_LIT)
}

/// The cells a flame reaches from the cell it is in, and whether each is
/// the one it rises into.
///
/// Its four sides and the cell over it, and -- when `open_above` says the
/// cell over it is not in the way -- the cell over that: a flame is taller
/// than its cell, and a shelf two up over a campfire is where the heat
/// goes. Not below: fire does not burn down into a floor, and a campfire on
/// a plank floor would otherwise be a campfire that ate its floor in a
/// minute, which is not a decision anybody would make twice.
pub fn licked(at: (i32, i32, i32), open_above: bool) -> impl Iterator<Item = ((i32, i32, i32), bool)> {
    let (x, y, z) = at;
    let sides = [(1, 0), (-1, 0), (0, 1), (0, -1)]
        .into_iter()
        .map(move |(dx, dz)| ((x + dx, y, z + dz), false));
    let up = std::iter::once(((x, y + 1, z), true));
    let higher = open_above.then_some(((x, y + 2, z), true));
    sides.chain(up).chain(higher)
}

/// **What falls from a block alight, and where it lands**: the first cell
/// under `at` that is not air, within [`EMBER_FALL`], and the share of the
/// flame's heat it gets -- all of it when it is the cell right under the
/// flame, [`EMBER_SHARE`] when the embers fell through air to reach it.
/// `None` when there is nothing under it within reach.
///
/// For a block alight, never a hearth: see "why fire falls" at the top, and
/// [`licked`] for why a campfire does not burn its floor.
pub fn fallen_on(
    look: impl Fn(i32, i32, i32) -> Option<BlockId>,
    at: (i32, i32, i32),
) -> Option<((i32, i32, i32), f32)> {
    let (x, y, z) = at;
    for drop in 1..=EMBER_FALL {
        let below = look(x, y - drop, z)?;
        if block_kind(below) != BLOCK_AIR {
            return Some(((x, y - drop, z), if drop == 1 { 1.0 } else { EMBER_SHARE }));
        }
    }
    None
}

/// **...and what its heat rises into**: the first thing over `at` through
/// open air, within [`HEAT_RISE`], when it is further than the two cells a
/// flame licks itself ([`licked`]), with [`EMBER_SHARE`] of the heat.
///
/// For a block alight, never a hearth. **This is how a grass fire under a
/// wood becomes a crown fire**: a crown stands four or five blocks over the
/// floor, out of a flame's reach, and without it a meadow fire ran under
/// the trees, lit the foot of every trunk and left the canopy green over
/// it -- the fire a player could watch from a hill was a grey floor under
/// a wood that never burned. A campfire under a tree does not get it: its
/// smoke is let out through a crown every evening in every camp, and the
/// leaves two up from it already burn (`Fuel::Leaves`).
pub fn risen_to(
    look: impl Fn(i32, i32, i32) -> Option<BlockId>,
    at: (i32, i32, i32),
) -> Option<((i32, i32, i32), f32)> {
    let (x, y, z) = at;
    for rise in 1..=HEAT_RISE {
        let above = look(x, y + rise, z)?;
        if block_kind(above) != BLOCK_AIR {
            return (rise > 2).then_some(((x, y + rise, z), EMBER_SHARE));
        }
    }
    None
}

/// How far a flame's heat rises into something over it, in blocks: the
/// height under an oak's crown, and a little more.
pub const HEAT_RISE: i32 = 6;

/// **Leaves with nothing left to hang from**, near `around`: every leaf in
/// the cube `reach` blocks round it whose whole clump -- the leaves touching
/// it, and the leaves touching those -- touches no wood and no ground.
///
/// What a burnt crown leaves. A flame licks the four sides and the top of
/// its cell (`licked`), so a leaf that met the fire only at a corner never
/// catches, and once the twigs it grew on have burnt through (`burnt`) it is
/// a green block in the air over a black tree -- the report this was
/// written for, "листва остаётся висеть в воздухе". The server takes these
/// away when something near them burns away (`logic::wildfire`).
///
/// **A clump, not a distance.** Minecraft's leaves decay at so many steps
/// from a log, which is a number that has to fit every tree there is; here
/// a leaf hangs on as long as anything solid is somewhere in its clump, so a
/// crown resting on a roof or a hedge on the ground stays, and only what is
/// truly floating goes. **Touching is the twenty-six neighbours**, corners
/// too: a crown is laid out in diagonals, and taking a leaf that sits on
/// another by an edge for a floating one would thin every unburnt crown
/// near a fire. Burning leaves join a clump and hold nothing.
///
/// **Cautious at the edge of what it can know**: a clump bigger than
/// [`LEAF_CLUMP_MOST`] or one that reaches an unloaded cell is taken as
/// held. Leaving a few leaves up is a picture; taking a crown down that was
/// standing on a trunk in the next chunk is a bug.
pub fn unsupported_leaves(
    look: impl Fn(i32, i32, i32) -> Option<BlockId>,
    around: (i32, i32, i32),
    reach: i32,
) -> Vec<(i32, i32, i32)> {
    use std::collections::{HashMap, HashSet, VecDeque};
    let is_leaf = |block: BlockId| is_leafy(block) || block_kind(block) == BLOCK_BURNING_LEAVES;
    let holds = |block: BlockId| {
        crate::types::is_branch(block)
            || (!is_leaf(block) && !crate::types::is_liquid(block) && crate::types::is_collidable(block))
    };
    // Every leaf already settled, and whether its clump is held. A walk
    // that stops early -- it found what holds it -- settles only the part
    // it walked, which is held all the same: those leaves touch it.
    let mut settled: HashMap<(i32, i32, i32), bool> = HashMap::new();
    let mut fallen = Vec::new();
    for dy in -reach..=reach {
        for dz in -reach..=reach {
            for dx in -reach..=reach {
                let seed = (around.0 + dx, around.1 + dy, around.2 + dz);
                if settled.contains_key(&seed) || !look(seed.0, seed.1, seed.2).is_some_and(is_leaf) {
                    continue;
                }
                // One clump, breadth first.
                let mut clump = vec![seed];
                let mut walked: HashSet<(i32, i32, i32)> = HashSet::from([seed]);
                let mut queue = VecDeque::from([seed]);
                let mut held = false;
                'walk: while let Some((x, y, z)) = queue.pop_front() {
                    for ny in -1..=1 {
                        for nz in -1..=1 {
                            for nx in -1..=1 {
                                if (nx, ny, nz) == (0, 0, 0) {
                                    continue;
                                }
                                let at = (x + nx, y + ny, z + nz);
                                let Some(block) = look(at.0, at.1, at.2) else {
                                    held = true;
                                    break 'walk;
                                };
                                if holds(block) || settled.get(&at) == Some(&true) {
                                    held = true;
                                    break 'walk;
                                }
                                if is_leaf(block) && walked.insert(at) {
                                    clump.push(at);
                                    queue.push_back(at);
                                }
                            }
                        }
                    }
                    if clump.len() > LEAF_CLUMP_MOST {
                        held = true;
                        break;
                    }
                }
                for &cell in &clump {
                    settled.insert(cell, held);
                }
                if !held {
                    fallen.extend(clump.into_iter().filter(|&(x, y, z)| look(x, y, z).is_some_and(is_leafy)));
                }
            }
        }
    }
    fallen.sort_unstable();
    fallen
}

/// The biggest clump of leaves [`unsupported_leaves`] follows before it
/// takes the clump as held: two oaks' crowns. A wood's canopy is one clump
/// from end to end, and walking all of it after every twig that burns would
/// be the cost of a wood on fire paid again for each tree in it.
pub const LEAF_CLUMP_MOST: usize = 512;

/// How far round a cell that burnt away [`unsupported_leaves`] looks for
/// leaves it may have been holding: a twig's own crown, and the leaves on
/// the twig beyond it.
pub const LEAF_HOLD_REACH: i32 = 3;

/// How much of a flame's heat a cell gets for where it is: over it, or
/// downwind of it, or upwind.
///
/// `offset` is the cell's (dx, dz) from the flame; `wind` is
/// `raft::Wind::vector`, the way the wind blows *toward*, as long as it is
/// strong. Never below a tenth: even upwind of a fire, the wall beside it
/// is beside a fire.
pub fn draught(offset: (i32, i32), rising: bool, wind: (f32, f32)) -> f32 {
    let along = offset.0 as f32 * wind.0 + offset.1 as f32 * wind.1;
    let blown = (1.0 + WIND_FACTOR * along).max(0.1);
    if rising {
        RISING_FACTOR * blown.max(1.0)
    } else {
        blown
    }
}

/// How much heat the cell at `at` needs before this fuel catches: the
/// fuel's own figure, moved up or down by a quarter by where it is.
///
/// A hash of the place and not a roll: see "Not a perfect wave" at the top.
pub fn catch_threshold(fuel: Fuel, at: (i32, i32, i32)) -> f32 {
    let mut h = (at.0 as u32).wrapping_mul(0x9E37_79B1)
        ^ (at.1 as u32).wrapping_mul(0x85EB_CA77)
        ^ (at.2 as u32).wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    let unit = (h & 0xFFFF) as f32 / 65535.0;
    fuel.catch_heat() * (0.75 + 0.5 * unit)
}

// ---- snow beside a fire ----

/// How often the snow round a fire loses a quarter of a block, in seconds.
///
/// Three: the deepest a snowfall lays (three quarters) is gone from beside
/// a campfire in about twelve seconds, which is the time it takes to sit
/// down at one -- the ring of bare ground is the fire's, and a player sees
/// it open rather than finds it open.
pub const MELT_STEP_SECONDS: f32 = 3.0;

/// How far from a flame snow melts, in blocks, sideways. Two: the ring a
/// campfire clears round itself is the ring a player sits in. The rejected
/// figure was a reach that grew with the fire, which is a second fire map
/// for a thing that is decoration and comfort, not a decision.
pub const MELT_REACH: i32 = 2;

/// ...and how far below it: one, for the cover on the ground a step down
/// from a fire on a slope. A crown burning six blocks up melts nothing on
/// the floor; the grass fire under it does.
pub const MELT_BELOW: i32 = 1;

// ---- the standing torch ----

/// How long a standing torch's wad of resin burns, in seconds.
///
/// Twenty minutes: two game days' evenings at the default clock, which is
/// a light for a camp and not a lamp for ever. **The rain does not put it
/// out**, and that is resin's whole argument over the hand torch's fibre --
/// a path lit in a storm is a path you did not have to walk in the dark.
pub const TORCH_SECONDS: f32 = 1200.0;

/// **What a burning torch in the world becomes when its wad is spent**, or
/// `None` for anything that does not burn down on a clock: a standing torch's
/// lit top goes out, and a torch on a wall goes out on the same wall, facing
/// the same way.
#[inline]
pub fn burns_down(block: BlockId) -> Option<BlockId> {
    match block_kind(block) {
        BLOCK_STANDING_TORCH_LIT => Some(BLOCK_STANDING_TORCH_OUT),
        crate::types::BLOCK_WALL_TORCH => Some((block & !crate::types::KIND_MASK) | crate::types::BLOCK_WALL_TORCH_OUT),
        _ => None,
    }
}

/// How long a burning torch in the world lasts from a whole wad: resin on a
/// pole for `TORCH_SECONDS`, a tarred hand torch on a wall for its own
/// (`types::TARRED_TORCH_SECONDS`) -- one wad, one life, wherever it is
/// burning. Only a tarred torch goes on a wall (`types::on_a_wall`).
#[inline]
pub fn whole_wad_seconds(block: BlockId) -> f32 {
    if block_kind(block) == crate::types::BLOCK_WALL_TORCH {
        crate::types::TARRED_TORCH_SECONDS
    } else {
        TORCH_SECONDS
    }
}

/// What the lit hand torch `held`, with this much wear, has left to burn, in
/// seconds: what it goes on burning for when it is put on a wall.
#[inline]
pub fn torch_seconds_from_wear(held: BlockId, wear: u32) -> f32 {
    crate::types::torch_life(held).saturating_sub(wear) as f32 / 100.0
}

/// Is this either cell of a standing torch?
#[inline]
pub fn is_standing_torch(block: BlockId) -> bool {
    matches!(
        block_kind(block),
        BLOCK_STANDING_TORCH | BLOCK_STANDING_TORCH_LIT | BLOCK_STANDING_TORCH_OUT
    )
}

/// Is this the top of a standing torch, lit or out?
#[inline]
pub fn is_standing_torch_top(block: BlockId) -> bool {
    matches!(block_kind(block), BLOCK_STANDING_TORCH_LIT | BLOCK_STANDING_TORCH_OUT)
}

// ---- a torch in the world, and the water ----
//
// "а что с факелами под водой?" -- nothing checked. A torch on a wall was a
// tuft to the water (`types::can_be_displaced_by_falling`): the first eighth
// of a flood wrote plain water over it, stick and all, with no drop and no
// sound. A standing torch's lit top is a cube the water flowed round, and a
// pole in a lake to the brim of its flame went on burning under the surface.

/// **How high water has to stand beside a torch to reach its wad**, in eighths
/// of the torch's cell: six, the top quarter, where the wad sits on a pole and
/// on a wall alike. Water at the foot of a pole is not at its flame, and a
/// pond lapping the bottom of a wall torch's cell is not either.
pub const FLAME_EIGHTHS: u8 = 6;

/// **How high the water in a hearth's own cell has to stand to reach its
/// fire**, in eighths: two, the bottom quarter, where the bed of embers lies
/// in all four -- inside a campfire's ring of stones (whose block is a
/// quarter high), in a firepit's hollow, on the floor of a kiln behind its
/// stoke hole and in a bloomery's hearth under its shaft. A film over the
/// ground round a fire wets its stones and not its coals; a hand of water in
/// the ring is over them.
pub const EMBERS_EIGHTHS: u8 = 2;

/// **The level in its own cell at which water reaches this fire**, in
/// eighths (`held::level`), or `None` for anything that is no fire water can
/// stand in: [`EMBERS_EIGHTHS`] for every hearth, lit or laid -- a laid one's
/// fuel gets wet at the same line a lit one's goes out at -- and
/// [`FLAME_EIGHTHS`] for a torch's wad, on its wall or on its pole, lit or
/// out (an out one has nothing left to put out, and is asked so that the
/// answer is one rule).
#[inline]
pub fn flame_line(block: BlockId) -> Option<u8> {
    if crate::types::is_hearth(block) {
        Some(EMBERS_EIGHTHS)
    } else if crate::types::is_wall_torch(block) || is_standing_torch_top(block) {
        Some(FLAME_EIGHTHS)
    } else {
        None
    }
}

/// **What water reaching the flame makes of this block** -- where it stands,
/// in its own cell, which goes on holding the water (`held::stands_in`) --
/// or `None` for anything not alight: a burning hearth goes out as its fuel
/// running out would leave it (`types::burnt_out`: a campfire to ash in its
/// own ring, a kiln to a cold kiln facing the same way), and a torch goes out
/// as its wad running out would (`burns_down`).
///
/// **A torch on a wall stays on its wall, out.** It is a stick set against
/// the stone (`types::on_a_wall`) and held there by it (`support_at`, the
/// bracket fungus's rule), and a stick wedged against a wall is held by the
/// wedge: the lift of a hand's length of wood under water is a few tens of
/// grams, nothing to the grip that keeps it up in the air. So it is put out
/// where it is, and taken down by hand as any burnt-out torch is.
///
/// Rejected, and what it had been: *it floats off*, the stick going down the
/// water as a heap's handfuls do. That was chosen while the cell could not
/// be the torch and the water at once for anything that breathes -- a torch
/// left out on a flooded wall was a dry pocket of air in the gallery at each
/// of them -- and it stopped being needed when the body learnt to read the
/// water a cell holds (`held::as_water`). Rejected too, as before: *the
/// stick gone*, a torch quietly eaten by the first eighth of a flood.
#[inline]
pub fn doused(block: BlockId) -> Option<BlockId> {
    crate::types::burnt_out(block).or_else(|| burns_down(block))
}

/// **Does the water in its own cell reach this fire's flame?** `was` and
/// `now` are the cell's levels before and after a write: the answer is the
/// out block only when the water *crosses* the line, so water that stood
/// over a fire already has already put it out, and a holder's level moving
/// an eighth either way above it asks nothing more.
#[inline]
pub fn drowned_by(block: BlockId, was: u8, now: u8) -> bool {
    flame_line(block).is_some_and(|line| was < line && now >= line)
}

/// **Does the water round a torch's cell reach its wad?** `beside` is the
/// highest water standing in the four cells beside it, in eighths; `over`,
/// whether the cell over it holds any. Water over the cell has the whole of
/// it under; water beside it reaches the wad at [`FLAME_EIGHTHS`].
#[inline]
pub fn wad_under_water(beside: u8, over: bool) -> bool {
    over || beside >= FLAME_EIGHTHS
}

/// ...asked of the world round `at`: the four cells beside it and the one
/// over it. A cell nobody has loaded holds no water, which leaves a torch
/// alight rather than drowning it on a guess.
pub fn wad_under_water_at(at: (i32, i32, i32), block_at: impl Fn(i32, i32, i32) -> Option<BlockId>) -> bool {
    let (x, y, z) = at;
    let over = block_at(x, y + 1, z).is_some_and(crate::types::is_liquid);
    let beside = [(1, 0), (-1, 0), (0, 1), (0, -1)]
        .into_iter()
        .filter_map(|(dx, dz)| block_at(x + dx, y, z + dz))
        .map(crate::fluid::depth)
        .max()
        .unwrap_or(0);
    wad_under_water(beside, over)
}

/// **Would this torch, put at `at`, have its wad under water at once?** The
/// cell its flame is in -- the wall torch's own, a standing torch's top, a
/// cell up -- holding water, or the water round that cell reaching the wad
/// ([`wad_under_water_at`]). `None` for anything else, which is no torch.
///
/// **Refused rather than put out** (the placement asks this; the client too,
/// so a refused torch never flickers onto the wall). A torch set up out is
/// the burning wad in the hand spent on a misclick at the water's edge -- the
/// misclick `types::layer_placement` already refuses a plant set into a
/// plant for -- and a wall torch set up out would float off the next moment
/// anyway. The campfire is no precedent either way: it is laid cold and lit
/// after, so it never arrives in the water burning.
pub fn drowns_where_placed(
    placing: BlockId,
    at: (i32, i32, i32),
    block_at: impl Fn(i32, i32, i32) -> Option<BlockId>,
) -> Option<bool> {
    let flame = match block_kind(placing) {
        crate::types::BLOCK_WALL_TORCH => at,
        BLOCK_STANDING_TORCH => (at.0, at.1 + 1, at.2),
        _ => return None,
    };
    // **The cell's own water, to the wad**: the torch keeps what it is put
    // into (`held::kept_from`), and a film on the floor of a wall torch's cell
    // is water under its wad, not over it. It was any water at all while the
    // torch's cell could hold none.
    let in_its_cell = block_at(flame.0, flame.1, flame.2).is_some_and(|b| crate::types::is_liquid(b) && crate::fluid::depth(b) >= FLAME_EIGHTHS);
    Some(in_its_cell || wad_under_water_at(flame, block_at))
}

/// Where the other cell of a standing torch is, and what a new one puts
/// there: `types::bed_partner`'s contract for a pole. The top written for a
/// pole is the lit one, because a torch is set up to be a light; whether a
/// top that is *there* belongs to a pole is [`is_standing_torch_top`], lit
/// or out.
#[inline]
pub fn standing_torch_partner(at: (i32, i32, i32), block: BlockId) -> Option<((i32, i32, i32), BlockId)> {
    match block_kind(block) {
        BLOCK_STANDING_TORCH => Some(((at.0, at.1 + 1, at.2), BLOCK_STANDING_TORCH_LIT)),
        BLOCK_STANDING_TORCH_LIT | BLOCK_STANDING_TORCH_OUT => Some(((at.0, at.1 - 1, at.2), BLOCK_STANDING_TORCH)),
        _ => None,
    }
}

// ---- smoke ----

/// How far over a fire its smoke is followed, in blocks. Air that reaches
/// this high has found a way out: a chimney, a hole in the roof, the sky.
pub const ROOM_MAX_RISE: i32 = 6;

/// The most cells of air a room is followed through. Past it, the fire is
/// in a hall or out of doors, and a room that size does not fill.
pub const ROOM_MAX_CELLS: usize = 400;

/// How often a fire's room is looked at again, in seconds. A room changes
/// when somebody opens a wall, which is not a thing that needs a tick.
pub const SMOKE_STEP_SECONDS: f32 = 2.0;

/// The size of room one fire fills to thickness one, in cells.
///
/// Sixty: a hut four by five inside and three high is at full smoke; a
/// hall twice that is at half. The number that decides whether a smoke
/// hole is worth cutting.
pub const SMOKE_FILLS_CELLS: f32 = 60.0;

/// How fast a room fills, in thickness a second: a minute and a half from
/// clear air to as thick as it gets. Long enough to notice it coming.
pub const SMOKE_RISE_PER_SECOND: f32 = 1.0 / 90.0;

/// ...and clears, once it is vented or the fire is out: a quarter of a
/// minute. Opening a door is an answer that works at once.
pub const SMOKE_CLEAR_PER_SECOND: f32 = 1.0 / 15.0;

/// The thickness at which the air is not fit to breathe and a player's
/// breath starts to run down (`survival::Vitals::breathe_smoke` on the
/// server). Under it, smoke is only something to see.
pub const SMOKE_CHOKES: f32 = 0.5;

/// How much more a fire burning green or wet fuel smokes than a dry one
/// (`hearth::burns_green`): its room fills this much thicker and this much
/// faster, its ceiling soots this much sooner, and the plume over it
/// (`smoulders`) is this much denser.
///
/// **Twice, because the reason is a real one**: the water in a green log
/// boils off as steam and unburnt tar, which is the thick yellow-grey smoke
/// everybody who has lit a fire with the wood they cut that day has stood
/// in. It was the fire's heat alone that knew about green wood
/// (`GREEN_HEAT`), and a hut fire of fresh-cut alder filled its room
/// exactly as a seasoned one did -- so the one thing a player would notice
/// about green wood, the smoke, was the one thing it did not do. With it,
/// dry wood is a reason to keep a woodshed, not only a number on the kiln.
/// Not more: a closed hut at full smoke already chokes (`SMOKE_CHOKES`),
/// and doubling a room that thin takes it to choking.
pub const SMOULDER_SMOKE: f32 = 2.0;

/// The bit on a lit campfire or fire pit that says it is burning green or
/// wet fuel, for the client's plume (`smoulders`).
///
/// **On the block, for the client's sake.** The client knows a fire only as
/// a block -- it has no list of fires, and finds them by sampling columns
/// (`particles::find_hearths`) -- so what it draws over one has to be read
/// off the block. Only the two open hearths carry it: a kiln and a bloomery
/// keep their facing in the same field (`types::burnt_out`), and their smoke
/// goes up a chimney rather than into anybody's face. Every rule that asks
/// about a hearth asks its kind, so the bit changes nothing but the plume.
///
/// **One of four flames now** (`campfire::Flame`): the smoulder is the
/// state field's value one, which is the bit it always was, so a save with a
/// smoky fire in it reads back as one. Asked by the field and not by the
/// bit, because the roaring fire's value, three, has this bit in it too.
pub const SMOULDERING: BlockId = 1 << crate::types::VARIANT_SHIFT;

/// Is this an open fire burning green or wet fuel? See [`SMOULDERING`].
#[inline]
pub fn smoulders(block: BlockId) -> bool {
    crate::campfire::flame_of(block) == Some(crate::campfire::Flame::Smouldering)
}

/// `block` smouldering, or no longer smouldering, and anything that is not
/// a lit open hearth handed back as it is. A fire that stops smouldering is
/// a steady one until the server says otherwise (`campfire::flame_for`).
/// The rock of the ring is kept either way.
#[inline]
pub fn with_smoulder(block: BlockId, on: bool) -> BlockId {
    use crate::campfire::{with_flame, Flame};
    if on {
        with_flame(block, Flame::Smouldering)
    } else if smoulders(block) {
        with_flame(block, Flame::Steady)
    } else {
        block
    }
}

/// **How big the flame over a block alight is** (`campfire::Flame`): the
/// undergrowth and a tree's twigs burn small, a crown burns as a campfire
/// does, and timber -- a trunk, a limb, a wall of boards -- burns tall.
/// `None` for anything not alight. What the client stands on each burning
/// block (`mesh::flame_block`), and what the haze over it is scaled by.
#[inline]
pub fn blaze_flame(block: BlockId) -> Option<crate::campfire::Flame> {
    use crate::campfire::Flame;
    Some(match block_kind(block) {
        BLOCK_BURNING_GRASS | BLOCK_BURNING_TWIG => Flame::Kindling,
        BLOCK_BURNING_LEAVES => Flame::Steady,
        BLOCK_BURNING_LOG | BLOCK_BURNING_BOUGH | BLOCK_BURNING_PLANKS => Flame::Roaring,
        _ => return None,
    })
}

/// What a fire's air is.
#[derive(Debug, Clone, PartialEq)]
pub enum Room {
    /// The fire is under the open sky, or in a hall too big to fill.
    Vented,
    /// A roof over it, and the smoke has nowhere to go: the cells it fills.
    Closed(Vec<(i32, i32, i32)>),
    /// A roof over it and a way out -- a doorway, a window, a hole in the
    /// roof: the cells it fills, and the share of a shut room's smoke that
    /// stays in them (`smoke_kept`).
    Leaky(Vec<(i32, i32, i32)>, f32),
}

/// How much of a shut room's smoke one open face in a *wall* lets out, as
/// the weight in `smoke_kept`.
///
/// **An opening thins the smoke; it does not clear it.** Smoke was all or
/// nothing: the air a fire could reach was followed, and if it got out
/// anywhere -- a doorway, a window, the gap under the eaves -- the room was
/// "vented" and held no smoke at all. Every house a player builds has a
/// way in, so no house ever smoked ("помещения не задымляются"), and the
/// smoke hole the whole mechanic was for was never needed. Now a doorway's
/// two open faces keep three quarters of the smoke in, and it is the hole
/// in the *roof* that clears a room, which is where smoke goes.
pub const SIDE_LEAK: f32 = 0.15;

/// ...and one open face in the *roof* over the room: smoke rises, and a
/// smoke hole one block across halves it.
pub const ROOF_LEAK: f32 = 1.0;

/// The share of a shut room's smoke a room with these openings keeps.
pub fn smoke_kept(side_faces: usize, roof_faces: usize) -> f32 {
    1.0 / (1.0 + SIDE_LEAK * side_faces as f32 + ROOF_LEAK * roof_faces as f32)
}

/// Is there a sky-blocking block over this cell, below `top`? The question
/// that tells the air inside a building from the air outside its door.
fn roofed(look: &impl Fn(i32, i32, i32) -> Option<BlockId>, at: (i32, i32, i32), top: i32) -> bool {
    ((at.1 + 1)..=top).any(|y| look(at.0, y, at.2).is_some_and(blocks_the_sky))
}

/// Does smoke pass through this block? Wherever the sky does: the rule the
/// rain and the fog use for a ceiling (`types::blocks_the_sky`).
#[inline]
fn smoke_passes(block: BlockId) -> bool {
    !blocks_the_sky(block)
}

/// The air a fire's smoke can reach, from the cell over the fire, going
/// sideways and up and never down, **under a roof**. `None` from `look` is a
/// cell nobody has loaded, and it is taken as open: smoke that might be
/// escaping into an unloaded chunk is not smoke to choke a player on.
///
/// The air followed is the air with a ceiling over it within
/// [`ROOM_MAX_RISE`]. An open cell beside it with no ceiling is a way out
/// through a wall (a doorway, a window); an open cell above it with no
/// ceiling is a way out through the roof. Neither is entered: each is
/// counted, and the room keeps [`smoke_kept`] of its smoke. A fire with no
/// roof over it is `Vented`, and so is one whose air runs past
/// [`ROOM_MAX_CELLS`] -- a hall, or a roof so wide it is a sky.
///
/// A cell over the fire that smoke cannot enter at all -- a block laid
/// straight on the flame -- is `Vented`: that fire is smothered, not
/// smoking a room, and its soot goes on that block.
pub fn smoke_room(look: impl Fn(i32, i32, i32) -> Option<BlockId>, fire: (i32, i32, i32)) -> Room {
    match walk_room(look, (fire.0, fire.1 + 1, fire.2), fire.1 + ROOM_MAX_RISE, |_| {}) {
        None => Room::Vented,
        Some(walk) if walk.side == 0 && walk.roof == 0 => Room::Closed(walk.cells),
        Some(walk) => {
            let kept = smoke_kept(walk.side, walk.roof);
            Room::Leaky(walk.cells, kept)
        }
    }
}

/// One face of a room met by [`walk_room`]: where its air stops.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Face {
    /// A way out, from a cell of the room in a direction: `dir.1` is one
    /// for a hole in the roof and nought for a gap in a wall.
    Opening { from: (i32, i32, i32), dir: (i32, i32, i32) },
    /// Something the air cannot pass, beside the room (`ceiling` false) or
    /// over it (`ceiling` true). The floor is never met: the walk does not
    /// go down.
    Solid { block: BlockId, ceiling: bool },
}

/// The air [`walk_room`] followed, and how many ways out it found.
#[derive(Debug, Clone, PartialEq)]
pub struct Walk {
    /// Sorted, so the first is the same cell whoever walked it.
    pub cells: Vec<(i32, i32, i32)>,
    pub side: usize,
    pub roof: usize,
}

/// The walk under [`smoke_room`], from `start`, with ceilings looked for up
/// to `top`, handing every face it meets to `face`. `None` is air that is
/// not a room: no roof near, a cell nobody has loaded, or more than
/// [`ROOM_MAX_CELLS`].
///
/// **One walk for the smoke and the warmth** (`shelter::survey`). They ask
/// different things of a room -- where the smoke goes; what the walls are
/// made of and which way the gaps face the wind -- and the obvious thing
/// was a second flood fill for the second question. Two walks are two rules
/// for what a room is, and the day they disagree a hut is smoky like a
/// house and cold like a field. So the walk is written once, and each asker
/// keeps what it wants out of the faces.
pub fn walk_room(
    look: impl Fn(i32, i32, i32) -> Option<BlockId>,
    start: (i32, i32, i32),
    top: i32,
    mut face: impl FnMut(Face),
) -> Option<Walk> {
    match look(start.0, start.1, start.2) {
        None => return None,
        Some(block) if !smoke_passes(block) => return None,
        _ => {}
    }
    // Open air is a fire with no roof over it *or beside it*. A fire under
    // its own smoke hole has sky straight over it and a roof all round, and
    // that is a room with a hole in it, not a field.
    let roof_near = roofed(&look, start, top)
        || [(1, 0), (-1, 0), (0, 1), (0, -1)]
            .into_iter()
            .any(|(dx, dz)| roofed(&look, (start.0 + dx, start.1, start.2 + dz), top));
    if !roof_near {
        return None;
    }
    let mut seen: std::collections::HashSet<(i32, i32, i32)> = std::collections::HashSet::new();
    let mut queue = std::collections::VecDeque::new();
    let (mut side, mut roof) = (0usize, 0usize);
    seen.insert(start);
    queue.push_back(start);
    while let Some((x, y, z)) = queue.pop_front() {
        for (dx, dy, dz) in [(1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1), (0, 1, 0)] {
            let next = (x + dx, y + dy, z + dz);
            if seen.contains(&next) {
                continue;
            }
            let block = look(next.0, next.1, next.2)?;
            if !smoke_passes(block) {
                face(Face::Solid { block, ceiling: dy > 0 });
                continue;
            }
            if next.1 > top || !roofed(&look, next, top) {
                if dy > 0 {
                    roof += 1;
                } else {
                    side += 1;
                }
                face(Face::Opening { from: (x, y, z), dir: (dx, dy, dz) });
                continue;
            }
            seen.insert(next);
            if seen.len() > ROOM_MAX_CELLS {
                return None;
            }
            queue.push_back(next);
        }
    }
    let mut cells: Vec<_> = seen.into_iter().collect();
    cells.sort_unstable();
    Some(Walk { cells, side, roof })
}

/// How thick a closed room of this many cells gets with one fire in it.
pub fn smoke_target(cells: usize) -> f32 {
    (SMOKE_FILLS_CELLS / cells.max(1) as f32).clamp(0.0, 1.0)
}

// ---- soot ----

/// How long a fire burns under a ceiling before it darkens by a stage, in
/// seconds: a minute and a half, so a ceiling over an evening's fire is
/// visibly darker by the time the meal is cooked, and black in three.
///
/// **It was five minutes**, which meant the first stage came after longer
/// than most players keep a fire going under a roof they are watching, and
/// the report was "копоти нету". A ceiling that says a fire has been lit
/// under it has to say so the first evening.
pub const SOOT_STAGE_SECONDS: f32 = 90.0;

/// The darkest a ceiling gets.
pub const SOOT_STAGES: u8 = 3;

/// Can this block be sooted? The stuff a ceiling over a hearth is built of:
/// boards of both woods, pegged or not, cobble and fired brick.
///
/// **Not a log**, whose variant field is its axis; **not** anything else
/// whose variant already means something. See `types::may_carry_variant`,
/// which asks this.
///
/// **Not dressed stone either**, and that one is a trade. A hearth in a
/// cave would blacken its roof, and that would be right -- but stone is
/// what the anti-cheat's tests hold up as the block no bits may ever be
/// set on (`a_stone_block_never_carries_orientation_bits`), because it is
/// the block most placed and most broken, and a second id for it is a
/// second slot in every pack. A cave does not need its roof to say a fire
/// has been lit in it; a house built of cobble and boards does.
#[inline]
pub fn may_carry_soot(block: BlockId) -> bool {
    // Boards by what they are, as `fuel` finds them: anything that can be
    // pegged or has been is boards, so a new wood's planks soot too.
    crate::types::pegged_form(block).is_some()
        || crate::types::is_pegged(block)
        || matches!(block_kind(block), BLOCK_COBBLESTONE | BLOCK_BRICKS)
}

/// How sooted a block is: nought to [`SOOT_STAGES`].
///
/// **The values past the last stage are not more soot.** They used to read
/// as the blackest ceiling, and nothing wrote them; they are a board's
/// weathering now (`weathering`, which explains the sharing), and a rotten
/// roof read as soot would be a roof the rain may no longer touch.
#[inline]
pub fn soot(block: BlockId) -> u8 {
    if !may_carry_soot(block) {
        return 0;
    }
    let code = ((block & VARIANT_MASK) >> VARIANT_SHIFT) as u8;
    if code > SOOT_STAGES {
        0
    } else {
        code
    }
}

/// The same block at a soot stage. Anything that cannot carry soot comes
/// back as it was -- **and so does a board the weather has already
/// greyed**, which the smoke does not blacken. See `weathering`.
#[inline]
pub fn with_soot(block: BlockId, stage: u8) -> BlockId {
    if !may_carry_soot(block) || crate::weathering::weathering(block) > 0 {
        return block;
    }
    block_kind(block) | (BlockId::from(stage.min(SOOT_STAGES)) << VARIANT_SHIFT)
}

/// The first block over a fire that its heat and smoke meet, within
/// [`ROOM_MAX_RISE`]: the ceiling that sooting darkens. `None` under open
/// sky, or where nobody has loaded the column.
pub fn ceiling_over(look: impl Fn(i32, i32, i32) -> Option<BlockId>, fire: (i32, i32, i32)) -> Option<(i32, i32, i32)> {
    for rise in 1..=ROOM_MAX_RISE {
        let at = (fire.0, fire.1 + rise, fire.2);
        let block = look(at.0, at.1, at.2)?;
        if blocks_the_sky(block) {
            return Some(at);
        }
    }
    None
}

// ---- ash on a field ----
//
// "Make ash useful." Ash was a thing a hearth put in its ash slot and a pile
// burnt in the open left behind, and nothing asked for it. Three uses were
// weighed:
//
// * **Lye for the tannery** -- ash and water leached into a bath that
//   loosens hair. Right, and it lands on the drying rack, whose clock is
//   already the weather's and the hide's; a second input to it would be a
//   second number on a screen that is already about waiting.
// * **Ash to keep food** -- packed round meat in a crock. It would be a
//   recipe that turns one perishable into a slower one, and the rot clock
//   already has salt for exactly that; two answers to one problem, and the
//   worse one would be the one nobody used.
// * **Ash on a field (chosen).** Slash-and-burn is how the first farmers
//   fed poor ground, and what it creates is a real decision in a place
//   the game already has one: fertility decides where a field is worth
//   making (`worldgen::Fertility`), and a steppe camp with thin soil and a
//   hearth burning every night now has a way to farm where it lives
//   instead of walking to the river silt -- at the price of the hearth's
//   ash, which the hearth pays out one lump a load. And it is seen: a
//   dressed furrow is drawn grey.

/// How much quicker a crop grows on ground dressed with ash, as a
/// multiplier on its time -- two thirds, `Fertility::Rich`'s own figure, so
/// a dressed field on poor ground is about as good as undressed good ground
/// and a dressed field on good ground is better still.
///
/// **For one crop.** The dressing is spent when what grows on it comes ripe
/// (`logic::growth` on the server), so a field wants ash again every
/// harvest -- a hearth's worth of evenings for a field's worth of bread,
/// which is the trade.
pub const ASH_DRESSING_FACTOR: f32 = 2.0 / 3.0;

/// The variant bit that says tilled earth has been dressed with ash.
const DRESSED: BlockId = 1 << VARIANT_SHIFT;

/// Is this farmland dressed with ash?
#[inline]
pub fn is_dressed(block: BlockId) -> bool {
    block_kind(block) == crate::types::BLOCK_FARMLAND && block & DRESSED != 0
}

/// This farmland, dressed with ash; `None` for anything that is not
/// farmland or is already dressed.
///
/// **Ash also rests a tired furrow** ([`is_tired`]): the dressing clears the
/// flag. What a harvest takes out of the ground that ash puts back is most
/// of what the first farmers knew about it -- potash is named for the pot the
/// ash was leached in -- and a furrow that could be dressed and still be
/// tired would be two debts where the player sees one field.
#[inline]
pub fn dressed(block: BlockId) -> Option<BlockId> {
    (block_kind(block) == crate::types::BLOCK_FARMLAND && !is_dressed(block))
        .then_some((block & !TIRED) | DRESSED)
}

// ---- a furrow cropped out ----
//
// "Make farming realistic." A field sown year after year on the same ground
// gives less every year; that is the whole reason the first farmers moved on
// (slash-and-burn), rested a field (fallow) or carried muck and ash to it.
// Three shapes were weighed:
//
// * **Nutrients, three numbers a cell** (TerraFirmaCraft's nitrogen,
//   phosphorus and potassium, each crop eating one). It is the true shape,
//   and it asks the player to keep three hidden numbers per block in their
//   head -- which is bookkeeping, and crops that differ only in which number
//   they eat are one crop three times.
// * **Yield falls.** Truer to the record, and invisible until the harvest,
//   by which time the decision is a season old.
// * **The furrow tires (chosen).** One bit: a crop that ripens on undressed
//   ground leaves it tired, a tired furrow grows the next crop slower, and
//   it comes back by resting bare for a crop's worth of time or by ash. So
//   one field is slow, two fields sown in turn are quick, and ash is the
//   short cut -- three answers, each a trade, and the ground shows which
//   furrows are tired.

/// The variant bit that says a crop was taken off this farmland undressed
/// and the ground has not rested since.
const TIRED: BlockId = 2 << VARIANT_SHIFT;

/// How much longer a crop takes on a tired furrow, as a multiplier on its
/// time: the inverse of what ash gives, so a tired field dressed is a
/// rested one and a rested one is the field it always was.
pub const TIRED_FIELD_FACTOR: f32 = 1.5;

/// Is this farmland cropped out?
#[inline]
pub fn is_tired(block: BlockId) -> bool {
    block_kind(block) == crate::types::BLOCK_FARMLAND && block & TIRED != 0
}

/// The furrow a harvest leaves: plain earth if it was dressed (the ash is
/// what the crop took), tired if it was not. `None` for anything that is
/// not farmland.
#[inline]
pub fn after_harvest(block: BlockId) -> Option<BlockId> {
    if block_kind(block) != crate::types::BLOCK_FARMLAND {
        return None;
    }
    Some(if is_dressed(block) {
        block_kind(block)
    } else {
        block_kind(block) | TIRED
    })
}

/// The furrow after it has lain fallow: the flag gone, whatever else it had.
#[inline]
pub fn rested(block: BlockId) -> BlockId {
    block & !TIRED
}

/// Can this block carry the dressing in its variant field? Farmland, and
/// only farmland. See `types::may_carry_variant`.
#[inline]
pub fn may_carry_dressing(block: BlockId) -> bool {
    block_kind(block) == crate::types::BLOCK_FARMLAND
}

#[cfg(test)]
#[path = "wildfire_tests.rs"]
mod tests;
