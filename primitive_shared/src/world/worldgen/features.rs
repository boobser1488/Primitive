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
    BLOCK_STICK, BLOCK_STONE, BLOCK_TOADSTOOL, CHUNK_SIZE_X, CHUNK_SIZE_Z,
};

/// The five kinds of find. See the module note for what each is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FeatureKind {
    RockShelter,
    FallenGiant,
    BerryThicket,
    KnappingFloor,
    MushroomRing,
    /// **A tufa spring**: a stair of travertine pools down a limestone
    /// hillside, where a spring lays its lime down again. A planet's only,
    /// and not in [`FeatureKind::ALL`] -- see [`FeatureKind::OF_THE_WATER`].
    TufaSpring,
    /// **A sea grotto**: a chamber cut into a cliff at the sea's level, open
    /// to the sea and floored with it. See [`FeatureKind::OF_THE_WATER`].
    SeaGrotto,
}

impl FeatureKind {
    pub const ALL: [FeatureKind; 5] = [
        FeatureKind::RockShelter,
        FeatureKind::FallenGiant,
        FeatureKind::BerryThicket,
        FeatureKind::KnappingFloor,
        FeatureKind::MushroomRing,
    ];

    /// **What the water builds out of limestone in the open** -- the
    /// cave's forms' kin on the surface (`cave_forms`). Apart from
    /// [`FeatureKind::ALL`] because they are a planet's alone: every world
    /// on an older scale must place exactly the finds it placed before, and
    /// the walk-length survey over `ALL` is about the finds a player
    /// *forages* at, which these are not. Placed only when the world grows
    /// the cave's forms (`WorldGen::cave_forms`).
    pub const OF_THE_WATER: [FeatureKind; 2] = [FeatureKind::TufaSpring, FeatureKind::SeaGrotto];

    /// A word for a tool's log line.
    pub fn name(self) -> &'static str {
        match self {
            FeatureKind::RockShelter => "rock shelter",
            FeatureKind::FallenGiant => "fallen giant",
            FeatureKind::BerryThicket => "berry thicket",
            FeatureKind::KnappingFloor => "knapping floor",
            FeatureKind::MushroomRing => "mushroom ring",
            FeatureKind::TufaSpring => "tufa spring",
            FeatureKind::SeaGrotto => "sea grotto",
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
            // A spring wants a limestone hillside and refuses most cells;
            // a grotto wants a cliff over the sea, and a coast is a line
            // through a cell rather than its area, so most cells have none.
            FeatureKind::TufaSpring => 160,
            FeatureKind::SeaGrotto => 128,
        }
    }

    /// Side of the region cell on a planet, whose lap only a power of two
    /// divides (`planet::LAP_UNIT`): a hundred and twenty-eight for every
    /// kind, with one candidate in `planet_share` offered, so a kind is as
    /// thick on a planet's ground as on the plane's.
    fn planet_cell(self) -> i32 {
        128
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
            // Four terraces two deep down the slope, and the wall behind.
            FeatureKind::TufaSpring => 9,
            // The chamber five behind the middle and its mouth seven out.
            FeatureKind::SeaGrotto => 8,
        }
    }

    fn salt(self) -> u32 {
        match self {
            FeatureKind::RockShelter => 0x5E17_E400,
            FeatureKind::FallenGiant => 0x0DDF_A11E,
            FeatureKind::BerryThicket => 0xBE44_71C7,
            FeatureKind::KnappingFloor => 0xF117_F100,
            FeatureKind::MushroomRing => 0xFA1E_0419,
            FeatureKind::TufaSpring => 0x70FA_5123,
            FeatureKind::SeaGrotto => 0x6207_7055,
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

    /// A ring's radius: three or four.
    fn radius(&self) -> i32 {
        3 + ((self.roll >> 16) & 1) as i32
    }
}

/// **Which of the water's finds are placed.**
///
/// * **The tufa spring, yes**: its seam test (`cave_forms_tests`) finds one
///   on the first seed and its travertine whole in both chunks it crosses.
///   It was held back once, while that test read a planet position off a
///   world chunk and called the spring cut by its seam.
/// * **The sea grotto, not yet**: its judge found no cliff over the sea
///   within two thousand blocks of the planet's origin on six seeds, so it
///   has never been seen standing, let alone whole across a seam. It stays
///   written and judged, and is placed nowhere until a test has found one.
///
/// A switch rather than a deletion, so a find whose seam goes red comes out
/// of new chunks in one line.
pub(super) fn water_find_ready(kind: FeatureKind) -> bool {
    matches!(kind, FeatureKind::TufaSpring)
}

/// How far down its slope a tufa spring runs, in blocks: two a pool.
const SPRING_RUN: i32 = 8;
/// How many pools a tufa spring steps down in.
const SPRING_POOLS: i32 = 4;
const _: () = assert!(SPRING_RUN == SPRING_POOLS * 2);

/// How far out from a grotto's middle the sea is looked for, and how far
/// its mouth is carved toward it.
const GROTTO_MOUTH: i32 = 7;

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
pub(super) fn column(gen: &WorldGen, gx: i32, gz: i32) -> Column {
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
        // The water's finds are a planet's alone. See `OF_THE_WATER`.
        // **Only the ones that have been seen whole** (`water_find_ready`).
        if FeatureKind::OF_THE_WATER.contains(&kind) && !(water_find_ready(kind) && self.cave_forms()) {
            return None;
        }
        let (x, z, roll) = candidate(self, kind, cx, cz);
        let middle = column(self, x, z);
        if !dry(&middle) || middle.height + 8 >= self.top() {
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
            FeatureKind::TufaSpring => self.judge_spring(site, &middle),
            FeatureKind::SeaGrotto => self.judge_grotto(site, &middle),
        }
    }

    /// The step downhill from a site, the drop over `run` blocks that way,
    /// and the roll with the step written into it -- so `Feature::step`
    /// turns the find the way the ground falls rather than the way its
    /// roll happened to.
    fn downhill(&self, site: &Feature, run: i32) -> (u32, i32) {
        let steps = [(1, 0), (0, 1), (-1, 0), (0, -1)];
        let (mut best, mut drop) = (0u32, i32::MIN);
        for (i, (fx, fz)) in steps.iter().enumerate() {
            let fall = site.ground - column(self, site.x + fx * run, site.z + fz * run).height;
            if fall > drop {
                (best, drop) = (i as u32, fall);
            }
        }
        ((site.roll & !(3 << 8)) | (best << 8), drop)
    }

    /// **A tufa spring wants a limestone hillside**: the rock the spring
    /// comes through is what it lays down (`dripstone::forms_in`), and a
    /// slope of three to eight blocks over the terraces' run, so four pools
    /// step down it. Open ground and no tree over it, for the shelter's
    /// reason; above the sea and its own water.
    fn judge_spring(&self, mut site: Feature, middle: &Column) -> Option<Feature> {
        if !crate::dripstone::forms_in(middle.rock) || middle.height >= middle.granite_from {
            return None;
        }
        let (roll, drop) = self.downhill(&site, SPRING_RUN);
        if !(3..=8).contains(&drop) {
            return None;
        }
        site.roll = roll;
        site.material = crate::types::BLOCK_TRAVERTINE;
        for u in -1..=SPRING_RUN {
            for v in -2..=2 {
                let (gx, gz) = site.world(u, v);
                let here = column(self, gx, gz);
                if !dry(&here) || !self.ground_is_whole(gx, gz, &here) {
                    return None;
                }
            }
        }
        let (a, b) = (site.world(-1, -2), site.world(SPRING_RUN, 2));
        self.clear_of_trees(a, b, 1).then_some(site)
    }

    /// **A grotto wants a cliff over the sea**: a top five or more over the
    /// water, and the sea within [`GROTTO_MOUTH`] of it. Any rock: a granite
    /// grotto is cut as a limestone one is, and only the limestone one is
    /// dressed (`cave_forms`).
    fn judge_grotto(&self, mut site: Feature, middle: &Column) -> Option<Feature> {
        if middle.height < SEA_LEVEL + 6 || middle.height + 2 >= self.top() {
            return None;
        }
        let steps = [(1, 0), (0, 1), (-1, 0), (0, -1)];
        let seaward = steps.iter().position(|&(fx, fz)| {
            let out = column(self, site.x + fx * GROTTO_MOUTH, site.z + fz * GROTTO_MOUTH);
            out.water > out.height && out.water == SEA_LEVEL
        })?;
        site.roll = (site.roll & !(3 << 8)) | ((seaward as u32) << 8);
        // A roof over the whole chamber: the cliff stands over it, not a
        // slope coming down to the water through it.
        for u in -5..=1 {
            for v in -3..=3 {
                let (gx, gz) = site.world(u, v);
                if column(self, gx, gz).height < SEA_LEVEL + 5 {
                    return None;
                }
            }
        }
        site.material = middle.rock;
        Some(site)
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
            FeatureKind::TufaSpring => self.plan_spring(site, emit),
            FeatureKind::SeaGrotto => self.plan_grotto(site, emit),
        }
    }

    /// ```text
    ///   side view, down the slope to the right
    ///    #~~#                     ~ the pool, one deep
    ///    ####~~#                  # travertine: the floor, the rims, and
    ///    #######~~#                 everything under them to the ground
    ///    ##########~~#
    /// ```
    ///
    /// **Four pools, each a step lower**, two cells of the slope each: the
    /// water in the first, the lip of travertine in the second, which is
    /// the next pool's back wall. Rims along both sides, the ground cut
    /// away over a pool and built up under it -- so the stair stands on the
    /// slope whatever the slope did under it. The drop is shared out over
    /// the four, so a steep slope is a stair of tall steps and a gentle one
    /// of low ones.
    ///
    /// Rejected: **pools of `Form::Rimstone`**, the cave's gour. A gour is
    /// a partial block and holds no water in its cell without the held
    /// layer the generator does not write (`dripstone`'s module note); full
    /// cells of travertine hold water as any rock does.
    fn plan_spring(&self, site: &Feature, emit: &mut dyn FnMut(i32, i32, i32, BlockId, bool)) {
        let rock = crate::types::BLOCK_TRAVERTINE;
        let water = crate::types::BLOCK_WATER;
        let end = column(self, site.world(SPRING_RUN, 0).0, site.world(SPRING_RUN, 0).1).height;
        let fall = (site.ground - end).max(SPRING_POOLS);
        // The back wall: rock to the first pool's level, so its water has
        // something to stand against uphill.
        for v in -2..=2 {
            let (gx, gz) = site.world(-1, v);
            let ground = column(self, gx, gz).height;
            for y in ground + 1..=site.ground {
                emit(gx, y, gz, rock, true);
            }
        }
        for pool in 0..SPRING_POOLS {
            let level = site.ground - fall * pool / SPRING_POOLS;
            for u in pool * 2..=pool * 2 + 1 {
                for v in -2..=2 {
                    let (gx, gz) = site.world(u, v);
                    let ground = column(self, gx, gz).height;
                    // Built up from the ground to the floor under the
                    // pool...
                    for y in ground + 1..level {
                        emit(gx, y, gz, rock, true);
                    }
                    emit(gx, level - 1, gz, rock, true);
                    // ...the water in the pool's middle, the rims round it...
                    let in_pool = u == pool * 2 && v.abs() <= 1;
                    emit(gx, level, gz, if in_pool { water } else { rock }, true);
                    // ...and the ground cut away over it, so a pool is not
                    // under a hill.
                    for y in level + 1..=ground.max(level) + 1 {
                        emit(gx, y, gz, BLOCK_AIR, true);
                    }
                }
            }
        }
    }

    /// ```text
    ///   side view, the sea to the right
    ///    ##########
    ///    ######   ######       a dome four over the water, five behind
    ///    ###          ###      the middle and open to the sea in front
    ///    ##~~~~~~~~~~~~~~~~~
    /// ```
    ///
    /// A half-dome over a floor of the sea's own water, carved only where
    /// the ground is two over the cell -- so the cliff keeps a roof and the
    /// carve opens out of its face rather than taking its top off -- and a
    /// mouth three wide on to the sea. Nothing is laid in it here: what
    /// hangs from its roof is the cave's forms' to grow (`cave_forms`),
    /// which see the rock it is cut in.
    fn plan_grotto(&self, site: &Feature, emit: &mut dyn FnMut(i32, i32, i32, BlockId, bool)) {
        for u in -6..=GROTTO_MOUTH {
            for v in -4..=4 {
                let (gx, gz) = site.world(u, v);
                let ground = column(self, gx, gz).height;
                for y in SEA_LEVEL - 2..=SEA_LEVEL + 4 {
                    let du = f64::from(u + 1) / 5.5;
                    let dv = f64::from(v) / 3.5;
                    let dy = f64::from(y - SEA_LEVEL) / if y > SEA_LEVEL { 4.5 } else { 2.5 };
                    let dome = du * du + dv * dv + dy * dy <= 1.0;
                    let mouth = u >= 0 && v.abs() <= 1 && (SEA_LEVEL - 1..=SEA_LEVEL + 2).contains(&y);
                    if !(dome || mouth) || y > ground - 2 {
                        continue;
                    }
                    let id = if y <= SEA_LEVEL { crate::types::BLOCK_WATER } else { BLOCK_AIR };
                    emit(gx, y, gz, id, true);
                }
            }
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
        let water: &[FeatureKind] = if self.cave_forms() { &FeatureKind::OF_THE_WATER } else { &[] };
        for kind in FeatureKind::ALL.into_iter().chain(water.iter().copied()) {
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
    // **A boundary of the planet frame** (`WorldGen::on_planet`): the
    // rectangle asked about is the caller's world, the cells are the
    // planet's, and what comes back has to be in the caller's again --
    // a find reported at its planet row would be drawn four thousand
    // kilometres from the ground it stands on.
    let (from, to) = (gen.on_planet(from.0, from.1), gen.on_planet(to.0, to.1));
    let mut found = Vec::new();
    for kind in FeatureKind::ALL {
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
