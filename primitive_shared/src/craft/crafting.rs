//! Recipes.
//!
//! ## Shapeless, on purpose
//!
//! A recipe is a bag of ingredients and a result, not a pattern on a
//! grid. A grid needs a grid to arrange things on, which is a second
//! inventory screen with its own drag rules and its own ways to lose a
//! stack -- a lot of machine for a block palette this small. With eleven
//! block types there is no shape to express that a bag cannot.
//!
//! ## Shared, and checked on the server
//!
//! The client lists recipes to show what is possible and greys out what
//! is not; the server runs the same table to decide what actually
//! happens. Both read this file, so a client cannot invent a recipe --
//! it can only ask for one by index, and the server looks that index up
//! in its own copy.

use crate::inventory::Inventory;
use crate::types::{
    BlockId, BLOCK_STONE_AXE, BLOCK_BRONZE_AXE, BLOCK_COPPER_AXE, BLOCK_IRON_AXE,
    BLOCK_JUG_WATER,
};

/// Where a recipe can be run.
///
/// Two values, and the second one is the whole of what 1.5 added to
/// crafting. A recipe used to be something you could do standing
/// anywhere, which is right for tying fibre around a stick and is a lie
/// about smelting copper -- and the lie was *written down* in the old
/// note below, which said the fire was "implied".
///
/// It is not implied any more. `Heat` means the player has to be beside
/// a burning campfire, and that turns every metal recipe from a menu
/// entry into a place you have to build and keep alight -- in the rain,
/// with fuel you had to go and get. Which is what a forge is, minus the
/// second inventory screen a forge would have cost.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Station {
    /// Hands, anywhere. Most of the table.
    Hands,
    /// Beside a lit fire of any kind. Cooking, and burning wood down to
    /// charcoal.
    Heat,
    /// Beside a lit **kiln**. Everything that melts or fires.
    ///
    /// **The rung 1.5 was missing.** Every metal recipe used to say
    /// `Heat`, which put the whole of metallurgy over a ring of stones
    /// in a meadow -- and a campfire is about six hundred degrees where
    /// copper melts at a thousand and eighty-five. It was the one step
    /// in this world's progression that could not have happened.
    ///
    /// So there is a second fire, built out of the riverbank, and it is
    /// where metal is *worked*: bronze alloyed, steel cemented, every
    /// metal tool forged or cast (`crafting/forge.rs`). It is not where
    /// every ingot comes from, which this note once said and stopped being
    /// true: copper and tin are smelted in a crucible over any fire -- the
    /// pot concentrates the heat, which is why the kiln is needed to make
    /// the pot and not to use it (`crafting/heat.rs`) -- and iron comes out
    /// of the bloomery (`Station::Bloomery`). What the kiln costs the
    /// player is a clay pit, a load of charcoal and a decision about where
    /// to put the thing; what it buys is that the order they climb the
    /// ladder in is the order it was actually climbed: fire, then pottery,
    /// then metal. See `types::BLOCK_KILN`.
    Forge,
    /// Beside a lit **bloomery**. Iron, and only iron.
    ///
    /// A third fire, because iron is not copper and cannot be treated as
    /// it. Copper melts at 1085 degrees and a pot in a good fire reaches
    /// that; iron melts at 1538, which nothing in the ancient world
    /// reached at all. What a bloomery does instead is *reduce* the ore
    /// below its melting point in a tall charcoal shaft -- see
    /// `types::BLOCK_BLOOMERY` -- and what comes out is not an ingot but
    /// a bloom that still has the slag in it.
    Bloomery,
    /// Beside a **joiner's bench** (`types::BLOCK_WORKBENCH`).
    ///
    /// **The four workshops are not hearths**, and the difference is the
    /// whole of how they run: nothing is loaded, nothing burns and nothing
    /// waits. A workshop row is crafted from the pack, at once, by the same
    /// path a hand row takes (`craft`), and all the station adds is the
    /// question "is one within reach" -- asked of the world the way a fire
    /// is, by the client for the menu and by the server for the verdict.
    ///
    /// **What a workshop is for is a better way, never the only way to
    /// survive.** The rows that keep a player alive in a field -- a stool, a
    /// straw bed, a chest, a frame, a coil pot, a pebble's grinding -- stay in
    /// the hands. What moves to the bench is what a bench is: joinery square
    /// enough to hang a door on, and boards sawn rather than split.
    ///
    /// Rejected, and written down because the first version of this answer
    /// was "no stations at all" (see the changelog):
    ///
    /// * **Every wooden row at the bench.** It would turn the first night's
    ///   chest into a walk home, and a chest is what a far camp needs most.
    ///   A station that is merely a toll on things the field already made is
    ///   the chore this codebase refuses.
    /// * **The bench as a bonus with nothing behind it** -- the same rows,
    ///   cheaper. Better, and still not enough: the player asked for a place
    ///   where *harder* things are made, and a door, a bed, a chair and a
    ///   table are the pieces that make a camp a house.
    /// * **One "workshop" block for all four trades.** One flag instead of
    ///   four, and one decision instead of four: a potter's yard by the clay
    ///   bank and a mason's block at the quarry are places a player chooses,
    ///   and one bench that does everything would be built once, at home,
    ///   and never thought about again.
    Bench,
    /// Beside a **mason's block** (`types::BLOCK_MASON_BLOCK`). See `Bench`.
    Mason,
    /// Beside a **potter's wheel** (`types::BLOCK_POTTERS_WHEEL`). See `Bench`.
    Wheel,
    /// Beside a **currier's bench** (`types::BLOCK_LEATHER_BENCH`). See `Bench`.
    Leather,
}

impl Station {
    /// The four workshops, in the order the menu offers them.
    pub const WORKSHOPS: [Station; 4] = [Station::Bench, Station::Mason, Station::Wheel, Station::Leather];

    /// Whether a hearth runs this row, rather than the player's hands.
    ///
    /// **Its own question now, and it used to be `!= Hands`.** Every row that
    /// was not a hand row was a fire row, so "not by hand" meant "load it
    /// into a hearth" all over the tree -- the craft path refused it, the
    /// menu hid it, the pit looked for it. A workshop row is neither: it is
    /// crafted from the pack like a hand row and only asks where the player
    /// stands. Left as `!= Hands`, every one of those places would have sent
    /// a door to the kiln.
    pub fn is_hearth(self) -> bool {
        matches!(self, Station::Heat | Station::Forge | Station::Bloomery)
    }

    /// The block that is this workshop, if it is one.
    pub fn workshop_block(self) -> Option<BlockId> {
        match self {
            Station::Bench => Some(crate::types::BLOCK_WORKBENCH),
            Station::Mason => Some(crate::types::BLOCK_MASON_BLOCK),
            Station::Wheel => Some(crate::types::BLOCK_POTTERS_WHEEL),
            Station::Leather => Some(crate::types::BLOCK_LEATHER_BENCH),
            Station::Hands | Station::Heat | Station::Forge | Station::Bloomery => None,
        }
    }

    /// The workshop a block is, if it is one. The inverse of `workshop_block`,
    /// and the one question both sides' scans of the world ask of a cell.
    pub fn of_workshop(block: BlockId) -> Option<Station> {
        let kind = crate::types::block_kind(block);
        Station::WORKSHOPS.into_iter().find(|s| s.workshop_block() == Some(kind))
    }
}

/// What a player has within reach to work at.
///
/// A pair of bools rather than the single `beside_fire` this replaced,
/// because there are two hearths now and the recipes distinguish them.
/// One value carried end to end -- the client works it out from the
/// chunks it has, the server from its own fire map, and both hand it to
/// `feasibility` -- so a menu row that is offered is a craft that will
/// be allowed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Heat {
    /// A lit campfire within `types::FIRE_WORKING_RANGE`.
    pub fire: bool,
    /// A lit kiln within the same.
    pub kiln: bool,
    /// A lit bloomery within the same.
    pub bloomery: bool,
    /// The workshops within the same range, as bits by their place in
    /// `Station::WORKSHOPS`.
    ///
    /// **Still called `Heat`, and it is not only heat any more.** The name is
    /// carried by the craft path on both sides, the hearth tests and the mod
    /// API's `heat_at`; renaming it would touch all of them to say what this
    /// comment says. A mask rather than four more bools because a workshop
    /// is found by one scan that asks `Station::of_workshop` of every cell,
    /// and a bit by index is what that scan can set without a match of its
    /// own to keep in step with the list.
    pub workshops: u8,
}

impl Heat {
    /// Nothing burning anywhere near: a player standing in a field.
    pub const NONE: Heat = Heat { fire: false, kiln: false, bloomery: false, workshops: 0 };

    /// Marks a workshop as within reach.
    pub fn with_workshop(mut self, station: Station) -> Heat {
        if let Some(bit) = Station::WORKSHOPS.iter().position(|&s| s == station) {
            self.workshops |= 1 << bit;
        }
        self
    }

    /// Is this workshop within reach?
    pub fn has_workshop(self, station: Station) -> bool {
        Station::WORKSHOPS.iter().position(|&s| s == station).is_some_and(|bit| self.workshops & (1 << bit) != 0)
    }

    /// Can work be done here?
    ///
    /// **A kiln counts as a fire.** It is the hotter of the two and it
    /// is lit; a player who has built one and is asked to lay a campfire
    /// beside it to cook their dinner has been given a chore rather than
    /// a decision. The reverse is not true and is the whole point.
    pub fn allows(self, station: Station) -> bool {
        match station {
            Station::Hands => true,
            // Any fire at all, a bloomery included: they are all fires,
            // and a player standing at one they can cook over should be
            // able to cook.
            Station::Heat => self.fire || self.kiln || self.bloomery,
            Station::Forge => self.kiln,
            Station::Bloomery => self.bloomery,
            Station::Bench | Station::Mason | Station::Wheel | Station::Leather => self.has_workshop(station),
        }
    }
}

/// One thing a player can make.
#[derive(Debug, Clone, Copy)]
pub struct Recipe {
    /// Shown in the crafting menu, which draws the ingredients and the
    /// result as icons beside it. Keep it to the *thing made*: "planks",
    /// not "planks from a log". The pictures say what it is made from,
    /// and a row of prose as wide as the column is a row that has to be
    /// truncated.
    pub name: &'static str,
    /// What it costs. Every entry must be present in full.
    pub inputs: &'static [(BlockId, u32)],
    /// What comes out.
    pub output: (BlockId, u32),
    /// Where it can be done. See `Station`.
    ///
    /// A field on the recipe rather than a separate list of "hot"
    /// recipes, for the reason the block table gives at the top of
    /// `blocks`: two lists that have to agree are a bug waiting for
    /// somebody to add a row to one of them.
    pub station: Station,
    /// What the player gets *back* on top of the output.
    ///
    /// **For equipment rather than ingredients.** Melting ore consumes
    /// the ore and the charcoal and uses up neither the crucible nor the
    /// mould -- a pot you had to throw away after one pour would not be
    /// a pot, it would be a very slow ingredient. Without this the only
    /// way to express that was to leave the vessel out of the recipe
    /// altogether, which is to say to pretend it is not needed.
    ///
    /// Empty for nearly every row, so it costs a word per recipe and
    /// nothing to read past.
    pub returns: &'static [(BlockId, u32)],
    /// The chance, in 0..1, that the attempt spends its inputs and
    /// makes nothing.
    ///
    /// **Knapping, and only knapping.** A nodule struck wrong does not
    /// give a smaller blade; it gives gravel, and the next nodule is the
    /// only way on. That is what the player asked for in as many words
    /// -- "you take a flint, work it, it breaks, again, until you get a
    /// blade" -- and it is what makes a knife head a thing you *tried
    /// for* rather than a line in a menu. Nothing else in the table
    /// fails: a pot is thrown badly and thrown again from the same
    /// clay, and a haft is a stick until it is a haft.
    ///
    /// A field on every recipe rather than a list of the ones that can
    /// fail, for the reason `station` gives: every row states its
    /// chance, and a new knapping row cannot forget to. The roll itself
    /// is the caller's -- see `craft` and `Attempt` -- so the table
    /// stays a table and a test can say what a failure costs without
    /// dice.
    pub failure: f32,
}

/// How the roll against `Recipe::failure` came out.
///
/// Decided by whoever holds the dice and handed in, rather than rolled
/// inside `craft`: the shared crate has no random source on purpose
/// (the client would need one that agrees with the server's, and it
/// cannot), and a `craft` that rolled for itself would be a `craft` no
/// test could call twice and get the same pack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Attempt {
    /// The blow landed. The ordinary case, and the only one a recipe
    /// with `failure: 0.0` can have.
    Succeeds,
    /// The nodule shattered: the inputs are spent and nothing is made.
    Fails,
}

/// What a call to `craft` did to the pack.
///
/// Three answers where there used to be two, because a failed knapping
/// is neither: the flint is gone, which "refused" would deny, and there
/// is no blade, which "made" would claim. The server tells the player
/// something different for each, and a mod counting what it made must
/// not count a shattered nodule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Crafted {
    /// Inputs spent, output in the pack, equipment back.
    Made,
    /// Inputs spent, nothing made -- the equipment still comes back,
    /// because a pot survives a spoiled pour even if the pour does not.
    Failed,
    /// Nothing happened and nothing was spent.
    Refused,
}

impl Crafted {
    pub fn is_made(self) -> bool {
        self == Crafted::Made
    }
}

/// Every recipe, in menu order.
///
/// The index into this list is the recipe's identity on the wire, so
/// **inserting in the middle renames every recipe after it**. Add at the
/// end unless the protocol version is going up anyway.
///
/// **Written in eight files, one a station, and put together here.** The
/// rows live under `crafting/` in the file of the place they are made at --
/// `hands.rs`, `heat.rs`, `forge.rs`, `bloomery.rs`, `bench.rs`, `mason.rs`,
/// `wheel.rs`, `leather.rs` -- and each row says its own index:
/// `r(17, "beam", ..)`. `assemble` puts every row at its index and stamps it
/// with its file's station, and it refuses to compile a table where an index
/// is given twice or left out. So a new recipe takes `RECIPES.len()` as its
/// number in whichever file it belongs, and a row moved to another station
/// keeps its number. `every_recipe_keeps_the_index_it_had_before_the_table_was_split`
/// holds every name to the index it had.
///
/// This was one list of 342 rows, four thousand lines long, in the order
/// they had been added, the station changing eighty-eight times down it --
/// and a row was eight lines where what it said was one.
///
/// Rejected: **a list per station, joined end to end**. The stations were
/// interleaved, so joining them would have renumbered nearly every recipe
/// on the wire, in every save and in every mod. Rejected too: **the files
/// in any order, and a list of names giving the order** -- two lists that
/// have to agree, which is the bug `Recipe::station` was made a field to
/// avoid, and names repeat (every wood has its "planks").
pub const RECIPES: &[Recipe] = &assemble::<{ row_count(STATIONS) }>(STATIONS);

mod bench;
mod bloomery;
mod forge;
mod hands;
mod heat;
mod leather;
mod mason;
mod wheel;

/// Every station's file, and the station its rows are made at.
const STATIONS: &[(Station, &[Row])] = &[
    (Station::Hands, hands::ROWS),
    (Station::Heat, heat::ROWS),
    (Station::Forge, forge::ROWS),
    (Station::Bloomery, bloomery::ROWS),
    (Station::Bench, bench::ROWS),
    (Station::Mason, mason::ROWS),
    (Station::Wheel, wheel::ROWS),
    (Station::Leather, leather::ROWS),
];

/// One line of a station's file: a recipe with its index and without its
/// station, which is the file it is written in.
#[derive(Clone, Copy)]
struct Row {
    index: usize,
    name: &'static str,
    inputs: &'static [(BlockId, u32)],
    output: (BlockId, u32),
    returns: &'static [(BlockId, u32)],
    failure: f32,
}

/// A recipe as nearly every row is: `inputs` in, `output` out, nothing back,
/// never a failure. `index` is its place in `RECIPES`.
const fn r(index: usize, name: &'static str, inputs: &'static [(BlockId, u32)], output: (BlockId, u32)) -> Row {
    Row { index, name, inputs, output, returns: &[], failure: 0.0 }
}

impl Row {
    /// What the player gets back besides the output. See `Recipe::returns`.
    const fn returns(self, returns: &'static [(BlockId, u32)]) -> Row {
        Row { returns, ..self }
    }

    /// The chance the attempt spends its inputs and makes nothing. See
    /// `Recipe::failure`.
    const fn fails(self, failure: f32) -> Row {
        Row { failure, ..self }
    }

    const fn at(self, station: Station) -> Recipe {
        Recipe {
            name: self.name,
            inputs: self.inputs,
            output: self.output,
            station,
            returns: self.returns,
            failure: self.failure,
        }
    }
}

const fn row_count(stations: &[(Station, &[Row])]) -> usize {
    let mut count = 0;
    let mut s = 0;
    while s < stations.len() {
        count += stations[s].1.len();
        s += 1;
    }
    count
}

/// The stations' rows, each at its own index.
const fn assemble<const N: usize>(stations: &[(Station, &[Row])]) -> [Recipe; N] {
    let mut table = [stations[0].1[0].at(stations[0].0); N];
    let mut filled = [false; N];
    let mut s = 0;
    while s < stations.len() {
        let (station, rows) = stations[s];
        let mut i = 0;
        while i < rows.len() {
            let row = rows[i];
            assert!(row.index < N, "a recipe's index is past the end of the table: the next free one is RECIPES.len()");
            assert!(!filled[row.index], "two recipes have the same index");
            filled[row.index] = true;
            table[row.index] = row.at(station);
            i += 1;
        }
        s += 1;
    }
    let mut i = 0;
    while i < N {
        assert!(filled[i], "an index has no recipe: the table has a hole in it");
        i += 1;
    }
    table
}

// ---- retired rows ----
//
// **Kept for their index, never made.** A row's index is its identity on the
// wire and in a mod's hands, so a recipe that should not exist cannot simply
// be cut out of the table: every row after it would be renamed. These are
// the rows that made one thing out of another that it could never be:
//
// * "beam", and every wood's beam after it ("birch beam", "fir beam",
//   "saxaul beam", "pine beam", "willow beam") -- six boards back into a
//   whole log;
// * "mulch", "thatch" and "reed thatch" -- four leaves, eight fibres or
//   four reeds into a block of earth;
// * "turf" -- earth and leaves into a living sod;
// * "knapped stone" and "flint knapping" -- loose stones and flint pressed
//   into a block of cobble;
// * "bundle leaves" -- handfuls of dead leaves back into a living crown.
//
// Earth is dug, sod is cut with the earth under it, cobble comes out of rock
// with a pick, and a log is a tree. A retired row is never known
// (`discovery::Discovered::of`), never has its ingredients
// (`has_ingredients`) -- so it is never offered and the server refuses it
// -- and is never a use of anything (`uses`).
//
// Rejected: **a row that makes nothing out of nothing** in each slot. It
// would still be a row the book lists and a mod enumerates, with a name
// that means nothing; a name that says what used to be there is the better
// tombstone.

/// The rows kept for their place in the table and never made. See above.
//
// "grass tuft" went with the rest of the inside-out rows: three fibre twisted
// back into a tuft of living grass, which the owner struck out ("удали крафт
// травы из волокна") -- a tuft is dug out of a meadow with its root, never
// made from the string it gave.
//
// "stall" is the one row here retired for a different reason: not a thing
// made out of what it could never be, but the barter stall, which the owner
// struck out of the game altogether (`types::RETIRED_STALL`). Its row stays
// for its number, like the rest.
//
// The other woods' beams and "reed thatch" were the same mistake left
// behind when "beam" and "thatch" went: the owner's ruling was that fibre
// never becomes living grass and boards are never glued back into a log,
// and a birch log out of birch boards is the oak's beam with another bark.
// "press cheese" is retired for the stall's kind of reason: not a wrong
// thing made, but a way of making it the owner replaced. A cheese is milk
// set with rennet in a barrel and the curd salted (`dairy`), and two bowls
// pressed in the hand on the spot would be a second, quicker road to the
// same young cheese that made the barrel a detour. Its row stays for its
// number (281), so a recipe book and a mod that counted to it still agree.
//
// Rejected: **keeping the woods' beams as "joinery"** -- six boards make a
// log's worth of something, but that something is a frame or a chest, and
// those rows exist; a beam that *is* a log is the one thing it cannot be.
const RETIRED: &[&str] = &[
    "beam",
    "mulch",
    "turf",
    "thatch",
    "knapped stone",
    "flint knapping",
    "bundle leaves",
    "grass tuft",
    "stall",
    "birch beam",
    "reed thatch",
    "fir beam",
    "saxaul beam",
    "pine beam",
    "willow beam",
    "press cheese",
];

/// Whether this row is one of the retired ones: kept for its index, never
/// offered, never made.
pub fn is_retired(recipe: &Recipe) -> bool {
    RETIRED.contains(&recipe.name)
}

/// Why a craft cannot happen, or that it can.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Feasibility {
    Ready,
    MissingIngredients,
    /// The output has nowhere to go.
    NoRoom,
    /// It wants a fire, and there is not one within reach.
    ///
    /// Its own answer rather than folded into `MissingIngredients`,
    /// because it is a completely different thing for the player to do
    /// about it: one of them means "go and find more tin" and the other
    /// means "you have everything, go and stand by the fire". A menu
    /// that said "missing ingredients" to somebody holding all of them
    /// would be a menu that lies.
    NeedsFire,
    /// It wants a lit kiln, and a campfire is not one.
    ///
    /// Split from `NeedsFire` for exactly the reason `NeedsFire` was
    /// split from `MissingIngredients`: a player standing at a blazing
    /// campfire holding an ore they cannot smelt needs to be told that
    /// the *fire* is wrong, not that there is no fire.
    NeedsForge,
    /// It wants a lit bloomery, and neither of the other two is one.
    NeedsBloomery,
    /// It wants a workshop, and that one is not within reach.
    ///
    /// One answer carrying the station rather than four answers, because
    /// what the player is told is the same sentence with a different bench
    /// in it -- and the menu draws the bench.
    NeedsWorkshop(Station),
}

impl Feasibility {
    pub fn is_ready(self) -> bool {
        self == Feasibility::Ready
    }
}

pub fn recipe(index: usize) -> Option<&'static Recipe> {
    RECIPES.get(index)
}

/// Whether a recipe could run against this inventory right now.
///
/// The room check matters as much as the ingredient one: consuming four
/// cobblestone and then finding nowhere to put the stone would destroy
/// them, and "my blocks vanished" is the worst possible bug report.
pub fn feasibility(inventory: &Inventory, recipe: &Recipe, heat: Heat) -> Feasibility {
    // Asked first, and deliberately: a player standing in a field with a
    // pack full of ore should be told what is *wrong* -- that there is
    // no fire -- rather than have the ore counted and then be told the
    // same thing anyway. It is also the cheapest of the three checks.
    if !heat.allows(recipe.station) {
        return match recipe.station {
            Station::Forge => Feasibility::NeedsForge,
            Station::Bloomery => Feasibility::NeedsBloomery,
            Station::Bench | Station::Mason | Station::Wheel | Station::Leather => {
                Feasibility::NeedsWorkshop(recipe.station)
            }
            Station::Hands | Station::Heat => Feasibility::NeedsFire,
        };
    }
    if !has_ingredients(inventory, recipe) {
        return Feasibility::MissingIngredients;
    }
    // ...and a hone is short of the one ingredient that matters when every
    // tool it could take is already sharp: honing a sharp edge would grind
    // off metal for nothing. See `tools::hone`.
    if is_rework(recipe) && worked_slot(inventory, recipe).is_none() {
        return Feasibility::MissingIngredients;
    }

    // Checked against a copy with the inputs already gone, because the
    // ingredients usually free the very slots the output needs -- four
    // cobblestone out of a full bar leaves room the naive check would
    // not see.
    let mut after = inventory.clone();
    let tool = used_tool(recipe);
    for &(block, amount) in recipe.inputs {
        // The tool stays in the pack and in its slot, so the room the craft
        // has is the room it has with the chisel still lying there -- which
        // is stricter than pretending the chisel's slot frees up, and it is
        // the truth. See `used_tool`.
        if tool == Some(block) {
            continue;
        }
        take_for(&mut after, recipe, block, amount);
    }
    if !after.has_room_for(recipe.output.0, recipe.output.1) {
        return Feasibility::NoRoom;
    }
    // What comes back needs somewhere to go as well, and it is checked
    // *after* the output has notionally landed -- otherwise a pack with
    // exactly one free slot would accept a craft that produces an ingot
    // and hands a crucible back, and one of the two would vanish.
    after.add(recipe.output.0, recipe.output.1);
    for &(block, amount) in recipe.returns {
        if tool.is_some_and(|tool| crate::types::block_kind(tool) == crate::types::block_kind(block)) {
            continue;
        }
        if !after.has_room_for(block, amount) {
            return Feasibility::NoRoom;
        }
        after.add(block, amount);
    }
    // ...and the tool itself has to still be there. Asked last, because it is
    // the one thing on the list a player cannot fix by emptying their pack.
    if tool.is_some() && tool_slot(inventory, recipe).is_none() {
        return Feasibility::MissingIngredients;
    }
    Feasibility::Ready
}

/// Is everything this recipe asks for in the pack?
///
/// Split out of `feasibility` because the two questions are asked by
/// different people. `feasibility` answers "what is stopping me", and it
/// deliberately reports the *station* first -- a player holding four
/// ingots wants to be told to go and stand at the kiln, not to have the
/// ingots counted at them. But the crafting menu asks something else
/// entirely: "is this worth listing at all", and that is this.
///
/// **They were the same call, and it was a bug that showed.** A player
/// standing in an empty field with an empty pack was offered every metal
/// recipe in the game -- because the station check fired first, so none
/// of them ever reported missing ingredients -- and then watched them
/// all *disappear* the moment they lit a fire, which is the one moment
/// they were closer to making one.
pub fn has_ingredients(inventory: &Inventory, recipe: &Recipe) -> bool {
    !is_retired(recipe)
        && recipe
        .inputs
        .iter()
        .all(|&(block, amount)| count_for(inventory, recipe, block) >= amount)
}

// ---- which stacks a recipe will take ----
//
// **By kind, with one exception, and it is water.** A jug's variant is what
// is in it (`types::vessel_water`), and every recipe used to count a jug of
// the sea as a jug of the river -- so dough was kneaded with sea water. That
// one is wrong in a way a baker would notice: sea water is three and a half
// per cent salt, twice what bread can carry. Pond water is *not* refused: the
// oven takes the loaf past two hundred degrees, which kills whatever made the
// pond unsafe, and refusing it would be the game pretending bread is not
// cooked. The quench in the steel rows takes any water on purpose.

/// Does this recipe refuse this particular stack of an ingredient it names?
///
/// `pub(crate)` for the hearth, which counts what is in its tray itself
/// (`hearth::next_recipe`): a fire loaded with a jug of the river used to
/// read as loaded for the salt row, and the boil that jug was put there for
/// never started.
pub(crate) fn refuses(recipe: &Recipe, id: BlockId) -> bool {
    use crate::types::{block_kind, vessel_water, BLOCK_DOUGH, BLOCK_SALT};
    // **Wet leather, pelt, cloth and wool wait until they are dry** (`wet`),
    // whatever the row: a sodden hide does not cut and wet wool does not
    // spin. Refused here, so the row counts only the dry ones and takes only
    // those -- a pack with a wet hide and a dry one makes one coat, from the
    // dry one, and the menu says it is short of the other.
    if crate::wet::must_dry_first(id) {
        return true;
    }
    // **A torch already tarred is not tarred again** (`types::TARRED`): the
    // rows that soak a made torch take only the fibre ones, so a stack of
    // each in the pack spends the fat on the one it improves.
    if crate::types::is_tarred_torch(id) && crate::types::is_tarred_torch(recipe.output.0) {
        return true;
    }
    if block_kind(id) != BLOCK_JUG_WATER {
        return false;
    }
    // **Water out of an eggshell goes into no recipe** (`types::JUG_SHELL`).
    // Every row that takes a jug of water hands back a *clay* jug, which is a
    // shell turned into a pot by kneading dough -- and a shell does not go on
    // a fire anyway, which is where most of those rows are worked. It is
    // drunk from, carried and poured into a barrel; the pot is the kitchen's.
    if crate::types::is_shell_jug(id) {
        return true;
    }
    match block_kind(recipe.output.0) {
        // ...and a must, for the dough's reason: honey in the sea is brine
        // with a sweetness in it, and nothing ferments in brine.
        BLOCK_DOUGH | crate::types::BLOCK_JUG_MUST => vessel_water(id) == crate::body::Water::Salt,
        // ...and the other way round for salt: boiling the river dry leaves
        // nothing, and a recipe that made salt out of it would make the coast
        // a detour nobody takes.
        BLOCK_SALT => vessel_water(id) != crate::body::Water::Salt,
        _ => false,
    }
}

/// Every slot holding `block`'s kind that this recipe refuses.
fn refused_slots(inventory: &Inventory, recipe: &Recipe, block: BlockId) -> Vec<usize> {
    let kind = crate::types::block_kind(block);
    inventory
        .slots()
        .iter()
        .enumerate()
        .filter(|(_, stack)| {
            stack.is_some_and(|stack| {
                crate::types::block_kind(stack.block) == kind && refuses(recipe, stack.block)
            })
        })
        .map(|(slot, _)| slot)
        .collect()
}

/// What else this row takes in the place of `block`: another wood's form of
/// it, another rock's rubble or a soil, a better rung of a tool's ladder.
/// The same list `count_for` counts, for the knowledge (`Discovered::of`) to
/// read the row the way the craft does.
pub fn stand_ins_for(recipe: &Recipe, block: BlockId) -> impl Iterator<Item = BlockId> + '_ {
    other_woods(recipe, block)
        .chain(other_ground(recipe, block))
        .chain(other_tools(block).filter(move |_| used_tool(recipe) == Some(block)))
}

/// How many of `block` in this pack the recipe would take.
///
/// `pub` for the pack's making card, which prints "have/need" beside every
/// ingredient and has to count the way the craft does: `Inventory::count`
/// of the named block alone printed "0/4" in red over a pack full of birch
/// boards for a row that names oak ones, and the craft then made it.
pub fn count_for(inventory: &Inventory, recipe: &Recipe, block: BlockId) -> u32 {
    let refused: u32 = refused_slots(inventory, recipe, block)
        .into_iter()
        .map(|slot| inventory.count_in(slot))
        .sum();
    let own = inventory.count(block).saturating_sub(refused);
    // ...the better rungs of a tool's ladder among them, so a player who
    // replaced their flint chisel with a bronze one does not find the rows
    // it unlocked greyed out again. See `other_tools`.
    own + stand_ins_for(recipe, block)
        .map(|stand_in| inventory.count(stand_in))
        .sum::<u32>()
}

// ---- any wood ----
//
// **A row that names oak takes any wood that has no row of its own.** A
// chest of fir boards is a chest, and a stool of saxaul is a stool; while
// there were two woods the birch said so by a copy of each row it wanted,
// and two more woods would have been two more copies of every row that
// names a log, a plank or a leaf. So the oak's row stands for them, and the
// copies the birch already has keep their meaning -- a birch log is stripped
// by "strip birch", not by both rows at once, which would list one craft
// twice in the menu.
//
// Rejected: *any wood in every oak row*. The rows that make a wood's own
// timber would then saw a fir log into oak planks. They have rows of their
// own for every wood, and that is exactly what excludes them: the rule is
// one rule, "not where this wood has a row", with no list of exceptions to
// keep true.

/// The other woods' forms of `block` this row takes in its place, in the
/// order `wood::WOODS` lists them. Empty for anything that is not an oak's
/// log, leaf, plank or pegged plank.
fn other_woods(recipe: &Recipe, block: BlockId) -> impl Iterator<Item = BlockId> + '_ {
    use crate::wood::{stands_in_for, WOODS};
    let kind = crate::types::block_kind(block);
    WOODS
        .iter()
        .enumerate()
        .skip(1)
        .filter_map(move |(index, wood)| {
            let form = [wood.log, wood.leaves, wood.planks, wood.pegged]
                .into_iter()
                .find(|&candidate| stands_in_for(kind, candidate) && candidate != kind)?;
            takes_other_woods(recipe, index).then_some(form)
        })
}

// ---- any stone, any earth ----
//
// **A row that names common rubble or dirt takes any rock's rubble of that
// form, or any soil** (`ground::stands_in_for`): a fire ring of granite cobble
// is a fire ring. The same exception as the woods' and for the same reason,
// said once: **a row that makes rubble or earth takes only what it names**,
// so crushing a cobble into pebbles cannot turn granite into common stone
// by way of a recipe. There are no per-rock rows to defer to, so that is the
// whole rule.

/// The other rocks' rubble and the soils this row takes for `block`, in
/// `ground`'s table order. Empty for anything that is not common rubble or
/// dirt, and for a row that makes rubble or earth.
fn other_ground(recipe: &Recipe, block: BlockId) -> impl Iterator<Item = BlockId> {
    let takes = !crate::ground::is_ground_form(recipe.output.0);
    crate::ground::stand_ins(block).filter(move |_| takes)
}

/// Does this row take the wood at `index` of `wood::WOODS` for the oak it
/// names -- is there no row making the same thing out of that wood by name?
///
/// **Worked out once**, a mask per row: the menu asks it of every row
/// every time the pack changes.
fn takes_other_woods(recipe: &Recipe, index: usize) -> bool {
    use std::sync::OnceLock;
    static MASKS: OnceLock<Vec<u8>> = OnceLock::new();
    let masks = MASKS.get_or_init(|| RECIPES.iter().map(own_rows).collect());
    // A row that is not in the table (a test's own) has no siblings to
    // defer to; its own timber is still its own.
    let at = RECIPES.iter().position(|row| std::ptr::eq(row, recipe));
    let mask = at.map_or_else(|| own_rows(recipe), |at| masks[at]);
    mask & (1 << index) == 0
}

/// The woods that have a row of their own for what `row` makes: bit `i` for
/// `wood::WOODS[i]`. **And every wood, for a row that makes a wood's own
/// timber** -- boards are the boards of the log they were sawn from.
fn own_rows(row: &Recipe) -> u8 {
    use crate::wood::{as_oak, wood_of, WOODS};
    if wood_of(row.output.0).is_some() {
        return u8::MAX;
    }
    let mut mask = 0u8;
    for (index, wood) in WOODS.iter().enumerate().skip(1) {
        let named = |block: BlockId| wood_of(block) == Some(wood);
        let sibling = RECIPES.iter().any(|other| {
            !std::ptr::eq(other, row)
                && other.output == row.output
                && other.station == row.station
                && other.inputs.len() == row.inputs.len()
                && other.inputs.iter().any(|&(block, _)| named(block))
                && other
                    .inputs
                    .iter()
                    .zip(row.inputs)
                    .all(|(&(theirs, a), &(ours, b))| a == b && as_oak(theirs) == crate::types::block_kind(ours))
        });
        if sibling {
            mask |= 1 << index;
        }
    }
    mask
}

/// `Inventory::take_exact`, stepping round the stacks the recipe refuses.
///
/// Those are lifted out, the take runs exactly as it always has, and they
/// go back into the slots they came from -- so a pack with no refused
/// stack in it, which is every pack for every recipe but one, goes through
/// the one path it always went through.
fn take_for(inventory: &mut Inventory, recipe: &Recipe, block: BlockId, amount: u32) -> bool {
    // **The named wood first, then the others in table order**, and all of
    // it or none: an oak row short of oak takes the rest in fir, and one
    // short of both takes nothing.
    let stand_ins: Vec<BlockId> = other_woods(recipe, block).chain(other_ground(recipe, block)).collect();
    if !stand_ins.is_empty() {
        if count_for(inventory, recipe, block) < amount {
            return false;
        }
        let mut left = amount;
        for kind in std::iter::once(block).chain(stand_ins) {
            let here = inventory.count(kind).min(left);
            if here > 0 && inventory.take_exact(kind, here) {
                left -= here;
            }
        }
        return left == 0;
    }
    let refused = refused_slots(inventory, recipe, block);
    if refused.is_empty() {
        return inventory.take_exact(block, amount);
    }
    let aside: Vec<(usize, crate::inventory::Stack)> = refused
        .into_iter()
        .filter_map(|slot| {
            let stack = inventory.slots()[slot]?;
            inventory.take_from(slot, stack.count);
            Some((slot, stack))
        })
        .collect();
    let taken = inventory.take_exact(block, amount);
    for (slot, stack) in aside {
        inventory.put_in_slot(slot, stack);
    }
    taken
}

// ---- working a thing rather than making one ----
//
// **Two kinds of row hand back the thing they took**: the poison, which
// smears paste on a spear, and the hone, which puts an edge back on a tool.
// `craft` used to treat both as making a *new* item out of the old one, and a
// new item is unworn -- so poisoning a spear with two toadstools mended it,
// and a hone would have been a free new axe. Both now take one particular
// stack and hand the same stack back, worked: its wear kept (the poison) or
// carried on to the next edge (`tools::hone`).

/// The ingredient a recipe *works* rather than spends: the one of the same
/// kind as what comes out. `None` for every row that makes something.
pub fn worked_kind(recipe: &Recipe) -> Option<BlockId> {
    // **Tarring a torch is not working one.** The rows that soak made
    // torches ("tallow dip" and its kin) take two or four and make as many:
    // read as a rework, they took one stack, handed back one torch and ate
    // the rest. The torch is spent and made again with a soaked wad, which
    // is a craft; the grass ones are told from the tarred by `refuses`.
    if crate::types::is_tarred_torch(recipe.output.0) {
        return None;
    }
    let made = crate::types::block_kind(recipe.output.0);
    recipe
        .inputs
        .iter()
        .map(|&(block, _)| crate::types::block_kind(block))
        .find(|&kind| kind == made)
}

/// Does this row work a thing rather than make one? See [`worked_kind`].
pub fn is_rework(recipe: &Recipe) -> bool {
    worked_kind(recipe).is_some()
}

fn is_hone(recipe: &Recipe) -> bool {
    // A whetstone or a bundle of horsetail: the two things an edge is kept
    // on (`types::BLOCK_HORSETAIL`).
    recipe.inputs.iter().any(|&(block, _)| {
        matches!(crate::types::block_kind(block), crate::types::BLOCK_WHETSTONE | crate::types::BLOCK_HORSETAIL)
    })
}

/// Which stack a rework would take: for a hone the bluntest tool, and among
/// equally blunt ones the most worn; for the poison a spear that has none on
/// it yet. `None` when there is nothing it would do anything to -- a hone
/// with every tool of that kind already sharp.
fn worked_slot(inventory: &Inventory, recipe: &Recipe) -> Option<usize> {
    let kind = worked_kind(recipe)?;
    let hone = is_hone(recipe);
    let adds = recipe.output.0 & crate::types::VARIANT_MASK;
    inventory
        .slots()
        .iter()
        .enumerate()
        .filter_map(|(slot, stack)| stack.map(|stack| (slot, stack)))
        .filter(|(_, stack)| crate::types::block_kind(stack.block) == kind)
        .filter(|(_, stack)| !hone || crate::tools::blunt_step(stack.block) > 0)
        .max_by_key(|&(slot, stack)| {
            let wants_it = if hone {
                u32::from(crate::tools::blunt_step(stack.block))
            } else {
                u32::from(stack.block & adds != adds)
            };
            (wants_it, stack.damage, std::cmp::Reverse(slot))
        })
        .map(|(slot, _)| slot)
}

// ---- a tool held while a thing is made ----
//
// **A third kind of row: one that *uses* a tool without spending it.** The
// crucible and the mould were already in `inputs` and `returns` at once, and
// that was enough for them, because a pot has no wear -- it comes back
// exactly as it went in. A chisel does have wear, and handing one back
// through `returns` would hand back a *new* one: the same bug the hone had
// (see `worked_kind` above), one step along. A chisel that mended itself
// every time it was used would be a chisel bought once, and then the cheaper
// furniture rows would simply be the furniture rows.
//
// So a tool named in both lists is taken out of the two of them and carried
// through `craft` by its slot: it is never taken, never re-added, and one
// point of wear is put on it if the craft went through -- `wear_tool`, the
// same call a swing makes, so a chisel worn to nothing disappears exactly as
// an axe does.
//
// Rejected: **a `tool` field on `Recipe`**. Four hundred rows would have
// grown a word saying `None`, and the fact is already written twice in the
// two rows that have it. Rejected: **wearing the tool in the server's
// `craft_for`**. The client has a copy of this table and works out for itself
// what a row would cost, so a rule the server alone knew would be a menu that
// promises a free chisel and a pack that disagrees a frame later.

/// The tools a row's named one stands for: a row that asks for a flint
/// chisel takes a bronze one too, and a row that asks for a stone hammer
/// takes any of the three.
///
/// **A ladder rather than a set**, and it is read from the named rung
/// upwards: the row names the cheapest tool that will do the job, and a
/// better one is allowed but never *required*. A row per metal was the
/// alternative -- six furniture rows instead of three -- and it is the copy
/// the woods were collapsed out of for exactly this reason (`other_woods`).
const TOOL_LADDERS: [&[BlockId]; 4] = [
    &[
        crate::types::BLOCK_STONE_HAMMER,
        crate::types::BLOCK_BRONZE_HAMMER,
        crate::types::BLOCK_IRON_HAMMER,
    ],
    &[crate::types::BLOCK_FLINT_CHISEL, crate::types::BLOCK_BRONZE_CHISEL],
    &[crate::types::BLOCK_COPPER_SAW, crate::types::BLOCK_BRONZE_SAW, crate::types::BLOCK_IRON_SAW],
    // The axe a log is split with ("planks"): the stone one named, the
    // wedged one and every metal one standing in.
    &[
        BLOCK_STONE_AXE,
        crate::types::BLOCK_WEDGED_AXE,
        BLOCK_COPPER_AXE,
        BLOCK_BRONZE_AXE,
        BLOCK_IRON_AXE,
    ],
];

/// The better tools that stand in for `block`, from the rung above it up.
/// Empty for everything that is not on a ladder.
fn other_tools(block: BlockId) -> impl Iterator<Item = BlockId> {
    let kind = crate::types::block_kind(block);
    TOOL_LADDERS
        .iter()
        .find_map(|ladder| ladder.iter().position(|&rung| rung == kind).map(|at| &ladder[at + 1..]))
        .unwrap_or(&[])
        .iter()
        .copied()
}

/// The tool a row *uses*: named in `inputs` and handed back in `returns`,
/// and worn rather than unchanged by the work. `None` for every other row,
/// the crucible's and the mould's included -- a pot has no durability.
pub fn used_tool(recipe: &Recipe) -> Option<BlockId> {
    recipe.inputs.iter().map(|&(block, _)| block).find(|&block| {
        recipe.returns.iter().any(|&(back, _)| crate::types::block_kind(back) == crate::types::block_kind(block))
            && crate::types::tool_durability(block).is_some()
    })
}

/// How good the tool this row is worked with is, 0..1, for
/// `quality::Maker::tool`.
///
/// One for a row that needs no tool, and that is not the insult it looks
/// like: `Maker::tool` asks "how good is what you are working with", and
/// for a row worked with your hands the answer is your hands. Zero is for
/// a row that *wants* a chisel and is being attempted without one, which
/// `feasibility` refuses anyway -- it is here so the number is total.
///
/// For a row that does use one, two things about that particular tool:
/// **how blunt it is** and **how well it was made**. A blunt chisel makes
/// worse work, which is the one place the edge reaches the bench, and it
/// is the half a player can do something about tonight (`tools::hone`).
pub fn tool_goodness(inventory: &Inventory, recipe: &Recipe) -> f32 {
    if used_tool(recipe).is_none() {
        return 1.0;
    }
    let Some(stack) = tool_slot(inventory, recipe).and_then(|slot| inventory.slots()[slot]) else {
        return 0.0;
    };
    // Three quarters condition, a quarter how it was made: a fine chisel
    // worn to nothing is still worn to nothing, and a poor sharp one still
    // cuts. **Times the edge**: this is the doc's "how blunt it is", which
    // for years read only the wear -- a blunt bronze chisel made work as
    // good as a sharp one, and the whetstone had nothing to say at a bench.
    let edge = crate::tools::edge_factor(stack.block);
    ((0.75 * stack.condition() + 0.25 * stack.quality().fraction()) * edge).clamp(0.0, 1.0)
}

/// Which stack the tool would come out of: the lowest rung of the ladder the
/// pack holds, and among equals the most worn.
///
/// **The cheap one wears out first**, which is the choice a player would make
/// for themselves: a flint chisel is a flake and a stick, and a bronze one is
/// an ingot. A rule that reached for the best tool in the pack would quietly
/// grind the expensive one away while the cheap one sat beside it.
fn tool_slot(inventory: &Inventory, recipe: &Recipe) -> Option<usize> {
    let named = used_tool(recipe)?;
    let ladder: Vec<BlockId> =
        std::iter::once(crate::types::block_kind(named)).chain(other_tools(named)).collect();
    inventory
        .slots()
        .iter()
        .enumerate()
        .filter_map(|(slot, stack)| stack.map(|stack| (slot, stack)))
        .filter_map(|(slot, stack)| {
            let rung = ladder.iter().position(|&rung| rung == crate::types::block_kind(stack.block))?;
            Some((slot, rung, stack.damage))
        })
        .min_by_key(|&(slot, rung, damage)| (rung, std::cmp::Reverse(damage), slot))
        .map(|(slot, _, _)| slot)
}

/// What the worked stack comes back as.
fn reworked(recipe: &Recipe, old: crate::inventory::Stack) -> crate::inventory::Stack {
    if is_hone(recipe) {
        crate::tools::hone(old)
    } else {
        crate::inventory::Stack::worn(
            old.block | (recipe.output.0 & crate::types::VARIANT_MASK),
            1,
            old.damage,
        )
    }
}

/// How many times the ingredients would stretch to.
///
/// Ingredients only -- room is not counted, because room comes back as
/// the inputs are spent and predicting that for a run of crafts means
/// simulating the whole run. The server decides what actually happens;
/// this is the number the menu shows so the player can see that a click
/// is worth making.
pub fn possible_crafts(inventory: &Inventory, recipe: &Recipe) -> u32 {
    // A retired row makes nothing, whatever is in the pack.
    if is_retired(recipe) {
        return 0;
    }
    // A hone with nothing blunt to hone is not a craft, however many sharp
    // axes and whetstones there are.
    if is_rework(recipe) && worked_slot(inventory, recipe).is_none() {
        return 0;
    }
    // A row with no tool in the pack at all makes nothing, however much
    // timber there is.
    let tool = used_tool(recipe);
    if tool.is_some() && tool_slot(inventory, recipe).is_none() {
        return 0;
    }
    recipe
        .inputs
        .iter()
        // **The tool is not a limit on how many.** One chisel makes four
        // chairs in one click and comes back four points blunter; counting it
        // as an ingredient would have offered "×1" to a player with a full
        // pack of boards, which reads as a shortage that is not there.
        .filter(|&&(block, _)| tool != Some(block))
        .map(|&(block, amount)| count_for(inventory, recipe, block) / amount.max(1))
        .min()
        .unwrap_or(0)
}

/// What the recipe is still short of, if anything: the block, and how
/// many more of it are needed.
///
/// "You are short an ingredient" and "you have no room" are different
/// problems and the player can only fix one of them, so the menu has to
/// be able to say which -- and, for the first, *what*.
pub fn missing_ingredient(inventory: &Inventory, recipe: &Recipe) -> Option<(BlockId, u32)> {
    recipe.inputs.iter().find_map(|&(block, amount)| {
        let have = count_for(inventory, recipe, block);
        // `then`, not `then_some`: the argument to `then_some` is
        // evaluated whatever the condition says, and `amount - have`
        // underflows for every ingredient the player has enough of.
        (have < amount).then(|| (block, amount - have))
    })
}

/// One thing standing between a pack and a recipe.
///
/// **Every one of them, and not the first.** `feasibility` answers "may
/// this run", which is one word, and `missing_ingredient` answers "name
/// one thing", which is what a tooltip a player reads in half a second
/// has room for. Neither answers the question a player stuck on the
/// ladder is actually asking -- *what would it take* -- and the honest
/// answer to that is a list: two ores, a kiln, and a chisel you have not
/// made. A screen that named the ore, sent the player for ore and then
/// named the kiln is a screen that lied twice by omission.
///
/// The tool is its own answer rather than another ingredient because it
/// is not spent and because *any rung of its ladder will do* -- a flint
/// chisel and a bronze one are the same answer to "what is missing", and
/// counting the named one would tell a player with a bronze chisel to go
/// and knap a flint one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shortfall {
    /// The pack holds `have` of this and the row wants `need`.
    Ingredient { block: BlockId, have: u32, need: u32 },
    /// The row is worked with a tool of this kind or a better one
    /// (`used_tool`, `other_tools`), and the pack holds none at all.
    Tool(BlockId),
    /// The row works a thing over, and the pack holds nothing for it to
    /// work: a hone with every tool of that kind already sharp. See
    /// `worked_slot`.
    NothingToWork(BlockId),
    /// It is done at this station, and the player is not at one.
    Station(Station),
    /// Everything is here and the result has nowhere to go.
    NoRoom,
}

/// Everything standing between this pack, standing in this heat, and this
/// recipe. Empty exactly when [`feasibility`] says `Ready` -- there is a
/// test that says so, because the two drifting apart is a menu that
/// offers a craft it will then refuse, or refuses one with nothing to
/// name.
///
/// In the order a player can act on: what to go and get, what to make,
/// where to stand, and last the pack they can empty on the spot.
pub fn shortfall(inventory: &Inventory, recipe: &Recipe, heat: Heat) -> Vec<Shortfall> {
    let mut short = Vec::new();
    let tool = used_tool(recipe);
    for &(block, amount) in recipe.inputs {
        let have = count_for(inventory, recipe, block);
        if tool == Some(block) {
            // Present at any rung is present: `count_for` already counts
            // the better ones for a tool row.
            if tool_slot(inventory, recipe).is_none() {
                short.push(Shortfall::Tool(block));
            }
            continue;
        }
        if have < amount {
            short.push(Shortfall::Ingredient { block, have, need: amount });
        }
    }
    // ...and a rework with everything in hand can still have nothing to
    // work on, which no count of ingredients shows: the whetstone and the
    // tool are both there and every tool of that kind is sharp.
    if let Some(kind) = worked_kind(recipe) {
        if has_ingredients(inventory, recipe) && worked_slot(inventory, recipe).is_none() {
            short.push(Shortfall::NothingToWork(kind));
        }
    }
    if !heat.allows(recipe.station) {
        short.push(Shortfall::Station(recipe.station));
    }
    // Asked last and only when nothing else is wrong: "no room" against a
    // pack that is also short of two ores is a true sentence about a
    // situation the player is not in yet, and it would be the loudest
    // line on the screen.
    if short.is_empty() && feasibility(inventory, recipe, heat) == Feasibility::NoRoom {
        short.push(Shortfall::NoRoom);
    }
    short
}

/// Every row this thing goes into, with its index in `RECIPES`.
///
/// **The book read backwards.** A recipe answers "what does this take";
/// this answers "what is this *for*", which is the question a player
/// holding their first flint actually has, and the one a crafting menu
/// ordered by output can never answer. Flint asks it best: three rows
/// take one, and none of them is called flint.
///
/// By kind, so a lit kiln in the hand finds the rows a cold one is in,
/// and a worn chisel finds the rows a new one is in.
pub fn uses(block: BlockId) -> impl Iterator<Item = (usize, &'static Recipe)> {
    let kind = crate::types::block_kind(block);
    RECIPES
        .iter()
        .enumerate()
        .filter(move |(_, recipe)| !is_retired(recipe))
        .filter(move |(_, recipe)| recipe.inputs.iter().any(|&(b, _)| crate::types::block_kind(b) == kind))
}

/// Boards of each wood in the pack, in `wood::WOODS` order.
fn planks_by_wood(inventory: &Inventory) -> Vec<u32> {
    crate::wood::WOODS.iter().map(|wood| inventory.count(wood.planks) + inventory.count(wood.pegged)).collect()
}

/// **A piece of furniture is of the wood its boards were**: the wood the craft
/// took the most boards of (`take_for` takes the named oak first, then the
/// others in table order). Oak when no boards went in at all, as a nailed
/// chest's do, and anything that is not furniture as it was.
fn in_wood_of(output: BlockId, before: &[u32], after: &Inventory) -> BlockId {
    if !crate::types::is_wooden_furniture(output) {
        return output;
    }
    let taken = planks_by_wood(after);
    let wood = before
        .iter()
        .zip(&taken)
        .map(|(was, is)| was.saturating_sub(*is))
        .enumerate()
        .max_by_key(|&(index, used)| (used, std::cmp::Reverse(index)))
        .filter(|&(_, used)| used > 0)
        .map_or(0, |(index, _)| index);
    crate::types::in_wood(output, wood)
}

/// The stones of each rock in the pack that `recipe` builds of, in
/// `ground::ROCKS` order: pebbles where it takes pebbles -- a cairn, the
/// pebble fire -- and cobble everywhere else.
fn stones_by_rock(inventory: &Inventory, recipe: &Recipe) -> Vec<u32> {
    let pebbles = recipe.inputs.iter().any(|&(block, _)| crate::types::block_kind(block) == crate::types::BLOCK_PEBBLE);
    crate::ground::ROCKS.iter().map(|rock| inventory.count(if pebbles { rock.pebble } else { rock.cobble })).collect()
}

/// **A heap of stones is of the rock its stones were** (`campfire::in_rock`):
/// a ring of the rock the craft took the most cobble -- or pebbles -- of, and
/// a cairn of the rock of its pebbles (`campfire::carries_rock`), the common
/// stone first on a tie -- `in_wood_of`'s rule for boards, for the same
/// reason. A granite ring is speckled and a chalk one white, and a player
/// who built one by a chalk cliff sees it is.
fn in_rock_of(output: BlockId, recipe: &Recipe, before: &[u32], after: &Inventory) -> BlockId {
    if !crate::campfire::carries_rock(output) {
        return output;
    }
    let taken = stones_by_rock(after, recipe);
    let rock = before
        .iter()
        .zip(&taken)
        .map(|(was, is)| was.saturating_sub(*is))
        .enumerate()
        .max_by_key(|&(index, used)| (used, std::cmp::Reverse(index)))
        .filter(|&(_, used)| used > 0)
        .map_or(0, |(index, _)| index);
    crate::campfire::in_rock(output, rock)
}

/// **A row run up to the moment of making, and the piece taken back off the
/// bench**: what the sawhorse spends when a run begins (`minigame::Job::recipe`).
///
/// The inputs go exactly as the menu row would take them -- any wood's boards,
/// the chisel's wear, the room checked -- because it *is* the menu row, run by
/// `craft_made`. What comes back is the piece it made (in the wood of its
/// boards, `in_wood_of`), lifted out again for the run to hand back or not,
/// and the boards of that wood, which is what a true cut returns and a
/// spoiled one gives half of. `None` changes nothing.
///
/// Rejected: *spending `Job::inputs` with `take_exact`*, the anvil's way. It
/// takes oak and only oak, so a pine joiner would have been told they were
/// short of boards with a pack full of them -- and the bench row beside the
/// sawhorse would have taken the same pine without a word.
pub fn begin_piece(
    inventory: &mut Inventory,
    recipe: &Recipe,
    heat: Heat,
) -> Option<(crate::types::BlockId, u32, crate::types::BlockId)> {
    let kind = crate::types::block_kind(recipe.output.0);
    let before = inventory.clone();
    let boards_before = planks_by_wood(inventory);
    if craft_made(inventory, recipe, heat, Attempt::Succeeds, crate::quality::Quality::PLAIN) != Crafted::Made {
        *inventory = before;
        return None;
    }
    // **Lifted out of the very squares it went into**, as many as each one
    // grew by. It was taken back by its block (`take_exact`), and a chair of
    // the finest work already carried is the same block as the plain one
    // just made: the fine one was the one taken for the run, and the plain
    // one left in the pack in its place.
    let mut made = None;
    let mut count = 0;
    for slot in 0..inventory.slots().len() {
        let Some(now) = inventory.slots()[slot] else {
            continue;
        };
        if crate::types::block_kind(now.block) != kind || made.is_some_and(|made| made != now.block) {
            continue;
        }
        let had = before.slots()[slot].filter(|was| was.stacks_with(&now)).map_or(0, |was| was.count);
        if now.count > had {
            let grew = now.count - had;
            if inventory.take_from(slot, grew) != grew {
                *inventory = before;
                return None;
            }
            made = Some(now.block);
            count += grew;
        }
    }
    let Some(made) = made else {
        *inventory = before;
        return None;
    };
    let boards = planks_by_wood(inventory);
    let wood = boards_before
        .iter()
        .zip(&boards)
        .map(|(was, is)| was.saturating_sub(*is))
        .enumerate()
        .max_by_key(|&(index, used)| (used, std::cmp::Reverse(index)))
        .filter(|&(_, used)| used > 0)
        .map_or(0, |(index, _)| index);
    Some((made, count, crate::wood::WOODS[wood].planks))
}

/// Runs a recipe against an inventory, with the die already rolled.
///
/// `Refused` changes nothing. All-or-nothing is the whole contract: a
/// craft that half-happened is items destroyed. `Failed` is *not* a
/// half: it is the whole of the inputs gone and nothing made, which is
/// what a shattered nodule is, and it is only ever the answer when the
/// attempt would otherwise have been `Made` -- a player without the
/// flakes is refused, not robbed.
///
/// `attempt` is the caller's roll against `recipe.failure`. See
/// `Attempt` for why the roll is not made here.
pub fn craft(inventory: &mut Inventory, recipe: &Recipe, heat: Heat, attempt: Attempt) -> Crafted {
    craft_made(inventory, recipe, heat, attempt, crate::quality::Quality::PLAIN)
}

/// The same, by somebody in a particular state.
///
/// **A second entry point rather than a fifth argument on the first**,
/// and the reason is the callers: `craft` is called from a hundred tests
/// and from the mod ABI, and every one of them is about *what a recipe
/// costs and makes* rather than about who made it. Threading
/// `Quality::PLAIN` through all of them would be a hundred edits that say
/// nothing, and an unjudged piece behaves exactly as it always did (see
/// `quality::PLAIN_FRACTION`), so the two functions are the same function
/// for everything that does not care.
///
/// `quality` is stamped on the **output** and on nothing else. A rework
/// -- honing, mending -- keeps the quality the piece already had, because
/// sharpening an axe does not re-forge it; that falls out of `reworked`
/// carrying the old stack's whole word.
pub fn craft_made(
    inventory: &mut Inventory,
    recipe: &Recipe,
    heat: Heat,
    attempt: Attempt,
    quality: crate::quality::Quality,
) -> Crafted {
    // **No hearth rows.** Everything that needs a fire is run *by the fire*
    // now -- you load a hearth and it works while you do something else
    // (see `crate::hearth`) -- and a hand-crafting path that still
    // accepted those recipes would be a second, instant, fuel-free way
    // to smelt for anyone standing close enough to a flame.
    //
    // A workshop row is not a hearth row (`Station::is_hearth`): it is made
    // from the pack like this one, and `feasibility` below asks whether the
    // bench is within reach.
    if recipe.station.is_hearth() {
        return Crafted::Refused;
    }
    // Checked in full even when the roll says the attempt fails,
    // including the room for an output that will not be made: a player
    // who could not have made the thing is not charged for failing to.
    // Checking less on a failure would also mean the two outcomes ran
    // different code up to the take, which is how one of them gets a bug
    // the other does not.
    if !feasibility(inventory, recipe, heat).is_ready() {
        return Crafted::Refused;
    }
    // **Made on a copy, and kept only if every piece of it landed.**
    // `feasibility` is the menu's question and cannot know the answer to
    // this one: it asks about room for a *plain* stack of the recipe's
    // block, and what is put is the judged one (`quality`), in the wood of
    // the boards spent (`in_wood_of`). A judged stack merges only onto its
    // own word (`Stack::stacks_with`), so a pack whose last room was a
    // part-stack of plain salt meat was told it was ready, spent the meat
    // and the salt, and the fine batch had nowhere to go -- `add_worn`
    // answered what did not fit and nobody was listening. The check here
    // is the craft itself, with the very stacks it puts: anything left
    // over and the copy is thrown away, the pack untouched.
    //
    // Rejected: *a stricter `feasibility`* that counted only empty squares
    // for anything judged. It would refuse the pack above whatever the
    // roll, including the plain batch that would have fitted, and it would
    // still be a second account of where things land, which is how this
    // went wrong. Rejected too: *dropping the rest at the player's feet* --
    // this crate has no ground to drop on, and a batch thrown on the floor
    // of a cave is a batch lost in the dark. And *landing it unmarked*, as
    // a full hearth tray does (`hearth::complete_made`): the hearth has to,
    // or a batch would restart for ever, but a player at the bench is
    // there to be told, and a grade quietly taken off is their work erased.
    let mut trial = inventory.clone();
    match make(&mut trial, recipe, attempt, quality) {
        Some(crafted) => {
            *inventory = trial;
            crafted
        }
        None => Crafted::Refused,
    }
}

/// The body of [`craft_made`], on an inventory that is a copy: `None` when
/// anything made or handed back did not fit, and the copy is then the
/// caller's to throw away.
fn make(
    inventory: &mut Inventory,
    recipe: &Recipe,
    attempt: Attempt,
    quality: crate::quality::Quality,
) -> Option<Crafted> {
    // The one stack a rework works, read before anything is taken: it has to
    // be *that* tool that comes back honed, not whichever axe `take_exact`
    // reaches first.
    let worked = worked_slot(inventory, recipe)
        .and_then(|slot| inventory.slots()[slot].map(|stack| (slot, stack)));
    // How many boards of each wood the pack held, so the furniture made can be
    // of the wood that went into it (`in_wood_of`).
    let planks_before = planks_by_wood(inventory);
    let stones_before = stones_by_rock(inventory, recipe);
    // The chisel or the hammer this row is *held with*: found before anything
    // moves, because its slot is what it is handed back through. See
    // `used_tool`.
    let tool = used_tool(recipe);
    let tool_at = tool.and_then(|_| tool_slot(inventory, recipe));
    for &(block, amount) in recipe.inputs {
        if tool == Some(block) {
            continue;
        }
        let mut amount = amount;
        if let Some((slot, stack)) = worked {
            if crate::types::block_kind(block) == crate::types::block_kind(stack.block) {
                inventory.take_from(slot, 1);
                amount -= 1;
            }
        }
        if amount > 0 && !take_for(inventory, recipe, block, amount) {
            // Cannot happen after the check in `craft_made`, and if it
            // ever does, the copy is dropped and nothing was spent.
            return None;
        }
    }
    // **A recipe that cannot fail does not, whatever was rolled.** The
    // chance belongs to the row, and a caller that rolled a die against
    // a row with no chance on it has made a mistake the player should
    // not pay a haft for.
    let failed = attempt == Attempt::Fails && recipe.failure > 0.0;
    // Everything `add_worn` could not place. Anything at all, and the
    // craft did not happen (see `craft_made`).
    let mut spilled = 0;
    if !failed {
        match worked {
            Some((_, old)) => {
                let back = reworked(recipe, old);
                spilled += inventory.add_worn(back.block, back.count, back.damage);
            }
            None => {
                let made = in_rock_of(in_wood_of(recipe.output.0, &planks_before, inventory), recipe, &stones_before, inventory);
                // `add_worn` and not `add`, because the quality rides in
                // the same word the wear does (`quality`): a fresh piece
                // has no wear, so the word *is* the quality.
                //
                // ...and only for the things a judgement changes
                // (`quality::takes_quality`), which is what keeps a batch
                // of bricks one stack instead of sixty-four.
                let word = if crate::quality::takes_quality(made) {
                    crate::inventory::Stack::new(made, 0).with_quality(quality).damage
                } else {
                    0
                };
                spilled += inventory.add_worn(made, recipe.output.1, word);
            }
        }
    }
    // ...and the equipment comes back out of the fire with it -- made or
    // not, because a pot survives a spoiled pour. After the output,
    // because the output is what the room was checked for first -- and
    // `returns` is always something that was in the pack a moment ago,
    // so the slot it came out of is still there.
    for &(block, amount) in recipe.returns {
        if tool.is_some_and(|tool| crate::types::block_kind(tool) == crate::types::block_kind(block)) {
            continue;
        }
        spilled += inventory.add(block, amount);
    }
    if spilled > 0 {
        return None;
    }
    // **The tool is worn once whichever way the attempt went**, because it was
    // swung either way: a chisel that only blunted on the cuts that came out
    // right would be a chisel sharpened by mistakes.
    if let Some(slot) = tool_at {
        inventory.wear_tool(slot);
    }
    Some(if failed { Crafted::Failed } else { Crafted::Made })
}

#[cfg(test)]
#[path = "crafting_tests.rs"]
mod tests;
