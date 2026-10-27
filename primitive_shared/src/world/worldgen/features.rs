//! Finds: things in the world worth walking to that nobody built.
//!
//! ## What they are for
//!
//! **Each one is a reason to go somewhere, and each one is a decision
//! when you get there.** The ruins are what people left; these are what
//! the land offers a person with nothing, and every one of them is
//! something the stone age actually went looking for:
//!
//! * **A rock shelter** -- an overhang of limestone or sandstone with a
//!   back wall, cheeks and a roof, and the ash of old fires under it. A
//!   fire under a roof does not go out in the rain and a body under one
//!   keeps its warmth (`climate::shelter_at` reads the roof), so it is a
//!   camp that costs no building -- a day's walk from the resources, or a
//!   night in the open near them.
//! * **A fallen giant** -- a trunk two thick and a dozen long lying in a
//!   wood, its root plate torn up at one end and a limb under its flank to
//!   climb on by. Lying wood is gathered by hand (`types::break_seconds`),
//!   so it is forty logs before anybody has an axe, with tinder fungus on
//!   its flanks: the first night's fire and the first shelter's timber in
//!   one place, if you find it. **One in three is hollow** -- three across
//!   and three high, rotted out along its heart from the torn-off tip to
//!   the root: a tunnel a player walks into out of the rain, with the
//!   sticks and a mushroom the wood kept dry at its closed end. See
//!   `plan_giant`.
//! * **A berry thicket** -- a clump of a dozen or more bushes at the edge
//!   of a meadow wood. Berries grow back (`types::ripens_into`), so a
//!   thicket is a larder a player remembers and returns to rather than a
//!   meal they trip over.
//! * **A knapping floor** -- a scatter of flint nodules and struck flakes
//!   on bare rock where somebody sat and worked, twice as common over
//!   limestone, which is where flint forms (`flint_spacing`). A flake is a
//!   blade already knapped: a knife without the risk of shattering the
//!   nodule.
//! * **A ring of mushrooms** -- caps in a circle on turf or bare earth in a
//!   dark wood, one in four of them the toadstool. The only fungus in daylight:
//!   food without a cave, and a quarter of it poison, so a ring is the one
//!   place the flecks on the cap (`BLOCK_TOADSTOOL`) are the whole question.
//! * **A hollow log** -- a trunk four to nine long, rotted out along its
//!   heart and lying in a wood: a shell of one or two courses of its own
//!   bark and wood round a hole that opens at the tip and, two times in
//!   three, at the butt as well. Three sizes: a hole a cell square that a
//!   body cannot enter and an animal can; a room three across; a tunnel a
//!   person fits. Shorter than a giant and far commoner -- the trunks that
//!   broke into lengths, not the ones that fell whole -- and **not a giant's
//!   variant** (`HOLLOW_SHARE`), because it is a different size of thing with
//!   a different shape of ground. See `plan_log`.
//! * **A sunken log** -- the same trunk lying in a pool of a swamp or the
//!   shallow edge of a pond, half sunk, with the pool's own water through its
//!   hollow. The water is the work: the hollow holds water at every cell the
//!   pool filled and air at every cell it did not, so the log is one body
//!   with the pool and not a box in it. See `plan_log` and
//!   `a_sunken_log_holds_water_exactly_where_the_pool_round_it_does`.
//!
//! ## Where they stand, and why every chunk agrees
//!
//! One candidate per `FeatureKind::cell`-square region, at a hashed spot
//! kept `reach` clear of the cell's edges, **judged from the column
//! tiles** rather than from the chunk's column cache -- the arrangement
//! `ruins` argues for. A fallen giant is fourteen blocks long and the cache
//! only reaches `FEATURE_MARGIN` past its chunk, so a verdict read from the
//! cache would come out differently in the two chunks a trunk crosses and
//! the log would stop at the seam. The tiles are the store the caches are
//! copied from, so every chunk reads the same ground.
//!
//! What a find writes is then worked out from the site and the columns
//! alone (`WorldGen::plan_feature`), and each chunk keeps the cells that
//! fall inside it. `a_find_is_whole_across_a_chunk_seam` holds that.
//!
//! ## Rejected
//!
//! * **Rooting them like boulders, per column, reading the cache.** Fine
//!   for a thing three wide; a feature fourteen wide judged that way needs
//!   a margin of twenty-eight, which would triple every chunk's column
//!   cache in every biome for a handful of logs.
//! * **Hot springs, dens and salt licks**, from the list these came out of.
//!   Each needs a new server mechanic (water that is warm, animals that
//!   return to a place) as well as the generator, and a feature that is only
//!   its shape until the mechanic exists is scenery. **Beehives were on this
//!   line and are not any more**: the mechanic they waited for turned out to
//!   be smoke the game already had. A raid stings (`bees::stings`), and
//!   anything burning near the hive -- a torch in the hand, a fire under the
//!   tree, a smoky room (`bees::smokes_bees`) -- calms the bees, so the hive
//!   is a decision rather than a shape. They are not a feature here either:
//!   a hive is one cell on a trunk, and the tree pass's own chunk already
//!   holds both (`WorldGen::place_hives`).
//! * **Abandoned campsites.** A cold hearth and a few things lying about is
//!   what a settlement ruin already is at its smallest (`RuinKind::Footing`
//!   and the chest the ruins keep). A second thing of the same meaning at a
//!   different density is clutter, and the ruins were already too common
//!   once.

use super::{
    column_tile_with, hash2, put_block, ruin_offered, Biome, Column, Preset, WorldGen, MAX_CANOPY_RADIUS,
    SEA_LEVEL, TILE,
};
use crate::types::{
    block_kind, faced, has_full_top, oriented, support_at, Axis, BlockId, ChunkPos, Facing, BLOCK_AIR,
    BLOCK_ASH, BLOCK_BERRY_BUSH, BLOCK_BIRCH_LOG, BLOCK_BRACKET_FUNGUS, BLOCK_BUSH_LEAVES,
    BLOCK_COBBLESTONE, BLOCK_DIRT, BLOCK_FLINT, BLOCK_FLINT_FLAKE, BLOCK_GRANITE, BLOCK_GRASS,
    BLOCK_GRAVEL, BLOCK_LIMESTONE, BLOCK_LOG, BLOCK_MUSHROOM, BLOCK_PEBBLE, BLOCK_SANDSTONE,
    BLOCK_STICK, BLOCK_STONE, BLOCK_TOADSTOOL, BLOCK_WATER, CHUNK_SIZE_X, CHUNK_SIZE_Z,
};

/// The seven kinds of find. See the module note for what each is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FeatureKind {
    RockShelter,
    FallenGiant,
    BerryThicket,
    KnappingFloor,
    MushroomRing,
    HollowLog,
    SunkenLog,
}

impl FeatureKind {
    pub const ALL: [FeatureKind; 7] = [
        FeatureKind::RockShelter,
        FeatureKind::FallenGiant,
        FeatureKind::BerryThicket,
        FeatureKind::KnappingFloor,
        FeatureKind::MushroomRing,
        FeatureKind::HollowLog,
        FeatureKind::SunkenLog,
    ];

    /// A word for a tool's log line.
    pub fn name(self) -> &'static str {
        match self {
            FeatureKind::RockShelter => "rock shelter",
            FeatureKind::FallenGiant => "fallen giant",
            FeatureKind::BerryThicket => "berry thicket",
            FeatureKind::KnappingFloor => "knapping floor",
            FeatureKind::MushroomRing => "mushroom ring",
            FeatureKind::HollowLog => "hollow log",
            FeatureKind::SunkenLog => "sunken log",
        }
    }

    /// Side of the region cell one candidate is drawn from, in blocks.
    ///
    /// **Measured, not chosen** -- `each_find_is_a_long_walk_from_the_next`
    /// prints the walk per find on three seeds, and these are set so that
    /// none of them is on the skyline of every walk the way the ruins were
    /// at a cell of 128. The ground refuses most candidates (a shelter
    /// wants limestone or sandstone, a giant wants a level wood), so a
    /// cell this size is not the distance a player walks: see the test for
    /// that number.
    fn cell(self) -> i32 {
        match self {
            FeatureKind::RockShelter => 160,
            FeatureKind::FallenGiant => 128,
            FeatureKind::BerryThicket => 224,
            FeatureKind::KnappingFloor => 128,
            FeatureKind::MushroomRing => 144,
            FeatureKind::HollowLog => HOLLOW_LOG_CELL,
            FeatureKind::SunkenLog => SUNKEN_LOG_CELL,
        }
    }

    /// Side of the region cell on a planet, whose lap only a power of two
    /// divides (`planet::LAP_UNIT`): a hundred and twenty-eight for every
    /// kind, with one candidate in `planet_share` offered, so a kind is as
    /// thick on a planet's ground as on the plane's.
    fn planet_cell(self) -> i32 {
        match self {
            // The sunken log's lattice is dense (`SUNKEN_LOG_CELL`) and a cell
            // of a hundred and twenty-eight would be a thirtieth of the
            // candidates it has on the plane; thirty-two is the nearest power
            // of two, and `planet_share` is a thousand for it.
            FeatureKind::SunkenLog => 32,
            _ => 128,
        }
    }

    /// The share of a planet's cells that offer a candidate at all, in
    /// thousandths: the plane's cell area over the planet's, so a smaller
    /// cell offering fewer candidates stands the same number of finds on a
    /// square kilometre. A thousand for the giant and the floor, whose cell
    /// is a hundred and twenty-eight already.
    fn planet_share(self) -> u32 {
        let (plane, planet) = (self.cell() as u64, self.planet_cell() as u64);
        (planet * planet * 1_000 / (plane * plane)).min(1_000) as u32
    }

    /// The furthest any block of this find lands from its centre, on
    /// either axis. What keeps a find inside its own cell, and what a chunk
    /// asks before paying for a verdict.
    pub fn reach(self) -> i32 {
        match self {
            // Back wall three behind the middle, roof one in front, cheeks
            // three either side.
            FeatureKind::RockShelter => 3,
            // Half of thirteen, the root plate one past the butt, three
            // sticks past the tip.
            FeatureKind::FallenGiant => 10,
            FeatureKind::BerryThicket => 3,
            FeatureKind::KnappingFloor => 2,
            // A ring of radius four reaches four and a half.
            FeatureKind::MushroomRing => 5,
            // Nine long at most: four behind the middle, four in front, and
            // the cell in front of each mouth that is kept clear. Five
            // across at most, which is two either side.
            FeatureKind::HollowLog | FeatureKind::SunkenLog => 5,
        }
    }

    fn salt(self) -> u32 {
        match self {
            FeatureKind::RockShelter => 0x5E17_E400,
            FeatureKind::FallenGiant => 0x0DDF_A11E,
            FeatureKind::BerryThicket => 0xBE44_71C7,
            FeatureKind::KnappingFloor => 0xF117_F100,
            FeatureKind::MushroomRing => 0xFA1E_0419,
            FeatureKind::HollowLog => 0x4011_0C00,
            FeatureKind::SunkenLog => 0x5A4C_E109,
        }
    }
}

/// A find that stands: what, where, on what ground, and the roll its
/// shape is drawn from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Feature {
    pub kind: FeatureKind,
    /// The middle of it, in world columns.
    pub x: i32,
    pub z: i32,
    /// The height of the ground it is built on: the top solid cell of the
    /// middle column, so it stands at `ground + 1`.
    pub ground: i32,
    pub biome: Biome,
    roll: u32,
    /// The rock a shelter is made of, or the wood a giant is.
    material: BlockId,
    /// Whether a giant is hollow. See `plan_giant`.
    hollow: bool,
    /// How far this site's x is from its own x taken round the planet's
    /// lap: a whole number of laps, and nought on a plane. See `hash_at`.
    shift: i32,
}

impl Feature {
    /// One of the four ways a find can be turned, off its roll: the step a
    /// shelter opens toward, or the way a giant's butt points.
    fn step(&self) -> (i32, i32) {
        [(1, 0), (0, 1), (-1, 0), (0, -1)][((self.roll >> 8) & 3) as usize]
    }

    /// A find's own axes to a world column: `u` along its step, `v` across.
    fn world(&self, u: i32, v: i32) -> (i32, i32) {
        let (fx, fz) = self.step();
        let (px, pz) = (-fz, fx);
        (self.x + fx * u + px * v, self.z + fz * u + pz * v)
    }

    /// A number for one column of this find, from the world position, so
    /// every chunk that holds the column rolls the same.
    ///
    /// **On a planet, from the position its site has on the lap**
    /// (`shift`): a find a lap away is this find, and the chunks on either
    /// side of the date line have to roll its columns alike.
    fn hash_at(&self, gx: i32, gz: i32, salt: u32) -> u32 {
        hash2(gx + self.shift, gz, self.roll ^ salt)
    }

    /// How long a fallen giant is: nine to thirteen.
    fn length(&self) -> i32 {
        9 + ((self.roll >> 12) % 5) as i32
    }

    /// How many logs across and high a giant's trunk is: two, or three for
    /// a hollow one -- a hollow needs a wall round it.
    fn width(&self) -> i32 {
        if self.hollow {
            3
        } else {
            2
        }
    }

    /// Whether this giant's roll asks for it to be hollow: one in
    /// `HOLLOW_SHARE`. Whether it *is* is the judge's, from the ground.
    fn rolls_hollow(&self) -> bool {
        (self.roll >> 20).is_multiple_of(HOLLOW_SHARE)
    }

    /// How long a hollow log is: four to nine. Short of a giant on purpose --
    /// these are the trunks that rotted through and broke into lengths.
    fn log_length(&self) -> i32 {
        4 + (self.hash_at(self.x, self.z, 0x10C1) % 6) as i32
    }

    /// Which of the three cross-sections this log has. See `plan_log`.
    fn log_profile(&self) -> LogProfile {
        match self.hash_at(self.x, self.z, 0x10C2) % 10 {
            0..=4 => LogProfile { half: 1, rows: 3, hole_half: 0, hole_lo: 1, hole_hi: 1 },
            5..=7 => LogProfile { half: 2, rows: 5, hole_half: 1, hole_lo: 1, hole_hi: 3 },
            _ => LogProfile { half: 2, rows: 5, hole_half: 0, hole_lo: 1, hole_hi: 2 },
        }
    }

    /// Whether the butt end of a log is still wood across: one in three.
    fn log_closed(&self) -> bool {
        self.hash_at(self.x, self.z, 0x10C3).is_multiple_of(3)
    }

    /// A ring's radius: three or four.
    fn radius(&self) -> i32 {
        3 + ((self.roll >> 16) & 1) as i32
    }
}

/// One fallen giant in this many is hollow, where the ground allows it.
///
/// **Rare on purpose, and not rarer than that.** A giant is already a find a
/// long walk from the last (`each_find_is_a_long_walk_from_the_next`), so a
/// third of them is a hollow log every few giants a player meets -- often
/// enough that one is remembered as a place to sleep dry, seldom enough that
/// it is a find and not what fallen trees are. Rejected: *a find of its own*,
/// with its own cell and judge. It is a giant in every rule -- the wood it is
/// found in, the ground it needs, the tinder on its flanks -- and a second
/// kind would have been a second copy of all of it, judged separately, and
/// free to stand beside the first.
const HOLLOW_SHARE: u32 = 3;

/// A hollow log's cross-section: `half` cells of wood either side of the
/// middle and `rows` courses of it from the floor course up, and the hole a
/// player or an animal goes through: `hole_half` either side, courses
/// `hole_lo..=hole_hi` counting the floor course as 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct LogProfile {
    half: i32,
    rows: i32,
    hole_half: i32,
    hole_lo: i32,
    hole_hi: i32,
}

/// The side of the region a hollow log is drawn from. A log needs a level wood
/// floor nine long and a clear mouth, and most candidates in a wood are
/// refused by a trunk or a bump (`why_logs_are_refused` counts), so the cell is
/// small: a few stand in a wood a few hundred blocks across.
const HOLLOW_LOG_CELL: i32 = 64;

/// The side of the region a sunken log is drawn from -- **under half a hollow
/// log's**, because the ground it wants is a thousandth of the country: a pool
/// of a swamp or the shallow edge of a pond, flat enough to lie along. A
/// candidate is first asked only whether there is shallow water under it
/// (`WorldGen::holds_the_log_element`), which costs a height and a biome, so
/// the lattice is dense and the verdicts are not.
const SUNKEN_LOG_CELL: i32 = 24;

/// Where a cell's candidate is, and the roll its site is judged with.
///
/// On a planet the cell is the planet's (`FeatureKind::planet_cell`) and its
/// index is taken round the lap before it is hashed, so the cell one past the
/// date line is the first cell of the lap and not a cell of its own.
fn candidate(gen: &WorldGen, kind: FeatureKind, cx: i32, cz: i32) -> (i32, i32, u32) {
    let salt = gen.seed.wrapping_add(kind.salt());
    let pad = kind.reach() + 1;
    let cell = kind_cell(gen, kind);
    let span = (cell - 2 * pad) as u32;
    let hx = gen.wrap_cell(cx, cell);
    let x = cx * cell + pad + (hash2(hx, cz, salt) % span) as i32;
    let z = cz * cell + pad + (hash2(cz, hx, salt ^ 0x9E37) % span) as i32;
    // The shape's roll off the position rather than off the cell, so the
    // facing is not correlated with where in its cell a find landed.
    (x, z, hash2(gen.wrap_x(x), z, salt ^ 0xD1CE))
}

/// A kind's cell in this world: the plane's own, or the planet's.
fn kind_cell(gen: &WorldGen, kind: FeatureKind) -> i32 {
    match gen.lap() {
        Some(_) => kind.planet_cell(),
        None => kind.cell(),
    }
}

/// Whether a planet's cell offers its candidate at all (`planet_share`);
/// every cell does on a plane.
fn offered(gen: &WorldGen, kind: FeatureKind, cx: i32, cz: i32) -> bool {
    match gen.lap() {
        Some(_) => {
            let roll = hash2(gen.wrap_cell(cx, kind.planet_cell()), cz, gen.seed.wrapping_add(kind.salt()) ^ 0x0FFE_4ED0);
            roll % 1_000 < kind.planet_share()
        }
        None => true,
    }
}

/// One column, from the tile store -- the copy every chunk's cache is
/// assembled from. The same four lines `ruins` has, which is private there.
fn column(gen: &WorldGen, gx: i32, gz: i32) -> Column {
    let (tx, tz) = (gx.div_euclid(TILE), gz.div_euclid(TILE));
    let (lx, lz) = (gx.rem_euclid(TILE), gz.rem_euclid(TILE));
    column_tile_with(gen, tx, tz, |columns| columns[(lz * TILE + lx) as usize])
}

/// Land a find may stand on: above the tide, above its own water, and not
/// a river bed or a beach.
fn dry(here: &Column) -> bool {
    !matches!(here.biome, Biome::Ocean | Biome::Beach | Biome::River)
        && here.height > SEA_LEVEL + 1
        && here.height > here.water
}

/// Shallow standing water a log may lie in: a pool or the flooded edge of a
/// swamp, at most three deep over its bed. Not the sea, a beach, or a river,
/// whose water moves (`currents`) and whose bed a log would be laid across
/// at every level.
fn shallow(here: &Column) -> bool {
    !matches!(here.biome, Biome::Ocean | Biome::Beach | Biome::River)
        && here.water > here.height
        && here.water - here.height <= 3
}

impl WorldGen {
    /// Whether a column's ground is really there: a cave that reached the
    /// surface takes the top block, or the one under it, and a thing laid
    /// on the terrain height there hangs over the hole. `place_deadfall`'s
    /// rule, for its reason.
    fn ground_is_whole(&self, gx: i32, gz: i32, here: &Column) -> bool {
        !self.is_cave(gx, here.height, gz) && !self.is_cave(gx, here.height - 1, gz)
    }

    /// Whether no tree is rooted within `margin` of a box of columns, the
    /// corners given in either order.
    ///
    /// **Refused rather than cut round.** A shelter's roof through a crown
    /// is half a tree standing in rock, and a giant laid through a trunk is
    /// a log with a tree growing out of its middle. The tree pass runs
    /// first and cannot be asked to step aside without teaching it about
    /// every find, which is `ruin_claims`' arrangement repeated five times.
    ///
    /// **The margin is what the find can collide with, not the widest
    /// crown in the world.** The first version asked every root within an
    /// old tree's reach of the find's whole reach square, and in a wood
    /// that is always a tree: over three seeds not one fallen giant stood.
    /// A shelter's roof is at crown height, so its margin is a crown's; a
    /// giant lies below every crown but a fir's and asks only about the
    /// trunks on its own cells (`judge_giant`).
    fn clear_of_trees(&self, a: (i32, i32), b: (i32, i32), margin: i32) -> bool {
        for gz in a.1.min(b.1) - margin..=a.1.max(b.1) + margin {
            for gx in a.0.min(b.0) - margin..=a.0.max(b.0) + margin {
                if self.tree_at(gx, gz, column(self, gx, gz).biome) {
                    return false;
                }
            }
        }
        true
    }

    /// The verdict on one cell's candidate: the find that stands there, or
    /// nothing.
    pub(super) fn feature_site(&self, kind: FeatureKind, cx: i32, cz: i32) -> Option<Feature> {
        if self.preset == Preset::Test {
            return None;
        }
        if !offered(self, kind, cx, cz) {
            return None;
        }
        let (x, z, roll) = candidate(self, kind, cx, cz);
        // **The cheap question first**, for the one kind whose lattice is
        // dense: a height and a biome, not a tile of columns. See
        // `SUNKEN_LOG_CELL`.
        if !self.holds_the_log_element(kind, x, z) {
            return None;
        }
        let middle = column(self, x, z);
        // **A sunken log is the one find that wants water under its middle**,
        // a shallow pool of it; every other find wants dry land.
        let stands = if kind == FeatureKind::SunkenLog { shallow(&middle) } else { dry(&middle) };
        if !stands || middle.height + 8 >= self.top() {
            return None;
        }
        // **Not where a ruin is**, which clears its room and would sweep
        // half a find out of the way or build a wall through it; and not on
        // an old brick ruin's chunk, which clears to the sky. The ruin's own
        // tree guard is the right distance: anything that could lean a
        // crown over a wall could lay a log across one.
        if self.ruin_claims(x, z) {
            return None;
        }
        let reach = kind.reach();
        for chunk_z in (z - reach).div_euclid(CHUNK_SIZE_Z as i32)..=(z + reach).div_euclid(CHUNK_SIZE_Z as i32) {
            for chunk_x in (x - reach).div_euclid(CHUNK_SIZE_X as i32)..=(x + reach).div_euclid(CHUNK_SIZE_X as i32) {
                if ruin_offered(self, ChunkPos::new(chunk_x, chunk_z)) {
                    return None;
                }
            }
        }
        let site = Feature {
            kind,
            x,
            z,
            ground: middle.height,
            biome: middle.biome,
            roll,
            material: BLOCK_AIR,
            hollow: false,
            shift: self.wrap_x(x) - x,
        };
        match kind {
            FeatureKind::RockShelter => self.judge_shelter(site, &middle),
            FeatureKind::FallenGiant => self.judge_giant(site),
            FeatureKind::BerryThicket => self.judge_thicket(site),
            FeatureKind::KnappingFloor => self.judge_knapping(site, &middle),
            FeatureKind::MushroomRing => self.judge_ring(site),
            FeatureKind::HollowLog | FeatureKind::SunkenLog => self.judge_log(site),
        }
    }

    /// A shelter wants rock that makes shelters and level ground to stand
    /// the room on.
    ///
    /// **Limestone and sandstone and nothing else.** Those are the rocks
    /// real overhangs weather out of -- a soft bed eaten back under a hard
    /// one -- and granite does not do it. It is also the rule the boulders
    /// keep: a block of granite or cobble standing on a meadow has to be
    /// explained by a slope or a cliff
    /// (`a_boulder_lies_on_a_bank_or_under_a_cliff_and_never_in_a_meadow`),
    /// and a shelter on the flat is exactly what that test exists to refuse.
    fn judge_shelter(&self, mut site: Feature, middle: &Column) -> Option<Feature> {
        // **Open country only.** A shelter is rock written over whatever
        // stood in its cells, and in a wood what stands there is deadfall:
        // two shelters in the sweep `a_fallen_trunk_lies_on_the_ground_rather_than_over_a_hole`
        // counts took that test's fallen logs under a hundred. Out on the
        // grass nothing lies there to take, and a shelter is a thing seen
        // from across the country rather than found behind a tree.
        if !matches!(site.biome, Biome::Plains | Biome::Steppe | Biome::Hills | Biome::Tundra | Biome::Savanna | Biome::Desert) {
            return None;
        }
        if middle.height >= middle.granite_from {
            return None;
        }
        // Plain stone as well, as the ruins build in it: it is neither of
        // the two blocks the boulder rule is about, and a shelter kept to
        // the pale rocks alone was one per seven to twenty thousand blocks
        // of walking -- a rumour rather than a find.
        site.material = match (site.biome, middle.rock) {
            (Biome::Desert | Biome::Savanna, _) => BLOCK_SANDSTONE,
            (_, BLOCK_LIMESTONE) => BLOCK_LIMESTONE,
            (_, BLOCK_SANDSTONE) => BLOCK_SANDSTONE,
            (_, BLOCK_GRANITE) => return None,
            _ => BLOCK_STONE,
        };
        for u in -3..=1 {
            for v in -3..=3 {
                let (gx, gz) = site.world(u, v);
                let here = column(self, gx, gz);
                // The floor under the roof within a step of the middle, so
                // there is headroom over all of it; the walls and cheeks
                // may stand on ground two lower, because they are built up
                // from wherever it is.
                let floor = (-1..=1).contains(&u) && v.abs() <= 2;
                let fall = if floor { 1 } else { 2 };
                if !dry(&here) || (here.height - site.ground).abs() > fall || !self.ground_is_whole(gx, gz, &here) {
                    return None;
                }
            }
        }
        self.clear_of_trees(site.world(-3, -3), site.world(1, 3), MAX_CANOPY_RADIUS)
            .then_some(site)
    }

    /// A giant wants a level wood: every column under the trunk, the root
    /// plate and the limb at the ground's own height, on turf.
    ///
    /// **Ground a step either way of the middle, and the trunk follows it.**
    /// A trunk laid across a dip is a log in the air, which
    /// `a_fallen_trunk_lies_on_the_ground_rather_than_over_a_hole` refuses,
    /// and one through a hump is a log in the ground. So a column one below
    /// gets a cell of earth under the log -- a trunk that came down on soft
    /// ground pressed into it -- and a column one above takes the place of
    /// the lower log, with the upper one lying on the hump (`plan_giant`).
    /// No cell of trunk has air under it either way. Exactly level was
    /// tried first, and then level or a step down: over three seeds one
    /// giant stood, and a bump of one refused more candidates than every
    /// other rule together (`why_finds_are_refused` counted it).
    ///
    /// **Turf or bare earth under it**, the floor of a wood. Turf alone was
    /// required once, on the argument that a log at ground height is what
    /// `trees_stand_on_grass_and_nothing_else` reads as a trunk base -- and
    /// it is not: that test looks for an upright `BLOCK_LOG`, and a lying
    /// log's id carries its axis. Not in the taiga: a fir is clothed to the
    /// ground, and its lowest boughs are where the trunk would lie.
    fn judge_giant(&self, mut site: Feature) -> Option<Feature> {
        site.material = match site.biome {
            Biome::BirchForest => BLOCK_BIRCH_LOG,
            Biome::Forest | Biome::DeadForest | Biome::Swamp => BLOCK_LOG,
            _ => return None,
        };
        // **Hollow where the roll says and the ground lets it, and a plain
        // giant where it does not.** A hollow one is a column wider, and its
        // floor is the ground itself, so a hump under the hollow would fill
        // the tunnel with earth: those are refused as hollow and judged again
        // as the solid giant the same place would have had.
        if site.rolls_hollow() {
            let hollow = Feature { hollow: true, ..site };
            let (butt, tip) = giant_span(&hollow);
            let level_floor = (butt + 1..=tip).all(|u| {
                let (gx, gz) = hollow.world(u, 1);
                column(self, gx, gz).height <= hollow.ground
            });
            if level_floor && self.giant_stands(&hollow) {
                return Some(hollow);
            }
        }
        self.giant_stands(&site).then_some(site)
    }

    /// Does the ground under every cell a giant stands on take it? See
    /// `judge_giant`.
    fn giant_stands(&self, site: &Feature) -> bool {
        for (u, v) in giant_cells(site) {
            let (gx, gz) = site.world(u, v);
            let here = column(self, gx, gz);
            let floor = matches!(block_kind(here.surface.top), BLOCK_GRASS | BLOCK_DIRT);
            if !dry(&here)
                || (here.height - site.ground).abs() > 1
                || !floor
                || !self.ground_is_whole(gx, gz, &here)
            {
                return false;
            }
        }
        // **A trunk on a cell the giant lies on, and nothing further**:
        // every crown but a fir's is above a log two high. An old tree's
        // bole is two by two from its root, so a root one column west or
        // north of a cell stands on it too. A box round the footprint, even
        // two wide, holds a tree in every wood there is -- measured, no
        // giant stood on three seeds with one.
        let rooted = giant_cells(site).into_iter().any(|(u, v)| {
            let (gx, gz) = site.world(u, v);
            [(0, 0), (-1, 0), (0, -1), (-1, -1)]
                .into_iter()
                .any(|(dx, dz)| self.tree_at(gx + dx, gz + dz, column(self, gx + dx, gz + dz).biome))
        });
        !rooted
    }

    /// A thicket wants a meadow wood's edge: most of a small disc of turf.
    fn judge_thicket(&self, site: Feature) -> Option<Feature> {
        if !matches!(site.biome, Biome::Forest | Biome::BirchForest | Biome::Plains | Biome::Hills) {
            return None;
        }
        let good = disc(3, 10)
            .filter(|&(dx, dz)| self.thicket_column(&site, site.x + dx, site.z + dz).is_some())
            .count();
        (good * 3 >= disc(3, 10).count() * 2).then_some(site)
    }

    fn thicket_column(&self, site: &Feature, gx: i32, gz: i32) -> Option<Column> {
        let here = column(self, gx, gz);
        (dry(&here)
            && (here.height - site.ground).abs() <= 1
            && matches!(block_kind(here.surface.top), BLOCK_GRASS | BLOCK_DIRT)
            && self.ground_is_whole(gx, gz, &here))
        .then_some(here)
    }

    /// A knapping floor wants bare rock, twice as readily over limestone.
    fn judge_knapping(&self, site: Feature, middle: &Column) -> Option<Feature> {
        if matches!(site.biome, Biome::Swamp | Biome::Bog) {
            return None;
        }
        if !matches!(
            block_kind(middle.surface.top),
            BLOCK_STONE | BLOCK_COBBLESTONE | BLOCK_LIMESTONE | BLOCK_SANDSTONE | BLOCK_GRANITE | BLOCK_GRAVEL
        ) {
            return None;
        }
        // **Twice as common over limestone**, the ratio the scattered
        // nodules keep (`a_limestone_outcrop_has_two_to_three_times_the_flint_of_any_other_rock`),
        // so the rule a knapper learns from single stones holds for the
        // floors as well.
        if middle.rock != BLOCK_LIMESTONE && (site.roll >> 20) & 1 == 1 {
            return None;
        }
        let good = disc(2, 6)
            .filter(|&(dx, dz)| self.knapping_column(&site, site.x + dx, site.z + dz).is_some())
            .count();
        (good * 2 >= disc(2, 6).count()).then_some(site)
    }

    fn knapping_column(&self, site: &Feature, gx: i32, gz: i32) -> Option<Column> {
        let here = column(self, gx, gz);
        (dry(&here)
            && (here.height - site.ground).abs() <= 1
            && has_full_top(here.surface.top)
            && self.ground_is_whole(gx, gz, &here))
        .then_some(here)
    }

    /// A ring wants the floor of a dark wood, most of the way round.
    fn judge_ring(&self, site: Feature) -> Option<Feature> {
        if !matches!(site.biome, Biome::Forest | Biome::BirchForest | Biome::Taiga) {
            return None;
        }
        let cells: Vec<(i32, i32)> = ring(site.radius()).collect();
        let good = cells
            .iter()
            .filter(|&&(dx, dz)| self.ring_column(&site, site.x + dx, site.z + dz).is_some())
            .count();
        (good * 4 >= cells.len() * 3).then_some(site)
    }

    /// A column of a ring that can hold a cap: turf or bare earth at the
    /// ring's height, whole, and **not under a tree's own foot**. The
    /// rule dates from when a ring bared the turf it stood on and a trunk
    /// left rooted in bare earth was a tree the tree tests called planted
    /// wrong; the ring no longer bares anything, and the rule stays so that
    /// a ring still passes round a trunk the way a real one does -- and so
    /// that every ring of every world is where it was.
    fn ring_column(&self, site: &Feature, gx: i32, gz: i32) -> Option<Column> {
        let here = column(self, gx, gz);
        if !dry(&here)
            || (here.height - site.ground).abs() > 1
            || !matches!(block_kind(here.surface.top), BLOCK_GRASS | BLOCK_DIRT)
            || !self.ground_is_whole(gx, gz, &here)
        {
            return None;
        }
        // An old tree's bole is two by two from its root, so a root one
        // column west or north still stands on this one.
        let rooted = [(0, 0), (-1, 0), (0, -1), (-1, -1)]
            .into_iter()
            .any(|(dx, dz)| self.tree_at(gx + dx, gz + dz, column(self, gx + dx, gz + dz).biome));
        (!rooted).then_some(here)
    }

    /// Everything a find writes, in world coordinates, as `(x, y, z, block,
    /// overwrite)`. `overwrite` false writes only into air, as `put_block`
    /// does.
    ///
    /// **From the site and the columns and nothing else** -- never from
    /// what a chunk being generated already holds -- so the plan is the
    /// same whichever chunk asks, and each keeps the cells that fall inside
    /// it. The into-air writes are what lets a tuft or a bush that got
    /// there first keep its cell.
    pub(super) fn plan_feature(&self, site: &Feature, emit: &mut dyn FnMut(i32, i32, i32, BlockId, bool)) {
        match site.kind {
            FeatureKind::RockShelter => self.plan_shelter(site, emit),
            FeatureKind::FallenGiant => self.plan_giant(site, emit),
            FeatureKind::BerryThicket => self.plan_thicket(site, emit),
            FeatureKind::KnappingFloor => self.plan_knapping(site, emit),
            FeatureKind::MushroomRing => self.plan_ring(site, emit),
            FeatureKind::HollowLog | FeatureKind::SunkenLog => self.plan_log(site, emit),
        }
    }

    /// ```text
    ///   side view, opening to the right       from above
    ///     ###                                 #######   back wall, u -3..-2
    ///     #####                               #######
    ///     ######   roof at ground + 4         #.....#   cheeks at the sides
    ///     ##       headroom of three          #..a..#   a: the ash of old fires
    ///     ##  a                               ~~~~~~    roof overhangs one more
    /// ```
    ///
    /// Three cells of headroom over the middle of the floor and a roof one
    /// cell deeper than the floor it covers, so a fire laid at the ash is
    /// under rock with a cell of it to spare on the open side. The front of
    /// the roof is ragged, cut by a hash per column: a straight lintel of
    /// rock is a doorway somebody built.
    fn plan_shelter(&self, site: &Feature, emit: &mut dyn FnMut(i32, i32, i32, BlockId, bool)) {
        let (g, rock) = (site.ground, site.material);
        for u in -3..=1 {
            for v in -3..=3 {
                let (gx, gz) = site.world(u, v);
                let ground = column(self, gx, gz).height;
                if u <= -2 {
                    for y in ground + 1..=g + 3 {
                        emit(gx, y, gz, rock, true);
                    }
                } else if v.abs() == 3 && u <= 0 {
                    // The cheeks, a course or two high: what is left of the
                    // bed that the hollow was eaten out of.
                    let top = g + 1 + (site.hash_at(gx, gz, 0xC4EE) % 2) as i32;
                    for y in ground + 1..=top {
                        emit(gx, y, gz, rock, true);
                    }
                }
                let ragged = u == 1 && (v.abs() == 3 || site.hash_at(gx, gz, 0x2AFF).is_multiple_of(3));
                if !ragged {
                    emit(gx, g + 4, gz, rock, true);
                }
                if u <= -1 && v.abs() <= 2 {
                    emit(gx, g + 5, gz, rock, true);
                }
                if u <= -2 && v.abs() <= 1 {
                    emit(gx, g + 6, gz, rock, true);
                }
            }
        }
        // The ash of the fires people made here, and a flake one of them
        // struck and left. Into air, on a whole floor only.
        for (u, v, block) in [(0, 0, BLOCK_ASH), (-1, 1, BLOCK_FLINT_FLAKE)] {
            let (gx, gz) = site.world(u, v);
            let here = column(self, gx, gz);
            if has_full_top(here.surface.top) {
                emit(gx, here.height + 1, gz, block, false);
            }
        }
    }

    /// ```text
    ///   from above, butt to the left
    ///     d              the root plate: dirt round the torn trunk end
    ///     dLLLLLLLLLLLL  the trunk, two across and two high
    ///     dLLLLLLLLLLLL
    ///     d     ll       a limb under its flank: the step up
    ///                 s s s  sticks where the crown broke off
    /// ```
    ///
    /// **A hollow one** is three across and three high, and its middle column
    /// is open from the ground to under the top log for its whole length but
    /// the butt: a tunnel two high and one wide, the size of a person, closed
    /// at the root end and open at the tip.
    ///
    /// ```text
    ///   the tip end of a hollow giant
    ///     LLL
    ///     L.L      two cells of hollow, on the bare earth the log killed
    ///     L.L
    /// ```
    ///
    /// **What it is for is the roof.** A body under one keeps its warmth and
    /// a fire under one does not go out in the rain (`climate::shelter_at`
    /// reads the roof), so a hollow giant is a camp in a wood that costs no
    /// building -- the rock shelter's offer, in the woods where there is no
    /// rock. What lies at its closed end is what a dry hollow in a rotting
    /// log keeps: a couple of sticks the wind blew in and a mushroom on the
    /// rotted heartwood, which is kindling and a mouthful for the first
    /// night. Rejected: *a chest*. A chest in a log is somebody's cache, and
    /// this is not a place anybody has been.
    ///
    /// Two high because a player is: one high would be a hole to reach into,
    /// and "a log you could crawl into" in a game with no crawling is a log
    /// you look at.
    fn plan_giant(&self, site: &Feature, emit: &mut dyn FnMut(i32, i32, i32, BlockId, bool)) {
        let g = site.ground;
        let w = site.width();
        // The hollow: the middle column, two cells up, from past the butt to
        // the tip. Nothing for a solid giant.
        let (butt_u, _) = giant_span(site);
        let in_hollow = |u: i32, v: i32, dy: i32| site.hollow && v == 1 && dy <= 2 && u > butt_u;
        let (fx, _) = site.step();
        let (along, across) = if fx != 0 { (Axis::X, Axis::Z) } else { (Axis::Z, Axis::X) };
        let trunk = oriented(site.material, along);
        let limb_wood = oriented(site.material, across);
        let (butt, tip) = giant_span(site);
        // **Written over whatever stands there, and that is safe because of
        // what can.** The judge refused every trunk on the footprint, so
        // what a giant lands on is scrub, a smaller fallen log or a tuft --
        // and a giant that stopped wherever a bush stood was the first
        // draft's giant, a trunk with bites out of it.
        //
        // **Earth under the step-down columns** the judge allowed, first, so
        // no cell of trunk has air under it.
        for (u, v) in giant_cells(site) {
            let (gx, gz) = site.world(u, v);
            if column(self, gx, gz).height < g {
                emit(gx, g, gz, BLOCK_DIRT, true);
            }
        }
        // **The hump keeps its ground.** Where a column rises one above the
        // middle, its top block is where the lower log would go: the cell is
        // left to the ground, and the log above lies on it. Writing the log
        // there anyway put a cell of trunk in the hill with the turf gone
        // from over it.
        let humped = |gx: i32, gz: i32| column(self, gx, gz).height > g;
        for u in butt..=tip {
            for v in 0..w {
                let (gx, gz) = site.world(u, v);
                for dy in 1..=w {
                    if dy == 1 && humped(gx, gz) {
                        continue;
                    }
                    if in_hollow(u, v, dy) {
                        // Cleared, not merely left: a tuft or a stick the
                        // passes before laid there would stand in the
                        // tunnel.
                        emit(gx, g + dy, gz, BLOCK_AIR, true);
                        continue;
                    }
                    emit(gx, g + dy, gz, trunk, true);
                }
                // The floor of the hollow is the earth the log killed, which
                // is also what the mushroom at its end stands on.
                if in_hollow(u, v, 1) {
                    emit(gx, g, gz, BLOCK_DIRT, true);
                }
            }
        }
        // The root plate: the torn end of the trunk framed by the earth it
        // pulled up, four across and four high with its top corners off.
        for v in -1..=w {
            let (gx, gz) = site.world(butt - 1, v);
            for dy in 1..=w + 2 {
                let core = (0..w).contains(&v) && dy <= w;
                let corner = (v == -1 || v == w) && dy == w + 2;
                if corner || (dy == 1 && humped(gx, gz)) {
                    continue;
                }
                emit(gx, g + dy, gz, if core { trunk } else { BLOCK_DIRT }, true);
            }
        }
        // A limb lying under the flank, one high: the step onto a trunk two
        // high, which is a climb no player can jump. Over a hump the ground
        // itself is that step, and the limb is not written into it.
        let limb = (butt + tip) / 2;
        for v in w..=w + 1 {
            let (gx, gz) = site.world(limb, v);
            if !humped(gx, gz) {
                emit(gx, g + 1, gz, limb_wood, true);
            }
        }
        // ...and on a hollow giant, three high, a second step on the first:
        // a stair of two onto the top, which no jump makes in one.
        if site.hollow {
            let (gx, gz) = site.world(limb, w);
            emit(gx, g + 2, gz, limb_wood, true);
        }
        // Tinder on the flanks, rolled per cell of bark as the deadfall's
        // is, a shelf in five. Facing asked of `support_at`, so the shelf
        // hangs off the cell of trunk beside it and nothing else.
        for u in butt..=tip {
            for (inside, outside) in [(0, -1), (w - 1, w)] {
                let (lx, lz) = site.world(u, inside);
                let (sx, sz) = site.world(u, outside);
                let roll = site.hash_at(sx, sz, 0xF0AD);
                if !roll.is_multiple_of(5) {
                    continue;
                }
                let y = g + 1 + ((roll >> 8) % w as u32) as i32;
                // Not into ground, on either side of the bark: a shelf
                // planned inside a hump beside the trunk is a shelf that
                // never grew, and one on the lower log where a hump took its
                // place has no bark to hang from.
                if column(self, sx, sz).height >= y || (y == g + 1 && humped(lx, lz)) {
                    continue;
                }
                // Not on the flank over the limb at either height: low, the
                // limb is in that cell; high, the shelf stands exactly where
                // a player stepping off the limb puts their head, and
                // `a_fallen_giant_can_be_climbed_onto_by_its_limb` found one
                // there on seed 42.
                if (inside, outside) == (w - 1, w) && u == limb {
                    continue;
                }
                if let Some(bracket) = bracket_facing(lx - sx, lz - sz) {
                    emit(sx, y, sz, bracket, false);
                }
            }
        }
        // What the hollow kept at its closed end: two sticks, and a mushroom
        // between them, on the bare earth of its floor. Over the air the
        // hollow was cleared to, which is the one thing that can be there.
        if site.hollow {
            for (u, block) in [(butt + 1, BLOCK_STICK), (butt + 2, BLOCK_MUSHROOM), (butt + 3, BLOCK_STICK)] {
                let (gx, gz) = site.world(u, 1);
                emit(gx, g + 1, gz, block, true);
            }
        }
        // Sticks past the tip, where the crown broke up when it came down.
        for n in 1..=3 {
            let v = (site.hash_at(site.x, site.z, 0x571C + n as u32) % 3) as i32 - 1;
            let (gx, gz) = site.world(tip + n, v);
            let here = column(self, gx, gz);
            if dry(&here) && has_full_top(here.surface.top) && self.ground_is_whole(gx, gz, &here) {
                emit(gx, here.height + 1, gz, BLOCK_STICK, false);
            }
        }
    }

    fn plan_thicket(&self, site: &Feature, emit: &mut dyn FnMut(i32, i32, i32, BlockId, bool)) {
        for (dx, dz) in disc(3, 10) {
            let (gx, gz) = (site.x + dx, site.z + dz);
            let Some(here) = self.thicket_column(site, gx, gz) else {
                continue;
            };
            let roll = site.hash_at(gx, gz, 0xBE44);
            let near = dx * dx + dz * dz;
            // Two cells in ten a bush, and it was six: the thicket is a
            // third as generous as it was, on the same rule as
            // `worldgen::BERRY_THINNING` -- a thicket that still fed a
            // player for a week would be where every picker went instead.
            if (dx, dz) == (0, 0) || roll % 10 < 2 {
                emit(gx, here.height + 1, gz, BLOCK_BERRY_BUSH, false);
            } else if roll % 10 == 6 && near >= 4 {
                // A clump of scrub among them, which is what makes it a
                // thicket to push into rather than a row of bushes.
                emit(gx, here.height + 1, gz, BLOCK_BUSH_LEAVES, false);
                if (roll >> 8) & 1 == 1 {
                    emit(gx, here.height + 2, gz, BLOCK_BUSH_LEAVES, false);
                }
            }
        }
    }

    fn plan_knapping(&self, site: &Feature, emit: &mut dyn FnMut(i32, i32, i32, BlockId, bool)) {
        for (dx, dz) in disc(2, 6) {
            let (gx, gz) = (site.x + dx, site.z + dz);
            let Some(here) = self.knapping_column(site, gx, gz) else {
                continue;
            };
            let block = match site.hash_at(gx, gz, 0xF1A4) % 16 {
                _ if (dx, dz) == (0, 0) => BLOCK_FLINT,
                0..=3 => BLOCK_FLINT,
                4..=7 => BLOCK_FLINT_FLAKE,
                // The hammerstone they struck with.
                8 => BLOCK_PEBBLE,
                _ => continue,
            };
            emit(gx, here.height + 1, gz, block, false);
        }
    }

    fn plan_ring(&self, site: &Feature, emit: &mut dyn FnMut(i32, i32, i32, BlockId, bool)) {
        for (dx, dz) in ring(site.radius()) {
            let (gx, gz) = (site.x + dx, site.z + dz);
            let Some(here) = self.ring_column(site, gx, gz) else {
                continue;
            };
            // **The ring leaves the turf it stands on.** It used to bare it
            // -- a mushroom did not grow on living turf
            // (`types::can_grow_on`) -- and a fairy ring came out as a
            // circle of bald dirt, which is what a ring looks like on a
            // path, not on a lawn. Caps now stand in the grass, and bare
            // earth is just the other ground the ring may be on.
            let roll = site.hash_at(gx, gz, 0x4105);
            if roll % 10 < 7 {
                // One cap in four the toadstool, the share the caves keep,
                // so the ring asks the question a cave floor does.
                let cap = if (roll >> 8).is_multiple_of(4) { BLOCK_TOADSTOOL } else { BLOCK_MUSHROOM };
                emit(gx, here.height + 1, gz, cap, false);
            }
        }
    }

    /// Whether the column at `(x, z)` could be the middle of a find of `kind`,
    /// asked of the generator's height and biome alone, without a tile. True for
    /// every kind but the sunken log, which wants shallow water: a lake over the
    /// bed, or a swamp, whose pools are dug in the tile (`swamp_pool`) and so
    /// cannot be seen without it -- a swamp column is let through and the tile
    /// says whether it is a pool.
    fn holds_the_log_element(&self, kind: FeatureKind, x: i32, z: i32) -> bool {
        if kind != FeatureKind::SunkenLog {
            return true;
        }
        // Planet-space accessors, as every other read here: `height_at` and
        // `biome_at` take the caller's world.
        let height = self.height_on_planet(x, z);
        self.water_level_at(x, z) > height || self.biome_from(x, z, height) == Biome::Swamp
    }

    /// A log wants a floor it can lie on along the whole of its length, and
    /// a clear mouth; a sunken one wants that floor under shallow water.
    ///
    /// **Heights are read in a band under the highest ground the log
    /// touches.** The floor course is laid at that height (`plan_log`), so a
    /// column one lower is a cell of log standing on the ground under it,
    /// and none may be higher: a hump inside the footprint would be earth in
    /// the hollow, and a hump in front of a mouth would be a door bricked up.
    /// The cells in front of the mouths are in the band too -- **not two
    /// down**, which an earlier draft allowed as a step down out of the
    /// hollow and which is also a step of two *up* into it from outside: a
    /// wall no jump climbs, in front of a door. One is a jump. Nothing in the
    /// band hangs: every cell of the floor course rests on a cell of ground
    /// (`a_hollow_log_rests_on_ground_the_whole_length_of_its_floor`).
    /// **Highest, not the middle's**: the first version laid the floor at the
    /// middle column's height, and a log whose middle happened to be the low
    /// point of its ground was a bump to every other column -- over three
    /// seeds that was the commonest refusal (`why_logs_are_refused`).
    ///
    /// **Under water, the same level in every column** (`Column::water`) and
    /// that level one to three over the floor course: half sunk, or a thin one
    /// wholly under. A log across two levels of water, or across a shore,
    /// would have the waterline cross its hollow, and the water simulation
    /// levels a cell of water beside open air at the same height out along a
    /// floor (`fluid::level_transfer`): the hollow would be a wet tongue
    /// running out of the log. Rejected: *a log half on the bank, half in the
    /// pool*, which is the better picture and is that tongue. It stays one
    /// answer for the whole log: wet from end to end or dry from end to end.
    ///
    /// **Not under ice.** The generator makes the top cell of a cold lake ice
    /// (`generate_chunk`), and a lid is not something this plan writes.
    fn judge_log(&self, site: Feature) -> Option<Feature> {
        // **All four turns, from the roll's own**, because the ground a log
        // wants is long and narrow and the country is mostly neither: a
        // candidate refused lying east-west often holds a log lying
        // north-south, and a pool of a swamp is a blob that holds one way only.
        let first = (site.roll >> 8) & 3;
        (0..4).find_map(|turn| {
            let mut turned = Feature { roll: (site.roll & !(3 << 8)) | (((first + turn) & 3) << 8), ..site };
            turned.material = match turned.biome {
                Biome::BirchForest => BLOCK_BIRCH_LOG,
                Biome::Forest | Biome::DeadForest => BLOCK_LOG,
                // The swamp's own wood: a willow's log is what lies in a swamp.
                Biome::Swamp => crate::types::BLOCK_WILLOW_LOG,
                _ => return None,
            };
            turned.ground = self.log_refusal(&turned).ok()?;
            Some(turned)
        })
    }

    /// The height of the floor course the ground holds, or why it refuses a
    /// log. The judge and the diagnostic (`why_logs_are_refused`) are this one
    /// function, so the number the diagnostic prints is the number the world is
    /// made by.
    fn log_refusal(&self, site: &Feature) -> Result<i32, &'static str> {
        let wet = site.kind == FeatureKind::SunkenLog;
        let cells = log_cells(site);
        let columns: Vec<Column> = cells
            .iter()
            .map(|&(u, v)| {
                let (gx, gz) = site.world(u, v);
                column(self, gx, gz)
            })
            .collect();
        let g = columns.iter().map(|here| here.height).max().unwrap_or(site.ground);
        let level = column(self, site.x, site.z).water;
        if wet && !(1..=3).contains(&(level - g)) {
            return Err("water too deep or too shallow at the highest bed");
        }
        for (&(u, v), here) in cells.iter().zip(&columns) {
            let (gx, gz) = site.world(u, v);
            if here.height < g - 1 {
                return Err("a dip");
            }
            if !self.ground_is_whole(gx, gz, here) {
                return Err("a cave");
            }
            if wet {
                if here.water != level {
                    return Err("water at another level");
                }
                if matches!(here.biome, Biome::Ocean | Biome::Beach | Biome::River) || self.freezes(gx, gz) {
                    return Err("a river, a beach or ice");
                }
            } else if !dry(here) {
                return Err("a cell wet");
            } else if !matches!(block_kind(here.surface.top), BLOCK_GRASS | BLOCK_DIRT) {
                return Err("not turf");
            }
        }
        // **Not through a giant**, which is written over whatever stands in
        // its cells and which this would be written over in turn: a log
        // through a log is a tangle of two plans, and `FeatureKind::ALL` puts
        // the log after the giant.
        if self.giant_near(site) {
            return Err("a giant");
        }
        // A trunk on a cell of the log or in front of a mouth, as for the
        // giant (`giant_stands`): an old tree's bole is two by two from its
        // root, so a root one column west or north stands on the cell too.
        let rooted = cells.iter().any(|&(u, v)| {
            let (gx, gz) = site.world(u, v);
            [(0, 0), (-1, 0), (0, -1), (-1, -1)]
                .into_iter()
                .any(|(dx, dz)| self.tree_at(gx + dx, gz + dz, column(self, gx + dx, gz + dz).biome))
        });
        if rooted {
            Err("a trunk")
        } else {
            Ok(g)
        }
    }

    /// Whether a fallen giant stands where it would meet this log: the giant
    /// is judged only when its candidate is near enough to reach.
    fn giant_near(&self, site: &Feature) -> bool {
        let giant = FeatureKind::FallenGiant;
        // Both reaches and a cell of room: the giant's root plate is past its
        // butt by one, and `reach` already counts that.
        let margin = giant.reach() + site.kind.reach() + 1;
        let cell = kind_cell(self, giant);
        for cz in (site.z - margin).div_euclid(cell)..=(site.z + margin).div_euclid(cell) {
            for cx in (site.x - margin).div_euclid(cell)..=(site.x + margin).div_euclid(cell) {
                let (x, z, _) = candidate(self, giant, cx, cz);
                if (x - site.x).abs() <= margin
                    && (z - site.z).abs() <= margin
                    && self.feature_site(giant, cx, cz).is_some()
                {
                    return true;
                }
            }
        }
        false
    }

    /// ```text
    ///   the three cross-sections, looking down the log; # wood, . hollow
    ///       thin           thick, wide hole     thick, narrow hole
    ///      ###             #####                #####
    ///      #.#   ground    #...#                #####
    ///      ###    -->      #...#                ##.##
    ///                      #...#                ##.##
    ///                      #####                #####   <- the floor course
    /// ```
    ///
    /// The bottom row of every picture is the log's *floor course*, laid at the
    /// ground's own height: the log came down on soft ground and pressed into
    /// it, so what a player walking up sees is the hollow at the height of
    /// their feet, not a hole a block up the side of a wall. A hollow whose
    /// floor was the next row up would have been a hole nobody could get
    /// into; and a ring laid on top of the ground has air under its bottom
    /// wherever the ground falls away, which the judge would have had to
    /// refuse and the band of heights it allows is there to avoid.
    ///
    /// **Three cross-sections, off the roll**:
    ///
    /// * *thin* -- three by three, one cell of shell all round, a hole one
    ///   cell square. **A player cannot get into it**: the body is 1.8 high
    ///   and a healthy player has no crawl (`downed::CRAWL_EYE` is the
    ///   downed body's), so it is a hollow to look into and to see an animal
    ///   leave, and the one answer the owner's "one or two blocks of bark and
    ///   wood, inside emptiness" gives at its smallest. Rejected: making the
    ///   thin one two high so it could be walked into -- that is the hollow
    ///   giant (`plan_giant`), already a find;
    /// * *thick, wide* -- five by five, one cell of shell, a hole three by
    ///   three: a room, walked into upright, with the daylight coming in at
    ///   both ends;
    /// * *thick, narrow* -- five by five, two cells of shell at the sides and
    ///   the top, a hole one wide and two high: the tunnel a person fits.
    ///
    /// **Open at both ends, or closed at the butt** (one in three): a trunk
    /// that rotted from the tip, the way they do, and a dead end to stand
    /// in.
    ///
    /// **Water is exactly what the generator would have written.** In a
    /// sunken log a hollow cell is water where the column it stands over is
    /// water -- `y <= water` -- and air above, and the shell is written over
    /// whatever was there. So the hollow is the pool's own surface carried
    /// through the wood: no air pocket under the waterline, nothing above it,
    /// and no face of the shell between the hollow's water and the pool's,
    /// because the water and the hollow are the same cells the pool filled.
    /// Rejected: *a separate "water inside" level*, which has to be argued
    /// equal to the pool's and is the way a log comes to hold a pond of its
    /// own at another height.
    fn plan_log(&self, site: &Feature, emit: &mut dyn FnMut(i32, i32, i32, BlockId, bool)) {
        let wet = site.kind == FeatureKind::SunkenLog;
        let g = site.ground;
        let profile = site.log_profile();
        let (butt, tip) = log_span(site);
        let closed = site.log_closed();
        let (fx, _) = site.step();
        let along = if fx != 0 { Axis::X } else { Axis::Z };
        let wood = oriented(site.material, along);
        for u in butt..=tip {
            for v in -profile.half..=profile.half {
                let (gx, gz) = site.world(u, v);
                let water = column(self, gx, gz).water;
                for row in 0..profile.rows {
                    let y = g + row;
                    let hollow = v.abs() <= profile.hole_half
                        && (profile.hole_lo..=profile.hole_hi).contains(&row)
                        && !(closed && u == butt);
                    if !hollow {
                        emit(gx, y, gz, wood, true);
                    } else if wet && y <= water {
                        emit(gx, y, gz, BLOCK_WATER, true);
                    } else {
                        // Cleared, not merely left: a tuft or a scrub bush
                        // laid by a pass before would stand in the hollow.
                        emit(gx, y, gz, BLOCK_AIR, true);
                    }
                }
            }
        }
        // In front of each open mouth the cells a body goes through. On a
        // dry log they are cleared of scrub; under water they are the
        // pool's own water and air already (the judge asked for a level
        // bed there), and writing them would only be a second copy of what
        // the generator did.
        if !wet {
            for (u, open) in [(butt - 1, !closed), (tip + 1, true)] {
                if !open {
                    continue;
                }
                for v in -profile.hole_half..=profile.hole_half {
                    let (gx, gz) = site.world(u, v);
                    for row in profile.hole_lo..=profile.hole_hi {
                        emit(gx, g + row, gz, BLOCK_AIR, true);
                    }
                }
            }
        }
    }

    /// Every find that reaches into this chunk, its own cells of it.
    ///
    /// Runs after the boulders and the termite mounds, which it may stand
    /// over, and before the ruins and the ground cover: the ruins sweep
    /// their rooms of anything in the way, and the ground cover sees a
    /// cell already taken and leaves it.
    pub(super) fn place_features(&self, blocks: &mut [BlockId], origin_x: i32, origin_z: i32) {
        if self.preset == Preset::Test {
            return;
        }
        let (size_x, size_z) = (CHUNK_SIZE_X as i32, CHUNK_SIZE_Z as i32);
        for kind in FeatureKind::ALL {
            let (cell, reach) = (kind_cell(self, kind), kind.reach());
            for cz in (origin_z - reach).div_euclid(cell)..=(origin_z + size_z - 1 + reach).div_euclid(cell) {
                for cx in (origin_x - reach).div_euclid(cell)..=(origin_x + size_x - 1 + reach).div_euclid(cell) {
                    // The subtraction before the verdict: nearly every chunk
                    // in a cell is further than `reach` from its candidate.
                    let (x, z, _) = candidate(self, kind, cx, cz);
                    if x + reach < origin_x
                        || x - reach >= origin_x + size_x
                        || z + reach < origin_z
                        || z - reach >= origin_z + size_z
                    {
                        continue;
                    }
                    let Some(site) = self.feature_site(kind, cx, cz) else {
                        continue;
                    };
                    self.plan_feature(&site, &mut |gx, y, gz, id, overwrite| {
                        put_block(blocks, gx - origin_x, y, gz - origin_z, id, overwrite);
                    });
                }
            }
        }
    }
}

/// The first and last `u` of a giant's trunk.
fn giant_span(site: &Feature) -> (i32, i32) {
    let butt = -site.length() / 2;
    (butt, butt + site.length() - 1)
}

/// Every `(u, v)` a giant stands on: the trunk two across (three, hollow),
/// the root plate a column wider each side at the butt, and the limb under
/// its flank. One list for the judge and the plan, so the ground that was
/// asked about is the ground
/// that is built on.
fn giant_cells(site: &Feature) -> Vec<(i32, i32)> {
    let (butt, tip) = giant_span(site);
    let w = site.width();
    let mut cells: Vec<(i32, i32)> = (butt..=tip).flat_map(|u| (0..w).map(move |v| (u, v))).collect();
    cells.extend((-1..=w).map(|v| (butt - 1, v)));
    let limb = (butt + tip) / 2;
    cells.extend([(limb, w), (limb, w + 1)]);
    cells
}

/// How a body goes into a hollow log and through it: what a tool that
/// photographs one and a scenario that walks one need, and which the plan
/// alone knows (the profile, the turn and which end is stopped are all
/// rolled, and private).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogWay {
    /// The cell a body stands in outside the open mouth at the tip, at the
    /// floor's height: `ground + 1`.
    pub mouth: (i32, i32, i32),
    /// Where a walk in ends: the cell outside the butt's mouth when the log is
    /// open at both ends (`through`), and the last cell of the hollow when it
    /// is closed.
    pub far: (i32, i32, i32),
    pub through: bool,
    /// The hole's width and height in cells. A body is one wide and two high,
    /// so a `high` of one is a hollow to look into.
    pub across: i32,
    pub high: i32,
    /// How many cells wide the wood is outside: three or five.
    pub width: i32,
    /// The y of the highest course of wood.
    pub top: i32,
    /// The y of the highest cell of water about the log, or 0 on dry ground.
    pub water: i32,
}

impl Feature {
    /// The way through this log, or `None` for a find that is not one.
    pub fn log_way(&self, gen: &WorldGen) -> Option<LogWay> {
        if !matches!(self.kind, FeatureKind::HollowLog | FeatureKind::SunkenLog) {
            return None;
        }
        let profile = self.log_profile();
        let (butt, tip) = log_span(self);
        let floor = self.ground + 1;
        let cell = |u: i32| {
            let (gx, gz) = self.world(u, 0);
            (gx, floor, gz)
        };
        let through = !self.log_closed();
        let water = if self.kind == FeatureKind::SunkenLog { column(gen, self.x, self.z).water } else { 0 };
        Some(LogWay {
            mouth: cell(tip + 1),
            far: if through { cell(butt - 1) } else { cell(butt + 1) },
            through,
            across: 2 * profile.hole_half + 1,
            high: profile.hole_hi - profile.hole_lo + 1,
            width: 2 * profile.half + 1,
            top: self.ground + profile.rows - 1,
            water,
        })
    }
}

/// The first and last `u` of a log's wood.
fn log_span(site: &Feature) -> (i32, i32) {
    let butt = -site.log_length() / 2;
    (butt, butt + site.log_length() - 1)
}

/// Every `(u, v)` a log asks about: the wood's footprint, and the cell in
/// front of each open mouth. One list for the judge and the plan, so the
/// ground that was asked about is the ground that is built on -- and the
/// reach (`FeatureKind::reach`) is a bound on this list, which a test holds.
fn log_cells(site: &Feature) -> Vec<(i32, i32)> {
    let profile = site.log_profile();
    let (butt, tip) = log_span(site);
    let mut cells: Vec<(i32, i32)> =
        (butt..=tip).flat_map(|u| (-profile.half..=profile.half).map(move |v| (u, v))).collect();
    for (u, open) in [(butt - 1, !site.log_closed()), (tip + 1, true)] {
        if open {
            cells.extend((-profile.hole_half..=profile.hole_half).map(|v| (u, v)));
        }
    }
    cells
}

/// Offsets inside a disc: every `(dx, dz)` within `reach` on both axes and
/// no further than the square root of `radius_squared`.
fn disc(reach: i32, radius_squared: i32) -> impl Iterator<Item = (i32, i32)> {
    (-reach..=reach).flat_map(move |dz| {
        (-reach..=reach).filter_map(move |dx| (dx * dx + dz * dz <= radius_squared).then_some((dx, dz)))
    })
}

/// The cells of a ring of `radius`: those whose squared distance is within
/// `radius` of the radius squared, which is a band one cell thick all the
/// way round with no gaps at the diagonals.
fn ring(radius: i32) -> impl Iterator<Item = (i32, i32)> {
    let reach = radius + 1;
    (-reach..=reach).flat_map(move |dz| {
        (-reach..=reach)
            .filter_map(move |dx| ((dx * dx + dz * dz - radius * radius).abs() <= radius).then_some((dx, dz)))
    })
}

/// The bracket fungus that hangs off wood at `(dx, dz)` from its own cell,
/// asked of `support_at` so the generator, the support rule and the model
/// are one answer.
fn bracket_facing(dx: i32, dz: i32) -> Option<BlockId> {
    [Facing::North, Facing::East, Facing::South, Facing::West]
        .into_iter()
        .map(|facing| faced(BLOCK_BRACKET_FUNGUS, facing))
        .find(|&block| {
            let (sx, _, sz) = support_at(block);
            (sx, sz) == (dx, dz)
        })
}

/// Every find whose middle is in this rectangle of the world.
///
/// Public so a tool can photograph them without generating a world to
/// search, and so a test can ask whether a mushroom in daylight is
/// standing in a ring.
pub fn features_in(gen: &WorldGen, from: (i32, i32), to: (i32, i32)) -> Vec<Feature> {
    FeatureKind::ALL.into_iter().flat_map(|kind| features_of_kind_in(gen, kind, from, to)).collect()
}

/// `features_in`, for one kind: for the caller that wants only logs and
/// should not pay for the verdicts on every other find in the rectangle.
pub fn features_of_kind_in(gen: &WorldGen, kind: FeatureKind, from: (i32, i32), to: (i32, i32)) -> Vec<Feature> {
    // **A boundary of the planet frame** (`WorldGen::on_planet`): the
    // rectangle asked about is the caller's world, the cells are the
    // planet's, and what comes back has to be in the caller's again --
    // a find reported at its planet row would be drawn four thousand
    // kilometres from the ground it stands on.
    let (from, to) = (gen.on_planet(from.0, from.1), gen.on_planet(to.0, to.1));
    let mut found = Vec::new();
    let cell = kind_cell(gen, kind);
    for cz in from.1.div_euclid(cell)..=to.1.div_euclid(cell) {
        for cx in from.0.div_euclid(cell)..=to.0.div_euclid(cell) {
            if let Some(mut site) = gen.feature_site(kind, cx, cz) {
                if (from.0..=to.0).contains(&site.x) && (from.1..=to.1).contains(&site.z) {
                    (site.x, site.z) = gen.off_planet(site.x, site.z);
                    found.push(site);
                }
            }
        }
    }
    found
}

// ---- the second round of wild plants ----
//
// **Here and not in `place_ground_cover`**, which is where every other plant
// is rolled: that function is the ground pass's, and another pass of work was
// reshaping the ground beside it (`lips`, `landforms`) at the same time. What
// it hands this is one column's answer to "which of these, if any"; the
// cascade asks once, in one line, before the berry bushes.

/// Which of the second round grows in this column, if one does.
///
/// **In patches, not scattered.** A poppy every fifty columns evenly is a
/// meadow with red dots on it; the same number of poppies gathered into
/// drifts a few blocks across, with open grass between the drifts, is what
/// a steppe in May looks like -- and a drift is something seen from a hill
/// and walked to, where a dot is not. So each plant's roll is made in a
/// patch (`PATCH` columns square) that is first rolled to hold that plant at
/// all, and inside a patch the plant is `PATCH_SHARE` times as thick: the
/// same count over the country, in places.
///
/// Rejected: a noise field for the patches. It is smoother, and it is four
/// noise samples a column on a pass that is otherwise hashes; a hashed patch
/// has square corners that nobody sees, because a patch is never full.
///
/// **Only in a world drawn by the landforms** (`Scale::Landforms`, the
/// generator a world made now gets). An older world's new chunks come out of
/// the generator it was made with, to the block
/// (`an_old_worlds_new_chunks_are_the_old_generators_to_the_block`): a
/// meadow explored last month and the one beside it explored today would
/// otherwise be two floras with a straight line between them.
impl WorldGen {
    pub(super) fn wild_plant(
        &self,
        biome: Biome,
        ground: BlockId,
        (gx, gz): (i32, i32),
        shaded: bool,
        waterline: bool,
    ) -> Option<BlockId> {
        use crate::types::{
            can_grow_on, BLOCK_BLUEBELL, BLOCK_BUTTERCUP, BLOCK_CORNFLOWER, BLOCK_HEATHER, BLOCK_LICHEN, BLOCK_POPPY,
            BLOCK_ROSEHIP_BUSH, BLOCK_THISTLE, BLOCK_YARROW,
        };
        if !self.scale.landformed() {
            return None;
        }
        for (plant, salt) in [
            (BLOCK_LICHEN, 0x11C4_E000u32),
            (BLOCK_HEATHER, 0x4EA7_0000),
            (BLOCK_ROSEHIP_BUSH, 0x2053_0000),
            (BLOCK_BLUEBELL, 0xB1BE_0000),
            (BLOCK_BUTTERCUP, 0xB077_0000),
            (BLOCK_CORNFLOWER, 0xC0F1_0000),
            (BLOCK_POPPY, 0x9099_0000),
            (BLOCK_YARROW, 0x7A22_0000),
            (BLOCK_THISTLE, 0x7415_0000),
        ] {
            let Some(spacing) = wild_spacing(plant, biome, shaded, waterline) else {
                continue;
            };
            if !can_grow_on(plant, ground) {
                continue;
            }
            let seed = self.seed.wrapping_add(salt);
            let wx = self.wrap_x(gx);
            let patch = hash2(wx.div_euclid(PATCH), gz.div_euclid(PATCH), seed ^ 0x5A7C_4000);
            if !patch.is_multiple_of(PATCH_SHARE) {
                continue;
            }
            if hash2(wx, gz, seed).is_multiple_of((spacing / PATCH_SHARE).max(2)) {
                return Some(plant);
            }
        }
        None
    }
}

/// How many columns square a patch of one plant is.
const PATCH: i32 = 6;
/// One patch in this many holds the plant, and inside it the plant is this
/// many times as thick. See `WorldGen::wild_plant`.
const PATCH_SHARE: u32 = 4;

/// One of `plant` per this many columns of `biome`, over the country, or
/// `None` where it does not grow at all.
///
/// **The tables are where each plant's message lives**, so each row says
/// what it tells:
///
/// * **lichen** -- the north's bare ground and the high stone: thickest in
///   the tundra, where it is the pasture, and on the peaks where nothing else
///   holds;
/// * **heather** -- the moor: the bog's edge first, then the bare hills and
///   the open taiga;
/// * **dog rose** -- the edges: a meadow's hedge, a wood's open side, the
///   steppe's scrub. Never under a closed crown, and rarer than the berry
///   bush it stands in for in winter;
/// * **bluebell** -- the one flower of the shade, and only in the broadleaf
///   woods: under a crown or nowhere;
/// * **buttercup** -- wet turf: along a waterline in any green country, the
///   river meadows and the swamp's open ground;
/// * **cornflower** -- rich open ground, the plains' black earth and the
///   steppe's: where it is, wheat will grow;
/// * **poppy** -- the dry open steppe, and a dry meadow;
/// * **yarrow** -- dry grassland: steppe first, then plain and hill;
/// * **thistle** -- dry, grazed, poor ground: the steppe, the savanna, the
///   dead wood's bare earth.
fn wild_spacing(plant: BlockId, biome: Biome, shaded: bool, waterline: bool) -> Option<u32> {
    use crate::types::{
        BLOCK_BLUEBELL, BLOCK_BUTTERCUP, BLOCK_CORNFLOWER, BLOCK_HEATHER, BLOCK_LICHEN, BLOCK_POPPY,
        BLOCK_ROSEHIP_BUSH, BLOCK_THISTLE, BLOCK_YARROW,
    };
    use Biome::*;
    // Everything but the bluebell and the lichen wants the sky.
    if shaded && !matches!(plant, BLOCK_BLUEBELL | BLOCK_LICHEN) {
        return None;
    }
    match (plant, biome) {
        (BLOCK_LICHEN, Tundra) => Some(10),
        (BLOCK_LICHEN, SnowyPeaks) => Some(16),
        (BLOCK_LICHEN, Mountains) => Some(22),
        (BLOCK_LICHEN, Taiga) => Some(45),
        (BLOCK_LICHEN, Bog) => Some(70),
        (BLOCK_HEATHER, Bog) => Some(14),
        (BLOCK_HEATHER, Hills) => Some(40),
        (BLOCK_HEATHER, Taiga) => Some(50),
        (BLOCK_HEATHER, Tundra) => Some(60),
        (BLOCK_HEATHER, Mountains) => Some(80),
        (BLOCK_ROSEHIP_BUSH, Steppe) => Some(70 * super::BERRY_THINNING),
        (BLOCK_ROSEHIP_BUSH, Forest | BirchForest) => Some(60 * super::BERRY_THINNING),
        (BLOCK_ROSEHIP_BUSH, Plains | Hills) => Some(90 * super::BERRY_THINNING),
        // Thin, for the leaf litter's sake: a bluebell takes the cell the
        // fallen leaves would have lain in, and an oak wood's floor is brown
        // first (`an_oak_wood_floor_is_brown_with_fallen_leaves...`).
        (BLOCK_BLUEBELL, Forest) if shaded => Some(70),
        (BLOCK_BLUEBELL, BirchForest) if shaded => Some(90),
        (BLOCK_BUTTERCUP, Plains | Forest | BirchForest | Hills | Steppe) if waterline => Some(8),
        (BLOCK_BUTTERCUP, River) => Some(20),
        (BLOCK_BUTTERCUP, Swamp) => Some(35),
        (BLOCK_BUTTERCUP, Plains) => Some(220),
        (BLOCK_CORNFLOWER, Plains) => Some(60),
        (BLOCK_CORNFLOWER, Steppe) => Some(130),
        (BLOCK_CORNFLOWER, Hills) => Some(200),
        (BLOCK_POPPY, Steppe) => Some(45),
        (BLOCK_POPPY, Plains) => Some(170),
        (BLOCK_POPPY, Hills) => Some(150),
        (BLOCK_YARROW, Steppe) => Some(40),
        (BLOCK_YARROW, Hills) => Some(80),
        (BLOCK_YARROW, Plains) => Some(100),
        (BLOCK_YARROW, Savanna) => Some(160),
        (BLOCK_THISTLE, Steppe) => Some(60),
        (BLOCK_THISTLE, Savanna) => Some(80),
        (BLOCK_THISTLE, DeadForest) => Some(70),
        (BLOCK_THISTLE, Plains) => Some(320),
        _ => None,
    }
}

#[cfg(test)]
#[path = "features_wild_plant_tests.rs"]
mod wild_plant_tests;

#[cfg(test)]
#[path = "features_tests.rs"]
mod tests;
