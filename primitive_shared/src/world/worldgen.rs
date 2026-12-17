//! Terrain generation.
//!
//! ## The shape of a column
//!
//! Height is not one noise field scaled up. It is three, each answering a
//! different question, because a single field can only ever produce the
//! same kind of terrain everywhere:
//!
//! - **continent** (very low frequency) decides sea floor versus land.
//!   This is what makes oceans large enough to be oceans rather than
//!   ponds, and it is deliberately the only field with enough amplitude
//!   to cross sea level on its own. It is read through a *spline*
//!   (`CONTINENT_SPLINE`) rather than scaled, for the reason below.
//!
//! ## Why the coast is a spline and not a multiplication
//!
//! The first version was `SEA_LEVEL + 2 + continent * 13`, and it made a
//! world whose coastlines were a fractal speckle of one-block islands and
//! puddles, hundreds of blocks wide. The arithmetic is worth keeping in
//! mind, because every terrain generator can catch this disease:
//!
//! * a linear map crosses sea level at a rate of 13 blocks per unit of
//!   field, so the six vertical blocks either side of the waterline take
//!   nearly half the field's whole range to cross;
//! * the continent field is deliberately smooth (features ~600 blocks
//!   across), so half its range is a band of ground *hundreds of blocks
//!   wide* sitting within a couple of blocks of sea level;
//! * the detail octave is ±2 blocks. Over that band it is the thing
//!   deciding land from water, and it is noise.
//!
//! The fix is two-part and both halves are needed. The spline spends
//! most of its input range on ocean floor and on inland heights and
//! races through the waterline, so a coast is tens of blocks wide rather
//! than hundreds; and the detail octave is faded out near the waterline
//! (`shore_fade`), so what is left of the crossing is not decided by
//! noise at all.
//! - **erosion** (low frequency) decides how *flat* a place is. High
//!   erosion flattens: plains and shorelines. Low erosion lets the ridge
//!   field through.
//! - **ridges** (mid frequency, ridged rather than smooth) supplies
//!   mountains. Taking `1 - |noise|` turns the smooth zero-crossings of
//!   Perlin noise into sharp creases, which is what reads as a ridge
//!   line instead of a hill.
//!
//! Multiplying the ridge term by an erosion-derived mask is the whole
//! trick: mountains appear where the land is high *and* uneroded, so the
//! world gets mountain ranges with plains between them rather than
//! uniform lumpiness at every scale.
//!
//! ## Rivers
//!
//! One more low-frequency field, read as a *distance to its zero
//! contour* rather than as a height: the set of points where a smooth
//! field is near zero is a winding line, which is the shape a river
//! wants. Along it the ground is pulled down to a fixed bed a couple of
//! blocks under sea level, so the existing "everything below sea level
//! fills with water" rule floods it, the existing biome rules give it
//! sandy banks, and the existing seabed crust keeps caves from draining
//! it. A river costs one noise field and no new machinery anywhere else.
//!
//! ## Benches, and why a sum of octaves needs them
//!
//! Every term above is smooth, and a sum of smooth fields has a bounded
//! derivative: the ground can be steep, but it can never be *abrupt*.
//! Real country is full of abrupt -- a harder bed of rock holds up a
//! flat shelf and the softer ground under it goes, so a hillside is a
//! stack of steps with a face between each rather than a ramp. Pulling
//! the height toward a multiple of `BENCH` blocks, in proportion to how
//! young the ground is, produces exactly that and is the only thing in
//! the field that can make a vertical face. The number is three, and it
//! is written down in one place because it was *measured*: four made
//! one seam in ninety a four-block wall, which with every solid filling
//! its cell is a cliff nobody can step over. See `height_at`.
//!
//! ## What the ground is made of
//!
//! The climate picks a material and the *shape* of the ground overrules
//! it, which is the difference between a height field and a landscape:
//!
//! - **Slope decides.** Past the angle of repose the soil is thin; past
//!   about fifty degrees there is no soil at all and the surface is the
//!   rock it sits on. That is what makes a mountainside a face and a
//!   steep coast a cliff instead of a beach standing on its end.
//! - **Depth decides, under water.** Sand in the surf, silt over the
//!   shelf, bare rock past the shelf break.
//! - **Soil collects where it is flat**, so a floodplain is metres of it
//!   and a hillside is a skin -- which only shows when you dig, and is
//!   exactly when a world stops looking like a picture of one.
//!
//! `surface_for` is all of it, and the slope it reads is a proper
//! gradient so the thresholds are angles rather than tuning constants.
//!
//! **Under the soil the rock has a kind**, and the kind says where you
//! are: sandstone under sand, limestone under the lowlands, granite in
//! the mountains and above the granite line, stone below all of it.
//! `stratum` lays it, one noise sample per column so the beds wander,
//! and `flint_spacing` is what it is *for* -- flint forms in limestone,
//! so the pale rock is where a knapper goes. A bog's soil is peat, and
//! what a slope sheds -- boulders, scree -- lies at its foot
//! (`place_boulders`, `build_column_tile`).
//!
//! ## Lakes
//!
//! Standing water above the sea, and the one feature here that has to
//! be *proved* rather than drawn: water is conserved and flows, so a
//! lake is either a closed basin or a puddle a tick later. A lake is
//! therefore one thing with an identity -- a jittered grid cell -- whose
//! rim is read before its bowl is dug, and whose water is set to the
//! lowest column of that rim. Carving only ever goes down, so the rim
//! stays above the water by construction. See `lake_site`; the cave
//! carver's seal (`Column::seal`) is the other half of the promise.
//!
//! ## Biomes
//!
//! Temperature and humidity are two more low-frequency fields, and they
//! pick the surface material. They are deliberately independent of
//! height, so a biome boundary does not simply trace a contour line --
//! except where it should: temperature falls with altitude, which is what
//! puts snow on peaks without needing a "mountain biome".
//!
//! ## Determinism
//!
//! Same seed, same chunk, byte-identical output, every time and on every
//! platform. That is what lets the server evict a chunk from its cache
//! and regenerate it later instead of keeping every chunk anyone has ever
//! visited in RAM.
//!
//! The constraint that falls out of it: `generate_chunk` may not depend
//! on any other chunk having been generated first. Trees are the awkward
//! case, and the note on `place_trees` explains how they cross chunk
//! borders without breaking that.

use noise::NoiseFn;

use crate::types::{
    block_kind, BlockId, Chunk, ChunkPos, BLOCK_AIR, BLOCK_APPLE_LEAVES, BLOCK_APPLE_LEAVES_FRUIT, BLOCK_ASH,
    BLOCK_BASALT,
    // ---- savanna ---- the acacia's canopy and the termite mound.
    BLOCK_ACACIA_LEAVES, BLOCK_TERMITE_MOUND,
    // The forest's maple. See `place_trees`.
    BLOCK_MAPLE_LEAVES,
    BLOCK_BIRCH_LEAVES,
    BLOCK_BIRCH_LOG, BLOCK_CLAY,
    BLOCK_COAL_ORE, BLOCK_COPPER_ORE, BLOCK_IRON_ORE, BLOCK_TIN_ORE,
    BLOCK_GRAVEL, BLOCK_CACTUS, BLOCK_COBBLESTONE, BLOCK_DIRT, BLOCK_FLINT,
    BLOCK_GRASS, BLOCK_LEAVES, BLOCK_LOG, BLOCK_NATIVE_COPPER, BLOCK_PEBBLE,
    BLOCK_ICE, BLOCK_RUSTY_STONE, BLOCK_SAND, BLOCK_SNOW,
    BLOCK_STICK, BLOCK_STONE, BLOCK_TALL_GRASS,
    // The rock under the soil, in three kinds, and the bog's soil. See
    // `stratum` for where each is laid and `types::BLOCK_SANDSTONE` for
    // why there are three.
    BLOCK_GRANITE, BLOCK_LIMESTONE, BLOCK_PEAT, BLOCK_SANDSTONE,
    // What grows, added in 1.5: three plants a player can eat from or
    // cut, and one that is only there so a meadow reads as a place.
    BLOCK_BERRY_BUSH, BLOCK_FLOWER, BLOCK_MUSHROOM, BLOCK_REEDS, BLOCK_ROOTS, BLOCK_TOADSTOOL,
    BLOCK_WATER, CHUNK_SIZE_X, CHUNK_SIZE_Y, CHUNK_SIZE_Z, CHUNK_VOLUME,
};

pub const SEA_LEVEL: i32 = 64;

/// **The ground a player wakes up on holds no copper**, out to this many
/// blocks from the world's origin, in a world with landforms -- and then as
/// much as the hills give, over [`COPPER_RAMP`].
///
/// The spawn search asks for "middling hills" (`spawn_quality`), and
/// middling hills are the foot of copper country: measured over eight
/// seeds, the nearest copper in the rock was twelve to fifty blocks from
/// where a player stood up in six of them. The first metal was under the
/// first night's camp, and "copper is in the hills" was a rule about some
/// other hill. A hundred and some blocks is the next rise over -- one to
/// two minutes on foot, a trip a player sets out on with a pick and comes
/// back from with a load, which is what the copper age is.
///
/// Rejected: *raising copper country's foot* (`copper_country`). That moves
/// every hill in the world, thins the copper the tests already hold at the
/// floor (`all_four_ores_are_actually_in_the_ground`), and still leaves the
/// seed whose spawn is on a shoulder with copper under its feet.
pub const COPPER_CLEAR: f64 = 90.0;
/// See [`COPPER_CLEAR`].
pub const COPPER_RAMP: f64 = 60.0;
/// No tin country within this many blocks of the world's origin, in a
/// world with landforms: see `WorldGen::far_tin_country`.
pub const TIN_CLEAR: f64 = 350.0;
/// ...ramped in over this many more, so the edge of the home ground is a
/// district thinning towards it rather than a circle.
pub const TIN_RAMP: f64 = 150.0;

/// Continent field to base height, as a piecewise-linear curve.
///
/// Where the curve is flat it makes *terrain*: the long shallow run from
/// -1.0 to -0.35 is open ocean floor, and the run above 0.25 is inland.
/// Where it is steep it makes a *boundary*: the short jump from -0.10 to
/// 0.06 is the entire coast, which is what stops the shoreline being a
/// two-hundred-block band of ground hovering at the waterline. See the
/// module docs.
/// The sea half of it is a real ocean profile rather than a ramp: an
/// abyssal plain, a short steep rise (the shelf break), and then a wide
/// shallow shelf running in to the beach. That is the shape that makes
/// swimming out from a shore feel like leaving a coast -- ground under
/// you for a long way, then a drop -- instead of a uniform slide into
/// deep water.
///
/// **The inland run used to be three blocks long**, and that was most of
/// what made the world a table. Everything from `+0.05` to `+0.30` --
/// which is where the great majority of land actually falls -- was
/// mapped into `24..27`, so an ordinary country walk crossed a total of
/// three blocks of elevation. The relief and hill terms could add to
/// that, but they are masked by `land`, which needs height to switch on:
/// the ground had to already be high before anything was allowed to
/// raise it, and it never was.
///
/// It runs to fourteen now (`23..37`), and the shore is a little lower
/// so the extra height is gained inland rather than at the waterline,
/// where it would only make cliffs at the beach.
const CONTINENT_SPLINE: &[(f64, f64)] = &[
    (-1.00, 48.0),
    (-0.55, 49.0),
    (-0.42, 52.0),
    (-0.26, 59.0),
    (-0.10, 61.5),
    (-0.01, 63.0),
    (0.05, 67.0),
    (0.30, 73.0),
    (0.62, 78.0),
    (1.00, 81.0),
];

/// How much colder one block of altitude makes a place.
///
/// Gentle: at the rate this replaced (0.030 a block), *every* piece of
/// land above the shore was pushed a third of the temperature range
/// colder and half the world came out taiga. Altitude should decide the
/// snow line on a peak, not the climate of a plain that happens to be
/// twenty blocks up.
///
/// One constant rather than two, because `surface_temperature` (which
/// picks the biome) and `climate_at` (which colours its plants) have to
/// agree, or a snowy peak grows dark green leaves.
const LAPSE_PER_BLOCK: f64 = 0.013;

/// The same rate expressed in the 0..1 units `climate_column` returns.
///
/// The mapping halves the range (-1..1 becomes 0..1), so the rate halves
/// with it.
pub const CLIMATE_LAPSE_PER_BLOCK: f32 = (LAPSE_PER_BLOCK * 0.5) as f32;

/// Where the cold begins, in the 0..1 units `climate_at` reports.
///
/// The same line `FREEZING` is, in the other of the two scales this
/// module speaks. The generator works in -1..1 and hands the client
/// 0..1, and every threshold that matters to both sides therefore has to
/// exist twice -- so it is *derived* here rather than written out again.
///
/// It was written out again, once, and the number missed: `weather`
/// carried a hand-picked `0.25` where this is `0.29`, and the band
/// between them is ground the generator paints white and the sky rains
/// on. Over a sample of a real world that band was **more than a quarter
/// of every snowfield in it**.
pub const CLIMATE_FREEZING: f32 = ((FREEZING + 1.0) * 0.5) as f32;

/// Where the hot country begins, in the 0..1 units `climate_at` reports.
///
/// `HOT` in the other of the two scales this module speaks, derived for
/// `CLIMATE_FREEZING`'s reason and after its lesson: the one threshold
/// that was written out by hand in `weather` missed the generator's own
/// line by four hundredths, and a quarter of every snowfield in the world
/// was rained on.
pub const CLIMATE_HOT: f32 = ((HOT + 1.0) * 0.5) as f32;

/// How dry a column has to be for the sky over it to be a desert's sky,
/// in the 0..1 units `climate_at` reports.
///
/// **The line `land_biome` draws the desert at**, in the other scale.
/// Hot *and* drier than this is desert; the same dryness in cold country
/// is tundra, which gets snow like everywhere else cold. So the weather
/// asks the two questions the classifier asks, in the order it asks
/// them, and dust falls exactly where the generator grew sand.
pub const CLIMATE_DRY: f32 = ((DESERT_HUMIDITY + 1.0) * 0.5) as f32;

/// Where country is wet enough to close into wood, bog or marsh, in the
/// 0..1 units `climate_at` reports.
///
/// The wet end of the same span `CLIMATE_DRY` opens, and the line the
/// classifier uses three times over (bog, steppe, forest). What the
/// weather does with it is the other half of a desert's sky: rain in the
/// wettest country falls harder than rain on a meadow, because a monsoon
/// and a drizzle out of one enum would be a world where the climate
/// decides what grows and nothing else.
pub const CLIMATE_WET: f32 = ((WET + 1.0) * 0.5) as f32;

/// Applies the lapse rate to a 0..1 temperature at a given height, in a
/// world whose high ground is `stretch` times as tall as it was
/// (`WorldGen::lapse_stretch`: one everywhere but a planet).
///
/// Public so the client can take the four noise samples once per column
/// and still get the same answer per cell that `climate_at` would give.
#[inline]
pub fn cooled_by_altitude(temperature: f32, gy: i32, stretch: f64) -> f32 {
    let altitude = felt_altitude(gy - SEA_LEVEL, stretch) as f32;
    (temperature - altitude * CLIMATE_LAPSE_PER_BLOCK).clamp(0.0, 1.0)
}

/// What colours the water standing in a column, as the two smooth axes
/// the renderer's water palette runs on: how cold the water is, and what
/// is suspended in it.
///
/// Both come back 0..1, and they are handed a climate the caller has
/// already sampled -- the mesher holds one per column for the foliage
/// tint and every water face in that column reads the same pair, so
/// colouring a sea costs no noise at all.
///
/// **`silt` is signed about its middle.** Nought is peat, the brown of a
/// marsh; a half is water carrying nothing; one is rock flour, the milky
/// turquoise of melt off ice. The two ends cannot happen in one place --
/// peat forms in sodden flat lowland, flour comes off high ground -- so
/// one axis carries both, and the byte a vertex has room for carries the
/// pair (`mesh::pack_tint`).
///
/// **Fields and not the `Biome` enum**, for the reason `climate_column`
/// gives about grass: a biome is a classification with edges, and a
/// colour taken from one draws a line across the water exactly where two
/// of them meet. A marsh shades into the lake beyond it here the way its
/// grass already does.
///
/// **What this deliberately does not ask is whether the water is the
/// sea.** Telling a bay from a marsh wants the continent spline, which is
/// eight octaves `biome_from` only pays for on a shoreline; and it is not
/// needed, because what separates them is already carried per face -- a
/// marsh is one or two cells deep and a bay is twelve, and the shader
/// fades the peat out with the column under it (`WATER_PEAT_SHALLOW`). A
/// river mouth coming out brown at its edges and blue down its channel is
/// what a river mouth does.
#[inline]
pub fn water_climate_of(
    temperature: f32,
    humidity: f32,
    ground_wetness: f32,
    surface_y: i32,
    stretch: f64,
) -> (f32, f32) {
    // A lake is as cold as the air over it, lapse rate and all: a tarn
    // under a peak is colder than the lake in the valley below it even
    // where the climate map reads one country.
    let chill = 1.0 - cooled_by_altitude(temperature, surface_y, stretch);
    let above = (surface_y - SEA_LEVEL).max(0) as f32;
    // **Peat wants rain and flat ground together.** Rain alone is a
    // rainforest, whose rivers run clear; what makes water brown is a
    // season of dead leaves lying in it with nowhere to go, and "nowhere
    // to go" is the waterline -- and the *first few blocks over it* as
    // well, because that is where a bog is. Measured: the northern bog of
    // seed 1337 stands five over the sea, and a ramp that started falling
    // at nought took a quarter of its peat away and drew it half a lake.
    // Flat to four, gone by twenty.
    //
    // **The rain has the ground's own share added to it, and without that
    // there is no marsh at all.** Measured on seed 1337: a temperate
    // marsh's plain rainfall is 0.533 and the sea forty chunks away reads
    // 0.544 -- the weather does not know a marsh is there. What knows is
    // `mosaic_wetness`, the field that put the marsh in the biome map in
    // the first place, and the rule beside it ("a glade is a hole in the
    // trees, not a change of weather") is about the *air*: peat in
    // standing water is a fact about the ground, which is exactly what
    // that field describes.
    let peat = ramp(PEAT_FROM, PEAT_FULL, humidity + ground_wetness)
        * (1.0 - ramp(4.0, 20.0, above));
    // **Flour wants height, and cold on top of it.** Rock ground to
    // powder under ice is what makes a mountain lake that particular
    // opaque turquoise; a warm tarn at the same height is merely clear
    // and cold, so the height carries most of it and the cold the rest.
    //
    // **Twenty blocks up, not fifty.** Fifty is where a peak is, and there
    // is no standing water there: searched over three thousand blocks of
    // seed 1337, the highest water the generator puts down near the origin
    // is a brook in hill country. A hill brook is exactly the water this
    // colour is for -- cold, quick and carrying ground rock -- so the band
    // starts where the hills do.
    let flour = ramp(20.0, 55.0, above) * (0.4 + 0.6 * ramp(0.45, 0.80, chill));
    (chill, (0.5 + 0.5 * flour - 0.5 * peat).clamp(0.0, 1.0))
}

/// Where water starts turning brown, and where it is peat through and
/// through, on the rain the ground has already had its own share added to.
///
/// **The low end is `CLIMATE_WET` and a hair**, the line the classifier
/// makes a marsh at, which is not a coincidence worth hiding: the water is
/// brown where the biome map says a marsh is, and it gets there by the
/// same sum.
///
/// The hair and the width are measured rather than chosen. On seed 1337,
/// rain plus ground: the temperate sea 0.538, its shallows 0.569, a river
/// 0.610, a northern sea 0.654, a northern bog 0.674, a temperate marsh
/// 0.723. So the band has to clear the open sea, leave a river only
/// tinted, and be finished by the bog -- which is the whole of these two
/// numbers.
const PEAT_FROM: f32 = CLIMATE_WET + 0.03;
/// See [`PEAT_FROM`].
const PEAT_FULL: f32 = CLIMATE_WET + 0.12;

/// A smooth nought-to-one between two edges: Hermite, which is what WGSL's
/// `smoothstep` is -- so a term written here and a term written in the
/// shader mean one curve and not two that nearly agree.
#[inline]
fn ramp(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How high a column counts as, for cooling, in blocks above the sea.
///
/// **The first twenty-two blocks at full rate, the rest at half.** The
/// relief was made two and a half times taller when the world went to
/// 256 blocks, and one lapse rate cannot serve both ends of that:
///
/// * Kept at full rate everywhere, a hillside forty blocks up was as cold
///   as a peak used to be. Measured: snowy peaks went from four or five
///   per cent of the land to ten or fifteen, and tundra crept down every
///   slope.
/// * Halved everywhere, the lowlands warmed by a hair -- a degree at five
///   blocks above the sea -- and that was enough to make a bare midwinter
///   night in the open survivable, which is the one claim the whole
///   climate model rests on (`climate::tests`, the midwinter night).
///
/// So the lowland keeps the rate every lowland rule was tuned against,
/// and the new height above it cools over the new height. One function,
/// read by both `cooled_by_altitude` (the air a player feels and the
/// colour of the leaves) and `surface_temperature` (which biome it is),
/// because the two disagreeing is how a snowy peak grows green leaves.
///
/// **And the high part is stretched with the relief** (`stretch`,
/// `WorldGen::lapse_stretch`): the same argument a second time. A
/// planet's ranges stood half again as tall when the world went to 384
/// blocks, and at the old rate the new height would all have been snow --
/// measured on the first range photographed, white from forty-seven
/// blocks over the sea to a summit at a hundred and ninety-seven. Cooled
/// over the height it now has, a range is as much forest, rock and snow,
/// in the same order, as it was. One is the old curve to the bit: a
/// division by one is exact.
#[inline]
pub fn felt_altitude(above_sea: i32, stretch: f64) -> f64 {
    const LOWLAND: i32 = 22;
    let above = above_sea.max(0);
    let low = above.min(LOWLAND) as f64;
    let high = (above - LOWLAND).max(0) as f64;
    low + high * 0.5 / stretch
}

/// One loose stone per this many columns, everywhere.
///
/// Sparse on purpose. These are drawn as a single quad each and land in
/// the same pass as the grass, so they are cheap -- but "cheap" times
/// "every column of the world" is not, and a ground so littered that
/// you cannot see it is worse than a bare one.
const PEBBLE_SPACING: u32 = 26;

/// One rusty stone per this many columns of riverbank, and per this
/// many of bog. Nowhere else.
///
/// **Bog iron is where the water is**, and that is the whole of why it
/// is worth having: iron dissolved out of the uplands comes down the
/// rivers and drops out of the water where it slows or stands -- on the
/// bank, and in the peat -- so a people without a mine found their iron
/// by walking the margins of water and turning over stones. Twelve of
/// them make a bloom (see `crafting`, "iron dust" and "bog iron bloom"),
/// and at twenty columns apart a bloom is a few hundred metres of bank;
/// a bog is thicker with it, and wetter to walk. That distance is the
/// price the player asked for, and a spacing that made it a stroll would
/// make the ore vein under the hills pointless. See
/// `types::BLOCK_RUSTY_STONE`.
const RUSTY_STONE_SPACING_ON_A_BANK: u32 = 20;
const RUSTY_STONE_SPACING_IN_A_BOG: u32 = 12;

/// One pebble of stream tin to this many dry bank columns, inside tin
/// country and nowhere else.
///
/// Thicker than bog iron on the same bank, and still a walk: tin country is
/// a sixth of the map and its rivers a sliver of that, so a find is a
/// district found and a river followed, not a pebble noticed. A pour of
/// bronze wants one tin ingot, which is two of these (`crafting`, "tin
/// ingot") -- enough that an afternoon on a tin river is a season of bronze,
/// which is what a rare metal a little of goes a long way with should feel
/// like.
const STREAM_TIN_SPACING: u32 = 16;

/// One piece of float to this many columns over a lode near the top of the
/// rock (`lode::float_of`). Six: a lode is five to eight columns across, so
/// one lies over nearly every lode and a few over a big one -- enough to be
/// found by a player who looks down, not so many that the ground over a
/// lode is a green carpet that needs no looking at all.
const FLOAT_SPACING: u32 = 6;

/// How far below the foot of copper country a riverbank still gets its
/// malachite: the valley floor a copper hill drains into. Twelve blocks of
/// fall, which on a planet's relief is the bottom of the slope and not the
/// coastal plain.
const FLOAT_DOWNSTREAM: i32 = 12;

/// How far from the water's edge a riverbank reaches, in columns.
///
/// Two, because the strip of dry ground beside a channel is what a
/// stone washes up on and one column of it is a line, not a bank: at
/// twenty columns apart a one-wide strip round a chunk of river held two
/// stones, and a player walking that bank would not have believed the
/// iron was there at all.
const BANK_WIDTH: i32 = 2;

// The two claims the bog iron rests on, checked when the crate is
// built rather than by a test, because both are about constants and a
// test of a constant is a test that can only ever fail once: the bog is
// the richer ground (twelve against twenty), and a bank is a strip and
// not a line -- one column wide it held two stones a chunk, and a player
// walking that bank would not have believed the iron was there at all.
const _: () = {
    assert!(RUSTY_STONE_SPACING_IN_A_BOG < RUSTY_STONE_SPACING_ON_A_BANK);
    assert!(BANK_WIDTH >= 2);
};


/// How far below sea level a river cuts its bed.
const RIVER_DEPTH: i32 = 2;
/// Half-width of a river channel, in blocks, banks included.
const RIVER_HALF_WIDTH: f64 = 7.0;
/// How far apart the samples that estimate the river field's slope are.
/// Wide enough not to measure the noise's own texture, narrow enough to
/// still be local.
const RIVER_GRADIENT_STEP: f64 = 12.0;

/// Over the sea's level, in blocks: the ground a river is cut into at none
/// of its depth at the first, and all of it from the second -- every older
/// world's, and a planet's.
///
/// **A planet's river is cut down through the strand to the sea.** The
/// older fade starts half a block over the water, and ground under that
/// rounds to the sea's own level -- dry by a block -- so a river crossing a
/// flat at the water's edge, and every river's last few blocks where the
/// fade had left a cut too shallow to hold water, came out against a sill of
/// sand or rock between its channel and the sea. Measured
/// (`probe_a_planets_river_mouths`, four seeds a size): 6 mouths shut in 206,
/// by a sill a block or so over the water and three to a hundred and twenty
/// blocks long. Started a block and
/// a half under the water and full by two over it, the cut takes the
/// channel's middle under the sea's level all the way out, and the mouth is
/// open water.
///
/// The older worlds keep theirs: their ground is held to the block
/// (`an_old_worlds_new_chunks_are_the_old_generators_to_the_block`, and the
/// landforms' own prints).
const RIVER_SHORE: (f64, f64) = (0.5, 4.0);
const PLANET_RIVER_SHORE: (f64, f64) = (-1.5, 2.0);

/// Side of the square each lake site is drawn in, in blocks.
///
/// Lakes are placed on a jittered grid rather than found with a noise
/// field, and the reason is the water: a lake has to be a *closed
/// basin* -- see `Lake` -- and proving a basin closed means knowing the
/// height of every column on its rim. That is a question about one
/// whole lake, so a lake has to *be* one thing with an identity, and a
/// grid cell is the cheapest identity there is. A noise threshold gives
/// blobs of arbitrary shape and size with no centre to ask about.
///
/// Forty-eight rather than sixty-four because most cells are refused
/// (see `lake_site`): the sea, the hills, a river through the rim, and
/// the ground too steep to hold water all say no, and at sixty-four a
/// lake was something a player heard about rather than walked past.
const LAKE_CELL: i32 = 48;
/// The widest a lake bed reaches from its centre, and the most it is
/// dug below its rim. Both bound the jitter: a lake and the ring of
/// rim around it must fit inside its own cell so that no column ever
/// has to ask two cells which lake it belongs to.
const LAKE_MAX_RADIUS: i32 = 6;
const LAKE_MAX_DEPTH: i32 = 4;
/// The lowest a lake's surface may lie. Five over the sea rather than
/// three so the bed of the deepest lake is still a block above the
/// waterline -- a bed at sea level would be classified as a shore by
/// `biome_from`, and a lake floor of beach sand in a wood is exactly
/// the kind of seam a player notices.
const LAKE_MIN_WATER: i32 = SEA_LEVEL + 5;
/// How much the rim of a lake may vary in height and still hold one.
/// The rim's lowest column sets the water; the highest is a bank this
/// many blocks over it. Past that the ground is a slope, and a slope
/// does not hold a lake -- it holds a stream, which this is not.
const LAKE_MAX_RIM_SPREAD: i32 = 3;

/// How far a lake's shore wanders in and out of its nominal radius, in
/// blocks. See `WorldGen::lake_reach2`.
const LAKE_WOBBLE: f64 = 1.8;

/// One boulder cluster per this many columns that qualify for one.
///
/// Sparse: a boulder is a *solid block* on the surface, which is what
/// separates it from a pebble, and a hillside paved with them is a
/// hillside nobody can walk up. See `place_boulders`.
const BOULDER_SPACING: u32 = 34;
/// ...and on the rock of a planet's rocky shore (`coasts`), three times as
/// thick: the boulders the sea has had off the cliff and rolled about on the
/// platform -- a boulder field, which is what the foot of a cliffed coast is,
/// and still well short of paving it.
const SHORE_BOULDER_SPACING: u32 = 11;
/// ...and on a planet's land, three times as sparse
/// (`WorldGen::boulder_ground_here`): "в генерации слишком частые
/// булыжники". A cluster of two to five blocks every thirty-four columns of
/// a bank was a rock in every view of hill country, and a rock in every view
/// is not something to steer by; one in a hundred and ten is a thing seen
/// and walked to.
const PLANET_BOULDER_SPACING: u32 = 110;
/// How far from its root a boulder cluster reaches. Bounded by
/// `FEATURE_MARGIN` like everything else that writes over a border.
const BOULDER_REACH: i32 = 1;
/// How much higher than a column its neighbour two blocks over has to
/// be for the column to count as the foot of a cliff. Three is the
/// bench height (see `height_at`), so this is "a bench face stands
/// over this ground" and not "the ground is a bit uneven".
const CLIFF_STEP: i32 = 3;
/// Threshold on the deposit field below which the foot of a cliff is
/// scree rather than soil. Well above `GRAVEL_DEPOSIT`, because a
/// cliff foot is *where* rubble collects and most of them should have
/// some; still below `CLAY_DEPOSIT`, so scree and clay never meet.
const SCREE_DEPOSIT: f64 = -0.02;

/// Solid rock nobody can fall through, and the floor caves may not reach.
const BEDROCK_TOP: i32 = 2;

/// The tops of the three beds under the grey stone, as heights above the
/// bedrock. See `WorldGen::bedded_rock`.
///
/// **Fourteen layers apart**, and the spacing is the point: a bed thinner
/// than a chamber is tall would be a stripe in one wall rather than a floor
/// a player stands on, and one much thicker would put the whole of most
/// caves in a single rock again. Fourteen is two or three chambers, so a
/// gallery driven along one level stays in its rock and a shaft crosses them
/// all.
const BED_LIMESTONE: i32 = SEA_LEVEL - 14;
const BED_SANDSTONE: i32 = SEA_LEVEL - 28;
const BED_GRANITE: i32 = SEA_LEVEL - 42;
/// The lowest a boundary can be laid: the basin's dip and the bed's own
/// swing both at their fullest (`Beds::at`).
const _: () = assert!(BED_GRANITE - 6 > BEDROCK_TOP);

/// Where each bed of the deep rock ends in one column: the top of the granite
/// basement, of the sandstone over it and of the limestone over that. See
/// `WorldGen::bedded_rock`.
///
/// Worked out once for the column rather than at every cell of it: the rock
/// loop is the hottest in the generator, and three comparisons against three
/// numbers already in a register is less work than the arithmetic that used
/// to run per cell.
#[derive(Clone, Copy, Debug)]
struct Beds {
    granite: i32,
    sandstone: i32,
    limestone: i32,
    /// The parting of clay lying on the sandstone, floor and roof, as a
    /// half-open band: `clay_from..clay_to`. Empty in most columns, and
    /// empty in every column of an older scale. See [`CLAY_LENS_MAX`].
    ///
    /// Held as two numbers beside the three boundaries rather than as an
    /// `Option<Range>` because it is read in the same loop and by the same
    /// kind of comparison: `y >= clay_from` is one test that is false the
    /// moment the column has no lens, where an `Option` would be a branch
    /// on a tag before the same two comparisons.
    clay_from: i32,
    clay_to: i32,
}

impl Beds {
    /// A column with no beds in it at all: an older scale's, where the deep
    /// rock is the grey stone it always was (`Scale`).
    const NONE: Self =
        Self { granite: i32::MIN, sandstone: i32::MIN, limestone: i32::MIN, clay_from: i32::MAX, clay_to: i32::MIN };

    /// The three boundaries of a column whose granite line is `granite_from`
    /// and whose bed field reads `swell`.
    ///
    /// **The whole basin dips together** with the granite line, halved so no
    /// two boundaries cross on that account alone -- a player who finds the
    /// granite low here finds the limestone low too, which is what one basin
    /// means. **Each boundary then swells on its own**, and the two
    /// boundaries of a bed take the field opposite ways, so a bed that is
    /// thick here is thin a cave's length away instead of every bed being
    /// thick together. See `WorldGen::bedded_rock` for the measurements and
    /// for why it is one field and not three.
    ///
    /// **Four layers and three, and the size is not free.** The beds are
    /// fourteen apart (`BED_LIMESTONE`), so the middle of each is seven from
    /// either boundary, and
    /// `a_shaft_driven_down_passes_stone_then_limestone_then_sandstone_then_granite`
    /// asks that the middle of a bed is still that bed nearly everywhere: a
    /// swing of four plus the basin's three is seven, which reaches that
    /// middle only where the two fields are at their fullest together and at
    /// odds -- a column in some hundreds. A swing of six would put the
    /// middle of the sandstone in the granite over whole districts, and a
    /// bed that is missing is a bed that teaches nothing. Measured
    /// (`probe_beds`): the sandstone runs 8 to 20 layers and the limestone
    /// 7 to 20, where both were 14 in every column of every world.
    fn at(granite_from: i32, swell: f64, lens: f64) -> Self {
        // The line wanders by `swing(6.0)` about `SEA_LEVEL + 55`
        // (`WorldGen::stratum`); halved, so the basin dips by up to three
        // layers.
        let dip = (granite_from - SEA_LEVEL - 55) / 2;
        let swing = |layers: f64| (swell * layers).round().clamp(-layers, layers) as i32;
        let sandstone = BED_SANDSTONE + dip - swing(3.0);
        // The clay hangs *under* the boundary, in the top of the sandstone,
        // so a shaft sunk from above passes limestone, then clay, then the
        // sandstone the clay was laid on. That order is the readable one: the
        // player is told what they have found by the rock they were already
        // in, and the clay is the floor of the bed rather than a stripe
        // somewhere in the middle of one.
        //
        // **It does not eat the whole sandstone.** `CLAY_LENS_MAX` is three
        // and the thinnest the sandstone gets is eight (`Beds::at`'s note),
        // so there is always sandstone under the parting -- a bed with
        // nothing under it reads as the bed *being* clay, and then the
        // lens has taught the player nothing about where to dig.
        let thickness = if lens > CLAY_LENS_EDGE {
            (1 + ((lens - CLAY_LENS_EDGE) * CLAY_LENS_SWELL) as i32).min(CLAY_LENS_MAX)
        } else {
            0
        };
        Self {
            granite: BED_GRANITE + dip + swing(3.0),
            sandstone,
            limestone: BED_LIMESTONE + dip + swing(4.0),
            clay_from: if thickness > 0 { sandstone - thickness } else { i32::MAX },
            clay_to: if thickness > 0 { sandstone } else { i32::MIN },
        }
    }
}

/// How many blocks make one degree of latitude: a block is a metre, and a
/// degree along a meridian is a hundred and eleven kilometres.
///
/// **The planet is life-sized, and that is a decision about where a
/// player lives rather than about how far they walk.** The climate used to
/// be a sine twenty thousand blocks long -- ten kilometres from the equator
/// to the pole, a compromise stated as one: long enough that a band was a
/// region, short enough that "go north until it is cold" was an evening's
/// plan. The player asked for the equator at the scale of the real world,
/// and three ways of having it were weighed:
///
/// * *The same world with every distance multiplied, and the player put
///   down wherever their climate is.* **Rejected on a number nothing in the
///   game can move**: a player's position is an `f32`, and five million
///   blocks from the origin an `f32` steps in half-blocks. The physics would
///   walk on a grid, the camera would shake, and a temperate country five
///   thousand kilometres out would be a place nobody can stand in.
/// * *No latitude at all*, the temperature one noise field again. Rejected
///   for what latitude was put in for: a desert beside a tundra, and a
///   world with no answer to "where is it warm".
/// * **A real-sized globe, with each world laid on it (chosen).** A world
///   is a patch of the planet a few hundred kilometres across -- more than
///   anybody walks -- and *where* on the planet that patch lies is chosen
///   when the world is made (`Zone`). The origin is at that latitude, so the
///   player stands where an `f32` is exact and on the climate they asked for.
///
/// What it costs, said plainly: **nobody walks from one climate zone into
/// another any more.** A degree is a hundred and eleven kilometres; at
/// forty-five north the latitude term moves by about a fiftieth of its range
/// per degree, and a day's walk changes nothing a thermometer could read.
/// Two things carry what the long walk used to. The weather half of the
/// temperature and the rainfall still turn a temperate country into oak,
/// birch, meadow, marsh, lake and the odd warm dry pocket every few
/// kilometres (`one_temperate_country_still_holds_several_kinds_of_ground`).
/// And the zone is now the first question a world asks, because it is the
/// one question nobody can answer later with their feet.
///
/// The degrees on the panel stay honest all the same: +z is still north, a
/// hundred and eleven thousand blocks of it is a degree, and the globe folds
/// over the poles (`WorldGen::degrees_north`).
///
/// ## What the first version of this got wrong, and how it was fixed
///
/// The list above laid *a world of its own* at each latitude, and the noise
/// fields were read at the world's own z. So two worlds of one seed in two
/// zones were the same hills and the same coastline with a different climate
/// painted over them -- the player's words were "the choice changes the
/// world, not where I wake up". A seed has to be one planet.
///
/// It is one now, and nothing about the paragraphs above changed: the fix is
/// that a world's own z is measured **from where the world sits on the
/// planet** (`PLANET_ORIGIN_DEGREES`, `WorldGen::on_planet`). The generator
/// reads the planet's fields at the planet's coordinates; the player's
/// coordinates stay near zero, which is the whole reason the first item on
/// the list was rejected.
pub const BLOCKS_PER_DEGREE: f64 = 111_320.0;

/// The latitude of the planet's own row zero, degrees north: where a world
/// whose origin sits at the planet's origin stands.
///
/// **Forty-five, and not the equator, for two reasons that happen to agree.**
///
/// The first is arithmetic. A world's own coordinates are measured from where
/// it sits on the planet precisely so an `f32` stays exact, and the planet's
/// origin is the one place where a world's z and the planet's z are the same
/// number. Put it on the equator and the temperate zone -- the one every
/// threshold in this file was tuned in, and the one a test world is -- would
/// be laid five million blocks out in planet coordinates, which is a number
/// the generator can carry but the *diagnostics* cannot read at a glance.
///
/// The second is history, and it is the one that matters to a save. Forty-
/// five is where every world made before the zones existed was laid, and
/// where every temperate world is laid now. At forty-five the offset is
/// exactly zero, so a temperate world's columns are read at exactly the
/// coordinates they were read at before any of this -- **every world already
/// on a disk is the same world, block for block**, and there is no recorded
/// flag to get wrong, because zero is not a special case of anything.
///
/// See `the_planets_origin_is_where_every_old_world_was_laid`.
pub const PLANET_ORIGIN_DEGREES: i32 = 45;

/// Where a world laid at `degrees` north has its row zero, in blocks north
/// of the planet's row zero.
///
/// **Rounded to a whole chunk**, and that is not tidiness. A world is only
/// ever compared with the planet a chunk at a time -- the test that says two
/// zones of one seed are two places on one globe generates a chunk in each
/// and holds them up against each other -- and a whole-chunk offset is what
/// makes that comparison exact rather than approximate. The price is up to
/// eight blocks of latitude, which is seven hundred-thousandths of a degree:
/// nothing any field in this file can resolve.
///
/// `f64` throughout and `i32` at the end: thirty-seven degrees is four
/// million blocks, which is a sixth of what an `i32` holds, and the product
/// is formed before anything rounds.
pub fn planet_origin_z(degrees: i32) -> i32 {
    let blocks = planet_row(f64::from(degrees)) as f64;
    (blocks / crate::types::CHUNK_SIZE_Z as f64).round() as i32 * crate::types::CHUNK_SIZE_Z as i32
}

/// Which row of the planet a latitude is, in blocks north of the planet's
/// own row zero.
///
/// The same arithmetic as `planet_origin_z` without the rounding, because
/// *a world* has to begin on a chunk boundary and *a row* does not. Asked
/// by the tests that walk the globe: rounding a row would make forty-five
/// degrees north and forty-five south a few blocks unequal, and the tests
/// that hold the two sides of the equator together are exact ones.
pub fn planet_row(degrees: f64) -> i32 {
    ((degrees - f64::from(PLANET_ORIGIN_DEGREES)) * BLOCKS_PER_DEGREE) as i32
}

/// How warm each latitude is: the latitude half of the temperature, +1 on
/// the equator and -1 on a pole, at anchors in degrees with straight lines
/// between them. See `WorldGen::latitude`.
///
/// **Read off the Earth's bands rather than off a formula**, because what a
/// player expects of a latitude is the Earth's. Two anchors carry the
/// weight, and both are where one of the two climate lines `land_biome`
/// splits on is crossed by the latitude alone:
///
/// * **`HOT` at about thirty-five degrees**: south of it savanna and
///   desert, north of it temperate country -- the edge of the Sahara against
///   the Mediterranean.
/// * **`FREEZING` at about fifty-eight**: north of it the taiga -- the
///   southern edge of the boreal forest.
///
/// Forty-five, the temperate zone's origin, sits at -0.10 of temperature:
/// inside the band with room either side for the few hundredths a hill takes
/// off a spawn column (measured -0.02 to -0.18 below the base over three
/// hundred seeds), so a temperate world wakes its player in temperate country.
///
/// Rejected: `cos(2 * latitude)`, which is the old sine with degrees for its
/// argument. It puts the hot line at forty-two degrees and the freezing line
/// at sixty-five -- a savanna at Rome and oak woods at Arkhangelsk.
const WARMTH_BY_LATITUDE: [(f64, f64); 10] = [
    (0.0, 0.95),
    (12.0, 0.92),
    (22.0, 0.75),
    (30.0, 0.40),
    (36.0, 0.05),
    (45.0, -0.15),
    (52.0, -0.40),
    (58.0, -0.66),
    (66.0, -0.85),
    (90.0, -1.0),
];

/// How much wetter or drier each latitude is than the rainfall noise says,
/// added to the humidity. See `WorldGen::humidity`.
///
/// **The planet's three rain belts**, because that is where the Earth's
/// deserts are and a latitude without them puts the Sahara in the Congo: wet
/// on the equator, where the trade winds meet and rise; dry at twenty to
/// thirty degrees, where the same air comes down again -- the belt every
/// great hot desert lies in; wet again in the westerlies of the middle
/// latitudes; and dry over the poles, which are deserts under the ice.
///
/// **Zero at forty-five**, deliberately: every temperate threshold in
/// `land_biome` -- forest, meadow, marsh, dead wood -- was measured with no
/// such term, and the temperate zone keeps the rainfall they were tuned on.
const RAIN_BY_LATITUDE: [(f64, f64); 11] = [
    (0.0, 0.25),
    (8.0, 0.18),
    (15.0, 0.0),
    (22.0, -0.25),
    (28.0, -0.30),
    (35.0, -0.10),
    (45.0, 0.0),
    (55.0, 0.06),
    (65.0, 0.0),
    (75.0, -0.15),
    (90.0, -0.25),
];

/// A profile read at a latitude: straight lines between the anchors, and the
/// end values past either end.
fn along_latitude(profile: &[(f64, f64)], degrees: f64) -> f64 {
    let degrees = degrees.abs();
    for pair in profile.windows(2) {
        let ((from, a), (to, b)) = (pair[0], pair[1]);
        if degrees <= to {
            let t = ((degrees - from) / (to - from)).clamp(0.0, 1.0);
            return a + (b - a) * t;
        }
    }
    profile.last().map_or(0.0, |&(_, value)| value)
}

/// How warm a coast or a sea has to be to be tropical: palms on its beaches,
/// and a reef in its shallows. On `WorldGen::warmth`'s scale.
///
/// **0.3, which the latitude alone reaches at about twenty-nine degrees** --
/// where coconut palms stop on the Earth -- so the tropics and the dry belt
/// have tropical coasts, and a temperate world has one only in a warm pocket
/// the weather made, which is rare enough to be a find. Shared, so a reef and
/// the palm on the beach above it cannot disagree about which sea is warm.
pub const TROPICAL: f64 = 0.3;

// ---- palms ----

/// How far a palm's fronds run out from the top of its trunk, in columns.
///
/// **Public because felling has to clear what the generator planted**:
/// `felling::fell_branches` looks this far round every falling piece of a
/// palm for its crown, and a number kept in two places is two numbers.
pub const PALM_FROND_REACH: i32 = 3;

/// How far a palm reaches from the column it is rooted in: a trunk that
/// steps sideways twice on its way up, and a crown `PALM_FROND_REACH` round
/// the top of it. Inside `OLD_TREE_REACH`, which the assertion under it
/// holds, for `ACACIA_REACH`'s reason: a palm clipped at a chunk seam is a
/// crown with one straight side on an open beach, where nothing hides it.
const PALM_REACH: i32 = 2 + PALM_FROND_REACH;
const _: () = assert!(PALM_REACH <= OLD_TREE_REACH);

/// The shortest and tallest palm trunk, in pieces.
const PALM_SHORTEST: i32 = 6;
const PALM_TALLEST: i32 = 9;

/// One beach column in this many roots a palm, and one column of warm low
/// country by the sea in the other.
///
/// **A beach is where the palms are, and a palm is a thing you can see.**
/// Thirty-seven is a palm every few blocks along a wide beach and a handful
/// along a narrow one: a grove of separate trees, each crown a star of fronds
/// against the sky. The savanna and the desert behind the beach get a palm
/// every hundred and sixty columns of their low coastal ground, so the grove
/// thins out inland instead of stopping at a line.
///
/// Eleven and sixty were tried first and `what_the_climate_looks_like` showed
/// what the arithmetic hid: on a beach thirty wide the crowns ran together
/// into one flat roof of leaves over a colonnade of trunks -- a palm forest,
/// in which not one palm could be seen.
///
/// **Twenty-four and a hundred and four since palms keep a column between
/// them** (`WorldGen::palm_stands`). The roll no longer decides how close
/// crowns come -- nothing the rule lets stand can run together -- only how
/// many palms ask; and at thirty-seven the rule left about a third of what was
/// rolled, a palm a chunk of beach, `palm_neighbours_census` counted.
const PALM_BEACH_SPACING: u32 = 24;
const PALM_COAST_SPACING: u32 = 104;

/// How many rounds a palm asks whether the palms that outrank it stand. See
/// `WorldGen::palm_stands`, which is why it must be odd: after an even number
/// two palms that touch can both be let stand.
const PALM_ROUNDS: u32 = 3;
const _: () = assert!(PALM_ROUNDS % 2 == 1);

// ---- swamps ----

/// The field a swamp's pools are drawn from: how fast it turns over, and
/// where above it a hollow holds water, and holds it deep.
///
/// **Pools between hummocks, not a flooded plain.** A swamp was a meadow
/// with low trees and reeds at the edge of whatever sea was near, and a
/// player walked across one without noticing it. What makes a swamp a
/// swamp is standing water *in* it: small pools and sloughs, ground a boot
/// sinks into round them, and here and there a hole deeper than a man. The
/// field turns over every ten or eleven blocks so the pools are the size of
/// a room and the hummocks between them the size of a hut. Measured by
/// `rare_places_share` on seeds 1, 7, 1234 and 99 999: pools are 29 to 34 per
/// cent of a temperate world's swamp and 29 to 33 of a tropical one's -- the
/// rest is flat hollow ground the rule refused or hummock. Where the field
/// peaks past `SWAMP_HOLE_THRESHOLD` the pool is two deep. See
/// `WorldGen::swamp_pool` for which ground can hold one.
const SWAMP_POOL_FREQUENCY: f64 = 0.09;
const SWAMP_POOL_THRESHOLD: f64 = 0.08;
const SWAMP_HOLE_THRESHOLD: f64 = 0.42;

/// One flooded swamp column in this many holds a drowned tree: a bare snag
/// standing in the water, grey and branchless.
const SNAG_SPACING: u32 = 23;

/// One still pool cell in a swamp in this many carries a lily pad.
const LILY_SPACING: u32 = 5;

/// How big a burnt wood is: the frequency of the field `WorldGen::burnt`
/// reads. One turn of it is about two hundred and fifty blocks, so a scar is
/// a clearing a player crosses in a minute or two -- a place, and never a
/// region.
const DEAD_WOOD_FREQUENCY: f64 = 0.004;

/// **How a planet's biome borders are blended** (`WorldGen::land_biome`):
/// the wobble turns over in about fourteen blocks -- a tongue of one country
/// is a stand or a glade, not a column -- and moves each field by as much as
/// it changes over twenty to forty blocks where it is steepest, so the band
/// two countries share is a few dozen blocks deep. Humidity's field turns
/// over in kilometres (`RAINFALL_NOISE_FREQUENCY`) and the landform's
/// plain and hill in hundreds of blocks, hence the three sizes.
const BLEND_FREQUENCY: f64 = 0.07;
const BLEND_HUMIDITY: f64 = 0.06;
const BLEND_TEMPERATURE: f64 = 0.04;
const BLEND_LANDFORM: f64 = 0.2;

/// Whether a planet's biome borders are blended: true unless
/// **`PRIMITIVE_BIOME_BLEND=0`**, read once for the life of the process --
/// `ranges::reworked`'s kind of hook, so a before-and-after is one binary.
fn biome_blend() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| !std::env::var("PRIMITIVE_BIOME_BLEND").is_ok_and(|v| v.trim() == "0"))
}

/// ...and how much of the dry band burned: the field above this is a burnt
/// wood. See `a_dead_forest_is_a_rare_patch_and_not_a_region` for the shares
/// it was measured to.
const DEAD_WOOD_THRESHOLD: f64 = 0.60;

/// How much of the temperature is latitude and how much is weather.
///
/// Two thirds. At real scale the latitude term is one number across a
/// whole world (see `BLOCKS_PER_DEGREE`), so this is how much of a world's
/// temperature its zone decides, and the other third is how far the weather
/// may move a country away from it: far enough that a temperate world has
/// cool birch hollows and the odd warm dry pocket, never so far that a
/// temperate world grows a taiga in its lowlands.
const LATITUDE_WEIGHT: f64 = 0.66;

/// How much drier the deep interior of a continent is than its shore.
///
/// A third of the humidity range. That is enough to put the deserts
/// inland and keep the forests near the water without making every
/// coast a rainforest: a shore in the cold band is still taiga, because
/// temperature decides *which* wet biome and this only decides how wet.
const CONTINENTALITY: f64 = 0.45;

/// How fast the *weather* half of the temperature field turns over --
/// the part latitude does not decide.
///
/// **This is the number "the taiga is five hundred metres from the
/// desert" was about.** Latitude was already right: two thirds of the
/// temperature is a cosine twenty thousand blocks long, and no amount
/// of it puts a pole beside an equator. The other third was fractal
/// noise at 0.0014, whose first octave turns over every seven hundred
/// blocks -- so a third of the whole temperature range could be spent
/// and recovered inside a morning's walk, and that third is more than
/// the gap between a taiga and a savanna.
///
/// ## How it was measured
///
/// `how_big_a_climate_zone_is` walks twelve straight lines of twelve
/// kilometres in each direction, samples every fourth block, and
/// classifies each sample twice: once by *band* -- cold, temperate,
/// hot, the three `land_biome` splits temperature into -- and once by
/// the biome a flat lowland column would be. Both are asked at one
/// fixed height eight above the sea, over the four the marsh rules
/// want and under the twenty-two the mountain rules want, so what
/// comes back is the climate and not the relief. The reported size is
/// the mean length of an unbroken run, taken in the *worse* of the two
/// directions; the approach distance is the shortest gap along any one
/// line between a sample of one biome and a sample of the other, which
/// is the player's complaint stated as a number.
///
/// Three seeds (1337, 7, 99), before and after:
///
/// ```text
///                         band       climate biome   country   taiga->desert
/// 0.0014/0.0019, 2 oct    1800..1846   293..318      94..98      856..1348
/// 0.00013/0.0004, 3 oct   4000         649..716     101..107     1796..2588
/// ```
///
/// So a climate band went from under two kilometres to four, and the
/// nearest a taiga now comes to a desert is one and eight tenths of a
/// kilometre where it used to be eight hundred and fifty blocks. The
/// `country` column is the check on the other half of the ask -- see
/// `country_size` -- and it barely moved: the ground under a walking
/// player still changes every hundred blocks, because rivers, lakes,
/// shorelines and hills were never what was too small.
///
/// ## Why three octaves and not one
///
/// The first octave is seven and a half thousand blocks across and
/// carries four sevenths of the field: that is the *province*, and it
/// is what makes a band kilometres wide. The third is nineteen hundred
/// blocks across and carries one seventh, which after the 0.34 weather
/// weight is five hundredths of the temperature range -- enough to bend
/// a boundary and put a cool hollow in a warm country, nowhere near
/// enough to move a column across a band. One octave would draw every
/// climate boundary as a smooth circle, which is the shape a single
/// Perlin lobe has and nothing on a map does.
const CLIMATE_NOISE_FREQUENCY: f64 = 0.00013;

/// The same for rainfall, and three times finer on purpose: rain is
/// the more local of the two on a real map, and inside one climate it
/// is the whole of what tells a forest from a meadow.
///
/// **It is deliberately the one climate field left with a fast term in
/// it**, because something has to carry the variety the temperature
/// field no longer can. Two things do. Its own third octave is sixteen
/// hundred blocks across; and `CONTINENTALITY` mixes in the continent
/// field, which turns over every six hundred blocks because it *is*
/// the coastline. Neither can move a column between climate bands --
/// only temperature does that, and temperature is now smooth over
/// kilometres -- so a wet coast a few hundred blocks from a dry
/// interior is allowed, and a taiga a few hundred blocks from a desert
/// is not. Distance from the sea is a reason for dry ground the way
/// altitude is a reason for cold ground, and a boundary the player can
/// see the cause of was never the complaint.
const RAINFALL_NOISE_FREQUENCY: f64 = 0.00040;

/// How many octaves both climate fields are summed over. See
/// `CLIMATE_NOISE_FREQUENCY` for why it is three rather than one or
/// two.
const CLIMATE_NOISE_OCTAVES: u32 = 3;

/// How cold the climate has to be for standing water to freeze.
///
/// The same number the biome classifier calls cold -- see `land_biome`,
/// where it is the line between temperate country and tundra or taiga.
/// One threshold rather than two, so a frozen surface and the snow on
/// the bank beside it always arrive together.
///
/// `land_biome` used to spell it out as a literal instead of reading it
/// from here, which is the shape of bug this crate exists to prevent:
/// two copies of one line, agreeing right up until somebody retunes one.
/// See `CLIMATE_FREEZING` for the third place the same line is needed
/// and the one place it went wrong.
const FREEZING: f64 = -0.42;

/// How warm the climate has to be for the country to be hot: savanna,
/// or desert where it is dry. See `land_biome` for why 0.07.
///
/// Named for the reason `FREEZING` is. The climate tests classify their
/// transects into cold, temperate and hot with the same two lines
/// `land_biome` draws, and that classifier carried its own literal hot
/// line, 0.14, under a comment saying it read the number from
/// `land_biome` -- which had since moved it to 0.07 when the savanna was
/// widened. The band tests went on measuring a hot band the map no
/// longer had.
const HOT: f64 = 0.07;

/// How dry hot country has to be to be desert rather than savanna. See
/// `land_biome`, which draws the line, for why it is this dry and not
/// drier; named here so `CLIMATE_DRY` can be derived from it rather than
/// copied, which is the mistake `CLIMATE_FREEZING` records.
const DESERT_HUMIDITY: f64 = -0.22;

/// How wet country has to be to close into wood, bog or marsh.
///
/// One line asked three times by `land_biome` -- a bog is a wet cold
/// hollow, a steppe is a plain that is not this wet, a forest is temperate
/// country that is -- and the comment there says so outright. Named for
/// `DESERT_HUMIDITY`'s reason.
const WET: f64 = 0.10;

// ---- the sea floor ----
//
// What grows under the sea is decided by the two things a diver can feel:
// how warm the water is and how deep. Both thresholds are written against
// the land's (`HOT`, `FREEZING`) rather than as numbers of their own, so a
// reef lies off a savanna coast and kelp off a birch wood without a second
// climate to keep in step with the first. See `WorldGen::place_seabed`.

/// Warm enough for a reef: a tenth past the line where the land beside it
/// turns to savanna. On `HOT` itself a reef would reach up every temperate
/// coast that happened to have a warm year in its noise.
const REEF_WARMTH: f64 = HOT + 0.1;
/// How deep a reef grows: from the first water a coral can stand under
/// without drying at low tide, to the depth past which the light it lives
/// on is gone.
///
/// **Six, and the light model is the reason, not a guess about corals.**
/// It was twelve, and photographed through the real shader
/// (`renderer::what_the_sea_floor_looks_like`) every coral in the picture
/// was a black cut-out: the colour a reef exists to show was down where
/// nothing could see it. A real reef is a shallows thing too. Skylight
/// falls two levels per block of water now (`light_opacity` of water is
/// one, and a step costs one more -- it was three a block, and a reef at
/// six was lit by the ambient floor alone even here), so the floor under
/// six blocks of sea keeps three and a coral standing on it more.
const REEF_DEPTHS: std::ops::RangeInclusive<i32> = 3..=6;
/// Kelp grows in cool and temperate seas: up to the line the land turns hot,
/// and down under the ice -- a kelp forest is a cold-water thing, and the
/// arctic has them.
const KELP_WARMEST: f64 = HOT;
const KELP_COLDEST: f64 = FREEZING - 0.25;
/// From five blocks, so a stem is at least two tall with water over it, to
/// the open ocean floor.
const KELP_DEPTHS: std::ops::RangeInclusive<i32> = 5..=30;
/// The tallest stem, in blocks. A forest in forty metres of water reaching
/// thirty-nine of them to the surface is a wall; one that stops twenty up
/// leaves the upper sea for the fish.
const KELP_TALLEST: i32 = 20;
/// Seagrass wants light and warmth: the shallows, anywhere not cold.
const SEAGRASS_COLDEST: f64 = FREEZING + 0.2;
const SEAGRASS_DEPTHS: std::ops::RangeInclusive<i32> = 2..=6;
/// **How deep the tidal shallows go**: one to three blocks of water, which is
/// the band a standing player's head is out of.
///
/// That is the whole reason the number is three and not six. A mussel bed is
/// the one larder in this game that can be worked *without swimming* -- wade
/// out, pull the mussels off the rock, wade back -- and the moment the water
/// is over a player's head it is a dive, with a breath to watch, which is
/// what the cod and the kelp are for. See `crate::shore`.
const MUSSEL_DEPTHS: std::ops::RangeInclusive<i32> = 1..=3;
/// One boulder in the cell of this many blocks a side, at most -- see
/// `WorldGen::sea_boulder`.
const SEA_BOULDER_GRID: i32 = 9;
/// How much soil sits over the stone on a normal surface.
const DIRT_DEPTH: i32 = 4;
/// The highest a column is allowed to reach. Two below the ceiling, so a
/// tree rooted at the limit still has somewhere to put its canopy.
///
/// A planet's limit. Every older world keeps [`FORMER_MAX_HEIGHT`]: see
/// `WorldGen::max_height`.
const MAX_HEIGHT: i32 = CHUNK_SIZE_Y as i32 - 8;
/// ...and the limit of every world that is not a planet: the same eight
/// under the top the world had before it was 384 tall
/// (`types::FORMER_WORLD_HEIGHT`).
///
/// **The one place the taller world could have moved an old world's
/// ground**, and so the one place it is told not to. An Earth or
/// landforms mountain belt sums past the old ceiling and was clamped at
/// 248; clamped at 376 instead, those summits would stand up out of
/// ground every save of those worlds has already been regenerated under.
/// The other bounds near the top -- a tree's room, a canopy's cap -- bind
/// only on ground within thirty blocks of this, which the lapse rate has
/// made bare snowy peaks in every world that has them, where no tree,
/// nest, ruin or palm is placed.
const FORMER_MAX_HEIGHT: i32 = crate::types::FORMER_WORLD_HEIGHT as i32 - 8;
const MIN_HEIGHT: i32 = BEDROCK_TOP + 2;

/// The widest canopy any tree has.
const MAX_CANOPY_RADIUS: i32 = 3;

/// The longest a fallen trunk can be.
const MAX_DEADFALL: i32 = 6;

/// **A hollow log is rooted half as often as a sound fallen trunk**
/// (`deadfall_spacing`, times [`HOLLOW_RARER`]), on a roll of its own, so the
/// sound deadfall of every world is where it was.
///
/// Measured, not guessed, and twice. A fifth of the sound trunks turned
/// hollow, the first try, was two cells of hollow log in twenty-eight chunks
/// of oak wood -- a thing nobody would ever meet, because a hollow run lies
/// only on level ground and never within a bole of a tree. A root as often as
/// the sound trunk's was a run in every second chunk: the floor of every wood;
/// a third as often, two in twenty-eight. Half is about one run in four or
/// five chunks
/// (`generated_hollow_logs_rest_on_ground_in_the_wood_they_lie_in_and_never_in_a_tree`
/// prints the count): one a walk through a wood comes across.
const HOLLOW_RARER: u32 = 2;
/// The salt of the hollow log's own roll.
const HOLLOW_SALT: u32 = 0x4011_0C00;

/// The longest run of hollow log: four. A trunk rots through where it lay
/// longest on the ground and breaks there, so what is left hollow is a
/// piece of it, not the whole tree.
const MAX_HOLLOW_RUN: i32 = 4;

/// The furthest an old tree reaches from the column it is rooted in --
/// see `place_old_tree`, which is the only thing in the world wider
/// than a canopy.
///
/// Five, and every block of it is accounted for: the trunk is two
/// columns wide, a branch runs three more out from its far side, and
/// the clump of leaves on the end of that branch is one wider again.
/// `no_part_of_an_old_tree_lands_further_than_the_generator_looks`
/// checks the arithmetic against the code rather than against this
/// comment, because a branch that reaches six is not a bug you can see
/// -- it is a leaf missing from one side of one tree, on the chunk
/// border, where nobody is looking.
///
/// `pub` for felling, which clears an old tree's crown out to it: a crown
/// felled through the ordinary canopy's box left its far side in the air.
pub const OLD_TREE_REACH: i32 = 5;

// ---- savanna ----

/// The furthest an acacia reaches from the column it is rooted in, on
/// either axis: a lean of one column and a plate of radius four round
/// the top of it. See `place_acacia`.
///
/// **Public because felling has to follow the tree the generator
/// planted.** An acacia's crown is not over its root, so the server's
/// `felling` clears a box this wide rather than its own canopy radius,
/// and a number kept in two places is two numbers.
///
/// **No wider than an old tree**, which the assertion under it holds.
/// `place_trees` walks a border `OLD_TREE_REACH` wide and
/// `FEATURE_MARGIN` sizes the column cache from the same number, so an
/// acacia that reached further would be clipped at every chunk seam: a
/// plate with one straight side, in a savanna, where nothing else stands
/// to hide it. Widening the border instead was rejected -- sixteen per
/// cent more columns in every chunk's cache, in every biome, to buy one
/// column of lean in one.
pub const ACACIA_REACH: i32 = 5;

/// One forest tree in this many is a maple. See `place_trees`.
///
/// Five, so a wood of oaks has red crowns standing in it wherever you
/// look and is still, unmistakably, an oak wood: fewer and a maple is an
/// oddity nobody sees, more and it is a second wood the climate never
/// asked for.
const MAPLE_SHARE: u32 = 5;

/// An apple tree's trunk, before a tree of branches' own height is added to
/// it (`branches::BRANCH_TALLER`): five blocks of trunk and a leader to six,
/// under a crown three columns wide each way from the top. An orchard tree:
/// its lowest fruit hangs where a player standing under it reaches, and the
/// rest a short climb up. See `place_trees` for why it is its own size.
const APPLE_TRUNK: i32 = 2;

/// One savanna column in this many roots a tree inside a grove, and one in
/// the other outside one. See `WorldGen::tree_at`.
///
/// Set so the plain as a whole has fewer trees than the even scatter it
/// replaces (one per two hundred and forty columns): about a fifth of the
/// savanna is grove at one tree per seventy columns, and the rest is open
/// grass with a lone tree every two thousand -- one per three hundred and
/// something over the whole, nearly all of them in the stands.
const SAVANNA_GROVE_SPACING: u32 = 70;
const SAVANNA_OPEN_SPACING: u32 = 2000;
/// The deposit field above this is grove. See `WorldGen::savanna_grove`.
const SAVANNA_GROVE_THRESHOLD: f64 = 0.28;
/// Hill country's trees, inside a grove and between them: a grove is a
/// closed stand of broadleaf a few dozen metres across, and the open down
/// between has a tree now and then. Denser inside than the acacias, because
/// an oak's crown is narrower than an acacia's plate and a grove of them
/// that did not close would be a scatter.
const HILL_GROVE_SPACING: u32 = 26;
const HILL_OPEN_SPACING: u32 = 900;
/// A meadow's trees: none at all outside its parkland, and one in this many
/// columns inside it -- a tree standing on its own every twenty blocks or so,
/// the meadow between them open. See `WorldGen::parkland`.
///
/// **"Равнины это просто менее пышные леса… лес везде."** The meadow grew an
/// oak every hundred and forty columns *everywhere*, with a sapling every
/// seventy on top: an even scatter of crowns that from any hill closed into a
/// thin wood to the horizon, and a meadow and a forest differed only in how
/// thick the wood was. A plain is open first. Half of it now has no tree in
/// it at all, and the other half has its trees standing apart, each one a
/// thing to walk to.
const PLAINS_PARKLAND_SPACING: u32 = 360;
/// The deposit field above this is parkland, below it open meadow -- a little
/// under half of every plain is parkland. See `WorldGen::parkland`.
const PLAINS_PARKLAND_THRESHOLD: f64 = 0.06;
/// A planet's taiga roots a fir in this many columns, before `fir_crowded`
/// turns a third of them away: ten, where the plane's is eighteen, and the
/// floor comes out as closed as the eighteen's did (`CLOSED_WOOD`).
const PLANET_TAIGA_SPACING: u32 = 10;
/// How far apart two firs' trunks stand at the least, less one: a fir with
/// another's root within this many columns either way gives way to it. See
/// `WorldGen::fir_crowded`.
const FIR_CLEARANCE: i32 = 1;
/// One lone savanna tree in this many is a baobab. See `WorldGen::old_tree_at`.
const SAVANNA_LONE_BAOBAB_SHARE: u32 = 4;

/// One savanna column of dry ground in this many grows a tuft of dry
/// grass. Sparser than the turf's tall grass (one in three there): a dry
/// patch is where the grass thins out, and one as thick as the green
/// round it would not read as a patch at all.
const DRY_GRASS_SPACING: u32 = 4;

/// **The ground's work, switched off for a measurement** (`ground`'s rock
/// countries, soils, grasses, pinewoods, moss and rubble). A test-only switch
/// so `what_the_ground_costs_a_chunk` compares the generator with and without
/// it in one binary and one sitting, which is the only comparison worth
/// having; outside tests it is a constant `true` and compiles away.
#[cfg(test)]
static GROUND_OFF: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[inline(always)]
fn ground_on() -> bool {
    #[cfg(test)]
    {
        !GROUND_OFF.load(std::sync::atomic::Ordering::Relaxed)
    }
    #[cfg(not(test))]
    {
        true
    }
}

/// One column in this many carries its country's own grass (`ground::GRASSES`)
/// where the ground takes it. Sparse beside the tuft on purpose: a grass that
/// says which country this is has to be found, not waded through.
const COUNTRY_GRASS_SPACING: u32 = 9;
const _: () = assert!(ACACIA_REACH <= OLD_TREE_REACH);

/// How far outside the chunk a feature may be rooted and still reach
/// into it. Everything that writes blocks is considered over the chunk
/// plus this margin, and whatever lands outside the array is dropped --
/// see `place_trees` for why that is the whole cross-chunk story.
///
/// The largest of the three reaches rather than a number of its own:
/// this is what sizes the column cache, and a margin that stopped
/// tracking the widest feature would clip that feature at every chunk
/// border. `ColumnCache::at` clamps out-of-range lookups, so the
/// symptom would not be a panic -- it would be a tree built out of the
/// wrong ground.
const FEATURE_MARGIN: i32 = {
    let widest = if MAX_CANOPY_RADIUS > MAX_DEADFALL {
        MAX_CANOPY_RADIUS
    } else {
        MAX_DEADFALL
    };
    if widest > OLD_TREE_REACH {
        widest
    } else {
        OLD_TREE_REACH
    }
};

/// Which world a seed makes.
///
/// **A world is a generator plus a seed, not a seed alone.** The seed
/// answers "which of these", and this answers "of what". It is carried
/// beside the seed everywhere the seed is -- in the world's metadata
/// file, in the server's settings, and in the handshake -- for exactly
/// the reason the seed is: change it and the same saved edits land on
/// completely different terrain.
///
/// Serialised by name rather than by number, because it is written into
/// a `world.toml` a player can read and edit, and `preset = "test"` says
/// what it is where `preset = 1` does not.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Preset {
    /// The world the game is about: oceans, mountains, rivers, caves -- and
    /// trees built of branches (see `branches`).
    ///
    /// **There was a third preset, `branches`, and it is this one now.** The
    /// branching trees were an experiment behind a world type of their own;
    /// the player asked for them to be the world ("сделай мир с ветками
    /// обычным"), so the ordinary world grows them and the type is gone from
    /// the form. The name stays readable -- a `world.toml` or `settings.toml`
    /// written with `branches` opens as the world it already was -- and an
    /// ordinary world's untouched chunks grow the new trees, which is what a
    /// change to the generator has always done to them.
    #[default]
    #[serde(alias = "branches")]
    Normal,
    /// The flat field with one of everything built on it. See the
    /// `showcase` module for what is in it and why it exists.
    Test,
}

impl Preset {
    /// Every preset, in the order the new-world screen offers them.
    pub const ALL: &'static [Preset] = &[Preset::Normal, Preset::Test];

    /// What `world.toml` and `settings.toml` call it.
    pub fn name(self) -> &'static str {
        match self {
            Preset::Normal => "normal",
            Preset::Test => "test",
        }
    }

    /// Whether trees here are built of branches: every world but the test
    /// field, which builds its own. See `Preset::Normal`.
    pub fn grows_branches(self) -> bool {
        self == Preset::Normal
    }

    /// The preset a configuration file names, or `None` if it names
    /// nothing this build has.
    ///
    /// Case-insensitive: a file is typed by a person.
    pub fn parse(name: &str) -> Option<Preset> {
        // The branching trees' old world type is the ordinary world now.
        if name.eq_ignore_ascii_case("branches") {
            return Some(Preset::Normal);
        }
        Preset::ALL
            .iter()
            .copied()
            .find(|preset| name.eq_ignore_ascii_case(preset.name()))
    }

    /// The next one round, for a screen that steps through them.
    pub fn step(self, delta: i32) -> Preset {
        let count = Preset::ALL.len() as i32;
        let at = Preset::ALL.iter().position(|p| *p == self).unwrap_or(0) as i32;
        Preset::ALL[(((at + delta) % count + count) % count) as usize]
    }
}

/// **Where on the planet a player wakes up**, and nothing else: the
/// latitude of the patch of globe their world is cut from.
///
/// ## It chooses a place, not a world
///
/// A seed is one planet (`PLANET_ORIGIN_DEGREES`). Every zone of a seed is
/// the same globe read somewhere else on it -- different coast, different
/// hills, different country, because it *is* somewhere else -- and the zone
/// says which somewhere. The player's words for what this used to be were
/// "the choice changes the world rather than where I wake up", and they
/// were exactly right about the old behaviour: the fields were all read at
/// the world's own z, so two zones of a seed were one landscape with two
/// climates painted over it.
///
/// **Chosen on the new-world form, because at real scale it is the one
/// choice nobody can make later.** The globe is life-sized (see
/// `BLOCKS_PER_DEGREE`): a world is a patch of it a few hundred kilometres
/// across, and the walk from one zone to the next is thousands of
/// kilometres -- further than any `f32` position can carry a player, let
/// alone any player's patience. So it is written beside the seed and the
/// preset everywhere those go -- the world's `world.toml`, the server's
/// settings, the handshake -- for their reason: the same edits on a world
/// cut from another part of the planet are the same buildings on ground
/// that was never there.
///
/// **Four zones, and the player named three.** Tropics, temperate and north
/// were asked for; the dry belt is the fourth because the Earth's great
/// deserts are not in the tropics -- they lie twenty to thirty degrees out,
/// under air that has already rained -- and at real scale a desert that is
/// no zone's home is a desert no player ever sees.
///
/// **No polar zone**, and that was weighed. At seventy-five degrees nothing
/// stands but snow: no tree, so no fire, so no night survived. A start with
/// one correct answer -- to make another world -- is not a choice.
///
/// Serialised by name for `Preset`'s reason: a person reads `world.toml`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Zone {
    /// Eight degrees: hot and wet. Savanna in groves, warm marshes in the
    /// lowlands, palms on every beach -- and a winter that is barely one.
    Tropics,
    /// Twenty-five degrees: hot and dry. Desert inland, savanna along the
    /// wetter coasts, palms at the shore -- and the coconut is the water.
    DryBelt,
    /// Forty-five degrees: the world the game was built in. Oak and birch,
    /// meadow and marsh, and a winter to prepare for.
    #[default]
    Temperate,
    /// Sixty degrees: the edge of the boreal forest. Firs and birches,
    /// bogs, lakes that freeze, and wool that matters.
    North,
}

impl Zone {
    /// Every zone, equator first, which is the order the form steps through.
    pub const ALL: &'static [Zone] = &[Zone::Tropics, Zone::DryBelt, Zone::Temperate, Zone::North];

    /// What `world.toml` and `settings.toml` call it.
    pub fn name(self) -> &'static str {
        match self {
            Zone::Tropics => "tropics",
            Zone::DryBelt => "dry_belt",
            Zone::Temperate => "temperate",
            Zone::North => "north",
        }
    }

    /// The zone a configuration file names, or `None`. Case-insensitive.
    pub fn parse(name: &str) -> Option<Zone> {
        Zone::ALL.iter().copied().find(|zone| name.eq_ignore_ascii_case(zone.name()))
    }

    /// The next one round, for a screen that steps through them.
    pub fn step(self, delta: i32) -> Zone {
        let count = Zone::ALL.len() as i32;
        let at = Zone::ALL.iter().position(|z| *z == self).unwrap_or(0) as i32;
        Zone::ALL[(((at + delta) % count + count) % count) as usize]
    }

    /// The latitude of a world's origin in this zone, degrees north.
    ///
    /// Whole degrees, because the tile cache is keyed on it (`WorldKey`) and
    /// a float is not a key. Each sits in the middle of what the zone is for
    /// rather than at its edge, so the weather's third of the temperature
    /// moves a country about inside the zone and seldom out of it.
    pub fn degrees(self) -> i32 {
        match self {
            Zone::Tropics => 8,
            Zone::DryBelt => 25,
            Zone::Temperate => 45,
            Zone::North => 60,
        }
    }

    /// How far north of the planet's own row zero a world laid in this zone
    /// wakes its player, in blocks. Negative is south.
    ///
    /// **This is the answer to "where on the planet am I".** It is not the
    /// player's z -- their z is near zero wherever they are, which is the
    /// whole of `PLANET_ORIGIN_DEGREES` -- it is where the patch of planet
    /// they are standing on was cut from. The new-world form says it in
    /// degrees, which is the unit a person has; this is the same fact in
    /// blocks, for the tests and the diagnostics.
    pub fn planet_z(self) -> i32 {
        planet_origin_z(self.degrees())
    }
}

/// The branching trees. A child of this module rather than a module of
/// the crate, because a tree is written with this file's own private tools
/// -- the root hash, the column cache, `put_block` -- and a sibling would
/// have to be handed all of them. Every ordinary world grows them; see
/// `Preset::grows_branches`.
mod branches;
// A baobab's cells, for the test that shoots rays through every trunk of
// pieces there is (`branch::tests`).
#[cfg(test)]
pub(crate) use branches::baobab_branch_cells;
// What the server needs to grow a young tree in a world of experimental
// trees: the shapes it passes through, and which one stands at a column.
// ...and how far one reaches from its root, which felling needs: a tree of
// branches carries its crown out to `BRANCH_REACH`, further than the log
// broadleaf's `MAX_CANOPY_RADIUS` it replaced, and a fall that cleared only
// the narrower box left the rim of every crown hanging in the air. See
// `primitive_server::logic::felling::fell_branches`.
pub use branches::{
    stem_of, tree_stage_cells, young_tree_variant, BRANCH_REACH, GROWN_FOOT, TREE_STAGES,
};

/// Prickly pear trees on the sand. A child for `branches`' reason; its own
/// pass so the change it is keeps out of the passes the ground is made by.
mod opuntias;

/// The ruins of the first settlers, wherever there is dry level ground.
/// A child for `branches`' reason: it builds with this file's column
/// tiles, root hash and `put_block`.
mod ruins;
pub use ruins::{ruin_chest_loot, ruins_in, Ruin, RuinKind};

/// Finds that nobody built: rock shelters, fallen giants, berry thickets,
/// knapping floors and rings of mushrooms. A child for the ruins' reason,
/// and judged the ruins' way, from the column tiles -- see its module note.
mod features;
pub use features::{features_in, Feature, FeatureKind};

/// The world at the scale of the Earth: oceans, climate provinces and
/// mountain countries hundreds of kilometres across, laid over the landscape
/// a player walks through. See its module note.
mod scale;
/// Which way a river's water runs and how fast: the fall of the country
/// along its channel, worked out on both sides of the wire. See its module
/// note.
mod currents;
pub use currents::RAPID_SPEED;
/// The edges of rivers: a width that wanders, a cut bank on the outside of a
/// bend and a bar on the inside, and what the margin is made of. See its
/// module note.
mod banks;
/// Its tests, apart for `surface_metal_tests`' reason.
#[cfg(test)]
mod banks_tests;
/// Underground lakes and flooded passages: a bounded fill from a seed per
/// site, closed by construction so no chunk seam or open passage ever has a
/// wall of water standing against it. See its module note.
mod cave_water;
/// Its tests, apart for `surface_metal_tests`' reason.
#[cfg(test)]
mod cave_water_tests;
/// Where the first metals lie on the surface: native copper over the lodes,
/// stream tin on the banks of tin country. A file of its own so the tests do
/// not sit in the middle of a file several hands are editing at once.
#[cfg(test)]
mod surface_metal_tests;
/// A planet's lodes in their rocks and the signs over them (`lode`), apart
/// for `surface_metal_tests`' reason.
#[cfg(test)]
mod lode_tests;

/// Where the wild hives are, in its own file for `surface_metal_tests`' reason.
#[cfg(test)]
mod hive_tests;

/// How far into a province of the plates (`WorldGen::province_rock`) a
/// column has to be for its rock to be the province's: a little under half,
/// so the edge of a province wanders with the slow field and the rock of the
/// country between takes over over a few kilometres, not at a line.
const PROVINCE_LINE: f64 = 0.45;

/// The third round of the ground cover: high grass, the thicker meadow, the
/// forest floor's litter and moss, the five plants of the empty countries,
/// and hop. See its module note.
mod flora;
/// What the ground cover may stand on and in, held across the biomes: the
/// "everything floats" audit. In its own file for `surface_metal_tests`'
/// reason.
#[cfg(test)]
mod flora_tests;

/// Leaves and the wood that holds them, in its own file for
/// `surface_metal_tests`' reason.
#[cfg(test)]
mod tree_tests;

/// What the ground tells a newcomer -- the shingle, the trails, the talus at
/// a cave mouth, the copper in a hillside -- in its own file for
/// `surface_metal_tests`' reason.
#[cfg(test)]
mod tells_tests;
pub use scale::Scale;
/// The world as a planet: a lap from east to west, ice at either pole, the
/// climate the latitude and the ground make together, and the sand seas. See
/// its module note.
mod planet;
pub use planet::{overview_colour, Forming, PlanetCell, PlanetMap, PlanetSize, NEAR_BUDGET, WALKING_SPEED};
/// Its tests, apart for `surface_metal_tests`' reason.
#[cfg(test)]
mod planet_tests;
/// Measurements for the planet as a ball (`docs/world/sphere_plan.md`,
/// step 0): tools, every one ignored.
#[cfg(test)]
mod globe_measure_tests;
/// The globe edition (`planet`, "The globe"): its rings, its slow fields
/// on the ball, and the editions before it kept to the block.
#[cfg(test)]
mod globe_tests;
/// A globe's seam: the one line, under open sea from ice to ice, where its
/// rings are cut. See its module note.
mod seam;
pub use seam::{Seam, SeamPath};
/// How far the making of a new world has got, for the loading screen and a
/// dedicated server's log. See its module note.
pub mod making;
/// The planet's relief: ranges in chains, foothills, plains. See its module
/// note.
mod ranges;
/// The planet's continents: one supercontinent, rifted and drifted apart.
/// See its module note.
mod plates;
/// Its tests and its pictures, apart for `surface_metal_tests`' reason.
#[cfg(test)]
mod ranges_tests;
/// Hill country and plain country, rivers that drain to the sea, relief that
/// follows the rock: what `Scale::Landforms` adds over `Scale::Earth`. See
/// its module note.
mod landforms;
/// Rivers as a drainage network -- brooks that join, rivers that widen below
/// every confluence, every channel to the sea -- for a planet of the
/// `Catchments` edition. See its module note.
mod catchments;
mod valleys;
/// The great rivers of the `Catchments` edition: a continent's drainage,
/// counted uncapped on a lattice over the whole planet, that the networks of
/// `catchments` fall into. See its module note.
mod trunks;
pub use catchments::take_drainage_wait;
/// The ocean's circulation in a `Catchments` planet's climate: warm east
/// coasts, cold west coasts and fog deserts in the dry belt, mild west
/// coasts in the westerlies. See its module note.
mod gyres;
/// The land cover of a `Catchments` planet following its ground: woods along
/// the rivers, dry ridges, bogs in closed hollows, shaded slopes. See its
/// module note.
mod lie;
/// Its tests, apart for `surface_metal_tests`' reason.
#[cfg(test)]
mod landforms_tests;
/// Many worlds at once -- every size of planet, landed at every latitude --
/// held to the promises a player meets in the first minute. Apart for
/// `surface_metal_tests`' reason.
#[cfg(test)]
mod sweep_tests;
/// What a large stretch of every kind of world is made of: open country,
/// parkland, wood and plateau in the shares a player meets them.
#[cfg(test)]
mod variety_tests;
/// A planet's plains with fewer blocks of rock on them, and its biome
/// borders a band rather than a line. Apart for `surface_metal_tests`' reason.
#[cfg(test)]
mod stone_tests;
/// The top block at the edge of a gentle rise, lowered a quarter at a time,
/// so a slope is a ramp and not a stair. See its module note.
mod lips;
/// Its tests, apart for `surface_metal_tests`' reason.
#[cfg(test)]
mod lips_tests;

/// The clay: the alluvial bed under a floodplain's soil and the parting in
/// the deep rock. In its own file for `surface_metal_tests`' reason. See
/// `WorldGen::clay_bed` and `Beds::at`.
#[cfg(test)]
mod clay_tests;

/// A planet's rocky coasts: cliffs, shingle and the wave-cut platform where
/// the land meets the sea high or steep or cold, beaches where it does not.
/// See its module note.
mod coasts;
/// Its tests, apart for `surface_metal_tests`' reason.
#[cfg(test)]
mod coasts_tests;
/// The country the ice made -- troughs, cirques and their tarns, fjords,
/// moraines, erratics, the scoured lake country -- on a planet of the
/// `Catchments` edition. See its module note.
mod glacial;
/// Stratovolcanoes on the arcs, shields on the ocean islands, lava fields and
/// cinder cones, on a planet of the `Catchments` edition. See its module note.
mod volcanoes;
/// What the water builds out of limestone besides the spikes: the cave's
/// straws, curtains, flowstone, gours and massive columns, the sea grotto,
/// the spring's travertine terraces and the pinnacles of bare karst. See
/// its module note.
mod cave_forms;
/// Its tests, apart for `surface_metal_tests`' reason.
#[cfg(test)]
mod cave_forms_tests;

/// **Where a planet's world is cut from its planet**: the planet column
/// that is the world's (0, 0), the latitude the world reckons from, and the
/// mark it was landed on, if any. The three numbers a search finds and
/// nothing else of the generator depends on.
///
/// Stored beside the save by the server and sent to every client in
/// `Welcome`, so that the search is made once in a world's life rather
/// than at every start of the server and on every client's main thread --
/// where, on the Earth-sized planet, it froze the window for minutes. And
/// stored rather than searched again for a second reason: the search is
/// allowed to change (it did: `landed_near`), and a world already played
/// must not move under its own buildings when it does.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct WorldOrigin {
    pub planet_origin: (i32, i32),
    pub origin_degrees: i32,
    pub landed: Option<(f64, f64)>,
    /// Which edition of the planet's generator the world was made by. See
    /// [`Edition`].
    pub edition: Edition,
    /// **A globe's seam**, found when the world was made and kept from then
    /// on (`SeamPath`); `None` off a globe. Asking `WorldGen::origin` of a
    /// globe finds it if it has not been, which is the one time a world
    /// pays for it.
    pub seam: Option<SeamPath>,
}

/// **Which edition of a planet's generator drew a world**: the rivers as the
/// open lines of a wave field and the rock by the biome over it (`Waves`), or
/// the rivers as a drainage network and the rock by the plates' history as
/// well (`Catchments`; see `catchments` and `WorldGen::province`).
///
/// ## Why it rides on the origin, and not on the scale
///
/// `Scale` says that it is the generator's version, and that a second field
/// beside it was rejected because every place a scale goes is a place a
/// version would have to go too and could be forgotten. That was the right
/// call for a whole new generator; it is the wrong one for this:
///
/// * **A fifth scale** is a fifth world on the new-world form, a fifth answer
///   to every `scale == Scale::Planet` in three crates (the lap, the top of
///   the world, the ice, the coasts -- forty-odd of them), and a fifth key to
///   every tile cache. All of that for a world that *is* a planet, with the
///   planet's lap, ground and sky, whose only difference is how its water
///   finds the sea and what its rock is.
/// * **A switch in the settings** is a choice a player could flip under a
///   world with edits in it, which is the accident `Scale` exists to make
///   impossible.
/// * **The origin** (chosen) is the one record that is already the planet's
///   alone, written once in a world's life beside its save, read back
///   instead of searched for, and sent to every client in `Welcome`. A world
///   whose origin file was written before this has no edition in it and
///   reads as `Waves`, so its unexplored chunks keep coming out of the
///   generator its explored ones did -- a river does not stop dead at the
///   border of where the player has been.
///
/// Every older scale ignores it, as it ignores the origin.
///
/// ## Ordered, because each edition is the one before and more
///
/// `Waves < Catchments < Globe`, and every gate asks `>=` of the edition that
/// brought its feature in (`WorldGen::catchments`, `WorldGen::globe`): a
/// globe has the drainage networks, the provinces, the ice and the fire,
/// and its own one thing on top -- rows that are rings of their parallels
/// (`docs/world/sphere_plan.md`). Rejected: **`edition == Catchments` at
/// each gate**, which is what there was while there were two. The third
/// edition would then have had to be added beside every one of them by
/// hand, and a gate forgotten is a globe drawn with the wave rivers in one
/// feature and no test to say so, because every older world is still right.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Edition {
    /// Every planet made before the drainage networks.
    #[default]
    Waves,
    /// Every planet made since: rivers in catchments, rock by province.
    Catchments,
    /// The planet as a ball (`docs/world/sphere_plan.md`, option (a)): each
    /// chunk row a ring of its parallel's length, the slow fields read on
    /// the sphere. Every new world since step 6 of the plan;
    /// `PRIMITIVE_EDITION=catchments` still makes a cylinder.
    Globe,
}

impl Edition {
    /// The newest edition: what a world made now is drawn with.
    ///
    /// **The ball, since 2026-11-04** (step 6 of the plan). It waited on
    /// three things, each settled before the flip and not by it: the seam
    /// under the open sea (step 3), the seam's search short enough to sit
    /// through on the Earth (6a, about ten seconds of a release build,
    /// paid once and kept in the origin file), and a loading screen that
    /// says which stage the making is in, so those seconds are not a frozen
    /// window. Every world made before keeps its own edition in its origin
    /// file and draws to the block as it did
    /// (`every_older_edition_draws_its_chunks_to_the_block_as_before`).
    ///
    /// Rejected: **asking the player** on the new-world form, cylinder or
    /// ball. The cylinder's only advantage is that it is what the older
    /// worlds are; a choice with one right answer is not a choice
    /// (`CLAUDE.md`, "a mechanic should create a decision"), and the
    /// cylinder stays reachable for a before-and-after through
    /// `PRIMITIVE_EDITION=catchments`.
    pub const NEWEST: Edition = Edition::Globe;

    /// What the origin file calls it.
    pub fn name(self) -> &'static str {
        match self {
            Edition::Waves => "waves",
            Edition::Catchments => "catchments",
            Edition::Globe => "globe",
        }
    }

    /// The edition an origin file names, or `None`.
    pub fn parse(name: &str) -> Option<Edition> {
        [Edition::Waves, Edition::Catchments, Edition::Globe].into_iter().find(|e| name.eq_ignore_ascii_case(e.name()))
    }

    /// The edition a world made now is drawn in: `NEWEST`, unless
    /// **`PRIMITIVE_EDITION=<name>`** names another. Read once a process, as
    /// `glacial::ice_and_fire` is, so no two worlds of one run are made in
    /// two editions by a variable changed under it.
    ///
    /// It was how a globe was made before it was the newest, and it is now
    /// how a cylinder is (`=catchments`) -- for a before-and-after of one
    /// seed on a device: an edition only the tests could reach could never
    /// be walked, and a phone cannot be driven (`CLAUDE.md`, "Measuring,
    /// not guessing"). The
    /// edition is written into the origin file with the world, so the
    /// variable decides only what a *new* world is; an old one is read back
    /// in whatever its file says.
    pub fn for_new_worlds() -> Edition {
        static CHOSEN: std::sync::OnceLock<Edition> = std::sync::OnceLock::new();
        *CHOSEN.get_or_init(|| {
            std::env::var("PRIMITIVE_EDITION").ok().and_then(|name| Edition::parse(name.trim())).unwrap_or(Edition::NEWEST)
        })
    }
}

#[derive(Clone)]
pub struct WorldGen {
    seed: u32,
    /// Which generator this is. See `Preset`.
    preset: Preset,
    /// Where on the planet this world is laid. See `Zone`.
    zone: Zone,
    /// The latitude of the origin, whole degrees north: the zone's own,
    /// or whatever latitude a test lays a world at.
    origin_degrees: i32,
    /// Where this world's own origin lies on the planet, in blocks. The row
    /// is the zone's latitude; the meridian is the nearest one to the
    /// planet's own with dry land on it. See `on_planet` and
    /// `meridian_with_land`.
    planet_origin: (i32, i32),
    /// Whether the player chose where this world is laid, from orbit
    /// (`landed_at`). The spawn search then stops asking for the zone's
    /// climate: see `spawn_quality`.
    landed: Option<(f64, f64)>,
    /// Which scale the country is drawn at. See `Scale`.
    scale: Scale,
    /// The lap this world closes round: `Some` for `Scale::Planet` and
    /// nothing else, which is what keeps every older world's arithmetic the
    /// arithmetic it always was. See `planet`.
    lap: Option<planet::Lap>,
    continent_noise: Field,
    erosion_noise: Field,
    ridge_noise: Field,
    detail_noise: Field,
    temperature_noise: Field,
    humidity_noise: Field,
    cave_noise_a: Field,
    cave_noise_b: Field,
    ore_noise: Field,
    river_noise: Field,
    warp_noise: Field,
    ash_noise: Field,
    /// Where clay and gravel are. See `clayey` and `gravelly`.
    deposit_noise: Field,
    /// The middle of the world's three scales. See `hills`.
    hill_noise: Field,
    /// The smallest scale the ground has, and the only one a worn lowland
    /// keeps: the landforms' grain. See `landforms::grain`.
    grain_noise: Field,
    /// Where the rock is mineralised at all. What is *in* a vein is a
    /// second question, and one only asked of rock that passed this one
    /// -- see `ore_at`.
    vein_noise: Field,
    /// What makes a lake's shore a shore rather than a compass circle.
    /// See `lake_reach`.
    lake_noise: Field,
    /// Which metal a district of the world holds. Low frequency and flat
    /// (x and z only), because it answers a question about *country*
    /// rather than about a cell: it is what makes tin somewhere you go
    /// rather than something you eventually hit. See `ore_at`.
    province_noise: Field,
    /// How much of a body is metal rather than coal. Read only inside a
    /// vein, so it costs a sample in about one cell of rock in two
    /// hundred.
    mineral_noise: Field,
    /// How thick the upper rock is here, and where the granite line
    /// runs. One flat field for both, read once per column, so a
    /// stratum boundary wanders the way a real bed does instead of
    /// lying at one depth across the whole world. See `stratum`.
    strata_noise: Field,
    /// Each landform river order's course turned by the world's own turn,
    /// as the sine and cosine `drained_field` lays its wave across: see
    /// `WorldGen::drain_courses`.
    drain: [(f64, (f64, f64)); 3],
    /// How thick this world's grass grows, chosen on the new-world form
    /// (`meadow::Density`). `Thick` is what every generator before it grew,
    /// and is the default. See `WorldGen::grow_meadow`.
    meadow: crate::meadow::Density,
    /// The seam this world keeps, read back from its origin
    /// (`with_origin`); `None` for a world whose seam is found when first
    /// asked (`seam`). See `SeamPath`.
    kept_seam: Option<std::sync::Arc<Seam>>,
    /// Which edition of the planet's generator draws this world: read only
    /// on a planet. See [`Edition`].
    edition: Edition,
    /// Whether the caves grow the forms past the spikes, the springs their
    /// terraces, the coasts their grottoes and the limestone its pinnacles
    /// (`cave_forms`). On a planet unless `PRIMITIVE_CAVE_FORMS=0`; never on
    /// an older scale. A field so a test can ask one world both ways.
    cave_forms: bool,
}

/// What lives on top of a column, and what the soil under it is made of.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Surface {
    top: crate::types::BlockId,
    filler: crate::types::BlockId,
    /// How many cells of soil there are over the rock, `top` included:
    /// `fill_column` puts the first rock at `height - soil`, so a soil
    /// of four is the turf and three of `filler` under it. Said
    /// precisely because the bog's peat is written against it, and an
    /// off-by-one here is a bog with one layer of peat where the manual
    /// promises two.
    ///
    /// A number rather than the old fixed `DIRT_DEPTH` because soil
    /// depth is most of what tells a floodplain from a mountainside when
    /// you dig into either: silt collects where the ground is flat and
    /// washes off where it is not, so a hillside is a skin of turf over
    /// rock and a valley floor is metres of it. See `surface_for`.
    soil: i32,
}

/// How much rarer every berry is than the numbers it was tuned at.
///
/// **Three**, because the player asked for exactly that, and applied to the
/// bush, the bilberry and the strawberry together -- thinning one would only
/// move the pickers to the other two. Written as a factor rather than folded
/// into the spacings so the argument each spacing makes against its
/// neighbours (the edge of a wood before its middle, the taiga before the
/// tundra) is still readable in the numbers it started from.
const BERRY_THINNING: u32 = 3;

/// How wet hill country can be and still be open downs rather than wooded
/// hills: a little past the forest line (0.10), because a hill sheds its rain
/// and a grove on a down is the wood the same rain grows on flat ground.
const HILL_WOOD_LINE: f64 = 0.20;

/// A named region of the world.
///
/// Derived from height, temperature and humidity rather than being a
/// field of its own. That is what keeps biome edges sane: the three
/// inputs are smooth, so the boundaries between biomes are wherever
/// those fields happen to cross a threshold, and there is no possibility
/// of a one-column island of desert in the middle of a forest.
///
/// It also means a biome cannot *shape* the terrain -- height is decided
/// before the biome is known. That is deliberate. Letting a biome push
/// the ground up or down puts a cliff at every boundary, and blending
/// that away is a much bigger machine than this world needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Biome {
    Ocean,
    Beach,
    Desert,
    /// Hot country that is not dry enough to be desert: straw grass to
    /// the horizon, flat-topped acacias standing far apart, and the odd
    /// termite mound.
    ///
    /// **One name for one place.** The enum called it savanna and the
    /// tree table called it steppe, and what it grew was neither -- an
    /// oak every two hundred columns, tinted the colour of the grass.
    /// What makes a savanna read as one from a distance is the tree
    /// rather than the grass: a wide, thin plate on a crooked stem (see
    /// `place_acacia`). So that is what it grows now, and the name is
    /// the same everywhere.
    Savanna,
    Plains,
    Forest,
    /// Standing dead wood: bare trunks, fallen logs, bare earth. The dry
    /// end of temperate country, where a forest was.
    DeadForest,
    /// A birch wood: the cool, wet end of temperate country.
    ///
    /// **A band rather than a scattering**, and that is the point of
    /// putting it here rather than mixing birches into `Forest`. The
    /// classifier walks temperature downward -- savanna, forest, birch,
    /// taiga, tundra -- so a birch wood is always the thing between the
    /// oaks and the firs, and you can walk from one to the other and
    /// watch the wood change. Birches scattered through an oak forest
    /// would be a texture change; a birch wood is a place.
    BirchForest,
    Swamp,
    /// A cold bog: standing water on flat, sodden ground, with dead
    /// wood in it and nothing living.
    ///
    /// **The swamp's cold twin, and the one hole left in the climate
    /// grid.** Every other corner of it is somewhere: hot and dry is
    /// desert, hot and not dry is savanna, temperate and wet is swamp,
    /// cold and dry is tundra. Cold and *wet* was taiga, which is not
    /// wet, it is merely not dry -- so the wettest cold country in the
    /// world was a pine forest.
    ///
    /// It exists for what it does to a player rather than for the gap.
    /// Cold and wet together are the two things clothing answers
    /// separately, and the bog is the one place that asks both
    /// questions at once: wool is the warmest thing there is and soaks
    /// through (see `equipment::garment`), leather is half as warm and
    /// sheds. Every other biome has a right answer. This one has a
    /// trade.
    Bog,
    Taiga,
    Tundra,
    Mountains,
    SnowyPeaks,
    /// Fresh water running through land, as opposed to the sea.
    ///
    /// **The river used to be the ocean**, because the classifier asked
    /// one question -- is this column under water -- and a river bed is.
    /// So every river was `ocean` in the F3 line, and, worse, the ground
    /// either side of it came out `Beach`: a channel through a forest
    /// with a sand bar down both banks, hundreds of blocks from any sea.
    ///
    /// Telling them apart costs one number. The sea is where *the land
    /// itself* is low; a river is where high land has been cut. The
    /// continent spline already says which, so `biome_from` asks it
    /// rather than asking the water.
    River,
    /// Open grassland on flat country: feather grass and fescue on black
    /// earth to the horizon, a lone tree or a thicket in a hollow, and a
    /// river's line of willows now and then.
    ///
    /// **Plain country where a meadow is not wet enough for a wood**, which
    /// is the steppe's whole definition: it is the plain landform
    /// (`landforms`) and the dry side of the forest line together. A meadow
    /// on broken country stays `Plains`; a steppe is where the ground is
    /// flat as well as open, so it is the place to see a herd coming a
    /// kilometre off -- and the place with nowhere to hide from one.
    Steppe,
    /// Rolling downs: rounded hills of turf with groves in the hollows and
    /// brooks in the folds between them.
    ///
    /// **Hill country with rain enough for grass and not enough to close
    /// into forest.** Wetter hills are wooded and read as the wood they are;
    /// this is the open middle, where a hilltop is a lookout and a grove is
    /// the only timber for a while.
    Hills,
    /// The polar cap of a planet: an ice sheet over land and sea alike,
    /// rising toward the pole, under the coldest air the climate has.
    ///
    /// **A biome of its own and not snowy peaks laid flat**, because the two
    /// are opposite promises: a peak is a cold place a player climbs and
    /// comes down from, and the cap is the edge of the world -- a plain of
    /// snow over ice with nothing on it that burns, nothing that lives and no
    /// way round. Only a planet has one (`planet::POLAR_CAP`).
    IceSheet,
}

impl Biome {
    /// What to show the player. Short, because it goes in the F3 line
    /// next to a dozen other things.
    pub fn name(self) -> &'static str {
        match self {
            Biome::Ocean => "ocean",
            Biome::Beach => "beach",
            Biome::Desert => "desert",
            Biome::Savanna => "savanna",
            Biome::Plains => "plains",
            Biome::Forest => "forest",
            Biome::DeadForest => "dead forest",
            Biome::BirchForest => "birch forest",
            Biome::Swamp => "swamp",
            Biome::Bog => "bog",
            Biome::Taiga => "taiga",
            Biome::Tundra => "tundra",
            Biome::Mountains => "mountains",
            Biome::SnowyPeaks => "snowy peaks",
            Biome::River => "river",
            Biome::Steppe => "steppe",
            Biome::Hills => "hills",
            Biome::IceSheet => "ice sheet",
        }
    }

    /// A biome by the name `name` gives it, or `None`.
    ///
    /// **Spelled out of `ALL` rather than as a match**, so a biome added
    /// to the enum is one `/biometp` can reach the day it exists -- a
    /// second list here would be the third place a biome's name is
    /// written and the one nobody would remember.
    ///
    /// Underscores count as spaces, because `snowy peaks` is two words
    /// and a command argument is one: `/biometp snowy_peaks` is what a
    /// player will type, and refusing it would be refusing the only
    /// spelling that works.
    pub fn parse(name: &str) -> Option<Biome> {
        let wanted = name.trim().to_ascii_lowercase().replace('_', " ");
        Biome::ALL.iter().copied().find(|biome| biome.name() == wanted)
    }

    /// Every biome, for tests and for anything that wants to enumerate
    /// them. Keeping this next to the enum is what stops it going stale.
    ///
    /// **The order is now an identity rather than a convenience.** A
    /// position in this list is what a native mod is handed for a biome
    /// (see `primitive_modapi::GenerationApi::biome_at`), because an
    /// enum discriminant is not a stable thing to promise across a
    /// compiler version and a position in a named list is. So a new
    /// biome goes on the **end**: inserting one in the middle renames
    /// every biome after it as far as every mod is concerned.
    pub const ALL: &'static [Biome] = &[
        Biome::Ocean,
        Biome::Beach,
        Biome::Desert,
        Biome::Savanna,
        Biome::Plains,
        Biome::Forest,
        Biome::DeadForest,
        Biome::BirchForest,
        Biome::Swamp,
        Biome::Bog,
        Biome::Taiga,
        Biome::Tundra,
        Biome::Mountains,
        Biome::SnowyPeaks,
        Biome::River,
        Biome::Steppe,
        Biome::Hills,
        Biome::IceSheet,
    ];

    /// What the climate alone would put on top of a column.
    ///
    /// The ground's own shape gets the last word -- see `surface_for`,
    /// which is what everything actually calls.
    fn surface(self) -> Surface {
        let (top, filler) = match self {
            // Sand under water and along the shore, so a beach reads as
            // a beach from either side of the waterline.
            Biome::Ocean | Biome::Beach | Biome::Desert => (BLOCK_SAND, BLOCK_SAND),
            // A river bed is gravel, not beach sand: it is the coarse
            // stuff that stays where running water has taken the fines
            // away. It is also what tells you, from the bank, which of
            // the two kinds of water you are looking at.
            Biome::River => (BLOCK_GRAVEL, BLOCK_DIRT),
            Biome::SnowyPeaks | Biome::Tundra => (BLOCK_SNOW, BLOCK_DIRT),
            // Snow over the ice of the sheet: the ice under it runs as deep
            // as the cap is thick (`planet::ICE_DEPTH`, laid in
            // `build_column_tile`).
            Biome::IceSheet => (BLOCK_SNOW, BLOCK_ICE),
            // Bare earth. Nothing has grown here for a long time, and
            // it is what makes a dead forest read as one from a
            // distance rather than as a forest that lost its leaves.
            Biome::DeadForest => (BLOCK_DIRT, BLOCK_DIRT),
            // Turf over peat rather than over dirt. A bog is a place
            // where dead plants did not rot because the water kept the
            // air out, and that is what peat is -- so it is the
            // *soil* of a bog, and dirt under a bog would be the one
            // biome whose ground disagrees with what it is for. How
            // deep it goes, and where the turf gives way to bare peat,
            // is decided per column in `build_column_tile`.
            Biome::Bog => (BLOCK_GRASS, BLOCK_PEAT),
            // **Not bare rock by default.** Soil does not stay on a
            // steep peak -- but `surface_for` already strips it from
            // anything steep, and saying it twice paved the flat parts
            // too. A shelf or a saddle high in the hills is alpine
            // meadow; the faces around it are rock because they are
            // faces, not because they are high.
            Biome::Mountains => (BLOCK_GRASS, BLOCK_DIRT),
            // Turf in the dry season. See `types::BLOCK_DRY_TURF` for why a
            // savanna's floor is its own block rather than a tint.
            Biome::Savanna => (crate::types::BLOCK_DRY_TURF, BLOCK_DIRT),
            _ => (BLOCK_GRASS, BLOCK_DIRT),
        };
        Surface {
            top,
            filler,
            soil: DIRT_DEPTH,
        }
    }

    /// One tree per this many columns. `None` means nothing grows.
    fn tree_spacing(self) -> Option<u32> {
        match self {
            // **Fourteen, and it was twenty-two: "сделай леса темнее".** A
            // wood's floor is lit sideways through its trunks from the gaps,
            // so what darkens it is how much of it is closed, not how thick a
            // leaf is (see `types::BLOCK_LEAVES`' row). At twenty-two under
            // half an oak wood's floor stood under a crown and the floor
            // averaged fourteen of fifteen; see
            // `the_floor_under_a_wood_is_darker_than_the_open_ground_beside_it`
            // for what fourteen measures. What stands per tree -- old trees,
            // apple trees -- is scaled to keep its distance
            // (`old_tree_share`, `fruit_share`).
            Biome::Forest => Some(14),
            // Thinner than an oak wood. Birch stands are open at the
            // floor -- that is what they look like -- and the pale
            // trunks only read as trunks if you can see between them.
            Biome::BirchForest => Some(30),
            Biome::Swamp => Some(30),
            // Sparser than the swamp it is the cold twin of, and what
            // stands is dead -- see `dead_wood`. A bog kills trees; it
            // does not grow them, and a stand of healthy conifers in
            // one would say the opposite of everything else about the
            // place.
            Biome::Bog => Some(48),
            // Eighteen, and it was twenty-eight, for the oak wood's reason: a
            // taiga is the darkest wood there is under its firs. (On a
            // planet the firs keep their distance and are rooted closer to
            // pay for it: `PLANET_TAIGA_SPACING`.)
            Biome::Taiga => Some(18),
            // Dense, because a wood of bare trunks only reads as a wood
            // if there are enough of them to close the view.
            Biome::DeadForest => Some(26),
            // On a planet, inside its parkland only, and further apart: see
            // `PLAINS_PARKLAND_SPACING`.
            Biome::Plains => Some(140),
            // **A lone tree in a day's view**, and the steppe is what that
            // tree is for: something to steer by. The groves are in the
            // hollows by the water, where `tree_at` does not reach and a
            // player looks anyway. (On a planet, none: see `tree_at`.)
            Biome::Steppe => Some(1_100),
            // The rate between the groves; inside one `tree_at` closes it
            // up to a wood. See `HILL_GROVE_SPACING`.
            Biome::Hills => Some(HILL_OPEN_SPACING),
            // Grass to the horizon and an acacia every so often, so the
            // eye has something to measure the distance against.
            //
            // **Set from the picture from above, and further apart than
            // the oaks were.** A plate nine across is about fifty cells
            // from above, so one tree per N columns shades 50/N of the
            // plain. A hundred and seventy was tried first -- under a
            // third on paper -- and `what_a_savanna_looks_like` showed
            // what the arithmetic hides: trees rooted by a hash clump,
            // and in the middle of the square the plates ran together
            // into one pale sheet. That is a wood with a lawn under it.
            // Two hundred and forty is a fifth in shade before the
            // ground refuses any, which leaves every plate standing on
            // its own against the grass.
            Biome::Savanna => Some(240),
            // The treeline, and the whole reason it reads as one: a
            // handful of firs standing a long way apart in the snow,
            // thinning to nothing as the ground rises. Sparse enough
            // that the tundra is still open country.
            Biome::Tundra => Some(90),
            // **A saxaul every hundred and sixty columns**: a desert is sand
            // to the horizon with a grey tree standing in it now and then,
            // far enough apart that each is a thing to walk to -- the one
            // fire and the one shade for a stretch of dunes. It grew nothing
            // at all, and "в пустыне растёт то же дерево, что и в лесу" was
            // the palms and acacias at its edges wearing the oak's timber.
            Biome::Desert => Some(160),
            Biome::Ocean
            | Biome::River
            | Biome::Beach
            | Biome::Mountains
            // Above the treeline nothing stands. A bare peak is what
            // makes the firs below it read as a treeline rather than as
            // a gap in the forest.
            | Biome::SnowyPeaks
            | Biome::IceSheet => None,
        }
    }

    /// What shape the trees here are.
    ///
    /// Four shapes, and the difference between them is most of what
    /// tells one wood from another at any distance where you cannot see
    /// a single leaf: a fir is a spire that starts near the ground and
    /// narrows all the way up, a broadleaf is a bare trunk with a ball
    /// on top, a birch is a mast that shows its own bark through a small
    /// crown, and an acacia is a crooked stem holding up a flat plate.
    /// Built from a log and a leaf every time; only the arrangement
    /// changes.
    ///
    /// **The birch is a shape and not just a wood**, which is the one
    /// place this table and `tree_wood` are allowed to agree. See
    /// `place_birch`: an oak's outline drawn in white bark is an oak,
    /// and the thing a player recognises a birch stand by from the far
    /// side of a valley is the trunks standing clear of the leaves.
    fn tree_kind(self) -> TreeKind {
        match self {
            Biome::Taiga | Biome::Tundra => TreeKind::Conifer,
            Biome::BirchForest => TreeKind::Birch,
            Biome::Savanna => TreeKind::Acacia,
            Biome::Desert => TreeKind::Saxaul,
            _ => TreeKind::Broadleaf,
        }
    }

    /// What the trees here are made of.
    ///
    /// Separate from `tree_kind`, which is the *shape*: the two vary
    /// independently, and saying so is what keeps a third wood from
    /// needing a third shape or a fourth shape from needing a fourth
    /// wood.
    /// **Is this country wet and shaded enough for moss?** The woods that
    /// hold their rain -- the broadleaf, the birch wood, the taiga -- and the
    /// swamp, the bog and the river country. Not the tundra, which is cold
    /// and dry; not the mountains, whose stone is sun and wind. See
    /// `ground::MOSSY`.
    pub fn grows_moss(self) -> bool {
        matches!(
            self,
            Biome::Forest | Biome::BirchForest | Biome::Taiga | Biome::Swamp | Biome::Bog | Biome::River
        )
    }

    fn tree_wood(self) -> (BlockId, BlockId) {
        match self {
            Biome::BirchForest => (BLOCK_BIRCH_LOG, BLOCK_BIRCH_LEAVES),
            // An oak's timber under a leaf of its own. The leaf has to be
            // its own -- see `types::BLOCK_ACACIA_LEAVES` -- and the
            // timber does not: a third wood is a third plank and a third
            // stack in every chest, for a tree nobody builds with
            // differently.
            Biome::Savanna => (BLOCK_LOG, BLOCK_ACACIA_LEAVES),
            // **A fir is fir, bark and crown.** It was the oak's log under
            // the oak's leaf in a cold tint, which made the taiga an oak wood
            // drawn in spires: the same planks from the Arctic to the
            // savanna. See `wood`.
            Biome::Taiga | Biome::Tundra => (crate::types::BLOCK_FIR_LOG, crate::types::BLOCK_FIR_NEEDLES),
            Biome::Desert => (crate::types::BLOCK_SAXAUL_LOG, crate::types::BLOCK_SAXAUL_LEAVES),
            // **A swamp's trees are willows**: the tree that stands with its
            // feet wet. Their shape is the broadleaf's, built of pieces, and
            // the pieces are willow (`branches::bark_for`). The taiga's pines
            // are a roll in `place_trees`, not a biome: see `pine_wood_at`.
            Biome::Swamp => (crate::types::BLOCK_WILLOW_LOG, crate::types::BLOCK_WILLOW_LEAVES),
            _ => (BLOCK_LOG, BLOCK_LEAVES),
        }
    }

    /// One tree in how many bears fruit here, or `None` where none does.
    ///
    /// **Rare on purpose, and rarest where the trees are thickest.** One
    /// in fourteen across a forest is a tree every few minutes of
    /// walking, which is what makes finding one worth remembering; one
    /// in six on the plains is the same tree far more often, because a
    /// plain has a tree every hundred and forty columns to begin with
    /// (`tree_spacing`) and one apple tree per province is not a
    /// mechanic, it is a rumour.
    ///
    /// Nothing fruits in the cold, the dead wood, the swamp or the
    /// savanna: an orchard tree is a temperate broadleaf, and a bog is
    /// where the peat is instead.
    fn fruit_share(self) -> Option<u32> {
        match self {
            // Twenty-two since the oak wood closed up to a tree in fourteen
            // columns (`tree_spacing`), which is the old one in fourteen
            // trees at the old spacing: as many apple trees to the square
            // kilometre as there were.
            Biome::Forest => Some(22),
            Biome::BirchForest => Some(18),
            Biome::Plains => Some(6),
            // A grove on a down is where the wild apples are, and a lone tree
            // on a steppe is as likely a wild pear as anything.
            Biome::Hills => Some(8),
            Biome::Steppe => Some(4),
            _ => None,
        }
    }

    /// One tree in how many here is an old one, or `None` where none
    /// is. See `place_old_tree` for what an old tree looks like.
    ///
    /// ## Why the number is this large
    ///
    /// **A landmark stops being one the moment there are two of them in
    /// sight.** An old tree is four times the height of its neighbours
    /// and eight blocks across the crown; the whole of what it is for
    /// is being the thing you say "meet me at" about, and a wood with
    /// one every fifty blocks has scenery instead of landmarks.
    ///
    /// So the share is set from the distance rather than from the odds.
    /// A forest puts a tree on one column in twenty-two
    /// (`tree_spacing`), so one old tree in four hundred trees is one
    /// per eight or ten thousand columns. Measured by
    /// `how_often_an_old_tree_stands` over a million columns at three
    /// seeds: 45,511 trees of which 121 rolled old, one every 8,264
    /// columns -- a square ninety-one blocks on a side; the other two
    /// seeds gave 103.
    ///
    /// **And the ground then refuses about three in ten of them**,
    /// because a bole two columns wide wants four columns of level
    /// ground of the same material and a wood on a hillside has not
    /// got them (see `place_trees`). Measured over nine million
    /// columns of real world: 79 rolled and 58 stood, 40 rolled and 27
    /// stood. So what a player actually walks past is an old tree
    /// every hundred and fifteen to a hundred and twenty blocks of
    /// closed wood -- near enough that you can usually see the last one
    /// from the next, which is the property that makes one useful for
    /// finding your way, and far enough that two are never in the same
    /// clearing.
    ///
    /// The swamp's share is lower because its trees are already thinner
    /// on the ground (one column in thirty), and the two numbers
    /// multiply out to the same hundred-odd blocks: an old tree should
    /// be the same *distance* apart in both, not the same fraction of a
    /// wood that has fewer trees in it.
    ///
    /// Only in the two closed broadleaf woods, and that is a judgement
    /// about legibility rather than about botany. In a forest or a
    /// swamp an old tree stands out of a canopy that is already there,
    /// and the silhouette reads instantly. On a plain or a steppe every
    /// tree already stands alone against the sky, so a bigger one would
    /// just be the same picture at a different size -- and in a taiga
    /// or a birch wood the trees are tall and narrow by design, which
    /// is the one silhouette a fat spreading crown would contradict.
    ///
    /// **The savanna is the exception, and its old tree is not an old
    /// oak.** The argument above is that on open ground a bigger tree is
    /// the same silhouette at a different size -- true of an oak, and not
    /// of a baobab, which is the reverse of every acacia round it: all
    /// trunk and hardly any crown (`place_baobab`). One savanna tree in
    /// thirty, at a tree every two hundred and forty columns, is one per
    /// seven thousand columns before the ground refuses its level square
    /// -- a landmark every hundred-odd blocks of open grass, where you can
    /// see one from the last.
    fn old_tree_share(self) -> Option<u32> {
        match self {
            // **Six hundred and thirty, and it was four hundred** -- the
            // numbers above were measured at a tree in twenty-two columns.
            // The oak wood closed up to a tree in fourteen (`tree_spacing`),
            // and an old tree is a landmark by its *distance*, so its share
            // of the trees is scaled by the same twenty-two fourteenths: the
            // same old tree every ninety-odd blocks of wood.
            Biome::Forest => Some(630),
            Biome::Swamp => Some(300),
            Biome::Savanna => Some(30),
            _ => None,
        }
    }

    /// Trunk height range and canopy radius.
    ///
    /// Shape is most of what tells two forests apart at a distance --
    /// taiga's tall narrow spires read differently from a swamp's broad
    /// low canopies even though both are made of the same two blocks.
    fn tree_shape(self) -> (i32, i32, i32) {
        match self {
            // (shortest trunk, tallest trunk, canopy radius)
            //
            // Radius 0 means no canopy at all -- see `place_tree`.
            Biome::DeadForest => (4, 8, 0),
            // Firs: tall and narrow, and the tundra's are stunted --
            // the same tree at the edge of where it can grow at all.
            Biome::Taiga => (7, 11, 2),
            Biome::Tundra => (5, 8, 2),
            // **A swamp's crowns are broad, and they start overhead.** The
            // canopy's two widest layers hang two and one below the top of
            // the trunk (`place_tree`), so a trunk of three laid a slab of
            // leaves seven across on the ground beside its root, and the
            // first thing a player met walking into a swamp was a hedge at
            // eye height. Five is the shortest trunk whose lowest leaves
            // leave two cells of air over the ground, which a player fits
            // under -- and the hanging moss has somewhere to hang. See
            // `a_swamp_tree_holds_its_crown_over_a_standing_player`.
            Biome::Swamp => (5, 7, 3),
            // An acacia: a short stem and a wide plate. The radius is the
            // plate's, round the top of a stem that leans -- see
            // `place_acacia`, and `ACACIA_REACH` for what the two add up
            // to.
            Biome::Savanna => (4, 7, 4),
            // Tall and narrow for a broadleaf: a birch is a mast with a
            // small crown, which is the whole of its silhouette.
            Biome::BirchForest => (6, 10, 2),
            // A saxaul: a trunk a little over a person's height and a thin
            // crown. See `place_saxaul`.
            Biome::Desert => (3, 5, 2),
            _ => (4, 7, 2),
        }
    }
}

impl Biome {
    /// One tuft of grass per this many columns, or `None` where nothing
    /// grows.
    ///
    /// This is most of what tells the temperate biomes apart on the
    /// ground: plains are a field, a forest floor is patchier because
    /// the trees have it, steppe is grass and little else, and a dead
    /// forest is bare.
    ///
    /// **Thicker everywhere it grows, by about half** ("сделай растительность
    /// гуще"): a meadow at one tuft in three was a lawn with tufts on it, and
    /// a forest floor at one in seven was bare earth under the trees. The
    /// cost is cutout geometry -- a tuft is two crossed quads -- and one in
    /// two is where a field reads as grass without every column paying.
    fn grass_spacing(self) -> Option<u32> {
        match self {
            // Both are their grass, as the savanna is below.
            Biome::Plains | Biome::Steppe | Biome::Hills => Some(2),
            // As thick as a meadow's. A savanna *is* its grass -- with the
            // trees far apart, it is the ground you are looking at -- and
            // while it was thinner than a meadow's it read as a meadow in
            // a drought.
            Biome::Savanna => Some(2),
            Biome::Forest => Some(4),
            // Sparser than an oak floor, which is what an open stand of
            // birch looks like underfoot: light gets in, but there is
            // not much soil to hold anything.
            Biome::BirchForest => Some(5),
            Biome::Swamp => Some(3),
            // Sedge rather than meadow grass, and thin. Somewhere
            // between the marsh and the taiga, which is where the bog
            // is in every other column of these tables too.
            Biome::Bog => Some(7),
            Biome::Taiga => Some(8),
            Biome::DeadForest
            | Biome::Ocean
            | Biome::River
            | Biome::Beach
            | Biome::Desert
            | Biome::Tundra
            | Biome::Mountains
            | Biome::SnowyPeaks
            | Biome::IceSheet => None,
        }
    }

    /// One fallen stick per this many columns, or `None` where nothing
    /// overhead could have dropped one.
    ///
    /// Densest in a dead forest, where the wood has been coming down for
    /// a while and nothing grows back over it -- but an ordinary wood is
    /// nearly as thick with them, because an ordinary wood is where a
    /// player actually starts, and a forest floor with a stick every
    /// seventeen columns is one you can cross without finding any.
    ///
    /// **`shaded` is the whole of "добавь в леса больше палок".** A stick
    /// falls off a branch, so the place to look for one is under the
    /// branch -- and until this took the shade into account the answer
    /// for a wood was one number for the whole biome, which put exactly
    /// as many sticks in a clearing as under a closed crown. A player
    /// walking a wood therefore found them at the rate of a meadow's
    /// litter: present, and never where they were looking.
    ///
    /// Under a crown they are two to three times thicker; in the gaps
    /// the old number stands. That is the shape the player asked for --
    /// "палки логично лежат под деревьями" -- and it is also the reason
    /// the floor does not become a carpet: the shaded roll runs *after*
    /// the ferns, the bilberry and the bracken have taken their cells,
    /// so a closed wood spends most of its floor on the forest floor and
    /// the sticks lie in what is left. See
    /// `a_wood_is_thick_with_sticks_under_its_crowns_and_not_a_carpet_of_them`,
    /// which counts both and fails either way round.
    ///
    /// **Measured, over twelve solid chunks of oak wood**: one in four
    /// rolled under the crowns comes out as 16.8% of the shaded floor,
    /// against 7.3% of the open floor at one in ten -- so the whole
    /// change is that a shaded column is a shade over twice as likely to
    /// have a stick on it. One in five was tried and is 12.9%, which is
    /// under twice the open ground and not a difference a player walking
    /// through notices; that is the number this exists to beat.
    ///
    /// `shaded` is only ever true in the four woods `has_forest_floor`
    /// names, which is why every other row here ignores it: a bog and a
    /// savanna have one number because neither has a canopy to stand
    /// under.
    ///
    /// Rejected: *sticks only under crowns*. A wood's clearing is where
    /// the deadfall and the fallen trees are, and a clearing swept bare
    /// of sticks would read as tidied rather than open.
    fn stick_spacing(self, shaded: bool) -> Option<u32> {
        match self {
            Biome::DeadForest => Some(9),
            // One in three under the crowns, and it was one in four: when the
            // ferns and bracken were thickened ("сделай растительность
            // гуще") they took more of the shaded floor before the sticks are
            // rolled, and one in four came out at 13.4% against 6.9% in the
            // open -- under twice, which is the difference this row exists
            // to make.
            Biome::Forest => Some(if shaded { 3 } else { 10 }),
            Biome::Taiga => Some(if shaded { 5 } else { 13 }),
            Biome::Swamp => Some(if shaded { 7 } else { 16 }),
            // **A birch wood had none at all**, which is the other half of
            // the report: it is a wood, it is full of standing timber, and
            // the row simply was not written when the biome was added. It
            // gets the forest's numbers, a shade thinner in the open --
            // birches stand further apart than oaks, so a birch clearing is
            // a wider one.
            Biome::BirchForest => Some(if shaded { 4 } else { 12 }),
            // Thicker with fallen wood than a dead forest, and it is
            // the one thing a bog is generous with: everything that
            // ever stood here came down, and nothing carried it away.
            // It is also the only reason to walk into one -- a player
            // crossing a bog leaves with an armful of firewood, which
            // is a small mercy in a place that has no food.
            Biome::Bog => Some(7),
            // **The savanna had none, and it is where they matter most.**
            // "в саванне нету палок": a player who wakes in the dry belt
            // has grass to the horizon, an acacia every couple of hundred
            // columns and no branch within reach -- and every first tool
            // wants a stick, so the opening was a walk to the nearest
            // wood before anything could be made. Thornwood litters the
            // ground under a savanna and nothing rots it, so the sticks
            // are there -- thinner than a forest's (ten) and a taiga's
            // (thirteen), because the trees they came from are far apart:
            // one a couple of dozen columns is a stick in sight wherever
            // you stand in the grass, and an armful is a walk, not a
            // stroll. Rejected: sticks only under the acacias, which is
            // one ring of ground cover per two hundred and forty columns
            // -- the same empty plain with a few lucky circles in it.
            Biome::Savanna => Some(24),
            _ => None,
        }
    }

    /// One stand of prickly pear per this many columns (`opuntia`).
    ///
    /// **The desert, and the dry savanna thinly.** An opuntia is a plant of
    /// dry ground and hot summers, and on the savanna's sandy soil it stands
    /// among the dry grass -- rarer than in the erg, so the fruit is a reason
    /// to go on into the desert rather than the thing that makes the
    /// savanna enough. Anywhere wetter or colder a cactus is a joke the world
    /// only gets to make once.
    fn cactus_spacing(self) -> Option<u32> {
        match self {
            Biome::Desert => Some(55),
            Biome::Savanna => Some(160),
            _ => None,
        }
    }

    /// One berry bush per this many columns.
    ///
    /// **The most consequential spacing table in the file**, because a
    /// bush is the first food in a world and hunger is now a thing that
    /// happens. The numbers say where a player can live off the land and
    /// where they cannot, and they are deliberately uneven: temperate
    /// country feeds you, the far north and the desert do not, and the
    /// difference between the two is meant to be something a player
    /// notices by walking rather than by reading.
    ///
    /// Rarer than grass everywhere it grows at all -- a meadow with a
    /// bush every third column would be a meadow you never have to
    /// leave.
    ///
    /// **Halved in 1.5, on purpose.** With a bush every thirty-eight
    /// columns a player never had to solve food at all: walking in a
    /// straight line fed them, and the fire, the rack, the field and the
    /// hunt were all optional the whole game. Foraging is now what it
    /// should have been -- something that keeps you going between meals
    /// rather than the meal -- and the answer to hunger is meant to be a
    /// thing you *built*. The animals were left alone: a nerf to both at
    /// once is a starving world, and the one that had to give is the one
    /// that costs nothing to gather.
    /// **Thinned again, and this time only where it was generous.** The
    /// halving above fixed the walk-in-a-straight-line diet; what it
    /// left was a hedgerow economy in the four warm biomes, where a
    /// player crossing a wood still passed enough bushes to top up
    /// without ever stopping. These four are now half again what they
    /// were and the cold ones are untouched, because the cold ones were
    /// already the answer they should be: the difference between a
    /// forest and a tundra has to stay something a player feels, and
    /// thinning the tundra past *nothing* is not possible anyway.
    ///
    /// One bush per hundred and ten columns in a forest is a bush about
    /// every ten paces of walking on a straight line -- close enough
    /// that the wood is still the place with food in it, far enough
    /// that a day's food is a detour rather than a by-product. The
    /// hunt, the fire and the field are what feed a player; this is
    /// what gets them to the fire.
    fn berry_spacing(self) -> Option<u32> {
        // **Every number here is three times what it was** ("сделай ягод
        // в 3 раза меньше"). Berries were the food a player never had to
        // think about: a walk through any wood filled the pack, and the
        // hunt -- the food that costs a decision -- was optional. See
        // `BERRY_THINNING`.
        match self {
            // The edge of a wood is where they actually grow: light and
            // soil at once.
            Biome::Forest => Some(110 * BERRY_THINNING),
            Biome::BirchForest => Some(99 * BERRY_THINNING),
            Biome::Plains => Some(132 * BERRY_THINNING),
            // The edges of the groves, like a wood's; and the steppe's few,
            // in its thickets.
            Biome::Hills => Some(120 * BERRY_THINNING),
            Biome::Steppe => Some(200 * BERRY_THINNING),
            Biome::Swamp => Some(144 * BERRY_THINNING),
            // Sparse in the cold, and absent past it. A taiga will feed
            // a patient player; a tundra will not feed anybody, which is
            // what makes walking into one a decision.
            Biome::Taiga => Some(150 * BERRY_THINNING),
            Biome::Savanna => Some(180 * BERRY_THINNING),
            Biome::DeadForest
            | Biome::Tundra
            // **Nothing to eat, on purpose.** The swamp feeds a player
            // who is willing to be wet; the bog does not feed anybody.
            // A place that is cold, sodden and has food in it is a
            // place to camp, and this one is meant to be a place to get
            // across.
            | Biome::Bog
            | Biome::Ocean
            | Biome::River
            | Biome::Beach
            | Biome::Desert
            | Biome::Mountains
            | Biome::SnowyPeaks
            | Biome::IceSheet => None,
        }
    }

    /// One bush per this many columns, or `None` where nothing bushy
    /// grows.
    ///
    /// Thickest where a wood meets the open -- which is where scrub
    /// actually is, and where it is worth having: the edge of a forest
    /// should be something you push through rather than a line you step
    /// over. Sparse inside a closed canopy (little light reaches the
    /// floor), absent from the desert, the tundra, the peaks and the
    /// water.
    ///
    /// The numbers are per *column*, so a spacing of 60 is a bush every
    /// eight paces or so along a straight line -- thick enough to be
    /// undergrowth and thin enough to walk through. See `place_bushes`
    /// for why this costs nothing to draw.
    fn bush_spacing(self) -> Option<u32> {
        match self {
            Biome::Forest => Some(70),
            Biome::BirchForest => Some(60),
            Biome::Taiga => Some(90),
            Biome::Plains => Some(120),
            Biome::Hills => Some(110),
            // The steppe's thickets of sloe and broom: the only cover there is.
            Biome::Steppe => Some(170),
            Biome::Savanna => Some(150),
            Biome::Swamp => Some(80),
            // A dead wood keeps its scrub: dead standing timber does not
            // stop things growing under it, and the bog's few bushes are
            // most of what stands up out of it at all.
            Biome::DeadForest => Some(110),
            Biome::Bog => Some(140),
            _ => None,
        }
    }

    /// One stand of wild wheat per this many columns, or `None` where
    /// cereal does not grow.
    ///
    /// **The only source of seed in the world**, so this table decides
    /// where farming is possible at all -- and it is deliberately not
    /// everywhere. Wild einkorn is a plant of open, warm, dry country:
    /// the savanna first, the meadow after it, the dry edge of a
    /// woodland last. It is absent from every cold and every wet biome,
    /// which means a player who starts in the north has to walk south
    /// before they can plant anything, and that walk is the price of
    /// the first field.
    ///
    /// Rarer than berries everywhere it grows, because it is a *thing
    /// to find* rather than a thing to eat: one stand is a handful of
    /// seed, and a handful of seed is a field. See
    /// `types::BLOCK_WILD_WHEAT`.
    fn wild_wheat_spacing(self) -> Option<u32> {
        match self {
            // The savanna is where it comes from, and it is still the
            // richest -- but thinner than it was, because the savanna has
            // cotton to find now too (`wild_cotton_spacing`), and a place
            // with every wild crop at its thickest is a place a player
            // never has to leave.
            Biome::Savanna => Some(170),
            Biome::Plains => Some(190),
            // **The steppe is where the wild grasses of bread grow thickest**,
            // as they did on the Earth: the cereals were first gathered off
            // open, dry grassland, not out of a wood.
            Biome::Steppe => Some(120),
            Biome::Hills => Some(210),
            // The dry edge of a wood, and nothing under a closed canopy.
            Biome::Forest => Some(320),
            _ => None,
        }
    }

    // ---- savanna ----

    /// One stand of wild cotton per this many columns, or `None` where it
    /// does not grow.
    ///
    /// **The savanna and nowhere else**, and that is the whole of what
    /// makes it a reason to go there: the plant cloth is spun from grows
    /// wild in hot, open country, so a player who wants to grow it has to
    /// walk to where it grows first -- the wheat's arrangement, one
    /// climate further south. About as common as the wheat beside it,
    /// because what a stand gives is seed and a field is made from a
    /// handful. See `types::BLOCK_WILD_COTTON`.
    fn wild_cotton_spacing(self) -> Option<u32> {
        match self {
            Biome::Savanna => Some(160),
            _ => None,
        }
    }

    /// One termite mound per this many columns, or `None` where none
    /// stands. See `place_termite_mounds` for what the ground refuses.
    ///
    /// Savanna only: the insect that builds them wants heat and a dry
    /// season, and a mound anywhere else would be a savanna's landmark in
    /// the wrong country.
    ///
    /// **Set from what stands, not from what is rolled.** The ground
    /// refuses about half the rolls -- a slope, a pond, a cave, a bush in
    /// the way -- so the number here is not the distance a player walks. Measured by `termite_mounds_stand_on_level_dry_turf_and_are_a_long_walk_apart`
    /// at five hundred: 18.8 mounds in 20,480 columns, one per 1,092 --
    /// a square thirty-three blocks on a side with a mound in it, which
    /// on an open plain is out of sight of the next one more often than
    /// not, and a landmark nobody can see from the last one is not
    /// helping anybody find their way. At three hundred and forty the
    /// same test measures 31 mounds in the same columns, one per 661:
    /// usually one on the horizon, rarely two.
    fn termite_mound_spacing(self) -> Option<u32> {
        match self {
            Biome::Savanna => Some(340),
            _ => None,
        }
    }

    /// One flower per this many columns.
    ///
    /// Pure decoration, and the only block in the game that is. What it
    /// buys is that a meadow stops reading as a texture: the eye needs
    /// something with a colour that is not green to know it is looking
    /// at ground rather than at a surface.
    ///
    /// **A third of what it was** ("слишком много цветов"): at one column in
    /// nineteen a meadow was a flower bed, and a flower stopped being the
    /// thing that catches the eye. Rarer flowers in thicker grass
    /// (`grass_spacing`) is what a real meadow looks like from standing
    /// height.
    fn flower_spacing(self) -> Option<u32> {
        match self {
            Biome::Plains => Some(57),
            // Chalk downs are the flowery grassland of the temperate world;
            // a steppe flowers less and further apart.
            Biome::Hills => Some(48),
            Biome::Steppe => Some(80),
            Biome::Forest | Biome::BirchForest => Some(93),
            // Few. A flower is what makes open country read as a meadow,
            // and dry grassland is the one open country that should not.
            Biome::Savanna => Some(291),
            Biome::Swamp => Some(111),
            Biome::Taiga => Some(180),
            _ => None,
        }
    }

    // ---- the wild plants ----
    //
    // See `types::BLOCK_FIREWEED` for what each is for, and
    // `place_ground_cover` for the order they are rolled in. Each table is
    // where the plant grows in the real country the biome stands for, and
    // how thick is set against the grass and the berries round it.

    /// Whether this biome's woods have a floor: under their crowns the ground
    /// cover is the forest's, not the meadow's. See `under_canopy`.
    ///
    /// The four living woods. Not the dead forest, whose snags have no crown
    /// to shade anything, and not the savanna, whose acacias stand in their
    /// own grass a couple of hundred columns apart.
    /// One patch of fallen leaves per this many *shaded* columns of floor
    /// that the ferns, berries and sticks left, or `None` where no broadleaf
    /// stands. Thick: most of a broadleaf floor is leaves. A taiga's needles
    /// are not litter anyone sweeps up, and a savanna's acacias stand too far
    /// apart to shade a floor.
    fn leaf_litter_spacing(self) -> Option<u32> {
        match self {
            Biome::Forest | Biome::BirchForest => Some(2),
            Biome::Swamp => Some(4),
            _ => None,
        }
    }

    fn has_forest_floor(self) -> bool {
        matches!(self, Biome::Forest | Biome::BirchForest | Biome::Taiga | Biome::Swamp)
    }

    /// One fern per this many shaded columns: the forest floor's cover.
    ///
    /// **Thinner than the meadow's grass and about as thick as the wood's
    /// grass was**, so a wood's floor is not suddenly barer than it looked --
    /// it is a different green. A taiga's is thinnest: needles smother it.
    fn fern_spacing(self) -> Option<u32> {
        // Thicker with the grass, for the same request: the floor under a
        // closed crown is ferns, and one in five was a floor with gaps.
        match self {
            Biome::Forest => Some(3),
            Biome::BirchForest => Some(3),
            Biome::Swamp => Some(4),
            Biome::Taiga => Some(5),
            _ => None,
        }
    }

    /// One bilberry per this many shaded columns.
    ///
    /// **A find, like the bush**, and commonest where the bush is rarest: the
    /// taiga, which has little else to eat (`berry_spacing` gives it a bush in
    /// a hundred and fifty), and the birch wood. An oak wood's floor is too
    /// rich for it and has the bush.
    fn bilberry_spacing(self) -> Option<u32> {
        // **Every number here is three times what it was** ("сделай ягод
        // в 3 раза меньше"). Berries were the food a player never had to
        // think about: a walk through any wood filled the pack, and the
        // hunt -- the food that costs a decision -- was optional. See
        // `BERRY_THINNING`.
        match self {
            Biome::Taiga => Some(45 * BERRY_THINNING),
            Biome::BirchForest => Some(60 * BERRY_THINNING),
            Biome::Forest => Some(110 * BERRY_THINNING),
            _ => None,
        }
    }

    /// One bracken per this many columns of a wood, shaded or open.
    ///
    /// The light woods most -- bracken is what fills a birch wood's floor --
    /// and fewer under oak and fir.
    fn bracken_spacing(self) -> Option<u32> {
        match self {
            Biome::BirchForest => Some(20),
            Biome::Forest => Some(32),
            Biome::Taiga => Some(45),
            _ => None,
        }
    }

    /// One fireweed per this many open columns.
    ///
    /// **The clearing's plant**: rolled only where no crown is overhead, so it
    /// stands in the gaps of a wood and along its edges -- and on a plain,
    /// rarely, where a wood once was. Thickest in the north, as it is.
    fn fireweed_spacing(self) -> Option<u32> {
        match self {
            Biome::Taiga => Some(28),
            Biome::BirchForest => Some(32),
            Biome::Forest => Some(45),
            Biome::Plains => Some(260),
            _ => None,
        }
    }

    /// One nettle per this many open columns away from a river.
    ///
    /// Rich, damp ground at the edge of a wood; commonest in a swamp's open
    /// ground, rarest on a dry plain.
    fn nettle_spacing(self) -> Option<u32> {
        match self {
            Biome::Swamp => Some(60),
            Biome::Forest => Some(120),
            Biome::BirchForest => Some(150),
            Biome::Plains => Some(400),
            _ => None,
        }
    }

    /// ...and on a river's bank, where nettles really are: one in this many.
    ///
    /// **The fibre country, again**: the reed bed is at the water and the
    /// nettle bed a stride up the bank, so a riverbank is where a player goes
    /// for cord, with a knife.
    fn nettle_bank_spacing(self) -> Option<u32> {
        match self {
            Biome::Plains
            | Biome::Steppe
            | Biome::Hills
            | Biome::Forest
            | Biome::BirchForest
            | Biome::Swamp
            | Biome::Taiga => Some(9),
            _ => None,
        }
    }

    /// One wild strawberry per this many open columns.
    ///
    /// The bilberry's twin on the sunny side: the edges and clearings of the
    /// light woods, and a meadow now and then.
    fn strawberry_spacing(self) -> Option<u32> {
        // **Every number here is three times what it was** ("сделай ягод
        // в 3 раза меньше"). Berries were the food a player never had to
        // think about: a walk through any wood filled the pack, and the
        // hunt -- the food that costs a decision -- was optional. See
        // `BERRY_THINNING`.
        match self {
            Biome::BirchForest => Some(50 * BERRY_THINNING),
            Biome::Forest => Some(60 * BERRY_THINNING),
            Biome::Taiga => Some(110 * BERRY_THINNING),
            Biome::Plains => Some(160 * BERRY_THINNING),
            Biome::Hills => Some(150 * BERRY_THINNING),
            _ => None,
        }
    }

    /// One plantain per this many open columns.
    ///
    /// **Everywhere people and animals walk**, which in a world with no paths
    /// is the open grassland first. On the savanna's dry turf too, thinly.
    fn plantain_spacing(self) -> Option<u32> {
        match self {
            Biome::Plains | Biome::Hills => Some(40),
            Biome::Steppe => Some(60),
            Biome::Forest | Biome::BirchForest => Some(80),
            Biome::Swamp => Some(90),
            Biome::Taiga => Some(130),
            Biome::Savanna => Some(170),
            _ => None,
        }
    }

    /// One cattail per this many columns at a fresh waterline.
    ///
    /// **Rarer than the reeds and in the same places**, but not the bog's:
    /// a cattail is a root to eat, and the bog feeds nobody
    /// (`berry_spacing`).
    fn cattail_spacing(self) -> Option<u32> {
        match self {
            Biome::Swamp => Some(7),
            Biome::River => Some(12),
            Biome::Plains | Biome::Steppe | Biome::Hills | Biome::Forest | Biome::BirchForest => Some(18),
            _ => None,
        }
    }

    /// One giant reed per this many columns of the waterline, or `None`.
    ///
    /// **The cattail's place, one climate south**: where the cattail stops,
    /// at the savanna and the desert, the arundo starts, so a river bank is
    /// never without a tall plant and never has both. **Thick, one
    /// waterline column in three**, because hot country has so little
    /// waterline that anything thinner is no reed bed at all: measured over
    /// 96 chunks of each at one in six and one in four, the savanna's 114
    /// columns at the water grew 3 reeds and the desert's 90 grew 13. See
    /// `types::BLOCK_ARUNDO`.
    fn arundo_spacing(self) -> Option<u32> {
        match self {
            Biome::Savanna => Some(3),
            Biome::Desert => Some(3),
            _ => None,
        }
    }

    /// One stand of wild millet per this many columns, or `None`.
    ///
    /// **The savanna, and the desert only where it is not sand**: millet is
    /// the dry country's grain, so it grows where wild wheat thins out and
    /// wild cotton stands, a little rarer than either -- the savanna now has
    /// three wild crops, and a place with all three at their thickest would
    /// be a place a player never leaves. See `types::BLOCK_WILD_MILLET`.
    fn wild_millet_spacing(self) -> Option<u32> {
        match self {
            Biome::Savanna => Some(200),
            Biome::Desert => Some(260),
            _ => None,
        }
    }

    /// One sundew per this many columns: the bog and only the bog.
    ///
    /// Thick enough that a player crossing a bog sees red dots at their feet
    /// and learns what they mean -- peat under the turf -- in the first one.
    fn sundew_spacing(self) -> Option<u32> {
        match self {
            Biome::Bog => Some(8),
            _ => None,
        }
    }

    /// One root plant per this many columns.
    ///
    /// **Rarer than flowers and in fewer places**, which is the whole of
    /// what makes it worth looking down: a meal you trip over every
    /// twenty paces is a meal nobody has to find. It wants damp ground
    /// and shade -- the forest floor and the marsh are thick with them,
    /// the plains have some, and a steppe or a tundra has none, because
    /// a root that grew everywhere would make the animals decoration.
    ///
    /// Thinned with the berries in 1.5 and for the same reason -- see
    /// `berry_spacing`. The marsh keeps the best of it, which is the one
    /// argument for going into a marsh.
    ///
    /// Thinned again with the berries, and by the same half. The marsh
    /// keeps its edge over everything else -- the ratio between the
    /// three is what says where to dig, and it is the ratio rather than
    /// the numbers that makes the marsh worth being wet for.
    fn root_spacing(self) -> Option<u32> {
        match self {
            Biome::Forest | Biome::BirchForest => Some(117),
            Biome::Swamp => Some(93),
            Biome::Plains | Biome::Hills => Some(172),
            Biome::Steppe => Some(150),
            _ => None,
        }
    }

    /// One stand of reeds per this many columns, at the waterline.
    ///
    /// Only where there is fresh water to stand in: a marsh, a river
    /// bank, the shore of a lake. Not the sea -- reeds in salt water is
    /// the sort of detail that gets noticed for being wrong, and the
    /// beach already has its own material.
    fn reed_spacing(self) -> Option<u32> {
        match self {
            Biome::Swamp => Some(6),
            // As thick as the marsh. Standing water is standing water,
            // and reeds are what grows in it at any temperature -- this
            // is the one plant the cold does not drive out.
            Biome::Bog => Some(6),
            Biome::River => Some(9),
            Biome::Plains | Biome::Steppe | Biome::Hills | Biome::Forest | Biome::BirchForest => Some(14),
            _ => None,
        }
    }

    /// One fallen trunk per this many columns.
    ///
    /// Only where trees stand or stood. A log lying in a meadow with no
    /// wood in sight is a puzzle rather than a detail.
    ///
    /// **The living woods were nearly bare of them, and that is what
    /// "сделай поваленные деревья которые легко рубить" is about.** One
    /// roll per four hundred and twenty columns sounds frequent and is
    /// not: a trunk is three to six cells long and each of those cells
    /// has to pass the ground under it, so most rolls lay two or three
    /// logs. **Measured over twelve solid chunks of oak wood: sixteen
    /// cells of deadfall in the whole sample, against thirty-six at two
    /// hundred and sixty** -- one trunk a chunk rather than one every
    /// three, which is a wood you have to walk a little way into rather
    /// than a wood with no fallen wood in it.
    ///
    /// A fallen trunk is the one wood in the world a player without an
    /// axe can take (`BlockDef::felled` -- four and a half seconds by
    /// hand, against a standing trunk that will not open at all), so
    /// this number decides whether the first hour has timber in it.
    ///
    /// **The decision this is meant to create** is the one the player
    /// named: a standing tree is nine seconds and an axe you have not
    /// made yet, a fallen one is four and a half seconds and your hands,
    /// and the fallen one has to be found. Making them common enough to
    /// *stumble* on would delete that; making them rarer than the axe
    /// would delete it the other way. See
    /// `a_fallen_trunk_is_the_wood_a_player_without_an_axe_can_take`.
    ///
    /// **A live wood stays below the dead one and the bog**, which is
    /// the ordering those two rows already argue for: deadfall is what
    /// has stopped being replaced, and a wood with living trees in it
    /// replaces most of what comes down. One hundred and fifty was tried
    /// and it puts one and three quarter trunks in every chunk, at which
    /// point a live oak wood is strewn with more dead timber than the
    /// burnt one next to it.
    ///
    /// Rejected: leaving the woods alone and only shortening `felled`.
    /// That makes the fallen trunk cheaper without making it a *place*,
    /// and a mechanic nobody has to walk to is a number, not a choice.
    fn deadfall_spacing(self) -> Option<u32> {
        match self {
            Biome::DeadForest => Some(220),
            // Commoner than in the dead forest, for the same reason the
            // sticks are: sodden ground does not hold a root, so what
            // grows here falls over.
            Biome::Bog => Some(180),
            Biome::Forest => Some(260),
            // A birch wood had none, as it had no sticks: the row was
            // never written. Slightly thinner than the oak wood's, for
            // the same reason its sticks are -- the trees stand wider
            // apart.
            Biome::BirchForest => Some(290),
            // Thinner than the broadleaf woods: a fir holds its root in
            // thin soil better than an oak does, and a taiga a player
            // crosses should still be the biome where the wood is
            // standing rather than lying.
            Biome::Taiga => Some(380),
            // A swamp had none either, and it is the wettest ground with
            // trees on it outside the bog -- the bog's argument at half
            // strength, because a swamp's trees are alive.
            Biome::Swamp => Some(340),
            _ => None,
        }
    }
}

/// Gradient past which nothing stays on the ground but the rock it is
/// made of.
///
/// In blocks per block, so 1.0 is exactly forty-five degrees. 1.25 is
/// about fifty-one, which is past what even scree holds at.
const ROCK_SLOPE: f32 = 1.25;
/// ...and where the soil is thin rather than gone.
///
/// 0.7 is thirty-five degrees, which is not a number picked to look
/// right: it is the angle of repose, the steepest a heap of loose
/// material sits at before it slides. Soil on a slope is exactly that
/// heap, so it is the angle where a hillside stops holding its cover.
const BANK_SLOPE: f32 = 0.7;

/// Thresholds on the shared deposit field: above the first is clay,
/// below the second is gravel, and the gap between them keeps the two
/// from ever touching. See `clayey` and `gravelly`.
const CLAY_DEPOSIT: f64 = 0.22;
const GRAVEL_DEPOSIT: f64 = -0.20;

/// The alluvial clay: the layers of it lying between the soil and the rock
/// of a floodplain. See `WorldGen::clay_bed`.
///
/// **Four at the thickest.** A bed deep enough to stand in would be a
/// second kind of ground rather than a band in a bank, and the whole point
/// of the bed is that it is *read* -- a stripe under the turf of a bank the
/// water has cut, the thing that says "dig here" from across the river.
/// Four layers under the two of soil that are left over it
/// ([`CLAY_BED_SOIL`]) is a band twice the depth of the earth above it,
/// which is what a river terrace looks like where a stream has cut into it.
const CLAY_BED_MAX: i32 = 4;
/// How far above its own waterline the ground can stand before the clay
/// under it has thinned to nothing.
///
/// **Twenty-six blocks, measured off the column's water and not off the
/// sea.** Alluvium is laid by water that stood here, so the floor of a
/// basin holding a lake at height 110 is as much a clay floor as a river
/// terrace at 66 -- that is what "the bed of an old lake" means, and using
/// the sea's level instead would have said there are no old lakes in the
/// hills. What the number buys is the other half: a hillside twenty-six
/// blocks above any water it can see has no bed at all, whatever the field
/// says, so the clay stops at the foot of the hills instead of climbing
/// them like a paint job.
const CLAY_BED_RISE: f64 = 26.0;
/// How far up the alluvium field a low, flat column has to read before a
/// bed is laid at all -- and how fast the bed swells past that line.
///
/// The edge is what makes the bed **wedge out** rather than end: the field
/// crosses the threshold somewhere, and where it crosses, the bed is one
/// layer thick and then nothing. A player walking out of a floodplain sees
/// the stripe in the bank narrow and disappear, which is what a bed pinching
/// out against a rise looks like.
const CLAY_BED_EDGE: f64 = 0.06;
/// See [`CLAY_BED_EDGE`]. Eight, so the field's own top (about 0.55 where
/// two octaves agree) reaches the fourth layer and most of the bed is one to
/// three -- a sheet of one thickness would be the paint job again.
const CLAY_BED_SWELL: f64 = 8.0;
/// How much of the bed one block of *rise* to a neighbour takes away, and
/// past how many blocks there is no bed at all.
///
/// ## Why the uphill step and not the slope
///
/// Every other rule about what the ground is made of reads `slope_from` --
/// the central-difference gradient, which asks "is this place steep". For
/// the clay that is the wrong question, and it was asked first and had to
/// be changed: the gradient at the brink of a cut bank is enormous, because
/// one neighbour is six blocks down, so the lip of every terrace failed the
/// test. Which meant the bed existed only where nothing had ever cut it --
/// and a bed nothing has cut is a bed no player will ever see, since a
/// buried layer is seen in a *face* or not at all. Measured: with the slope
/// rule, a ten-thousand-block sweep found **not one** bank anywhere in the
/// world with the band standing in it.
///
/// What a floodplain actually is, is ground that is flat *and that nothing
/// rises from*: the sheet was laid by water spreading out, so a slope above
/// it is where the sheet stops, and a hole cut down through it is not. So
/// the measure is the tallest step **up** to a neighbour. A valley floor
/// reads nought; the last column before the hillside reads two or three and
/// the bed wedges out against it, which is what a bed does against a rise;
/// the brink of a cut bank reads nought and keeps its clay, and the cut is
/// the window the player reads it through.
const CLAY_BED_UPHILL: f64 = 0.12;
/// See [`CLAY_BED_UPHILL`]: four blocks of rise to a neighbour and there is
/// nothing left to lay, so the sample is not taken at all.
const CLAY_BED_UPHILL_MAX: i32 = 4;
/// How wide a patch of alluvium is: 0.009 is a couple of hundred blocks
/// across, which is a floodplain rather than a puddle and rather than a
/// province. See `WorldGen::clay_bed`.
const CLAY_BED_FREQUENCY: f64 = 0.009;
/// How much soil is left over a clay bed: the turf and one layer of earth.
///
/// **A thin skin, and it is the difference between a mechanic and a
/// statistic.** A floodplain's soil is four or five layers deep
/// (`surface_for`: flat ground keeps everything the slopes lost), and a bed
/// laid under all of it sits at a depth of five -- deeper than any bank in
/// this world is cut, deeper than a player digs to lay a floor. Measured
/// with the bed under the full soil: in a ten-thousand-block sweep the band
/// stood in open air at **five** places. It was there and it could not be
/// found.
///
/// A metre of dark earth over metres of clay is also not what a floodplain
/// is. The clay *is* the subsoil -- that is the whole reason a potter digs a
/// riverbank rather than a hilltop -- and the living soil over it is thin.
/// So where the bed is laid, the soil above it is cut back to the turf and
/// one layer, and the rest of the column's depth is clay. What the player
/// gets is the thing that was wanted: three spadefuls in a meadow and you
/// are in clay, and every bank in clay country shows the band.
///
/// **Not in a bog.** Peat is measured in layers too (`bog_soil`), the manual
/// promises two to four of them, and a bog is flat, low ground -- exactly
/// where the bed goes. A clay pan under peat is why a bog is a bog, so the
/// two stack: the peat keeps its depth and the clay lies under it.
const CLAY_BED_SOIL: i32 = 2;

/// **A planet's alluvium, at its thickest** -- the beds of clay and the
/// partings between them, together. See `WorldGen::alluvium_at`.
///
/// Eight, and twice [`CLAY_BED_MAX`] for the reason the stack exists: a face
/// four deep holds one bed and one parting, which is a stripe and not a
/// sequence. Eight holds two or three beds, which is the most a bank cut by
/// a river this size ever shows, and it is taken out of the rock under the
/// soil like the band was -- the ground stands where it stood.
const ALLUVIUM_MAX: i32 = 8;
/// See [`ALLUVIUM_MAX`]: the bed's swell past its edge, twice the band's, so
/// it wedges out over the same few columns the band did and reaches the
/// same share of its depth where the field is high.
const ALLUVIUM_SWELL: f64 = 16.0;
/// How many heights one roll of the beds covers. See `alluvium_at`.
///
/// Sixteen: two to five beds and their partings, more than any bank shows,
/// so nobody reads the period -- and a power of two, so it is a shift.
const ALLUVIUM_PERIOD: i32 = 16;
/// How far the whole stack is lifted or dropped across the country, in
/// blocks, and over how far that turns. Two blocks over a couple of hundred:
/// a face thirty long dips by a block, the valley over has its beds two
/// higher, and no two columns side by side ever disagree by more than one.
const ALLUVIUM_DIP: f64 = 2.5;
const ALLUVIUM_DIP_FREQUENCY: f64 = 0.006;
/// How wide a lens of sand in a parting is, about forty blocks, and how far
/// up its field a parting has to read to be sand rather than silt.
///
/// Measured rather than chosen to look right: with the lean below, a little
/// under half the parting cells come out sand (46% over four kilometres of
/// a small planet), so a face of three partings nearly always shows both --
/// and silt is still the commoner, which is what a floodplain's partings are.
const ALLUVIUM_LENS_FREQUENCY: f64 = 0.025;
const ALLUVIUM_SAND: f64 = 0.08;
/// How much each parting's own roll moves it toward or away from sand, so a
/// stack does not have all its sand in one parting and all its silt in the
/// next wherever the lens field stands.
const ALLUVIUM_LEAN: f64 = 0.5;

/// The deep clay: a parting of it lying on top of the sandstone, under the
/// limestone. See `Beds::at`.
///
/// **Where it is, is the whole argument.** The three beds of the basement
/// (`BED_LIMESTONE`) were laid by a sea that came and went, and what a sea
/// leaves when it goes quiet is mud. So the clay is *at a boundary* -- the
/// one between the sandstone and the limestone over it -- and not a scatter
/// through the rock: a player who finds it at one place in a gallery finds
/// it again by driving along that level, which is a decision about which way
/// to dig. A scatter would be a thing you trip over.
const CLAY_LENS_MAX: i32 = 3;
/// How far up the lens field a column has to read before a parting is there
/// at all, and how fast it swells past that. Measured (`probe_clay`): a
/// parting under 22% of the world's columns, of one to three layers -- "the
/// shaft that happens to land on it" rather than "every shaft", and rarer
/// than that would be a thing a player hears about and never meets.
const CLAY_LENS_EDGE: f64 = 0.24;
/// See [`CLAY_LENS_EDGE`].
const CLAY_LENS_SWELL: f64 = 7.0;
/// How wide a lens is: 0.013 is roughly a hundred and fifty blocks, so a
/// gallery driven along the parting stays in it for a while and then runs
/// out of it.
const CLAY_LENS_FREQUENCY: f64 = 0.013;

#[cfg(test)]
thread_local! {
    /// Both of the clay's rules off on this thread, for
    /// `what_the_landforms_cost_a_chunk` to price them in one binary. Same
    /// pattern as `lips::LIPS_OFF`, and here for a sharper reason: what the
    /// clay adds to a chunk is a noise sample a column and one integer
    /// compare a cell, and a machine with anything else running on it moves
    /// a debug timing by a tenth between runs -- several times what is
    /// being measured. Two builds cannot answer the question; one binary
    /// timing both in the same minute can.
    pub(super) static CLAY_OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The tors, the combes and the river terraces off on this thread
    /// (`landforms`, "What makes a place a place"): the ground as it was
    /// before them, for the prints that hold the rest of it still and for
    /// `what_the_landforms_cost_a_chunk`.
    pub(super) static PLACES_OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// A planet's biome borders drawn as lines on this thread, as they were
    /// before `biome_wobble`: the "before" its test measures against.
    pub(super) static BIOME_LINES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Is the clay switched off on this thread? Always false outside the tests.
#[inline]
fn clay_off() -> bool {
    #[cfg(test)]
    {
        CLAY_OFF.with(std::cell::Cell::get)
    }
    #[cfg(not(test))]
    {
        false
    }
}

/// Whether a planet's alluvium is laid as a stack of beds (`alluvium_at`):
/// true unless **`PRIMITIVE_ALLUVIUM=0`**, which lays the one band of clay
/// every world had before it, to the block. Read once for the life of the
/// process, so no chunk of one world is laid both ways.
///
/// `ranges::reworked`'s kind of hook and for its reason: the "before" of a
/// picture of a bank is one variable away in the same binary, instead of an
/// older tree nobody checks out again.
fn alluvium_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| !std::env::var("PRIMITIVE_ALLUVIUM").is_ok_and(|v| v.trim() == "0"))
}

/// How steep a column is, from the heights of its four neighbours.
///
/// The central-difference gradient magnitude: the same measure a
/// heightmap-shading or a hydrology tool would use, and the reason its
/// units mean something -- 1.0 is a forty-five degree face, whatever
/// direction it runs in.
///
/// A gradient rather than the largest single step, because the number
/// decides what the ground is *made of* and a maximum flickers: one
/// cell of noise beside an otherwise gentle slope would put a patch of
/// bare rock in the middle of a meadow. Central differences ask "is
/// this place steep" rather than "is any step from it steep".
#[inline]
fn slope_from(east: i32, west: i32, south: i32, north: i32) -> f32 {
    let dx = (east - west) as f32 * 0.5;
    let dz = (south - north) as f32 * 0.5;
    (dx * dx + dz * dz).sqrt()
}

/// What a column is made of, once the shape of the ground has had its
/// say over the climate.
///
/// Three rules, and each of them is something you can walk up to and
/// check:
///
/// * **Under water the material follows the depth.** Sand in the
///   shallows, silt over the shelf, bare rock below it. A single sandy
///   sea floor from the beach to the abyss is the one part of the old
///   generator that gave itself away the moment anyone swam out.
/// * **A slope sheds what is on it.** Soil, sand and snow all need a
///   surface gentle enough to rest on; past that the ground is the rock
///   underneath, which is what turns a mountainside into a face and a
///   steep coast into a cliff rather than a beach standing on its end.
/// * **Soil collects where the ground is flat.** Deep on a floodplain,
///   a skin on a hillside. This is only visible once you dig, which is
///   exactly when a world stops being a picture of one.
fn surface_for(height: i32, biome: Biome, slope: f32) -> Surface {
    if height < SEA_LEVEL {
        let depth = SEA_LEVEL - height;
        return if depth <= 3 {
            // The surf zone: sand, and the same sand the beach above it
            // is made of, so the waterline is not a material boundary.
            Surface { top: BLOCK_SAND, filler: BLOCK_SAND, soil: 3 }
        } else if depth <= 10 {
            // The shelf. Silt over the sand it was washed off.
            Surface { top: BLOCK_DIRT, filler: BLOCK_SAND, soil: 3 }
        } else {
            // Past the shelf break nothing settles.
            Surface { top: BLOCK_STONE, filler: BLOCK_STONE, soil: 0 }
        };
    }

    let mut surface = biome.surface();

    // The waterline is the exception to all of it: a beach is where
    // loose material *collects*, however abruptly the ground behind it
    // climbs, and a strip of sand at the foot of a cliff is a real
    // place rather than an oversight.
    if height <= SEA_LEVEL + 2 && surface.top == BLOCK_SAND {
        return surface;
    }

    let bare = Surface {
        top: BLOCK_COBBLESTONE,
        filler: BLOCK_STONE,
        soil: 1,
    };
    if slope >= ROCK_SLOPE {
        return bare;
    }

    if slope >= BANK_SLOPE {
        // Snow and sand are the two that go first: neither has any grip
        // at all. Turf holds on for a while yet, on its roots.
        if matches!(surface.top, BLOCK_SNOW | BLOCK_SAND) {
            return bare;
        }
        surface.soil = 2;
    } else if slope < 0.35 {
        // Flat ground, and the only place with more soil than the old
        // fixed depth: a valley floor is where everything the slopes
        // lost ends up.
        surface.soil = DIRT_DEPTH + 1;
    }
    surface
}

impl WorldGen {
    pub fn new(seed: u32) -> Self {
        Self::with_preset(seed, Preset::Normal)
    }

    /// The generator for a seed *and* a preset.
    ///
    /// The noise fields are built whichever preset this is, and the test
    /// world uses none of them. That is deliberate: they cost a handful
    /// of microseconds at startup, and the alternative -- an enum whose
    /// variants carry different data -- would put a `match` in front of
    /// every field access in this file for the sake of one world that
    /// does not read them.
    pub fn with_preset(seed: u32, preset: Preset) -> Self {
        Self::with_zone(seed, preset, Zone::default())
    }

    /// The generator for a seed, a preset and a place on the planet. See
    /// `Zone`: a world laid in the tropics and one laid in the north are two
    /// worlds with one seed, as surely as two presets are.
    pub fn with_zone(seed: u32, preset: Preset, zone: Zone) -> Self {
        Self::with_scale(seed, preset, zone, Self::new_worlds_scale())
    }

    /// The generator a world made now is drawn by: the Earth's scale, with
    /// its landforms.
    ///
    /// **The tests can ask for an older one**, with
    /// `PRIMITIVE_TEST_SCALE=regional` or `=earth`: every generator test then
    /// runs against a world from before that change, which is how a test the
    /// new generator broke is told from one something else broke in the same
    /// week.
    /// Read only in a test build; a game never has the variable to read.
    #[cfg(test)]
    fn new_worlds_scale() -> Scale {
        std::env::var("PRIMITIVE_TEST_SCALE").ok().and_then(|name| Scale::parse(&name)).unwrap_or(Scale::Landforms)
    }

    #[cfg(not(test))]
    fn new_worlds_scale() -> Scale {
        Scale::Landforms
    }

    /// The generator for a world drawn at a given scale. Every new world is
    /// `Scale::Earth`; a world made before that scale existed is
    /// `Scale::Regional` for ever, because its saved edits stand on the
    /// ground that scale drew. See `Scale`.
    pub fn with_scale(seed: u32, preset: Preset, zone: Zone, scale: Scale) -> Self {
        Self::with_planet(seed, preset, zone, scale, PlanetSize::default())
    }

    /// The generator for a world drawn at a scale on a planet of a size.
    /// The size is read only by `Scale::Planet`: every other scale is a
    /// plane, and a plane has no lap to be the size of. See `planet`.
    pub fn with_planet(seed: u32, preset: Preset, zone: Zone, scale: Scale, size: PlanetSize) -> Self {
        Self::laid_at(seed, preset, zone, zone.degrees(), scale, size, true)
    }

    /// **A world as it is played**: `with_planet`, landed where the player
    /// chose from orbit if they chose (`planet::WorldGen::landed_at`) --
    /// and, when they did, without first making the search that a world
    /// laid by its zone makes for its coast.
    ///
    /// That search (`planet::WorldGen::landing`) walks the zone's parallel
    /// out to a quarter of the planet's way round and, finding nothing,
    /// half of it, a column every two kilometres; on the Earth-sized
    /// planet that is tens of thousands of columns, each a full read of
    /// the plates, the ranges and the climate. `with_planet(..).landed_at(..)`
    /// made it and then threw its answer away, because a landing moves
    /// the origin wherever the search had put it -- and it was made on the
    /// server at every start, twice on the client's main thread when the
    /// world arrived, and once more under the forming planet. Measured on
    /// the owner's seed (release, the same busy machine): an Earth-sized
    /// `with_planet` took 2.8 s before the continents and ranges came in and
    /// well over a minute after -- the loading screen that "hangs, and then
    /// crashes", the window not answering while the main thread made the
    /// same search twice.
    ///
    /// Without a landing, or off a planet, this is exactly
    /// `with_planet(..).landed_at_if(landing)`; with one, the same world --
    /// `a_landed_world_is_cut_the_same_without_the_zones_search` holds it.
    pub fn with_planet_landed(
        seed: u32,
        preset: Preset,
        zone: Zone,
        scale: Scale,
        size: PlanetSize,
        landing: Option<(f64, f64)>,
    ) -> Self {
        match landing {
            Some((latitude, longitude)) if scale == Scale::Planet => {
                Self::laid_at(seed, preset, zone, zone.degrees(), scale, size, false).landed_at(latitude, longitude)
            }
            _ => Self::with_planet(seed, preset, zone, scale, size).landed_at_if(landing),
        }
    }

    /// **A planet's world made now**: landed near the player's mark
    /// (`landed_near`), or -- with no mark -- laid by the zone in a bounded
    /// search (`settled_near_zone`). Never the unbounded searches of
    /// `with_planet_landed`, which a save made before the origin was stored
    /// still has to be cut with, once. Off a planet, `with_planet`.
    pub fn laid_new(
        seed: u32,
        preset: Preset,
        zone: Zone,
        scale: Scale,
        size: PlanetSize,
        landing: Option<(f64, f64)>,
    ) -> Self {
        Self::laid_new_in(Edition::for_new_worlds(), seed, preset, zone, scale, size, landing)
    }

    /// `laid_new` in an `edition` other than the newest: how a world made
    /// before the newest edition was laid -- what a scenario of an owner's
    /// old world has to stand in (`scenario::stones_tests`), since a world
    /// with no folder is otherwise made now, in the newest.
    pub fn laid_new_in(
        edition: Edition,
        seed: u32,
        preset: Preset,
        zone: Zone,
        scale: Scale,
        size: PlanetSize,
        landing: Option<(f64, f64)>,
    ) -> Self {
        if scale != Scale::Planet {
            return Self::with_planet(seed, preset, zone, scale, size);
        }
        // **The cut is searched in the edition the world is drawn in.** It
        // was searched in the first, on the grounds that the search asks of
        // the coast and the zone and the networks move neither -- but the
        // newest edition moves the coast itself: its rifts fray a continent's
        // edge (`plates::rift_fringe`) and its ice and volcanoes lay ground
        // on the country (`land_before_rivers`). Measured on seed 4242, the
        // Large planet landed at (0, 20): the first edition's ground at the
        // landing 98, the newest's 18 -- open sea, and the spawn search read
        // its three kilometres of water for a minute and a half of a debug
        // build and woke the player at the origin with no room for a body.
        //
        // The search's own question is still cheap in the newest edition:
        // `coarse_ground` is the slow fields and the coast spline before any
        // river, and no drainage region is built for it (the regions are
        // what made a sample of the networks seconds apiece,
        // `catchments::what_one_region_costs`). Rejected: searching in the
        // first edition and checking the answer in the newest, which is a
        // second search whenever the two disagree -- and a rift coast is
        // exactly where they do.
        let unlaid = Self::laid_at(seed, preset, zone, zone.degrees(), scale, size, false).in_edition(edition);
        // No seam is asked for while the origin is being placed
        // (`without_seam`): it is the world's, and found for where the
        // world ends up.
        Self::without_seam(|| {
            let mut laid = match landing {
                Some((latitude, longitude)) => unlaid.landed_near(latitude, longitude),
                None => unlaid.settled_near_zone(),
            };
            // ...and kept off the drainage regions' borders, so the spawn
            // search round it builds one region and not four
            // (`clear_of_region_borders`).
            if laid.catchments() && preset != Preset::Test {
                laid.planet_origin = laid.clear_of_region_borders(laid.planet_origin);
            }
            laid
        })
    }

    /// **The generator of a world whose origin is already known** -- read
    /// back from the save, or sent by the server in `Welcome` -- with no
    /// search at all. A planet's world is its seed, its size and these
    /// three numbers; everything else `laid_at` derives is derived before
    /// the origin is placed, so it comes out the same however the origin
    /// was found. `a_world_rebuilt_from_its_origin_is_the_same_world` holds
    /// that. Off a planet the origin is not stored and this is
    /// `with_planet`.
    pub fn with_origin(seed: u32, preset: Preset, zone: Zone, scale: Scale, size: PlanetSize, origin: WorldOrigin) -> Self {
        if scale != Scale::Planet {
            return Self::with_planet(seed, preset, zone, scale, size);
        }
        let mut laid = Self::laid_at(seed, preset, zone, zone.degrees(), scale, size, false);
        laid.planet_origin = origin.planet_origin;
        laid.origin_degrees = origin.origin_degrees;
        laid.landed = origin.landed;
        laid.edition = origin.edition;
        laid.kept_seam = origin.seam.map(|path| std::sync::Arc::new(Seam::of(path)));
        laid
    }

    /// **The generator a client builds from `Welcome`**: from the origin the
    /// server sent, with no search -- or, from a server too old to send one,
    /// the way that server cut it (`with_planet_landed`).
    #[allow(clippy::too_many_arguments)]
    pub fn as_welcomed(
        seed: u32,
        preset: Preset,
        zone: Zone,
        scale: Scale,
        size: PlanetSize,
        landing: Option<(f64, f64)>,
        origin: Option<WorldOrigin>,
    ) -> Self {
        match origin {
            Some(origin) => Self::with_origin(seed, preset, zone, scale, size, origin),
            None => Self::with_planet_landed(seed, preset, zone, scale, size, landing),
        }
    }

    /// Where this world is cut from its planet: see [`WorldOrigin`].
    pub fn origin(&self) -> WorldOrigin {
        WorldOrigin {
            planet_origin: self.planet_origin,
            origin_degrees: self.origin_degrees,
            landed: self.landed,
            edition: self.edition,
            seam: self.seam().map(|seam| seam.path()),
        }
    }

    /// This generator drawing in another edition (`Edition`): for the tests
    /// and pictures that hold the two side by side, and for `laid_new`.
    pub fn in_edition(mut self, edition: Edition) -> Self {
        self.edition = edition;
        self
    }

    /// Which edition draws this world. See [`Edition`].
    pub fn edition(&self) -> Edition {
        self.edition
    }

    /// Whether this world's rivers are the drainage networks and its rock
    /// is laid by province: a planet in the `Catchments` edition, and no
    /// other world.
    pub(super) fn catchments(&self) -> bool {
        self.edition >= Edition::Catchments && self.lap.is_some()
    }

    /// Whether this world's rows are rings of their parallels and its slow
    /// fields are read on the sphere: a planet in the `Globe` edition, and
    /// no other world. See `planet`, "The globe".
    pub(super) fn globe(&self) -> bool {
        self.edition >= Edition::Globe && self.lap.is_some()
    }

    /// **The planet with no world cut from it yet**, for questions asked in
    /// the planet's own coordinates -- the overview the view from orbit
    /// draws (`planet_overview_rows`). Nothing it answers depends on where
    /// a world's origin would be, so it skips the search that puts one
    /// there; see `with_planet_landed` for what that search costs.
    pub fn planet_only(seed: u32, preset: Preset, zone: Zone, size: PlanetSize) -> Self {
        Self::laid_at(seed, preset, zone, zone.degrees(), Scale::Planet, size, false)
    }

    /// A world laid at any whole latitude, for the tests that walk the
    /// planet a degree band at a time -- which no player can, and which is
    /// the only way left to ask what each latitude is made of.
    #[cfg(test)]
    pub(crate) fn at_latitude(seed: u32, degrees: i32) -> Self {
        Self::laid_at(seed, Preset::Normal, Zone::default(), degrees, Self::new_worlds_scale(), PlanetSize::default(), true)
    }

    /// `search`: whether to look for where a planet's world is laid
    /// (`planet::WorldGen::landing`) -- `false` only when the caller is
    /// about to land it somewhere itself, or wants no world cut at all.
    fn laid_at(seed: u32, preset: Preset, zone: Zone, origin_degrees: i32, scale: Scale, size: PlanetSize, search: bool) -> Self {
        let lap = (scale == Scale::Planet).then(|| planet::Lap::new(size));
        // A distinct seed per field. Sharing one would make every field
        // peak in the same places, so biome edges, mountain ranges and
        // cave systems would all trace the same contours -- the world
        // would look like one pattern shown six times.
        let mut laid = Self {
            seed,
            preset,
            zone,
            origin_degrees,
            // Placed on the planet's row, then moved along it to land
            // below -- the fields have to exist before anything can be
            // asked where the coast is.
            planet_origin: (0, match lap {
                Some(lap) => planet::row_of(lap, origin_degrees),
                None => planet_origin_z(origin_degrees),
            }),
            landed: None,
            scale,
            lap,
            continent_noise: Field::new(seed),
            erosion_noise: Field::new(seed.wrapping_add(1)),
            ridge_noise: Field::new(seed.wrapping_add(2)),
            detail_noise: Field::new(seed.wrapping_add(3)),
            temperature_noise: Field::new(seed.wrapping_add(4)),
            humidity_noise: Field::new(seed.wrapping_add(5)),
            cave_noise_a: Field::new(seed.wrapping_add(6)),
            cave_noise_b: Field::new(seed.wrapping_add(7)),
            ore_noise: Field::new(seed.wrapping_add(9)),
            river_noise: Field::new(seed.wrapping_add(11)),
            warp_noise: Field::new(seed.wrapping_add(13)),
            ash_noise: Field::new(seed.wrapping_add(17)),
            deposit_noise: Field::new(seed.wrapping_add(23)),
            hill_noise: Field::new(seed.wrapping_add(29)),
            grain_noise: Field::new(seed.wrapping_add(0x6C1B)),
            vein_noise: Field::new(seed.wrapping_add(31)),
            lake_noise: Field::new(seed.wrapping_add(0x1A4E)),
            province_noise: Field::new(seed.wrapping_add(37)),
            mineral_noise: Field::new(seed.wrapping_add(41)),
            strata_noise: Field::new(seed.wrapping_add(43)),
            drain: [(0.0, (0.0, 1.0)); 3],
            meadow: crate::meadow::Density::Thick,
            kept_seam: None,
            // The first edition, unless the caller is making a world now
            // (`laid_new`) or rebuilding one from its origin (`with_origin`):
            // every other way in is an old save's, a test's or a picture's.
            edition: Edition::Waves,
            cave_forms: scale == Scale::Planet && cave_forms::switched_on(),
        };
        laid.drain = laid.drain_courses();
        // **The landforms change the ground, not where a world is cut from.**
        // The meridian is the first stride along the parallel whose ground is
        // low and dry by the sea, and the landforms flatten a plain into
        // that test at strides the Earth's ground failed: the dry belt's seed
        // 7 moved two thousand kilometres west to a cool coast with not one
        // palm on it, and the north's seed 0 to a beach with an island in
        // view. So a world with landforms stands where the Earth's generator
        // put the same seed and zone -- one seed, one place on the planet,
        // whichever generator draws it.
        laid.planet_origin = match scale {
            Scale::Landforms => (Self::laid_at(seed, preset, zone, origin_degrees, Scale::Earth, size, true).planet_origin.0, laid.planet_origin.1),
            // **Half a lap from the date line**, then along the parallel to
            // land, then the parallels beside it: see `planet::landing`.
            Scale::Planet if search => laid.landing(),
            Scale::Planet => laid.planet_origin,
            _ => (laid.meridian_with_land(), laid.planet_origin.1),
        };
        laid
    }

    /// Which meridian this world's origin stands on, in blocks east of the
    /// planet's own.
    ///
    /// **A world laid away from the planet's origin can be laid in an
    /// ocean, and the origin used to be exempt from that by construction.**
    /// Every slow field is Perlin noise read at a lattice point of its own,
    /// so all of them are zero at the planet's origin: the continent field
    /// is zero there, which is the waterline, so the planet's origin is a
    /// coast with dry land a few dozen blocks off it, and the spawn search
    /// finds that land inside its first few rings. That was the whole of
    /// why a new player never woke up treading water.
    ///
    /// It stops being true the moment a world is cut from somewhere else on
    /// the globe, which is what a seed being one planet means. Measured
    /// before this existed: a tropical world of seed 9 had no dry land at
    /// all within three kilometres of its origin, and the search fell back
    /// to the origin itself -- a player in the sea.
    ///
    /// So the row is the zone's, and the *meridian* is searched: outwards
    /// from the planet's own in `STRIDE` steps, taking the first that has
    /// dry land on it. Three things about that, each of which was the
    /// alternative:
    ///
    /// * **Outwards from zero, nearest first**, so a world laid at the
    ///   planet's own latitude keeps the planet's own origin and nothing
    ///   that stands on a disk today moves a block (`PLANET_ORIGIN_DEGREES`).
    /// * **Along the meridian and never along the row.** The row is the
    ///   latitude, and the latitude is the whole of what the zone promised.
    ///   A search that was free to move north would answer "the tropics"
    ///   with a temperate coast, which is the form lying.
    /// * **One column read a step, not a spawn judgement.** What is being
    ///   looked for here is a *continent*, and the three kilometres of
    ///   ring search that follows is what looks for somewhere to stand on
    ///   it. A full judgement at every step would cost five times as much
    ///   to answer the same question worse -- an island the stride steps
    ///   over is found by the ring search anyway.
    ///
    /// **A low coast, not any land**, and both halves came out of
    /// measurements rather than feelings. The planet's own origin is a
    /// coast in middling hills, and every promise about a first five
    /// minutes was measured on it (`scale`, the module note), so a world
    /// laid elsewhere is asked for the same kind of ground.
    ///
    /// * `LOWLAND` is the height band the temperate origin itself sits in.
    ///   Asking only for dry ground put a tropical player of seed 0 on a
    ///   mountainside with the nearest tree three hundred and forty-six
    ///   metres away, against five metres for a temperate world
    ///   (`scale_from_spawn`).
    /// * `sea_within` is the coast, asked as a question about *water*
    ///   rather than about the field that decides where water is. Height
    ///   alone is satisfied by the middle of a continent, and the middle of
    ///   a continent at the Earth's scale is hundreds of kilometres from
    ///   the sea: the beach, the reef, the palms and the fish are all
    ///   somewhere else, and the tests that look for a beach near a
    ///   tropical origin found nothing but steppe.
    ///
    /// Measured with `scale_from_spawn`, six seeds a zone, before and
    /// after: the nearest tree to a tropical spawn went from a mean of 85
    /// metres (worst 346) to 8 (worst 20), the nearest water from 57 to 35;
    /// the north went from 4 metres to 2 for a tree and from 59 to 36 for
    /// water. The temperate zone is untouched at 5 and 66, because its
    /// origin is the planet's own and this never runs for it.
    ///
    ///   Rejected: asking the continent field for a number near its own
    ///   zero. It is the honest field and it is the wrong question -- the
    ///   height spline is steep across it, so "near zero" is a strip a few
    ///   hundred metres wide, and intersecting that with `LOWLAND` left the
    ///   search taking the first sliver of shore it met, islands and
    ///   sandbars included. Tried, measured: a northern world of seed 8
    ///   woke its player in the sea.
    ///
    /// `STRIDE` is under the ring search's own reach for that last reason.
    /// The search gives up at `REACH` and takes the planet's meridian: a
    /// world with four thousand kilometres of open ocean along one parallel
    /// is not a world this can rescue, and the ring search's own fallback
    /// is the one that has always been there.
    fn meridian_with_land(&self) -> i32 {
        if self.planet_origin.1 == 0 || self.preset == Preset::Test {
            // The planet's own row, or a world with no planet under it.
            return 0;
        }
        self.meridian_on_row(self.planet_origin.1, 0, Self::MERIDIAN_REACH).unwrap_or(0)
    }

    /// How far along the parallel `meridian_with_land` looks before giving
    /// up, in blocks.
    const MERIDIAN_REACH: i32 = 4_096_000;

    /// The search `meridian_with_land` makes, along one row: outward from
    /// `home` in `STRIDE` steps as far as `reach`, the first low dry ground
    /// by the sea that is not an ocean island. A planet asks it of more than
    /// one row (`planet::WorldGen::landing`).
    fn meridian_on_row(&self, row: i32, home: i32, reach: i32) -> Option<i32> {
        /// Between samples, in blocks. Under the spawn search's own reach,
        /// so nothing it would have found is stepped over.
        const STRIDE: i32 = 2_048;
        /// The ground a world's origin may stand on, above sea level. Low
        /// enough that the coast and its trees are near, high enough to be
        /// clear of the beach the ring search refuses anyway.
        const LOWLAND: std::ops::RangeInclusive<i32> = 3..=24;
        let mut out = 0;
        while out <= reach {
            for at in if out == 0 { vec![home] } else { vec![home + out, home - out] } {
                if LOWLAND.contains(&(self.height_on_planet(at, row) - SEA_LEVEL))
                    && self.sea_within(at, row)
                    // Never an ocean island: a world's origin is a
                    // continent's coast (`scale::ISLAND_DEEP`).
                    && !self.on_island(at, row)
                {
                    // Whole chunks, for `planet_origin_z`'s reason.
                    return Some(at);
                }
            }
            out += STRIDE;
        }
        None
    }

    /// Is there sea within a walk of this column?
    ///
    /// Three rings of eight, out to `SHORE`. A curve of coastline is not
    /// caught by one ring -- an inlet can pass between two samples of it --
    /// and twenty-four column reads is nothing next to the search that asks
    /// this: it is asked only of ground that is already low and dry.
    ///
    /// **`Biome::Ocean` and not "the ground is under the waterline"**, and
    /// the difference is a river. A channel cut through low coastal ground
    /// is below sea level too, so the cheaper test was satisfied hundreds
    /// of kilometres inland by any river wide enough to sample -- measured
    /// as tropical and dry-belt worlds with no beach chunk at all within
    /// reach of their origin, and therefore no palm, no reef and no shell.
    ///
    /// **`SHORE` is a walk and not a doorstep**, and that too was
    /// measured. At four hundred blocks the search could only satisfy this
    /// by standing on the shore itself, where the ground round it is beach
    /// and marsh -- which `spawn_quality` refuses, so the ring search found
    /// nothing and the player woke in the sea. At twelve hundred the origin
    /// sits inland of the coast on ordinary ground and the sea is ten
    /// minutes' walk: near enough that a dry-belt player finds the palms
    /// their zone's water comes from, far enough that the country round
    /// them is country.
    fn sea_within(&self, gx: i32, gz: i32) -> bool {
        const SHORE: i32 = 1_200;
        [SHORE / 3, SHORE * 2 / 3, SHORE].into_iter().any(|reach| {
            [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)]
                .into_iter()
                .any(|(dx, dz)| {
                    self.biome_on_planet(gx + dx * reach, gz + dz * reach) == Biome::Ocean
                })
        })
    }

    pub fn seed(&self) -> u32 {
        self.seed
    }

    pub fn preset(&self) -> Preset {
        self.preset
    }

    /// Where on the planet this world is laid. See `Zone`.
    pub fn zone(&self) -> Zone {
        self.zone
    }

    /// This world's own z, as a row of the planet.
    ///
    /// ## The one invariant in this file
    ///
    /// **Everything private here works in planet coordinates; everything
    /// public takes the world's own.** A world is a patch of one globe, and
    /// where the patch was cut from is `planet_origin_z`: the generator
    /// reads the planet's fields where the planet actually is, and a player
    /// counts from their own doorstep, where an `f32` is exact.
    ///
    /// The bridge is this function and its twin `off_planet`, and the places
    /// that cross it can be counted: the column accessors below (`height_at`
    /// and the rest, each a wrapper over a `_on_planet` twin),
    /// `generate_chunk`, `spawn_column`, and the three functions that hand
    /// out the coordinates of ruins and finds. **A private caller that
    /// reaches for a public wrapper offsets twice**, and the world it draws
    /// is two places at once -- which is why the twins are named apart
    /// rather than distinguished by which module they are called from, and
    /// why `two_worlds_of_one_seed_are_two_places_on_one_planet` compares
    /// whole chunks rather than a sample of columns.
    ///
    /// A temperate world's offset is zero (`PLANET_ORIGIN_DEGREES`), so on
    /// the world every threshold here was measured in, and every world made
    /// before any of this existed, both sides of the bridge are the same
    /// number and nothing can differ.
    ///
    /// **Which is also why the tests below reach straight for the private
    /// side.** Nearly every one of them works on a temperate world, where
    /// the two frames are one frame, so a sweep that asks `height_at` and
    /// `water_level_at` about the same column is asking about the same
    /// column. A test that wants another zone has to convert, and the ones
    /// that do -- the palm sweeps, the spawn table, the ice -- say so at
    /// the line where they cross.
    fn on_planet(&self, gx: i32, gz: i32) -> (i32, i32) {
        let (px, pz) = (gx.wrapping_add(self.planet_origin.0), gz.wrapping_add(self.planet_origin.1));
        // A globe's column in the copy of its ring the chunks are drawn
        // from (`seam`): a column asked a ring away is the same block, and
        // must read the same ground as the chunk that holds it.
        (self.round_from_cut(px, pz), pz)
    }

    /// A planet column, back in this world's own coordinates. The inverse
    /// of `on_planet`; see it for what the pair is for.
    fn off_planet(&self, px: i32, pz: i32) -> (i32, i32) {
        (
            px.wrapping_sub(self.planet_origin.0),
            pz.wrapping_sub(self.planet_origin.1),
        )
    }

    /// Where this world's own origin lies on the planet, in blocks. Public
    /// for the diagnostics and for the new-world form: it is the number
    /// that says two worlds of one seed are two *places*.
    pub fn planet_origin(&self) -> (i32, i32) {
        self.planet_origin
    }

    /// What identifies the world this generator makes.
    ///
    /// Two generators sharing this triple produce byte-identical terrain,
    /// which is the property the column tile cache is keyed on -- and,
    /// for that matter, the property the whole save format rests on.
    ///
    /// **The latitude is in it**, and leaving it out would be a bug nobody
    /// sees until two worlds share a thread: the menu's backdrop and a test,
    /// or a tropical world opened after a northern one of the same seed,
    /// would each read the other's columns out of the cache -- a desert's
    /// heights under a taiga's biomes.
    ///
    /// **So is the scale**, for the same reason: an old world and a new one
    /// of one seed open one after the other in a client are the regional
    /// archipelago and the Earth's coast, and a tile read across them is
    /// one's heights under the other's rivers.
    ///
    /// **...and the planet's size**, for the scale's reason a third time: two
    /// planets of one seed at two sizes are two laps, and a tile of one read
    /// for the other is a coast of one under the latitude of the other.
    ///
    /// **...and a globe's origin, a fourth time.** A globe's slow fields at a
    /// planet column are read from the landing meridian (`longitude_lap`):
    /// off the origin's row the same column is another longitude in a world
    /// laid elsewhere -- kilometres of country a kilometre north, half a lap
    /// round. Left out, the unlaid world the landing search reads and the
    /// world laid where it landed (or the orbit's map and the server's world
    /// in one singleplayer process) were one world to the height, coast and
    /// gyre tiles and to the process's drainage regions and great rivers,
    /// and a column's ground hung on what its thread had drawn before.
    /// Nought on every other world, cylinders included: there the column is
    /// the longitude whatever the origin, so their keys are the ones they
    /// always were and two of their worlds laid apart still share a tile.
    /// The seam is not in it: it moves only which copy of a ring a world
    /// column is read from (`on_planet`), before any cache is asked, and a
    /// world's seam is found from this key and the origin.
    ///
    /// What it costs: two globes of one seed laid apart in one process now
    /// make their drainage twice -- the unlaid world's search and the laid
    /// world each build their own great rivers and regions round home --
    /// where before the second read the first's. Rejected: keying the great
    /// rivers alone without the origin because their lattice is laid in
    /// longitude (`trunks`, "On a globe"): its nodes are read at whole
    /// columns (`trunk_column`), and which column a longitude rounds to
    /// hangs on the origin, so the rivers would hang on which world of the
    /// two the process drew first.
    fn key(&self) -> WorldKey {
        let origin = if self.globe() { self.planet_origin } else { (0, 0) };
        // **A test that turns the places off is another world to the tile
        // caches** (`PLACES_OFF`): the switch moves the heights, and a
        // thread that remembered a tile from before it was flipped handed
        // the old ground back -- a before and an after that were the same
        // picture. Far past any real latitude, so no world is keyed there.
        #[cfg(test)]
        if PLACES_OFF.with(std::cell::Cell::get) {
            return (self.seed, self.preset, self.origin_degrees + 1_000_000, self.scale, self.lap_key(), origin);
        }
        (self.seed, self.preset, self.origin_degrees, self.scale, self.lap_key(), origin)
    }

    /// The planet's size as a key: nought on a plane, so an older world's
    /// key is the one it always had with one more field that never moves.
    fn lap_key(&self) -> u8 {
        // The edition in the top bit: two editions of one planet are two
        // worlds to every cache, and a thread that drew one must not hand its
        // tiles to the other (the tests draw both in one process).
        let edition = if self.globe() {
            0xC0
        } else if self.catchments() {
            0x80
        } else {
            0
        };
        self.lap.map_or(0, |lap| 1 + lap.size().index()) | edition
    }

    // ---- the climate fields ----

    /// Where to *sample* the continent field, which is not quite where
    /// the column is.
    ///
    /// Pushing the sample point around with another noise field -- a
    /// domain warp -- is what gives a coastline bays, spits and
    /// peninsulas. The obvious alternative, adding more octaves to the
    /// continent field itself, cannot be used here: the coast spline is
    /// steep by design, so a high octave of the *height* input turns
    /// into several blocks of vertical wobble along the waterline, and
    /// wobble at the waterline is the speckled coast this generator was
    /// built to get rid of. Warping moves the coast sideways instead,
    /// which costs nothing vertically.
    fn warped(&self, gx: i32, gz: i32) -> (f64, f64) {
        const FREQUENCY: f64 = 0.0034;
        const AMOUNT: f64 = 60.0;
        let (x, z) = (gx as f64, gz as f64);
        // On a planet, closed round the lap (`planet::Lap::noise2`), and the
        // warped point is still a point of the lap: x plus a periodic push.
        if let Some(lap) = self.lap {
            let wx = lap.noise2(&self.warp_noise, x, z, FREQUENCY, (0.0, 0.0));
            let wz = lap.noise2(&self.warp_noise, x, z, FREQUENCY, (137.31, 91.77));
            return (x + wx * AMOUNT, z + wz * AMOUNT);
        }
        let wx = self.warp_noise.get([x * FREQUENCY, z * FREQUENCY]);
        // A long way off in the field, so the two offsets are unrelated:
        // sampling the same point twice would push every column along
        // the same diagonal and shear the world rather than warp it.
        let wz = self
            .warp_noise
            .get([x * FREQUENCY + 137.31, z * FREQUENCY + 91.77]);
        (x + wx * AMOUNT, z + wz * AMOUNT)
    }

    /// -1 (deep ocean) .. +1 (continental interior), and far past both at
    /// the Earth's scale, where an ocean basin or a continent carries it.
    ///
    /// Two octaves only, and warped rather than detailed -- see
    /// `warped`.
    fn continent(&self, gx: i32, gz: i32) -> f64 {
        self.continent_on(gx, gz, self.basin(gx, gz))
    }

    /// `continent` with the basin already in hand, for `humidity`, which
    /// needs the basin a second time and should not pay six octaves twice.
    ///
    /// **The kilometre coast field plus the basin**, and the sum rather than
    /// either alone is the whole design: the basin decides where the oceans
    /// and continents are, and within a few tens of kilometres of its zero
    /// the coast field still draws the shore -- see `scale`'s module note.
    fn continent_on(&self, gx: i32, gz: i32, basin: f64) -> f64 {
        let open = self.open_sea(gx, gz, basin);
        // ...and an island out in the ocean raises it, never lowers it. Only
        // asked of water, which is where an island can be: see
        // `scale::island_field`.
        if open >= 0.0 {
            return open;
        }
        match self.island_field(gx, gz) {
            Some(island) => open.max(island),
            None => open,
        }
    }

    /// -1 (jagged) .. +1 (worn flat).
    fn erosion(&self, gx: i32, gz: i32) -> f64 {
        self.fbm(&self.erosion_noise, gx as f64, gz as f64, 0.0032, 3)
    }

    /// **The scale the world was missing.**
    ///
    /// The height field had two: continents, which turn over every six
    /// hundred blocks, and detail, which turns over every thirty. A
    /// player standing on the ground sees neither. The first is bigger
    /// than the render distance -- it is the reason there is land here
    /// at all, not a shape you can look at -- and the second is texture
    /// underfoot. Between them was nothing, and *between them is where
    /// hills live*: the rise you walk up in half a minute, the dip with
    /// a wood in the bottom of it, the ridge you climb to see what is on
    /// the other side.
    ///
    /// Without that scale the horizon is a straight line however much
    /// noise is piled onto the two ends of it, which is exactly what the
    /// world looked like: a table with a texture on it.
    ///
    /// A hundred and forty blocks a wave, which is a little over half a
    /// render distance -- near enough that a rise fills the view, far
    /// enough that its far side is a place you have not seen yet.
    fn hills(&self, gx: i32, gz: i32) -> f64 {
        self.fbm(&self.hill_noise, gx as f64, gz as f64, 0.0042, 3)
    }

    /// 0 .. 1, peaking along sharp lines rather than in round blobs.
    fn ridges(&self, gx: i32, gz: i32) -> f64 {
        let mut sum = 0.0;
        let mut amplitude = 1.0;
        // Low enough that a range is a range: at 0.006 the ridge field
        // turned over every hundred blocks or so, which gives isolated
        // peaks rather than a chain of them with valleys between.
        //
        // **Halved again, from 0.0038, when the mountains were made taller.**
        // The same frequency under eighty blocks of relief instead of
        // twenty-four is a slope three times steeper, and it showed as a
        // flight of six-block walls climbing a birch wood -- thirty blocks
        // up in five columns, below the mountain line, where people walk.
        // Twice the height wants twice the width, or a range is a wall.
        let mut frequency = 0.0019;
        let mut total = 0.0;
        for _ in 0..4 {
            let v = match self.lap {
                Some(lap) => lap.noise2(&self.ridge_noise, gx as f64, gz as f64, frequency, (0.0, 0.0)),
                None => self.ridge_noise.get([gx as f64 * frequency, gz as f64 * frequency]),
            };
            // The crease: a smooth field's zero crossing becomes a peak.
            sum += (1.0 - v.abs()) * amplitude;
            total += amplitude;
            amplitude *= 0.5;
            frequency *= 2.0;
        }
        (sum / total).clamp(0.0, 1.0)
    }

    /// -1 (freezing) .. +1 (baking), before altitude is taken off.
    ///
    /// **Latitude first, weather second.** It used to be one noise
    /// field and nothing else, and that is the thing a player notices
    /// as *not a world*: with an isotropic field a desert can lie
    /// against a tundra, the poles are wherever the noise happened to
    /// dip, and walking in a straight line for an hour tells you
    /// nothing about where you are. On a planet the first fact about
    /// the climate is how far you are from the equator, and everything
    /// else is a wobble on top of it.
    ///
    /// So the field is the latitude's warmth (`latitude`) with the noise
    /// left in at a weight small enough that it moves a column between
    /// neighbouring bands and never across the map. At real scale the
    /// latitude is all but one number across a world, so what the player
    /// meets is the zone they chose with the weather moving about inside
    /// it -- and what is still true of the planet is that the bands lie in
    /// order: a forest is between a savanna and a taiga, a world's width of
    /// kilometres away from either, and never beside one at random.
    fn temperature(&self, gx: i32, gz: i32) -> f64 {
        // Low frequency on purpose: a biome should be somewhere you
        // walk *through*, not a patch you cross in twenty paces. At the
        // frequency this replaced, temperate country turned over every
        // few hundred blocks and the map read as mottling rather than
        // as regions. See `CLIMATE_NOISE_FREQUENCY` for the numbers
        // that settled where it is now.
        // At the Earth's scale a province hundreds of kilometres across lies
        // under these lobes (`WorldGen::weather_mix`); a regional world keeps
        // the lobes alone.
        let weather = self.weather_mix(
            gx,
            gz,
            self.fbm(&self.temperature_noise, gx as f64, gz as f64, CLIMATE_NOISE_FREQUENCY, CLIMATE_NOISE_OCTAVES),
        );
        let warmth = LATITUDE_WEIGHT * self.latitude(gz) + (1.0 - LATITUDE_WEIGHT) * weather;
        // The polar cap's own cold on a planet, which no weather lifts it out
        // of (`planet::POLAR_CHILL`); nought on a plane, so an older world's
        // temperature is the sum it always was.
        // ...and on a planet of the `Catchments` edition, what the sea's
        // currents do to its coasts (`gyres`).
        let warmth = if self.catchments() { warmth + self.slow_field(gx, gz, scale::SLOW_SEA_WARMTH) } else { warmth };
        match self.lap {
            Some(_) => (warmth - self.polar_chill(gx, gz)).clamp(-1.0, 1.0),
            None => warmth.clamp(-1.0, 1.0),
        }
    }

    /// How warm this row's latitude is: +1 at the equator, -1 at the poles.
    /// `WARMTH_BY_LATITUDE` read at `degrees_north`, the hemisphere thrown
    /// away because a latitude is as warm south of the equator as north.
    ///
    /// **The profile, not a sine of `z`**, since the planet went to real
    /// scale -- see `BLOCKS_PER_DEGREE` for the three ways weighed and
    /// `WARMTH_BY_LATITUDE` for why the Earth's bands and not a cosine.
    /// What stayed true of the old sine is that there is no line in the
    /// world where the climate turns round: the profile has no step in it,
    /// and the equator is the warmest place on both sides of it.
    fn latitude(&self, gz: i32) -> f64 {
        along_latitude(&WARMTH_BY_LATITUDE, self.degrees_north(gz))
    }

    /// Degrees north of the equator at a row of the world: the world's own
    /// origin latitude (`Zone::degrees`) plus however far north of the
    /// origin the row is, folded onto the globe. Negative is south.
    ///
    /// **Folded, and that is not a nicety.** Walk north over the north pole
    /// and the latitude falls again while you keep walking, down through the
    /// far side's equator to the south pole and back up to where you began.
    /// A readout that ran on past ninety, or jumped from 90N to 90S at the
    /// pole, would be the panel lying about the one thing it is there for.
    /// At a hundred and eleven kilometres a degree no `f32` player reaches a
    /// pole, but a mod or a test asking about a column is not an `f32`.
    fn degrees_north(&self, gz: i32) -> f64 {
        // `gz` is a row of the *planet* here, like every other private
        // coordinate in this file (`on_planet`), so the latitude is read
        // off the planet's own zero and the world's offset is already in
        // it. Which is why this line has one constant in it where it used
        // to have a per-world field: a seed is one globe, and the globe
        // does not care which patch of itself is being asked about.
        // **A planet does not fold: it ends.** Its meridian runs from pole
        // to pole and no further, and past either pole is more of the polar
        // cap (`planet::POLAR_CAP`) -- the ice goes on, and the latitude
        // stays ninety, because the cylinder has no far side to come down
        // through. See `planet`, "A cylinder, not a ball".
        if let Some(lap) = self.lap {
            return (f64::from(PLANET_ORIGIN_DEGREES) + gz as f64 / lap.blocks_per_degree()).clamp(-90.0, 90.0);
        }
        let raw = f64::from(PLANET_ORIGIN_DEGREES) + gz as f64 / BLOCKS_PER_DEGREE;
        // Round the globe along a meridian, 0..360 starting at this side's
        // equator: up to the north pole at 90, down through the far
        // equator at 180 to the south pole at 270, and back.
        let round = raw.rem_euclid(360.0);
        if round <= 90.0 {
            round
        } else if round <= 270.0 {
            180.0 - round
        } else {
            round - 360.0
        }
    }

    /// The latitude of a column in degrees, the way a player reads one:
    /// 0 on the equator, 90 on a pole, positive north of the equator and
    /// negative south of it. A temperate world's spawn is at 45.
    ///
    /// `None` on the test world, whose climate is one value everywhere
    /// (`showcase::climate`): a latitude there would be a number that
    /// changes as you walk while nothing else does.
    ///
    /// **For people, and for the seasons.** Generation reads `latitude`,
    /// the warmth; this is the same fact in the unit a player already has,
    /// and it is what `season::seasonal_swing` reads to know how much of a
    /// winter a place has.
    pub fn latitude_degrees(&self, gz: i32) -> Option<f32> {
        (self.preset != Preset::Test).then(|| self.degrees_north(self.on_planet(0, gz).1) as f32)
    }

    /// **How warm this column's climate is**, -1 polar to +1 equatorial, at
    /// sea level: the latitude and the weather, without the altitude.
    ///
    /// The one question a coast asks of the climate. A palm stands on a beach
    /// where this is over `TROPICAL`, and a reef grows in the shallows below
    /// it on the same number, so the beach and the sea beside it agree about
    /// whether this is the tropics. Sea level because both of those live at
    /// it; a peak's cold is `surface_temperature`'s business, not the sea's.
    ///
    /// The test world answers its one fixed climate, on the same -1..1 scale.
    pub fn warmth(&self, gx: i32, gz: i32) -> f64 {
        { let (px, pz) = self.on_planet(gx, gz); self.warmth_on_planet(px, pz) }
    }

    fn warmth_on_planet(&self, gx: i32, gz: i32) -> f64 {
        if self.preset == Preset::Test {
            return f64::from(crate::showcase::climate().0) * 2.0 - 1.0;
        }
        self.temperature(gx, gz)
    }

    /// -1 (arid) .. +1 (rainforest).
    ///
    /// **Rain comes off the sea.** The noise is still most of it, but
    /// the continent field -- the same one that decides where the ocean
    /// is, so it costs nothing new -- pulls the deep interior dry and
    /// the coast wet. That is the second thing a real map has and this
    /// one did not: deserts in the middle of continents and forest
    /// along the shore, rather than either landing wherever the
    /// humidity noise dipped.
    ///
    /// **And the planet's rain belts on top** (`RAIN_BY_LATITUDE`): the
    /// equator wet, the dry belt dry, the westerlies wet. Zero at forty-five,
    /// so a temperate world rains exactly as it did before latitude went to
    /// real scale.
    fn humidity(&self, gx: i32, gz: i32) -> f64 {
        // The local lobes, and at the Earth's scale the forest or steppe
        // province under them. See `WorldGen::rain_mix`.
        let rain = self.rain_mix(
            gx,
            gz,
            self.fbm(&self.humidity_noise, gx as f64, gz as f64, RAINFALL_NOISE_FREQUENCY, CLIMATE_NOISE_OCTAVES),
        );
        // `continent` runs -1 (deep ocean) to +1 (deep interior), so
        // subtracting a share of it *is* the rule: the further from the
        // water, the drier. No offset, because the field's own zero is
        // already about where the coast is.
        //
        // **That field saturates a few tens of kilometres from the sea**, and
        // a continent's interior is hundreds further: at the Earth's scale the
        // basin carries the dryness on past there (`WorldGen::inland`).
        let basin = self.basin(gx, gz);
        let inland = self.inland(gx, gz, basin);
        // The planet's own belts on a planet (`planet::PLANET_RAIN_BY_LATITUDE`
        // says why), the plane's everywhere else.
        let (belt, continentality) = match self.lap {
            Some(_) => planet::rain_belt(self.degrees_north(gz)),
            None => (along_latitude(&RAIN_BY_LATITUDE, self.degrees_north(gz)), CONTINENTALITY),
        };
        // **...and the rain shadow on a planet** (`planet::rain_shadow`): the
        // country behind a range from the prevailing wind is drier, its
        // windward slope wetter. Nought on a plane, and not asked there.
        // **...and the sea's currents** in the `Catchments` edition (`gyres`):
        // a cold current's coast is a fog desert, a warm one's wet.
        match self.lap {
            Some(_) if self.catchments() => {
                (rain + belt - continentality * inland - self.shadow_at(gx, gz) + self.slow_field(gx, gz, scale::SLOW_SEA_WET)).clamp(-1.0, 1.0)
            }
            Some(_) => (rain + belt - continentality * inland - self.shadow_at(gx, gz)).clamp(-1.0, 1.0),
            None => (rain + belt - continentality * inland).clamp(-1.0, 1.0),
        }
    }

    /// Where the ash lies, in a wood that burned.
    ///
    /// Its own field rather than a hash, because ash drifts: it collects
    /// in patches tens of blocks across with bare earth between them,
    /// and a per-column coin flip would give grey speckle instead --
    /// which reads as a dirty texture rather than as something that
    /// happened here.
    ///
    /// Only ever asked about a dead forest, so the cost is a noise
    /// sample on a few percent of the world's columns.
    fn ashy(&self, gx: i32, gz: i32) -> bool {
        self.fbm(&self.ash_noise, gx as f64, gz as f64, 0.021, 2) > 0.08
    }

    /// Is there clay here?
    ///
    /// Clay settles where water stops moving: the bed of a shallow bay,
    /// the inside of a river bend, the flat ground just above the
    /// waterline. So it is a field of patches rather than a scatter --
    /// a clay bank is somewhere you *go back to*, which it cannot be if
    /// it is a block here and a block there.
    ///
    /// Low frequency for the same reason: the patches are tens of
    /// blocks across, so finding one is worth something and finding
    /// none along a whole shore is possible.
    #[cfg(test)]
    fn clayey(&self, gx: i32, gz: i32) -> bool {
        self.deposit(gx, gz) > CLAY_DEPOSIT
    }

    /// The shared deposit field both `clayey` and `gravelly` read.
    /// Sampled once per column that can hold either deposit, because two
    /// octaves of Perlin are the whole cost of the question.
    fn deposit(&self, gx: i32, gz: i32) -> f64 {
        self.fbm(&self.deposit_noise, gx as f64, gz as f64, 0.016, 2)
    }

    /// How many layers of clay lie between the soil and the rock of this
    /// column: nought in most of the world.
    ///
    /// ## Clay as a bed rather than as a patch
    ///
    /// What the game had was `clayey`: a patch of clay *on the surface*, at
    /// the waterline, where slow water dropped it. That is true as far as it
    /// goes, and it made clay a thing you find by walking a shore -- but it
    /// made clay a thing that exists only on the shore, in a world whose
    /// deep rock has three beds in it and whose every bank shows its soil.
    /// A player who cut into a river terrace saw turf, four of dirt and
    /// then stone, which is not what a river terrace is.
    ///
    /// So the clay is a *bed* now, in the same sense the sandstone is one:
    /// a sheet lying under the soil, of a thickness that changes across the
    /// country and wedges out at its edge. Where it is laid is where still
    /// water stood long enough to drop mud -- the floodplain of a river, the
    /// floor of a basin that once held a lake, the flat ground under a
    /// meadow -- so it is decided by three things in the order they cost:
    ///
    /// * **Nothing rises from it.** The tallest step *up* to a neighbour,
    ///   and not the slope every other surface rule reads -- see
    ///   [`CLAY_BED_UPHILL`], which is the one paragraph of this to read if
    ///   only one gets read.
    /// * **Low over its own water.** Not over the *sea*: the column's own
    ///   waterline, so a basin in the hills is a basin. See
    ///   [`CLAY_BED_RISE`].
    /// * **In a district the field says was one.** Two octaves at
    ///   [`CLAY_BED_FREQUENCY`], so a floodplain is a couple of hundred
    ///   blocks of it and the next valley may have none.
    ///
    /// The last two are a ramp each rather than a line: a bed that ended at
    /// a threshold would end in a *wall* of clay, and a bed wedges out. See
    /// `a_clay_bed_thins_out_at_its_edge_instead_of_ending_in_a_wall`.
    ///
    /// The cheap tests run first and the noise last, once, which is the same
    /// order the surface deposits use and for the same reason: most columns
    /// in the world are a hillside or a sea floor, and they should not pay a
    /// Perlin sample to find that out.
    ///
    /// ## What it does not do
    ///
    /// **It does not move the ground.** The bed takes layers from the soil
    /// over it ([`CLAY_BED_SOIL`]) and from the rock under it, and adds
    /// none: the surface of the world is the block it always was, every
    /// height is the number it always was, and nothing that reads a height
    /// -- the spawn search, the rivers, the trees, a save's own columns --
    /// reads anything new. A bed that *added* layers would have been a
    /// floodplain standing four blocks proud of its own river.
    fn clay_bed(&self, gx: i32, gz: i32, height: i32, water: i32, uphill: i32, biome: Biome) -> i32 {
        if !self.scale.landformed() || clay_off() {
            return 0;
        }
        // Not the sea floor, at any depth: the shelf is already silt over
        // sand (`surface_for`), nobody digs it, and the ocean is a third of
        // the world's columns to pay a noise sample for.
        //
        // **And not the mountains**, which the uphill test would mostly have
        // caught anyway -- but a shelf or a cirque floor high in them is
        // flat, and the water standing in it is its own, so the rise test
        // would have said yes. Rock country is rock to the turf.
        if height < SEA_LEVEL
            || uphill > CLAY_BED_UPHILL_MAX
            || matches!(biome, Biome::Ocean | Biome::Mountains | Biome::SnowyPeaks)
        {
            return 0;
        }
        let rise = (height - water).max(0) as f64 / CLAY_BED_RISE + uphill.max(0) as f64 * CLAY_BED_UPHILL;
        if rise >= 1.0 {
            return 0;
        }
        let field = self.fbm(&self.deposit_noise, gx as f64 - 7_331.0, gz as f64 + 4_219.0, CLAY_BED_FREQUENCY, 2);
        let strength = field - rise;
        if strength <= CLAY_BED_EDGE {
            return 0;
        }
        // **A planet's alluvium is a stack of beds, not one** (`alluvium_at`),
        // so it is laid deeper: the same field and the same edge, so it wedges
        // out where it always did, swelling twice as fast to twice the depth.
        // Every older scale keeps the band it had, to the block.
        let (swell, most) = if self.scale == Scale::Planet && alluvium_on() {
            (ALLUVIUM_SWELL, ALLUVIUM_MAX)
        } else {
            (CLAY_BED_SWELL, CLAY_BED_MAX)
        };
        (1 + ((strength - CLAY_BED_EDGE) * swell) as i32).min(most)
    }

    /// **What one cell of a planet's alluvium is**: clay, or the silt or sand
    /// parting between two beds of it. `below` is the cell under it as the
    /// column has already been written, for the one rule that needs it.
    ///
    /// ## Why the bed is a stack
    ///
    /// The owner's words: real clay lies in beds and lenses with silt and sand
    /// between them, and a dug face should show the layering. What a
    /// floodplain is made of is one flood laid on the last: the fast water of
    /// a flood drops sand, the slackening water silt, and the still water that
    /// stands after it the clay -- so a bank cut into one is a stripe of clay,
    /// a seam of something paler, clay again. One band of clay four deep is
    /// what a *pond* leaves, and every bank of every river read as that pond.
    ///
    /// ## How it is laid
    ///
    /// **By height, the same for every column, bent a little.** The beds are
    /// the floods, and a flood laid its sheet over the whole floor of the
    /// valley at once, so which bed a cell is in is a question about how high
    /// it is, asked identically in every column -- that is what makes a bed
    /// run along a bank face instead of being a speckle. A slow field lifts
    /// and drops the whole stack by a block or two over tens of blocks
    /// (`ALLUVIUM_DIP`), so a long face shows the beds dipping gently, which
    /// is how a real one looks, and two valleys a kilometre apart do not show
    /// the same stripes at the same heights.
    ///
    /// **The heights are cut into periods** of [`ALLUVIUM_PERIOD`], each
    /// rolled from the seed alone: a parting at its foot, then beds of clay
    /// one to four thick, each capped by a parting, until the period is full.
    /// A period starts with a parting so a bed of clay can never run across
    /// the line between two periods -- the four-layer ceiling is the owner's
    /// one to four, and it holds by construction rather than by luck.
    ///
    /// **Sand or silt, by a field across the country** and a lean each
    /// parting rolls: sand where the river ran closer and faster, silt where
    /// it spread out, so the same parting is sand along one reach of bank and
    /// silt along the next -- a lens, which is what a sand parting is.
    ///
    /// **Sand never hangs.** Sand falls, and a parting with a cave cut under
    /// it would be sand standing on nothing in a fresh chunk. Where the cell
    /// beneath is open, the parting is silt instead, which stays where it is
    /// put; see `the_planets_alluvium_is_beds_of_clay_with_partings_between`.
    ///
    /// Rejected: **a parting by a hash per cell** -- the cheapest stripe there
    /// is, and a stripe of nothing: two neighbours would not agree, and a face
    /// would be confetti. Rejected too: **the sequence counted down from the
    /// top of each column's bed** -- every column's first layer would be the
    /// same material, so the stripes would follow the ground's surface like a
    /// carpet laid over the bank instead of lying level through it.
    fn alluvium_at(&self, gx: i32, y: i32, gz: i32, below: BlockId) -> BlockId {
        let dip = self.fbm(&self.strata_noise, gx as f64 + 6_143.0, gz as f64 - 2_707.0, ALLUVIUM_DIP_FREQUENCY, 2);
        let level = y + (dip * ALLUVIUM_DIP).round() as i32;
        let period = level.div_euclid(ALLUVIUM_PERIOD);
        let mut at = level.rem_euclid(ALLUVIUM_PERIOD);
        let roll = hash2(period, 0x5117, self.seed.wrapping_add(0xA11D));
        // Walk the period's beds up from its foot: a parting, then a bed of
        // clay, then a parting, ... Sixteen cells is at most eight steps.
        let mut parting = 0u32;
        let mut bits = roll;
        loop {
            if at == 0 {
                break;
            }
            at -= 1;
            let bed = 1 + (bits & 3) as i32;
            bits = bits.rotate_right(2) ^ 0x2C1B_3C6D;
            if at < bed {
                return BLOCK_CLAY;
            }
            at -= bed;
            parting += 1;
        }
        // A parting: which one decides its lean toward sand.
        let lean = (hash2(period, parting as i32, self.seed.wrapping_add(0x5A4D)) % 1000) as f64 / 1000.0 - 0.5;
        let reach = self.fbm(&self.strata_noise, gx as f64 - 8_311.0 + parting as f64 * 97.0, gz as f64 + 1_229.0, ALLUVIUM_LENS_FREQUENCY, 2);
        if reach + ALLUVIUM_LEAN * lean > ALLUVIUM_SAND && below != BLOCK_AIR && below != BLOCK_WATER {
            BLOCK_SAND
        } else {
            crate::types::BLOCK_GLEY
        }
    }

    /// Is there gravel here?
    ///
    /// The other half of the same field, read at the other end: where
    /// clay is what slow water drops, gravel is what fast water leaves
    /// behind, so the two are never in the same place and one field can
    /// answer for both.
    #[cfg(test)]
    fn gravelly(&self, gx: i32, gz: i32) -> bool {
        self.deposit(gx, gz) < GRAVEL_DEPOSIT
    }

    /// Temperature where it actually matters: at the surface, with the
    /// lapse rate applied. This is what puts snow on a peak that sits in
    /// an otherwise temperate region.
    fn surface_temperature(&self, gx: i32, gz: i32, height: i32) -> f64 {
        let altitude = felt_altitude(height - SEA_LEVEL, self.lapse_stretch());
        self.temperature(gx, gz) - altitude * LAPSE_PER_BLOCK
    }

    /// Does still water at this column freeze over **and never open
    /// again** -- permafrost?
    ///
    /// ## Why this is not the freezing line any more
    ///
    /// It used to be `temperature < FREEZING`, the same threshold that
    /// makes tundra out of a lowland column, and the argument for it was
    /// good: ice appears exactly where the land beside it is already snow
    /// and bare, so the shoreline of a frozen bay is continuous rather than
    /// a lake of ice in a green field.
    ///
    /// What that argument missed is that the two thresholds are not the
    /// same *kind* of number. The climate field is a place's average over
    /// the whole year; the snow on the bank comes and goes with the season,
    /// and the ice did not, because a chunk is regenerated from the seed and
    /// a season never reaches it (`season`, the module note). So a northern
    /// world froze every pond it had, permanently, while the thermometer in
    /// the corner of the screen read twenty degrees at noon in July -- the
    /// player's report, and exactly right.
    ///
    /// The line is therefore the one the generator can honestly draw: water
    /// that is still frozen at the height of summer (`season::water_never_thaws`,
    /// which has the rejected alternatives). Everything between that and the
    /// yearly mean is a *season's* ice, and the server makes and unmakes it
    /// on the clock -- see `primitive_server::logic::water::Frost`.
    ///
    /// At sixty degrees, the north zone's latitude, this is about a quarter
    /// of the temperature range colder than the old line: it leaves the
    /// permanent ice to the polar rows and the coldest weather provinces
    /// above about sixty-five degrees, which is where the Earth's permafrost
    /// starts. What a player in the north gets instead is a bay they can
    /// walk across in February and have to row round in July.
    ///
    /// Taken at sea level, because that is where the surface of the
    /// water is -- the lapse rate has nothing to work on for a cell
    /// that is by definition at the waterline.
    fn freezes(&self, gx: i32, gz: i32) -> bool {
        // The 0..1 scale the seasons are written in, from the -1..1 scale
        // the generator is. One conversion, here, rather than a second copy
        // of the freezing line in the other unit: `CLIMATE_FREEZING` is that
        // mistake already made once and caught.
        let climate = ((self.temperature(gx, gz) + 1.0) * 0.5) as f32;
        // How much of the year's swing this row gets. `gz` is a planet row
        // (`on_planet`), which is what `degrees_north` wants; the test world
        // has no latitude and takes the temperate swing, as it does
        // everywhere else.
        let latitude = (self.preset != Preset::Test).then(|| self.degrees_north(gz) as f32);
        crate::season::water_never_thaws(climate, crate::season::seasonal_swing(latitude))
    }

    /// Temperature and humidity where something is growing, each
    /// remapped to 0..1.
    ///
    /// This is what colours the world's plant life: the client's mesher
    /// asks for it per column and stamps the answer on every leaf and
    /// blade of grass it emits, so foliage shades from straw in a dry
    /// steppe to near-black green in a swamp without the mesher knowing
    /// what a biome is.
    ///
    /// Climate rather than the `Biome` enum, deliberately. A biome is a
    /// classification with edges, and colouring by it puts a hard line
    /// across the ground wherever two of them meet -- the one place the
    /// eye is guaranteed to be looking, because that is where the trees
    /// change. The two fields underneath are smooth, so a colour taken
    /// from them crosses the same boundary as a gradient.
    ///
    /// `gy` is the height of the plant itself and only feeds the lapse
    /// rate, exactly as `surface_temperature` does: a canopy on a peak
    /// is the same cold as the snow beside it.
    pub fn climate_at(&self, gx: i32, gy: i32, gz: i32) -> (f32, f32) {
        let (px, pz) = self.on_planet(gx, gz);
        let (temperature, humidity) = self.climate_column_on_planet(px, pz);
        (cooled_by_altitude(temperature, gy, self.lapse_stretch()), humidity)
    }

    /// How good the soil is here, in three grades.
    ///
    /// **Not a die roll per block.** Fertility is a property of *place*:
    /// it comes off the same climate fields the biomes do, plus one slow
    /// noise so that a meadow has good corners and thin ones rather than
    /// being uniformly average. Two cells beside each other therefore
    /// almost always agree, and a player who found rich ground can build
    /// their field on it -- which is the whole point of the mechanic. A
    /// per-block roll would make a field a lottery ticket and give
    /// nobody a reason to look at the land.
    ///
    /// What makes ground rich, in the order it matters: **water**, which
    /// is humidity here; then warmth, because a frozen field grows
    /// nothing whatever it is made of; then the ground itself -- sand
    /// and rock are poor by definition and a marsh margin is the best
    /// soil there is.
    ///
    /// Sea level is used rather than the cell's own height on purpose:
    /// this is a question about a *column*, and a farmer standing on
    /// their field is not asking about the air above it.
    pub fn fertility_at(&self, gx: i32, gz: i32) -> Fertility {
        { let (px, pz) = self.on_planet(gx, gz); self.fertility_on_planet(px, pz) }
    }

    fn fertility_on_planet(&self, gx: i32, gz: i32) -> Fertility {
        // The test world is one flat field of the same soil, because
        // its whole job is that everything in it is where the blueprint
        // put it -- a gallery with a rich corner would be a gallery
        // whose exhibits differ for a reason nobody can see.
        if self.preset == Preset::Test {
            return Fertility::Ordinary;
        }
        let (warmth, wet) = self.climate_column_on_planet(gx, gz);
        let biome = self.biome_on_planet(gx, gz);
        // The ground itself, before the climate: some places are simply
        // not soil, and no amount of rain makes sand into loam.
        match biome {
            Biome::Desert | Biome::Beach | Biome::Mountains | Biome::SnowyPeaks | Biome::Tundra => {
                return Fertility::Poor
            }
            // A marsh margin is the richest ground in the world and
            // always has been -- silt, water and rot. It is also
            // miserable to live on, which is exactly the trade the
            // mechanic exists to offer.
            Biome::Swamp | Biome::River => return Fertility::Rich,
            _ => {}
        }
        // A slow field, so the grades come in patches a few dozen blocks
        // across rather than in single cells. Its own salt, so it is not
        // a second reading of the temperature field.
        // Sampled off the deposit field rather than a new one: it is
        // already a slow patchy field of exactly this scale, nothing
        // else reads it about the surface, and a sixteenth noise
        // generator on a struct that has fifteen is a cost with no
        // answer to "why". Offset so a rich patch does not sit on top
        // of whatever else that field decides.
        let patch =
            self.fbm(&self.deposit_noise, gx as f64 + 4096.0, gz as f64 - 4096.0, 0.004, 3) as f32;
        let score = wet * 1.4 + warmth * 0.6 + patch * 0.5;
        if score > 1.45 {
            Fertility::Rich
        } else if score < 0.95 {
            Fertility::Poor
        } else {
            Fertility::Ordinary
        }
    }

    /// The same two fields at sea level, before altitude is taken off.
    ///
    /// Split out because the caller that matters -- the mesher -- wants
    /// them once per *column* and then applies the lapse rate per cell:
    /// four noise samples for a column of leaves rather than four per
    /// leaf. `climate_at` is the convenient form for everything else.
    pub fn climate_column(&self, gx: i32, gz: i32) -> (f32, f32) {
        { let (px, pz) = self.on_planet(gx, gz); self.climate_column_on_planet(px, pz) }
    }

    /// The water colour of a column, for the one caller that has not got a
    /// climate in hand: the fog, which has to know what water a swimmer's
    /// head is in and is asked once a frame rather than once a column.
    ///
    /// The mesher does *not* come through here -- it has the climate
    /// already, for the leaves -- so this is `water_climate_of` with the
    /// sampling in front of it and nothing else.
    pub fn water_climate(&self, gx: i32, gz: i32, surface_y: i32) -> (f32, f32) {
        let (temperature, humidity) = self.climate_column(gx, gz);
        water_climate_of(temperature, humidity, self.ground_wetness(gx, gz, surface_y), surface_y, self.lapse_stretch())
    }

    /// **What the ground itself adds to the rain**, in the 0..1 units
    /// `climate_column` speaks: glades, groves, and the wet bottom of a
    /// valley. See `mosaic_wetness`, which is where it comes from and
    /// which the biome classifier already reads.
    ///
    /// Public because the water colour reads it (`water_climate_of`) and
    /// the mesher has to be able to sample it per column. It is *not* the
    /// air a player feels, and the note beside `mosaic_wetness` says why:
    /// a glade is a hole in the trees, not a change of weather. A peat bog
    /// is a hole in the trees with water in it.
    pub fn ground_wetness(&self, gx: i32, gz: i32, surface_y: i32) -> f32 {
        let (px, pz) = self.on_planet(gx, gz);
        // The mosaic works in the generator's -1..1; the climate the
        // caller holds is the client's 0..1, so the rate halves with the
        // range exactly as `CLIMATE_LAPSE_PER_BLOCK` does.
        (self.mosaic_wetness(px, pz, surface_y) * 0.5) as f32
    }

    fn climate_column_on_planet(&self, gx: i32, gz: i32) -> (f32, f32) {
        if self.preset == Preset::Test {
            return crate::showcase::climate();
        }
        let normalise = |v: f64| (((v + 1.0) * 0.5).clamp(0.0, 1.0)) as f32;
        (
            normalise(self.temperature(gx, gz)),
            normalise(self.humidity(gx, gz)),
        )
    }

    /// How much of a river is at this column: 0 nowhere near one, 1 in
    /// the middle of the channel.
    ///
    /// Rivers belong in low country. A channel cut across a mountain is
    /// not a river, it is a canyon with water in it, so the effect is
    /// faded out as the land rises -- which also means a river valley
    /// simply peters out where the hills start, the way one does.
    /// How wide the valley is, as a multiple of the channel's own half
    /// width.
    ///
    /// **A river is not a slot cut in a table.** The channel used to be
    /// the whole of it: seven blocks from the middle of the water to
    /// untouched ground, which on land twelve blocks above the bed is a
    /// wall you cannot climb either side of every river in the world.
    /// It was survivable while the country was flat, because there was
    /// nothing to cut *into*; raising the land turned every river into a
    /// trench.
    ///
    /// Real rivers arrive with their valleys. The water is the last and
    /// narrowest part of a much wider hollow that the water made, and
    /// the walk down into one is most of what tells you there is a river
    /// there at all -- long before you see it.
    const RIVER_VALLEY_SPREAD: f64 = 7.0;

    /// The two nested profiles of a river: the valley it lies in, and
    /// the channel the water runs down.
    ///
    /// Both are 0 nowhere near a river and 1 at its middle. They are
    /// applied one after the other -- see `height_at` -- because they
    /// pull toward different heights: the valley toward a floodplain
    /// just above the waterline, the channel down to the bed.
    ///
    /// **One order at a time** -- a brook, a river or a great river at the
    /// Earth's scale, the one river of a regional world (`scale::RiverOrder`)
    /// -- each with its own field, width, valley and bed.
    fn river(&self, order: &scale::RiverOrder, gx: i32, gz: i32, land_height: f64) -> banks::RiverCut {
        // A network is read off its graph (`catchments`); a caller that also
        // needs the width it was cut with asks `river_and_order`.
        if let Some(network) = order.catchment {
            return self.network_cut(network, gx, gz, land_height).1;
        }
        // Cheapest test first. The two masks below decide most of the
        // world on the height alone -- open sea has nothing to cut, high
        // ground is not river country -- and everything after this point
        // costs five samples of the river field to estimate its slope.
        // Skipping them where the answer is already zero is most of what
        // rivers cost across a chunk.
        if land_height < SEA_LEVEL as f64 + self.river_shore().0 || land_height > SEA_LEVEL as f64 + order.fades.0 {
            return banks::RiverCut::NONE;
        }
        // Distance to the field's zero contour, in *blocks*.
        //
        // The obvious version compares the field value against a fixed
        // threshold, and it gives a river whose width depends on how
        // fast the field happens to be changing: thin where the field is
        // steep, and -- where the field flattens out, which it does
        // somewhere in every region -- a marsh a hundred blocks across
        // hanging off the side of the channel. Dividing by the local
        // slope converts "how far from zero is the value" into "how far
        // from the line am I", which is the question a bank answers.
        // On a planet, the fastest the order's field can really turn over:
        // a small lap folds a slow field up to its least number of cells
        // and rounds a course to close, and a cull reckoned on the order's
        // own frequency would skip columns a steeper field's valley reaches
        // -- a river ending in a straight line (`RIVER_SLOPE_BOUND`).
        let frequency = match self.lap {
            Some(lap) => lap.steepest_frequency(order.frequency),
            None => order.frequency,
        };
        let sample = |x: f64, z: f64| self.river_field(order, x, z);
        let (x, z) = (gx as f64, gz as f64);
        let field = sample(x, z);
        // **Far from every river of this order, stop here.** The distance
        // below is the field over its slope, and the slope can never be
        // steeper than `RIVER_SLOPE_BOUND` -- so a field this far from zero
        // is a column the valley does not reach, whatever the slope turns
        // out to be, and the four samples that measure it are spent on
        // nothing. At the Earth's scale there are three orders, and this is
        // what keeps three from costing three times one.
        if field.abs() > scale::RIVER_SLOPE_BOUND * frequency * order.valley {
            return banks::RiverCut::NONE;
        }
        // A tributary only near what it feeds (`landforms::tributary_reach`);
        // asked after the cull, so it costs a sample only where a channel is.
        let feeding = match order.feeds {
            Some(_) => self.tributary_reach(order, x, z),
            None => 1.0,
        };
        if feeding <= 0.0 {
            return banks::RiverCut::NONE;
        }
        let step = RIVER_GRADIENT_STEP;
        // **Two more samples at the Earth's scale, four in a regional world.**
        // A forward difference from the sample already in hand is as good a
        // slope as a central one for a field that turns over in hundreds of
        // metres, and it halves what three orders of river cost; a regional
        // world keeps the central difference its ground was drawn with.
        let (east, south) = (sample(x + step, z), sample(x, z + step));
        let behind = match order.lattice {
            None => Some((sample(x - step, z), sample(x, z - step))),
            Some(_) => None,
        };
        let (slope_x, slope_z) = match behind {
            Some((west, north)) => ((east - west) / (2.0 * step), (south - north) / (2.0 * step)),
            None => ((east - field) / step, (south - field) / step),
        };
        let slope = (slope_x * slope_x + slope_z * slope_z).sqrt();
        if slope <= f64::EPSILON {
            return banks::RiverCut::NONE;
        }
        // Distance from the centre line, in blocks. Kept as a distance
        // rather than immediately normalised, because the two profiles
        // measure it against different widths.
        let distance = field.abs() / slope;
        // **This bank's own width and shape**, and only where there is a
        // bank to shape: past the widest a channel ever wanders to, the cut
        // is nothing and the samples it takes are spent on nothing. See
        // `banks` for why one width for a whole river read as a canal.
        let bank = if distance < order.half_width * banks::WIDEST {
            // The curvature of the channel, off the Hessian of the field.
            // A regional world already has the four samples round the
            // column; an order on a lattice took forward differences and
            // needs the other two. The diagonal is new either way.
            let (west, north) = behind.unwrap_or_else(|| (sample(x - step, z), sample(x, z - step)));
            let corner = sample(x + step, z + step);
            let curvature = banks::curvature(field, [east, west, south, north, corner], step);
            self.river_bank(order, x, z, field, distance, curvature)
        } else {
            banks::RiverBank::far(order, distance)
        };
        let across = (distance / bank.edge).min(1.0);
        // 1 at the centre line, easing off to nothing at the banks.
        let channel = 1.0 - smoothstep(0.0, 1.0, across);
        // The hollow the channel sits in, five times as wide and eased
        // over its whole width, so the ground comes down to the water
        // rather than stopping above it.
        let valley_across = (distance / order.valley).min(1.0);
        let valley = 1.0 - smoothstep(0.0, 1.0, valley_across);
        // Not in the sea (there is nothing to cut), and not up a hill.
        let on_land = self.river_on_land(land_height);
        // A long fade rather than a short one: where a river runs out of
        // low country it should shallow out over a stretch, not stop.
        // Scaled with the relief, from 34 and 10: river country is the
        // low *half* of the land, and when the hills grew two and a half
        // times taller the same absolute band stopped rivers at the first
        // rise, leaving the valleys between the new mountains dry.
        let lowland = smoothstep(
            SEA_LEVEL as f64 + order.fades.0,
            SEA_LEVEL as f64 + order.fades.1,
            land_height,
        );
        let mask = on_land * lowland;
        let mask = if order.feeds.is_some() { mask * feeding } else { mask };
        banks::RiverCut { channel: channel * mask, valley: valley * mask, mask, bank, ..banks::RiverCut::NONE }
    }

    /// `river`, and the order the column is cut with: the order itself, or
    /// for a drainage network the brook-to-river its count of country makes
    /// it here (`catchments::RiverOrder::between`). What every walk over the
    /// orders calls, so a network's width is the same to the cut, the current
    /// and the coast.
    fn river_and_order(&self, order: &scale::RiverOrder, gx: i32, gz: i32, land_height: f64) -> (scale::RiverOrder, banks::RiverCut) {
        if let Some(network) = order.catchment {
            self.network_cut(network, gx, gz, land_height)
        } else {
            (*order, self.river(order, gx, gz, land_height))
        }
    }

    /// Where a river's cut fades out toward the sea, over the sea's level.
    /// See `PLANET_RIVER_SHORE`.
    fn river_shore(&self) -> (f64, f64) {
        if self.lap.is_some() && ranges::rivers_reach_the_sea() {
            PLANET_RIVER_SHORE
        } else {
            RIVER_SHORE
        }
    }

    /// How much of a river's cut the ground at this height takes for being
    /// near the sea, 0 .. 1. See `river_shore`.
    fn river_on_land(&self, height: f64) -> f64 {
        let (from, to) = self.river_shore();
        smoothstep(SEA_LEVEL as f64 + from, SEA_LEVEL as f64 + to, height)
    }

    /// The height of the ground at a column of *this world*. See
    /// `on_planet` for why a public accessor is a wrapper.
    pub fn height_at(&self, gx: i32, gz: i32) -> i32 {
        { let (px, pz) = self.on_planet(gx, gz); self.height_on_planet(px, pz) }
    }

    fn height_on_planet(&self, gx: i32, gz: i32) -> i32 {
        // **The test world is flat, and this has to say so.** Every
        // other question about a column already answers for the preset
        // -- `biome_at`, `climate_column`, `spawn_y`, `spawn_column`,
        // `generate_chunk` -- and this one did not, so it kept reading
        // the noise of a world the blocks did not come from.
        //
        // It is not a private detail: `height_at` is what a mod asks
        // through `GenerationApi::height_at`, and on the test preset it
        // answered anywhere in `MIN_HEIGHT..=MAX_HEIGHT` for ground that
        // is at `showcase::GROUND_Y` everywhere. A mod placing something
        // "on the surface" put it thirty blocks under it or thirty above.
        if self.preset == Preset::Test {
            return crate::showcase::GROUND_Y;
        }
        let terrain = self.terrain_height(gx, gz);
        // Lakes last, and only ever *downward*. A lake bed is the
        // terrain with a bowl dug out of it; the rim is the terrain
        // untouched, which is what lets `lake_site` promise the bowl
        // holds water by reading the rim's heights before the bowl
        // exists -- carving cannot raise a rim column, so a rim that
        // was above the water stays above it.
        match self.lake_near(gx, gz) {
            Some((lake, d2)) if d2 <= self.lake_reach2(&lake, gx, gz) => {
                terrain.min(lake.water - lake.depth_at(d2))
            }
            // ...and round a wide lake, its shore eased down to the water
            // rather than cut off at it, never under a block over the water,
            // and its sill raised to the water: the one place a lake builds
            // rather than digs. See `scale::wide_skirt`.
            _ => self.wide_lake_shore(gx, gz, terrain),
        }
    }

    /// The height of the ground before any lake is dug into it.
    ///
    /// Split from `height_at` because a lake site is judged on the
    /// terrain around it, and asking `height_at` for that would ask the
    /// lake about itself: the rim ring lies outside the bed, so the two
    /// are the same number there, but the split is what makes that a
    /// fact about the code rather than a fact about the arithmetic.
    fn terrain_height(&self, gx: i32, gz: i32) -> i32 {
        let (land_height, island) = self.land_before_rivers(gx, gz);
        // **No river crosses an ocean island.** A river is what a country's
        // rain gathers into, and an island of a few hundred metres has no
        // country: measured, the river field's zero ran across one and left a
        // channel thirty metres wide through a cay eighty across, its middle
        // under water. The island field is only ever over the open sea's out
        // past the shelf, where no river reaches either, so there is no seam.
        // **A great river's delta** (`trunks::Mouth`), in the `Catchments`
        // edition: its fan raises the sea floor to low wet land before the
        // rivers are cut, so the great river runs out across it, and its
        // distributaries are cut into the fan after. Never lowers the land.
        let delta = if self.catchments() && !island { self.delta_at(gx, gz) } else { None };
        let land_height = delta.map_or(land_height, |d| land_height.max(d.land));
        let (height, valley) = if island { (land_height, 0.0) } else { self.cut_rivers(gx, gz, land_height) };
        let (height, valley) = match delta {
            Some(d) => {
                let height = if d.channel > 0.0 && height > d.bed { height + (d.bed - height) * d.channel } else { height };
                // A delta's land is a river's, not a coast for the cliffs.
                (height, valley.max(d.inside).max(d.channel))
            }
            None => (height, valley),
        };
        // **No river through a volcano** (`volcanoes::volcanic_cover`): the
        // network's ground does not know the cone is there, and a channel
        // cut to the sea's level through a cone two hundred blocks high is a
        // slot no river made. It ends at the foot, as at the ice below.
        //
        // ...and no cliff lifted onto one: a cone standing out of the sea is
        // inside the coast's rocky country by the spline, and the lift
        // (`rocky_coast_height`) stood its crater floor up a dozen blocks
        // toward its rim and left a slot down its flank along the line of the
        // river it had faded -- the lift takes itself out of a valley, and the
        // faded river's valley was still a valley to it. The coast is told
        // the cone is a valley it keeps out of.
        let (height, valley) = match self.volcanic_cover(gx, gz) {
            cover if cover > 0.0 => (height + (land_height - height) * cover, valley.max(cover)),
            _ => (height, valley),
        };
        // ...nor onto a cirque, whose floor is cut level for its tarn
        // (`glacial::cirque_cover`).
        let valley = if self.ice_and_fire() { valley.max(self.cirque_cover(gx, gz)) } else { valley };
        // **A planet's rocky coasts** (`coasts`): the cliff's lift and the
        // platform at its foot, after the rivers so a river comes out through
        // the cliffs rather than being cut down into a plateau the masks
        // would have read as high ground. The ground as it was anywhere else.
        let height = self.rocky_coast_height(gx, gz, land_height, height, valley, island);
        // **The fjords** (`glacial::fjord_ground`), after the cliffs, which
        // would otherwise stand across their mouths: a drowned trough is cut
        // through the coast, not lifted with it.
        //
        // ...and not into a volcano: a trough's walls climb at a slope until
        // they meet the country, and a cone two hundred blocks over it is a
        // great deal of country -- a fjord beside a cone took its flank and its
        // crater rim with it. The ice was before the cone.
        let height = if island {
            height
        } else {
            let cover = if self.ice_and_fire() { self.volcanic_cover(gx, gz) } else { 0.0 };
            let fjord = self.fjord_ground(gx, gz, height);
            fjord + (height - fjord) * cover
        };
        // **The rivers end at the ice.** A channel is cut down to the sea's
        // level, and the ice sheet stands only a few blocks over it, so a
        // river followed north would have cut a frozen trench across the cap
        // to the pole. It fades out over the cap's edge instead, as a river
        // reaching an ice sheet does. Nought on a plane.
        let cap = self.polar_cap(gx, gz);
        let height = if cap > 0.0 { height + (land_height - height) * cap } else { height };
        (height.round() as i32).clamp(MIN_HEIGHT, self.max_height())
    }

    /// The top of this world, one past its highest cell: the whole chunk
    /// on a planet, [`FORMER_WORLD_HEIGHT`](crate::types::FORMER_WORLD_HEIGHT)
    /// in every older world.
    ///
    /// **Every "is there room above" the generator asks, asks this** and
    /// not `CHUNK_SIZE_Y`: a ruin's tower, a nest's canopy, a boulder on a
    /// summit. Those answers decided what an old world put on its highest
    /// ground -- a tower clipped at 254, a feature refused at 248 -- and the
    /// same questions put to a 384-tall chunk would answer otherwise on
    /// ground an old world already has. The checks that only keep an index
    /// inside the array still read `CHUNK_SIZE_Y`, which is never less.
    pub(crate) fn top(&self) -> i32 {
        if self.scale == Scale::Planet {
            CHUNK_SIZE_Y as i32
        } else {
            crate::types::FORMER_WORLD_HEIGHT as i32
        }
    }

    /// How many times taller this world's high ground is than the relief
    /// the lapse rate and the mountain line were measured on: one, but on a
    /// planet drawn with its ranges (`ranges::RELIEF_GROWTH`). Read by
    /// [`felt_altitude`] and the mountain line, and public because the
    /// client's leaves and water ask [`cooled_by_altitude`] for it.
    pub fn lapse_stretch(&self) -> f64 {
        if self.scale == Scale::Planet && ranges::reworked() {
            ranges::RELIEF_GROWTH
        } else {
            1.0
        }
    }

    /// The highest this world's ground may stand: [`MAX_HEIGHT`] on a
    /// planet, [`FORMER_MAX_HEIGHT`] in every older world, whose ground
    /// must not move (see there).
    fn max_height(&self) -> i32 {
        if self.scale == Scale::Planet {
            MAX_HEIGHT
        } else {
            FORMER_MAX_HEIGHT
        }
    }

    /// How low the valley of every river pulls the country, a little over the
    /// water. See `terrain_height`.
    const FLOODPLAIN: f64 = SEA_LEVEL as f64 + 3.0;

    /// The ground before any river is cut into it, unrounded, and whether it
    /// is an ocean island's (`scale::island_field`).
    ///
    /// Split from `terrain_height` for the river's current
    /// (`river_current`), which asks how the country falls along a river --
    /// the country the river runs through, not the channel it cut, whose
    /// floor is level at the sea.
    fn land_before_rivers(&self, gx: i32, gz: i32) -> (f64, bool) {
        let (ground, island) = self.laid_land(gx, gz);
        // **The ice's work and the volcanoes'**, on the country as it was laid
        // and before the rivers, so a river crosses a moraine through a gap
        // and runs on a trough's floor (`glacial`, `volcanoes`). Nothing in
        // any world but the newest edition's.
        if !self.ice_and_fire() {
            return (ground, island);
        }
        (self.volcanic_ground(gx, gz, self.glacial_ground(gx, gz, ground)), island)
    }

    /// The ground before the rivers, as the relief, the ranges, the tables,
    /// the dunes and the ice sheet lay it: `land_before_rivers` without the
    /// ice's landforms and the volcanoes, which are judged against it -- a
    /// cirque's floor is cut below the flank it was there, and a cone stands
    /// on the country it was built on.
    fn laid_land(&self, gx: i32, gz: i32) -> (f64, bool) {
        let basin = self.basin(gx, gz);
        // The continent field, and an island's where one raises it: what
        // `continent_on` answers, taken apart so the rivers can be told.
        let open = self.open_sea(gx, gz, basin);
        let island = if open < 0.0 { self.island_field(gx, gz) } else { None };
        let on_island = island.is_some_and(|raised| raised > open);
        let continent = island.map_or(open, |raised| open.max(raised));
        let erosion = self.erosion(gx, gz);

        // The baseline, through the coast spline. This is the only term
        // with the reach to cross sea level by itself, which is what
        // keeps oceans and land as large coherent regions instead of a
        // speckle of both.
        // Read exactly so in a regional world. At the Earth's scale a
        // continent's land reads no higher up the spline than the old land
        // stood, and rises into its interior by the basin; the open ocean
        // falls past the spline's deep end. See `WorldGen::coast_profile`.
        let base = self.coast_profile(continent, basin);

        // Mountains need high ground *and* low erosion. Without the
        // second factor every coastline would also be a mountain range,
        // because the ridge field does not know where it is.
        let land = smoothstep(SEA_LEVEL as f64 + 1.0, SEA_LEVEL as f64 + 7.0, base);
        // **Most country is old country.** The window was 0.5 .. -0.25,
        // which gave every column with erosion under half a share of the
        // mountains -- nearly all of the land. Measured over four seeds
        // (`how_much_of_the_land_is_flat`): 39 to 43 per cent of the land
        // flat, 13 to 15 above the mountain line, and a player's report
        // of a world that was "a heap of mountains". One number moves
        // relief, hills, roughness and benches together, because they
        // all read `unworn`, so the plains that come out are smooth and
        // the ranges that stay are still ranges rather than being
        // shaved into a lower copy of themselves.
        //
        // **And the window leans with the country** at the Earth's scale: a
        // mountain belt has more of its land young and a lowland less, and
        // the hills round every origin -- `highland` is middling there --
        // keep the window above. See `scale`.
        let highland = self.highland(gx, gz);
        let lean = self.unworn_lean(highland);
        let unworn = smoothstep(0.2 + lean, -0.45 + lean, erosion);
        // **A planet's ranges** (`ranges`), and nothing in any other world:
        // the chains the relief stands in, and how much of their massif and
        // their foothills a column is in.
        let ranged = self.planet_ranges(gx, gz, highland, land);
        // On a planet the young ground is the ranges' own, and only a share
        // of the erosion field's patches -- which turned the crease field on
        // all over the land, and were the hills everywhere. See `ranges`.
        let unworn = match ranged {
            Some(r) => (ranges::OPEN_UNWORN * unworn).max(smoothstep(0.0, 0.25, r.massif)).max(0.7 * r.piedmont),
            None => unworn,
        };
        // **The landforms**, and nothing at all in an older world: hill or
        // plain country, and how hard the rock wears. See `landforms`. On a
        // planet a range's foothills are neither: the downs and the steppe
        // give way to the range as they near it.
        let (plain, hill) = self.landform(gx, gz, highland);
        let (plain, hill) = match ranged {
            Some(r) => (plain * (1.0 - r.piedmont), hill * (1.0 - r.piedmont)),
            None => (plain, hill),
        };
        let landformed = self.scale.landformed();
        let region = if landformed { self.rock_region(gx, gz) } else { 0.0 };
        // **Wider and taller together, or the world only gets flatter.**
        // Moving the frequencies alone spreads the same twenty-four
        // blocks of relief over half again the distance, which is a
        // gentler slope everywhere -- and the first attempt at "bigger
        // country" cost the world its cliffs outright: the scree pass
        // found nothing in a hundred and sixty-nine chunks. Amplitude is
        // the other half, and it is bounded: the world is sixty-four
        // blocks tall (`CHUNK_SIZE_Y`) with the sea at twenty, so
        // everything above water shares forty-four and a peak has to
        // leave room for the snow on it.
        //
        // **Eighty was one country everywhere.** At the Earth's scale it is
        // the amplitude of the hills round an origin, eighteen in a lowland
        // and a hundred and sixty on the crest of a mountain belt, under the
        // same ridge field -- so a high range is taller and exactly as far
        // between its ridges, which is what keeps its slopes a real range's.
        let relief = match ranged {
            // The belt's uplift let down through a river's gap with the
            // ranges on it (`ranges::water_gap`): a gap floor standing on a
            // belt thirty blocks up is a channel cut half the way down.
            Some(r) => (r.height + self.belt_uplift(highland) * (1.0 - r.gap)) * land,
            None => self.ridges(gx, gz).powi(2) * self.relief_amplitude(highland) * land * unworn,
        };
        // **Under the polar cap the ice buries the ranges**, in the newest
        // edition: the sheet (`planet::under_the_ice`) is a lid a few blocks
        // over the sea at its front, and it flattened all of the country
        // under it but what stood higher -- which is a range's crest and
        // nothing else. A crest is the one line of a range that runs ruler
        // straight for kilometres (the wave's strike, `ranges::range_system`;
        // the flanks, ravines and passes that break it up were all under the
        // lid), so the cap was crossed by long straight walls sixty blocks
        // tall: the "ridges under the ice" of the first `whole_region.png`.
        // The first edition has the same crests and showed fewer only by
        // chance -- its great river's water gap (`ranges::water_gap`) let two
        // of them down across the region the map draws, and the networks
        // run no river there.
        //
        // Let down by the cap, so a range running into the ice front sinks
        // under it over the front's width, as a range under an ice sheet
        // does. Rejected: a sheet whose surface rides over the range at a
        // thickness, which is what an ice sheet does over mountains and needs
        // the ground smoothed under it -- tens of samples a column on every
        // polar chunk -- for a few nunataks; and burying only part of the
        // range, which left the same straight crests standing lower.
        let relief = if self.ice_and_fire() { relief * (1.0 - self.polar_cap(gx, gz)) } else { relief };

        // Small-scale roughness, so a plain is not a plane -- but not at
        // the waterline, where ±2 blocks of noise is the difference
        // between beach and sea and turns a coast into a speckle. See
        // the module docs.
        //
        // Scaled by erosion, which is what makes the ground read as
        // *country* rather than as one texture at every scale. A worn
        // lowland is smooth because that is what wearing down does to
        // it; the same amplitude of noise on a floodplain and on a ridge
        // line is the one thing that gives away a height field built out
        // of octaves. `unworn` is already the mask the mountains use, so
        // roughness and relief agree about where the young ground is.
        let shore_fade = smoothstep(1.0, 7.0, (base - SEA_LEVEL as f64).abs());
        let roughness = 0.6 + 4.0 * unworn;
        let detail = self.fbm(&self.detail_noise, gx as f64, gz as f64, 0.030, 3) * roughness * shore_fade;

        // Hills: the scale between a continent and a clod of earth. See
        // `hills` for why the world had no such scale and what it cost.
        //
        // Squared through a signed absolute value rather than used
        // straight, so the field spends most of its range near zero and
        // reaches its full amplitude rarely: that is the difference
        // between rolling country with hills in it and a sheet of
        // corrugated iron. Worn ground gets less of it, like everything
        // else here -- `unworn` is what tells young country from old,
        // and a hill is young ground that has not been ground down yet.
        let hill_field = self.hills(gx, gz);
        let hill_amplitude = 10.0 + 12.0 * unworn;
        let hills = hill_field * hill_field.abs() * hill_amplitude * land;

        // The broad rises of the Earth-scale landscape, and the highest
        // ground folded under the ceiling. Both nothing in a regional world.
        let land_height = if landformed {
            // Plain country turns every term down to a swell; hill country
            // trades its ridges and benches for rounded downs. The broad
            // rises stay under both, a little lower on a plain, so a steppe
            // still has a skyline.
            //
            // **The ridges stand as high as their rock is hard**, and only
            // the ridges: the benches, the roughness and the small hills
            // read `unworn` as they always did. Hardness laid on `unworn`
            // was tried first, and it took the faces off every soft-rock
            // hillside with the benches -- the scree under them went from
            // a find to none in a hundred and sixty-nine chunks. (So did
            // lowering the ridges on soft rock; see `HARD_ROCK_GAIN`.)
            let relief = relief * Self::hardness(region) * (1.0 - 0.9 * plain) * (1.0 - 0.6 * hill);
            let hills = hills * (1.0 - 0.85 * plain) * (1.0 - 0.5 * hill);
            // **The open country between the ranges is open**: half the
            // small hills of the old country away from a range's foothills
            // and out of hill country, so the plain a player walks out onto
            // from a range is one (`ranges::OPEN_HILLS`).
            let hills = match ranged {
                Some(r) => hills * (ranges::OPEN_HILLS + (1.0 - ranges::OPEN_HILLS) * r.piedmont.max(hill)),
                None => hills,
            };
            let detail = detail * (1.0 - 0.8 * plain - 0.3 * hill);
            let rolling = self.rolling(gx, gz, highland) * (1.0 - 0.6 * plain);
            // **The grain**, which is what a worn country keeps when every
            // other term of the relief has been worn out of it
            // (`landforms::GRAIN_HEIGHT`): the one scale in the field small
            // enough to break a contour band, and the answer to a hillside
            // that read as a flight of terraces.
            //
            // **It leans on `unworn` the way `roughness` does, and far less
            // steeply.** `detail` runs from 0.6 to 4.6 with the age of the
            // ground; the grain runs from three quarters to five fourths,
            // because the claim it makes is not that young ground is rough
            // -- `detail` makes that one -- but that *old* ground is not a
            // plane. It still has to lean: the young upland has to come out
            // rougher than the worn lowland or the world is one texture at
            // every scale, which is the tell this file has been fighting
            // since the roughness term was written
            // (`a_worn_lowland_is_smoother_than_a_young_upland`). Measured
            // without the lean: a worn lowland averaged 0.31 blocks of slope
            // against a young upland's 0.40, and that test went red.
            //
            // Turned down on a down and on a steppe, because a chalk dome is
            // rounded and a steppe is flat and both are *promises*
            // (`a_down_country_rolls_and_a_steppe_lies_flat`) -- half the
            // grain still breaks their bands. And faded at the waterline
            // with everything else at this scale: two blocks of noise there
            // is the difference between a beach and the sea, and a coast of
            // speckle.
            let grain = self.grain(gx, gz, region)
                * shore_fade
                * (0.75 + 0.5 * unworn)
                * (1.0 - 0.45 * hill - 0.3 * plain);
            // **Downs on low ground only.** Rolling hill country is a
            // lowland's shape; laid over an upland already forty blocks up,
            // the crowns stood over the mountain line and a hill country
            // read from afar as a range (`a_mountain_belt_stands_high_and_a_lowland_does_not`).
            let under = base + relief + hills + rolling * land;
            let (downs, shape) = if hill > 0.0 {
                let (height, shape) = self.downs(gx, gz, region);
                (hill * height * smoothstep(SEA_LEVEL as f64 + 36.0, SEA_LEVEL as f64 + 16.0, under), shape)
            } else {
                (0.0, 0.0)
            };
            // **The places** (`landforms`, "What makes a place a place"): a
            // tor on a hard crest, a combe let into hill country. Both faded
            // at the water with everything else here, and a combe kept off
            // ground within a few blocks of the sea's level, where a crease
            // let down would be a hollow under the water line -- a pond
            // nothing fills, or a sea inlet in a meadow.
            let tor = self.tor(gx, gz, region, plain) * shore_fade;
            let combe = self.combe(gx, gz, hill, shape)
                * shore_fade
                * smoothstep(SEA_LEVEL as f64 + 5.0, SEA_LEVEL as f64 + 9.0, under + downs);
            self.soft_ceiling(base + relief + hills + detail + grain + tor - combe + (rolling + downs) * land)
        } else {
            self.soft_ceiling(base + relief + hills + detail + self.rolling(gx, gz, highland) * land)
        };

        // Benches, and the faces between them.
        //
        // Rock does not wear evenly. A harder bed holds up a flat shelf
        // and the softer ground under it goes, so a hillside in real
        // country is a stack of steps rather than a ramp -- and the step
        // between two of them is the only thing in a landscape that is
        // actually *vertical*.
        //
        // A sum of smooth octaves can never produce one, however many
        // are added: every one of them has a bounded derivative, so the
        // ground can be steep but never abrupt. Pulling the height
        // toward a multiple of `BENCH` does, and it does it where a
        // bench belongs -- on young, high ground, and never at the
        // waterline, where a four-block step would put a wall around
        // every island.
        const BENCH: f64 = 3.0;
        let stepped = (land_height / BENCH).round() * BENCH;
        // **Both numbers were measured, not chosen.**
        //
        // A shelf every four blocks pulled three quarters of the way to
        // its multiple is a wall four blocks high, and the histogram of
        // seams had a spike sitting exactly there: one in ninety of
        // them. That was survivable while loose material came in layers
        // and the collider could step over half a block; with every
        // solid filling its cell there is nothing left to step onto, so
        // *every* seam of a block or more is a jump and a seam of four
        // is a cliff in the middle of a hillside.
        //
        // Three blocks pulled a little under half way was the best of
        // the four combinations tried: it cuts the share of seams too
        // tall to walk over from about one in twenty to one in fifty,
        // and the worst seam in a wide sample from seven blocks to
        // five. The shelves survive -- they are what stops a hillside
        // being a ramp -- they are just no longer walls.
        let terracing = unworn
            * smoothstep(SEA_LEVEL as f64 + 10.0, SEA_LEVEL as f64 + 35.0, land_height)
            // Eased off from 0.45 when the hill field arrived. Benches
            // were carrying the whole burden of "this ground has shape
            // in it" and were tuned as hard as the player's stride could
            // stand; with hills underneath them they are a texture on a
            // slope rather than the slope itself, and the tallest seam
            // in the world comes down with them.
            //
            // **And eased again, from 0.36, when the relief was made
            // taller.** A bench is a fraction pulled out of the slope it
            // sits on, so the same fraction of a steeper hillside is a
            // taller face: the worst seam in a hundred and sixty
            // thousand went to six blocks, which is a wall you cannot
            // climb in the middle of ground you are meant to walk over.
            // Measured with `probe_slopes` before and after -- 0.30
            // brings the worst back to five and costs a tenth of a
            // percent of the seams that have any step in them at all,
            // which is nothing anybody can see.
            * 0.30;
        // No benches in hill or plain country: a down is rounded, and a plain
        // with steps across it is a flight of terraces nobody cut.
        let terracing = if landformed { terracing * (1.0 - plain) * (1.0 - hill) } else { terracing };
        let ground = land_height + (stepped - land_height) * terracing;
        // **A table, laid on the country as it stands** (`landforms::plateau`):
        // after the benches, so its top is the one flat thing on it, and
        // before the rivers, which cut through a table as a canyon. Kept off
        // the coast -- a scarp standing out of the sea is a sea cliff, which
        // is the rocky coasts' business -- by the land the relief stands on
        // (`land`, off the coast spline), out of hill country and a range's
        // foothills, and out of a sand sea, whose dunes are its own relief
        // (`a_sand_sea_lies_in_ridges_across_the_wind_with_corridors_between`
        // found a table across its corridors).
        //
        // **The allowance is eased in over its own middle half**, so a table
        // the country half allows -- a tilted top with the ground's knolls
        // showing through it -- is a narrow strip at the edge of where tables
        // stand, and not a province of them.
        let sand = if self.lap.is_some() { self.sand_sea(gx, gz) } else { 0.0 };
        let ground = if self.lap.is_some() {
            let allowed = smoothstep(0.62, 0.48, highland)
                * (1.0 - hill)
                * land
                * (1.0 - smoothstep(0.0, 0.15, sand))
                * ranged.map_or(1.0, |r| (1.0 - r.piedmont) * (1.0 - r.massif));
            let share = self.plateau(gx, gz, smoothstep(0.25, 0.75, allowed));
            if share > 0.0 {
                // The broad country the table stands over: the spline and the
                // broad rises, as the height above laid them.
                let country = base + self.rolling(gx, gz, highland) * (1.0 - 0.6 * plain) * land;
                self.on_a_plateau(gx, gz, ground, country, share)
            } else {
                ground
            }
        } else {
            ground
        };
        // **A planet's own ground, last**: the dune ridges of a sand sea,
        // laid on the country as it stands (`planet::dunes` -- after the
        // benches, which a lowland desert has none of, and before the rivers,
        // which cut through a ridge as a wadi does), and the ice sheet over
        // everything at the poles (`planet::under_the_ice`). Neither is asked
        // of a plane.
        if self.lap.is_none() {
            return (ground, on_island);
        }
        if sand <= 0.0 {
            return (self.under_the_ice(gx, gz, ground), on_island);
        }
        // **A sand sea buries the country it lies on**: the hills, the grain
        // and the roughness under it are smoothed toward the broad swell of
        // the land, so what a player crosses is the dunes and the flat
        // corridors between them. Left as it was, the small relief of the
        // country underneath climbed as much walking along a corridor as
        // across a ridge, and the one decision the dunes are for -- slow
        // across, quick along -- was not there to make.
        let smooth = base + self.rolling(gx, gz, highland) * land;
        let buried = ground + (smooth - ground) * planet::SAND_BURIES * sand.min(1.0);
        let dunes = self.dunes(gx, gz, sand) * land;
        (self.under_the_ice(gx, gz, buried + dunes), on_island)
    }

    /// The rivers, cut into the ground last: they win over whatever the
    /// land was doing, which is what makes a channel a channel rather than a
    /// dip that the detail octave can fill back in.
    ///
    /// One order at a time, widest first, so a brook is cut into the floor
    /// of a river's valley and a river into a great river's floodplain
    /// (`WorldGen::river_orders`).
    ///
    /// ...and how far into the valley of any of them the column is, 0 to 1,
    /// for the rocky coasts (`coasts`), which stay out of a river's way --
    /// **without the fade toward the sea** (`river`'s `on_land`), which is
    /// the cut's business and not the coast's: near the water a river is cut
    /// shallower and shallower, and a lift that read the faded valley would
    /// have stood up across every river's mouth.
    fn cut_rivers(&self, gx: i32, gz: i32, land_height: f64) -> (f64, f64) {
        let mut height = land_height;
        let mut valley: f64 = 0.0;
        // **A network's channel is judged against the country, not against
        // the great river's cut** (the `Catchments` edition): where a river
        // crossed a great river's floodplain, the great river's half-faded
        // groove had already let the ground down under the sea's line, the
        // river read itself as in the sea and cut nothing -- and the coast
        // then lifted the column back to the bank's height, so the river
        // stopped dead a stone's throw from the great river with a dry bank
        // level with the water beside it
        // (`every_river_cell_lies_below_its_valley_sides`, at 51307,3951 of
        // seed 1337's small planet). The first order is the great river, and
        // reads the same number either way.
        for order in self.river_orders() {
            let judged = if self.catchments() { land_height } else { height };
            let (order, cut) = self.river_and_order(order, gx, gz, judged);
            if cut.valley > 0.0 {
                let on_land = self.river_on_land(height);
                valley = valley.max((cut.valley / on_land.max(1e-3)).min(1.0));
            }
            height = self.cut_order(&order, gx, gz, height, &cut);
        }
        (height, valley)
    }

    /// Whether a column is a delta's land or one of its channels, in the
    /// `Catchments` edition. See `trunks::Mouth`.
    pub(super) fn in_delta(&self, gx: i32, gz: i32) -> bool {
        if !self.catchments() {
            return false;
        }
        // Put off while the overview is read before the great rivers are
        // (`putting_off_deltas`): noted, and answered "no" for now.
        let put_off = DELTAS_PUT_OFF.with(|off| off.borrow_mut().as_mut().map(|asked| asked.push((gx, gz))).is_some());
        !put_off && self.delta_at(gx, gz).is_some_and(|d| d.inside > 0.5 || d.channel > 0.5)
    }

    /// Runs `ask` with every delta question answered "no" and noted rather
    /// than answered: the answer, and the columns `in_delta` was asked at.
    ///
    /// **For the overview read before the planet's great rivers are built**
    /// (`planet::Forming`). A delta is the one thing an overview cell reads
    /// off the river network -- a sea cell asks whether it is a delta's mud
    /// (`biome_from`) -- and the first such cell built the whole network,
    /// four seconds of every core on the Earth-sized globe, before the
    /// first row of the picture could be drawn. A cell whose list comes
    /// back empty never asked and is final; one that asked is final too
    /// if every column it asked about is no delta, which the network
    /// answers in one look once it is there, and is read again whole if
    /// any is.
    pub(super) fn putting_off_deltas<R>(&self, ask: impl FnOnce() -> R) -> (R, Vec<(i32, i32)>) {
        DELTAS_PUT_OFF.with(|off| *off.borrow_mut() = Some(Vec::new()));
        let answer = ask();
        let asked = DELTAS_PUT_OFF.with(|off| off.borrow_mut().take()).unwrap_or_default();
        (answer, asked)
    }

    /// One order's valley and channel cut into `height`.
    fn cut_order(&self, order: &scale::RiverOrder, gx: i32, gz: i32, mut height: f64, cut: &banks::RiverCut) -> f64 {
        // **A drainage graph's valley is the water's own** (`valleys`): the
        // ground cut down to it, a floodplain in the lowland and a gorge in
        // the mountains, and the channel cut into its floor -- wet to the
        // sea's level where the country lets it be, a dry bed above. Only
        // the `Catchments` edition's orders carry one; every older one keeps
        // the blend below, to the block.
        if order.catchment.is_some() {
            return self.cut_graph_order(order, gx, gz, height, cut);
        }
        // The valley first: a wide, shallow hollow easing the country
        // down toward the water. Only ever *downward* -- `min` -- so a
        // river running along a low place does not get a rampart built
        // around it.
        //
        // **Toward a floodplain that rises and falls**, not one height
        // everywhere: see `banks::FLOODPLAIN_SWING`. Asked only where the
        // valley pulls and the ground is over the lowest the plain can be.
        if cut.valley > 0.0 && height > banks::FLOODPLAIN_LOWEST {
            let floodplain = self.floodplain_at(order, gx, gz, cut.bank.distance);
            if height > floodplain {
                height = height * (1.0 - cut.valley) + floodplain * cut.valley;
                // ...and on a river's valley wall, a terrace: the bench an
                // older river left (`landforms::river_terrace`). Not along a
                // brook, whose valley is a fold and not a wall.
                if order.feeds.is_none() {
                    height = self.river_terrace(gx, gz, height, cut.valley, floodplain);
                }
            }
        }

        // ...then the channel, cut into the floor of it.
        let bed = (SEA_LEVEL - order.depth) as f64;
        let before = height;
        if cut.channel > 0.0 && height > bed {
            height = height * (1.0 - cut.channel) + bed * cut.channel;
        }
        // ...and where this bank is a cut bank, the channel's own shape
        // pulled toward a wall. See `banks::cut_bank`.
        if cut.channel > 0.0 && cut.bank.steep > 0.0 {
            height = banks::cut_bank(order, before, height, cut);
        }
        height
    }

    /// How much of the ice's greatest extent a column must have lain under for
    /// the range's trough to be its valley (`cut_graph_order`): a column on
    /// the fringe of a valley glacier's reach kept the river's valley.
    const ICE_TROUGH: (f64, f64) = (0.3, 0.7);

    /// How much a column's valley is the range's trough rather than the
    /// river's (`cut_graph_order`): under the ice, and in a range's country.
    /// **Not the ice alone**: `glaciation`'s valley glaciers are read off the
    /// crest a province's highland would carry, which the plains of the
    /// middle latitudes carry too, and the whole wettest region of the small
    /// planet came out glaciated -- every dry valley of its plain given up to
    /// a trough the plain has no ravine for.
    pub(super) fn trough_ice(&self, gx: i32, gz: i32) -> f64 {
        smoothstep(Self::ICE_TROUGH.0, Self::ICE_TROUGH.1, self.glaciation(gx, gz))
            * smoothstep(Self::TROUGH_HIGHLAND.0, Self::TROUGH_HIGHLAND.1, self.highland(gx, gz))
    }

    /// The highland over which a country has a range's ravines to be troughs.
    const TROUGH_HIGHLAND: (f64, f64) = (0.45, 0.6);

    /// `cut_order` for an order read off a drainage graph. See `valleys`.
    fn cut_graph_order(&self, order: &scale::RiverOrder, gx: i32, gz: i32, mut height: f64, cut: &banks::RiverCut) -> f64 {
        if !cut.carve.is_finite() {
            return height;
        }
        // **Where the ice was, the ice cut the valley** (`glacial`): a dry
        // valley of the graph is a gorge with a stream bed in it, and in a
        // glaciated range that gorge went down the floor of the ravine the
        // ice had already made a trough of, and across the spurs between --
        // a V in every U, and a second set of valleys at the graph's angle
        // to the ranges'. The dry valley gives way to the trough by as much
        // as the column was under ice; the wet river, which carries the water
        // to the sea and is no older than the ice, is cut as it always was.
        // On the scoured lowland that leaves the network's lines without
        // their dry valleys, which is the deranged drainage of a shield: a
        // country of lakes and hummocks the ice left no time to be channelled.
        //
        // Rejected: a U for the graph's own valley under ice. It would still
        // be a second trough, at the graph's angle, beside the range's own.
        //
        // **The wet share is the fade, not the mask**: the mask carries the
        // fade toward the sea too (`river_on_land`), and read as dryness it
        // took the valley off every wet river's last reach to the coast.
        let ice = if self.ice_and_fire() {
            let on_land = self.river_on_land(height);
            let wet = if on_land > 1e-3 { (cut.mask / on_land).min(1.0) } else { 1.0 };
            self.trough_ice(gx, gz) * (1.0 - wet)
        } else {
            0.0
        };
        let uncut = height;
        // The floodplain's own rise and fall (`banks::FLOODPLAIN_SWING`),
        // where the river is wet: a dry valley's floor is the country's.
        let floodplain = self.floodplain_at(order, gx, gz, cut.bank.distance);
        let carve = cut.carve + (floodplain - Self::FLOODPLAIN) * cut.mask;
        height = valleys::soft_min(height, carve);
        // ...a river's terrace on its valley wall, as before.
        if order.feeds.is_none() && cut.valley > 0.0 && height > floodplain {
            height = self.river_terrace(gx, gz, height, cut.valley, floodplain);
        }
        let before = height;
        if cut.groove > 0.0 && height > cut.bed {
            height = height * (1.0 - cut.groove) + cut.bed * cut.groove;
        }
        if cut.channel > 0.0 && cut.bank.steep > 0.0 {
            height = banks::cut_bank(order, before, height, cut);
        }
        if ice > 0.0 {
            height += (uncut - height) * ice;
        }
        height
    }

    // ---- lakes ----

    /// Where the lake of a grid cell *would* be, before the ground has
    /// been asked whether it can hold one. Pure arithmetic on the seed
    /// and the cell, so every column can find its cell's candidate for
    /// the price of a hash and decide from the distance alone whether
    /// it needs to know any more -- which nearly all of them do not.
    ///
    /// The jitter keeps the whole footprint, rim ring included, inside
    /// the cell. That is what lets a column ask *one* cell rather than
    /// the four nearest, and it is also why the grid never shows: with
    /// most cells refused and the rest wandering over two thirds of
    /// their width, there is no spacing to see.
    fn lake_candidate(&self, cell_x: i32, cell_z: i32) -> (i32, i32, i32, i32) {
        if self.scale.earthly() {
            return self.earth_pond_candidate(cell_x, cell_z);
        }
        let roll = hash2(cell_x, cell_z, self.seed.wrapping_add(0x1A4E));
        let play = LAKE_CELL - 2 * (LAKE_MAX_RADIUS + 2);
        let centre_x = cell_x * LAKE_CELL + LAKE_MAX_RADIUS + 2 + (roll % play as u32) as i32;
        let centre_z =
            cell_z * LAKE_CELL + LAKE_MAX_RADIUS + 2 + ((roll >> 8) % play as u32) as i32;
        // Three to six across the radius, two to four down. Seven to
        // thirteen blocks across is a pond you can throw a stone over
        // and a pool you cannot see the bottom of, which is the whole
        // range a lake in walking country needs.
        let radius = 3 + ((roll >> 16) % (LAKE_MAX_RADIUS - 2) as u32) as i32;
        let depth = 2 + ((roll >> 20) % (LAKE_MAX_DEPTH - 1) as u32) as i32;
        (centre_x, centre_z, radius, depth)
    }

    /// The lake in a grid cell, if the ground there will hold one.
    ///
    /// **The basin is proved closed here, once, and nowhere else has to
    /// think about it.** Water in this game is conserved and flows: a
    /// cell of it with air beside it at its own level runs out on the
    /// first tick, and a lake whose rim dipped below its surface on one
    /// side would empty itself into the wood and leave a mud bowl with
    /// a wedge of water in the bottom. So the ring of columns just
    /// outside the bed is read *before* the bed exists, the water is set
    /// to the lowest of them, and the bed is only ever dug down from
    /// there. Every four-neighbour of a bed column is either another bed
    /// column or in that ring, and no ring column is below the water --
    /// which is the closure, by construction rather than by luck.
    ///
    /// Refused when the centre is not lowland, when the rim would put
    /// the water within four of the sea (see `LAKE_MIN_WATER`), or when
    /// the rim varies by more than `LAKE_MAX_RIM_SPREAD`: that last one
    /// is the slope test, and it costs nothing extra because the rim has
    /// already been read. A river through the rim fails it too, since a
    /// channel is a dozen blocks under any rim.
    ///
    /// Remembered per thread, keyed like the tiles. The ring is forty
    /// columns of terrain, and without the memo every column in a lake's
    /// footprint would read all forty -- a lake would cost as much as
    /// the chunk around it.
    fn lake_site(&self, cell_x: i32, cell_z: i32) -> Option<Lake> {
        let key = (self.key(), cell_x, cell_z);
        let known = LAKE_SITES.with(|store| store.borrow().tiles.get(&key).copied());
        if let Some(site) = known {
            return site;
        }
        // Built outside the store's borrow for the same reason a column
        // tile is: the builder reads terrain, and a builder that ran
        // under the borrow would be one refactor away from re-entering
        // it.
        let site = self.judge_lake_site(cell_x, cell_z);
        LAKE_SITES.with(|store| {
            *store.borrow_mut().get_or_insert(key, || site)
        })
    }

    /// The uncached half of `lake_site`.
    fn judge_lake_site(&self, cell_x: i32, cell_z: i32) -> Option<Lake> {
        // A third of the cells at the Earth's scale. See `scale::POND_SHARE`.
        if !self.pond_offered(cell_x, cell_z) {
            return None;
        }
        let (cx, cz, radius, depth) = self.lake_candidate(cell_x, cell_z);
        // Nor a pond on the polar cap, for the wide lakes' reason
        // (`scale::judge_wide_lake`): the sheet's flat top is a basin to the
        // judge and no lake to anyone.
        if self.ice_and_fire() && self.polar_cap(cx, cz) > 0.0 {
            return None;
        }
        let centre = self.terrain_height(cx, cz);
        // **A tarn and a crater lake stand high**: a pond of the lowland is
        // refused over seventy-five blocks, and these are the two lakes that
        // are only ever up there. Everything else about the proof is the
        // same -- the rim read, its lowest the water.
        let highest = if self.ice_fire_pond(cell_x, cell_z).is_some() { MAX_HEIGHT } else { SEA_LEVEL + 75 };
        if !(LAKE_MIN_WATER..=highest).contains(&centre) {
            return None;
        }
        // The rim is judged from the furthest the shore can wander to,
        // not from the nominal radius: a lake whose rim was measured at
        // `radius + 1` and whose water reaches `radius + 2` is a lake
        // that pours out of the side of its own bowl. See `lake_reach2`.
        let edge = radius + self.pond_wobble(radius).ceil() as i32;
        // Nor where a wide lake's footprint reaches: the pond's rim would be
        // read off ground the lake then floods. See `scale`.
        if self.wide_lake_within(cx, cz, edge + 1) {
            return None;
        }
        let inner = edge * edge;
        let outer = (edge + 1) * (edge + 1);
        let (mut lowest, mut highest) = (i32::MAX, i32::MIN);
        for dz in -(edge + 1)..=(edge + 1) {
            for dx in -(edge + 1)..=(edge + 1) {
                let d2 = dx * dx + dz * dz;
                if d2 <= inner || d2 > outer {
                    continue;
                }
                let h = self.terrain_height(cx + dx, cz + dz);
                lowest = lowest.min(h);
                highest = highest.max(h);
            }
        }
        if lowest < LAKE_MIN_WATER || highest - lowest > LAKE_MAX_RIM_SPREAD {
            return None;
        }
        Some(Lake {
            centre_x: cx,
            centre_z: cz,
            radius,
            depth,
            water: lowest,
            wide: false,
        })
    }

    /// The lake whose footprint -- bed *or* rim ring -- this column is
    /// in, and the squared distance to its centre.
    ///
    /// Cheap by design, because `height_at` asks it for every column of
    /// the world: the distance test against the cell's candidate runs
    /// first, on nothing but a hash, and the memoised judgement is only
    /// consulted for the one column in forty that is close enough to
    /// care.
    /// How far the water reaches from a lake's centre *at this column*,
    /// squared.
    ///
    /// **A lake was a disc.** `d2 <= radius * radius` is a compass
    /// circle, and three of them in a valley read as three coins
    /// somebody dropped -- which is what a player saw and said. Nothing
    /// else in this generator is a circle: coasts come off a warped
    /// noise field and rivers wander, and a pond was the one body of
    /// water drawn with a pair of dividers.
    ///
    /// The radius is pushed in and out by a field of its own, sampled at
    /// the *column* -- so the boundary is one closed wiggly curve that
    /// every column agrees about, rather than a per-column roll that
    /// would fray the shore into gravel. Nearly two blocks either way
    /// against a radius of three to six: enough that no two lakes are
    /// the same shape, not so much that a bowl three across can pinch
    /// itself in half.
    fn lake_reach2(&self, lake: &Lake, gx: i32, gz: i32) -> i32 {
        // A wide lake's shore wanders by a share of its radius; two blocks on
        // forty is a circle.
        //
        // **Told apart by what the lake is, not by its radius.** It was
        // `radius > LAKE_MAX_RADIUS`, which stopped being a distinction the
        // day an Earth pond grew past six (`scale::EARTH_PONDS`).
        if lake.wide {
            return self.wide_lake_reach2(lake.radius, gx, gz);
        }
        let wobble = self.fbm(&self.lake_noise, gx as f64, gz as f64, 0.075, 2) * self.pond_wobble(lake.radius);
        let reach = (lake.radius as f64 + wobble).max(1.0);
        (reach * reach).round() as i32
    }

    fn lake_near(&self, gx: i32, gz: i32) -> Option<(Lake, i32)> {
        // **No lake on a planet's ice sheet** (`planet::POLAR_CAP`): a lake
        // there is water standing on the ice under the coldest air the world
        // has, a disc of ice in a field of snow that nothing could have made.
        // Asked here and not only where the bowl is dug, because the column
        // tiles take their waterline from this too -- a lake refused only at
        // the dig is a lid of ice laid over undug snow. Nought on a plane.
        if self.preset == Preset::Test || self.polar_cap(gx, gz) > 0.0 {
            return None;
        }
        // A wide lake first; no pond is ever let into its footprint, so a
        // column is in one or the other and never both.
        if let Some(wide) = self.wide_lake_near(gx, gz) {
            return Some(wide);
        }
        let cell = self.pond_cell();
        let (cell_x, cell_z) = (gx.div_euclid(cell), gz.div_euclid(cell));
        let (cx, cz, radius, _) = self.lake_candidate(cell_x, cell_z);
        let (dx, dz) = (gx - cx, gz - cz);
        let d2 = dx * dx + dz * dz;
        // Widened by the wobble: a column the shore has been pushed out
        // to is a column that has to be asked about, and rejecting it
        // here would cut the lake off in a straight line.
        let outer = radius + self.pond_wobble(radius).ceil() as i32 + 1;
        if d2 > outer * outer {
            return None;
        }
        self.lake_site(cell_x, cell_z).map(|lake| (lake, d2))
    }

    /// The top of the standing water over a column: the sea, or a lake.
    ///
    /// The sea's level everywhere the column is not a lake bed, which
    /// keeps every rule written against `SEA_LEVEL` true on dry land --
    /// a shore column beside a lake is *not* under this level, and so
    /// is not flooded by it.
    fn water_level_at(&self, gx: i32, gz: i32) -> i32 {
        match self.lake_near(gx, gz) {
            Some((lake, d2)) if d2 <= self.lake_reach2(&lake, gx, gz) => lake.water,
            _ => SEA_LEVEL,
        }
    }

    // ---- the rock ----

    /// Which rock lies under the soil here, and how many layers of it
    /// there are before the plain stone underneath.
    ///
    /// Three rocks and a default, each laid where its kind forms, so a
    /// dig tells you where you are as surely as the surface does:
    ///
    /// * **Sandstone under sand.** Deserts, beaches and the sandy sea
    ///   floor: sand that has been sand long enough. Six to ten layers.
    /// * **Limestone under the lowlands.** Plains, woods, savanna,
    ///   marsh, bog and the river country between them -- the flat
    ///   ground that was once a sea floor, which is what limestone is.
    ///   Eight to fourteen layers, and this is the one that matters to
    ///   a player: flint forms in limestone, so a knapper learns to
    ///   look for the pale rock (see `flint_spacing`).
    /// * **Granite in the high country.** The mountains' own rock, and
    ///   the first rock a flint pick will not bite. Under the mountain
    ///   biomes for the top layers, and *everywhere* above the granite
    ///   line (`granite_from`), whatever the biome says: a high ridge
    ///   is the same rock however the climate paints its top.
    /// * **Stone below all of it**, and under everything else -- taiga,
    ///   tundra, dead forest, the deep sea floor.
    ///
    /// The thickness comes from one flat noise field, so the boundary
    /// between an upper rock and the stone under it wanders by a few
    /// layers across a hillside rather than lying at one depth like a
    /// sheet. Read once per column and not per cell: the rock loop is
    /// the hottest in the generator, and a noise sample per rock cell
    /// would cost more than the caves do.
    ///
    /// Returns the rock and its thickness; the third number is the
    /// granite line for this column.
    fn stratum(&self, gx: i32, gz: i32, biome: Biome, surface: Surface) -> (BlockId, i32, i32) {
        let wander = self.fbm(&self.strata_noise, gx as f64, gz as f64, 0.021, 2);
        // Layers either side of the middle thickness. Clamped, because
        // `fbm` is only *roughly* -1..1 and a bed that came out fifteen
        // layers thick where the doc comment promises fourteen is the
        // kind of number a test catches and a player does not -- until
        // it is the layer that hides the copper.
        let swing = |layers: f64| (wander * layers).round().clamp(-layers, layers) as i32;
        // The line above which every rock is granite, wobbled by the
        // same field so it is a contour of the rock rather than a
        // horizontal plane cutting every mountain at one height.
        let granite_from = SEA_LEVEL + 55 + swing(6.0);
        let sandy = matches!(biome, Biome::Desert | Biome::Beach)
            || surface.filler == BLOCK_SAND
            || surface.top == BLOCK_SAND;
        // **Which of a biome's rocks, from a second, much broader field**:
        // a country of chalk or of gneiss is tens of chunks across, so a
        // player walks *into* one, and the rock under a hill says which
        // country it is. One more sample per column, not per cell, for the
        // reason above. See `ground` for what each rock decides.
        //
        // The pairings are the geology's: shale is the mud of the wet
        // lowlands turned to rock, chalk and dolomite are limestone's
        // kin, quartzite is sandstone baked, gneiss, marble and diorite
        // are the roots of mountains, andesite the lava of high peaks, tuff
        // the ash under a dead forest.
        let region = if ground_on() { self.fbm(&self.strata_noise, gx as f64 - 3301.0, gz as f64 + 4409.0, 0.0045, 1) } else { -0.2 };
        // **A volcano is its own rock to its summit** (`volcanoes`): no granite
        // line is asked of a cone, a cinder cone or a flow, and the rock goes
        // down through all of what the volcano built.
        if let Some((rock, thickness)) = self.volcanic_rock(gx, gz) {
            return (rock, thickness + swing(3.0), i32::MAX);
        }
        use crate::types::{
            BLOCK_ANDESITE, BLOCK_CHALK, BLOCK_DIORITE, BLOCK_DOLOMITE, BLOCK_GNEISS, BLOCK_MARBLE, BLOCK_QUARTZITE,
            BLOCK_SHALE, BLOCK_TUFF,
        };
        // **The rock of the plates' history**, in the `Catchments` edition,
        // over the biome's: see `province`. A desert's sand is still laid on
        // sandstone -- a dune sea is what lies on a basin, whatever is under.
        if self.catchments() && biome != Biome::Desert {
            if let Some(rock) = self.province_rock(gx, gz, biome, region) {
                // **And an arc's peaks and an island's are lava, not
                // granite**: a granite line over an andesite range put granite
                // on every summit of the arc, the one rock its summits are not.
                // A collision belt keeps the line -- granite is what rises in
                // the roots of one.
                let volcanic = self.ice_and_fire() && matches!(rock, BLOCK_ANDESITE | BLOCK_BASALT);
                return (rock, 12 + swing(3.0), if volcanic { i32::MAX } else { granite_from });
            }
        }
        if sandy {
            let rock = if biome == Biome::Desert && region > 0.2 { BLOCK_QUARTZITE } else { BLOCK_SANDSTONE };
            return (rock, 8 + swing(2.0), granite_from);
        }
        let lowland = |other: BlockId, above: f64| if region > above { other } else { BLOCK_LIMESTONE };
        // **The soft rock is where the vales are**, in a world with
        // landforms: the region field that picks the rock is the one that
        // holds the relief up (`landforms::hardness`), so its low end -- the
        // ground worn lowest -- is shale, the mud of old vales turned to
        // rock, under whatever grows on it. Chalk downs over clay vales is
        // the commonest lowland on the Earth that has any shape at all.
        if self.scale.landformed()
            && region < -0.25
            && matches!(biome, Biome::Plains | Biome::Forest | Biome::BirchForest | Biome::Steppe | Biome::Hills)
        {
            return (BLOCK_SHALE, 11 + swing(3.0), granite_from);
        }
        match biome {
            Biome::Plains | Biome::Forest | Biome::Steppe => (lowland(BLOCK_CHALK, 0.2), 11 + swing(3.0), granite_from),
            // Downs are chalk where the rock is at all hard -- the hardness
            // that stood them up -- and limestone below it.
            Biome::Hills => (lowland(BLOCK_CHALK, 0.05), 11 + swing(3.0), granite_from),
            Biome::BirchForest | Biome::Savanna => (lowland(BLOCK_DOLOMITE, 0.15), 11 + swing(3.0), granite_from),
            Biome::Swamp | Biome::Bog | Biome::River => (lowland(BLOCK_SHALE, -0.1), 11 + swing(3.0), granite_from),
            Biome::Mountains => {
                let rock = match region {
                    r if r > 0.3 => BLOCK_MARBLE,
                    r if r > 0.0 => BLOCK_GNEISS,
                    r if r < -0.25 => BLOCK_DIORITE,
                    _ => BLOCK_GRANITE,
                };
                (rock, 11 + swing(3.0), granite_from)
            }
            Biome::SnowyPeaks => {
                (if region > -0.05 { BLOCK_ANDESITE } else { BLOCK_GRANITE }, 11 + swing(3.0), granite_from)
            }
            // The old north: stone, and gneiss where the field says.
            Biome::Taiga | Biome::Tundra if region > 0.15 => (BLOCK_GNEISS, 9 + swing(3.0), granite_from),
            Biome::DeadForest => (BLOCK_TUFF, 8 + swing(2.0), granite_from),
            _ => (BLOCK_STONE, 0, granite_from),
        }
    }

    /// **Which province of the plates a column is in**: an ocean island, an
    /// active margin, a collision, or the country between, which keeps the
    /// rock its biome lays. In the `Catchments` edition, on a planet.
    ///
    /// TFC sorts its regions into ocean, volcanic, land and uplift, each with
    /// its own rocks from the top down; its regions are a noise. Ours have a
    /// history (`plates`): a continent rifted from one, drifted, rode over the
    /// ocean on the edge it drifted toward and ran into its neighbour. So the
    /// province is read off that history rather than rolled:
    ///
    /// * **An ocean island is lava**: basalt to its roots, the hot spot's
    ///   rock (`scale::island_field`).
    /// * **An active margin** -- trench, coast and cordillera on the edge a
    ///   piece drifted toward -- is the arc's: andesite on its ranges (the
    ///   rock is named for the Andes) and basalt on its coast and plain,
    ///   where the flows ran down to the sea.
    /// * **A collision belt** is metamorphic: the rock of two continents
    ///   buried and baked between them -- marble where the region field
    ///   says the beds were limestone, gneiss where they were anything else.
    ///
    /// Everything else -- the passive coasts, the interiors, the worn old
    /// belts -- is the sedimentary country `stratum` always laid, so the
    /// hardness that stands a ridge up (`landforms::hardness`) and the flint
    /// in the chalk are where they were.
    ///
    /// Rejected: **TFC's whole column of rock by depth per province.** The
    /// beds under the upper rock are laid by depth already (`beds_at`), and
    /// the ores are keyed to the host they sit in (`lode::host`): a province
    /// that changed the deep beds would move every lode in it. The upper rock
    /// is what a player sees and digs, and what a province changes. Rejected
    /// too: **schist, rhyolite and the rest of a geologist's list** -- the
    /// rocks here are the ones with a block, a texture and a tier.
    pub(super) fn province_rock(&self, gx: i32, gz: i32, biome: Biome, region: f64) -> Option<BlockId> {
        use crate::types::{BLOCK_ANDESITE, BLOCK_GNEISS, BLOCK_MARBLE};
        if self.island_field(gx, gz).is_some() {
            return Some(BLOCK_BASALT);
        }
        let slow = self.slow_field_pair(gx, gz);
        let (arc, suture) = slow;
        if arc > PROVINCE_LINE && arc >= suture {
            return Some(match biome {
                Biome::Mountains | Biome::SnowyPeaks | Biome::Hills => BLOCK_ANDESITE,
                _ => BLOCK_BASALT,
            });
        }
        if suture > PROVINCE_LINE {
            return Some(if region > 0.0 { BLOCK_MARBLE } else { BLOCK_GNEISS });
        }
        None
    }

    /// The deep rock at `y`, in a column whose granite line is
    /// `granite_from`: which bed of the basement a cave wall cuts.
    ///
    /// ## Why the deep rock stopped being one grey block
    ///
    /// `stratum` lays a country's own rock in the dozen layers under the
    /// soil and everything below that was `BLOCK_STONE` -- so a chamber
    /// forty blocks down was the same wall whichever world, whichever
    /// country and whichever depth it was in, and the rock the player had
    /// learned to read on the surface said nothing at all about what was
    /// under it. **Strata are horizontal and they are what a cave wall
    /// shows**: limestone over sandstone over the granite basement, each
    /// bed at its own depth, and a shaft driven straight down passes
    /// through all of them in order.
    ///
    /// What it is *for*, beyond the picture: every bed is a rock with its
    /// own hardness and its own tier (`ground`, `blocks`' rows), so how
    /// deep you are is how hard the wall is. The granite basement is the
    /// floor a flint pick will not bite -- which is exactly the depth the
    /// iron is at (`ore_at`, `ROOTS`), so "iron is not rare, it is deep and
    /// hard" is now true of the rock around it and not only of the ore.
    /// And the limestone bed is where dripstone forms
    /// (`dripstone::forms_in`), so a chamber hung with spikes is a chamber
    /// at a depth a player can learn.
    ///
    /// ## Why it costs one sample a column and not three
    ///
    /// **The beds dip with the granite line**, which the column has already
    /// paid a sample for: one basin, one set of beds, and a player who has
    /// learned that the granite comes lower here has learned that the
    /// limestone does too -- which is what beds laid in one basin actually
    /// do. Rejected: a field of its own per bed. Three more `fbm` reads a
    /// column, in the hottest loop in the generator, to make beds wander
    /// out of step with a line nobody can see from inside the same cave.
    /// One field, read once a column, moves all three boundaries and does
    /// not (see below) move them the same way.
    ///
    /// Measured, against the Earth's generator on the same chunks in the
    /// same binary (`what_the_landforms_cost_a_chunk`): 4.16 / 4.40 ms a
    /// chunk for the Earth, 4.14 / 4.63 for the landforms with the beds and
    /// the dripstone columns in them -- the same numbers the landforms ran
    /// at before, which is what no new noise sample looks like.
    ///
    /// Rejected: **beds that follow the surface** rather than sea level.
    /// A bed is a sheet laid down before the hill was worn into shape; one
    /// that followed the ground would rise into every mountain and read as
    /// a paint job on the terrain instead of as geology.
    ///
    /// ## Why the beds stopped being one thickness
    ///
    /// Every boundary used to dip by the same `dip`, so every bed came out
    /// **exactly fourteen layers thick in every column of every world** --
    /// measured (`probe_beds`): the sandstone 14..14, the limestone 14..14,
    /// a standard deviation of nought. A cave wall showed three bands of one
    /// width lying parallel, which is a paint job by another route: real beds
    /// were laid down by a sea that came and went, so one swells where the
    /// next pinches, and a bed can run out altogether against a rise in the
    /// one under it. So each boundary now carries its own swing off a field
    /// that turns over in about sixty blocks -- a cave's length, not a
    /// province's -- and the swings are taken **opposite ways**, so where the
    /// sandstone's floor rises its ceiling falls and the bed pinches.
    /// Measured after: the sandstone runs 8 to 20 layers with a standard
    /// deviation of 2.0, the limestone 7 to 20 with 2.3.
    ///
    /// One sample a column for the three of them, not three: the beds of one
    /// basin were laid by one sea, and three fields would make three
    /// unrelated sheets that happen to be stacked. See `Beds::at`.
    /// Where the beds end under a column, or `Beds::NONE` in a world of a
    /// scale that has no beds. One `fbm` read, paid once a column in
    /// `build_column_tile` and nowhere else.
    ///
    /// **Its own field and its own offset, not the strata's own `wander`.**
    /// `stratum` reads that field at 0.021 to pick the thickness of the
    /// *upper* rock, the dozen layers under the soil -- so beds keyed to it
    /// would swell exactly where the soil's rock ran deep, forty blocks
    /// overhead and for no reason a player could ever see. The offset and
    /// the frequency are the bed's own; the Perlin is shared because a
    /// permutation table read at another place and another scale is another
    /// field.
    fn beds_at(&self, gx: i32, gz: i32, granite_from: i32) -> Beds {
        if !self.scale.landformed() {
            return Beds::NONE;
        }
        Beds::at(
            granite_from,
            self.fbm(&self.strata_noise, gx as f64 + 1_657.0, gz as f64 - 4_871.0, 0.017, 2),
            // **Where the deep clay is, off the clay field and not off the
            // beds' own.** Keyed to `swell` it would have been free -- the
            // sample is already in hand -- and it would have laid the clay
            // exactly where the sandstone pinches, every time: one thing
            // read twice, which a player eventually notices as a rule.
            // These are two ages of the world that have nothing to do with
            // each other, so they get two fields, and the deposit field is
            // the one that already answers "where is the clay" at the
            // surface (`deposit`).
            if clay_off() {
                // Below `CLAY_LENS_EDGE` whatever the field says, and the
                // sample not taken: the switch has to cost what the rule
                // costs, or it prices something else. See `CLAY_OFF`.
                -1.0
            } else {
                self.fbm(&self.deposit_noise, gx as f64 - 12_907.0, gz as f64 + 6_143.0, CLAY_LENS_FREQUENCY, 2)
            },
        )
    }

    fn bedded_rock(y: i32, beds: Beds) -> BlockId {
        // The parting first, because it is the only test most columns fail
        // on their first comparison: `clay_from` is `i32::MAX` wherever
        // there is no lens, and that is four columns in five.
        if y >= beds.clay_from && y < beds.clay_to {
            BLOCK_CLAY
        } else if y < beds.granite {
            BLOCK_GRANITE
        } else if y < beds.sandstone {
            BLOCK_SANDSTONE
        } else if y < beds.limestone {
            BLOCK_LIMESTONE
        } else {
            // The top of the deep rock is still the grey stone the game has
            // always had. Deliberately: a player's first shaft has to reach
            // something they recognise, and a world whose every layer was a
            // named rock would have no plain rock left to name them against.
            BLOCK_STONE
        }
    }

    /// Which biome a column belongs to.
    ///
    /// The order of the tests is the whole classifier. Height decides
    /// first, because being under water or on a peak overrides any
    /// amount of rainfall; then temperature, because nothing grows in a
    /// frozen desert either way; then humidity, which is what separates
    /// the temperate biomes from each other.
    pub fn biome_at(&self, gx: i32, gz: i32) -> Biome {
        { let (px, pz) = self.on_planet(gx, gz); self.biome_on_planet(px, pz) }
    }

    fn biome_on_planet(&self, gx: i32, gz: i32) -> Biome {
        // One field, one biome: what F3 says standing on the test world
        // should be the same wherever you stand on it, or the readout is
        // reporting the noise of a world this one is not.
        if self.preset == Preset::Test {
            return Biome::Plains;
        }
        let height = self.height_on_planet(gx, gz);
        self.biome_from(gx, gz, height)
    }

    fn biome_from(&self, gx: i32, gz: i32, height: i32) -> Biome {
        // **Which kind of water, and whose shore.**
        //
        // Height alone cannot tell a river from the sea: both are cells
        // under the waterline. What separates them is *why* they are
        // under it -- the sea is where the land itself never rose, and a
        // river is a cut through land that did. The continent spline is
        // exactly that number, taken before the river was carved, so
        // asking it costs the coast nothing and gives the river back its
        // banks.
        //
        // Without it a channel through a forest was `ocean` with a bar
        // of beach sand down both sides of it, a hundred blocks from any
        // sea. The sand was the visible half; the classification was the
        // half that stopped anything growing there.
        // Only water columns and the strip just above them can be
        // either, so the sample is taken for the handful of columns
        // that can change their answer rather than for all of them.
        // `height_at` has already paid for this field once; asking
        // again on every column of the world would be a fifth of the
        // cost of a chunk to answer a question about its shoreline.
        if height > SEA_LEVEL + 2 {
            return self.land_biome(gx, gz, height);
        }
        // **A floe is ice, not a beach.** The pack at the cap's edge
        // (`planet::CAP_EDGE`) stands two blocks over the sea it floats on,
        // which is a beach's height by the sea -- and every floe came out a
        // strip of sand, a tan line ruled round both poles from orbit.
        if height >= SEA_LEVEL && self.lap.is_some() && ranges::reworked() && self.polar_cap(gx, gz) > 0.5 {
            return Biome::IceSheet;
        }
        // **A delta's land and channels are the river's**, though the coast
        // field under them is the sea's: mud and reeds, not a beach, and its
        // channels a river's water (`trunks::Mouth`).
        let by_the_sea =
            spline(CONTINENT_SPLINE, self.continent(gx, gz)) <= SEA_LEVEL as f64 + 2.5 && !self.in_delta(gx, gz);

        if height < SEA_LEVEL {
            return if by_the_sea { Biome::Ocean } else { Biome::River };
        }
        // The sandy strip is three blocks of height rather than two.
        // The coast spline is deliberately steep -- see the module docs
        // -- so the ground climbs away from the waterline quickly, and
        // classifying by a narrow band of height would leave a beach one
        // block wide, which reads as a line rather than as a shore.
        //
        // Only against the sea, though. A river bank belongs to the
        // country it runs through: meadow in a meadow, taiga in taiga.
        if height <= SEA_LEVEL + 2 && by_the_sea {
            return Biome::Beach;
        }
        self.land_biome(gx, gz, height)
    }

    /// Everything above the waterline that is not a beach: the climate
    /// classifier proper.
    ///
    /// Split out so the common case -- a column of dry land, which is
    /// most of the world and all of the hot loop -- never pays for the
    /// coast test above it.
    fn land_biome(&self, gx: i32, gz: i32, height: i32) -> Biome {
        // **A planet's ice and its sand first**, and only a planet's: the
        // polar cap is the ice sheet whatever else the column would be, and a
        // dune ridge is desert whatever the local lobes of rain say, so a
        // ridge of sand never stands in a savanna or a marsh in a dune
        // corridor (`planet::sand_sea_exact`). Two lookups on the slow
        // lattice, and none on a plane.
        if self.lap.is_some() {
            if self.polar_cap(gx, gz) > 0.5 {
                return Biome::IceSheet;
            }
            if self.sand_sea(gx, gz) > planet::SAND_DESERT {
                return Biome::Desert;
            }
        }
        let temperature = self.surface_temperature(gx, gz, height);
        // With the ground's own share at the Earth's scale -- a glade in a
        // forest province, a grove in a steppe, a marsh in a floodplain --
        // which the tint and the air do not read. See `mosaic_wetness`.
        let humidity = self.humidity(gx, gz) + self.mosaic_wetness(gx, gz, height);
        // Hill or plain country: (0, 0) in any world without landforms, so
        // every test below reads as it always did there.
        let (plain, hill) = if self.scale.landformed() { self.landform(gx, gz, self.highland(gx, gz)) } else { (0.0, 0.0) };
        // **The ground's own say** on a planet of the `Catchments` edition
        // (`lie`): a ridge drier and a fold wetter, the floor of a closed
        // hollow wet and low, a shaded slope cooler and wetter, the tree line
        // lower where the wind has it -- and the river's gallery, which is
        // read below by the woods and not by the marsh. `None` in every other
        // world, which chooses its biomes exactly as it did.
        let lay = self.lay(gx, gz, height);
        let (temperature, humidity) = match lay {
            Some(lay) => (temperature - lay.chill, lay.soaked(humidity)),
            None => (temperature, humidity),
        };

        // High ground. Snow line follows temperature rather than a fixed
        // altitude, so a peak in the tropics can still be bare rock
        // while a lower one further north is white.
        //
        // **The snow threshold is colder than the one that makes
        // lowland tundra**, and that is what keeps the map continuous.
        // It used to be warmer (-0.30 against -0.42), which meant a
        // merely coolish column became a snowfield the instant it
        // crossed the height line -- while its neighbour one block
        // lower, at the same temperature, was still temperate grass.
        // Plains touching snowy peaks, with the tundra and the conifers
        // that belong between them missing entirely. Now anything cold
        // enough to be white up here is cold enough to be tundra down
        // there, so the bands are always walked through in order.
        // **Fifty above the sea, and it was twenty-two** while the world
        // was sixty-four tall. The mountain line is a statement about the
        // relief, not a height: the same twenty-two blocks after the
        // relief was made two and a half times taller turned half of all
        // land into bare "mountains" -- measured, 35 to 50 per cent against
        // 11 to 18 before -- and the woods on every hillside went with it.
        // Scaled with the relief, the shares come back to what they were.
        //
        // **Higher in hill country**, by as much as the downs stand: a down
        // is turf to its crown, and one whose crown crossed the line would be
        // a bald patch of "mountains" on every hilltop of the downs.
        //
        // **Stretched with a planet's relief** (`lapse_stretch`), for this
        // note's own reason: its ranges stood half again as tall when the
        // world went to 384, and a line left at forty-two bared their whole
        // new flank of its woods.
        let mountain_line = SEA_LEVEL + (42.0 * self.lapse_stretch()) as i32 + (hill * 20.0) as i32;
        let mountain_line = match lay {
            Some(lay) => mountain_line + lay.tree_line.round() as i32,
            None => mountain_line,
        };
        if height > mountain_line {
            return if temperature < -0.60 {
                Biome::SnowyPeaks
            } else {
                Biome::Mountains
            };
        }

        // **A border is a band, not a line** ("переход между биомами слишком
        // резкий"), on a planet. Every line below is a threshold on a field
        // that turns over in kilometres, so the country changed in one block:
        // a ruled edge of dry turf against green, of a wood against open
        // grass, straight across the hills. The fields are nudged here by a
        // small wobble that turns over in a dozen blocks (`biome_wobble`), so
        // near a threshold the two sides interleave -- tongues and islands of
        // each in the other, a few dozen blocks deep -- and everything a biome
        // decides (the turf, the trees, the cover, the plants) blends across
        // it at once, because all of it reads this answer.
        //
        // Only below the mountain line: a peak's snow already follows the
        // temperature and height together, and is a line on purpose.
        //
        // Rejected: **blending each thing separately** -- a tint across the
        // border, a tree spacing that eases, a surface dithered by its own
        // roll -- three mechanisms to keep in step, where one answer read by
        // everything cannot disagree with itself; and **white noise** on the
        // thresholds, which is single columns of the wrong turf peppered
        // along the edge rather than a country giving way to another. Not on
        // a plane, which may have been explored already and must grow its
        // new chunks as it grew its old ones.
        let (temperature, humidity, plain, hill) = match self.biome_wobble(gx, gz) {
            Some(w) => (
                temperature + w * BLEND_TEMPERATURE,
                humidity + w * BLEND_HUMIDITY,
                plain + w * BLEND_LANDFORM,
                hill - w * BLEND_LANDFORM,
            ),
            None => (temperature, humidity, plain, hill),
        };
        // **What the marsh and the bog read, and what the woods read**, two
        // numbers only where the ground has its say (`lie`). The bog and the
        // marsh are wet *ground*: the rain, and low land -- the sea's level,
        // or the floor of a hollow nothing drains. The woods are wet *roots*:
        // the rain, or a river's water under a gallery. A river bank drains
        // toward the river and is no marsh for having one beside it.
        let (soaked, low, humidity) = match lay {
            Some(lay) => (humidity, height <= SEA_LEVEL + 4 || lay.sodden > 0.5, lay.wooded(humidity)),
            None => (humidity, height <= SEA_LEVEL + 4, humidity),
        };

        if temperature < FREEZING {
            // Cold, and split three ways rather than two.
            //
            // **Wet *and* low is a bog**, and it is tested first for
            // the same reason the swamp is tested before the forest
            // further down: a waterlogged hilltop is not a thing. Same
            // height rule as the swamp, so the two read as one landform
            // at two temperatures -- walk south out of a bog and it
            // becomes a marsh.
            //
            // The humidity line is the *same one* the temperate band
            // uses to tell wet country from dry, which is not a
            // coincidence worth hiding: "wet enough for a wood" and
            // "wet enough for a bog" are the same amount of rain
            // falling on ground that is either draining or not, and the
            // height test is what decides which. It leaves a bog at
            // about a third of a percent of the world -- half as common
            // as a marsh and about as common as a river, which is a
            // place you come across rather than one you live in. See
            // `a_bog_is_rare_but_not_a_rumour`.
            //
            // Then conifers where it is merely damp, and bare tundra
            // where it is not.
            if soaked > WET && low {
                return Biome::Bog;
            }
            return if humidity > -0.10 {
                Biome::Taiga
            } else {
                Biome::Tundra
            };
        }

        // **Wet *and* low is a marsh at any warmth above freezing**, tested
        // before the hot band for the reason the bog is tested before the
        // conifers. It used to sit inside the temperate branch only, which
        // was harmless while the hot line was high; when the savanna was
        // widened into the warm half of the temperate band it took the
        // marshes there with it, and seed 4242 had none left on a
        // four-thousand-block transect. A savanna on waterlogged ground is
        // not a savanna.
        if soaked > 0.34 && low {
            return Biome::Swamp;
        }

        // **A planet's wet tropics are forest.** Every hot column was a
        // desert or a savanna, which on a plane laid at one latitude was the
        // dry belt's business and nothing else's -- and on a planet it was
        // the whole equator: from orbit a tan band round the middle of every
        // continent where the Earth has the Congo and the Amazon. A savanna
        // is the hot country that is dry for half the year; the country the
        // equator's rains never leave is forest. Planet only, so a hot world
        // laid on the plane keeps every savanna it had.
        if temperature > HOT && humidity > WET && self.lap.is_some() && ranges::reworked() {
            return Biome::Forest;
        }
        if temperature > HOT {
            // Hot. Dry is desert, anything else is savanna.
            //
            // **Warm, not only hot, and desert only where it is truly dry.**
            // With the line at 0.14 and the desert taking everything drier
            // than -0.05, the savanna came out 10, 1, 5 and 7 per cent of
            // the land over four seeds -- on one of them a biome you could
            // walk a whole world without seeing -- while the warm edge of
            // the temperate band went to plain and dead wood. A savanna is
            // the wide middle of warm, seasonally dry country, and it has
            // to be big enough to be a journey. See `biome_shares` for the
            // numbers these two thresholds were measured at.
            //
            // **Not lower than this**: at 0.04 a taiga came within 1 436
            // blocks of a savanna on seed 99, and
            // `no_walk_leads_from_a_taiga_to_a_desert_inside_a_kilometre`
            // holds that line at fifteen hundred. The cold band does not
            // move, so every step the hot line takes towards it is a
            // shorter walk from conifers to acacias.
            return if humidity < DESERT_HUMIDITY {
                Biome::Desert
            } else {
                Biome::Savanna
            };
        }

        // Temperate, split by rainfall into bands that each look like
        // something: bare dead wood, open plain, closed forest. The
        // fourth, swamp, was taken out above the hot band.
        //
        // **The landforms first** (`landforms`): open hill country from the
        // dry edge of the meadow to a little into the forest's rain -- a
        // down is grass with groves, and rain enough for a closed wood is a
        // wooded hill, which is a forest -- and steppe on plain country
        // wherever a meadow would be, unless it burned.
        if hill > 0.5 && humidity > -0.26 && humidity <= HILL_WOOD_LINE {
            return Biome::Hills;
        }
        if plain > 0.5 && humidity <= WET && (humidity > -0.26 || !self.burnt(gx, gz)) {
            return Biome::Steppe;
        }
        if humidity > WET {
            // Wet temperate country, split once more by temperature.
            // Birch takes the cool half, which puts it between the oak
            // forest and the taiga -- so the walk from one to the other
            // goes through it rather than stepping over it.
            //
            // The threshold is well inside the temperate band (which
            // runs to -0.42) rather than at its edge, so a birch wood is
            // a place with room in it rather than a fringe a few columns
            // wide along the taiga.
            if temperature < -0.16 {
                Biome::BirchForest
            } else {
                Biome::Forest
            }
        } else if humidity > -0.26 || !self.burnt(gx, gz) {
            // **Dry temperate country is a meadow unless it burned.** It
            // used to be dead wood wherever it was dry enough -- measured, a
            // tenth to a sixth of all land on four seeds, the second
            // commonest biome in the world -- and a place that common is not
            // a place, it is a colour. See `burnt`.
            Biome::Plains
        } else {
            Biome::DeadForest
        }
    }

    /// Whether dry temperate country here is a wood that burned.
    ///
    /// **A patch field over the dry band, not a drier threshold**, and the
    /// difference is the whole of what "rare" means. Moving the dry line
    /// down would thin the dead wood evenly -- a fringe of bare trunks along
    /// every dry meadow, still everywhere, only narrower. A fire is an event:
    /// it takes a stretch of country and leaves the next one standing. So
    /// the dead wood is where the dry band and a slow field of burn scars
    /// overlap, and what a player finds is a grey clearing a few hundred
    /// blocks across in open country, with meadow all round it.
    ///
    /// Off the ash field, far from where `ashy` samples it: the field that
    /// decides where the ash lies inside a burnt wood is the natural owner
    /// of where the woods burned, and a new noise generator for one question
    /// is a cost with no answer. Asked only of columns already in the dry
    /// band, which is a fifth of temperate land.
    /// The small wobble a planet's biome borders are drawn through, -1 to 1,
    /// or `None` where they are lines: on a plane, and with
    /// `PRIMITIVE_BIOME_BLEND=0` (the "before" of a picture, in the same
    /// binary). See `land_biome`.
    fn biome_wobble(&self, gx: i32, gz: i32) -> Option<f64> {
        if self.lap.is_none() || !biome_blend() {
            return None;
        }
        #[cfg(test)]
        if BIOME_LINES.with(std::cell::Cell::get) {
            return None;
        }
        Some(self.fbm(&self.ash_noise, gx as f64 - 73_310.0, gz as f64 + 40_127.0, BLEND_FREQUENCY, 2))
    }

    fn burnt(&self, gx: i32, gz: i32) -> bool {
        self.fbm(&self.ash_noise, gx as f64 + 51_130.0, gz as f64 - 29_170.0, DEAD_WOOD_FREQUENCY, 2)
            > DEAD_WOOD_THRESHOLD
    }

    /// What the top of a column is made of, and what sits just under it.
    ///
    /// Generation itself goes through the column cache, which already
    /// has the biome and the slope; this is the same question asked from
    /// outside, and the tests are what ask it.
    ///
    /// **The lake bed and the bog's peat too**, which the cache lays over
    /// `surface_for` and this used not to: a pond's two layers of silt read
    /// here as a meadow's four or five. Both now go through the same two
    /// functions the cache calls. What it still does not know is the clay
    /// and gravel the cache lays on the banks of standing water, which
    /// depend on the neighbouring columns -- a test that has to agree with
    /// the chunk to the block reads `ColumnCache` itself, as
    /// `ore_is_always_in_rock_and_never_in_a_hole` does.
    #[cfg(test)]
    fn surface_at(&self, gx: i32, gz: i32, height: i32) -> Surface {
        let biome = self.biome_from(gx, gz, height);
        let mut surface = surface_for(height, biome, self.slope_at(gx, gz, height));
        surface = self.island_shore(gx, gz, biome, surface);
        if let Some(bed) = Self::lake_bed(height, self.water_level_at(gx, gz)) {
            surface = bed;
        }
        // A planet's rocky shore, as the cache lays it (`coasts`). The sea
        // bed's patches are not asked here, so the surf's sand is what it
        // replaces in both.
        if let Some(shore) = self.rocky_shore(gx, gz, height, biome, surface) {
            surface = shore;
        }
        // A tor's bare rock, as the cache lays it (`landforms::tor`).
        if height > self.water_level_at(gx, gz) && self.on_a_tor(gx, gz) {
            surface = Surface { top: BLOCK_COBBLESTONE, filler: BLOCK_STONE, soil: 1 };
        }
        if biome == Biome::Bog && surface.filler == BLOCK_PEAT {
            surface.soil = Self::bog_soil(self.seed, self.wrap_x(gx), gz);
        }
        // The skin of soil over a clay bed, which the cache also lays and
        // which a test that reads a depth out of this has to see: a column
        // in clay country keeps the turf and one layer, and `rock_top` is
        // two below its ground rather than five. See `CLAY_BED_SOIL`.
        if surface.filler != BLOCK_PEAT
            && self.clay_bed(gx, gz, height, self.water_level_at(gx, gz), self.uphill_at(gx, gz), biome) > 0
        {
            surface.soil = surface.soil.min(CLAY_BED_SOIL);
        }
        surface
    }

    /// The tallest step *up* to a neighbouring column: what the clay reads
    /// instead of the slope, asked from outside the column cache. See
    /// `CLAY_BED_UPHILL`.
    ///
    /// Four more height lookups, which is why the cache does not call it --
    /// it has the neighbours in hand already.
    #[cfg(test)]
    fn uphill_at(&self, gx: i32, gz: i32) -> i32 {
        let height = self.height_at(gx, gz);
        [(1, 0), (-1, 0), (0, 1), (0, -1)]
            .iter()
            .map(|&(dx, dz)| self.height_at(gx + dx, gz + dz) - height)
            .max()
            .unwrap_or(0)
    }

    /// A lake bed's surface, for a column with water standing over it
    /// above the sea; `None` anywhere else.
    ///
    /// The sea's own beds are `surface_for`'s business, by depth; a lake
    /// is dry land the water stands on, and dry land's surface is turf,
    /// which under a pond is wrong in the one way a player looks straight
    /// down at. Sand in the shallows and silt below, as the sea has.
    fn lake_bed(height: i32, water: i32) -> Option<Surface> {
        (height < water && height >= SEA_LEVEL).then(|| {
            if water - height <= 1 {
                Surface { top: BLOCK_SAND, filler: BLOCK_SAND, soil: 2 }
            } else {
                Surface { top: BLOCK_DIRT, filler: BLOCK_SAND, soil: 2 }
            }
        })
    }

    /// How many cells a swamp pool is dug into this column: 0 for none, 1 for
    /// a pool, 2 for a hole deeper than a player stands. See
    /// `SWAMP_POOL_FREQUENCY`.
    ///
    /// **Only where the water would stay.** The column has to be low, flat
    /// swamp ground above the sea, and every one of its four neighbours has to
    /// stand at least as high as it does -- so a pool is always a hollow or a
    /// level, never a slope, and the water put in it has a wall of ground or of
    /// the next pool's water, at the same height, on every side. That rule is
    /// also what keeps two pools side by side at one waterline: a column beside
    /// a lower one cannot be a pool, so neighbouring pool columns always stand
    /// at the same height, and nothing between them runs downhill when the
    /// water simulation first touches it.
    ///
    /// The cheap questions are asked first and the biome last, because the
    /// biome is the climate fields again and nearly every column in the world
    /// fails on height before it gets there.
    fn swamp_pool(&self, gx: i32, gz: i32, height: i32, water: i32, around: [i32; 4]) -> i32 {
        if !(SEA_LEVEL..=SEA_LEVEL + 4).contains(&height) || height < water {
            return 0;
        }
        if around.iter().any(|&neighbour| neighbour < height) {
            return 0;
        }
        let field = self.fbm(&self.lake_noise, gx as f64 + 3301.0, gz as f64 - 1709.0, SWAMP_POOL_FREQUENCY, 2);
        if field <= SWAMP_POOL_THRESHOLD || self.biome_from(gx, gz, height) != Biome::Swamp {
            return 0;
        }
        if field > SWAMP_HOLE_THRESHOLD {
            2
        } else {
            1
        }
    }

    /// How deep a bog's peat is in this column, counting the top cell --
    /// three to five, so two to four cells of peat under the turf. See the
    /// column cache for why it is not the soil depth the slope gave.
    fn bog_soil(seed: u32, gx: i32, gz: i32) -> i32 {
        3 + (hash2(gx, gz, seed.wrapping_add(0x9EA7)) % 3) as i32
    }

    /// How steep a column is -- see `slope_from` for what the number
    /// means.
    ///
    /// Computed from `height_at` rather than from a cache, so the answer
    /// for a column is the same whichever chunk is asking. A slope taken
    /// from clamped cache lookups would differ at the edges, and two
    /// neighbouring chunks would disagree about what the ground between
    /// them is made of -- which shows up as a strip of the wrong
    /// material along every chunk border.
    ///
    /// Generation itself takes the same measure off the height cache it
    /// has already built, rather than paying for four more columns of
    /// fractal noise apiece; this is the standalone form, and the tests
    /// are what ask for it.
    ///
    /// Planet coordinates, like every other private accessor here
    /// (`on_planet`). `surface_at` calls this beside `biome_from` and
    /// `water_level_at`, which are planet-space, and the three of them
    /// answering about two different places would be a surface made of one
    /// column's biome and another's slope.
    #[cfg(test)]
    fn slope_at(&self, gx: i32, gz: i32, _height: i32) -> f32 {
        slope_from(
            self.height_on_planet(gx + 1, gz),
            self.height_on_planet(gx - 1, gz),
            self.height_on_planet(gx, gz + 1),
            self.height_on_planet(gx, gz - 1),
        )
    }

    /// Tunnels, plus the occasional open room.
    ///
    /// **Tunnels** are the intersection of two independent fields. One
    /// field near zero is a *surface* through the world, and carving it
    /// produces the sheets of empty space a single-field cave system is
    /// famous for. Two fields near zero at once is the intersection of
    /// two surfaces, which is a curve -- so what gets carved is a
    /// winding tunnel you can actually walk along.
    ///
    /// **Caverns** are the same first field far from zero. Reusing it
    /// costs nothing: this is called for every solid cell underground,
    /// which is the hottest loop in generation, and a third field would
    /// mean a third noise evaluation for every one of them. It also puts
    /// the rooms on the same structure as the tunnels -- the tunnel
    /// shell is the boundary of the region the caverns sit inside, so
    /// they tend to connect rather than being sealed pockets.
    ///
    /// Ordered so the common case is one evaluation: the second field is
    /// only sampled for the few cells already close to the tunnel
    /// surface.
    fn is_cave(&self, gx: i32, y: i32, gz: i32) -> bool {
        if y <= BEDROCK_TOP + 1 {
            return false; // never carve through the floor of the world
        }
        // Flatter than they are wide: the vertical frequency is nearly
        // double the horizontal one, so a tunnel is something to walk
        // along rather than a shaft to fall down.
        const FREQ_XZ: f64 = 0.024;
        const FREQ_Y: f64 = 0.045;
        /// How close to zero counts as "on the surface" of a field.
        ///
        /// Widening this does not widen tunnels so much as *multiply*
        /// them, which is exactly the complaint it was narrowed for: at
        /// 0.075 two noise fields agreed often enough that a shaft sunk
        /// anywhere hit a tunnel within a dozen blocks, and an
        /// underground that is always open is not a place you go
        /// looking for anything -- it is the ground being hollow.
        ///
        /// **A cave is meant to be a find.** The rule is the product of
        /// two independent fields being near zero, so the count falls as
        /// the *square*: 0.048 is under two thirds of the old width and
        /// leaves about four tenths of the tunnel it used to make. What
        /// survives is longer runs with rock between them, which is the
        /// shape that makes a lantern worth carrying.
        const TUNNEL: f64 = 0.048;
        let a = self.noise3(&self.cave_noise_a, gx, y, gz, FREQ_XZ, FREQ_Y);

        // Rooms, deep only: one breaking the surface would open a pit in
        // the middle of a field.
        // Rooms are rarer with the tunnels, and for the same reason: a
        // chamber every hundred blocks is scenery, one every few
        // hundred is somewhere you tell somebody about.
        if y <= SEA_LEVEL - 8 && a > 0.78 {
            return true;
        }
        if a.abs() > TUNNEL {
            return false;
        }
        self.noise3(&self.cave_noise_b, gx, y, gz, FREQ_XZ, FREQ_Y).abs() < TUNNEL
    }

    /// A three-dimensional field at a cell: `field` at `(gx f, y vertical,
    /// gz f)` on a plane, exactly the product every cave, dyke and vein was
    /// always read at, and the same closed round the lap on a planet
    /// (`planet::Lap::noise3`).
    #[inline]
    fn noise3(&self, field: &Field, gx: i32, y: i32, gz: i32, frequency: f64, vertical: f64) -> f64 {
        match self.lap {
            Some(lap) => lap.noise3(field, (gx as f64, y as f64, gz as f64), frequency, vertical),
            None => field.get([gx as f64 * frequency, y as f64 * vertical, gz as f64 * frequency]),
        }
    }

    /// Basalt, in dykes: sheets of black rock standing in the deep
    /// stone, wide enough to have to be gone round.
    ///
    /// **A dyke rather than a floor, and the reason is where the iron
    /// is.** The first shape of this was a layer under everything --
    /// the floor of the world -- and the floor of this world is four
    /// blocks thick and holds the richest iron in it (`ROOTS`): a
    /// basalt floor would have buried the ore the deep band exists for
    /// behind a rock that needs bronze, which needs copper and tin,
    /// which are found *above* it. A wall you tunnel round takes
    /// nothing away and still costs a decision -- go round, or come
    /// back with a pick that opens it.
    ///
    /// Two fields at once so the shape is a *sheet* rather than a blob:
    /// one narrow band picks a shell out of a smooth field (the trick
    /// `ore_at`'s veins use), and the second, sampled at a
    /// stretched vertical scale, breaks the sheet into lengths. What
    /// comes out is a wall a few blocks thick that stands through
    /// several layers and stops.
    fn is_basalt(&self, gx: i32, y: i32, gz: i32) -> bool {
        if y > Self::DEEP {
            return false;
        }
        let sheet = self.noise3(&self.ore_noise, gx, y, gz, 0.045, 0.012);
        if !(-0.09..=0.09).contains(&sheet) {
            return false;
        }
        // The second field is what stops the dyke being one wall across
        // the whole world: it is on again, off again along its length.
        self.noise3(&self.strata_noise, gx, y, gz, 0.03, 0.02) > -0.15
    }

    /// Below this, the deep rock. Six under the waterline, so it is the
    /// same depth in every terrain rather than a fixed fraction of a
    /// column that might be a mountain or a sea floor.
    const DEEP: i32 = SEA_LEVEL - 6;
    /// Under this a basalt dyke is gabbro. See `is_basalt`'s caller.
    const GABBRO_BELOW: i32 = BEDROCK_TOP + 14;
    /// ...and this is the roots of the world, where the iron is thickest.
    const ROOTS: i32 = BEDROCK_TOP + 2;

    /// How much copper the shallow rock under ground of this height
    /// holds: nothing under a meadow, everything a mountain shoulder
    /// has to give.
    ///
    /// A ramp rather than a line, and that matters. A hard threshold
    /// puts a contour across the world at one height, and a player who
    /// crossed it would find the copper stop dead along a level that
    /// nothing on the surface explains. A ramp means the foothills have
    /// a little and the shoulder has a lot, so "higher is better" is
    /// something you can *feel* while walking rather than a rule you
    /// have to be told.
    fn copper_country(ground: i32) -> f64 {
        /// Where copper starts being worth a look. Six blocks of relief
        /// above the sea is more than a beach and less than a hill: the
        /// land the game calls low country, and the land a player walks
        /// out of.
        const FOOT: i32 = SEA_LEVEL + 15;
        /// ...and where the rock is as rich as it gets. Measured against
        /// a real world, half the land sits about a third of the way up
        /// this ramp and the top tenth of it is over the end -- so
        /// ordinary rolling country has some copper and the mountains
        /// are where you go when you want a lot of it.
        ///
        /// **Thirty-five, and it was fifty while most of the land was young.**
        /// When the worn window was widened (`terrain_height`, `unworn`)
        /// the mean land came down from twenty-one blocks over the sea to
        /// fourteen and the mountain line's share from fourteen per cent
        /// to six, and copper, which reads the ground's height, fell under
        /// the floor `all_four_ores_are_actually_in_the_ground` holds it
        /// to: 0.078 per thousand of rock on seed 1337. The foot stays
        /// where it is, so a meadow still has none; the shoulder comes
        /// down to where the hills now top out. Forty was tried first and
        /// left seed 7 at 0.092.
        const SHOULDER: i32 = SEA_LEVEL + 35;
        smoothstep(FOOT as f64, SHOULDER as f64, ground as f64)
    }

    /// How deep in tin country this column is: zero outside the
    /// districts, one in the middle of one.
    ///
    /// Two dimensional and very low frequency, so a district is a
    /// *region* of the map -- a few hundred blocks across, with a
    /// richer middle -- and not a depth, a rock or anything else a
    /// player can reason their way to from where they are standing.
    /// That is the whole point of it; see `ore_at`.
    fn tin_country(&self, gx: i32, gz: i32) -> f64 {
        /// Something over two hundred blocks between one district and
        /// the next. Small enough that a world holds a good many, wide
        /// enough that walking out of one is a walk rather than a step.
        const FREQ: f64 = 0.0042;
        /// Where a district begins, and where its heart is. Two octaves
        /// of fbm do not reach ±1, so these are lower than they look:
        /// measured, this leaves tin country at about a sixth of the
        /// map.
        const EDGE: f64 = 0.30;
        const HEART: f64 = 0.56;
        if self.scale.landformed() {
            return self.far_tin_country(gx, gz);
        }
        smoothstep(
            EDGE,
            HEART,
            self.fbm(&self.province_noise, gx as f64, gz as f64, FREQ, 2),
        )
    }

    /// Tin country in a world with landforms: **fewer districts, further
    /// apart, and never the one a player wakes up in.**
    ///
    /// ## What was wrong with the old districts, measured
    ///
    /// The field above covers a sixth of the map in districts a couple of
    /// hundred blocks apart, and the spawn search puts a player down near
    /// the world's origin -- where, in every one of eight seeds measured,
    /// the nearest district began 28 to 33 blocks away and the nearest tin
    /// in the rock was 69 to 222. Bronze was the second half of a shopping
    /// trip to the next valley, and "tin is scarce, and that is what makes
    /// bronze mean something" (`the_ages_are_in_the_order_of_their_scarcity`)
    /// was true of the totals and false of anything a player walked.
    ///
    /// ## What it is now
    ///
    /// * **Half the frequency and a higher edge**: a district is a region
    ///   several hundred blocks across with most of a kilometre between it
    ///   and the next, about one column in ten of the map (measured over
    ///   fifteen hundred blocks round twelve spawns: 9 to 15 per cent, the
    ///   cleared home ground counted in). Read at an offset in the field, because the
    ///   old read was at the lattice point every seed's origin sits on and
    ///   that is exactly the structure that put a district beside every
    ///   spawn.
    /// * **None within `TIN_CLEAR` of the world's origin**, ramped out over
    ///   `TIN_RAMP` (`away_from_home`). The spawn search lands within a
    ///   stone's throw of the origin, so this is "none where you start",
    ///   and the ramp makes the edge of the cleared ground a district
    ///   that thins towards home rather than a circle a prospector could
    ///   draw.
    ///
    /// Rejected: *the rarer field alone.* A field is a field: over enough
    /// seeds one of them puts a district on the spawn, and in that world
    /// the bronze age is the copper age with a second ore beside it. The
    /// clearing is what makes "far" a promise rather than a likelihood.
    /// Rejected too: *moving the spawn out of tin country.* The spawn
    /// search is about gentle land with trees and water in reach, and a
    /// search that also had to dodge a mineral field would trade the first
    /// five minutes for the fortieth hour.
    ///
    /// **Only here.** An Earth world keeps the districts it always had,
    /// because its chunks already on disk were cut from them and a new
    /// chunk beside them must agree (`an_old_worlds_new_chunks_are_the_old_
    /// generators_to_the_block`).
    fn far_tin_country(&self, gx: i32, gz: i32) -> f64 {
        const FREQ: f64 = 0.0021;
        const EDGE: f64 = 0.40;
        const HEART: f64 = 0.62;
        /// Where the field is read from: far enough along it that the
        /// origin of the world is an ordinary point of it.
        const OFFSET: (f64, f64) = (7_411.0, -5_203.0);
        let home = self.away_from_home(gx, gz, TIN_CLEAR, TIN_RAMP);
        if home <= 0.0 {
            return 0.0;
        }
        home * smoothstep(
            EDGE,
            HEART,
            self.fbm(&self.province_noise, gx as f64 + OFFSET.0, gz as f64 + OFFSET.1, FREQ, 2),
        )
    }

    /// Nought within `clear` blocks of this world's own origin, one past
    /// `clear + ramp`, eased between -- and one everywhere in a world
    /// without landforms, which never had a home ground.
    ///
    /// Planet coordinates in, like every accessor here; the distance is
    /// measured in the world's own, because the spawn search looks round
    /// the world's origin and a zone cut from the tropics has its origin a
    /// long way from the planet's.
    fn away_from_home(&self, gx: i32, gz: i32, clear: f64, ramp: f64) -> f64 {
        if !self.scale.landformed() {
            return 1.0;
        }
        let (wx, wz) = self.off_planet(gx, gz);
        let away = (wx as f64).hypot(wz as f64);
        smoothstep(clear, clear + ramp, away)
    }

    /// What ore, if any, is in the rock at this cell.
    ///
    /// ## What the player is deciding
    ///
    /// This used to be four weights on one roll, and the consequence was
    /// that every piece of rock in the world held the same thing. Copper
    /// under the meadow, copper under the mountain, tin in both, iron
    /// under all of it: measured, one block in sixty of all the stone in
    /// the world was ore. "Where do I mine?" answered *here*, wherever
    /// here was, and the whole metal chain flattened into a number going
    /// up. A mechanic with one correct answer is not a mechanic yet.
    ///
    /// The fix is not dividing all four by ten. That makes the same
    /// non-decision take longer, which is the definition of a chore.
    /// Rarity is only worth anything if the ore is *somewhere* rather
    /// than thinly everywhere -- so each of the four now answers a
    /// different question, and each question is a different journey:
    ///
    /// * **Coal is everywhere**, at every depth, and it is the only one
    ///   that is. It is what the other three are melted with, and a
    ///   world whose bottleneck is its fuel reads as a bug rather than
    ///   as a challenge. Finding coal is never the question; how much of
    ///   it you can carry home in one trip is.
    /// * **Copper is in the hills** -- see `copper_country`. Measured,
    ///   the shallow rock under high ground holds about three cells of
    ///   copper per thousand and the rock under low country holds none
    ///   at all. This is the first
    ///   journey the game asks for and the only one you can *plan*
    ///   before setting out, because a hill is a thing you can see from
    ///   where you are standing.
    /// * **Iron is deep, and deeper is more of it.** None above `DEEP`
    ///   at all, and the share of a body that is iron rather than coal
    ///   climbs the whole way to the bedrock. The decision is how far
    ///   down to sink the shaft before driving a level: eight more
    ///   blocks of stair is eight more blocks of hauling for perhaps
    ///   twice the iron.
    /// * **Tin is a place you go looking for** -- see `tin_country`.
    ///   Not a depth, not a landform, nothing you can infer from the
    ///   surface: districts, and outside them none. Finding tin is
    ///   prospecting, which is what finding tin has always been and the
    ///   reason bronze was worth trading for. It is also why the two
    ///   halves of bronze are two separate expeditions rather than two
    ///   lines of one shopping list.
    ///
    /// The failure all of that is guarding against is the one the player
    /// actually reported: ore so common that the mine came to *them*,
    /// and with it the loss of every reason the metal chain has to make
    /// anybody leave home.
    ///
    /// ## Three fields, two of them nearly free
    ///
    /// A field per mineral would be four Perlin samples in the stone of
    /// every column -- eight thousand cells a chunk, most of them stone,
    /// and a chunk already spends most of its time in noise. That
    /// argument has not changed. What has changed is why it does not
    /// bind: only the *first* question is asked of every cell, and the
    /// rest are asked only where it said yes, which is now about one
    /// cell of rock in two hundred. So the first has to be one sample
    /// and the others can be whatever they need to be.
    ///
    /// 1. **Is there a body here?** `vein_noise` over a high threshold.
    ///    A narrow band on a smooth 3D field is a shell, and a shell is
    ///    a connected blob -- which is what makes this a vein rather
    ///    than a scatter of isolated cubes. Same trick as `is_basalt`'s
    ///    sheets, and the same reason.
    /// 2. **What country is this?** `tin_country`, off a flat, very low
    ///    frequency field.
    /// 3. **What is in the body?** `mineral_noise`, at a scale a few
    ///    times a body's own, so neighbouring veins tend to agree and
    ///    an area comes out metal-bearing or barren as a whole.
    ///
    /// The hash that used to answer (3) is gone, and that is worth
    /// writing down: a hash is keyed to a *cube* of the world, so a body
    /// crossing the face of one changed mineral along a flat plane --
    /// and a flat plane through a vein is the one thing in a rock face
    /// that reads as a bug rather than as geology. A smooth field cuts
    /// the same body along a curved surface, and it cuts every body
    /// nearby the same way, which is what makes a district a district.
    /// It also took with it the `% 100` bias that cost this function its
    /// coal the first time round.
    fn ore_at(&self, gx: i32, y: i32, gz: i32, ground: i32) -> Option<BlockId> {
        /// Vein scale across. A third of the frequency the first version
        /// used, so a body is getting on for three times as wide -- and
        /// there are far fewer of them, because the threshold went up at
        /// the same time. Bigger and rarer is the whole change, and both
        /// halves are measured: along a straight tunnel a vein used to
        /// be two cells and is now five to eight, and the tunnel walks
        /// between four and six times as far to reach one. A find has to
        /// be worth the walk that reached it.
        const FREQ_XZ: f64 = 0.040;
        /// Vein scale up. Nearly double the horizontal one, which is the
        /// same trick `is_cave` uses and for the same reason: a body
        /// flatter than it is wide is a seam to follow sideways, and
        /// which way to drive the tunnel is a decision. A body as tall
        /// as it is wide is a pocket you empty without choosing
        /// anything.
        const FREQ_Y: f64 = 0.076;
        /// How far up the field a cell has to be to hold anything at
        /// all. Every two points of this is roughly a halving of how
        /// much ore the world has, so it is the one number to move when
        /// the answer is simply "less".
        ///
        /// **It is 0.78 now, and that is one halving.** Ore was rare
        /// enough to be worth walking to and not rare enough to be worth
        /// remembering where: a player who wanted copper sank a shaft
        /// anywhere and found some. Paired with the narrower caves
        /// (`is_cave`), the two together are the change: fewer holes to
        /// walk along and fewer bodies at the end of them, so a seam is
        /// a place you go back to rather than a thing you trip over.
        const BODY: f64 = 0.78;
        /// The scale the minerals themselves vary over: several times a
        /// body, so a body is nearly always one thing and a hillside
        /// tends to be rich or poor as a whole.
        const MINERAL_FREQ: f64 = 0.021;

        let v = self.noise3(&self.vein_noise, gx, y, gz, FREQ_XZ, FREQ_Y);
        if v <= BODY {
            return None;
        }

        // Everything from here down is paid for only in rock that
        // already holds something.
        let metal = self.noise3(&self.mineral_noise, gx, y, gz, MINERAL_FREQ, MINERAL_FREQ);

        if y <= Self::DEEP {
            // The gradient that makes depth a decision rather than a
            // wall. Measured: the roots of the world hold four cells of
            // iron per thousand of rock and the top of the deep band
            // holds half of one -- so a shaft driven eight blocks
            // further down is a different mine, not the same mine
            // lower.
            //
            // Coal has to stay the commoner of the two *taken over the
            // whole world*, and this is where that is nearly lost: an
            // ocean world is almost all deep rock, so a share that
            // favoured iron through the whole band would ship a world
            // with plenty of iron ore and nothing to smelt it with.
            let depth = smoothstep(Self::DEEP as f64, Self::ROOTS as f64, y as f64);
            return Some(if metal > 0.45 - depth * 0.62 {
                BLOCK_IRON_ORE
            } else {
                BLOCK_COAL_ORE
            });
        }

        // Tin before copper, and not because tin is worth more. A
        // district is small, and a district that shared its shallow rock
        // with copper would be a district where you find copper -- which
        // you already have, from the hills -- and conclude there is no
        // tin here.
        let tin = self.tin_country(gx, gz);
        // **0.50, and it was 0.55.** Tin lives in the shallow rock, the
        // band between `DEEP` and the soil, and lowering the land by seven
        // blocks on average (`unworn`) took seven layers of that band away
        // from every district: world 1 was left with no tin within six
        // hundred blocks of its spawn, and at 0.50 finds it at 590. The
        // districts themselves did not move -- this gives back the rock's
        // worth, not a wider map. 0.45 was tried as well and changed neither
        // failure: world 1 still at 590 (its nearest district is where it
        // is) and the flattest seed still at 0.017.
        if tin > 0.0 && metal > 0.50 - tin * 0.80 {
            return Some(BLOCK_TIN_ORE);
        }
        // The `> 0.0` is doing real work and is not a tidiness: without
        // it the flattest country in the world still gets the thin top
        // of the mineral field, which is a few cells of copper in a
        // meadow -- and a few cells is all it takes for a player to
        // conclude that copper is everywhere after all and never climb
        // anything. Either the rock under a plain has copper in it or it
        // does not, and it does not.
        // **And not on the hill a player wakes up on**, in a world with
        // landforms: see `COPPER_CLEAR`.
        let copper = Self::copper_country(ground) * self.away_from_home(gx, gz, COPPER_CLEAR, COPPER_RAMP);
        // **0.78, and it was 0.60 while the mountains were shorter.**
        // Copper is the metal of the *uplands* (`copper_country` reads
        // the ground height), so making the relief taller made copper
        // commoner everywhere without anybody asking for it: in a
        // mountainous world it overtook iron, and "iron is not rare, it
        // is deep and hard" -- the sentence the whole age ladder rests
        // on -- stopped being true of the numbers. The threshold moved
        // to keep the ordering the ladder needs; what a player sees is
        // that a hillside still carries copper and no longer carries it
        // in heaps.
        if copper > 0.0 && metal > 0.62 - copper * 0.95 {
            return Some(BLOCK_COPPER_ORE);
        }
        // No iron up here whatever the country. The player who has only
        // ever worked the top of the rock should have seen copper, tin
        // and coal and no iron whatsoever -- going *down* is what the
        // next age asks of them, and it asks it in a place where the
        // copper pick they need is already in their hand.
        Some(BLOCK_COAL_ORE)
    }

    /// A safe standing height for a spawn point at (gx, gz): one block
    /// above the surface, never below the waterline (so you don't spawn
    /// inside an ocean).
    pub fn spawn_y(&self, gx: i32, gz: i32) -> f32 {
        let (gx, gz) = self.on_planet(gx, gz);
        if self.preset == Preset::Test {
            return (crate::showcase::GROUND_Y + 1) as f32;
        }
        // The lake's surface where there is one: a spawn point on a
        // lake bed is a spawn point under water, which is the thing
        // this function exists to prevent for the sea.
        let surface = self.height_on_planet(gx, gz).max(self.water_level_at(gx, gz));
        (surface + 1) as f32
    }

    /// Somewhere to put a player down: dry, gently sloped land as near
    /// the origin as there is any.
    ///
    /// The origin itself is not a spawn point. It is one column out of a
    /// world that is mostly water, and with oceans that are now actually
    /// deep, "spawn at 0,0" means a fair share of seeds start the player
    /// treading water out of sight of land -- with nothing to break, and
    /// nothing to build on.
    ///
    /// Searched outwards in rings so the answer is the *nearest*
    /// suitable place: a world's landmarks should be near where it puts
    /// you, and hunting a thousand blocks out for the first tree is not
    /// a first five minutes anyone wants.
    ///
    /// **Nearest, and then flattest -- and for a long time it was only
    /// nearest.** The ring walk used to return the best column of the
    /// first ring that had one at all, and the first ring is the origin
    /// alone: one column, so "the best of them" was "it". Every seed whose
    /// origin was merely habitable -- dry, above the tide, not a cave roof,
    /// in the zone's own climate -- woke its player there whatever the
    /// ground did, and `spawn_quality`'s flatness, the number this whole
    /// function is written around, decided nothing.
    ///
    /// Which did not show until the landforms, because the old country was
    /// flat wherever it was not a hill. Measured over two hundred seeds a
    /// zone (`probe_spawn_surroundings`), on the landforms: in the tropics,
    /// the dry belt and the north five or six seeds in two hundred woke a
    /// player on ground steeper than a block a column. **In the temperate
    /// zone -- the default, and the one the report came from -- it was a
    /// hundred and two of two hundred**, with drops up to 13, which is
    /// three blocks of rise a column: a hillside you look into rather than
    /// across, with a wall of turf a step away uphill. The player's words
    /// for it were a narrow slit between blocks with nothing to see.
    ///
    /// And the ground it should have picked was *right there*: in eleven of
    /// twelve temperate seeds a column of drop 2 or less lay 8 to 24 blocks
    /// from the origin, inside the first three rings.
    ///
    /// So the walk does not stop at the first thing it can stand on. It
    /// keeps the best column it has seen across the rings and goes on until
    /// one of them is `GENTLE`, or until it has walked `PATIENCE` past the
    /// ring where the ground began. The two alternatives, both tried on
    /// paper:
    ///
    /// * **A floor on flatness -- refuse anything steeper.** It has no
    ///   answer in a world that is all hillside, and the answer it falls
    ///   back to is the origin, which is the column this exists to stop
    ///   using. A search that can fail is a search that fails into the bug.
    /// * **Walk the whole `LIMIT` and take the flattest.** The flattest
    ///   column within three kilometres is three kilometres away, which
    ///   throws away the one property the ring walk is for, and costs the
    ///   full search on every world instead of a few rings.
    ///
    /// Only a world of the landforms is walked that way. A spawn is worked
    /// out afresh on every server start rather than saved, so changing this
    /// rule moves the respawn of every world already drawn under the rule
    /// it changes -- and the landforms are the scale of every *new* world,
    /// which is the one the measurement is of. The two older scales keep
    /// the search they had, for the reason `spawn_quality` exempts a
    /// regional world from the marsh and climate rules.
    ///
    /// `PATIENCE` is 64 blocks: past every seed the measurement looked at
    /// -- the furthest gentle ground stood 56 rings past the first standable
    /// column, and most of them 8 to 24 -- and still a walk a player would
    /// not notice, because the spawn is promised to be *near* the origin
    /// and never to be it. It is also what the walk costs. The rings grow
    /// with their radius, so the columns judged between the first candidate
    /// and the settling ring go as its square: 64 is about three hundred
    /// columns and 128 about twelve hundred, for ground the measurement
    /// says is not there.
    ///
    /// **And that is why the spawn search is still near the origin**, at
    /// real scale, when the obvious way to start a player in the tropics is
    /// to walk them to the tropics: the tropics are four thousand
    /// kilometres out, where a crouching player does not move at all
    /// because a walking step is smaller than the gap between two `f32`s
    /// (`a_single_latitude_frame_would_put_a_walking_player_on_a_grid` has
    /// the measurement). The *world* is cut from that part of the planet
    /// instead, and the player still wakes up next to its origin
    /// (`WorldGen::on_planet`).
    ///
    /// **The origin used to be neutral, and now only the planet's own is.**
    /// Every slow field is Perlin noise read at a lattice point of its own,
    /// so all of them are zero at the planet's origin: the weather there is
    /// zero, which made the temperature the latitude and nothing else, and
    /// the continent field is zero, which put the origin on a coast with
    /// dry land a few dozen blocks off it. Measured over three hundred
    /// seeds of the old banded world, whose origin sat at the same point
    /// (`where_a_new_player_wakes_up`): every spawn within 56 blocks of the
    /// origin, at surface temperatures from 0.02 to 0.18 below the
    /// latitude's.
    ///
    /// A world cut from somewhere else on the globe gets neither for free,
    /// and two things were added to buy them back. `meridian_with_land`
    /// slides the world's origin along its parallel until the planet has
    /// dry land there, which is what the continent field used to give. And
    /// `spawn_quality` now asks for the zone's own climate band -- a test
    /// this function's notes used to record as *rejected*, on the grounds
    /// that the origin was neutral and a climate test would hide the day it
    /// stopped being. It stopped being on purpose; the argument was right,
    /// and its conclusion has flipped with the premise.
    pub fn spawn_column(&self) -> (i32, i32) {
        // **`PRIMITIVE_TEST_SPAWN=x,z` puts a new player there in any
        // world**, not only the test one. The spawn search below looks for
        // gentle land near the origin, and it never lands in some biomes at
        // all -- not one seed of the first three thousand starts in a
        // savanna -- so an in-game photograph of one needed a way to put
        // the camera there. A dev hook on `PRIMITIVE_AUTOSTART`'s terms: read
        // only when a player is first placed, and an ordinary world never
        // has it set.
        if let Some((x, z)) = std::env::var("PRIMITIVE_TEST_SPAWN").ok().and_then(|raw| {
            let (x, z) = raw.split_once(',')?;
            Some((x.trim().parse::<i32>().ok()?, z.trim().parse::<i32>().ok()?))
        }) {
            return (x, z);
        }
        // The test world has one place worth standing and it is drawn
        // on the map: the middle of the plaza. Searching for the
        // flattest column of a world that is flat everywhere would
        // answer "the origin", which is a corner of it.
        if self.preset == Preset::Test {
            return crate::showcase::spawn_column();
        }
        /// Sampling step. Fine enough that no island is missed, coarse
        /// enough that the whole search is a few thousand columns.
        const STEP: i32 = 8;
        /// How far out to look before giving up and taking the origin.
        const LIMIT: i32 = 3_000;
        /// Flat enough to wake up on. `spawn_quality` answers the total
        /// rise to the four neighbours two blocks out, so two is a ground
        /// that climbs a quarter of a block a column: a meadow with a
        /// shape to it, and somewhere a first hut stands on its own floor.
        const GENTLE: i32 = 2;
        /// How much further than the first column it could stand on the
        /// search will walk to find a gentle one. See below.
        const PATIENCE: i32 = 64;
        // **And no patience at all in a world drawn at either older
        // scale**, for the reason `spawn_quality` exempts a regional world
        // from the marsh rule and the climate rule: a spawn is where a
        // player without a bed comes back to, it is computed afresh every
        // time the server starts, and a world whose owner's respawn moved
        // under them is a worse thing than a world with a steep one. The
        // measurement above is of the landforms, which is the scale of
        // every new world, so this changes where a player wakes up without
        // changing where anybody wakes up *again*.
        let patience = if self.scale.landformed() { PATIENCE } else { 0 };

        // The best column found so far and how flat it is, kept *across*
        // the rings rather than within one -- which is the whole of the
        // change. See this function's note.
        let mut best: Option<((i32, i32), i32)> = None;
        // The radius this search settles at: set the first time any column
        // at all will do, so the patience is counted from where the ground
        // starts rather than from the origin. A world whose first dry land
        // is a kilometre out gets the same look around it as one whose
        // first dry land is the origin.
        let mut settle_at: Option<i32> = None;

        for ring in 0..=(LIMIT / STEP) {
            let r = ring * STEP;
            // The perimeter of the square at this radius. A square
            // rather than a circle because it is exact and cheap: what
            // matters is that nothing inside it is missed.
            let mut consider = |gx: i32, gz: i32| {
                // The rings are walked in the world's own coordinates --
                // what comes back is where a player is put down -- and the
                // judgement is asked of the planet. See `on_planet`.
                let (px, pz) = self.on_planet(gx, gz);
                if let Some(flatness) = self.spawn_quality(px, pz) {
                    // Strictly flatter, so a tie goes to the ring that was
                    // walked first -- which is the nearer one, and nearness
                    // is the whole reason this walks in rings at all.
                    if best.is_none_or(|(_, current)| flatness < current) {
                        best = Some(((gx, gz), flatness));
                    }
                }
            };
            if r == 0 {
                consider(0, 0);
            } else {
                let mut at = -r;
                while at <= r {
                    consider(at, -r);
                    consider(at, r);
                    consider(-r, at);
                    consider(r, at);
                    at += STEP;
                }
            }
            let Some((column, flatness)) = best else {
                continue;
            };
            let settle_by = *settle_at.get_or_insert(r + patience);
            if flatness <= GENTLE || r >= settle_by {
                return column;
            }
        }
        best.map_or((0, 0), |(column, _)| column)
    }

    /// How flat a column is, if it is fit to stand on at all.
    ///
    /// `None` for water, for a river bed and for the shore itself --
    /// spawning ankle-deep in the sea is not much better than spawning
    /// in it. Otherwise the total drop to the four neighbours, which is
    /// what picks a meadow over a cliff edge.
    fn spawn_quality(&self, gx: i32, gz: i32) -> Option<i32> {
        let height = self.height_on_planet(gx, gz);
        if height <= SEA_LEVEL + 2 {
            return None;
        }
        // Nor the bed of a lake, which is above the sea and under water
        // all the same -- and, being a bowl dug into flat country, is
        // exactly what a search for the flattest ground would pick.
        if height < self.water_level_at(gx, gz) {
            return None;
        }
        // Nor the ice cap, sheet or floe: a place to walk to, not to wake up
        // on (`planet::CAP_EDGE`). Nought off a planet and short of the
        // sixties, so no older world's spawn is asked anything new.
        if self.polar_cap(gx, gz) > 0.0 {
            return None;
        }
        // Nor an island in the ocean, which is a voyage and not a start: the
        // first day is a continent's, with its flint and its rivers behind
        // the beach. See `scale::ISLAND_DEEP`.
        if self.on_island(gx, gz) {
            return None;
        }
        // **And there has to be ground under it.**
        //
        // Height says where the surface would be; a cave that happens to
        // reach it says whether anything is actually there. The two
        // disagree over a small share of the world, and the search is
        // looking for the *flattest* column it can find -- which is
        // exactly the description of the roof of a cave that has broken
        // through. The player was then put down over a hole, with
        // nothing under their feet to break, dig or build on.
        //
        // Two cells, because the surface block and the one holding it up
        // are both worth having: standing on a one-block crust over a
        // chamber is a hole you fall into as soon as you touch it.
        if self.is_cave(gx, height, gz) || self.is_cave(gx, height - 1, gz) {
            return None;
        }
        let drop = [(1, 0), (-1, 0), (0, 1), (0, -1)]
            .into_iter()
            .map(|(dx, dz)| (self.height_on_planet(gx + dx * 2, gz + dz * 2) - height).abs())
            .sum();
        // **Nor a marsh or a bog, at the Earth's scale.** The search wants the
        // flattest dry ground near the sea, and a coastal flat is exactly
        // where the ground's own wetness puts a marsh: the first measurement
        // woke every northern player of six seeds in a bog, ankle-deep in
        // the pools the shore rule above refuses for the sea. Asked last and
        // only of ground that passed everything else, because a biome is the
        // climate fields again. Not asked of a regional world, whose spawn a
        // player without a bed respawns at and which may not move.
        if self.scale.earthly() && matches!(self.biome_from(gx, gz, height), Biome::Swamp | Biome::Bog) {
            return None;
        }
        // **And it has to be the country the form promised.**
        //
        // This test was written down as *rejected* when the zones were
        // added, and the reason given was exactly right at the time: the
        // origin was neutral, so the temperature there was the zone's
        // latitude and nothing else, the search found the promised climate
        // without asking for it, and a climate test would have hidden the
        // day the origin stopped being neutral by quietly walking spawns
        // further out.
        //
        // That day is here and it was walked into on purpose: a world is a
        // patch of a real globe now (`on_planet`), and the weather at its
        // origin is whatever the planet has there. A third of the
        // temperature is weather, which at sixty degrees is enough to put a
        // mild maritime pocket where the form said taiga -- measured, and
        // not rare. So the promise is kept by asking for it.
        //
        // The band and not the biome: "cold" is what the north sells, and
        // refusing a tundra for not being a taiga would be the search
        // hunting a picture rather than a climate. `Scale::Regional` is
        // exempt for the marsh rule's reason -- an old world's spawn is
        // where a player without a bed comes back to, and it may not move.
        //
        // **Not for a world landed from orbit** (`landed_at`): the player
        // chose the place having been shown its climate, and a search that
        // walked a desert landing out to the nearest temperate country would
        // be the game overruling the one choice it asked them to make.
        if self.scale.earthly() && self.landed.is_none() && self.band_at(gx, gz, height) != self.zone_band() {
            return None;
        }
        Some(drop)
    }

    /// Which of the three bands `land_biome` splits the world into a column
    /// is in: below `FREEZING`, above `HOT`, or the temperate country
    /// between them. `-1`, `1` and `0`.
    fn band_at(&self, gx: i32, gz: i32, height: i32) -> i32 {
        let temperature = self.surface_temperature(gx, gz, height);
        if temperature < FREEZING {
            -1
        } else if temperature > HOT {
            1
        } else {
            0
        }
    }

    /// ...and which band this world's latitude alone puts it in, which is
    /// what its zone promised. The latitude term carries `LATITUDE_WEIGHT`
    /// of the temperature, so this is the same arithmetic as `band_at` with
    /// the weather and the altitude left out.
    fn zone_band(&self) -> i32 {
        let latitude = LATITUDE_WEIGHT * along_latitude(&WARMTH_BY_LATITUDE, f64::from(self.origin_degrees));
        if latitude < FREEZING {
            -1
        } else if latitude > HOT {
            1
        } else {
            0
        }
    }

    pub fn generate_chunk(&self, pos: ChunkPos) -> Chunk {
        // The one branch the test world costs the ordinary one: a
        // predictable compare per chunk, against half a dozen fractal
        // noise fields per column.
        if self.preset == Preset::Test {
            let mut chunk = crate::showcase::generate_chunk(pos);
            self.grow_meadow(&mut chunk, (pos.x * CHUNK_SIZE_X as i32, pos.z * CHUNK_SIZE_Z as i32));
            return chunk;
        }
        // The crowns an older scale drew, for as long as this chunk takes:
        // see `branches::TORN_CROWNS`.
        let _crowns = branches::OldCrowns::when(!self.scale.landformed(), self.edition >= Edition::Globe);
        // **The whole of what makes a seed one planet**, and it is a
        // relabelling rather than a generation: the chunk is cut from the
        // patch of the globe this world was laid on, and then told which
        // chunk of *this world* it is. Everything under here works in
        // planet coordinates (`on_planet`) and never learns that the world
        // has an origin of its own -- which is why the offset is a whole
        // number of chunks (`planet_origin_z`): a chunk boundary on the
        // planet has to be a chunk boundary in the world, or every column
        // of the world would straddle two of the planet's.
        let mut on_planet = ChunkPos::new(
            pos.x + self.planet_origin.0.div_euclid(CHUNK_SIZE_X as i32),
            pos.z + self.planet_origin.1.div_euclid(CHUNK_SIZE_Z as i32),
        );
        // **On a planet, the chunk the lap makes it**: a chunk a lap east of
        // here is this chunk, and it is drawn from the planet's own x
        // between nought and the circumference. Every field is periodic
        // anyway (`planet`), so this is not what closes the world; it is
        // what makes two copies of one chunk the same bytes rather than the
        // same ground to within the last bit of a float.
        //
        // **On a globe, the copy that begins at the cut** (`seam`): its
        // rings are not the lap its local fields close round, so the two
        // copies of a column are two grounds, and the chunk is drawn from
        // the one read round the ring from the cut, which holds home. The
        // cut is on a chunk edge, so a chunk is never split by it.
        if let Some(lap) = self.lap {
            on_planet.x = if self.globe() {
                let size = CHUNK_SIZE_X as i32;
                self.round_from_cut(on_planet.x * size, on_planet.z * CHUNK_SIZE_Z as i32).div_euclid(size)
            } else {
                on_planet.x.rem_euclid(lap.circumference() / CHUNK_SIZE_X as i32)
            };
        }
        let mut chunk = self.generate_on_planet(on_planet);
        // On the planet's own columns, so the two copies of a chunk a lap
        // apart grow the same grass.
        self.grow_meadow(&mut chunk, (on_planet.x * CHUNK_SIZE_X as i32, on_planet.z * CHUNK_SIZE_Z as i32));
        chunk.pos = pos;
        chunk
    }

    /// The same generator, growing its grass as thick as `density` says.
    pub fn with_meadow(mut self, density: crate::meadow::Density) -> Self {
        self.set_meadow(density);
        self
    }

    /// `with_meadow`, in place: for a server that has its generator already.
    pub fn set_meadow(&mut self, density: crate::meadow::Density) {
        self.meadow = density;
    }

    /// How thick this generator grows its grass.
    pub fn meadow(&self) -> crate::meadow::Density {
        self.meadow
    }

    /// **The world's grass, as thick as the world was made with**
    /// (`meadow::Density`): the tufts and the grasses of open country thinned
    /// out of a sparse world and gone from one with none, and a lush one given
    /// a tuft more on open turf.
    ///
    /// "густота травы убирает траву из рендера но не из мира". The density was
    /// only ever the client's: how many blades the mesher laid between the
    /// tufts. The tufts are blocks -- a player pulls them for fibre, an animal
    /// grazes them, a ray stops on them -- and a world made with no grass had
    /// every one of them, standing in a lawn with the blades taken off it. Two
    /// ways to make the step say one thing:
    ///
    /// * **Purely a picture**, and everything the eye no longer sees made
    ///   unfelt -- which is nothing, since the blades never were felt; the
    ///   tufts would have to be hidden too and left clickable, rustling and
    ///   holding a body back while drawn as bare turf. Rejected: a world that
    ///   is not what it looks like is the one bug a picture setting must
    ///   never make, and it is a *world's* setting -- chosen once, sent to
    ///   every guest in `Welcome` -- not a frame-rate dial; that dial is the
    ///   reach (`engine::meadow::Reach`).
    /// * **The world grows what the step says (chosen).** A chunk is
    ///   generated, and then its grass columns are kept or cleared by a roll
    ///   of their own -- after the generator, so every other roll the column
    ///   made is the one it always made and `Thick`, the default, is byte for
    ///   byte the world it was.
    ///
    /// What that costs is fibre: a world with no grass has its fibre in the
    /// sedge, the hop and the nettle, which is a decision the form now makes
    /// and says so (`GrassDensityHelp`).
    fn grow_meadow(&self, chunk: &mut Chunk, origin: (i32, i32)) {
        use crate::meadow::Density;
        // Of a hundred grass columns, how many keep their grass; and of a
        // hundred columns of open turf, how many a lush world gives one more.
        let (keep, extra) = match self.meadow {
            Density::Thick => return,
            Density::Off => (0, 0),
            Density::Sparse => (45, 0),
            Density::Lush => (100, 22),
        };
        for z in 0..CHUNK_SIZE_Z {
            for x in 0..CHUNK_SIZE_X {
                let (gx, gz) = (origin.0 + x as i32, origin.1 + z as i32);
                // Its own salt, so the roll is no other rule's roll.
                let roll = hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0x6EAD_0115)) % 100;
                if roll >= keep {
                    // Both cells of a two-cell grass go together: the roll is
                    // the column's.
                    for y in 0..CHUNK_SIZE_Y {
                        let index = Chunk::index(x, y, z);
                        if is_meadow_grass(chunk.blocks[index]) {
                            chunk.blocks[index] = BLOCK_AIR;
                        }
                    }
                }
                if roll < extra {
                    // On the top of the column, and only where the top is
                    // turf with nothing over it: open sky, which is where the
                    // generator's own tufts grow (never under a crown).
                    let Some(top) = (0..CHUNK_SIZE_Y).rev().find(|&y| chunk.blocks[Chunk::index(x, y, z)] != BLOCK_AIR) else {
                        continue;
                    };
                    if top + 1 < CHUNK_SIZE_Y && crate::types::can_grow_on(BLOCK_TALL_GRASS, chunk.blocks[Chunk::index(x, top, z)]) {
                        chunk.blocks[Chunk::index(x, top + 1, z)] = BLOCK_TALL_GRASS;
                    }
                }
            }
        }
    }

    fn generate_on_planet(&self, pos: ChunkPos) -> Chunk {
        let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
        let origin_x = pos.x * CHUNK_SIZE_X as i32;
        let origin_z = pos.z * CHUNK_SIZE_Z as i32;

        // Every column the chunk needs, including the ring of them
        // outside it that trees are rooted in, worked out once.
        //
        // Height and biome were previously computed twice for the
        // chunk's own columns -- once to fill them and once to decide
        // whether a tree stands there -- and a column is the expensive
        // part of generation: half a dozen fractal noise fields, plus
        // five samples of the river field on top. Two passes over the
        // same 484 columns was a third of the time to make a chunk.
        let columns = ColumnCache::build(self, origin_x, origin_z);

        for lz in 0..CHUNK_SIZE_Z as i32 {
            for lx in 0..CHUNK_SIZE_X as i32 {
                let gx = origin_x + lx;
                let gz = origin_z + lz;
                let column = columns.at(lx, lz);
                self.fill_column(&mut blocks, lx, lz, gx, gz, column);
            }
        }

        self.place_trees(&mut blocks, origin_x, origin_z, &columns);
        // Palms, on warm coasts: after the trees, so a palm on the edge of a
        // wood grows round the wood rather than through it. See `place_palms`.
        self.place_palms(&mut blocks, origin_x, origin_z, &columns);
        // A swamp's drowned snags and hanging moss: after every crown the moss
        // could hang from, and before the nests, which want the crowns' tops
        // and not their undersides. See `place_swamp_growth`.
        self.place_swamp_growth(&mut blocks, origin_x, origin_z, &columns);
        // Saplings, in a world of branching trees: after every grown
        // tree, because a sapling gives way to one, and before the nests
        // and the undergrowth, which would take the ground it stands on.
        // See `branches`.
        if self.preset.grows_branches() {
            self.place_small_trees(&mut blocks, origin_x, origin_z, &columns);
        }
        // Prickly pear trees on the sand, after the trees they stand beside
        // and before the shrubs, which keep clear of them. See `opuntias`.
        self.place_opuntias(&mut blocks, origin_x, origin_z, &columns);
        // **After every tree, and that is the whole reason it is its
        // own pass.** A nest has to have sky over it, and whether a
        // cell has sky over it is not known until the last canopy in
        // the chunk has been written -- the first attempt put nests in
        // while the trees were going up and the next tree along dropped
        // leaves on top of some of them.
        self.place_nests(&mut blocks, origin_x, origin_z, &columns);
        // After the trees and before everything else that stands on the
        // ground: a bush under a canopy is undergrowth, and a bush
        // *through* a trunk is a mistake.
        self.place_bushes(&mut blocks, origin_x, origin_z, &columns);
        self.place_deadfall(&mut blocks, origin_x, origin_z, &columns);
        // Wild hives, on the trunks: after the undergrowth and the deadfall,
        // so the cell beside a trunk that a hive hangs in is known to be air
        // that nothing else is about to fill. See `place_hives`.
        self.place_hives(&mut blocks, origin_x, origin_z, &columns);
        // **After the trees and the undergrowth, and before the ground
        // cover.** A ruin clears the room inside its walls, so anything
        // planted before it is swept out of the way rather than left
        // growing through the floor; anything planted after it is
        // stopped by the paving, which is what puts grass up to the
        // walls and none inside them.
        self.place_ruin(&mut blocks, origin_x, origin_z, &columns);
        // After the trees, so a boulder never lands in a trunk; before
        // the ground cover, so nothing grows on top of one.
        self.place_boulders(&mut blocks, origin_x, origin_z, &columns);
        // The sea floor's own growth and stones. Anywhere after the fill:
        // nothing else in this list writes under the sea, and the sea floor
        // writes nowhere else.
        self.place_seabed(&mut blocks, origin_x, origin_z, &columns);
        // After the boulders and before the ground cover, for the
        // boulder's reasons: a mound never lands in a trunk or a stone,
        // and nothing grows out of the top of one.
        self.place_termite_mounds(&mut blocks, origin_x, origin_z, &columns);
        // The finds -- shelters, fallen giants, thickets, knapping floors,
        // rings -- after everything they may stand beside and before the
        // ruins, which keep clear of them, and the ground cover, which
        // leaves the cells they took. See `features`.
        self.place_features(&mut blocks, origin_x, origin_z);
        // After the boulders and the mounds, which it sweeps out of its
        // rooms, and before the ground cover, which grows up to its
        // walls. See `ruins`.
        self.place_ruins(&mut blocks, origin_x, origin_z, &columns);
        // Last, so a tuft never lands where a trunk is about to.
        self.place_ground_cover(&mut blocks, origin_x, origin_z, &columns);
        // **The two tells that beat the turf** (`landforms`): the talus
        // round a cave mouth and a lens of copper in a steep face. After
        // the ground cover rather than before it, because both of them are
        // ground the turf has *gone* from -- run first, the cover would
        // grow back over them and the mouth would be a black rectangle in
        // a lawn again. Landforms only; both return at once elsewhere.
        self.place_cave_mouths(&mut blocks, origin_x, origin_z, &columns);
        self.place_outcrops(&mut blocks, origin_x, origin_z, &columns);
        // **The lips on the slopes** (`lips`): after everything that stands
        // or lies on the ground, which keeps the whole block it was put on.
        self.lay_lips(&mut blocks, &columns, origin_x, origin_z);
        // The water standing in caves: after every pass that writes near the
        // surface, so a cell it fills is one nothing else wanted, and before
        // the scatter and the dripstone, which then find water where a floor
        // was and leave it alone -- no flint under a lake, no stalagmite in
        // one. See `cave_water`.
        self.flood_caves(&mut blocks, origin_x, origin_z);
        self.scatter_in_caves(&mut blocks, origin_x, origin_z);
        // After the scatter, into the cells it left: a flint on a cave floor
        // stays where it lay, and a stalagmite goes up beside it. See
        // `grow_dripstone`.
        self.grow_dripstone(&mut blocks, origin_x, origin_z, &columns);
        // **The forms past the spikes**, into the air the spikes left, and
        // the bare karst's pinnacles: a planet's alone, and after every
        // other pass so the ones before it are what they were. See
        // `cave_forms`.
        self.grow_cave_forms(&mut blocks, origin_x, origin_z, &columns);
        self.raise_karst(&mut blocks, origin_x, origin_z, &columns);

        Chunk { pos, blocks }
    }

    fn fill_column(
        &self,
        blocks: &mut [crate::types::BlockId],
        lx: i32,
        lz: i32,
        gx: i32,
        gz: i32,
        column: Column,
    ) {
        let height = column.height;
        let surface = column.surface;
        // The sea, or the lake this column is under. See `Column::water`.
        let water = column.water;
        // The band the cave carver may not touch -- the crust under
        // water and the walls beside it. See `Column::seal`.
        let (seal_floor, seal_roof) = column.seal;
        // The first rock cell, counting down. Everything from here to
        // the bedrock is rock of one kind or another, and which kind
        // depends on how far below this line the cell is.
        let rock_top = height - surface.soil;
        // ...and the floor of the clay bed under the soil, if the column has
        // one. Worked out here rather than in the loop so the cell test is a
        // comparison against a number already in a register, like every other
        // line in this loop: `clay_floor == rock_top` in all but a few
        // hundredths of the world's columns, and then the branch is one
        // compare that is immediately false. See `clay_bed`.
        let clay_floor = rock_top - column.clay_bed;
        // ...and the line under which it is all basalt. Wobbled by the
        // column's own granite line so the floor of the world is a
        // contour rather than a sheet, and by the same field, so a
        // player who has learned that the granite comes lower here has
        // learned that the basalt does too.


        // Everything above the ground *and* above the waterline is air,
        // and the array arrives full of air. Stopping there rather than
        // walking to the roof of the world skips half the cells in an
        // ordinary column and every cell in an ocean one, and writes
        // exactly the same chunk: the loop below has no branch that puts
        // anything but `BLOCK_AIR` above that line.
        let filled_to = height.max(water).min(self.top() - 1);

        // Walking the index rather than recomputing it. The vertical
        // stride is a constant, so a column is a stride walk and the two
        // multiplies `Chunk::index` does are paid once.
        let stride = CHUNK_SIZE_Z * CHUNK_SIZE_X;
        let mut index = Chunk::index(lx as usize, 0, lz as usize);

        for y in 0..=filled_to {
            let mut id = if y > height {
                if y == water && self.freezes(gx, gz) {
                    // **The lid on a cold lake.** Only the surface cell,
                    // and only where it is cold enough that the snow
                    // beside it lies as well -- ice under the water
                    // would be a mineral in the sea floor, and ice that
                    // formed at a temperature the shore does not freeze
                    // at would be a white sheet in a green valley.
                    //
                    // What it is *for* is that the coldest country in
                    // the world is the emptiest, and this gives it the
                    // one surface in the game with no grip on it: a
                    // frozen bay is a thing to cross rather than swim,
                    // and crossing it is a decision. See `BLOCK_ICE`.
                    BLOCK_ICE
                } else if y <= water {
                    BLOCK_WATER
                } else {
                    BLOCK_AIR
                }
            } else if y == height {
                surface.top
            } else if y > rock_top {
                surface.filler
            } else if y > clay_floor {
                // The alluvial clay, between the soil and the rock. It takes
                // the top cells of the upper rock rather than pushing them
                // down: the mud was laid *on* this rock, and a bed that
                // pushed would raise the floodplain over its own river. See
                // `clay_bed`.
                //
                // **On a planet a stack of beds** with partings between them
                // (`alluvium_at`). The cell under this one is already
                // written -- the loop climbs -- which is what lets a sand
                // parting refuse to stand over a cave.
                if self.scale == Scale::Planet && alluvium_on() {
                    let below = if y > 0 { blocks[index - stride] } else { BLOCK_STONE };
                    self.alluvium_at(gx, y, gz, below)
                } else {
                    BLOCK_CLAY
                }
            } else if y >= column.granite_from || rock_top - y < column.rock_depth {
                // The upper rock, and the granite line over everything.
                // See `stratum`. The granite test first, because it is
                // the one that wins: a mountain biome's own upper rock
                // is granite anyway, and a high column of any other
                // biome is granite above the line whatever its stratum
                // says.
                if y >= column.granite_from {
                    BLOCK_GRANITE
                } else {
                    column.rock
                }
            } else if self.is_basalt(gx, y, gz) {
                // A dyke of basalt standing in the deep stone. See
                // `is_basalt` for the shape and `types::BLOCK_BASALT`
                // for what meeting one costs.
                // **Gabbro at the root of a dyke**: the same melt, cooled
                // slowly enough deep down to grow coarse. A line in depth
                // rather than a field, so it costs the loop nothing.
                if y < Self::GABBRO_BELOW {
                    crate::types::BLOCK_GABBRO
                } else {
                    BLOCK_BASALT
                }
            } else if self.scale.landformed() {
                // The beds of the basement, each at its own depth. See
                // `bedded_rock` -- and `Scale` for why an older world's new
                // chunks are still the grey stone they always were.
                Self::bedded_rock(y, column.beds)
            } else {
                BLOCK_STONE
            };

            if id != BLOCK_AIR && id != BLOCK_WATER && y > BEDROCK_TOP {
                let sealed = y >= seal_floor && y <= seal_roof;
                if !sealed && self.is_cave(gx, y, gz) {
                    id = BLOCK_AIR;
                } else if is_rock(id) {
                    // **No glowstone before the ore any more.** Veins of it
                    // were cut here, in the deep rock, and lit every cave a
                    // player walked into: the dark underground was a thing
                    // the world solved for them, and the torch was a tool
                    // nobody needed below the surface. What lights a cave
                    // now is what the player carries into it. The block
                    // stays in the game and in the test world's lamps
                    // (`showcase`); it is no longer found.
                    // Ore replaces rock and only rock, and only after
                    // the caves have been cut. Both halves matter: an ore
                    // written before the cave pass would be carved back
                    // out again (a vein that mostly opens into a chamber
                    // is a vein you can never find in the rock), and one
                    // that ignored what it was replacing would put copper
                    // in the soil and in the sea floor.
                    //
                    // *Rock*, not stone: the upper rock is limestone or
                    // sandstone or granite now, and copper lives in the
                    // top of the rock (see `copper_country`). Ore that
                    // replaced stone alone would leave the first metal
                    // in the game under a dozen layers it could not be
                    // in.
                    if let Some(ore) = self.ore_at(gx, y, gz, height) {
                        // **On a planet, a lode is in its rock or nowhere**
                        // (`lode::fits`), and drawn in it: tin in granite,
                        // coal in the sediments, copper where the hot rock
                        // was. Where the rock will not hold the ore the body
                        // is barren there and the rock stays rock. Every
                        // older scale writes the ore as it always did; its
                        // ground is held to fingerprints.
                        if self.scale == Scale::Planet {
                            if let Some(lode) = crate::lode::lode_in(ore, id) {
                                id = lode;
                            }
                        } else {
                            id = ore;
                        }
                    }
                }
            }

            blocks[index] = id;
            index += stride;
        }

        // The rusty cap over a metal lode near the top of the rock. See
        // `cap_lode`.
        if self.scale == Scale::Planet {
            Self::cap_lode(blocks, lx, lz, rock_top, height);
        }

        // Bedrock floor: guarantees no cave ever opens into the void.
        let mut index = Chunk::index(lx as usize, 0, lz as usize);
        for _ in 0..=BEDROCK_TOP {
            blocks[index] = BLOCK_STONE;
            index += stride;
        }
    }

    /// **The gossan over a lode** (`types::BLOCK_GOSSAN`): the top two cells
    /// of the rock, and the bare ground over them where it is rock or its
    /// rubble, turned to the rotten rusty crust a lode leaves when it comes
    /// within `lode::SIGN_REACH` of the top of the rock.
    ///
    /// Read off the column just written rather than asked of the ore field,
    /// so a cap is never over a lode the host rule (`lode::fits`) or a cave
    /// took away: the sign and the thing it is a sign of are one fact. The
    /// search starts *under* the cap, so a lode whose only cell was the top
    /// of the rock is not eaten by its own sign.
    ///
    /// Where soil covers the cap it is only found by digging -- and that is
    /// the float's job (`place_ground_cover`): the gossan shows on a bare
    /// slope, the float on a grassed one, and a hill that has neither has no
    /// lode a short dig down.
    fn cap_lode(blocks: &mut [BlockId], lx: i32, lz: i32, rock_top: i32, height: i32) {
        let Some(ore) = Self::lode_under(blocks, lx, lz, rock_top - 2) else {
            return;
        };
        let gossan = crate::lode::gossan_over(ore);
        for y in (rock_top - 1).max(1)..=height {
            let index = Chunk::index(lx as usize, y as usize, lz as usize);
            let here = blocks[index];
            // Rock below the soil; at the surface, rock or what it breaks
            // into (a bare scree is the cap weathered loose). Never the soil
            // itself, which is not a rock that could rot.
            let rocky = if y <= rock_top { is_rock(here) } else { false };
            let bare = y == height && crate::ground::rock_of(block_kind(here)).is_some();
            if rocky || bare {
                blocks[index] = gossan;
            }
        }
    }

    /// The first metal lode -- copper, tin or iron -- in this column at or
    /// under `from`, within `lode::SIGN_REACH`, as the ore's kind.
    fn lode_under(blocks: &[BlockId], lx: i32, lz: i32, from: i32) -> Option<BlockId> {
        (0..crate::lode::SIGN_REACH)
            .map(|down| from - down)
            .take_while(|&y| y > BEDROCK_TOP)
            .map(|y| block_kind(blocks[Chunk::index(lx as usize, y as usize, lz as usize)]))
            .find(|&kind| crate::lode::shows_at_surface(kind))
    }

    /// Does this column have open water against one of its four sides?
    ///
    /// What "the waterline" means, and the only question reeds ask that
    /// grass does not. Read off the cached column heights rather than
    /// off the block array, because the block array is only filled in
    /// for *this* chunk and a bank at the chunk edge would otherwise
    /// have water on one side of the seam and not on the other -- the
    /// cache reaches a feature margin past the border precisely so that
    /// questions like this get the same answer from either side.
    ///
    /// Four neighbours rather than eight: a stand of reeds diagonally
    /// across a corner from a pond is standing in a field.
    ///
    /// Answers with the *level* of that water rather than yes or no,
    /// because there are two kinds now: the sea at `SEA_LEVEL`, and a
    /// lake at whatever its rim set. Reeds stand at the waterline of
    /// the water they are beside, and a rule that only knew the sea's
    /// line would put them one block under a pond or three up its bank.
    fn beside_water(&self, columns: &ColumnCache, lx: i32, lz: i32) -> Option<i32> {
        [(-1, 0), (1, 0), (0, -1), (0, 1)]
            .iter()
            .map(|&(dx, dz)| columns.at(lx + dx, lz + dz))
            .find(|column| column.height < column.water)
            .map(|column| column.water)
    }

    /// Is this column within `BANK_WIDTH` of running water?
    ///
    /// River water specifically -- a flooded `Biome::River` column --
    /// and not the sea or a lake, because bog iron is what a river
    /// carries down and drops where it slows; a beach has none. Asked of
    /// the column cache, which reaches `FEATURE_MARGIN` past the chunk,
    /// so a bank whose river is in the next chunk over is still a bank.
    /// The caller has already established that this column itself is
    /// dry.
    fn on_a_riverbank(&self, columns: &ColumnCache, lx: i32, lz: i32) -> bool {
        (-BANK_WIDTH..=BANK_WIDTH).any(|dz| {
            (-BANK_WIDTH..=BANK_WIDTH).any(|dx| {
                let column = columns.at(lx + dx, lz + dz);
                column.biome == Biome::River && column.height < column.water
            })
        })
    }

    /// Grass and cacti: one column each, so no margin is needed.
    ///
    /// Written after the trees rather than before, and only into air
    /// sitting on the right ground -- a tuft inside a trunk, on a cave
    /// roof or under water is the sort of detail that gets noticed
    /// precisely because it is wrong.
    fn place_ground_cover(
        &self,
        blocks: &mut [crate::types::BlockId],
        origin_x: i32,
        origin_z: i32,
        columns: &ColumnCache,
    ) {
        // **Where the paths to the water are**, worked out once for the
        // chunk: see `landforms::Watering`. Empty in every world but a
        // landformed one, and empty in most chunks of those.
        let waterings = self.waterings_near(origin_x, origin_z);
        for lz in 0..CHUNK_SIZE_Z as i32 {
            for lx in 0..CHUNK_SIZE_X as i32 {
                let (gx, gz) = (origin_x + lx, origin_z + lz);
                let Column {
                    height,
                    biome,
                    water,
                    rock,
                    ..
                } = columns.at(lx, lz);
                let above = height + 1;
                // **Lily pads, on a swamp's still water.** Before the rule
                // that skips every flooded column, because a pool is exactly
                // where a pad lies: on the top cell of the water, in the air
                // over it. Shallow water only -- a pool, the flooded edge of a
                // swamp -- and never on ice or over a snag.
                if biome == Biome::Swamp
                    && height < water
                    && water - height <= 2
                    && water + 1 < self.top()
                    && hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0x1111)).is_multiple_of(LILY_SPACING)
                {
                    let on = Chunk::index(lx as usize, water as usize, lz as usize);
                    let over = Chunk::index(lx as usize, (water + 1) as usize, lz as usize);
                    if blocks[on] == BLOCK_WATER && blocks[over] == BLOCK_AIR {
                        blocks[over] = crate::types::BLOCK_LILY_PAD;
                    }
                    continue;
                }
                if height < water || above + 3 >= self.top() {
                    continue;
                }
                let ground_index = Chunk::index(lx as usize, height as usize, lz as usize);
                let air_index = Chunk::index(lx as usize, above as usize, lz as usize);
                // The cave carver runs before this, so the "surface"
                // may be a hole in the ground by now.
                if blocks[air_index] != BLOCK_AIR {
                    continue;
                }
                let ground = blocks[ground_index];

                // **The shingle at the water's edge**, before every plant
                // and before the ordinary stones: a bank of gravel and
                // flint is what a shore *is*, and a tuft of grass standing
                // in it would be the one cell that says the bank is a
                // meadow. See `landforms::shingle_at`, which rolls its own
                // die first and costs an ordinary column one hash.
                if crate::types::can_grow_on(BLOCK_PEBBLE, ground) {
                    if let Some(stone) = self.shingle_at(columns, (lx, lz), (gx, gz), height, rock) {
                        blocks[air_index] = stone;
                        continue;
                    }
                }

                // **The paths worn to the water.** A trail is a *gap* -- no
                // grass, no fern, no flower, no berry -- and not a block
                // laid down to mean "path": a line of trodden ground reads
                // as a line of trodden ground from a hill, and a line of
                // some special block reads as somebody's road. So the whole
                // of a trail is this `continue`: the column takes the
                // stones every column takes and none of the plants.
                //
                // Here, above every plant, rather than as a condition on
                // each of them -- there are fourteen of those and a
                // fifteenth would be written next month without this line
                // in front of it, and then the path would have gorse in it.
                //
                // **Not under a closed canopy.** A trail is a wearing-away,
                // and a wood's floor is already worn: what lies on it is
                // fallen leaves, which a path does not sweep up. Run under
                // the crowns as well, this took the litter with it -- the
                // floor of an oak wood measurably stopped being brown
                // (`an_oak_wood_floor_is_brown_with_fallen_leaves...`) --
                // and gained nothing a player could see, because bare
                // ground under a canopy looks like the ground under a
                // canopy. A trail that comes out of a wood into the open
                // and is visible from there is also what a trail does.
                if waterings.iter().any(|w| w.on_a_trail(gx, gz))
                    && !(biome.has_forest_floor() && under_canopy(blocks, lx, height, lz))
                {
                    if crate::types::can_grow_on(BLOCK_PEBBLE, ground)
                        && hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0x570E)).is_multiple_of(PEBBLE_SPACING)
                    {
                        blocks[air_index] = crate::ground::rubble_of(rock, crate::ground::Form::Pebble);
                    }
                    continue;
                }

                if let Some(spacing) = biome.cactus_spacing() {
                    if crate::types::can_grow_on(BLOCK_CACTUS, ground)
                        && hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0xCAC7)).is_multiple_of(spacing.max(4))
                        && !(biome == Biome::Desert && self.sand_sea(gx, gz) > planet::SAND_BARE)
                    {
                        // **A stand of grown clumps, one to three cells**, each
                        // on the crown of the one under it -- the column's
                        // heights, so a world generated before the opuntia and
                        // one after stand the same number of cells. Half are
                        // one clump; the top of a taller stand is a pad or two
                        // still growing, the way a stand adds to itself
                        // (`opuntia`). Never in flower or fruit: that is the
                        // season's to give, and a world generated in winter
                        // with fruit on it would be a summer nobody had.
                        let roll = hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0xC0C0));
                        let tall = match roll % 6 {
                            0..=2 => 1,
                            3 | 4 => 2,
                            _ => 3,
                        };
                        for step in 0..tall {
                            let y = above + step;
                            let index = Chunk::index(lx as usize, y as usize, lz as usize);
                            if blocks[index] != BLOCK_AIR {
                                break;
                            }
                            let growing = step == tall - 1 && tall > 1 && (roll / 6).is_multiple_of(2);
                            blocks[index] = if growing {
                                crate::opuntia::at_stage(if (roll / 12).is_multiple_of(2) {
                                    crate::opuntia::Stage::Pair
                                } else {
                                    crate::opuntia::Stage::Young
                                })
                            } else {
                                BLOCK_CACTUS
                            };
                        }
                        continue;
                    }
                }

                // Two cells of a tall plant, if the cell over the first is
                // free: the lower half and its top (`types::PLANT_TOP`). What
                // stands over the ground here is air (checked above), and the
                // `above + 3` bound keeps the second cell in the world.
                let up_index = Chunk::index(lx as usize, (above + 1) as usize, lz as usize);
                let tall = |blocks: &mut [BlockId], kind: BlockId| -> bool {
                    if blocks[up_index] != BLOCK_AIR || !crate::types::can_grow_on(kind, ground) {
                        return false;
                    }
                    blocks[air_index] = kind;
                    blocks[up_index] = kind | crate::types::PLANT_TOP;
                    true
                };
                let rolled = |salt: u32, spacing: Option<u32>| {
                    spacing.is_some_and(|spacing| hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(salt)).is_multiple_of(spacing.max(2)))
                };

                // **Cattails, at the waterline and before the reeds**: where
                // the two want one cell the rarer plant wins it, the wild
                // wheat's rule.
                //
                // **In beds, with open bank between.** The waterline is asked
                // once here rather than once a plant, and the bed's field only
                // where there is a waterline: a thick bed divides every
                // waterline plant's spacing, an open reach grows none of them.
                // See `banks::waterline_stand`.
                let waterline = self.beside_water(columns, lx, lz) == Some(height);
                let stand = if waterline { self.waterline_stand(gx, gz) } else { None };
                let thick = |spacing: Option<u32>| spacing.map(|spacing| (spacing / stand.unwrap_or(1)).max(2));
                if stand.is_some()
                    && rolled(0xCA77, thick(biome.cattail_spacing()))
                    && tall(blocks, crate::types::BLOCK_CATTAIL)
                {
                    continue;
                }
                // ...and giant reed where the cattail does not grow.
                //
                // **Thickened in a bed and not thinned out of an open reach**,
                // unlike the rest: hot country has so little waterline that a
                // third of it bare was a savanna and a desert with no giant
                // reed in sixty-four chunks of each
                // (`giant_reed_grows_where_the_cattail_stops_and_never_beside_it`).
                // See `Biome::arundo_spacing`.
                if waterline
                    && rolled(0xA2D0, thick(biome.arundo_spacing()))
                    && tall(blocks, crate::types::BLOCK_ARUNDO)
                {
                    continue;
                }

                // Reeds, and only at the waterline.
                //
                // Before everything else because the condition is the
                // narrowest in the file: the column has to stand exactly
                // at sea level *and* have water against it. A stand of
                // reeds two blocks up a bank is the same mistake as a
                // tuft of grass on a cave roof, and it is more visible,
                // because reeds are what tells you at a glance that the
                // water over there is fresh.
                if let Some(spacing) = thick(biome.reed_spacing()) {
                    if stand.is_some()
                        && crate::types::can_grow_on(BLOCK_REEDS, ground)
                        && hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0x5EED))
                            .is_multiple_of(spacing.max(2))
                    {
                        blocks[air_index] = BLOCK_REEDS;
                        continue;
                    }
                }

                // **Wild wheat, before everything else that grows
                // here.** Where two plants want one cell the rarer wins,
                // and this is the rarest thing in a meadow -- a stand
                // lost to a tuft of grass would be a field a player
                // never got to plant. See `Biome::wild_wheat_spacing`.
                if let Some(spacing) = biome.wild_wheat_spacing() {
                    if crate::types::can_grow_on(crate::types::BLOCK_WILD_WHEAT, ground)
                        && hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0x3EED))
                            .is_multiple_of(spacing.max(2))
                    {
                        blocks[air_index] = crate::types::BLOCK_WILD_WHEAT;
                        continue;
                    }
                }

                // ---- savanna ----
                //
                // Wild cotton, right behind the wheat and for the wheat's
                // reason: where it competes with grass or a flower the
                // rarer plant wins the cell, and a stand lost to a tuft
                // is a crop a player never got to find. Behind the wheat
                // rather than before it, because the two are about as
                // rare as each other and a cell that rolls both keeps the
                // seed the rest of the world also grows. See
                // `Biome::wild_cotton_spacing`.
                if let Some(spacing) = biome.wild_cotton_spacing() {
                    if crate::types::can_grow_on(crate::types::BLOCK_WILD_COTTON, ground)
                        && hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0xC077))
                            .is_multiple_of(spacing.max(2))
                    {
                        blocks[air_index] = crate::types::BLOCK_WILD_COTTON;
                        continue;
                    }
                }
                // ...and wild millet behind the cotton, for the same reason.
                // See `Biome::wild_millet_spacing`.
                if let Some(spacing) = biome.wild_millet_spacing() {
                    if crate::types::can_grow_on(crate::types::BLOCK_WILD_MILLET, ground)
                        && hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0x3111E7))
                            .is_multiple_of(spacing.max(2))
                    {
                        blocks[air_index] = crate::types::BLOCK_WILD_MILLET;
                        continue;
                    }
                }

                // ---- the forest floor, and the open ground's own plants ----
                //
                // **"предлагаю убрать траву везде в лесах это не
                // реалистично"**: a wood's floor was the meadow's grass one
                // tuft in seven, crowns or no crowns, and a closed oak wood
                // was a lawn with a roof on. Under a crown now the floor is
                // the forest's -- ferns, bilberry, bracken -- and the grass,
                // the flowers and the sun-side plants are rolled only where
                // the sky reaches: the clearings and the edges.
                //
                // "Under a crown" is read off the block array, which already
                // holds every tree that reaches this column, the neighbours'
                // included, so both sides of a seam agree (`under_canopy`).
                // Asked only in the four woods, and only once per column.
                let shaded = biome.has_forest_floor() && under_canopy(blocks, lx, height, lz);
                // **Hop on the trunks at a wood's edge**, before anything on
                // the ground: it hangs from the crown and takes no cell a
                // ground plant wants (`flora::hang_hop`).
                self.hang_hop(blocks, (lx, height, lz), (gx, gz), biome);
                // Bracken grows in the light wood and its clearing alike.
                if rolled(0xB7AC, biome.bracken_spacing()) && tall(blocks, crate::types::BLOCK_BRACKEN) {
                    continue;
                }
                if shaded {
                    if rolled(0xB11B, biome.bilberry_spacing())
                        && crate::types::can_grow_on(crate::types::BLOCK_BILBERRY, ground)
                    {
                        blocks[air_index] = crate::types::BLOCK_BILBERRY;
                        continue;
                    }
                    if rolled(0xFE24, biome.fern_spacing()) && crate::types::can_grow_on(crate::types::BLOCK_FERN, ground) {
                        blocks[air_index] = crate::types::BLOCK_FERN;
                        continue;
                    }
                } else {
                    if rolled(0x5DE1, biome.sundew_spacing()) && crate::types::can_grow_on(crate::types::BLOCK_SUNDEW, ground) {
                        blocks[air_index] = crate::types::BLOCK_SUNDEW;
                        continue;
                    }
                    // The bank's roll first and the bank asked only when it
                    // comes up: `on_a_riverbank` reads a square of columns.
                    let nettle = rolled(0x4E77, biome.nettle_spacing())
                        || (rolled(0x4E78, biome.nettle_bank_spacing()) && self.on_a_riverbank(columns, lx, lz));
                    if nettle && tall(blocks, crate::types::BLOCK_NETTLE) {
                        continue;
                    }
                    if rolled(0xF12E, biome.fireweed_spacing()) && tall(blocks, crate::types::BLOCK_FIREWEED) {
                        continue;
                    }
                    if rolled(0x57AB, biome.strawberry_spacing())
                        && crate::types::can_grow_on(crate::types::BLOCK_STRAWBERRY, ground)
                    {
                        blocks[air_index] = crate::types::BLOCK_STRAWBERRY;
                        continue;
                    }
                    if rolled(0x914A, biome.plantain_spacing())
                        && crate::types::can_grow_on(crate::types::BLOCK_PLANTAIN, ground)
                    {
                        blocks[air_index] = crate::types::BLOCK_PLANTAIN;
                        continue;
                    }
                }

                // **The second round of wild plants** -- lichen, heather,
                // the dog rose, the herbs and the four flowers -- asked once,
                // in one line, before the berry bush: rarer than the bush
                // everywhere they meet it, and the rarer wins a cell. See
                // `features::wild_plant`.
                if let Some(plant) = self.wild_plant(biome, ground, (gx, gz), shaded, waterline) {
                    blocks[air_index] = plant;
                    continue;
                }
                // ...and **the third round** -- wormwood, camelthorn,
                // horsetail, cloudberry, and the forest's moss -- on the
                // second's terms and right behind it (`flora::third_plant`).
                if let Some(plant) = self.third_plant(biome, ground, (gx, gz), shaded, waterline) {
                    blocks[air_index] = plant;
                    continue;
                }

                // Berry bushes: the first food in the world.
                //
                // Before the grass, because where the two compete the
                // bush is the one worth keeping -- a cell holds one
                // thing, and a player who walks past a meadow needs to
                // be able to find something in it. Placed with berries
                // on rather than bare, because a world that generated
                // its bushes already picked would be a world whose first
                // evening depends on waiting for them.
                if let Some(spacing) = biome.berry_spacing() {
                    if crate::types::can_grow_on(BLOCK_BERRY_BUSH, ground)
                        && hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0xBE44))
                            .is_multiple_of(spacing.max(2))
                    {
                        blocks[air_index] = BLOCK_BERRY_BUSH;
                        continue;
                    }
                }

                // **The country's own grass** (`ground::GRASSES`), before the
                // common tuft: one roll a column on its own salt, one of two
                // grasses by a bit of the same hash, and the ground's rule
                // (`ground::grows_on`) says whether it takes. A meadow is
                // still mostly the tuft; what these add is which meadow.
                {
                    use crate::types::{
                        BLOCK_BLUEGRASS, BLOCK_COTTON_GRASS, BLOCK_ELEPHANT_GRASS, BLOCK_FEATHER_GRASS, BLOCK_FESCUE,
                        BLOCK_MARRAM, BLOCK_SEDGE, BLOCK_SPINIFEX, BLOCK_TIMOTHY, BLOCK_TUSSOCK_GRASS,
                    };
                    let pair = match biome {
                        Biome::Plains => Some((BLOCK_TIMOTHY, BLOCK_FEATHER_GRASS)),
                        // The steppe's own pair: feather grass and fescue,
                        // with no hay grass among them.
                        Biome::Steppe => Some((BLOCK_FEATHER_GRASS, BLOCK_FESCUE)),
                        Biome::Hills => Some((BLOCK_TIMOTHY, BLOCK_BLUEGRASS)),
                        Biome::Forest | Biome::BirchForest => Some((BLOCK_BLUEGRASS, BLOCK_TIMOTHY)),
                        Biome::Swamp | Biome::River => Some((BLOCK_SEDGE, BLOCK_SEDGE)),
                        Biome::Bog => Some((BLOCK_COTTON_GRASS, BLOCK_SEDGE)),
                        Biome::Tundra => Some((BLOCK_COTTON_GRASS, BLOCK_TUSSOCK_GRASS)),
                        Biome::Taiga => Some((BLOCK_TUSSOCK_GRASS, BLOCK_TUSSOCK_GRASS)),
                        Biome::Mountains | Biome::SnowyPeaks => Some((BLOCK_FESCUE, BLOCK_FESCUE)),
                        Biome::Beach => Some((BLOCK_MARRAM, BLOCK_MARRAM)),
                        Biome::Savanna => Some((BLOCK_ELEPHANT_GRASS, BLOCK_ELEPHANT_GRASS)),
                        Biome::Desert => Some((BLOCK_SPINIFEX, BLOCK_SPINIFEX)),
                        _ => None,
                    };
                    if let Some((first, second)) = pair.filter(|_| ground_on()) {
                        let roll = hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0x6A55E5));
                        let grass = if roll & (1 << 20) == 0 { first } else { second };
                        if roll.is_multiple_of(COUNTRY_GRASS_SPACING) && crate::types::can_grow_on(grass, ground) {
                            blocks[air_index] = grass;
                            continue;
                        }
                    }
                }

                // **Dry grass on the savanna's dry ground**, before the
                // green grass -- which cannot stand on sandy soil anyway
                // (`can_grow_on`), so the two never contend for a cell; it
                // is first only so the rule for bare ground reads beside
                // the rule for turf. Its own salt. See
                // `types::BLOCK_DRY_GRASS`.
                if biome == Biome::Savanna
                    && crate::types::can_grow_on(crate::types::BLOCK_DRY_GRASS, ground)
                    && hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0xD7A55)).is_multiple_of(DRY_GRASS_SPACING)
                {
                    blocks[air_index] = crate::types::BLOCK_DRY_GRASS;
                    continue;
                }

                // **High grass, before the tuft**: two cells of it where the
                // meadow was never grazed (`flora::grows_high_grass`).
                if self.grows_high_grass(biome, (gx, gz), shaded) && tall(blocks, crate::types::BLOCK_HIGH_GRASS) {
                    continue;
                }

                // Not under a crown: see the forest floor above.
                // ...and **a second roll** in the green open country, so the
                // ground under a meadow is hidden (`flora::grows_second_tuft`).
                if let Some(spacing) = biome.grass_spacing().filter(|_| !shaded) {
                    if crate::types::can_grow_on(BLOCK_TALL_GRASS, ground)
                        && (hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0x9A55)).is_multiple_of(spacing.max(2))
                            || self.grows_second_tuft(biome, (gx, gz), shaded))
                    {
                        blocks[air_index] = BLOCK_TALL_GRASS;
                        continue;
                    }
                }

                // Flowers, after the grass and for the opposite reason:
                // where they compete, the grass is what a meadow is made
                // of and the flower is what is scattered through it.
                // ...nor the meadow's flowers.
                if let Some(spacing) = biome.flower_spacing().filter(|_| !shaded) {
                    if crate::types::can_grow_on(BLOCK_FLOWER, ground)
                        && hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0xF10E))
                            .is_multiple_of(spacing.max(2))
                    {
                        blocks[air_index] = BLOCK_FLOWER;
                        continue;
                    }
                }

                // Roots, last of the ground cover and rarest.
                //
                // After the flower rather than before it for the same
                // reason the flower comes after the grass: where the two
                // compete, the one that makes the meadow read as a
                // meadow wins the cell. What this is here for is the
                // player who has learnt to look -- and the leaves are
                // drawn low and pale enough that finding one is
                // *noticing* rather than being told.
                if let Some(spacing) = biome.root_spacing() {
                    if crate::types::can_grow_on(BLOCK_ROOTS, ground)
                        && hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0x2007))
                            .is_multiple_of(spacing.max(2))
                    {
                        blocks[air_index] = BLOCK_ROOTS;
                        continue;
                    }
                }

                // Small wild vegetable patches. The patch chooses the
                // species; individual cells leave gaps between rosettes.
                if self.edition >= Edition::Globe
                    && matches!(biome, Biome::Plains | Biome::Hills | Biome::Forest | Biome::BirchForest | Biome::Steppe)
                    && crate::types::can_grow_on(BLOCK_ROOTS, ground)
                {
                    let x = self.wrap_x(gx);
                    let patch = hash2(x.div_euclid(6), gz.div_euclid(6), self.seed.wrapping_add(0xC417));
                    if patch.is_multiple_of(19) && hash2(x, gz, self.seed.wrapping_add(0xA713)).is_multiple_of(5) {
                        blocks[air_index] = match patch % 3 {
                            0 => crate::types::BLOCK_WILD_CARROT,
                            1 => crate::types::BLOCK_WILD_TURNIP,
                            _ => crate::types::BLOCK_WILD_ONION,
                        };
                        continue;
                    }
                }

                // Fallen sticks, under anything with branches.
                //
                // The first five minutes of the game: walking a
                // forest floor and picking up the sticks and stones
                // lying on it. That is what a person would actually do,
                // and it is a far better opening than hitting a tree
                // with your hands until it turns into planks. Only
                // where trees stand or stood -- a twig in the middle of
                // a meadow is a puzzle rather than a detail.
                //
                // **Thicker under a crown than in the gap beside it**,
                // which is the one fact a single number per biome could
                // not say -- see `Biome::stick_spacing`. `shaded` is the
                // same answer the forest floor above was rolled from, so
                // a column is asked about its canopy once.
                if let Some(spacing) = biome.stick_spacing(shaded) {
                    if crate::types::can_grow_on(BLOCK_STICK, ground)
                        && hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0x571C))
                            .is_multiple_of(spacing.max(2))
                    {
                        blocks[air_index] = BLOCK_STICK;
                        continue;
                    }
                }

                // Flint, before the ordinary stones and rarer than them.
                //
                // Where it lies is the whole of what makes it flint
                // rather than a second pebble: nodules weather *out* of
                // rock, so they collect on bare stone and in the scree
                // under a cliff, turn up washed onto sand, and are
                // scarce anywhere with enough soil to bury them. The
                // other place is underground -- see `scatter_in_caves`.
                //
                // The column's upper rock goes in with the ground,
                // because the ground on a bared slope is cobble whatever
                // lies under it, and what lies under it is the thing
                // that decides how much flint there is -- see
                // `flint_spacing`.
                if crate::types::can_grow_on(BLOCK_FLINT, ground)
                    && hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0xF117))
                        .is_multiple_of(flint_spacing(ground, rock))
                {
                    blocks[air_index] = BLOCK_FLINT;
                    continue;
                }

                // Native copper, in the same places as flint and far
                // rarer.
                //
                // **The first metal a player ever sees, and it is lying
                // on the ground.** Copper is the one metal that occurs
                // already metallic, which is exactly why it was the
                // first anybody worked -- so it is not behind a pick, a
                // mine or an ore vein. It weathers out of rock like a
                // flint nodule and collects where flint collects, one
                // nugget to about nine of them.
                //
                // ...but not the limestone bonus: copper is not a thing
                // limestone makes, so it is rolled against the plain
                // rock's spacing whatever the column's stratum is.
                //
                // **Only in copper country, and it was everywhere flint
                // was.** Native copper is the top of a copper deposit gone
                // green and then back to metal in the weather: it is found
                // over the lodes, in the hills, and nowhere else. Scattered
                // over every beach and meadow it made the first metal a
                // matter of luck on the walk home and the hills a place
                // nobody needed to go before the pick. Now the first nugget
                // is a reason to climb -- and where the hills do carry it,
                // it lies more than twice as thick as it used to (one to
                // four flints rather than one to nine), so the climb is
                // rewarded rather than merely required. The ramp is the
                // veins' own (`copper_country`), so the nuggets and the
                // lodes under them agree about where copper is.
                if crate::types::can_grow_on(BLOCK_NATIVE_COPPER, ground)
                    && hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0xC0FF))
                        .is_multiple_of(flint_spacing(ground, BLOCK_STONE).saturating_mul(4).max(1))
                    && Self::copper_country(height) > 0.0
                    && self.away_from_home(gx, gz, COPPER_CLEAR, COPPER_RAMP) > 0.0
                {
                    blocks[air_index] = BLOCK_NATIVE_COPPER;
                    continue;
                }

                // Ash, over the bare earth of a wood that burned.
                //
                // **Lying on the ground rather than being it.** It used
                // to replace the surface block, which made a burnt wood
                // a floor of ash you could dig a hole in -- a metre
                // deep of the stuff, where what fell was a coating. Now
                // it is a flat thing in the cell above, like a stone or
                // a stick, except that it covers its cell edge to edge
                // (see `types::flat_inset`): you walk through it, you
                // see the earth it settled on at every hole in it, and
                // taking it up leaves the ground where it was.
                //
                // Before the stones, because a wood that burned is
                // covered in ash and the stones in it are under that.
                if biome == Biome::DeadForest
                    && crate::types::can_grow_on(BLOCK_ASH, ground)
                    && self.ashy(gx, gz)
                {
                    blocks[air_index] = BLOCK_ASH;
                    continue;
                }

                // Fallen leaves, under a broadleaf crown and nowhere else.
                // After the ferns, the berries and the sticks, which stand
                // *in* the litter, and before the stones -- which lie on top
                // of it, and are rarer. See `types::BLOCK_LEAF_LITTER` and
                // `Biome::leaf_litter_spacing`.
                // **The litter of the wood overhead** in a landformed world:
                // needles under a fir or a pine, birch leaves under a birch
                // (`flora::litter_under`). Asked of the crown only here, and
                // only under one.
                if shaded {
                    if let Some(litter) = flora::canopy_over(blocks, lx, height, lz)
                        .and_then(|crown| self.litter_under(biome, crown, ground, (gx, gz)))
                    {
                        blocks[air_index] = litter;
                        continue;
                    }
                }
                if shaded && !self.grows_third_round() {
                    if let Some(spacing) = biome.leaf_litter_spacing() {
                        if crate::types::can_grow_on(crate::types::BLOCK_LEAF_LITTER, ground)
                            && hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0x001E_AF11)).is_multiple_of(spacing.max(2))
                        {
                            blocks[air_index] = crate::types::BLOCK_LEAF_LITTER;
                            continue;
                        }
                    }
                }

                // Rusty stones, on the banks of rivers and in the bogs
                // and nowhere else. See `RUSTY_STONE_SPACING_ON_A_BANK`.
                //
                // Before the ordinary stones and on the pebble's own
                // floor rule: a rusty stone is a pebble with a stain on
                // it and lies exactly where a pebble lies, so it is
                // asked about as one rather than given a rule of its
                // own that could drift -- and asked before the pebble so
                // that where the two hashes both fire the cell holds the
                // one worth walking to.
                //
                // **The river biome is the channel, not the bank.** Every
                // column the generator calls `Biome::River` is under
                // water -- the bed and the flooded margin -- so "river
                // and dry" is an empty set, and the first draft of this,
                // which said exactly that, put no stone on any bank of
                // any river. A bank is a dry column of whatever country
                // the river runs through with river water within
                // `BANK_WIDTH` of it (`on_a_riverbank`). The bog wins
                // where the two meet: wetter ground, richer.
                //
                // The die is rolled before the bank is looked for,
                // because the bank test is twenty-five cache reads and
                // the die is one hash: asked the other way round, every
                // dry column in the world pays for the banks.
                if crate::types::can_grow_on(BLOCK_PEBBLE, ground) {
                    let roll = hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0x2057));
                    let rusty = if biome == Biome::Bog {
                        roll.is_multiple_of(RUSTY_STONE_SPACING_IN_A_BOG)
                    } else {
                        roll.is_multiple_of(RUSTY_STONE_SPACING_ON_A_BANK)
                            && self.on_a_riverbank(columns, lx, lz)
                    };
                    if rusty {
                        blocks[air_index] = BLOCK_RUSTY_STONE;
                        continue;
                    }
                }

                // **Stream tin, on the banks of rivers in tin country.**
                // Cassiterite is nearly twice as heavy as the rock it
                // weathers out of, so a river carrying the grit of a tin
                // district drops it first, on its banks and bars -- which
                // is where tin was got for two thousand years before anybody
                // sank a shaft for it. A player who has found a district
                // can pan its rivers with no pick at all; a player who has
                // not found one has no bronze, which is the district's
                // whole point (`tin_country`).
                //
                // After the rusty stone, so a bank cell both dice pick stays
                // bog iron and the iron's count does not change under it;
                // on the pebble's floor rule for the pebble's reason. The
                // die first, the district's noise second and the bank's
                // twenty-five reads last, so an ordinary column pays one
                // hash for it.
                if crate::types::can_grow_on(BLOCK_PEBBLE, ground)
                    && hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0x5717)).is_multiple_of(STREAM_TIN_SPACING)
                    && self.tin_country(gx, gz) > 0.0
                    && self.on_a_riverbank(columns, lx, lz)
                {
                    blocks[air_index] = crate::types::BLOCK_STREAM_TIN;
                    continue;
                }

                // **Float: the piece of a lode lying on the ground over it**
                // (`lode::float_of`). On a planet, over a copper, tin or iron
                // lode within `lode::SIGN_REACH` of the top of the rock --
                // read off the column as written, so a float never lies over
                // a lode the host rule took away. The gossan is the sign on a
                // bare slope; this is the sign on a grassed one, and the two
                // together are what "prospecting" means here: a lump of green
                // in the turf, and a pick under it.
                //
                // The die first, at the stream tin's spacing, so a field of
                // float is a scatter to follow uphill rather than a carpet.
                if self.scale == Scale::Planet
                    && crate::types::can_grow_on(BLOCK_PEBBLE, ground)
                    && hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0xF10A7)).is_multiple_of(FLOAT_SPACING)
                {
                    let rock_top = height - columns.at(lx, lz).surface.soil;
                    if let Some(float) = Self::lode_under(blocks, lx, lz, rock_top).and_then(crate::lode::float_of) {
                        blocks[air_index] = float;
                        continue;
                    }
                }

                // **Malachite on the banks below copper hills**: the river
                // placer copper leaves, as stream tin is tin's. A bank counts
                // when copper country starts within `FLOAT_DOWNSTREAM` blocks
                // above it -- the valley floor a hill of copper drains into,
                // which is as far as a green pebble rolls before it is sand.
                if self.scale == Scale::Planet
                    && crate::types::can_grow_on(BLOCK_PEBBLE, ground)
                    && hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0x3A1A)).is_multiple_of(STREAM_TIN_SPACING)
                    && Self::copper_country(height + FLOAT_DOWNSTREAM) > 0.0
                    && self.away_from_home(gx, gz, COPPER_CLEAR, COPPER_RAMP) > 0.0
                    && self.on_a_riverbank(columns, lx, lz)
                {
                    blocks[air_index] = crate::types::BLOCK_MALACHITE;
                    continue;
                }

                // Loose stones, in every biome there is.
                //
                // The one piece of ground cover with no climate to it:
                // a beach, a peak and a swamp all have stones lying
                // about, and a world where the ground is bare until you
                // dig into it reads as unfinished. Last, so a stone
                // never lands where a tuft already is -- the cell holds
                // one thing, and grass is the one worth keeping.
                if crate::types::can_grow_on(BLOCK_PEBBLE, ground)
                    && hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0x570E))
                        .is_multiple_of(PEBBLE_SPACING)
                {
                    // A pebble of the rock under it (`ground::rubble_of`):
                    // granite pebbles in the hills, chalk on the downs.
                    blocks[air_index] = crate::ground::rubble_of(rock, crate::ground::Form::Pebble);
                }
            }
        }
    }

    /// What is lying about on the floor of a cave.
    ///
    /// The other half of where flint comes from, and the half that
    /// matters: nodules sit in the rock, and a cave is a cut through it,
    /// so the floor of one is where they have been falling out for as
    /// long as the cave has existed. It is also the only reason to walk
    /// a tunnel rather than dig a staircase -- there is something down
    /// there to find, and finding it is picking it up rather than mining
    /// anything.
    ///
    /// Purely local: every cell is decided by its own column and what is
    /// directly above and below it, so no chunk needs to know anything
    /// about its neighbours. Run after the column is filled, because
    /// what it looks for -- air with rock under it -- is what the cave
    /// carver leaves behind.
    fn scatter_in_caves(&self, blocks: &mut [crate::types::BlockId], origin_x: i32, origin_z: i32) {
        /// One nodule per this many cave-floor cells.
        const FLINT_SPACING: u32 = 11;
        /// ...and per this many where the floor is limestone.
        const FLINT_SPACING_IN_LIMESTONE: u32 = 4;
        /// ...and one loose stone, which is commoner: a cave floor is
        /// mostly rubble off the roof.
        const RUBBLE_SPACING: u32 = 7;
        /// One mushroom per this many, which is rarer than either.
        ///
        /// What grows underground, and the only food a player finds
        /// without going back up. It is a *mouthful* rather than a meal
        /// (see `food::nutrition`), which is the right size for
        /// something you stumble on: enough to keep digging, not enough
        /// to make the surface optional.
        ///
        /// One cap in four is a toadstool rather than a mushroom -- same
        /// spacing, same ground, same depth, and not food at all. See
        /// where it is rolled below.
        ///
        /// Thinned with the surface forage in 1.5 (see
        /// `Biome::berry_spacing`), and less than the surface was: a
        /// cave is already a place you have to decide to go into, so
        /// what grows in one may stay worth the walk.
        const MUSHROOM_SPACING: u32 = 26;
        // Nothing is scattered above this: near the surface a "cave" is
        // as often a dip in a hillside, and stones appearing in one read
        // as litter rather than as a find.
        let ceiling = SEA_LEVEL - 4;

        for lz in 0..CHUNK_SIZE_Z as i32 {
            for lx in 0..CHUNK_SIZE_X as i32 {
                let (gx, gz) = (origin_x + lx, origin_z + lz);
                for y in (BEDROCK_TOP + 1)..=ceiling {
                    let index = Chunk::index(lx as usize, y as usize, lz as usize);
                    if blocks[index] != BLOCK_AIR {
                        continue;
                    }
                    let under = blocks[Chunk::index(lx as usize, (y - 1) as usize, lz as usize)];
                    // Any rock, not stone alone: the shallow caves of
                    // the lowlands run through limestone, and a floor
                    // that only counted as a floor when it was stone
                    // would empty every cave a new player can reach.
                    if !is_rock(crate::types::block_kind(under)) {
                        continue;
                    }
                    // Flint comes out of limestone, so a limestone floor
                    // has it nearly three times as thick on the ground.
                    // See `flint_spacing` for the surface half of this.
                    let flint_spacing = if crate::types::block_kind(under) == BLOCK_LIMESTONE {
                        FLINT_SPACING_IN_LIMESTONE
                    } else {
                        FLINT_SPACING
                    };
                    // Head room, so nothing is wedged into a crack too
                    // thin to have been walked into in the first place.
                    if blocks[Chunk::index(lx as usize, (y + 1) as usize, lz as usize)] != BLOCK_AIR
                    {
                        continue;
                    }
                    let roll = hash2(self.wrap_x(gx), gz.wrapping_mul(31).wrapping_add(y), self.seed ^ 0xCA5E);
                    if roll.is_multiple_of(MUSHROOM_SPACING)
                        && crate::types::can_grow_on(BLOCK_MUSHROOM, under)
                    {
                        // **One in four of them is the wrong one**, and
                        // it grows in the same places for the same
                        // reasons -- which is the entire mechanic. A
                        // toadstool in its own biome, or its own depth,
                        // or its own spacing, would be a hazard a player
                        // avoids by walking somewhere else instead of by
                        // looking at what they are picking up.
                        //
                        // A second roll rather than the same one: reusing
                        // it would tie which mushroom you found to the
                        // flint and the pebbles beside it, and the
                        // pattern would be learnable in the wrong way.
                        let bad = hash2(self.wrap_x(gx) ^ 0x51DE, gz.wrapping_mul(17).wrapping_add(y), self.seed ^ 0xBAD5);
                        blocks[index] = if bad.is_multiple_of(4) {
                            BLOCK_TOADSTOOL
                        } else {
                            BLOCK_MUSHROOM
                        };
                    } else if roll.is_multiple_of(flint_spacing) {
                        blocks[index] = BLOCK_FLINT;
                    } else if roll.is_multiple_of(RUBBLE_SPACING) {
                        blocks[index] = BLOCK_PEBBLE;
                    }
                }
            }
        }
    }

    /// Stalactites on cave roofs, and stalagmites on the floors under them.
    ///
    /// **Where water comes down through limestone.** Dripstone is limestone
    /// dissolved and laid down again, so a limestone roof carries four times
    /// what any other rock does, and a wet one twice what a dry one does --
    /// wet meaning water standing over the column (a sea, a lake, a river:
    /// the cave carver seals the rock under them, `Column::seal`, so the
    /// water is *over* the cave and never in it) or a rainy sky
    /// (`humidity`). What a player learns is the rule a caver knows: a
    /// chamber hung with spikes is limestone country under rain, and it is
    /// also a chamber whose floor is not safe to drop onto
    /// (`dripstone::SPIKE_FROM_BLOCKS`).
    ///
    /// **Most stalagmites stand under a stalactite**, because that is where
    /// the drip lands: a roll that hangs one looks straight down for the
    /// floor and, two times in three, grows the answering spike there. A
    /// much rarer roll puts one on a floor with no drip over it. The pair is
    /// what makes a cave read as dripstone rather than as spikes scattered
    /// at random, and it costs a walk down one column.
    ///
    /// Wet dripstone is also one size bigger, capped at the largest: more
    /// water is more rock laid down.
    ///
    /// **Three ways of deciding wetness were weighed.** The column's own
    /// water alone left every cave outside a lake's footprint bone dry, so
    /// the rainforest had no more dripstone than the desert. The humidity
    /// field alone is a noise and a pair of basin reads *per column* -- a
    /// cost this pass would pay under every chunk for a question only a hit
    /// needs answered. **Both, and the field only on a hit (chosen)**: the
    /// dry spacing is a multiple of the wet one, so a roll that misses the
    /// wet spacing misses both and nothing is asked; a roll that makes the
    /// dry spacing needs no answer either; only the rolls in between read
    /// the sky.
    ///
    /// Column by column and never across a chunk seam, so a chunk generates
    /// alone. Under `SEA_LEVEL - 4`, for the scatter's reason: near the
    /// surface a "cave" is as often a hollow in a hillside. A stalagmite
    /// needs a roof of rock over it within `ROOF_REACH` for the same
    /// reason -- a spike under the open sky is a spike on the surface.
    fn grow_dripstone(&self, blocks: &mut [crate::types::BlockId], origin_x: i32, origin_z: i32, columns: &ColumnCache) {
        use crate::dripstone::{forms_in, grows_from, sized, SHORTEST, SIZES, TALLEST};
        use crate::types::{block_kind, BLOCK_STALACTITE, BLOCK_STALAGMITE};
        /// One stalactite per this many roof cells of wet limestone...
        const WET_LIMESTONE: u32 = 5;
        /// ...of dry limestone, or wet other rock...
        const DRY_LIMESTONE: u32 = WET_LIMESTONE * 2;
        const WET_ROCK: u32 = WET_LIMESTONE * 4;
        /// ...and of dry other rock. A multiple of every spacing above it,
        /// which is what lets a miss skip the humidity read.
        const DRY_ROCK: u32 = WET_ROCK * 2;
        /// A stalagmite with no drip over it: this many times rarer than a
        /// stalactite on the same rock.
        const LONE_STALAGMITE: u32 = 3;
        /// How far down a drip is followed to the floor, and how far up a
        /// lone stalagmite looks for its roof.
        const ROOF_REACH: i32 = 16;
        /// A sky this rainy makes a cave wet. The field runs -1..1 and its
        /// zero is about the coast, so this is the wetter half of the land.
        const WET_SKY: f64 = 0.15;
        let ceiling = SEA_LEVEL - 4;
        // Columns of two to four cells, and only in the carbonates, are
        // the new world's dripstone. An older world's new chunks have to
        // come out of the generator that world was made with, or the cave
        // a player walked yesterday grows spikes overnight -- see `Scale`.
        let tall = self.scale.landformed();
        // **The rock a spike grows out of**: the carbonates in a new world
        // (`dripstone::forms_in`), and in an older one the wider list its
        // own generator grew by. Widening `grows_from` itself would have
        // been the tidy change, and it hangs spikes off the chalk of every
        // chunk an old world has not reached yet -- see `Scale`.
        let holds = |rock: crate::types::BlockId| if tall { forms_in(rock) } else { grows_from(rock) };
        let at = |lx: i32, y: i32, lz: i32| Chunk::index(lx as usize, y as usize, lz as usize);

        for lz in 0..CHUNK_SIZE_Z as i32 {
            for lx in 0..CHUNK_SIZE_X as i32 {
                let (gx, gz) = (origin_x + lx, origin_z + lz);
                let column = columns.at(lx, lz);
                let under_water = column.water > column.height;
                // Asked once per column, and only when a roll needs it.
                let mut wet_sky: Option<bool> = None;
                let mut is_wet = |this: &Self| -> bool {
                    under_water || *wet_sky.get_or_insert_with(|| this.humidity(gx, gz) > WET_SKY)
                };
                for y in (BEDROCK_TOP + 1)..=ceiling {
                    if blocks[at(lx, y, lz)] != BLOCK_AIR {
                        continue;
                    }
                    let above = blocks[at(lx, y + 1, lz)];
                    let below = blocks[at(lx, y - 1, lz)];
                    let hanging = holds(above);
                    let standing = holds(below);
                    if !hanging && !standing {
                        continue;
                    }
                    let rock = if hanging { above } else { below };
                    let wet_spacing = if block_kind(rock) == BLOCK_LIMESTONE { WET_LIMESTONE } else { WET_ROCK };
                    let dry_spacing = if block_kind(rock) == BLOCK_LIMESTONE { DRY_LIMESTONE } else { DRY_ROCK };
                    let (wet_spacing, dry_spacing) = if hanging {
                        (wet_spacing, dry_spacing)
                    } else {
                        (wet_spacing * LONE_STALAGMITE, dry_spacing * LONE_STALAGMITE)
                    };
                    let roll = hash2(self.wrap_x(gx), gz.wrapping_mul(37).wrapping_add(y), self.seed ^ 0xD819_5703);
                    if !roll.is_multiple_of(wet_spacing) {
                        continue;
                    }
                    let wet = is_wet(self);
                    if !wet && !roll.is_multiple_of(dry_spacing) {
                        continue;
                    }
                    // Half small, a third middling, a sixth the largest --
                    // and a wet cave one size up from that.
                    let size = match (roll >> 12) % 6 {
                        0..=2 => 0,
                        3 | 4 => 1,
                        _ => 2,
                    } + u8::from(wet);
                    let size = size.min(SIZES - 2);
                    // **How many cells long**, which is the thing a player
                    // reads off a chamber: taller where the water came
                    // faster, and one cell longer in a wet cave -- which is
                    // what the wetness used to buy a size instead. A size a
                    // body away is not distinguishable; a spike as tall as
                    // a player is. One is what the older generators laid,
                    // and every world of theirs still gets it (`Scale`).
                    let want = if tall {
                        (SHORTEST + ((roll >> 16) % u32::from(TALLEST - SHORTEST + 1)) as u8 + u8::from(wet)).min(TALLEST)
                    } else {
                        1
                    };
                    if hanging {
                        // Follow the drip down to the floor it lands on,
                        // *before* the column is laid: how much air there
                        // is under this roof is what decides how long the
                        // spike may be. Grown first and measured after, a
                        // four-cell stalactite filled a chamber three high
                        // and there was nowhere left for the drip to land
                        // -- which showed up as a cave of spikes hanging
                        // over a bare floor.
                        let wants_pair = !(roll >> 20).is_multiple_of(3);
                        let mut floor = y - 1;
                        while floor > BEDROCK_TOP && y - floor <= ROOF_REACH && blocks[at(lx, floor, lz)] == BLOCK_AIR {
                            floor -= 1;
                        }
                        // `floor` is the first cell that is not air. The spike
                        // goes in the air over it, and not into the cell the
                        // stalactite itself is in.
                        let spike = floor + 1;
                        let room = (y - floor).clamp(1, i32::from(TALLEST) * 2) as u8;
                        let lands = wants_pair && floor > BEDROCK_TOP && holds(blocks[at(lx, floor, lz)]);
                        // **Half the chamber, rounded up, when a spike is
                        // to rise to meet it.** The two share the height, so
                        // a tall chamber gets a tall pair and a low one a
                        // short pair that may well touch. Rounded *down*
                        // first, and then a chamber three cells high -- the
                        // commonest there is -- had a one-cell spike over a
                        // one-cell spike with a gap between them, which is
                        // the scatter this was meant to replace.
                        let high = want.min(if lands { room.div_ceil(2).max(1) } else { room });
                        for (step, piece) in crate::dripstone::column(high, size).enumerate() {
                            blocks[at(lx, y - step as i32, lz)] = sized(BLOCK_STALACTITE, piece);
                        }
                        let tip = y - i32::from(high) + 1;
                        if lands && spike < tip {
                            let size = ((roll >> 24) % u32::from(SIZES - 1)) as u8 + u8::from(wet);
                            // **Up to the tip and no further, and a column
                            // that reaches it is a pillar** -- which is
                            // what a cave that has been dripping long
                            // enough actually has in it. Clamped rather
                            // than refused: a stalagmite written over the
                            // stalactite's own cells would grow the pair
                            // downwards out of the roof.
                            let want = if tall {
                                (SHORTEST + ((roll >> 26) % u32::from(TALLEST - SHORTEST + 1)) as u8).min(TALLEST)
                            } else {
                                1
                            };
                            let high = want.min((tip - spike) as u8).max(1);
                            for (step, piece) in crate::dripstone::column(high, size.min(SIZES - 2)).enumerate() {
                                blocks[at(lx, spike + step as i32, lz)] = sized(BLOCK_STALAGMITE, piece);
                            }
                        }
                    } else {
                        // A lone stalagmite needs a roof: rock, somewhere
                        // straight over it, before the reach runs out.
                        let mut up = y + 1;
                        while up < self.top() && y + ROOF_REACH >= up && blocks[at(lx, up, lz)] == BLOCK_AIR {
                            up += 1;
                        }
                        let roofed = up < self.top()
                            && y + ROOF_REACH >= up
                            && is_rock(block_kind(blocks[at(lx, up, lz)]));
                        if roofed {
                            // ...and it stops one cell under that roof: a
                            // lone spike that touched it is a pillar
                            // nobody's drip built.
                            let high = want.min((up - y) as u8).max(1);
                            for (step, piece) in crate::dripstone::column(high, size).enumerate() {
                                blocks[at(lx, y + step as i32, lz)] = sized(BLOCK_STALAGMITE, piece);
                            }
                        }
                    }
                }
            }
        }
    }

    /// Nests, in the canopies that are already standing.
    ///
    /// One column in `NEST_SPACING` carries one, and the cell is
    /// found by looking *down* from above the tallest tree for the
    /// first leaf with air over it. That is the branch end a bird would
    /// use, and it is a question only the finished chunk can answer --
    /// see the call site for what happened when it was asked too early.
    ///
    /// **A column is complete after `place_trees`, including canopies
    /// belonging to trees rooted in the next chunk**, because that pass
    /// loops over a border of `MAX_CANOPY_RADIUS` around the chunk. So
    /// the scan sees the same column both sides of a border and needs
    /// no overhang of its own.
    ///
    /// The cost is a roll per column and, for the one that hits, about
    /// thirty block reads down a window over the terrain -- nothing beside
    /// the tree pass itself.
    fn place_nests(
        &self,
        blocks: &mut [crate::types::BlockId],
        origin_x: i32,
        origin_z: i32,
        columns: &ColumnCache,
    ) {
        /// How far above the ground a canopy can be. Taller than the
        /// tallest tree this generator makes, so the window never
        /// starts below a crown.
        const CANOPY_CEILING: i32 = 30;
        /// **One column in four hundred and twenty, and it was one in a
        /// hundred and forty.** At that rate a wood had a nest in nearly
        /// every other crown you looked up at, which is a henhouse rather
        /// than a find -- and eggs in every tree take the decision out of
        /// food: nobody hunts when breakfast is on every branch. Three
        /// times rarer keeps a nest something a player spots and climbs
        /// for, and still leaves several in any wood worth the name.
        const NEST_SPACING: u32 = 420;
        for lz in 0..CHUNK_SIZE_Z as i32 {
            for lx in 0..CHUNK_SIZE_X as i32 {
                let (gx, gz) = (origin_x + lx, origin_z + lz);
                if !hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0x8E57)).is_multiple_of(NEST_SPACING) {
                    continue;
                }
                let Column { height, .. } = columns.at(lx, lz);
                let top = (height + CANOPY_CEILING).min(self.top() - 2);
                // Down from the sky to the first leaf. Anything above a
                // leaf other than air stops it -- a nest under a second
                // canopy is a nest in the dark.
                let mut sky = true;
                for y in (height + 2..=top).rev() {
                    let Some(cell) = read_block(blocks, lx, y, lz) else {
                        continue;
                    };
                    let leafy = matches!(
                        block_kind(cell),
                        BLOCK_LEAVES
                            | BLOCK_BIRCH_LEAVES
                            | crate::types::BLOCK_APPLE_LEAVES
                            | crate::types::BLOCK_APPLE_LEAVES_FRUIT
                            // The flat top of an acacia is the best
                            // nesting ground on a plain: sky over it and
                            // nothing else for a mile.
                            | crate::types::BLOCK_ACACIA_LEAVES
                            | BLOCK_MAPLE_LEAVES
                            | crate::types::BLOCK_POPLAR_LEAVES
                    );
                    if leafy && sky {
                        put_block(
                            blocks,
                            lx,
                            y + 1,
                            lz,
                            crate::types::BLOCK_NEST_EGGS,
                            false,
                        );
                        break;
                    }
                    sky = crate::types::is_air(cell);
                }
            }
        }
    }

    /// Wild hives, on the side of a standing trunk in a warm wood.
    ///
    /// **Rooted at the trunk, not at the hive.** One trunk in
    /// `HIVE_SPACING` carries one, rolled on the trunk's own column, and the
    /// hive goes in the first of its four sides that is air and inside this
    /// chunk, two cells over the ground a player stands on -- reachable
    /// without climbing, and above a boar's head. Choosing a side that stays
    /// in the chunk is what makes this need no overhang: the trunk and the
    /// hive are both this chunk's, so no neighbour has to agree.
    ///
    /// **Broadleaf woods only**: the oak wood, the birch wood and the
    /// savanna's acacias. Not the taiga, where the season a bee can fly in is
    /// a few weeks, and not the swamp's drowned snags or the dead forest's
    /// poles, where there is nothing in flower. A tundra or a desert has no
    /// trunks to be asked about anyway. The birch wood is in because it is
    /// most of the broadleaf wood there is (the oak wood is a rarity between
    /// the plains), and a hive that only the oak wood grew would be a find
    /// most worlds never offer -- and because the bees are seasonal on their
    /// own (`bees::BEES_FLY_C`), the cold end of the woods is already slower.
    ///
    /// Rejected: *a hive in a hollow of the trunk* -- a trunk cell with comb
    /// in it. It is the truer picture, and it makes the hive a piece of the
    /// tree: felling, the axe's work, the wood a trunk drops and the tree's
    /// own pass would all have to learn a log that is sometimes honey.
    /// Rejected too: *a nest on a branch end*, the bird's place. A hive in
    /// the crown is a hive nobody can reach without a ladder this game does
    /// not have, and a find you can see and never take is scenery.
    fn place_hives(
        &self,
        blocks: &mut [crate::types::BlockId],
        origin_x: i32,
        origin_z: i32,
        columns: &ColumnCache,
    ) {
        /// **One trunk in forty.** An oak wood has a trunk in about fourteen
        /// columns and a birch wood in thirty (`Biome::tree_spacing`), so
        /// on paper this is a hive in two to five chunks of wood. Measured
        /// (`hive_tests`, two seeds), it is one in six, once the trunks with
        /// no free side or too little height are counted out: a couple in a
        /// wood worth the name, and few enough that finding one is worth
        /// remembering where it was. Fifty measured one in seven.
        const HIVE_SPACING: u32 = 40;
        /// How far over the ground the hive hangs: five cells, out of reach
        /// from the ground.
        ///
        /// **It was three** -- the cell over a standing player's head, so a
        /// hive was robbed from the ground with a raised arm ("ульи сделай
        /// выше"). At five the honey is a climb (`climbing` costs stamina
        /// and a loaded player is slow at it), and the stings come while
        /// holding on to the trunk.
        const HIVE_RISE: i32 = 5;
        for lz in 0..CHUNK_SIZE_Z as i32 {
            for lx in 0..CHUNK_SIZE_X as i32 {
                let (gx, gz) = (origin_x + lx, origin_z + lz);
                let Column { height, biome, .. } = columns.at(lx, lz);
                if !matches!(biome, Biome::Forest | Biome::BirchForest | Biome::Savanna) {
                    continue;
                }
                // A standing trunk from the ground to the hive: three cells
                // of wood one over another. A fallen log lies one cell high,
                // and a limb three deep is not a thing a tree grows.
                let trunk = (1..=HIVE_RISE)
                    .all(|dy| read_block(blocks, lx, height + dy, lz).is_some_and(is_trunk));
                if !trunk || !hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0xB33)).is_multiple_of(HIVE_SPACING) {
                    continue;
                }
                let turn = hash2(gz, self.wrap_x(gx), self.seed.wrapping_add(0xB33)) as usize;
                const SIDES: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];
                for step in 0..SIDES.len() {
                    let (dx, dz) = SIDES[(turn + step) % SIDES.len()];
                    let y = height + HIVE_RISE;
                    if read_block(blocks, lx + dx, y, lz + dz).is_some_and(crate::types::is_air) {
                        // Stuck to the trunk it grew on: the comb is drawn and
                        // collided against that wall (`types::hive_side`), so a
                        // hive is part of the tree rather than a box beside it.
                        let toward_trunk = match (dx, dz) {
                            (1, 0) => crate::types::Facing::West,
                            (-1, 0) => crate::types::Facing::East,
                            (0, 1) => crate::types::Facing::North,
                            _ => crate::types::Facing::South,
                        };
                        let hive = crate::types::hive_against(
                            crate::bees::hive_holding(crate::bees::HIVE_FULL),
                            toward_trunk,
                        );
                        put_block(blocks, lx + dx, y, lz + dz, hive, false);
                        break;
                    }
                }
            }
        }
    }

    /// Bushes: three or four blocks of leaves standing in the open.
    ///
    /// **Why a structure rather than a taller sprite.** The berry bush
    /// and the tuft are crossed planes -- two quads, no volume, and at
    /// eye level they are a decal on the ground. A wood needs something
    /// between the canopy and the grass or it reads as a room with
    /// pillars in it: undergrowth is most of what a real one is made of,
    /// and undergrowth is the thing you cannot see over.
    ///
    /// **And it costs nothing to draw.** A bush is made of the leaf
    /// block the trees already use: the same texture layer, the same
    /// cutout pass, the same greedy mesher, the same face culling
    /// against its own neighbours -- so a hundred bushes in view are a
    /// few hundred extra faces in a draw call that was already being
    /// issued, rather than a new pass, a new pipeline or a new sprite
    /// type. Nothing here is a new kind of thing; that is the whole
    /// design.
    ///
    /// Four shapes, chosen off the same hash that places it, because a
    /// meadow of identical bushes reads as wallpaper:
    ///
    /// * a low sprawl, two tall and three across -- a hazel;
    /// * a narrow one, three tall and one across at the top -- a
    ///   sapling that never made it;
    /// * a dome, three across and three tall with the corners off;
    /// * a small clump, two by two.
    ///
    /// Rooted up to one block outside the chunk, like the trees, so a
    /// bush that straddles a border is built identically by both sides
    /// and each keeps the half that falls inside its own array.
    /// A ruin: what is left of a building nobody remembers.
    ///
    /// ## Why it is worth generating at all
    ///
    /// **It is a reason to walk to something you can see from a
    /// distance.** Everything else in this world is either scenery you
    /// find underfoot or a resource you go to a *kind of place* for -- a
    /// wood, a hill, a shore. A ruin is the first thing that is a
    /// *place*: it is somewhere, exactly, and it is the same somewhere
    /// for everyone on the server.
    ///
    /// And it pays. The walls are **fired brick**, which a player cannot
    /// make until they have clay, a kiln and the fuel to run it -- so a
    /// ruin found in the first week is an evening of kiln work standing
    /// in a field, and one found later is a quarry of building material
    /// that needs no fire at all. Nothing is hidden in it and there is
    /// no chest: what it gives is what it is made of, which is the only
    /// kind of reward this generator can hand out honestly (a chest
    /// placed here would be empty -- contents live in the server's
    /// container store, not in the terrain).
    ///
    /// ## Why it fits inside one chunk
    ///
    /// A structure wider than a chunk has to be agreed on by every chunk
    /// it touches, and chunks are generated independently and in any
    /// order -- so the agreement has to be a *calculation* every one of
    /// them can do alone. That is a real mechanism and this is not the
    /// feature to introduce it with: the footprint is nine by nine
    /// inside a sixteen-wide chunk, three cells clear of every edge, so
    /// no neighbour ever needs to know. What that costs is that a ruin
    /// is a small building rather than a city, and what it buys is that
    /// it cannot half-exist at a seam.
    ///
    /// ## What makes it read as a ruin and not as a wall
    ///
    /// Three things, and none of them is randomness for its own sake:
    ///
    /// * **The floor is whole and the walls are not.** A slab survives
    ///   because there is nothing to push it over; a wall falls. So the
    ///   paving is laid complete and the courses above it are cut down
    ///   per cell -- which is also what makes the shape readable from
    ///   outside, because you can see into it.
    /// * **Columns.** A stump of a column is the one shape that says
    ///   *built on purpose* rather than *pile of rock*, and four of them
    ///   at the corners of the room say it at any angle. They stand
    ///   taller than the walls precisely because a column is the last
    ///   thing standing in every real ruin: it is holding nothing up.
    /// * **It is buried a little.** The floor is laid one below the
    ///   ground rather than on it, so grass and drift come up to it and
    ///   it looks older than the meadow around it.
    fn place_ruin(
        &self,
        blocks: &mut [crate::types::BlockId],
        origin_x: i32,
        origin_z: i32,
        columns: &ColumnCache,
    ) {
        use crate::types::{BLOCK_AIR, BLOCK_BRICKS, BLOCK_COBBLESTONE};

        /// One chunk in this many is *offered* a ruin -- and most of
        /// the offers are refused, which is the number that matters.
        /// The site rules below turn down water, beach and slope, and
        /// they turn down about three quarters of what this lets
        /// through: measured over a 2560-block square, one in fourteen
        /// hundred gave two ruins and one in five hundred gives twelve.
        /// Twelve to the hour of walking is the rate this is set for --
        /// rare enough that the first one is an event, common enough
        /// that a player who explores meets them.
        /// One chunk in this many is *offered* a ruin -- and most of the
        /// offers are refused, which is the number that matters. The
        /// site rules below turn down water, beach and slope, and they
        /// turn down about three quarters of what this lets through.
        ///
        /// Measured over a 2560-block square, which is about an hour of
        /// walking: one in fourteen hundred gave two ruins and one in
        /// five hundred gave twelve. **Very rare, across five kinds**,
        /// is what this is set for -- you will not meet the same kind
        /// twice in a day, and the first one you find is a thing you
        /// tell somebody about.
        const RUIN_IN_CHUNKS: u32 = 2000;
        /// The footprint, in chunk-local cells: three clear of every
        /// edge. See the note above about seams.
        const FROM: i32 = 3;
        const TO: i32 = 11;
        const MIDDLE: i32 = (FROM + TO) / 2;

        // One roll per *chunk*, not per cell: a ruin is one object and
        // its position is the chunk's, so the hash is asked once at the
        // origin rather than sixteen times along a row.
        let roll = hash2(self.wrap_x(origin_x), origin_z, self.seed.wrapping_add(0x0DEC));
        if !roll.is_multiple_of(RUIN_IN_CHUNKS) {
            return;
        }

        // **The site has to be flat, dry and above the sea**, and this
        // is checked before a single block is written. A building laid
        // across a slope is a wall with its foot in the air at one end
        // and buried at the other, and the generator has no way to walk
        // it back afterwards.
        let (mut lowest, mut highest) = (i32::MAX, i32::MIN);
        for lz in FROM..=TO {
            for lx in FROM..=TO {
                let column = columns.at(lx, lz);
                // Dry land, and clear of the waterline: `water` is the
                // level of whatever standing water this column belongs
                // to, so a column whose ground is below it is a lake bed
                // however far from the sea it is.
                if column.height <= SEA_LEVEL + 1 || column.height <= column.water {
                    return; // in the water or on the beach
                }
                lowest = lowest.min(column.height);
                highest = highest.max(column.height);
            }
        }
        // **Seven blocks of fall across the footprint, and a plinth under
        // the low side.** It was two, when a hill was twenty blocks tall.
        // Measured on the 256-block world, the flattest dry site among
        // the ruins offered in a 2560-block square fell four blocks across
        // nine cells, and the rest six to eleven -- so a rule about flat
        // ground found nowhere at all to put a building. Real ruins stand
        // on slopes; what they stand *on* is a foundation, and that is
        // what the low side gets below.
        if highest - lowest > 7 {
            return; // a cliff, not a site
        }

        // The floor at the middle of the slope rather than at its foot:
        // the high side is cut back to it and the low side is built up to
        // it, so neither a wall of earth nor a drop of seven blocks runs
        // along one edge of the room.
        let floor = (lowest + highest) / 2 - 1;
        let set = |blocks: &mut [crate::types::BlockId], x: i32, y: i32, z: i32, id| {
            put_block(blocks, x, y, z, id, true);
        };

        // The paving and the clearing are the same for every kind: a
        // floor is what survives, and a building that has stood here for
        // centuries has a clearing round it. Cleared **to the sky**,
        // because five blocks of room let the canopy close over the
        // first ruin this generator made, and from above it was a patch
        // of leaves with brick under it.
        for lz in FROM..=TO {
            for lx in FROM..=TO {
                // The plinth: cobble from the ground up to the floor, on
                // whichever columns sit lower than it. A floor laid in the
                // air over a slope is the fault the site check exists to
                // stop, and this is the other way of stopping it.
                let ground = columns.at(lx, lz).height;
                for y in ground + 1..floor {
                    set(blocks, lx, y, lz, BLOCK_COBBLESTONE);
                }
                set(blocks, lx, floor, lz, BLOCK_COBBLESTONE);
                for y in floor + 1..self.top() - 1 {
                    set(blocks, lx, y, lz, BLOCK_AIR);
                }
            }
        }

        // **And a margin of clearing round it.** The footprint alone was
        // not enough: a tree rooted one cell outside it leans its crown
        // straight over the walls, and the first pictures of a ruin in a
        // dead forest were trunks with brick between them. Two cells of
        // margin, and only *wood* is taken -- the ground, the boulders
        // and anything else standing there are left, because this is a
        // clearing that grew around a building rather than a hole
        // somebody cut.
        for lz in FROM - 2..=TO + 2 {
            for lx in FROM - 2..=TO + 2 {
                for y in floor + 1..self.top() - 1 {
                    let Some(cell) = read_block(blocks, lx, y, lz) else {
                        continue;
                    };
                    // Any wood's (`wood::is_log`): a ruin in a fir wood is
                    // cleared of firs.
                    let wood = crate::wood::is_log(cell) || crate::types::is_leafy(cell);
                    if wood {
                        set(blocks, lx, y, lz, BLOCK_AIR);
                    }
                }
            }
        }

        // How tall a course may go without leaving the world. A tower on
        // high ground would otherwise write above the chunk and be
        // silently clipped -- which reads as a tower somebody sawed off.
        let ceiling = self.top() - 2;
        let up_to = |from: i32, want: i32| (from + want).min(ceiling);

        // **Five kinds, and the kind is the roll's other half.** One
        // shape repeated is scenery: the second one a player finds says
        // "oh, another" rather than "what is that". Each of these is
        // recognisable from outside at a glance, which is the whole
        // requirement -- a landmark that has to be walked into before it
        // can be identified is not a landmark.
        match roll / RUIN_IN_CHUNKS % 5 {
            // **The hall.** Four columns and the wreck of the walls
            // between them: the shape everybody pictures. One column has
            // fallen and lies where it fell, which is what says the roof
            // came down rather than that it was never finished.
            0 => {
                for lz in FROM..=TO {
                    for lx in FROM..=TO {
                        if lx != FROM && lx != TO && lz != FROM && lz != TO {
                            continue;
                        }
                        let hash = hash2(self.wrap_x(origin_x + lx), origin_z + lz, self.seed ^ 0x5A11);
                        for course in 0..Self::broken_course(hash) {
                            set(blocks, lx, floor + 1 + course, lz, BLOCK_BRICKS);
                        }
                    }
                }
                let corners = [
                    (FROM + 1, FROM + 1),
                    (TO - 1, FROM + 1),
                    (FROM + 1, TO - 1),
                    (TO - 1, TO - 1),
                ];
                let down = (roll / 7 % 4) as usize;
                for (index, (cx, cz)) in corners.into_iter().enumerate() {
                    let hash = hash2(self.wrap_x(origin_x + cx), origin_z + cz, self.seed ^ 0xC01A);
                    // Three to six courses: at forty blocks a two-course
                    // stump is a bump in the grass, and a column twice
                    // the height of the wall beside it is a building.
                    let tall = 6 - (hash % 4) as i32;
                    if index == down {
                        // The fallen one, lying away from its own base.
                        let dx = if cx < MIDDLE { 1 } else { -1 };
                        let dz = if cz < MIDDLE { 1 } else { -1 };
                        for step in 1..=4 {
                            set(blocks, cx + dx * step, floor + 1, cz + dz * step, BLOCK_BRICKS);
                        }
                        continue;
                    }
                    for y in floor + 1..=up_to(floor, tall) {
                        set(blocks, cx, y, cz, BLOCK_BRICKS);
                    }
                }
            }
            // **The tower.** A hollow square stump, five across and ten
            // tall -- the one kind visible over a canopy, which is what
            // makes it worth walking to before you know what it is. Its
            // top course is eaten away, because a tower with a level top
            // is a chimney.
            1 => {
                let (lo, hi) = (MIDDLE - 2, MIDDLE + 2);
                for lz in lo..=hi {
                    for lx in lo..=hi {
                        if lx != lo && lx != hi && lz != lo && lz != hi {
                            continue;
                        }
                        let hash = hash2(self.wrap_x(origin_x + lx), origin_z + lz, self.seed ^ 0x7011);
                        let top = up_to(floor, 10 - (hash % 4) as i32);
                        for y in floor + 1..=top {
                            set(blocks, lx, y, lz, BLOCK_BRICKS);
                        }
                    }
                }
                // A doorway, or it is a plinth rather than a tower.
                for y in floor + 1..=floor + 2 {
                    set(blocks, MIDDLE, y, lo, BLOCK_AIR);
                }
            }
            // **The aqueduct.** Three piers and the span between them,
            // broken in the middle: the only kind with a hole you can
            // walk under, and the only one whose silhouette is
            // horizontal. Nothing else in this world has a lintel.
            2 => {
                let deck = up_to(floor, 5);
                for lx in [FROM, MIDDLE, TO] {
                    for y in floor + 1..=deck {
                        set(blocks, lx, y, MIDDLE - 1, BLOCK_BRICKS);
                        set(blocks, lx, y, MIDDLE + 1, BLOCK_BRICKS);
                    }
                }
                for lx in FROM..=TO {
                    // The gap. A span with a hole in it is a ruin; a
                    // span without one is a bridge somebody maintains.
                    if (MIDDLE - 1..=MIDDLE + 1).contains(&lx) {
                        continue;
                    }
                    set(blocks, lx, deck, MIDDLE - 1, BLOCK_BRICKS);
                    set(blocks, lx, deck, MIDDLE, BLOCK_BRICKS);
                    set(blocks, lx, deck, MIDDLE + 1, BLOCK_BRICKS);
                }
            }
            // **The house.** One room, a doorway and a hearth stone --
            // the smallest of the five and the only one that reads as
            // somebody's rather than as a state's.
            3 => {
                let (lo, hi) = (FROM + 1, TO - 1);
                for lz in lo..=hi {
                    for lx in lo..=hi {
                        if lx != lo && lx != hi && lz != lo && lz != hi {
                            continue;
                        }
                        let hash = hash2(self.wrap_x(origin_x + lx), origin_z + lz, self.seed ^ 0x8005);
                        let tall = 4 - (hash % 3) as i32;
                        for y in floor + 1..=up_to(floor, tall) {
                            set(blocks, lx, y, lz, BLOCK_BRICKS);
                        }
                    }
                }
                for y in floor + 1..=floor + 2 {
                    set(blocks, MIDDLE, y, lo, BLOCK_AIR);
                }
                // The hearth: cobble on the floor inside and off centre,
                // which is where a hearth goes in a one-room house.
                for (dx, dz) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    set(blocks, MIDDLE + dx, floor, MIDDLE + 1 + dz, BLOCK_COBBLESTONE);
                }
            }
            // **The tomb.** A slab on the ground and a chamber under it,
            // and it is the only kind whose point is *below* the floor:
            // the others are a place to stand, this one is a reason to
            // dig. The shaft is left open, because a sealed room in a
            // world with no map is a room nobody ever finds.
            _ => {
                let (lo, hi) = (MIDDLE - 2, MIDDLE + 2);
                let roof = floor - 1;
                let chamber_floor = roof - 3;
                for lz in lo..=hi {
                    for lx in lo..=hi {
                        set(blocks, lx, chamber_floor, lz, BLOCK_BRICKS);
                        for y in chamber_floor + 1..=roof - 1 {
                            let wall = lx == lo || lx == hi || lz == lo || lz == hi;
                            set(blocks, lx, y, lz, if wall { BLOCK_BRICKS } else { BLOCK_AIR });
                        }
                        set(blocks, lx, roof, lz, BLOCK_BRICKS);
                    }
                }
                // The shaft down through the slab, at one corner of the
                // chamber, so that standing on the paving you see a hole
                // rather than fall into a pit.
                set(blocks, lo + 1, floor, lo + 1, BLOCK_AIR);
                set(blocks, lo + 1, roof, lo + 1, BLOCK_AIR);
                // ...and four short pillars round it, or a tomb is a
                // hole in a field with nothing to walk towards.
                for (cx, cz) in [(lo, lo), (hi, lo), (lo, hi), (hi, hi)] {
                    for y in floor + 1..=up_to(floor, 2) {
                        set(blocks, cx, y, cz, BLOCK_BRICKS);
                    }
                }
            }
        }
    }

/// A wall cell, cut down by its own hash: two courses at most and often
/// none. What is left of a wall is a line you can read and see over, not
/// a fence.
fn broken_course(hash: u32) -> i32 {
    match hash % 8 {
        0..=2 => 0,
        3 | 4 => 1,
        _ => 2,
    }
}

    fn place_bushes(
        &self,
        blocks: &mut [crate::types::BlockId],
        origin_x: i32,
        origin_z: i32,
        columns: &ColumnCache,
    ) {
        const REACH: i32 = 1;
        // A bush standing in a game trail is the one thing that would stop
        // it reading as one: the grass a path is cut through can be waded,
        // and a thicket across it cannot. The same paths the ground cover
        // leaves bare (`landforms::Watering`), worked out once here too --
        // this pass runs long before that one and cannot borrow its answer.
        let waterings = self.waterings_near(origin_x, origin_z);
        for lz in -REACH..(CHUNK_SIZE_Z as i32 + REACH) {
            for lx in -REACH..(CHUNK_SIZE_X as i32 + REACH) {
                let (gx, gz) = (origin_x + lx, origin_z + lz);
                let Column {
                    height,
                    biome,
                    surface,
                    water,
                    ..
                } = columns.at(lx, lz);
                let Some(spacing) = biome.bush_spacing() else {
                    continue;
                };
                let roll = hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0xB05B));
                if !roll.is_multiple_of(spacing.max(8)) {
                    continue;
                }
                // After the die, on the rule the banks are written to: the
                // trail test is trigonometry and the die is one hash.
                //
                // **The whole footprint, not the root.** A bush is `REACH`
                // columns across, so refusing only the column it is rooted
                // in leaves a bush rooted beside the path with its leaves
                // lying across it -- which is exactly what
                // `the_paths_to_a_pond_are_bare_ground...` found, and from
                // the ground it is a path that stops at a hedge.
                if (-REACH..=REACH).any(|dz| {
                    (-REACH..=REACH).any(|dx| waterings.iter().any(|w| w.on_a_trail(gx + dx, gz + dz)))
                }) {
                    continue;
                }
                // The tree's rules, because it is the same question: not
                // under water, not on rock or sand, not over a hole.
                if height < water {
                    continue;
                }
                if !matches!(crate::ground::as_common(surface.top), BLOCK_GRASS | BLOCK_DIRT | crate::types::BLOCK_DRY_TURF) {
                    continue;
                }
                if self.is_cave(gx, height, gz) {
                    continue;
                }
                // **The bush's own leaf, not the local tree's.** It
                // was the canopy's for as long as there was only one
                // leaf in the game, and a meadow full of tree-tops is
                // what that looked like. See `types::BLOCK_BUSH_LEAVES`.
                place_bush(
                    blocks,
                    lx,
                    height,
                    lz,
                    (roll >> 12) & 3,
                    crate::types::BLOCK_BUSH_LEAVES,
                );
            }
        }
    }

    // ---- savanna ----

    /// Termite mounds: a narrow spire of red earth on the open savanna.
    ///
    /// ```text
    ///      #      the spire: one column, two to four tall
    ///     ##      the base: two by two, one or two tall
    ///     ##
    /// ```
    ///
    /// **A landmark, so its rarity is set from distance, as the old
    /// tree's is** (`Biome::old_tree_share`). On a plain with an acacia
    /// every couple of hundred columns, the thing a player says "I have
    /// passed that" about has to be rarer than the trees and a different
    /// shape from them: a mound is the one thing on a savanna taller than
    /// it is wide that is not a tree. See `termite_mound_spacing`.
    ///
    /// **Only on level, dry turf.** All four columns of the base have to
    /// be the same height, grass or dirt, above their water and not over
    /// a cave, and the ring round them within a block of that. A mound on
    /// a slope has one side buried and one standing on air, and a mound at
    /// a pond's edge is standing in the pond -- both read as a block
    /// somebody dropped rather than a thing insects built over years.
    ///
    /// Rooted one column outside the chunk on the low side, because the
    /// base reaches one column up: a mound rooted just west of a chunk has
    /// half of itself in it. Everything it asks of the ground comes from
    /// the column cache, which reaches `FEATURE_MARGIN` out, so both
    /// chunks reach the same verdict about the same mound.
    fn place_termite_mounds(
        &self,
        blocks: &mut [crate::types::BlockId],
        origin_x: i32,
        origin_z: i32,
        columns: &ColumnCache,
    ) {
        for lz in -1..CHUNK_SIZE_Z as i32 {
            for lx in -1..CHUNK_SIZE_X as i32 {
                let (gx, gz) = (origin_x + lx, origin_z + lz);
                let Column { height, biome, .. } = columns.at(lx, lz);
                let Some(spacing) = biome.termite_mound_spacing() else {
                    continue;
                };
                // The die before the ground, as the riverbank stones do
                // it: the ground is sixteen cache reads and four cave
                // samples, and the die is one hash.
                let roll = hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0x7E4D));
                if !roll.is_multiple_of(spacing.max(8)) {
                    continue;
                }
                let level = (-1..=2).all(|dz| {
                    (-1..=2).all(|dx| {
                        let column = columns.at(lx + dx, lz + dz);
                        let dry = column.height >= column.water;
                        if (0..=1).contains(&dx) && (0..=1).contains(&dz) {
                            dry && column.height == height
                                && matches!(
                                    crate::ground::as_common(column.surface.top),
                                    BLOCK_GRASS | BLOCK_DIRT | crate::types::BLOCK_SANDY_SOIL | crate::types::BLOCK_DRY_TURF
                                )
                                && !self.is_cave(gx + dx, height, gz + dz)
                        } else {
                            dry && (column.height - height).abs() <= 1
                        }
                    })
                });
                if !level {
                    continue;
                }
                let base = 1 + ((roll >> 8) & 1) as i32;
                let spire = (base + 1).max(2 + ((roll >> 12) % 3) as i32);
                let peak = (((roll >> 10) & 1) as i32, ((roll >> 11) & 1) as i32);
                for dz in 0..=1 {
                    for dx in 0..=1 {
                        let tall = if (dx, dz) == peak { spire } else { base };
                        for step in 1..=tall {
                            let y = height + step;
                            // Stopped by whatever already stands there, as
                            // a cactus is: a mound cell over a bush would be
                            // a spire balanced on a leaf.
                            if read_block(blocks, lx + dx, y, lz + dz)
                                .is_some_and(|cell| cell != BLOCK_AIR)
                            {
                                break;
                            }
                            put_block(blocks, lx + dx, y, lz + dz, BLOCK_TERMITE_MOUND, false);
                        }
                    }
                }
            }
        }
    }

    /// Trunks lying on the ground.
    ///
    /// A run of logs along one axis, at the height of the ground under
    /// it, which is what makes a dead wood read as one that has been
    /// dead for a while rather than as one somebody planted bare.
    ///
    /// Rooted up to `MAX_DEADFALL` outside the chunk, like trees, so a
    /// trunk crosses a chunk border without either side knowing about
    /// the other: both compute the same log from (seed, position) and
    /// each keeps the part that falls inside its own array.
    fn place_deadfall(
        &self,
        blocks: &mut [crate::types::BlockId],
        origin_x: i32,
        origin_z: i32,
        columns: &ColumnCache,
    ) {
        for lz in -MAX_DEADFALL..(CHUNK_SIZE_Z as i32 + MAX_DEADFALL) {
            for lx in -MAX_DEADFALL..(CHUNK_SIZE_X as i32 + MAX_DEADFALL) {
                let (gx, gz) = (origin_x + lx, origin_z + lz);
                let Column {
                    height,
                    biome,
                    water,
                    ..
                } = columns.at(lx, lz);
                let Some(spacing) = biome.deadfall_spacing() else {
                    continue;
                };
                let every = spacing.max(8);
                let sound = hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0xFA11));
                // **Hollow on a roll of its own** (`HOLLOW_SALT`): a root the
                // sound trunk did not take.
                let rotted = hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(HOLLOW_SALT));
                let hollow = !sound.is_multiple_of(every) && rotted.is_multiple_of(every * HOLLOW_RARER);
                if !hollow && !sound.is_multiple_of(every) {
                    continue;
                }
                let roll = if hollow { rotted } else { sound };
                // **A hollow run that cannot reach the chunk is not laid.**
                // It is at most `MAX_HOLLOW_RUN` long, so a root further out
                // than that lays nothing here either way -- and skipping it
                // keeps every column asked about below (`lipped`, which
                // reads a ramp's reach round it) inside the cache, where
                // both chunks of a seam read the same ground.
                let outside = (-lx).max(lx - (CHUNK_SIZE_X as i32 - 1)).max(-lz).max(lz - (CHUNK_SIZE_Z as i32 - 1));
                if hollow && outside >= MAX_HOLLOW_RUN {
                    continue;
                }
                // Whether the root stands on a lip, which every cell of a
                // hollow run must agree with (below).
                let root_lipped = hollow && self.lipped(columns, (origin_x, origin_z), lx, lz);
                // **A hollow log may lie in a pool**: one or two cells of
                // standing water over a bed in a wood or a swamp, the log on
                // the bed and the pool's water through its core
                // (`held::generated`). A sound trunk never does -- the deadfall
                // has always kept out of the water -- and neither does a log in
                // the sea, a river or a lake deeper than a man's knees.
                let in_a_pool = hollow
                    && (1..=2).contains(&(water - height))
                    && matches!(biome, Biome::Swamp | Biome::Bog | Biome::Forest | Biome::BirchForest | Biome::DeadForest);
                if height < water + 1 && !in_a_pool {
                    continue;
                }

                let length = if hollow {
                    1 + (roll >> 8) as i32 % MAX_HOLLOW_RUN
                } else {
                    3 + (roll >> 8) as i32 % (MAX_DEADFALL - 2)
                };
                let along_x = (roll >> 16) & 1 == 0;
                // **The bark is the wood it fell out of.** A birch stand
                // whose deadfall was oak would be the one place in the
                // world where the timber on the ground and the timber
                // standing over it disagree -- and a player picking it up
                // gets a log of the wrong colour for the planks they were
                // making. Both woods break the same way (`blocks`, the
                // birch log's `felled` is the oak's), so nothing else here
                // has to know which it is.
                // ...and a fir wood's is fir, for the same reason.
                let bark = match biome {
                    Biome::BirchForest => crate::types::BLOCK_BIRCH_LOG,
                    Biome::Taiga | Biome::Tundra => crate::types::BLOCK_FIR_LOG,
                    _ => BLOCK_LOG,
                };
                // A fallen trunk lies along the way it fell, so its cut
                // ends face along the run and its bark wraps the sides.
                // Before blocks had an axis these were upright logs laid
                // end to end -- a row of stumps rather than a trunk, and
                // the one place in the world where the mistake was
                // obvious from ten blocks away.
                let axis = if along_x { crate::types::Axis::X } else { crate::types::Axis::Z };
                let trunk = if hollow {
                    // **A hollow log is the wood of the wood it lies in**, as
                    // the sound trunk is -- and the swamp's is its own
                    // willow, which the hollow log has a bark for
                    // (`hollow::WOODS`) and the sound deadfall here has
                    // never asked about.
                    let rotted = if biome == Biome::Swamp { crate::types::BLOCK_WILLOW_LOG } else { bark };
                    crate::hollow::hollow_log(rotted, axis).unwrap_or(crate::types::oriented(bark, axis))
                } else {
                    crate::types::oriented(bark, axis)
                };
                // The height the last cell of trunk was laid at, so the
                // next one is judged against the log rather than against
                // the root. See the step test below.
                let mut behind = height;
                for step in 0..length {
                    let (dx, dz) = if along_x { (step, 0) } else { (0, step) };
                    let column = columns.at(lx + dx, lz + dz);
                    // **A log lies along the slope, a step at a time.**
                    // This measured every cell against the *root's* height,
                    // so a trunk on any real hillside stopped after two
                    // cells: a slope of one in two is one step down per
                    // cell, and the third cell was already two below the
                    // stump. What lay in a wood on a slope was therefore a
                    // stub, and the long trunks were all on the flat --
                    // which is the opposite of where wind throws a tree.
                    // Against the cell before it, a trunk walks a slope for
                    // its whole length and still stops dead at a step of
                    // two, which is what keeps it off a cliff edge and out
                    // of the air over a bench face.
                    if (column.height - behind).abs() > 1 {
                        break;
                    }
                    // **A hollow run lies level, or stops.** Its cells are
                    // one tube, and a step of one between two of them is a
                    // tube broken in two with the end of one hanging a cell
                    // over the ground of the next: on a slope a hollow log
                    // is the piece that came to rest on the flat.
                    if hollow && column.height != height {
                        break;
                    }
                    // **...and on lips or off them, all of it.** The slope
                    // settles a hollow log on a lip into the lip's cell
                    // (`lips`, a hollow log), and a run half on a lip and
                    // half on a whole block would be that same broken tube
                    // a block apart.
                    if hollow && self.lipped(columns, (origin_x, origin_z), lx + dx, lz + dz) != root_lipped {
                        break;
                    }
                    // **Never through a tree**, asked of the hash that roots
                    // one (`tree_at`) rather than of the cell: a trunk rooted
                    // in the next chunk is not in this chunk's array, and a
                    // run that crossed the border would lay its far end in one
                    // chunk past a tree the other could not see. An old tree's
                    // bole is two by two from its root, so a root a column
                    // west or north stands on the cell too.
                    if hollow
                        && [(0, 0), (-1, 0), (0, -1), (-1, -1)].into_iter().any(|(ox, oz)| {
                            let (tx, tz) = (origin_x + lx + dx + ox, origin_z + lz + dz + oz);
                            self.tree_at(tx, tz, columns.at(lx + dx + ox, lz + dz + oz).biome)
                        })
                    {
                        break;
                    }
                    behind = column.height;
                    // **And where there is no ground it stops as well.**
                    // A cave that reaches the surface takes the top
                    // block of the column away (see `fill_column`), and
                    // the height this reads is the terrain's, not the
                    // world's -- so the trunk was laid across the mouth
                    // of the hole with nothing under it. Measured over
                    // 2,300 chunks it was 85 cells of floating timber
                    // against 1,831 lying on anything, which is one
                    // fallen tree in twenty. `place_trees` has asked
                    // this question since it was written; this did not.
                    // Both the top block and the one under it: a cave
                    // that comes up to the surface can take either
                    // (`fill_column` asks about both), and a trunk laid
                    // over a hole one block down is still a trunk in the
                    // air -- two cells of it, after the relief was made
                    // taller and more caves broke out on the slopes.
                    let (gx_here, gz_here) = (origin_x + lx + dx, origin_z + lz + dz);
                    if self.is_cave(gx_here, column.height, gz_here)
                        || self.is_cave(gx_here, column.height - 1, gz_here)
                    {
                        break;
                    }
                    if in_a_pool {
                        // The whole run in the same pool, at one level, and
                        // laid only into its water: the bed of a pool is
                        // flat, and a log half on the bank would hold water
                        // on one side of its end and air on the other.
                        if column.water != water {
                            break;
                        }
                        match read_block(blocks, lx + dx, column.height + 1, lz + dz) {
                            Some(cell) if !crate::held::is_plain_water(cell) => break,
                            Some(_) => put_block(blocks, lx + dx, column.height + 1, lz + dz, trunk, true),
                            None => {}
                        }
                    } else {
                        put_block(blocks, lx + dx, column.height + 1, lz + dz, trunk, false);
                    }

                    // **A shelf of tinder fungus on the dead wood.**
                    // Rolled per cell rather than per trunk, off a
                    // different salt, so a long log carries two or
                    // three and a short one often carries none -- which
                    // is what a rotting trunk actually looks like, and
                    // it means a player who finds one deadfall has not
                    // automatically found the fungus.
                    //
                    // A quarter of the cells in the cold and wet woods,
                    // an eighth elsewhere: amadou wants damp shade, and
                    // the bog and the dead forest are the two places
                    // the player will be looking for it, because they
                    // are the two with no grass to make a torch out of.
                    // See `types::BLOCK_BRACKET_FUNGUS`.
                    //
                    // **The trunk is read back rather than assumed.**
                    // `put_block` above writes only into air, so a cell
                    // a tree or a boulder already owns keeps what it
                    // had -- and a fungus laid on top of that would be
                    // growing on leaves, or on nothing. The lookup is
                    // the same array, so it costs an index.
                    // **This trunk exactly, axis and all.** The test was
                    // `block_kind(b) == BLOCK_LOG`, which a *standing*
                    // tree's foot also answers yes to: where a tree had
                    // already taken the cell the deadfall wanted, this
                    // pass went on to decorate the living tree as though
                    // it were the log it failed to lay. It cost a bracket
                    // on a growing trunk, harmlessly, until the litter
                    // below started taking the turf off the ground under
                    // it -- and then `trees_stand_on_grass_and_nothing_
                    // else` reported oaks growing out of bare earth.
                    // `put_block` writes this id or nothing, so this is
                    // the one question that cannot be wrong.
                    let laid = read_block(blocks, lx + dx, column.height + 1, lz + dz) == Some(trunk);
                    // **Never through a tree**: `put_block` leaves a cell a
                    // trunk already stands in, and a hollow run that went on
                    // past it would be two hollow logs with a living oak
                    // between them. The sound deadfall has always carried on;
                    // a short tube cannot.
                    if hollow && !laid && read_block(blocks, lx + dx, column.height + 1, lz + dz).is_some() {
                        break;
                    }
                    // **The turf under a trunk is dead turf.** A log that
                    // has lain long enough to be pulled apart by hand has
                    // been lying long enough to kill the grass under it,
                    // and bare earth is also the one ground a fungus will
                    // stand on (`types::can_grow_on`) -- so this is both
                    // the picture and the reason the mushrooms below have
                    // anywhere to grow. Only turf is taken: sand, gravel
                    // and stone are not something a log kills.
                    if laid && !in_a_pool && block_kind(column.surface.top) == BLOCK_GRASS {
                        put_block(blocks, lx + dx, column.height, lz + dz, BLOCK_DIRT, true);
                    }
                    let damp = matches!(biome, Biome::Bog | Biome::DeadForest | Biome::Taiga);
                    let on = if damp { 4 } else { 8 };
                    // Not on a hollow log: a bracket is held by the bark of a
                    // log cube beside it (`support_at`), and the tube's side
                    // is three sixteenths of punk.
                    if laid
                        && !hollow
                        && hash2(self.wrap_x(gx + dx), gz + dz, self.seed.wrapping_add(0xF0AD))
                            .is_multiple_of(on)
                    {
                        // **Out of the flank of the log, not on top of
                        // it.** A bracket is a fruiting body pushing
                        // through bark sideways, with its pores facing
                        // down; one standing on the log's upper face is
                        // a mushroom somebody balanced there. The cell
                        // it goes in is beside the trunk, and the
                        // facing is the one whose `support_at` points
                        // back at the wood -- asked rather than worked
                        // out here, so the model, the support rule and
                        // this pass cannot drift apart.
                        attach_bracket(blocks, lx + dx, column.height + 1, lz + dz);
                    }

                    // **What came down with it, lying beside it.** "палки
                    // логично лежат под деревьями и у поваленных стволов":
                    // a tree that fell shed its crown where it landed, so
                    // the ground along a fallen trunk is where the sticks
                    // are -- and a player who has found the trunk has
                    // found the firewood too, which is what makes walking
                    // to one worth the walk.
                    //
                    // Rolled per flank cell off its own salt, as the
                    // bracket is, so a long trunk carries a scatter and a
                    // short one may carry none; and rolled from the
                    // **column cache** rather than from the block array,
                    // because a flank cell one side of a chunk border is
                    // outside the array of the chunk the trunk is rooted
                    // in. The cache reaches a feature margin past the
                    // border (`FEATURE_MARGIN`), so both chunks decide the
                    // same cell the same way and each writes the part that
                    // is its own -- the contract `place_trees` describes.
                    //
                    // A mushroom instead of a stick on one roll in four,
                    // and only on the earth the turf was taken off: the
                    // shaded, rotting side of a fallen trunk is exactly
                    // where a fungus stands, and it is the cheapest way to
                    // say "this has been here a while" that does not cost
                    // a new block.
                    // Across the run, not along it: the two cells the
                    // trunk's flanks face.
                    let (px, pz) = if along_x { (0, 1) } else { (1, 0) };
                    for side in [1, -1] {
                        let (fx, fz) = (dx + px * side, dz + pz * side);
                        let flank = columns.at(lx + fx, lz + fz);
                        let litter = hash2(self.wrap_x(gx + fx), gz + fz, self.seed.wrapping_add(0x571CFA11));
                        if !laid || !litter.is_multiple_of(3) {
                            continue;
                        }
                        // Beside the log rather than below a step of it,
                        // out of the water, and on ground a cave has not
                        // taken -- the trunk's own three questions.
                        if (flank.height - column.height).abs() > 1
                            || flank.height < flank.water
                            || self.is_cave(origin_x + lx + fx, flank.height, origin_z + lz + fz)
                        {
                            continue;
                        }
                        // **Only into a cell that is free, and the check
                        // is what keeps the turf under a tree.** Taking
                        // the grass off this column is an *overwrite*, so
                        // unlike everything else in this pass it does not
                        // stop at what is already standing here -- and a
                        // trunk rooted in the next column over has its
                        // foot exactly here. `trees_stand_on_grass_and_
                        // nothing_else` caught it the first time this ran:
                        // a wood full of oaks growing out of bare earth.
                        //
                        // `read_block` answering `None` is a cell outside
                        // this chunk, and refusing there costs nothing:
                        // `put_block` would drop the write anyway, and the
                        // chunk that owns the cell runs this same roll
                        // from its own copy of the trunk.
                        if read_block(blocks, lx + fx, flank.height + 1, lz + fz) != Some(BLOCK_AIR)
                        {
                            continue;
                        }
                        let earth = block_kind(flank.surface.top) == BLOCK_GRASS
                            || block_kind(flank.surface.top) == BLOCK_DIRT;
                        // Not gated on `damp`, where the bracket is: the
                        // bracket is amadou and wants the cold wet woods,
                        // a mushroom at the foot of a rotting log is what
                        // every wood in the world looks like.
                        let shroom = earth && (litter >> 8).is_multiple_of(4);
                        if shroom {
                            put_block(blocks, lx + fx, flank.height, lz + fz, BLOCK_DIRT, true);
                            put_block(
                                blocks,
                                lx + fx,
                                flank.height + 1,
                                lz + fz,
                                crate::types::BLOCK_MUSHROOM,
                                false,
                            );
                        } else if crate::types::can_grow_on(BLOCK_STICK, flank.surface.top) {
                            put_block(blocks, lx + fx, flank.height + 1, lz + fz, BLOCK_STICK, false);
                        }
                    }
                }
            }
        }
    }

    /// Whether a column is the kind of ground a boulder ends up on: a
    /// bank steeper than the angle of repose, or the flat ground under
    /// a bench face. Nothing that is under water or on the beach.
    ///
    /// Both are places rock *arrives* rather than places it is: a
    /// boulder on a slope is one that has not finished rolling, and one
    /// at the foot of a cliff is one that has. A boulder in the middle
    /// of a meadow is neither, and it is the first thing a player would
    /// ask about -- so the test that guards this is named for it.
    /// One boulder root in this many columns of [`Self::boulder_ground`]:
    /// `BOULDER_SPACING`, or `PLANET_BOULDER_SPACING` on a planet.
    fn boulder_spacing(&self) -> u32 {
        if self.fewer_stones() {
            PLANET_BOULDER_SPACING
        } else {
            BOULDER_SPACING
        }
    }

    /// Whether a planet lays its stones the sparer way: true on a planet
    /// unless **`PRIMITIVE_PLANET_STONES=0`** -- the "before" of a picture
    /// in the same binary, read once a process. Never on a plane, which grows
    /// its new chunks as it grew its old ones.
    pub(super) fn fewer_stones(&self) -> bool {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        self.lap.is_some() && *ON.get_or_init(|| !std::env::var("PRIMITIVE_PLANET_STONES").is_ok_and(|v| v.trim() == "0"))
    }

    /// [`Self::boulder_ground`], as a planet asks it: **in open country only
    /// under a cliff** ("на равнинах иногда слишком много камней в виде
    /// блоков"). A plain's every rise of the grain is a bank by the slope's
    /// measure, and so a meadow or a steppe was strewn with clusters of rock
    /// a few dozen blocks apart -- on ground that had no face to shed them.
    /// Under a real face a boulder still lies, and on the banks of hill,
    /// wood and mountain country, where there is rock above to fall.
    fn boulder_ground_here(&self, columns: &ColumnCache, lx: i32, lz: i32) -> bool {
        if !Self::boulder_ground(columns, lx, lz) {
            return false;
        }
        if !self.fewer_stones() {
            return true;
        }
        let column = columns.at(lx, lz);
        let open = matches!(column.biome, Biome::Plains | Biome::Steppe | Biome::Savanna | Biome::Desert | Biome::Tundra);
        !open
            || [(2, 0), (-2, 0), (0, 2), (0, -2)]
                .iter()
                .any(|&(dx, dz)| columns.at(lx + dx, lz + dz).height - column.height >= CLIFF_STEP)
    }

    fn boulder_ground(columns: &ColumnCache, lx: i32, lz: i32) -> bool {
        let column = columns.at(lx, lz);
        if column.height <= SEA_LEVEL + 2 || column.height < column.water {
            return false;
        }
        column.slope >= BANK_SLOPE
            || [(2, 0), (-2, 0), (0, 2), (0, -2)]
                .iter()
                .any(|&(dx, dz)| columns.at(lx + dx, lz + dz).height - column.height >= CLIFF_STEP)
    }

    /// What a sea-floor column is made of, once the depth has had its say.
    ///
    /// **`surface_for` gives three bands** -- sand in the surf, silt over the
    /// shelf, rock past the shelf break -- and a sea bed that is exactly
    /// those three is a sea bed a swimmer reads in one look and never looks
    /// at again. This breaks each band into patches off one flat field (the
    /// strata field, at an offset of its own, so the patches under the sea
    /// do not trace the bogs above it):
    ///
    /// * the surf keeps its sand, with shingle where the field is low;
    /// * the shelf is silt, with **sand bars** where the field is low and
    ///   **bare rock** where it is high -- an outcrop is where the current
    ///   scours the shelf down to the bed;
    /// * the deep floor is rock, with sand collected in its hollows and a
    ///   gravel pavement where the field is high.
    ///
    /// One sample per sea column, and only for sea columns. Clay and gravel
    /// from the deposit field still come after this in the column tile, so a
    /// clay bay stays a clay bay.
    ///
    /// **Ridges and trenches were considered and are not here.** They would
    /// be a change to `height_at`, which the rivers, the lakes, the spawn
    /// search, the cave seal and the ocean-shape tests all read; a trench cut
    /// into the abyssal plain deep enough to read from the surface is a hole
    /// down toward the bedrock the seal is sized against. The floor's
    /// *material* can vary for the cost of a noise sample and nothing else.
    fn seabed_surface(&self, gx: i32, gz: i32, depth: i32, surface: Surface) -> Surface {
        let bed = self.fbm(&self.strata_noise, gx as f64 + 5021.0, gz as f64 - 3389.0, 0.035, 2);
        let rock = Surface { top: BLOCK_STONE, filler: BLOCK_STONE, soil: 0 };
        let sand = Surface { top: BLOCK_SAND, filler: BLOCK_SAND, soil: 3 };
        let gravel = Surface { top: BLOCK_GRAVEL, filler: BLOCK_SAND, soil: 2 };
        if depth <= 3 {
            if bed < -0.38 { gravel } else { surface }
        } else if depth <= 10 {
            if bed > 0.36 {
                rock
            } else if bed < -0.22 {
                sand
            } else {
                surface
            }
        } else if bed < -0.25 {
            Surface { soil: 2, ..sand }
        } else if bed > 0.4 {
            Surface { filler: BLOCK_STONE, soil: 1, ..gravel }
        } else {
            surface
        }
    }

    /// How warm the sea is at the four corners of a chunk, west-north,
    /// east-north, west-south, east-south. See `sea_warmth`.
    fn sea_warmth_corners(&self, origin_x: i32, origin_z: i32) -> [f64; 4] {
        let side = CHUNK_SIZE_X as i32;
        [
            self.temperature(origin_x, origin_z),
            self.temperature(origin_x + side, origin_z),
            self.temperature(origin_x, origin_z + side),
            self.temperature(origin_x + side, origin_z + side),
        ]
    }

    /// Is there a boulder on the sea bed at this column, and how tall?
    ///
    /// **One in each cell of `SEA_BOULDER_GRID`, at most, and always inside
    /// its own cell.** A cross of five columns, the middle two high and the
    /// corners filled on half of them, jittered to anywhere it fits in the
    /// cell -- so the decision for a column needs only its own cell's hash,
    /// and a boulder that a chunk border runs through is decided identically
    /// from both chunks. That is the whole seam argument, and it is why this
    /// does not reuse `place_boulders`, whose clusters reach over a border
    /// and have to be rooted in the column cache's margin.
    ///
    /// Not in the surf: a boulder three blocks down is a rock a swimmer
    /// stands on to breathe, which is a thing to build, not to find.
    /// The sea boulders' grid: `SEA_BOULDER_GRID`, or eight on a planet,
    /// whose lap nine does not divide (`planet::LAP_UNIT`).
    fn sea_boulder_grid(&self) -> i32 {
        match self.lap {
            Some(_) => planet::PLANET_SEA_BOULDER_GRID,
            None => SEA_BOULDER_GRID,
        }
    }

    fn sea_boulder(&self, gx: i32, gz: i32, depth: i32) -> Option<i32> {
        if depth < 4 {
            return None;
        }
        let grid = self.sea_boulder_grid();
        let (cx, cz) = (gx.div_euclid(grid), gz.div_euclid(grid));
        let h = hash2(self.wrap_cell(cx, grid), cz, self.seed.wrapping_add(0x0B0B_05EA));
        if !h.is_multiple_of(4) {
            return None;
        }
        let span = (grid - 2) as u32;
        let bx = cx * grid + 1 + ((h >> 4) % span) as i32;
        let bz = cz * grid + 1 + ((h >> 11) % span) as i32;
        let (dx, dz) = (gx - bx, gz - bz);
        if dx.abs() > 1 || dz.abs() > 1 {
            return None;
        }
        let corner = dx != 0 && dz != 0;
        if corner && (h >> 18) & 1 == 0 {
            return None;
        }
        let tall = if corner { 1 } else if dx == 0 && dz == 0 { 3 } else { 2 };
        Some(tall.min(depth - 2))
    }

    /// **What grows on the sea floor, and the stones lying on it.**
    ///
    /// One pass over the chunk's own sea columns, each decided by itself --
    /// warmth, depth, what it is floored with, a hash, and at most one slow
    /// field -- in the order the rarest thing wins:
    ///
    /// 1. **A boulder** (`sea_boulder`).
    /// 2. **A reef**, in water warmer than `REEF_WARMTH` and inside
    ///    `REEF_DEPTHS`, where a patch field says so: a mound of one to
    ///    three coral blocks, brain or fire in clumps a few blocks across,
    ///    and often a sea fan or staghorn on top of it.
    /// 3. **Kelp**, in cool and temperate water deep enough to stand a stem
    ///    in, as forests off a second field: a column from the floor to a
    ///    block short of the surface or `KELP_TALLEST`, whichever is lower.
    /// 4. **Seagrass**, in shallow sand and silt in anything but cold water,
    ///    as meadows.
    /// 5. **A shell**, now and then, on sand or shingle.
    ///
    /// **No sand waves any more.** There were ridges of sand a block high
    /// every five blocks, broken up by a hash so they would read as the sea's
    /// doing -- and a block is a metre. Ripples on a real sea floor are a
    /// hand's height; at a metre, cut into pieces, they were lumps of sand
    /// scattered over every sandy shallow ("под водой генерируются какие то
    /// прыщи из песка"). A ripple a voxel can draw is not a ripple.
    ///
    /// **The warmth is the chunk's four corners, interpolated**, rather than a
    /// temperature sample per column. The field is kilometres across, so the
    /// error is nothing a diver could feel, and four samples a chunk against
    /// two hundred and fifty-six is most of what this pass would otherwise
    /// cost. It is still seamless: the corners a border shares are the same
    /// two numbers from either side, and the interpolation along the border
    /// uses only those two.
    ///
    /// **Everything is written into water cells and nothing else**, and only
    /// under the surface cell: a plant in the top cell of the sea stands up
    /// through the waterline, which the mesher draws as a plant in the air.
    fn place_seabed(
        &self,
        blocks: &mut [crate::types::BlockId],
        origin_x: i32,
        origin_z: i32,
        columns: &ColumnCache,
    ) {
        use crate::types::{
            can_grow_on, BLOCK_BRAIN_CORAL, BLOCK_FIRE_CORAL, BLOCK_KELP, BLOCK_KELP_TOP,
            BLOCK_SEAGRASS, BLOCK_SEA_FAN, BLOCK_SHELL, BLOCK_STAGHORN_CORAL,
        };
        let mut corners: Option<[f64; 4]> = None;
        for lz in 0..CHUNK_SIZE_Z as i32 {
            for lx in 0..CHUNK_SIZE_X as i32 {
                let column = columns.at(lx, lz);
                // The sea, and deep enough that a cell of it lies between
                // the floor and the surface.
                if column.biome != Biome::Ocean || column.water != SEA_LEVEL || column.height >= SEA_LEVEL - 1 {
                    continue;
                }
                let floor = column.height;
                let depth = SEA_LEVEL - floor;
                let at = |y: i32| Chunk::index(lx as usize, y as usize, lz as usize);
                if blocks[at(floor + 1)] != BLOCK_WATER {
                    continue;
                }
                let (gx, gz) = (origin_x + lx, origin_z + lz);
                let ground = blocks[at(floor)];

                if let Some(tall) = self.sea_boulder(gx, gz, depth) {
                    // Granite stands whole; any other rock lies as its own
                    // cobble (`ground::rubble_of`), plain stone as cobblestone.
                    let stone = if column.rock == BLOCK_GRANITE {
                        BLOCK_GRANITE
                    } else {
                        crate::ground::rubble_of(column.rock, crate::ground::Form::Cobble)
                    };
                    for y in floor + 1..=floor + tall {
                        blocks[at(y)] = stone;
                    }
                    continue;
                }

                let warmth = sea_warmth(*corners.get_or_insert_with(|| self.sea_warmth_corners(origin_x, origin_z)), lx, lz);
                let roll = hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0x5EA_BED));

                // **Patches, not a floor.** At a threshold of 0.08 a fifth
                // of every tropical sea column was reef (measured over seed
                // 1337 by `what_the_sea_floor_is_made_of`), which is a
                // coral pavement to the horizon; a reef is somewhere a
                // swimmer finds, with sand between it and the next one.
                if warmth >= REEF_WARMTH
                    && REEF_DEPTHS.contains(&depth)
                    && self.fbm(&self.deposit_noise, gx as f64 + 911.0, gz as f64 - 4271.0, 0.045, 2) > 0.2
                {
                    // Lumpy on purpose: a reef is a thousand colonies, not a
                    // slab, and a column a block higher than its neighbour is
                    // where a fish hides.
                    let top = (floor + 1 + (roll % 3) as i32).min(SEA_LEVEL - 2);
                    let colony = hash2(self.wrap_x(gx).div_euclid(4), gz.div_euclid(4), self.seed.wrapping_add(0xC0A1));
                    let stone = if colony.is_multiple_of(3) { BLOCK_FIRE_CORAL } else { BLOCK_BRAIN_CORAL };
                    for y in floor + 1..=top {
                        blocks[at(y)] = stone;
                    }
                    // Only on the mound: a crown over a column that got no
                    // coral would be a fan standing on sand.
                    if top > floor && top < SEA_LEVEL - 1 && blocks[at(top + 1)] == BLOCK_WATER {
                        match (roll >> 8) % 6 {
                            0 | 1 => blocks[at(top + 1)] = BLOCK_STAGHORN_CORAL,
                            2 | 3 => blocks[at(top + 1)] = BLOCK_SEA_FAN,
                            _ => {}
                        }
                    }
                    continue;
                }

                if (KELP_COLDEST..KELP_WARMEST).contains(&warmth)
                    && KELP_DEPTHS.contains(&depth)
                    && can_grow_on(BLOCK_KELP, ground)
                    // Fourteen in a hundred inside a forest. At forty-two a
                    // swimmer's view in one was a wall of stems with no water
                    // between them; a forest is something you swim *through*,
                    // with lanes in it. Twenty-eight was still the wall: in
                    // front of the sea-floor tool's swimmer, thirteen columns
                    // by seventeen held sixty-five stems twelve tall -- 778
                    // cells of kelp, a cross in each -- and a ray met a stem
                    // every few blocks, well inside the eighteen the water's
                    // fog reaches. At fourteen the gap between stems is about
                    // as long as the fog, so what is past the nearest ribbons
                    // is water.
                    && roll % 100 < 14
                    && self.fbm(&self.deposit_noise, gx as f64 - 2203.0, gz as f64 + 1777.0, 0.028, 2) > 0.02
                {
                    // A block of open water over the top, always.
                    let tallest = (depth - 1).min(KELP_TALLEST);
                    let stem = (tallest - ((roll >> 8) % 5) as i32).max(2).min(tallest);
                    for y in floor + 1..floor + stem {
                        blocks[at(y)] = BLOCK_KELP;
                    }
                    blocks[at(floor + stem)] = BLOCK_KELP_TOP;
                    continue;
                }

                if warmth >= SEAGRASS_COLDEST
                    && SEAGRASS_DEPTHS.contains(&depth)
                    && can_grow_on(BLOCK_SEAGRASS, ground)
                    && roll % 100 < 55
                    && self.fbm(&self.strata_noise, gx as f64 + 331.0, gz as f64 + 7717.0, 0.05, 1) > -0.05
                {
                    blocks[at(floor + 1)] = BLOCK_SEAGRASS;
                    continue;
                }

                // **The tidal shallows: the mussel beds, and the starfish
                // that keep them down.** See `crate::shore` for the whole
                // mechanic; what is decided here is only *where*.
                //
                // **Two fields rather than one roll**, because a mussel bed
                // that came up one column at a time would be scattered
                // mussels and not a bed: what a player has to be able to see
                // from the dune is a patch of rock that is worth wading to,
                // and a patch is a slow field. The starfish have a field of
                // their own, at a different offset and a shorter wavelength,
                // and **it is subtracted from the mussels'** -- so the
                // sentence "a shore with starfish on it yields fewer
                // mussels" is true of the world as it is generated and not
                // only of how fast a picked bed comes back
                // (`shore::starfish_stall`). A player who has noticed that
                // has learned which headland to walk to.
                if MUSSEL_DEPTHS.contains(&depth) {
                    let stars = self.fbm(&self.deposit_noise, gx as f64 - 6101.0, gz as f64 + 3313.0, 0.075, 2);
                    if stars > 0.22 && roll % 9 == 3 {
                        blocks[at(floor + 1)] = crate::types::BLOCK_STARFISH;
                        continue;
                    }
                    let bed = self.fbm(&self.strata_noise, gx as f64 + 5147.0, gz as f64 - 919.0, 0.05, 2);
                    if bed > 0.10 + 0.5 * stars.max(0.0) && roll % 100 < 55 {
                        // **The floor cell itself, not the water over it.** A
                        // bed *is* the rock (`types::BLOCK_MUSSEL_BED`), so
                        // what goes down is the sea bed with a different top
                        // and the water above it is left alone. The floor of
                        // a shallow bay is mostly sand, and this is what
                        // makes the rocky patches: a bed is a stone in the
                        // shingle with mussels on it, and the sand a yard
                        // away has none -- which is how walking the headland
                        // looking for them became the way a player finds
                        // mussels at all.
                        //
                        // Three on some rocks and four on others, off a bit
                        // of the same hash: a coast where every bed held
                        // exactly four would read as a tiling.
                        let on = crate::shore::BED_FULL - ((roll >> 16) % 2) as u8;
                        blocks[at(floor)] = crate::shore::bed_holding(on);
                        continue;
                    }
                }
                // ...and a starfish is on the sea floor as well as in the
                // shallows -- rarer out there, and there is no bed for it to
                // be doing anything to. It is the thing that makes a swimmer
                // look down.
                if matches!(ground, BLOCK_SAND | BLOCK_GRAVEL) && depth <= 12 && roll % 149 == 17 {
                    blocks[at(floor + 1)] = crate::types::BLOCK_STARFISH;
                    continue;
                }
                if matches!(ground, BLOCK_SAND | BLOCK_GRAVEL) && depth <= 10 && roll % 37 == 5 {
                    blocks[at(floor + 1)] = BLOCK_SHELL;
                }
            }
        }
    }

    /// Boulders: clusters of two to five solid blocks of rock sitting on
    /// the surface, on the ground `boulder_ground` describes.
    ///
    /// Solid blocks rather than another flat item, and that is the point
    /// of them: a pebble is something you pick up and a boulder is
    /// something you walk around, climb, or shelter behind, and a
    /// hillside with a few of them has *cover* in a way a smooth one
    /// does not. Granite where the column's rock is granite -- high
    /// country sheds its own stone -- and cobble everywhere else, which
    /// is the same block a bared slope wears and so reads as the slope
    /// having come apart.
    ///
    /// Rooted up to `BOULDER_REACH` outside the chunk, like a tree, so a
    /// cluster on a border is the same cluster from both sides. Written
    /// only into air: after the trees, so a boulder never replaces the
    /// foot of a trunk and leaves the tree hanging; before the ground
    /// cover, which sees the boulder and leaves the cell alone.
    fn place_boulders(
        &self,
        blocks: &mut [crate::types::BlockId],
        origin_x: i32,
        origin_z: i32,
        columns: &ColumnCache,
    ) {
        /// The eight neighbours, in a ring, so walking it with a stride
        /// of three visits scattered cells rather than one side.
        const AROUND: [(i32, i32); 8] =
            [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)];
        for lz in -BOULDER_REACH..CHUNK_SIZE_Z as i32 + BOULDER_REACH {
            for lx in -BOULDER_REACH..CHUNK_SIZE_X as i32 + BOULDER_REACH {
                let (gx, gz) = (origin_x + lx, origin_z + lz);
                let roll = hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0xB01D));
                // The hash before the ground test: the test reads five
                // columns, and one column in thirty-four is the only one
                // that needs them.
                let on_shore = roll.is_multiple_of(SHORE_BOULDER_SPACING) && {
                    let column = columns.at(lx, lz);
                    column.rocky_shore && column.height >= column.water
                };
                // **An erratic** (`glacial::erratic_here`): granite the ice
                // carried out onto the plain, lying on whatever the plain is
                // -- a boulder in the middle of a meadow, which everywhere
                // else is the one thing a boulder must not be, and here is
                // the sign of where the ice has been.
                let erratic = !on_shore && self.erratic_here(gx, gz) && {
                    let column = columns.at(lx, lz);
                    column.height > SEA_LEVEL + 2 && column.height >= column.water && column.slope < BANK_SLOPE
                };
                if !on_shore && !erratic && (!roll.is_multiple_of(self.boulder_spacing()) || !self.boulder_ground_here(columns, lx, lz)) {
                    continue;
                }
                let root = columns.at(lx, lz);
                let stone = if erratic || root.rock == BLOCK_GRANITE {
                    BLOCK_GRANITE
                } else {
                    crate::ground::rubble_of(root.rock, crate::ground::Form::Cobble)
                };
                // A boulder in a wet country wears moss, one in two.
                let stone = if root.biome.grows_moss() && (roll >> 24) & 1 == 0 && ground_on() {
                    crate::ground::with_moss(stone)
                } else {
                    stone
                };
                let count = 2 + ((roll >> 8) % 4) as usize;
                let turn = ((roll >> 16) % 8) as usize;
                let mut cells = vec![(0, 0)];
                cells.extend((0..count - 1).map(|i| AROUND[(turn + i * 3) % 8]));
                for (dx, dz) in cells {
                    let column = columns.at(lx + dx, lz + dz);
                    // A boulder sits on the ground. Where the ground is
                    // not level with the root's it stops, like a fallen
                    // trunk, so a cluster never hangs off a step -- and
                    // where a cave has opened the column there is no
                    // ground, so it stops there too.
                    if (column.height - root.height).abs() > 1 || column.height < column.water {
                        continue;
                    }
                    if self.is_cave(gx + dx, column.height, gz + dz) {
                        continue;
                    }
                    // Structures have already edited this chunk. A dry
                    // column in the terrain cache need not still be there.
                    if self.edition >= Edition::Globe && !read_block(blocks, lx + dx, column.height, lz + dz).is_some_and(crate::types::has_full_top) {
                        continue;
                    }
                    put_block(blocks, lx + dx, column.height + 1, lz + dz, stone, false);
                    // An erratic stands a head high at its middle: a block the
                    // size of a hut, not a stone in the grass.
                    if erratic && (dx, dz) == (0, 0) {
                        put_block(blocks, lx, column.height + 2, lz, stone, false);
                    }
                }
            }
        }
        // ...and the stones a rapid breaks on, which are boulders in water.
        // Here rather than as a pass of their own so the pass timings
        // (`which_pass_the_time_goes_to`) see what they cost.
        self.place_rapid_stones(blocks, origin_x, origin_z, columns);
    }

    /// Whether a tree is rooted at this exact column.
    ///
    /// A hash rather than a noise field, so neighbouring trees do not
    /// clump into one solid block of forest -- but the *rate* comes from
    /// the biome, which is smooth, so forests and clearings are still
    /// regions rather than uniform scatter.
    fn tree_at(&self, gx: i32, gz: i32, biome: Biome) -> bool {
        let Some(spacing) = biome.tree_spacing() else {
            return false;
        };
        // Nothing roots in a sand sea (`planet::SAND_BARE`). Asked of a
        // desert only, which a plane's desert answers with nought.
        if biome == Biome::Desert && self.sand_sea(gx, gz) > planet::SAND_BARE {
            return false;
        }
        // **A savanna's trees stand in groves, with open grass between
        // them.** One acacia every two hundred and forty columns, spread
        // by a hash, is an even scatter -- and an even scatter of trees
        // from any height is a thin wood, which is what the player saw:
        // "a recoloured forest". Real savanna is grass to the horizon with
        // stands of trees in it. So the rate follows a slow field: dense
        // inside a grove, a lone tree now and then outside one.
        let spacing = if biome == Biome::Savanna {
            if self.savanna_grove(gx, gz) {
                SAVANNA_GROVE_SPACING
            } else {
                SAVANNA_OPEN_SPACING
            }
        } else if biome == Biome::Hills && self.savanna_grove(gx, gz) {
            // The same grove field: groves in the downs lie where the
            // savanna's would, which no player standing in either can see.
            HILL_GROVE_SPACING
        } else if self.lap.is_some() {
            // **A planet's open country is open**, and its firs are rooted
            // closer for the room `fir_crowded` takes from them. A planet
            // only: every older world's new chunks have to grow the trees its
            // old ones grew (`an_old_worlds_new_chunks_are_the_old_generators_to_the_block`),
            // or a wood stops at a straight line where the explored country
            // ends.
            match biome {
                // Open meadow grows nothing; parkland a lone tree. See
                // `PLAINS_PARKLAND_SPACING`.
                Biome::Plains if !self.parkland(gx, gz) => return false,
                Biome::Plains => PLAINS_PARKLAND_SPACING,
                // **No tree at all.** A lone tree every eleven hundred columns
                // was meant to be something to steer by, and over a steppe
                // seen from a rise it was a scatter all the same -- the
                // owner's "лес везде". The steppe is dry grass to the horizon;
                // the timber in it is a river's line of willows, which is not
                // this pass's.
                Biome::Steppe => return false,
                Biome::Taiga => PLANET_TAIGA_SPACING,
                _ => spacing,
            }
        } else {
            spacing
        };
        hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0x7EE5)).is_multiple_of(spacing.max(4))
    }

    /// Whether a savanna column is inside a grove of acacias. See
    /// `tree_at`. Off the deposit field at its own offset, for the reason
    /// `fertility_at` gives: a slow patchy field of this scale already
    /// exists, and a new noise generator for one question is a cost with no
    /// answer.
    fn savanna_grove(&self, gx: i32, gz: i32) -> bool {
        self.fbm(&self.deposit_noise, gx as f64 - 7331.0, gz as f64 + 2213.0, 0.012, 2) > SAVANNA_GROVE_THRESHOLD
    }

    /// Whether a meadow column is in parkland, where lone trees stand, rather
    /// than open meadow, where none does. See `PLAINS_PARKLAND_SPACING`.
    ///
    /// Off the deposit field once more, at its own offset and a third of the
    /// grove field's pace, so a parkland is a few hundred blocks across -- a
    /// stretch of country walked into and out of, not a speckle -- and its
    /// edges lie nowhere near the savanna's groves.
    pub(super) fn parkland(&self, gx: i32, gz: i32) -> bool {
        self.fbm(&self.deposit_noise, gx as f64 + 4_441.0, gz as f64 - 9_137.0, 0.004, 2) > PLAINS_PARKLAND_THRESHOLD
    }

    /// Whether a fir rooted here stands too close to another to grow: a root
    /// of the same wood in a column touching this one, earlier in a fixed
    /// order.
    ///
    /// **"У ёлки листья странно лежат и с ветками проблема."** Firs were
    /// rooted by a hash at one in eighteen columns with nothing keeping them
    /// apart, so more than a third of them had another trunk touching it -- the owner's
    /// fir was three trunks a block apart under one crown, each one's rings
    /// laid into the air the others left, each one's trunk standing up through
    /// the others' needles. From any side that was a wall of bark two blocks
    /// wide with shelves of needles at three phases behind it, and no fir in
    /// it. The one later in the order gives way, and its root is asked of
    /// nothing else.
    ///
    /// **One column, not the two a lowest ring reaches.** Two clear columns
    /// were tried on paper: the rule can then keep at most one root in
    /// thirty-four whatever the spacing, which is a birch wood's light and
    /// not a taiga's dark (`CLOSED_WOOD`). With one, two firs stand a gap
    /// apart at the closest and their lower rings interlock, which is what a
    /// close stand of spruce does; a trunk in another's crown at two columns
    /// is a neighbour's, not a tangle.
    ///
    /// **The order is the position, not the hash**, so each pair is settled
    /// one way without asking whether the neighbour itself gave way -- which
    /// would be a question about *its* neighbours, and theirs, with no end.
    /// It thins a little more than it has to -- a third of the roots at the
    /// taiga's rate -- and a planet's taiga is rooted closer to pay for it
    /// (`PLANET_TAIGA_SPACING`).
    fn fir_crowded(&self, gx: i32, gz: i32, biome: Biome) -> bool {
        (-FIR_CLEARANCE..=0).any(|dz| {
            (-FIR_CLEARANCE..=FIR_CLEARANCE)
                .filter(|&dx| dz < 0 || dx < 0)
                .any(|dx| self.tree_at(gx + dx, gz + dz, biome))
        })
    }

    /// Whether the tree rooted at this column bears apples: one in the
    /// biome's `fruit_share`, on a salt of its own. Only ever asked of a column
    /// that grows a tree. See `place_trees`.
    fn apple_tree_at(&self, gx: i32, gz: i32, biome: Biome) -> bool {
        biome
            .fruit_share()
            .is_some_and(|share| hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0xA9971)).is_multiple_of(share))
    }

    /// Whether the tree rooted at this column is an old one.
    ///
    /// Only ever asked of a column that already grows a tree, which is
    /// what makes an old tree a tree that *got* old rather than a
    /// second kind of thing planted on its own schedule: it stands
    /// where the wood put a tree, at the wood's own spacing, and the
    /// clearing round it is the clearing that was there anyway.
    ///
    /// Its own salt, unrelated to the one `tree_at` uses, because two
    /// rolls off the same hash would correlate -- every old tree in the
    /// world would be the first tree of some fixed pattern, and a
    /// player who noticed would be able to predict where the next one
    /// is from where the last one was.
    fn old_tree_at(&self, gx: i32, gz: i32, biome: Biome) -> bool {
        let Some(share) = biome.old_tree_share() else {
            return false;
        };
        // **A baobab stands alone.** Out on open grass a lone tree is a
        // baobab far more often than in a grove, where it would be one
        // trunk among acacias -- the landmark belongs where it can be seen
        // from a long way off.
        let share = if biome == Biome::Savanna && !self.savanna_grove(gx, gz) {
            SAVANNA_LONE_BAOBAB_SHARE
        } else {
            share
        };
        hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0x01D7)).is_multiple_of(share.max(2))
    }

    /// Trees, including the ones rooted outside this chunk.
    ///
    /// **Why the padding matters.** The obvious version only roots a tree
    /// where its whole canopy fits inside the chunk, which keeps
    /// generation local -- and leaves a visible tree-free border two
    /// blocks wide around every chunk. On a 16-wide chunk that is a
    /// quarter of the world, and the grid it produces is obvious from
    /// the air.
    ///
    /// Instead every column within one canopy radius of the chunk is
    /// considered, and whatever lands outside the chunk's own array is
    /// dropped. Each chunk therefore draws the parts of its neighbours'
    /// trees that overhang it, and because the decision comes entirely
    /// from (seed, global position) both chunks independently agree on
    /// where the tree is and what it looks like. Generation stays a pure
    /// function of (seed, pos) -- no ordering, no cross-chunk writes.
    /// **Is this column in a pinewood?** A pine is the taiga's other conifer,
    /// on the drier ground between the fir woods, and a pinewood is tens of
    /// trees across -- a stand, walked into and out of -- so it is a broad,
    /// slow field rather than a roll per tree. Asked only where a tree roots.
    ///
    /// Rejected: *a pine biome*. A biome is a climate, and a pinewood and a
    /// fir wood share theirs; a new biome would be a new line in every table
    /// that is keyed by one.
    fn pine_wood_at(&self, gx: i32, gz: i32) -> bool {
        self.fbm(&self.strata_noise, gx as f64 + 7919.0, gz as f64 - 5171.0, 0.006, 1) > 0.2
    }

    fn place_trees(
        &self,
        blocks: &mut [crate::types::BlockId],
        origin_x: i32,
        origin_z: i32,
        columns: &ColumnCache,
    ) {
        let span_x = CHUNK_SIZE_X as i32;
        let span_z = CHUNK_SIZE_Z as i32;
        // The border is `OLD_TREE_REACH` wide rather than
        // `MAX_CANOPY_RADIUS`, because an old tree is wider than any
        // canopy -- and the ring between the two is walked *only* for
        // old trees. An ordinary tree rooted four blocks outside cannot
        // put a leaf inside however the roll lands, so taking its roll
        // would be a hash computed to be thrown away, on forty per cent
        // more columns than the pass used to touch. Measured over 144
        // chunks with `which_pass_the_time_goes_to`, the wider border
        // costs the tree pass 0.003 ms/chunk against 0.004..0.007 --
        // two thousandths of a millisecond on a chunk that takes one
        // and a third, which is well under the run-to-run spread of the
        // total.
        for lz in -OLD_TREE_REACH..span_z + OLD_TREE_REACH {
            for lx in -OLD_TREE_REACH..span_x + OLD_TREE_REACH {
                let gx = origin_x + lx;
                let gz = origin_z + lz;
                let Column {
                    height: ground,
                    biome,
                    surface,
                    water,
                    ..
                } = columns.at(lx, lz);
                if !self.tree_at(gx, gz, biome) {
                    continue;
                }
                // Nor where its crown could reach a ruin's walls: a tree
                // cut back afterwards is half a tree. See `ruin_claims`.
                if self.ruin_claims(gx, gz) {
                    continue;
                }
                // **An old tree needs four columns of ground, not
                // one.** Its bole is two by two, and an ordinary tree's
                // single "is this rootable" says nothing about the
                // three columns beside it -- a corner over the lip of a
                // bank or over the water at a swamp's edge draws a tree
                // on stilts, which is the single most visible thing a
                // generator can get wrong.
                //
                // **Dead level and the same ground, not merely close
                // to it.** A block of tolerance was tried first and is
                // wrong twice over: a corner one block higher has its
                // own turf replaced by the bole, which leaves a trunk
                // rooted in bare dirt (and fails
                // `trees_stand_on_grass_and_nothing_else`, which is how
                // it was caught); and a corner one lower leaves a
                // cell of daylight under the bole unless the trunk is
                // extended down into it, which is a second special case
                // for a case worth nothing. Level ground is what a
                // wide-boled tree grows on anyway.
                //
                // Where the ground will not take one, the wood grows an
                // ordinary tree there rather than a gap: a hole in a
                // closed canopy is as odd-looking as a floating trunk.
                //
                // Read from the column cache, which every chunk that
                // can see this tree holds the same copy of, so both
                // sides of a border reach the same verdict.
                //
                // **Turf and the savanna's sandy soil are one ground for
                // this.** The rule is there so a bole never stands half on
                // something a tree does not root in; turf and sandy soil
                // are both ground an acacia or a baobab roots in, and
                // neither is replaced by the bole. Asking for the identical
                // block made every edge of a bare patch a refusal, and the
                // savanna -- whose old trees were already rare -- came out
                // with no baobab at all in a hundred and sixty chunks.
                let same_ground = |a: BlockId, b: BlockId| {
                    let soil = |block: BlockId| {
                        matches!(crate::ground::as_common(block), BLOCK_GRASS | crate::types::BLOCK_SANDY_SOIL | crate::types::BLOCK_DRY_TURF)
                    };
                    a == b || (soil(a) && soil(b))
                };
                let old = self.old_tree_at(gx, gz, biome)
                    && [(1, 0), (0, 1), (1, 1)].iter().all(|&(dx, dz)| {
                        let corner = columns.at(lx + dx, lz + dz);
                        corner.height == ground
                            && corner.height >= corner.water
                            && same_ground(corner.surface.top, surface.top)
                            && !self.is_cave(gx + dx, corner.height, gz + dz)
                    });
                // An acacia's plate hangs beside its root rather than over
                // it, so it reaches further than any other canopy -- see
                // `TreeKind::reach`.
                // ...and a branching broadleaf further still, with its
                // limbs -- see `branches::BRANCH_REACH`.
                // An apple tree is a branching broadleaf in any wood (see
                // `APPLE_TRUNK`), a birch wood's too, so it is walked as one.
                let reach = if self.preset.grows_branches()
                    && (biome.tree_kind() == TreeKind::Broadleaf || self.apple_tree_at(gx, gz, biome))
                {
                    branches::BRANCH_REACH
                } else {
                    biome.tree_kind().reach()
                };
                let beyond_a_canopy = lx < -reach
                    || lz < -reach
                    || lx >= span_x + reach
                    || lz >= span_z + reach;
                if beyond_a_canopy && !old {
                    continue;
                }
                // Not under a lake. The sea keeps trees off its floor
                // through the biome -- the ocean grows none -- but a
                // lake bed belongs to the wood around it, and its silt
                // is exactly the dirt a tree roots in.
                if ground < water {
                    continue;
                }
                // Nothing grows on rock, sand or snow, and nothing grows
                // on a column the caves have opened. Both are decided
                // from noise, so this holds for roots in other chunks
                // too -- where we cannot read the block array.
                //
                // Dirt counts as well as grass: a dead forest stands on
                // bare earth, and testing for grass alone left it with
                // no trees at all -- a "forest" of nothing but the odd
                // fallen trunk.
                //
                // The column's own surface rather than its biome's,
                // which is what keeps trees off the rock faces the
                // slope rules now cut through a wood. A tree rooted in
                // a cliff is the most obvious thing in a landscape.
                //
                // Ash counts too, and has to: it lies in a burnt wood,
                // and the burnt trunks standing in it are the whole
                // reason the ash is there.
                //
                // Snow counts for a fir, and only for a fir: the thing
                // a treeline is *made of* is trees standing in snow,
                // and refusing to root one there left the tundra with
                // no trees at all -- which is what it had.
                let kind = biome.tree_kind();
                // Sandy soil too: an acacia on bare savanna earth is what
                // one looks like. See `types::BLOCK_SANDY_SOIL`.
                let rootable = matches!(
                    crate::ground::as_common(surface.top),
                    BLOCK_GRASS | BLOCK_DIRT | BLOCK_ASH | crate::types::BLOCK_SANDY_SOIL | crate::types::BLOCK_DRY_TURF
                )
                    || (kind == TreeKind::Conifer && block_kind(surface.top) == BLOCK_SNOW)
                    // ...and sand for a saxaul, and only for a saxaul: it is
                    // the tree that grows in a dune.
                    || (kind == TreeKind::Saxaul && block_kind(surface.top) == BLOCK_SAND);
                if !rootable {
                    continue;
                }
                // **The cell under the ground too** -- "деревья растут в
                // воздухе над небольшими пещерками". A trunk's foot is set
                // into the ground cell itself, so where a small cave took the
                // cell under it the turf that roofed the hole was the cell the
                // trunk replaced, and the tree stood on its own log over air:
                // five trunks in 2,150 over two seeds' worth of country.
                // `spawn_quality` and the deadfall ask both cells for the same
                // reason.
                if self.is_cave(gx, ground, gz) || self.is_cave(gx, ground - 1, gz) {
                    continue;
                }
                if kind == TreeKind::Conifer && self.lap.is_some() && self.fir_crowded(gx, gz, biome) {
                    continue;
                }

                // Shape comes from the biome: a taiga's tall narrow
                // spires read differently from a swamp's broad low
                // canopies at a distance, even though both are built
                // from the same two blocks.
                let (shortest, tallest, canopy) = biome.tree_shape();
                // ...and as tall as its kind at the Earth's scale; the shape's
                // own range in a regional world. See `WorldGen::trunks`.
                let (shortest, tallest) = self.trunks(biome, (shortest, tallest));
                // **An orchard tree is a roll on top of the wood, not a
                // wood of its own.** Its timber is the broadleaf's and its
                // shape its own (`APPLE_TRUNK`), so the fruit is chosen
                // here rather than in `tree_wood` -- which keeps the
                // "shape and wood vary independently" rule from
                // acquiring a third axis nobody would remember. On its
                // own hash, because the roll that picks the trunk
                // height is already spent and a tree whose height
                // predicted its fruit would put every apple in the
                // wood at the same size.
                //
                // In plain apple leaves: the fruit is hung on afterwards,
                // five to seven of it, by `hang_apples` below. A crown of
                // nothing but fruit was the first version, and a tree of
                // forty apples is a larder rather than a find.
                let wood = if self.apple_tree_at(gx, gz, biome) {
                    (BLOCK_LOG, BLOCK_APPLE_LEAVES)
                } else if biome == Biome::Taiga && ground_on() && self.pine_wood_at(gx, gz) {
                    (crate::types::BLOCK_PINE_LOG, crate::types::BLOCK_PINE_NEEDLES)
                } else {
                    biome.tree_wood()
                };
                // **A maple is a roll on top of a forest, as an apple tree
                // is**, and on its own salt for the apple's reason. An oak
                // wood with one crown in five turned red is still an oak
                // wood; a maple wood would be another biome to walk
                // between. Only over plain oak leaves, so an apple tree
                // stays an apple tree.
                //
                // **A desert poplar by the water in dry country**, where the
                // gallery would otherwise be an oak wood (`lie::poplar_at`):
                // only over plain oak leaves, so an apple tree stays one, and
                // only a broadleaf's shape, in the willow's bark. Asked before
                // the maple, which a desert gallery -- a forest to the biome --
                // grew one crown in five of: red crowns along the Tarim.
                let poplar = kind == TreeKind::Broadleaf && wood.1 == BLOCK_LEAVES && self.poplar_at(gx, gz, ground);
                let maple = biome == Biome::Forest
                    && !poplar
                    && wood.1 == BLOCK_LEAVES
                    && hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0x3A91E)).is_multiple_of(MAPLE_SHARE);
                let wood = if maple { (BLOCK_LOG, BLOCK_MAPLE_LEAVES) } else { wood };
                let wood = if poplar { (crate::types::BLOCK_WILLOW_LOG, crate::types::BLOCK_POPLAR_LEAVES) } else { wood };
                // **An apple tree is an orchard tree**: a short trunk and a
                // low, wide, round crown, whatever wood it stands in. "яблони
                // сделай нормального размера": it was drawn as the wood's own
                // tree in apple leaves, which at the Earth's scale was a forest
                // oak -- its fruit eighteen blocks up, where nobody picks
                // anything -- and in a birch wood a birch. So the arms below
                // draw it as a broadleaf of `APPLE_TRUNK` with the widest
                // crown, and the old-tree roll passes it by: an old apple tree
                // is a big apple tree, not a landmark oak with apples in it.
                let apple = wood.1 == BLOCK_APPLE_LEAVES;
                let old = old && !apple;
                let kind = if apple && self.preset.grows_branches() { TreeKind::Broadleaf } else { kind };
                let (trunk_range, canopy) = if apple && self.preset.grows_branches() {
                    ((APPLE_TRUNK, APPLE_TRUNK), MAX_CANOPY_RADIUS)
                } else {
                    ((shortest, tallest), canopy)
                };
                let variant = hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0x7A11));
                // A turanga stands eight to fourteen blocks, whatever the
                // country's own trees are (`lie::POPLAR_TRUNK`).
                let trunk_range = if poplar { lie::POPLAR_TRUNK } else { trunk_range };
                let (shortest, tallest) = trunk_range;
                let span = (tallest - shortest + 1).max(1) as u32;
                let trunk = shortest + (variant % span) as i32;
                // **Five to seven apples on an apple tree, and leaves on
                // the rest of it.** The arms below draw the tree in plain
                // apple leaves; this hangs the fruit on what they drew,
                // chosen on the tree drawn alone -- see `fruit_cells` for
                // why alone, and how a crown cut by a border keeps its
                // count.
                //
                // The shapes here have to be the shapes the arms draw an
                // apple tree in: an old tree, a tree of branches, a birch,
                // a broadleaf. Never a maple (only over oak leaves), a fir
                // or an acacia (`fruit_share` grows no apple tree where
                // those stand). If an arm changes and this does not, the
                // apples are chosen on a tree the world does not have, and
                // `every_apple_tree_the_generator_grows_carries_five_to_seven_apples`
                // goes red.
                let hang_apples = |blocks: &mut [BlockId]| {
                    if wood.1 != BLOCK_APPLE_LEAVES {
                        return;
                    }
                    let salt = hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0xA9972));
                    let fruit = fruit_cells(salt, |alone, ax, ag, az| {
                        if old {
                            place_old_tree_between(alone, ax, ag, az, variant, wood, self.old_trunks());
                        } else if kind == TreeKind::Broadleaf
                            && self.preset.grows_branches()
                            && canopy > 0
                        {
                            // The ground round the *real* root, as
                            // `place_branch_tree` asks it: a limb grows
                            // only where there is air under it, so the
                            // same tree on other ground is another tree.
                            let rise = |dx: i32, dz: i32| columns.at(lx + dx, lz + dz).height - ground;
                            let neighbour = |dx: i32, dz: i32| self.tree_at(gx + dx, gz + dz, biome);
                            for ((dx, dy, dz), id) in
                                branches::branch_tree_cells(trunk, canopy, variant, wood.1, rise, neighbour)
                            {
                                put_block(alone, ax + dx, ag + dy, az + dz, id, crate::types::is_branch(id));
                            }
                        } else if kind == TreeKind::Birch && self.preset.grows_branches() && canopy > 0 {
                            // The birch of pieces the arm below writes, on the
                            // real root's ground for the limb's reason above.
                            let rise = |dx: i32, dz: i32| columns.at(lx + dx, lz + dz).height - ground;
                            let neighbour = |dx: i32, dz: i32| self.tree_at(gx + dx, gz + dz, biome);
                            let cells = branches::birch_tree_cells(trunk, variant, wood.1, rise, neighbour);
                            for ((dx, dy, dz), id) in branches::in_bark(cells, wood.0) {
                                put_block(alone, ax + dx, ag + dy, az + dz, id, crate::types::is_branch(id));
                            }
                        } else if kind == TreeKind::Birch {
                            place_birch(alone, ax, ag, az, trunk, canopy, wood);
                        } else {
                            place_tree(alone, ax, ag, az, trunk, canopy, wood);
                        }
                    });
                    hang_fruit(blocks, lx, ground, lz, &fruit);
                };
                // **An old tree ignores the biome's trunk range.** That
                // range is what the wood around it looks like, and the
                // whole of what an old tree is for is not looking like
                // that -- a swamp's tallest is five, and an old tree
                // built to five would be an ordinary tree with branches
                // stuck on. `place_old_tree` carries its own range and
                // its own shape; what it takes from the biome is the
                // wood it is made of.
                //
                // Which includes the fruit roll, deliberately. One
                // forest tree in fourteen bears apples (`fruit_share`)
                // and the roll is independent of this one, so about one
                // old tree in fourteen is an old apple tree -- a crown
                // eight blocks across with fruit in it, a few hundred
                // blocks apart. Suppressing it was considered and
                // rejected: it costs a special case to turn the best
                // thing that can happen to a player in a wood into the
                // ordinary thing.
                if old {
                    // The savanna's old tree is a baobab, not a spreading
                    // crown -- see `Biome::old_tree_share`.
                    if kind == TreeKind::Acacia && self.preset.grows_branches() {
                        branches::place_branch_baobab(blocks, columns, lx, ground, lz, variant);
                    } else if kind == TreeKind::Acacia {
                        place_baobab(blocks, lx, ground, lz, variant);
                    } else {
                        place_old_tree_between(blocks, lx, ground, lz, variant, wood, self.old_trunks());
                    }
                    hang_apples(blocks);
                    continue;
                }
                match kind {
                    // A maple is a broadleaf grown taller and fuller: two
                    // more blocks of trunk and the widest crown the border
                    // allows, so it stands up out of the oaks round it as
                    // well as out-colouring them.
                    // **The world builds its broadleaf out of branches** --
                    // the oak, the maple and the apple tree alike, each the
                    // same shape in another leaf, the maple taller and wider
                    // as below. Not a dead wood's snag (no canopy for limbs
                    // to hold) and not the fir or the birch, which keep
                    // their logs. See `branches`.
                    TreeKind::Broadleaf if self.preset.grows_branches() && canopy > 0 => {
                        let (height, radius) =
                            if maple { (trunk + 2, MAX_CANOPY_RADIUS) } else { (trunk, canopy) };
                        // The trees round it, by the root's own biome so both
                        // chunks of a seam ask the same question -- see
                        // `branches::NEIGHBOUR_REACH`.
                        let neighbour = |dx: i32, dz: i32| self.tree_at(gx + dx, gz + dz, biome);
                        branches::place_branch_tree(
                            blocks, columns, lx, ground, lz, height, radius, variant, wood.1, neighbour,
                        )
                    }
                    TreeKind::Broadleaf if maple => place_tree(
                        blocks,
                        lx,
                        ground,
                        lz,
                        trunk + 2,
                        MAX_CANOPY_RADIUS,
                        wood,
                    ),
                    TreeKind::Broadleaf => {
                        place_tree(blocks, lx, ground, lz, trunk, canopy, wood);
                        if biome == Biome::DeadForest && self.edition >= Edition::Globe {
                            burnt_snag(blocks, lx, ground, lz, trunk, variant);
                        }
                    }
                    // **A planet's fir is a spruce's cone** (`place_spruce`);
                    // every older world's, and every pine, keeps its rings.
                    TreeKind::Conifer if self.lap.is_some() && wood.1 == crate::types::BLOCK_FIR_NEEDLES => {
                        place_spruce(blocks, lx, ground, lz, trunk, variant, wood);
                        if biome.grows_moss() && !variant.is_multiple_of(3) && ground_on() {
                            for y in ground + 1..=ground + 3 {
                                if let Some(log) = read_block(blocks, lx, y, lz).filter(|&b| crate::wood::is_log(b)) {
                                    put_block(blocks, lx, y, lz, crate::ground::with_moss(log), true);
                                }
                            }
                        }
                    }
                    TreeKind::Conifer => {
                        place_conifer(blocks, lx, ground, lz, trunk, canopy, variant, wood);
                        // **Moss on the foot of a trunk in a wet wood**, two
                        // trees in three. Its north face is what the mesher
                        // greens (`ground::MOSSY`).
                        if biome.grows_moss() && !variant.is_multiple_of(3) && ground_on() {
                            for y in ground + 1..=ground + 3 {
                                if let Some(log) = read_block(blocks, lx, y, lz).filter(|&b| crate::wood::is_log(b)) {
                                    put_block(blocks, lx, y, lz, crate::ground::with_moss(log), true);
                                }
                            }
                        }
                    }
                    TreeKind::Saxaul => place_saxaul(blocks, lx, ground, lz, trunk, canopy, variant, wood),
                    // **A birch of pieces, in birch bark.** See
                    // `branches::birch_tree_cells` for its shape, and
                    // `types::birch_branch` for the bark.
                    TreeKind::Birch if self.preset.grows_branches() && canopy > 0 => {
                        let neighbour = |dx: i32, dz: i32| self.tree_at(gx + dx, gz + dz, biome);
                        branches::place_birch_tree(blocks, columns, lx, ground, lz, trunk, variant, wood, neighbour)
                    }
                    TreeKind::Birch => {
                        place_birch(blocks, lx, ground, lz, trunk, canopy, wood)
                    }
                    TreeKind::Acacia => {
                        // **Not leaning into a rise.** The stem steps one
                        // column across three blocks up, and ground more
                        // than a block above the root under that column
                        // takes the limb into the hill: a log driven into
                        // the turf beside a tree.
                        //
                        // The main limb's column only. At the very edge
                        // of the border that column is one past the
                        // column cache, which clamps, and two chunks
                        // could then disagree about the same tree -- but
                        // only about one leaning *away* from the chunk
                        // asking, and every cell of such a tree lands
                        // outside it. The fork's short limb leans the
                        // other way, where the same argument does not
                        // hold, so it goes unasked; it is the smaller
                        // plate, on the shorter limb.
                        let (sx, sz) = acacia_lean(variant);
                        if columns.at(lx + sx, lz + sz).height > ground + 1 {
                            continue;
                        }
                        if self.preset.grows_branches() {
                            branches::place_branch_acacia(
                                blocks, columns, lx, ground, lz, trunk, canopy, variant,
                            )
                        } else {
                            place_acacia(blocks, lx, ground, lz, trunk, canopy, variant, wood)
                        }
                    }
                }
                hang_apples(blocks);

            }
        }
    }
}

impl WorldGen {
    /// Palms, on warm coasts, including the ones rooted outside this chunk.
    ///
    /// **Its own pass rather than a row in the tree tables.** A palm is not
    /// the wood of a biome: it is what grows on a *coast* where the climate is
    /// warm, and the beach it mostly stands on grows no other tree at all. So
    /// it is decided by the beach and the warmth together (`TROPICAL`, the
    /// same line a reef is drawn on) rather than by `Biome::tree_spacing`,
    /// whose every other row would have to learn to say "no palms". The
    /// padding is `place_trees`' and for its reason: a root up to
    /// `PALM_REACH` outside the chunk reaches in, both chunks draw the same
    /// palm from the same hash and the same column cache, and what misses the
    /// array is dropped.
    ///
    /// The warmth is asked last, of a column that has already rolled a palm,
    /// so the climate noise is paid for one beach column in eleven.
    ///
    /// **A palm stands only where it has room** (`palm_stands`): no column
    /// of it touches a column of a palm that outranks it, or of a tree's
    /// crown. Decided before a cell is written, from hashes and columns, so a
    /// palm across a seam is either whole on both sides or on neither.
    fn place_palms(
        &self,
        blocks: &mut [BlockId],
        origin_x: i32,
        origin_z: i32,
        columns: &ColumnCache,
    ) {
        let span = CHUNK_SIZE_X as i32;
        // The chunk's own cache where it reaches, the tile store past it: a
        // rival palm or a tree can stand further out than any feature of this
        // chunk is rooted, and both hold the same columns.
        let cached = -FEATURE_MARGIN..span + FEATURE_MARGIN;
        let column = |gx: i32, gz: i32| {
            let (lx, lz) = (gx - origin_x, gz - origin_z);
            if cached.contains(&lx) && cached.contains(&lz) {
                columns.at(lx, lz)
            } else {
                self.column_anywhere(gx, gz)
            }
        };
        let mut clear = std::collections::HashMap::new();
        for lz in -PALM_REACH..span + PALM_REACH {
            for lx in -PALM_REACH..span + PALM_REACH {
                let (gx, gz) = (origin_x + lx, origin_z + lz);
                let Some(root) = self.palm_root(gx, gz, &column) else {
                    continue;
                };
                if !self.palm_stands(gx, gz, &root, PALM_ROUNDS, &column, &mut clear) {
                    continue;
                }
                let PalmRoot { ground, variant, lean } = root;
                for ((dx, dy, dz), id) in palm_cells(variant, lean) {
                    let (x, y, z) = (lx + dx, ground + dy, lz + dz);
                    // The trunk goes through anything soft -- a tuft of grass
                    // on the dune -- and never through wood or ground; the
                    // crown only fills air. No tree's leaf is left in its way
                    // to go through: `palm_clear_of_trees` keeps it off crowns.
                    let soft = read_block(blocks, x, y, z)
                        .is_some_and(|here| here == BLOCK_AIR || crate::types::is_leafy(here));
                    if crate::types::is_branch(id) {
                        if soft {
                            put_block(blocks, x, y, z, id, true);
                        }
                    } else {
                        put_block(blocks, x, y, z, id, false);
                    }
                }
            }
        }
    }

    /// One column anywhere in the world, out of the tile store the column
    /// caches are copied from -- so it is the column a cache holds, where a
    /// cache holds it. For the rare question that looks further than
    /// `FEATURE_MARGIN`: every call resolves a tile, which is why no pass
    /// asks it of every column.
    fn column_anywhere(&self, gx: i32, gz: i32) -> Column {
        let (tx, tz) = (gx.div_euclid(TILE), gz.div_euclid(TILE));
        let (lx, lz) = (gx.rem_euclid(TILE), gz.rem_euclid(TILE));
        column_tile_with(self, tx, tz, |tile| tile[(lz * TILE + lx) as usize])
    }

    /// Whether a palm is rooted at this column, before anything round it is
    /// asked: its roll, its ground, the climate, and which way it leans.
    ///
    /// Two rolls are tried before any column is read, so the rivals
    /// `palm_has_room` walks cost a hash each where no palm could be.
    fn palm_root(&self, gx: i32, gz: i32, column: &impl Fn(i32, i32) -> Column) -> Option<PalmRoot> {
        let roll = hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0x9A1A));
        if !roll.is_multiple_of(PALM_BEACH_SPACING) && !roll.is_multiple_of(PALM_COAST_SPACING) {
            return None;
        }
        let Column { height: ground, biome, surface, water, .. } = column(gx, gz);
        let spacing = match biome {
            Biome::Beach => PALM_BEACH_SPACING,
            Biome::Savanna | Biome::Desert | Biome::Swamp if ground <= SEA_LEVEL + 5 => PALM_COAST_SPACING,
            _ => return None,
        };
        if !roll.is_multiple_of(spacing) {
            return None;
        }
        let rooted = matches!(
            crate::ground::as_common(surface.top),
            BLOCK_SAND | BLOCK_GRASS | BLOCK_DIRT | crate::types::BLOCK_SANDY_SOIL | crate::types::BLOCK_DRY_TURF
        );
        if ground < water || !rooted || ground + PALM_TALLEST + 3 >= self.top() {
            return None;
        }
        if self.warmth_on_planet(gx, gz) <= TROPICAL || self.ruin_claims(gx, gz) || self.is_cave(gx, ground, gz) {
            return None;
        }
        let variant = hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0x9A1B));
        let lean = palm_lean(variant, |dx, dz| column(gx + dx, gz + dz).height);
        Some(PalmRoot { ground, variant, lean })
    }

    /// **Whether a rolled palm stands: clear of every tree's crown, and no
    /// column of it touching a column of a better-ranked palm that stands.**
    ///
    /// "пальмы прорастают в друг друга": one beach column in thirty-seven
    /// rolled a palm with nothing asked of its neighbours, and a palm is
    /// eleven columns across. Measured with `palm_neighbours_census` over
    /// forty beach chunks on four tropical seeds, four palms in five had a
    /// cell of another palm in or against their own -- a trunk through a
    /// crown, two crowns in one, and fronds the mesher turned towards the
    /// stranger beside them, since a crown cell and a piece of trunk read
    /// their shape off the ring of cells round them (`mesh::crown_part`,
    /// `palm::palm_course`). And a palm on the edge of a wood grew *into* it:
    /// the trunk went through the leaves, the crown filled the air between
    /// them, and a tree's crown -- a swamp tree's with its moss -- sat in the
    /// fronds: the "лишай" half of the same report.
    ///
    /// Three ways to keep them apart were weighed:
    ///
    /// * *Read the chunk being written*, and refuse a palm any of whose cells
    ///   is taken. A chunk sees only its own cells, so the two chunks of a
    ///   seam would disagree about a palm across it, and draw half of it.
    /// * *A jittered grid*, one palm a cell at most, kept off the cell's
    ///   edges. Apart without asking anything, and a grove of them in rows --
    ///   the edge margin a palm's eleven columns need is most of the cell.
    /// * **A rank, from the hash and the columns alone (chosen).** Every palm
    ///   carries a rank and gives way to a better-ranked one whose columns
    ///   come within one of its own. Each palm is its real shape, lean
    ///   included, rather than a worst-case square, so two palms leaning out
    ///   to sea stand closer than two leaning at each other. Trees are asked
    ///   the way `branches::place_small_trees` asks them: rolled at a column
    ///   and rootable there, with the reach `place_trees` gives their kind.
    ///
    /// **One clear column between them**, not merely no shared column: a cell
    /// against another palm's is inside the ring its shape is read from.
    ///
    /// **`rounds` deep, and odd** (`PALM_ROUNDS`). Whether the rival a palm
    /// gives way to stands is the same question one rank up, a chain no chunk
    /// can follow to its end. Cut after one round, every palm rolled counts
    /// against its neighbours whether it stood or not, and one palm in five
    /// that could stand gave way to a rival that had itself given way -- 32,
    /// 44, 34 and 35 standing on `palm_neighbours_census`'s four seeds after
    /// one round, 39, 51, 41 and 44 after three. Cut after an
    /// even number, a palm and the rival it touches can both be let stand.
    /// Cut after an odd number, the palms that stand are some of those the
    /// whole chain would keep, which never touch -- and more of them each
    /// round. Paid only by a column that has already rolled a palm on a warm
    /// coast; a tree verdict is remembered in `clear` for the rounds that ask
    /// it again.
    fn palm_stands(
        &self,
        gx: i32,
        gz: i32,
        root: &PalmRoot,
        rounds: u32,
        column: &impl Fn(i32, i32) -> Column,
        clear: &mut std::collections::HashMap<(i32, i32), bool>,
    ) -> bool {
        let mine = palm_footprint(root.variant, root.lean);
        let clear_of_trees = match clear.get(&(gx, gz)) {
            Some(&known) => known,
            None => {
                let known = self.palm_clear_of_trees(gx, gz, &mine, column);
                clear.insert((gx, gz), known);
                known
            }
        };
        if !clear_of_trees {
            return false;
        }
        if rounds == 0 {
            return true;
        }
        let rank = |x: i32, z: i32| (hash2(self.wrap_x(x), z, self.seed.wrapping_add(0x9A1C)), x, z);
        let own_rank = rank(gx, gz);
        let (lo_x, hi_x, lo_z, hi_z) = footprint_bounds(&mine);
        let rivals = 2 * PALM_REACH + 1;
        for dz in -rivals..=rivals {
            for dx in -rivals..=rivals {
                // Nothing of a palm is further than `PALM_REACH` from its
                // root, so a root whose square cannot come within one of this
                // palm's columns is passed over before any hash or column.
                let apart_x = (dx - PALM_REACH - hi_x).max(lo_x - dx - PALM_REACH);
                let apart_z = (dz - PALM_REACH - hi_z).max(lo_z - dz - PALM_REACH);
                if (dx, dz) == (0, 0) || apart_x.max(apart_z) > 1 {
                    continue;
                }
                let (x, z) = (gx + dx, gz + dz);
                if rank(x, z) > own_rank {
                    continue;
                }
                let Some(rival) = self.palm_root(x, z, column) else {
                    continue;
                };
                let theirs = palm_footprint(rival.variant, rival.lean);
                let touching = mine
                    .iter()
                    .any(|&(mx, mz)| theirs.iter().any(|&(tx, tz)| (dx + tx - mx).abs().max((dz + tz - mz).abs()) <= 1));
                if touching && self.palm_stands(x, z, &rival, rounds - 1, column, clear) {
                    return false;
                }
            }
        }
        true
    }

    /// Whether no tree's crown comes within one column of a palm's columns
    /// (`mine`, from its root). See `palm_stands`. A column further than any
    /// crown reaches from all of the palm is passed over unread.
    fn palm_clear_of_trees(&self, gx: i32, gz: i32, mine: &[(i32, i32)], column: &impl Fn(i32, i32) -> Column) -> bool {
        let (lo_x, hi_x, lo_z, hi_z) = footprint_bounds(mine);
        let far = OLD_TREE_REACH + 1;
        for dz in lo_z - far..=hi_z + far {
            for dx in lo_x - far..=hi_x + far {
                let nearest = mine.iter().map(|&(mx, mz)| (dx - mx).abs().max((dz - mz).abs())).min().unwrap_or(i32::MAX);
                if nearest > far {
                    continue;
                }
                let (x, z) = (gx + dx, gz + dz);
                let Column { height, biome, surface, water, .. } = column(x, z);
                if !self.tree_at(x, z, biome) || height < water {
                    continue;
                }
                let kind = biome.tree_kind();
                let rootable = matches!(
                    crate::ground::as_common(surface.top),
                    BLOCK_GRASS | BLOCK_DIRT | BLOCK_ASH | crate::types::BLOCK_SANDY_SOIL | crate::types::BLOCK_DRY_TURF
                ) || (kind == TreeKind::Conifer && block_kind(surface.top) == BLOCK_SNOW)
                    || (kind == TreeKind::Saxaul && block_kind(surface.top) == BLOCK_SAND);
                if !rootable {
                    continue;
                }
                // `place_trees`' own reach for this tree, an old one's first.
                let reach = if self.old_tree_at(x, z, biome) {
                    OLD_TREE_REACH
                } else if self.preset.grows_branches() && (kind == TreeKind::Broadleaf || self.apple_tree_at(x, z, biome)) {
                    branches::BRANCH_REACH
                } else {
                    kind.reach()
                };
                if nearest <= reach + 1 {
                    return false;
                }
            }
        }
        true
    }

    /// A swamp's drowned snags and hanging moss. One column at a time and
    /// only this chunk's own, so nothing here reaches over a border.
    ///
    /// **Snags stand in the pools.** A tree whose roots drowned is a bare pole
    /// of grey wood standing out of still water, and a swamp is recognised by
    /// them from a long way off. Built of pieces of branch, as a palm is --
    /// a bough thinning to a twig -- so a snag cut at the waterline comes down
    /// by what holds it up (`felling::fell_branches`) and gives its wood, and
    /// is never a standing log with no crown to fell.
    ///
    /// **Moss hangs under the crowns**: from any leaf over a swamp column with
    /// air under it, a strand one or two cells long. Read off the chunk as the
    /// trees left it, crowns reaching in from next door included, so the moss
    /// under a crown over a seam is the same moss from either side.
    fn place_swamp_growth(
        &self,
        blocks: &mut [BlockId],
        origin_x: i32,
        origin_z: i32,
        columns: &ColumnCache,
    ) {
        for lz in 0..CHUNK_SIZE_Z as i32 {
            for lx in 0..CHUNK_SIZE_X as i32 {
                let Column { height, biome, water, .. } = columns.at(lx, lz);
                if biome != Biome::Swamp {
                    continue;
                }
                let (gx, gz) = (origin_x + lx, origin_z + lz);
                if height < water {
                    // In the pools above the sea only: a snag in a flooded
                    // swamp at the sea's own level would take cells of the
                    // sea, and a basin with a hole in its water is the one
                    // thing the sea is tested never to have.
                    if water > SEA_LEVEL && hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0x5AA6)).is_multiple_of(SNAG_SPACING) {
                        let tall = water - height + 2 + (hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0x5AA7)) % 3) as i32;
                        for dy in 1..=tall {
                            let width = if dy == tall { 4 } else { 12 - (4 * dy / tall) as u8 };
                            // **Under the surface the wood is drowned**: the
                            // piece and the water it stands in, one id
                            // (`types::BLOCK_DROWNED_BOUGH`). A dry piece here
                            // took the pool's cell and left a square hole of
                            // air round the snag down to the mud.
                            let piece = crate::types::branch(width);
                            let piece = if height + dy <= water { crate::types::drowned(piece) } else { piece };
                            put_block(blocks, lx, height + dy, lz, piece, true);
                        }
                    }
                    continue;
                }
                let top = (height + 12).min(self.top() - 1);
                // From four up, not three: the moss hangs in the cell under
                // the leaf, and that cell has to leave a clear one above the
                // plants on the ground. From three, a low crown hung its moss
                // straight onto the fern under it, and the two read as one
                // strange grass two blocks tall.
                for y in height + 4..top {
                    let (Some(here), Some(under)) = (read_block(blocks, lx, y, lz), read_block(blocks, lx, y - 1, lz)) else {
                        continue;
                    };
                    // Not from a palm's fronds: a palm on the swamp's coast, or
                    // a beach palm whose crown reached over the swamp's edge,
                    // came out with moss hanging off its leaves -- the "лишай на
                    // пальмах" of a tropical beach. See `types::is_palm_crown`.
                    if !crate::types::is_canopy(here) || crate::types::is_palm_crown(here) || under != BLOCK_AIR {
                        continue;
                    }
                    let roll = hash2(self.wrap_x(gx) ^ (y << 20), gz, self.seed.wrapping_add(0x3055));
                    if !roll.is_multiple_of(3) {
                        continue;
                    }
                    // **One cell, never two.** The moss's picture narrows to
                    // a wisp at its foot, so a second cell under the first
                    // drew a strand that thinned, went wide again and thinned
                    // again -- "растёт сама на себе в 2 блока, сужается к
                    // низу" -- which is no plant anybody has seen.
                    put_block(blocks, lx, y - 1, lz, crate::types::BLOCK_HANGING_MOSS, false);
                }
            }
        }
    }
}

/// Whether a tree's crown stands over the ground of a column, as the block
/// array holds it after every tree is written.
///
/// **A leaf within a tall tree's height over the ground**, of any living
/// canopy but a palm's -- a palm's fronds shade a beach, not a forest floor.
/// Wood without a leaf over it (a bare limb, a snag) shades nothing worth the
/// name. Twenty-eight cells: an old tree's crown stands at sixteen and a
/// fir's top at a dozen, and anything higher is not this column's canopy.
fn under_canopy(blocks: &[BlockId], lx: i32, height: i32, lz: i32) -> bool {
    let top = (height + 28).min(CHUNK_SIZE_Y as i32 - 1);
    (height + 2..=top).any(|y| {
        let block = blocks[Chunk::index(lx as usize, y as usize, lz as usize)];
        crate::types::is_canopy(block) && !crate::types::is_palm_crown(block)
    })
}

/// A palm rolled at a column: the ground under it, its hash and its lean.
/// See `WorldGen::palm_root`.
#[derive(Clone, Copy)]
struct PalmRoot {
    ground: i32,
    variant: u32,
    lean: (i32, i32),
}

/// The columns a palm stands over, trunk and crown, as offsets from its root.
/// What `WorldGen::palm_stands` keeps apart.
fn palm_footprint(variant: u32, lean: (i32, i32)) -> Vec<(i32, i32)> {
    let mut columns: Vec<(i32, i32)> = palm_cells(variant, lean).into_iter().map(|((dx, _, dz), _)| (dx, dz)).collect();
    columns.sort_unstable();
    columns.dedup();
    columns
}

/// The least and greatest x and z of a palm's columns.
fn footprint_bounds(columns: &[(i32, i32)]) -> (i32, i32, i32, i32) {
    columns.iter().fold((i32::MAX, i32::MIN, i32::MAX, i32::MIN), |(lx, hx, lz, hz), &(x, z)| {
        (lx.min(x), hx.max(x), lz.min(z), hz.max(z))
    })
}

/// Which way a palm leans: towards the lowest of its four neighbours, which
/// on a beach is the sea.
///
/// **Palms lean out over the water**, and on a coast that one fact is most of
/// what makes a grove read as a grove rather than as a row of poles: the wind
/// off the sea and the light over it pull every trunk the same way. Where the
/// ground is level all round the tree has no reason to prefer a side, and the
/// hash decides. Asked of the column cache one column out, which every chunk
/// that can see the palm holds the same copy of.
fn palm_lean(variant: u32, height: impl Fn(i32, i32) -> i32) -> (i32, i32) {
    const SIDES: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];
    let start = (variant >> 20) as usize % 4;
    let mut best = SIDES[start];
    for i in 0..4 {
        let side = SIDES[(start + i) % 4];
        if height(side.0, side.1) < height(best.0, best.1) {
            best = side;
        }
    }
    best
}

/// Every cell of a palm, as offsets from the ground under its root, with
/// what goes there.
///
/// **A trunk that bends by stepping sideways at one height.** A piece of
/// branch is joined to its neighbours across faces only (`mesh::branch_block`),
/// so a stem that climbed across a corner would be drawn as posts that do not
/// meet. Two steps, the first two or three pieces up and the second three
/// higher, so the lean grows with the height the way a palm's does; ten
/// sixteenths across at the foot and eight at the top.
///
/// **The steps are where the trunk crosses a cell, not what it looks like.**
/// Drawn as posts joined by arms, two steps were a right-angled Z of bark a
/// player photographed as a staircase; the mesher reads the steps back and
/// draws one leaning curve through them (`mesh::palm_course`). Public so the
/// client's test of that curve grows the palm this grows.
///
/// **A crown of fronds**, eight of them in a star round the last piece: four
/// along the axes, three long and drooping at the tip, and three of the four
/// diagonals two long -- the missing one by the hash, so no two crowns are
/// the same star. **Two to four clusters of coconuts** hang beside the top of
/// the trunk, under the crown, where a player looks up and sees them.
///
/// A list rather than writes, so the test that holds a palm whole across every
/// border can draw the palm it is checking.
///
/// **All eight fronds, since "мало листвы".** One diagonal used to be left
/// bare by the hash, so no two crowns were the same star; seen from the sand
/// a seven-frond crown was a gap as wide as a frond on one side of every palm,
/// and the crowns differ enough by height, lean and bunches. The frond itself
/// grew fuller in the mesher (`mesh::frond_block`).
pub fn palm_cells(variant: u32, (sx, sz): (i32, i32)) -> Vec<((i32, i32, i32), BlockId)> {
    let pieces = PALM_SHORTEST + (variant % (PALM_TALLEST - PALM_SHORTEST + 1) as u32) as i32;
    let first_bend = 2 + ((variant >> 4) & 1) as i32;
    let second_bend = first_bend + 3;
    let piece = |i: i32| {
        let width = 10 - (2 * i / (pieces - 1).max(1));
        crate::types::BLOCK_PALM_TRUNK | ((((width.clamp(8, 16) - 8) / 2) as BlockId) << crate::types::VARIANT_SHIFT)
    };
    let mut cells = Vec::with_capacity(48);
    let (mut x, mut z) = (0, 0);
    for i in 0..pieces {
        cells.push(((x, 1 + i, z), piece(i)));
        if i == first_bend || (i == second_bend && pieces > second_bend + 2) {
            x += sx;
            z += sz;
            cells.push(((x, 1 + i, z), piece(i)));
        }
    }
    let (tx, ty, tz) = (x, pieces, z);
    let fronds = crate::types::BLOCK_PALM_FRONDS;
    cells.push(((tx, ty + 1, tz), fronds));
    for (dx, dz) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
        cells.push(((tx + dx, ty + 1, tz + dz), fronds));
        cells.push(((tx + 2 * dx, ty + 1, tz + 2 * dz), fronds));
        cells.push(((tx + PALM_FROND_REACH * dx, ty, tz + PALM_FROND_REACH * dz), fronds));
    }
    for (dx, dz) in [(1, 1), (-1, 1), (-1, -1), (1, -1)] {
        cells.push(((tx + dx, ty + 1, tz + dz), fronds));
        cells.push(((tx + 2 * dx, ty, tz + 2 * dz), fronds));
    }
    let clusters = 2 + ((variant >> 10) % 3) as usize;
    let first = (variant >> 12) as usize % 4;
    let sides = [(1, 0), (0, 1), (-1, 0), (0, -1)];
    for i in 0..clusters {
        let (dx, dz) = sides[(first + i) % 4];
        cells.push(((tx + dx, ty, tz + dz), crate::types::BLOCK_PALM_COCONUTS));
    }
    cells
}

/// A baobab: a bottle of a trunk two columns wide that swells through the
/// middle, and a few short thick branches holding small tufts of leaves --
/// the savanna's old tree, and its landmark.
///
/// **Not `place_old_tree` in savanna wood**, which the old-tree roll would
/// otherwise draw: a spreading crown eight blocks across is the forest's
/// landmark moved to the wrong country, and on a plain of acacia plates it
/// would read as a very big acacia. A baobab is recognised by the reverse
/// -- all trunk and almost no crown -- so it is its own shape.
///
/// **Inside `OLD_TREE_REACH`.** The bole is columns 0 and 1; the swelling
/// adds one column on each side of it; a branch runs two out from the
/// bole and its tuft is one wider -- four from the root at most. See
/// `a_baobab_is_all_trunk_and_stays_inside_the_border`.
///
/// **The swelling only fills air.** The old-tree roll checks that the
/// four columns under the bole are level; the ring round it is not
/// checked, and on uneven ground a swelling that overwrote would carve
/// its way into a bank.
fn place_baobab(blocks: &mut [crate::types::BlockId], lx: i32, ground: i32, lz: i32, variant: u32) {
    let height = 7 + (variant % 3) as i32;
    let top = ground + height;
    if top + 4 >= CHUNK_SIZE_Y as i32 {
        return;
    }
    for y in ground + 1..=top {
        let dy = y - ground;
        let swollen = (2..=height - 2).contains(&dy);
        for dz in -1..=2 {
            for dx in -1..=2 {
                let inner = (0..=1).contains(&dx) && (0..=1).contains(&dz);
                // The ring round the bole, corners left off, or the
                // swelling is a crate.
                let ring = !inner && ((0..=1).contains(&dx) || (0..=1).contains(&dz));
                if inner {
                    put_block(blocks, lx + dx, y, lz + dz, BLOCK_LOG, true);
                } else if swollen && ring {
                    put_block(blocks, lx + dx, y, lz + dz, BLOCK_LOG, false);
                }
            }
        }
    }
    // A thin cap of leaves on the flat top of the bole.
    for (dx, dz) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
        put_block(blocks, lx + dx, top + 1, lz + dz, BLOCK_ACACIA_LEAVES, false);
    }
    // Three or four branches out of the top of the bole, two columns out and
    // one up, each ending in a tuft.
    const OUT: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];
    let branches = 3 + ((variant >> 4) & 1) as usize;
    for i in 0..branches {
        let (dx, dz) = OUT[((variant >> 6) as usize + i) % 4];
        let side = ((variant >> (10 + i as u32)) & 1) as i32;
        let from = (
            if dx > 0 {
                1
            } else if dx < 0 {
                0
            } else {
                side
            },
            if dz > 0 {
                1
            } else if dz < 0 {
                0
            } else {
                side
            },
        );
        let near = (from.0 + dx, from.1 + dz);
        let tip = (from.0 + 2 * dx, from.1 + 2 * dz);
        for (tx, ty, tz) in [
            (tip.0, top + 3, tip.1),
            (tip.0 + 1, top + 2, tip.1),
            (tip.0 - 1, top + 2, tip.1),
            (tip.0, top + 2, tip.1 + 1),
            (tip.0, top + 2, tip.1 - 1),
        ] {
            put_block(blocks, lx + tx, ty, lz + tz, BLOCK_ACACIA_LEAVES, false);
        }
        put_block(blocks, lx + near.0, top + 1, lz + near.1, BLOCK_LOG, true);
        put_block(blocks, lx + tip.0, top + 2, lz + tip.1, BLOCK_LOG, true);
    }
}

/// How good the ground is for growing things, in three grades.
///
/// Three rather than a number, because the player has to be able to
/// *say* it: "this is good ground" is a decision about where to build,
/// and a 0.83 is not. What each grade is worth is one multiplier on how
/// long a crop takes -- see `Fertility::growth_factor` and
/// `server::logic::growth`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Fertility {
    /// River silt and marsh margin. Half again as fast as ordinary
    /// ground, and worth walking to.
    Rich,
    /// Most of the world.
    Ordinary,
    /// Sand, cold, high ground and the dry middle of a continent. A
    /// field here is possible and slow, which is the honest answer --
    /// refusing to till it would be a rule the player cannot see.
    Poor,
}

impl Fertility {
    /// What one stage of a crop costs here, as a multiplier on the
    /// ordinary time.
    ///
    /// **Chosen so the difference is a plan rather than a nuisance.**
    /// Rich soil saves about a third of a growing season and poor soil
    /// costs about half again: on the default day length that is the
    /// difference between a harvest before nightfall and one you come
    /// back for tomorrow. Wider than that and a poor field would be a
    /// trap; narrower and nobody would cross a meadow for the good
    /// ground.
    pub fn growth_factor(self) -> f32 {
        match self {
            Fertility::Rich => 0.66,
            Fertility::Ordinary => 1.0,
            Fertility::Poor => 1.5,
        }
    }

    /// What to call it. Not translated -- like a block name, this is an
    /// identifier; the interface looks the phrase up by it.
    pub fn name(self) -> &'static str {
        match self {
            Fertility::Rich => "rich",
            Fertility::Ordinary => "ordinary",
            Fertility::Poor => "poor",
        }
    }
}

/// The shapes a tree comes in. See `Biome::tree_kind`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum TreeKind {
    /// A trunk with a rounded canopy on top of it.
    Broadleaf,
    /// A fir: rings of branches from low down, narrowing to a point.
    Conifer,
    /// A birch: a bare mast, a small crown, and one whorl of branches
    /// partway down it.
    Birch,
    /// An acacia: a short stem that leans or forks, holding up a wide,
    /// thin plate. See `place_acacia`.
    Acacia,
    /// A saxaul: a short grey trunk and a thin, ragged crown. See
    /// `place_saxaul`.
    Saxaul,
}

impl TreeKind {
    /// How far outside the chunk `place_trees` looks for a root of this
    /// shape.
    ///
    /// **One owner for the padding**, so the pass that walks it and
    /// `every_tree_shape_fits_the_canopy_padding`, which checks every
    /// biome against it, cannot drift. That test used to restate
    /// `MAX_CANOPY_RADIUS` itself, and the first tree to need a wider
    /// border made it fail about a tree that was never clipped.
    fn reach(self) -> i32 {
        match self {
            // The plate hangs beside the root rather than over it.
            TreeKind::Acacia => ACACIA_REACH,
            TreeKind::Broadleaf | TreeKind::Conifer | TreeKind::Birch | TreeKind::Saxaul => MAX_CANOPY_RADIUS,
        }
    }
}

/// What a column is, before anything is written into it.
#[derive(Clone, Copy)]
struct Column {
    height: i32,
    biome: Biome,
    /// What the ground is made of here -- climate and slope together.
    surface: Surface,
    /// How steep it is -- see `slope_from`. Kept rather than re-derived
    /// so a feature pass can ask "is this a bank" without four more
    /// height lookups per column per pass.
    slope: f32,
    /// The top of the standing water this column belongs to: the sea,
    /// or the lake whose footprint it is in. Water fills from the ground
    /// up to here wherever the ground is lower. A rim column of a lake
    /// carries the lake's level too, so that the shore rules -- reeds,
    /// clay -- see the same waterline from both sides of it.
    water: i32,
    /// The upper rock and how many layers of it lie over the stone.
    /// See `stratum`.
    rock: BlockId,
    rock_depth: i32,
    /// Every rock cell at or above this is granite, whatever `rock` is.
    granite_from: i32,
    /// Where each bed of the deep rock ends under this column, or
    /// `Beds::NONE` in a world of an older scale. See `bedded_rock`.
    beds: Beds,
    /// How many layers of clay lie between the soil and the rock: nought
    /// in most of the world, and in every column of an older scale. See
    /// `clay_bed`.
    clay_bed: i32,
    /// Whether this is the rock or shingle of a planet's rocky shore
    /// (`coasts`), which the boulders lie thick on. False everywhere else.
    rocky_shore: bool,
    /// The band of cells, floor to roof inclusive, that the cave carver
    /// may not touch. Empty (floor above roof) for most of the world.
    ///
    /// It covers the crust under any water and the walls beside it: a
    /// cave that opened a sea floor drained the ocean into an unlit
    /// void, and a cave that opened the wall of a lake one cell under
    /// its surface would drain the lake into the hill. Worked out from
    /// the column's neighbours in `build_column_tile`, which is the one
    /// place that has them.
    seal: (i32, i32),
}

/// A lake, once its site has been accepted. See `WorldGen::lake_site`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Lake {
    centre_x: i32,
    centre_z: i32,
    /// The bed reaches this far from the centre; the rim ring is the
    /// next block out.
    radius: i32,
    /// How far below the water the middle of the bed is dug.
    depth: i32,
    /// The surface of the water: the lowest column of the rim ring.
    water: i32,
    /// A wide lake (`scale`) rather than a pond: its shore wanders by a
    /// share of its radius and its banks are eased down to it.
    wide: bool,
}

impl Lake {
    /// How far below the water the bed lies at a squared distance from
    /// the centre: `depth` in the middle, easing to one at the edge, so
    /// the bed is a bowl rather than a tank and the last ring of water
    /// is ankle deep.
    fn depth_at(&self, d2: i32) -> i32 {
        let across = (d2 as f64).sqrt() / self.radius as f64;
        let bowl = 1.0 - smoothstep(0.0, 1.0, across);
        1 + ((self.depth - 1) as f64 * bowl).round() as i32
    }
}

/// Every column a chunk needs, worked out once.
///
/// Covers the chunk plus a `FEATURE_MARGIN` ring, because a feature
/// rooted next door reaches over the border and the decision about
/// where it stands has to be made here too. The margin is the widest
/// reach of anything that writes blocks -- which is a fallen trunk
/// rather than a canopy, so shrinking this to `MAX_CANOPY_RADIUS` would
/// break the deadfall without touching a single tree.
struct ColumnCache {
    columns: Vec<Column>,
}

/// Side of the cached area: the chunk plus a feature margin each side.
const CACHE_SPAN: i32 = CHUNK_SIZE_X as i32 + FEATURE_MARGIN * 2;
// The heights behind a cache reach one ring further out than the columns
// do, which is what lets every column have its slope worked out from
// *real* neighbours rather than from a clamped lookup at the edge of an
// array. Without it the outermost columns -- which are exactly the ones
// a neighbouring chunk also computes -- would get a different slope
// depending on which chunk was asking, and the two would disagree about
// what the ground there is made of.
//
// That ring is now the ring `build_column_tile` reads out of the
// neighbouring height tiles, so there is no separate span constant for
// it any more: a tile is 16 wide and the block it works from is 18.

/// The columns of one chunk-sized tile.
///
/// **Why tiles exist at all.** A chunk's `ColumnCache` covers the chunk
/// *plus a feature margin*, because a tree rooted next door drops leaves
/// over the border and the decision about where it stands has to be made
/// on both sides of the seam. That margin is what makes the cache
/// `CACHE_SPAN` square -- 28x28 columns for a 16x16 chunk -- and it means every column in the ring is
/// worked out again by each neighbouring chunk that also reaches into
/// it. Nearly half of all the column work in the generator was a
/// neighbour's column being computed for the second, fourth or eighth
/// time, and a column is the expensive half of making terrain: half a
/// dozen fractal noise fields, five samples of the river field, and a
/// climate classification on top of both.
///
/// So columns are worked out a chunk-aligned tile at a time and kept,
/// and a `ColumnCache` is assembled by copying out of nine of them. Each
/// tile is then computed once and read nine times rather than computed
/// nine times, and the arithmetic is identical either way -- a column is
/// a pure function of the seed and its own coordinates, which is the
/// same property that lets the server evict a chunk and regenerate it
/// later.
struct ColumnTile {
    columns: Box<[Column]>,
}

/// Heights for one chunk-aligned tile.
///
/// Kept apart from the columns rather than as a field of them, because
/// the two have different reach: a tile's *columns* need the heights of
/// the ring one cell outside the tile in order to take a slope, so
/// building one tile of columns reads into the tiles on all four sides.
/// Cached separately, each height tile is read by twenty-five chunks
/// rather than by one.
struct HeightTile {
    heights: Box<[i32]>,
}

/// How many tiles of each kind one thread keeps.
///
/// Sized for the access pattern rather than to a memory budget: making a
/// chunk touches twenty-five height tiles and nine column tiles, and the
/// generator pool works through a queue ordered by distance from a
/// player, so consecutive chunks are neighbours far more often than not.
/// A hundred and twenty-eight height tiles is a band of the world five
/// chunks wide resident per thread, which is what a spiral outwards from
/// somebody standing still actually walks over.
const HEIGHT_TILES_KEPT: usize = 128;
const COLUMN_TILES_KEPT: usize = 64;

/// The identity of the world a tile belongs to.
///
/// Seed and preset, not a pointer: two `WorldGen`s built from the same
/// seed and preset are the same generator by construction -- that is the
/// determinism the whole save format rests on -- and keying on the
/// object would mean the client's copy of the generator could not read
/// tiles the server's copy had already worked out in the same process,
/// which is exactly the singleplayer case.
///
/// The last field is a globe's origin on the planet, and nought on every
/// other world (`WorldGen::key` says why).
type WorldKey = (u32, Preset, i32, Scale, u8, (i32, i32));

/// Per-thread tile store.
///
/// Thread-local rather than shared behind a lock, and that is the whole
/// design: a shared cache would put a mutex in the middle of the one
/// loop the generator pool exists to run on every core at once, and the
/// hit rate that matters here comes from *locality* -- consecutive
/// chunks on one thread -- rather than from sharing between them.
/// Duplicating a tile across two threads costs a few kilobytes and
/// saves a lock.
struct TileStore<T> {
    /// Insertion-ordered, and evicted from the front. A plain queue
    /// rather than an LRU: the access pattern is a walk outwards, so the
    /// oldest tile really is the furthest away, and keeping use counts
    /// would cost more than it saved.
    order: std::collections::VecDeque<(WorldKey, i32, i32)>,
    tiles: std::collections::HashMap<(WorldKey, i32, i32), T>,
    kept: usize,
}

impl<T> TileStore<T> {
    fn new(kept: usize) -> Self {
        Self {
            order: std::collections::VecDeque::with_capacity(kept + 1),
            tiles: std::collections::HashMap::with_capacity(kept + 1),
            kept,
        }
    }

    fn get_or_insert(&mut self, key: (WorldKey, i32, i32), make: impl FnOnce() -> T) -> &T {
        // One lookup rather than two. Eviction has to happen *after*
        // the insert and cannot hold the entry's borrow, which is why
        // this is a vacant-entry check rather than `or_insert_with`.
        if let std::collections::hash_map::Entry::Vacant(slot) = self.tiles.entry(key) {
            slot.insert(make());
            self.order.push_back(key);
            while self.order.len() > self.kept {
                if let Some(oldest) = self.order.pop_front() {
                    self.tiles.remove(&oldest);
                }
            }
        }
        self.tiles.get(&key).expect("just inserted")
    }
}

thread_local! {
    static HEIGHT_TILES: std::cell::RefCell<TileStore<HeightTile>> =
        std::cell::RefCell::new(TileStore::<HeightTile>::new(HEIGHT_TILES_KEPT));
    static COLUMN_TILES: std::cell::RefCell<TileStore<ColumnTile>> =
        std::cell::RefCell::new(TileStore::<ColumnTile>::new(COLUMN_TILES_KEPT));
    // Lake judgements, keyed by lake cell rather than by tile. A cell is
    // three chunks on a side, so this is a band of the world far wider
    // than the height tiles cover, for a few bytes each.
    static LAKE_SITES: std::cell::RefCell<TileStore<Option<Lake>>> =
        std::cell::RefCell::new(TileStore::<Option<Lake>>::new(LAKE_SITES_KEPT));
    /// The columns `in_delta` was asked at while this thread puts the
    /// deltas off (`WorldGen::putting_off_deltas`); `None` the rest of the
    /// time, which is every thread that makes a chunk.
    static DELTAS_PUT_OFF: std::cell::RefCell<Option<Vec<(i32, i32)>>> = const { std::cell::RefCell::new(None) };
}

/// How many lake cells one thread remembers. See `LAKE_SITES`.
const LAKE_SITES_KEPT: usize = 256;

/// Side of a tile, in columns. A chunk, so a tile coordinate and a chunk
/// coordinate are the same number.
const TILE: i32 = CHUNK_SIZE_X as i32;

/// Heights for the tile at (`tx`, `tz`), computed or remembered.
fn height_tile_with<R>(gen: &WorldGen, tx: i32, tz: i32, read: impl FnOnce(&[i32]) -> R) -> R {
    HEIGHT_TILES.with(|store| {
        let mut store = store.borrow_mut();
        let tile = store.get_or_insert((gen.key(), tx, tz), || {
            let (ox, oz) = (tx * TILE, tz * TILE);
            let mut heights = Vec::with_capacity((TILE * TILE) as usize);
            for lz in 0..TILE {
                for lx in 0..TILE {
                    heights.push(gen.height_on_planet(ox + lx, oz + lz));
                }
            }
            HeightTile {
                heights: heights.into_boxed_slice(),
            }
        });
        read(&tile.heights)
    })
}

/// One height, wherever in the world it is.
///
/// Deliberately *not* the inner call of any loop: it resolves a tile per
/// lookup. The tile builder below reads whole rows out of one tile at a
/// time, which is what makes the cache pay.
fn cached_height(gen: &WorldGen, gx: i32, gz: i32) -> i32 {
    let (tx, tz) = (gx.div_euclid(TILE), gz.div_euclid(TILE));
    let (lx, lz) = (gx.rem_euclid(TILE), gz.rem_euclid(TILE));
    height_tile_with(gen, tx, tz, |heights| heights[(lz * TILE + lx) as usize])
}

/// Columns for the tile at (`tx`, `tz`), computed or remembered.
fn column_tile_with<R>(gen: &WorldGen, tx: i32, tz: i32, read: impl FnOnce(&[Column]) -> R) -> R {
    // Built *outside* the store's borrow, because building a column tile
    // reads height tiles, and a builder that ran while the column store
    // was borrowed would be one refactor away from a re-entrant borrow
    // and a panic. Two statements make that impossible rather than
    // merely unlikely.
    let key = (gen.key(), tx, tz);
    let known = COLUMN_TILES.with(|store| store.borrow().tiles.contains_key(&key));
    if !known {
        let tile = build_column_tile(gen, tx, tz);
        COLUMN_TILES.with(|store| {
            store.borrow_mut().get_or_insert(key, || tile);
        });
    }
    COLUMN_TILES.with(|store| {
        let mut store = store.borrow_mut();
        // The tile can have been evicted between the two statements
        // above only if the store is smaller than one chunk's working
        // set, which the constants rule out; the closure is the honest
        // fallback rather than an `expect`.
        let tile = store.get_or_insert(key, || build_column_tile(gen, tx, tz));
        read(&tile.columns)
    })
}

/// Works out one tile's worth of columns.
///
/// The heights come in as a 20x20 block -- the tile plus a ring two
/// wide -- assembled out of the height tile store, which is where the
/// second layer of sharing comes from. One ring is what a slope needs;
/// the second is for the cliff-foot test, which looks two columns out
/// (see `CLIFF_STEP`). It was 18x18 for a long time, and widening it
/// costs seventy-six more cached lookups per tile against the two
/// hundred and fifty-six columns of noise it already pays for.
fn build_column_tile(gen: &WorldGen, tx: i32, tz: i32) -> ColumnTile {
    const RING: i32 = 2;
    const SPAN: i32 = TILE + 2 * RING;
    let (ox, oz) = (tx * TILE, tz * TILE);
    let mut heights = vec![0i32; (SPAN * SPAN) as usize];
    // The tile's own heights in one pass of row copies, then the ring
    // around them one column at a time. The ring is the only part that
    // reaches into another tile.
    height_tile_with(gen, tx, tz, |own| {
        for lz in 0..TILE {
            let src = (lz * TILE) as usize;
            let dst = ((lz + RING) * SPAN + RING) as usize;
            heights[dst..dst + TILE as usize].copy_from_slice(&own[src..src + TILE as usize]);
        }
    });
    for lz in -RING..TILE + RING {
        for lx in -RING..TILE + RING {
            if lx >= 0 && lz >= 0 && lx < TILE && lz < TILE {
                continue;
            }
            heights[((lz + RING) * SPAN + lx + RING) as usize] = cached_height(gen, ox + lx, oz + lz);
        }
    }
    let at = |lx: i32, lz: i32| ((lz + RING) * SPAN + lx + RING) as usize;
    let height_at = |lx: i32, lz: i32| heights[at(lx, lz)];

    // The waterline over every column of the block, sea or lake, for
    // the tile and the one ring the seal below reads. A lake's own
    // footprint is what makes the lookup non-trivial, and it is asked
    // once per cell here rather than five times per column below.
    let mut waterline = vec![SEA_LEVEL; (SPAN * SPAN) as usize];
    for lz in -1..=TILE {
        for lx in -1..=TILE {
            waterline[at(lx, lz)] = match gen.lake_near(ox + lx, oz + lz) {
                Some((lake, _)) => lake.water,
                None => SEA_LEVEL,
            };
        }
    }
    let water_at = |lx: i32, lz: i32| waterline[at(lx, lz)];

    // **A swamp's pools**, dug here and nowhere else, because this is the
    // one place that has a column's neighbours in hand: a pool can only be
    // dug where every neighbour stands at least as high as the column, so
    // the water put in it is held on all four sides and never runs out
    // across a lower one (`WorldGen::swamp_pool`). For the tile and the ring
    // the seal reads, as the waterline is.
    //
    // **Not in `height_at`**, which is where a lake's bowl is dug. A lake is
    // decided by its rim alone, before any biome is known; a pool is a swamp's
    // and the swamp is decided *from* the height, so the height cannot also
    // be decided from it -- and asking four neighbours' heights inside
    // `height_at` would be four more columns of fractal noise for every
    // column in the world. The cost is that `height_at` is the ground a pool
    // was dug into rather than the pool's bed, which nothing that asks it
    // cares about: a pool is a cell or two of water on flat ground.
    let mut dig = vec![0i32; (SPAN * SPAN) as usize];
    for lz in -1..=TILE {
        for lx in -1..=TILE {
            let around = [height_at(lx + 1, lz), height_at(lx - 1, lz), height_at(lx, lz + 1), height_at(lx, lz - 1)];
            dig[at(lx, lz)] = gen.swamp_pool(ox + lx, oz + lz, height_at(lx, lz), water_at(lx, lz), around);
        }
    }
    let dig_at = |lx: i32, lz: i32| dig[at(lx, lz)];
    // The ground and the water a column really has, pools included.
    let ground_at = |lx: i32, lz: i32| height_at(lx, lz) - dig_at(lx, lz);
    let water_of = |lx: i32, lz: i32| if dig_at(lx, lz) > 0 { height_at(lx, lz) } else { water_at(lx, lz) };
    // A column with water standing over it.
    let wet = |lx: i32, lz: i32| ground_at(lx, lz) < water_of(lx, lz);

    let mut columns = Vec::with_capacity((TILE * TILE) as usize);
    for lz in 0..TILE {
        for lx in 0..TILE {
            let (gx, gz) = (ox + lx, oz + lz);
            let height = height_at(lx, lz);
            let water = water_at(lx, lz);
            // The same gradient `slope_at` takes, off the heights
            // already in hand rather than four more columns' worth of
            // fractal noise apiece.
            let slope = slope_from(
                height_at(lx + 1, lz),
                height_at(lx - 1, lz),
                height_at(lx, lz + 1),
                height_at(lx, lz - 1),
            );
            let biome = gen.biome_from(gx, gz, height);
            let mut surface = surface_for(height, biome, slope);
            // **A planet's sand and ice**, which `surface_for` reads as any
            // other ground. A dune's lee face is a slope of up to a half
            // (`planet::DUNE_HEIGHT`), and a sand slope that steep is bare
            // cobble by the bank rule -- a ridge of sand with a stony face, a
            // thing no dune has, since the face is where the sand comes to
            // rest. And the ice sheet is ice as deep as `planet::ICE_DEPTH`
            // under its snow, where `surface_for` would lay a skin of it.
            if gen.lap().is_some() {
                if biome == Biome::Desert && gen.sand_sea(gx, gz) > planet::SAND_DESERT {
                    surface = surface_for(height, biome, slope.min(BANK_SLOPE - 0.01));
                } else if biome == Biome::IceSheet && surface.filler == BLOCK_ICE {
                    surface.soil = planet::ICE_DEPTH;
                }
            }
            // A cold sea's island has a shore of stone. See
            // `scale::ROCKY_SHORE`; `surface_at` asks the same.
            surface = gen.island_shore(gx, gz, biome, surface);

            // A lake bed -- see `WorldGen::lake_bed`, which `surface_at`
            // asks too, so the tests and the chunks agree about a pond.
            if let Some(bed) = WorldGen::lake_bed(height, water) {
                surface = bed;
            }

            // The sea floor, as a patchwork rather than three bands. See
            // `WorldGen::seabed_surface`. Before the clay and gravel below,
            // which still get the last word where the deposit field says
            // the water dropped them.
            if biome == Biome::Ocean && water == SEA_LEVEL && height < SEA_LEVEL {
                surface = gen.seabed_surface(gx, gz, SEA_LEVEL - height, surface);
            }

            // **A rocky shore** (`coasts`): the platform and the surf in front
            // of a cliff are the country's bare rock, or shingle in a cove,
            // where the beach would have laid sand. After the sea bed, whose
            // sand it replaces, and before the deposits, which it keeps off
            // the rock. The rock itself is laid once the stratum is known.
            let rocky_shore = gen.rocky_shore(gx, gz, height, biome, surface);
            if let Some(shore) = rocky_shore {
                surface = shore;
            }

            // Peat, in a bog. Two to four layers under the turf rather
            // than the soil depth the slope gave, because peat is a
            // thing that *accumulates* -- its depth is how long the bog
            // has been one, not how flat the ground is -- and the turf
            // itself is gone where the ground is wettest: beside open
            // water, and in the hollows the strata field picks out, a
            // bog is bare peat you can dig from the top. That is the
            // half a player sees, and it is what tells a bog from a
            // marsh at a glance: the marsh is green to the water's
            // edge and the bog is brown.
            if biome == Biome::Bog && surface.filler == BLOCK_PEAT {
                // `soil` counts the top cell (see `Surface::soil` and
                // `fill_column`), so three to five here is two to four
                // cells of peat under the turf -- and three to five of
                // it where the turf is gone.
                surface.soil = WorldGen::bog_soil(gen.seed, gen.wrap_x(gx), gz);
                let beside_water = wet(lx + 1, lz) || wet(lx - 1, lz) || wet(lx, lz + 1) || wet(lx, lz - 1);
                if beside_water || gen.fbm(&gen.strata_noise, gx as f64 + 977.0, gz as f64, 0.05, 1) > 0.12 {
                    surface.top = BLOCK_PEAT;
                }
            }

            // **The savanna's bare ground**, decided the way the bog's is:
            // per column, off a slow patchy field, so the bare earth comes
            // in patches a few blocks to a few dozen across rather than as
            // a speckle. Turf stays where the field is low. See
            // `types::BLOCK_SANDY_SOIL` for why grassland needs it to read
            // as dry, and for what grows on it and what does not.
            //
            // Only over turf, so a bank the slope rules stripped to rock or
            // a lake bed stays what they made it; and off the strata field
            // at its own offset, so a bare patch does not sit on top of
            // wherever that field puts a bog's peat.
            if biome == Biome::Savanna
                && surface.top == crate::types::BLOCK_DRY_TURF
                && gen.fbm(&gen.strata_noise, gx as f64 - 1733.0, gz as f64 + 811.0, 0.04, 2) > 0.1
            {
                surface.top = crate::types::BLOCK_SANDY_SOIL;
            }

            // **A swamp pool's bed, and the mud round it.** The biome and
            // the slope above were read off the ground as it was before the
            // pool was dug, which is the ground the swamp is; from here on
            // the column is its pool -- a bed of mud a cell or two down, with
            // water to the brim -- so the clay below sees still water over it,
            // and a pool in the clay country gets a clay bed. A hummock beside
            // a pool is mud to its edge rather than turf: the ring a boot sinks
            // into, and the thing that makes a swamp slow to cross.
            let dug = dig_at(lx, lz);
            let (height, water) = if dug > 0 { (height - dug, height) } else { (height, water) };
            if dug > 0 {
                surface = Surface { top: crate::types::BLOCK_MUD, filler: BLOCK_DIRT, soil: 3 };
            } else if biome == Biome::Swamp
                && surface.top == BLOCK_GRASS
                && [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(dx, dz)| dig_at(lx + dx, lz + dz) > 0)
            {
                surface.top = crate::types::BLOCK_MUD;
            }

            // The foot of a cliff: ground with a bench face standing
            // over it, two columns out in some direction. Not a face
            // in its own right -- that is bare rock already -- but the
            // ground under one, flat or banked. *Banked* is doing real
            // work: the first version asked for flat ground here, and
            // it found twenty-eight columns in a hundred and sixty-nine
            // chunks, because the ground under a face is nearly always
            // still rising toward it. Scree on a slope is what scree
            // is.
            let cliff_foot = height > SEA_LEVEL + 2
                && slope < ROCK_SLOPE
                && [(2, 0), (-2, 0), (0, 2), (0, -2)]
                    .iter()
                    .any(|&(dx, dz)| height_at(lx + dx, lz + dz) - height >= CLIFF_STEP);

            // Clay and gravel, the two deposits water leaves, and the
            // scree a cliff leaves.
            //
            // After the biome and the slope have had their say, because
            // neither is a *climate*: they are what the water did here,
            // and what the water did depends on where the water is. Clay
            // wants the still shallows and the flat ground just above
            // them; gravel wants the opposite -- a bed that ran fast, or
            // a slope that has shed everything finer than a stone.
            // The free geometric tests run first and the noise runs
            // last, once: most land columns are neither near water nor
            // on a bank slope, and they should not pay two Perlin
            // samples to find that out.
            //
            // The waterline is the column's own rather than the sea's,
            // so a lake shore is a shore and gets the clay a shore
            // gets, and a lake bed is a shallows and gets what the surf
            // zone gets -- clay in one pond, gravel in the next, sand
            // in most. That is what makes wading into a pond worth
            // doing once.
            let near_water = height <= water + 2;
            let clay_site = near_water && slope < BANK_SLOPE;
            // **Gravel only where water left it.** A bank slope used to
            // qualify too, and so every hillside in the mountains carried
            // loose patches that slid out from under a player's feet and
            // read as litter on the rock -- "убери блоки гравия с гор".
            // The slope's rubble is the scree below, and it is stone now.
            let gravel_site = near_water;
            if (clay_site || gravel_site || cliff_foot) && rocky_shore.is_none() {
                let deposit = gen.deposit(gx, gz);
                if clay_site && deposit > CLAY_DEPOSIT {
                    surface.top = BLOCK_CLAY;
                    surface.filler = BLOCK_CLAY;
                    surface.soil = 3;
                } else if gravel_site && deposit < GRAVEL_DEPOSIT {
                    surface.top = BLOCK_GRAVEL;
                    surface.filler = BLOCK_GRAVEL;
                    surface.soil = 2;
                } else if cliff_foot && !near_water && deposit < SCREE_DEPOSIT {
                    // Scree: what a face sheds, lying where it landed.
                    // A patch rather than a strip, because the deposit
                    // field decides.
                    //
                    // **Rubble, not gravel.** It was gravel, and gravel
                    // falls: a mountain's every cliff foot was a patch
                    // that collapsed into the hole a player dug beside it,
                    // and the player asked for the gravel off the
                    // mountains. Cobble is the same broken rock that does
                    // not run, and it is what a player breaks it into
                    // anyway.
                    surface.top = BLOCK_COBBLESTONE;
                    surface.filler = BLOCK_COBBLESTONE;
                    surface.soil = 2;
                }
            }

            // **The margin of a river**, after the deposits, because it is
            // the finer of the two and the one a player stands on: the bed,
            // and a dry column with the river's water against it on any of
            // eight sides. See `banks::river_margin` for what it lays and why
            // a ring of sand was not a river's edge. The eight reads are of
            // the ring this tile already holds; the field is sampled only
            // for the columns that pass them.
            if dug == 0 && water == SEA_LEVEL {
                let river_water = |lx: i32, lz: i32| wet(lx, lz) && water_of(lx, lz) == SEA_LEVEL;
                let bed = biome == Biome::River && height < SEA_LEVEL;
                let bank = !bed
                    && (SEA_LEVEL..=SEA_LEVEL + 4).contains(&height)
                    && !matches!(biome, Biome::Beach | Biome::Ocean)
                    && [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (-1, -1), (1, -1), (-1, 1)]
                        .iter()
                        .any(|&(dx, dz)| river_water(lx + dx, lz + dz));
                if bed || bank {
                    if let Some(margin) = gen.river_margin(gx, gz, height - SEA_LEVEL, biome) {
                        surface = margin;
                    }
                }
            }

            // **The soil under the turf is the climate's** (`ground`): the
            // plain dirt a biome's surface names becomes the earth that
            // climate makes. Only where the surface still says dirt, so clay,
            // peat, gravel and a stripped bank stay what earlier rules made
            // them. The mountains and the river keep plain dirt.
            {
                use crate::types::{
                    BLOCK_ANDOSOL, BLOCK_CHERNOZEM, BLOCK_GLEY, BLOCK_LATERITE, BLOCK_LOAM, BLOCK_LOESS,
                    BLOCK_PERMAFROST, BLOCK_PODZOL, BLOCK_RENDZINA, BLOCK_SOLONCHAK,
                };
                let soil = match biome {
                    _ if !ground_on() => None,
                    Biome::Forest => Some(BLOCK_LOAM),
                    // The steppe's black earth, and loess where the wind laid
                    // it: the same strata field at its own offset.
                    Biome::Plains | Biome::Steppe => Some(
                        if gen.fbm(&gen.strata_noise, gx as f64 + 2203.0, gz as f64 - 1409.0, 0.008, 1) > 0.25 {
                            BLOCK_LOESS
                        } else {
                            BLOCK_CHERNOZEM
                        },
                    ),
                    Biome::Taiga => Some(BLOCK_PODZOL),
                    Biome::Savanna => Some(BLOCK_LATERITE),
                    Biome::Swamp => Some(BLOCK_GLEY),
                    // Rendzina is the soil of chalk and limestone, which is
                    // what downs are made of.
                    Biome::BirchForest | Biome::Hills => Some(BLOCK_RENDZINA),
                    Biome::DeadForest => Some(BLOCK_ANDOSOL),
                    Biome::Tundra => Some(BLOCK_PERMAFROST),
                    _ => None,
                };
                if let Some(soil) = soil {
                    if surface.filler == BLOCK_DIRT {
                        surface.filler = soil;
                    }
                    // The top only where bare earth *is* the biome's face -- a
                    // dead forest's. Elsewhere a dirt top is silt on a lake
                    // bed or a stripped bank, which is not the climate's soil.
                    if surface.top == BLOCK_DIRT && biome == Biome::DeadForest {
                        surface.top = soil;
                    }
                }
                // **A salt flat in the desert**: the low, flat floor of a dry
                // basin, in patches off the same kind of slow field.
                if biome == Biome::Desert
                    && ground_on()
                    && surface.top == BLOCK_SAND
                    && height <= SEA_LEVEL + 6
                    && gen.fbm(&gen.strata_noise, gx as f64 - 911.0, gz as f64 - 2687.0, 0.03, 1) > 0.3
                {
                    surface.top = BLOCK_SOLONCHAK;
                }
            }

            // **The alluvial clay**, after every rule that decides what the
            // surface is made of and before the rock under it, because it
            // takes layers from both. See `clay_bed`.
            //
            // **The tallest step up to a neighbour**, off the heights
            // already in hand, as the slope is. Read from the ground as it
            // stood before a pool was dug into it -- both sides of the
            // comparison -- because what the number is asking is whether
            // this is the floor of a basin or the side of a hill, and a
            // hole a hand's depth across answers neither.
            let uphill = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                .iter()
                .map(|&(dx, dz)| height_at(lx + dx, lz + dz) - height_at(lx, lz))
                .max()
                .unwrap_or(0);
            // **A tor is bare rock** (`landforms::tor`), top and sides: a
            // knob of turf is a hummock, and the tor is there to be seen
            // from the next hill. Laid as a face first, so the stratum and
            // the rubble read it as the cliff it is, and the living rock
            // itself put on top after them.
            let tor = height > water && gen.on_a_tor(gx, gz);
            if tor {
                surface = Surface { top: BLOCK_COBBLESTONE, filler: BLOCK_STONE, soil: 1 };
            }
            // **A moraine, a lava flow, a cinder cone, a black beach**
            // (`glacial`, `volcanoes`): what the ice and the volcanoes laid
            // there, over the biome's own ground. Dry ground and the beach
            // only; the bed of the water is the water's.
            if height >= water.min(SEA_LEVEL) && gen.ice_and_fire() {
                if let Some(laid) = gen.volcanic_surface(gx, gz, surface).or_else(|| gen.glacial_surface(gx, gz)) {
                    surface = laid;
                }
            }
            let clay_bed = if tor { 0 } else { gen.clay_bed(gx, gz, height, water, uphill, biome) };
            // The soil over it cut back to a skin, so the band is within
            // reach of a spade and of every bank that is cut. Peat keeps
            // its depth: see `CLAY_BED_SOIL`.
            if clay_bed > 0 && surface.filler != BLOCK_PEAT {
                surface.soil = surface.soil.min(CLAY_BED_SOIL);
            }

            let (rock, rock_depth, granite_from) = gen.stratum(gx, gz, biome, surface);

            // **Rubble in the stone it broke off** (`ground::rubble_of`): a
            // river bed over shale is shale gravel, the scree under a
            // granite face granite cobble, a quartzite desert white sand.
            // After the stratum, which reads the surface's sand as it was.
            // Plain stone's rubble is the common rubble, so a column over
            // stone is untouched.
            if rock != BLOCK_STONE && ground_on() {
                use crate::ground::{rubble_of, Form};
                let remap = |id: BlockId| match id {
                    BLOCK_GRAVEL => rubble_of(rock, Form::Gravel),
                    BLOCK_COBBLESTONE => rubble_of(rock, Form::Cobble),
                    // Sand only in a desert over quartzite: a beach's sand is
                    // the sea's, carried from everywhere.
                    BLOCK_SAND if biome == Biome::Desert => rubble_of(rock, Form::Sand),
                    other => other,
                };
                surface.top = remap(surface.top);
                surface.filler = remap(surface.filler);
            }
            if tor {
                surface.top = rock;
                surface.filler = rock;
            }
            // The wave-cut platform is the bed of the country itself, cut
            // flat: the stratum's own rock, as a tor's is.
            if rocky_shore.is_some_and(|shore| shore.top == BLOCK_STONE) {
                surface.top = rock;
                surface.filler = rock;
            }
            // **Scree in a wet country is mossy on top** -- the one cell of
            // it the sky sees. The column's data, so it costs the fill loop
            // nothing.
            if biome.grows_moss() && crate::ground::rock_of(surface.top).is_some_and(|(_, f)| f == Some(crate::ground::Form::Cobble)) {
                surface.top = crate::ground::with_moss(surface.top);
            }

            // The cave seal: the crust under standing water, and the
            // wall beside it. Any wet column among this one and its
            // four neighbours contributes the band from two below its
            // bed to the top of its water, and the union is what the
            // carver leaves alone. For a sea-floor column that is the
            // three cells of crust it always had; for the bank of a
            // lake it is the wall the water leans on, which is new --
            // and it is why a lake can be dug into a hillside that has
            // caves in it.
            let mut seal = (i32::MAX, i32::MIN);
            for (dx, dz) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
                if wet(lx + dx, lz + dz) {
                    // The pool's own bed and brim, so a cave cannot open the
                    // floor of a swamp pool any more than a lake's.
                    seal.0 = seal.0.min(ground_at(lx + dx, lz + dz) - 2);
                    seal.1 = seal.1.max(water_of(lx + dx, lz + dz));
                }
            }

            let beds = gen.beds_at(gx, gz, granite_from);

            columns.push(Column {
                height,
                biome,
                surface,
                slope,
                water,
                rock,
                rock_depth,
                granite_from,
                beds,
                clay_bed,
                rocky_shore: rocky_shore.is_some(),
                seal,
            });
        }
    }
    ColumnTile {
        columns: columns.into_boxed_slice(),
    }
}

impl ColumnCache {
    fn build(gen: &WorldGen, origin_x: i32, origin_z: i32) -> Self {
        // A chunk's cache is a window onto the tiled world: the chunk's
        // own tile plus whatever of the eight around it the feature
        // margin reaches into. Assembling it is a row copy per
        // overlapping tile, and the columns themselves were worked out
        // by whichever chunk reached that tile first.
        const {
            assert!(
                FEATURE_MARGIN < TILE,
                "a feature margin wider than a tile would reach past the eight neighbours"
            )
        };
        debug_assert!(
            origin_x.rem_euclid(TILE) == 0 && origin_z.rem_euclid(TILE) == 0,
            "a column cache is built for a chunk, and a chunk is tile-aligned"
        );
        let (tx0, tz0) = (origin_x.div_euclid(TILE), origin_z.div_euclid(TILE));

        let blank = Column {
            height: 0,
            biome: Biome::Plains,
            surface: surface_for(0, Biome::Plains, 0.0),
            slope: 0.0,
            water: SEA_LEVEL,
            rock: BLOCK_STONE,
            rock_depth: 0,
            granite_from: i32::MAX,
            beds: Beds::NONE,
            clay_bed: 0,
            rocky_shore: false,
            seal: (i32::MAX, i32::MIN),
        };
        let mut columns = vec![blank; (CACHE_SPAN * CACHE_SPAN) as usize];
        for dz in -1..=1 {
            for dx in -1..=1 {
                // Where this tile lands in the window, in window
                // coordinates. The middle tile fills the middle 16x16;
                // the corners contribute a `FEATURE_MARGIN` square each.
                let tile_x0 = dx * TILE + FEATURE_MARGIN;
                let tile_z0 = dz * TILE + FEATURE_MARGIN;
                let x_from = tile_x0.max(0);
                let x_to = (tile_x0 + TILE).min(CACHE_SPAN);
                let z_from = tile_z0.max(0);
                let z_to = (tile_z0 + TILE).min(CACHE_SPAN);
                if x_from >= x_to || z_from >= z_to {
                    continue;
                }
                column_tile_with(gen, tx0 + dx, tz0 + dz, |tile| {
                    for z in z_from..z_to {
                        let src = ((z - tile_z0) * TILE + (x_from - tile_x0)) as usize;
                        let dst = (z * CACHE_SPAN + x_from) as usize;
                        let run = (x_to - x_from) as usize;
                        columns[dst..dst + run].copy_from_slice(&tile[src..src + run]);
                    }
                });
            }
        }
        Self { columns }
    }

    /// `lx`/`lz` are chunk-local and may run one canopy radius outside
    /// the chunk, which is exactly the area this covers.
    fn at(&self, lx: i32, lz: i32) -> Column {
        let x = (lx + FEATURE_MARGIN).clamp(0, CACHE_SPAN - 1);
        let z = (lz + FEATURE_MARGIN).clamp(0, CACHE_SPAN - 1);
        self.columns[(z * CACHE_SPAN + x) as usize]
    }
}

/// One nodule of flint per this many columns, by what the ground is and
/// what rock lies under it.
///
/// Rock first, because that is where flint forms and where the ground
/// has nothing on it to hide a nodule; then sand, which is what a
/// nodule washed out of a bank ends up lying on; then everywhere else,
/// where it is rare enough to be worth stopping for.
///
/// **And limestone is the rock it forms in.** Flint is silica that
/// gathered into nodules inside chalk and limestone as they were laid
/// down; it is not found in granite because granite never had any. So
/// where the rock under a bared slope is limestone the nodules lie
/// two and a half times as thick, and a knapper who has learnt that
/// walks toward the pale rock rather than combing every cliff alike.
/// That is the whole mechanic: knowing where to look is a skill the
/// world rewards, and the reward is a stone age that goes faster the
/// second time.
///
/// `rock` is the column's upper stratum (see `stratum`), not the block
/// under the nodule: a bared slope is cobble on top whatever the rock
/// beneath, and it is the rock beneath that decides.
fn flint_spacing(ground: crate::types::BlockId, rock: crate::types::BlockId) -> u32 {
    // Any rock's cobble or pebble is ground as cobble is; any new rock is
    // bare stone (`ground::as_common`).
    match crate::ground::as_common(ground) {
        BLOCK_STONE | BLOCK_COBBLESTONE | BLOCK_LIMESTONE | BLOCK_SANDSTONE | BLOCK_GRANITE => {
            // ...and chalk is where flint grows, as limestone is.
            if rock == BLOCK_LIMESTONE || rock == crate::types::BLOCK_CHALK {
                12
            } else {
                30
            }
        }
        BLOCK_SAND => 64,
        _ => 150,
    }
}

/// Whether a block is one of the rocks the generator lays under the
/// soil -- the thing caves are cut through, ore replaces and a cave
/// floor is made of. Cobble is not: it is a *surface*, the weathered
/// skin on a bared slope, and nothing that asks this question about a
/// buried cell should find it there.
fn is_rock(id: crate::types::BlockId) -> bool {
    matches!(
        id,
        BLOCK_STONE | BLOCK_SANDSTONE | BLOCK_LIMESTONE | BLOCK_GRANITE
    )
    // ...and the ten rocks `ground` added, save gabbro, which is a dyke's as
    // basalt is and is left out for basalt's reason.
    // A range, not a scan: this is asked of every buried cell.
    || ((crate::types::BLOCK_SHALE..=crate::types::BLOCK_TUFF).contains(&id) && id != crate::types::BLOCK_GABBRO)
}

/// One noise field of the generator: Perlin noise over the permutation table
/// its seed makes.
///
/// **The `noise` crate's own `Perlin`, opened up.** `Perlin::new(seed)` is
/// exactly this table and exactly `perlin_2d`/`perlin_3d` over it, so every
/// sample an older world reads is the number it always read; what the
/// crate's type hides is the table, and a planet needs it to close a field
/// round its lap (`planet::Lap::noise2`) with the very gradients the plane
/// had -- the same field, periodic, rather than another field that happens to
/// be.
#[derive(Clone, Copy)]
struct Field {
    table: noise::permutationtable::PermutationTable,
}

impl Field {
    fn new(seed: u32) -> Self {
        Self { table: noise::permutationtable::PermutationTable::new(seed) }
    }
}

impl NoiseFn<f64, 2> for Field {
    #[inline]
    fn get(&self, point: [f64; 2]) -> f64 {
        noise::core::perlin::perlin_2d(point, &self.table)
    }
}

impl NoiseFn<f64, 3> for Field {
    #[inline]
    fn get(&self, point: [f64; 3]) -> f64 {
        noise::core::perlin::perlin_3d(point, &self.table)
    }
}

/// Fractional Brownian motion: several octaves of the same field, each
/// half the amplitude and twice the frequency of the last.
///
/// Returned normalised to roughly -1..1 regardless of octave count, so
/// changing the detail level does not also change the scale of the
/// terrain it drives.
fn fbm(noise: &impl NoiseFn<f64, 2>, x: f64, z: f64, base_frequency: f64, octaves: u32) -> f64 {
    let mut sum = 0.0;
    let mut amplitude = 1.0;
    let mut frequency = base_frequency;
    let mut total = 0.0;
    for _ in 0..octaves {
        sum += noise.get([x * frequency, z * frequency]) * amplitude;
        total += amplitude;
        amplitude *= 0.5;
        frequency *= 2.0;
    }
    if total == 0.0 {
        0.0
    } else {
        (sum / total).clamp(-1.0, 1.0)
    }
}

/// Reads a piecewise-linear curve at `x`.
///
/// Points must be sorted by their input. Outside the ends the curve is
/// flat rather than extrapolated: a noise field occasionally exceeds its
/// nominal range, and extrapolating a terrain curve off the end of its
/// control points is how a spike ends up in the world.
fn spline(points: &[(f64, f64)], x: f64) -> f64 {
    let Some(&(first_x, first_y)) = points.first() else {
        return 0.0;
    };
    if x <= first_x {
        return first_y;
    }
    for window in points.windows(2) {
        let ((x0, y0), (x1, y1)) = (window[0], window[1]);
        if x <= x1 {
            let t = if (x1 - x0).abs() < f64::EPSILON {
                0.0
            } else {
                (x - x0) / (x1 - x0)
            };
            return y0 + (y1 - y0) * t;
        }
    }
    points[points.len() - 1].1
}

/// Smooth 0..1 ramp between two edges. `edge0 > edge1` is allowed and
/// gives a falling ramp, which is how "less of this means more of that"
/// is written without a second function.
fn smoothstep(edge0: f64, edge1: f64, x: f64) -> f64 {
    if (edge1 - edge0).abs() < f64::EPSILON {
        return if x < edge0 { 0.0 } else { 1.0 };
    }
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Small integer hash -- deterministic across runs and platforms (unlike
/// `DefaultHasher`, whose output is explicitly not guaranteed stable).
/// The grasses a world's density thins (`WorldGen::grow_meadow`): the
/// meadow's tufts and its high grass, the dry country's straw and every
/// country's own grass. Not the sedge, the reeds or the hop, which are a
/// wetland's and a wood's and not the meadow the step names.
pub fn is_meadow_grass(block: BlockId) -> bool {
    use crate::types::{
        BLOCK_BLUEGRASS, BLOCK_DRY_GRASS, BLOCK_ELEPHANT_GRASS, BLOCK_FEATHER_GRASS, BLOCK_FESCUE, BLOCK_HIGH_GRASS, BLOCK_MARRAM,
        BLOCK_SPINIFEX, BLOCK_TIMOTHY, BLOCK_TUSSOCK_GRASS,
    };
    matches!(
        crate::types::block_kind(block),
        BLOCK_TALL_GRASS
            | BLOCK_HIGH_GRASS
            | BLOCK_DRY_GRASS
            | BLOCK_FEATHER_GRASS
            | BLOCK_BLUEGRASS
            | BLOCK_TIMOTHY
            | BLOCK_TUSSOCK_GRASS
            | BLOCK_FESCUE
            | BLOCK_MARRAM
            | BLOCK_ELEPHANT_GRASS
            | BLOCK_SPINIFEX
    )
}

fn hash2(x: i32, z: i32, seed: u32) -> u32 {
    let mut h = seed ^ 0x9E37_79B9;
    h = h.wrapping_mul(0x85EB_CA6B) ^ (x as u32).wrapping_mul(0xC2B2_AE35);
    h ^= h >> 15;
    h = h.wrapping_mul(0x27D4_EB2F) ^ (z as u32).wrapping_mul(0x165667B1);
    h ^= h >> 13;
    h.wrapping_mul(0x9E37_79B1)
}

/// Writes one block by chunk-local coordinates, which may be outside
/// the chunk.
///
/// Silently skipped when they are: the part that misses belongs to a
/// neighbouring chunk, which is generating it itself from the same
/// inputs. `overwrite` false only fills air.
/// Reads one cell of a chunk being generated, if it is inside it.
///
/// The counterpart of `put_block`, and it exists for one reason: a pass
/// that writes only into air (`overwrite: false`) does not know whether
/// its write landed, and a pass that builds on top of that write has to
/// ask. See `place_deadfall`, where a fungus must not be laid on a cell
/// the trunk failed to claim.
/// Hangs a bracket fungus on the side of the wood at `(lx, ly, lz)`.
///
/// Tries the four flanks in a fixed order and takes the first that is
/// air: a shelf inside a second trunk is a shelf nobody sees, and a
/// deadfall lying against a boulder should carry its fungus on the open
/// side. The facing is found by asking `support_at` which way each one
/// leans, so the picture, the support rule and this pass are one
/// answer rather than three that have to be kept in step.
fn attach_bracket(blocks: &mut [BlockId], lx: i32, ly: i32, lz: i32) {
    use crate::types::{faced, support_at, Facing, BLOCK_BRACKET_FUNGUS};
    for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
        let block = faced(BLOCK_BRACKET_FUNGUS, facing);
        let (dx, _, dz) = support_at(block);
        // The cell the shelf would sit in is on the opposite side of the
        // wood from where it looks for support.
        let (sx, sz) = (lx - dx, lz - dz);
        if read_block(blocks, sx, ly, sz) != Some(crate::types::BLOCK_AIR) {
            continue;
        }
        put_block(blocks, sx, ly, sz, block, false);
        return;
    }
}

/// Is this a cell of a tree's trunk: a log, or -- in a world of branching
/// trees, where a trunk is built of the branch pieces -- a bough?
///
/// **The bough is the case that matters.** The first `place_hives` asked
/// `wood::is_log` alone, and the default world grew no hive at all: its
/// trunks are boughs from the ground up (`branches`), and a log is only the
/// old, straight trees.
fn is_trunk(block: crate::types::BlockId) -> bool {
    crate::wood::is_log(block) || crate::types::is_bough(block)
}

fn read_block(
    blocks: &[crate::types::BlockId],
    lx: i32,
    y: i32,
    lz: i32,
) -> Option<crate::types::BlockId> {
    if lx < 0 || lz < 0 || lx >= CHUNK_SIZE_X as i32 || lz >= CHUNK_SIZE_Z as i32 {
        return None;
    }
    if y < 0 || y >= CHUNK_SIZE_Y as i32 {
        return None;
    }
    Some(blocks[Chunk::index(lx as usize, y as usize, lz as usize)])
}

/// The sea's warmth at a column of a chunk, from the chunk's four corners
/// (`WorldGen::sea_warmth_corners`): a bilinear blend, which along a border
/// reads only the two corners that border shares -- so the neighbour on the
/// other side of it gets the same number. See `WorldGen::place_seabed`.
fn sea_warmth(corners: [f64; 4], lx: i32, lz: i32) -> f64 {
    let side = CHUNK_SIZE_X as f64;
    let (u, v) = (lx as f64 / side, lz as f64 / side);
    let north = corners[0] + (corners[1] - corners[0]) * u;
    let south = corners[2] + (corners[3] - corners[2]) * u;
    north + (south - north) * v
}

fn put_block(
    blocks: &mut [crate::types::BlockId],
    lx: i32,
    y: i32,
    lz: i32,
    id: crate::types::BlockId,
    overwrite: bool,
) {
    if lx < 0 || lz < 0 || lx >= CHUNK_SIZE_X as i32 || lz >= CHUNK_SIZE_Z as i32 {
        return;
    }
    if y < 0 || y >= CHUNK_SIZE_Y as i32 {
        return;
    }
    let index = Chunk::index(lx as usize, y as usize, lz as usize);
    if overwrite || blocks[index] == BLOCK_AIR {
        blocks[index] = id;
    }
}

/// Writes one tree into a chunk's block array.
///
/// `lx`/`lz` are chunk-local and may be **outside** the chunk: this is
/// how a tree rooted next door drops its canopy over the border. Every
/// write is bounds-checked and silently skipped, so the parts that miss
/// simply belong to the neighbouring chunk, which is generating them
/// itself from the same inputs.
/// Writes one bush: a few blocks of leaves standing on the ground.
///
/// Four shapes off `shape`, which is two bits of the hash that placed
/// it. Every write goes through the same bounds-checked `put_block` the
/// trees use, so the part of a bush that belongs to the next chunk is
/// simply dropped here and written there.
///
/// Nothing is overwritten: a bush yields to a trunk, to a boulder and
/// to anything else already standing, which is why this pass runs after
/// the trees and why a bush never grows through one.
fn place_bush(
    blocks: &mut [crate::types::BlockId],
    lx: i32,
    ground: i32,
    lz: i32,
    shape: u32,
    leaves: BlockId,
) {
    let base = ground + 1;
    if base + 3 >= CHUNK_SIZE_Y as i32 {
        return;
    }
    let mut leaf = |dx: i32, dy: i32, dz: i32| {
        put_block(blocks, lx + dx, base + dy, lz + dz, leaves, false);
    };
    match shape {
        // A hazel: low, wide, and the thing that actually blocks a
        // wood. Three across at the bottom with the corners off, two
        // across on top.
        0 => {
            for dz in -1..=1 {
                for dx in -1..=1 {
                    if dx != 0 && dz != 0 {
                        continue;
                    }
                    leaf(dx, 0, dz);
                }
            }
            leaf(0, 1, 0);
            leaf(1, 1, 0);
        }
        // A sapling that never made it: one column, three tall, with a
        // shoulder halfway up. Reads as scrub rather than as a tree
        // precisely because there is no trunk in it.
        1 => {
            for dy in 0..3 {
                leaf(0, dy, 0);
            }
            leaf(1, 1, 0);
            leaf(0, 1, -1);
        }
        // A dome: the biggest of the four, three across and three tall
        // with every corner off. This is the one a player hides behind.
        2 => {
            for dz in -1i32..=1 {
                for dx in -1i32..=1 {
                    if dx.abs() + dz.abs() == 2 {
                        continue;
                    }
                    leaf(dx, 0, dz);
                    leaf(dx, 1, dz);
                }
            }
            leaf(0, 2, 0);
        }
        // A clump: two by two, one tall, with one block sitting on it.
        // The small one, and the reason the other three do not have to
        // be small.
        _ => {
            leaf(0, 0, 0);
            leaf(1, 0, 0);
            leaf(0, 0, 1);
            leaf(1, 0, 1);
            leaf(0, 1, 0);
        }
    }
}

// ---- savanna ----

/// Which way an acacia leans, as a step across a corner.
///
/// **Across a corner rather than square to a face**, and that is most of
/// what makes the stem read as crooked. A step along an axis is a jog --
/// two straight posts standing side by side -- while a step across a
/// corner joins the two runs of trunk at an edge, which is the nearest a
/// grid of cubes comes to a bend.
///
/// Its own function because `place_trees` asks the same question before
/// it builds the tree, to look at the ground the stem leans over.
fn acacia_lean(variant: u32) -> (i32, i32) {
    match (variant >> 9) & 3 {
        0 => (1, 1),
        1 => (1, -1),
        2 => (-1, 1),
        _ => (-1, -1),
    }
}

/// An acacia: a short stem that leans or forks, and a wide, thin plate of
/// leaves held up flat on the end of it.
///
/// ```text
///    ^^^^^^^^^        the plate: nine across, one deep at the rim and
///      ^^^^^          two over the middle, with a ragged edge
///       |
///      /              the bend: one step across a corner
///     |               the stem, two or three blocks of it
/// ```
///
/// **Why it is not `place_tree` with a flatter ball.** Every broadleaf
/// here hides its trunk under its crown and stands the crown over its
/// root, and a savanna tree is recognised by doing neither. What a player
/// sees from across a plain is a flat top with daylight under it and a
/// stem that is not straight; take away the lean and it is a mushroom,
/// take away the flatness and it is an oak. Both halves are structure, so
/// both are in the builder rather than in numbers handed to another one.
///
/// Two forms, about half the trees each:
///
/// * **leaning** -- one stem, a step across a corner two or three blocks
///   up, and on half of them a second step back along an axis: the
///   one-plate tree.
/// * **forked** -- the stem splits at the bend into two limbs that lean
///   apart, a full plate on the long one and a small plate on the short
///   one, which reaches twice as far out. From a distance that is a
///   crown with a notch in it, the other acacia a person pictures.
///
/// **The ragged rim is hashed from the tree's own variant and the cell's
/// offset**, never from the world position, so the chunk that draws a
/// plate's east half and the chunk that draws its west half agree about
/// which rim leaves are missing without either knowing about the other --
/// the contract `place_trees` describes for every tree.
///
/// **Every log stands on the one below it or across a corner from it.**
/// That is the step `felling` follows up a crooked stem, and
/// `every_log_of_an_acacia_stands_on_the_one_below_it_or_across_a_corner`
/// holds the builder to it.
///
/// Every cell lies within `ACACIA_REACH` of the root on each axis;
/// `no_part_of_an_acacia_lands_further_than_the_generator_looks` checks
/// that against this code rather than against the arithmetic above.
#[allow(clippy::too_many_arguments)] // a shape, a place and a material
fn place_acacia(
    blocks: &mut [crate::types::BlockId],
    lx: i32,
    ground: i32,
    lz: i32,
    trunk_height: i32,
    canopy_radius: i32,
    variant: u32,
    (log, leaves): (BlockId, BlockId),
) {
    let top = ground + trunk_height;
    // The plate is two layers over the last log.
    if top + 2 >= CHUNK_SIZE_Y as i32 {
        return;
    }

    let mut put = |x: i32, y: i32, z: i32, id: crate::types::BlockId, overwrite: bool| {
        if x < 0 || z < 0 || x >= CHUNK_SIZE_X as i32 || z >= CHUNK_SIZE_Z as i32 {
            return; // belongs to a neighbouring chunk
        }
        if y < 0 || y >= CHUNK_SIZE_Y as i32 {
            return;
        }
        let index = Chunk::index(x as usize, y as usize, z as usize);
        if overwrite || blocks[index] == BLOCK_AIR {
            blocks[index] = id;
        }
    };

    let (sx, sz) = acacia_lean(variant);
    let forked = (variant >> 7) & 1 == 1;
    // Where the stem leaves the vertical: two or three blocks up, and
    // never so high that the limb above the bend has less than two.
    let bend = (ground + 2 + ((variant >> 12) & 1) as i32).min(top - 2);

    // A plate: a flat disc, one layer at the rim and two over the middle.
    //
    // `dx² + dz² <= r² + 1` is the rounder of the two integer circles.
    // `<= r²` leaves a single leaf standing proud at each compass point,
    // which from above is a plus sign laid on a disc. A rim leaf goes
    // missing one time in three, and that is the ragged edge.
    let mut plate = |cx: i32, cy: i32, cz: i32, radius: i32, salt: u32| {
        for dz in -radius..=radius {
            for dx in -radius..=radius {
                let d = dx * dx + dz * dz;
                if d > radius * radius + 1 {
                    continue;
                }
                let rim = d > (radius - 1) * (radius - 1) + 1;
                if rim && hash2(dx, dz, variant ^ salt).is_multiple_of(3) {
                    continue;
                }
                put(cx + dx, cy, cz + dz, leaves, false);
                // The dome over the middle, on a plate big enough for one.
                // Without it the plate is a sheet one leaf thick, which
                // from under it reads as a ceiling rather than a crown.
                if radius >= 3 && d <= (radius - 2) * (radius - 2) + 1 {
                    put(cx + dx, cy + 1, cz + dz, leaves, false);
                }
            }
        }
    };

    // Plates first and wood after, so a log overwrites any leaf a plate
    // put in its way -- the order `place_tree` uses.
    if forked {
        // The short limb reaches twice as far out as the long one leans,
        // which is what opens the notch between the two plates; a block
        // lower, so the small plate sits under the big one's edge rather
        // than merging into it. Never lower than two above the bend, or
        // the small plate would have no log of its own to stand on.
        let short_top = (top - 1).max(bend + 2);
        plate(lx + sx, top + 1, lz + sz, canopy_radius, 0);
        plate(lx - 2 * sx, short_top + 1, lz - 2 * sz, (canopy_radius - 2).max(1), 0x5A11);
        for y in ground + 1..=bend {
            put(lx, y, lz, log, true);
        }
        for y in bend + 1..=top {
            put(lx + sx, y, lz + sz, log, true);
        }
        put(lx - sx, bend + 1, lz - sz, log, true);
        for y in bend + 2..=short_top {
            put(lx - 2 * sx, y, lz - 2 * sz, log, true);
        }
    } else {
        // Half the leaning trees step back along one axis a block after
        // the bend: a dog-leg rather than a lean, and the plate lands
        // over the side of the root instead of past its corner.
        let back = (variant >> 13) & 1 == 1;
        let (hx, hz) = if back { (0, sz) } else { (sx, sz) };
        plate(lx + hx, top + 1, lz + hz, canopy_radius, 0);
        for y in ground + 1..=bend {
            put(lx, y, lz, log, true);
        }
        put(lx + sx, bend + 1, lz + sz, log, true);
        for y in bend + 2..=top {
            put(lx + hx, y, lz + hz, log, true);
        }
    }
}

/// How few apples an apple tree carries: fruiting leaves, the rest of the
/// crown plain. See `FRUIT_MOST`.
pub const FRUIT_FEWEST: usize = 5;

/// ...and how many.
///
/// **A count for the tree, not a share of its leaves.** One leaf in eight
/// was the obvious shape and it cannot keep a promise about a tree: a
/// birch's small crown rolls two and an old tree's great one fifteen, and
/// "how many apples does a tree have" stops being a thing a player learns.
/// A count chosen per tree and spent on its leaves is five to seven on
/// every crown in the world. Five to seven is what the player asked for.
pub const FRUIT_MOST: usize = 7;

/// Where `fruit_cells` draws a tree on its own: the middle of a chunk-sized
/// array, two cells above its floor. The middle, because an old tree
/// reaches `OLD_TREE_REACH` either side of its root and every cell of it
/// has to land inside sixteen columns.
const ALONE: (i32, i32, i32) = (8, 2, 8);

/// ...and how far over that floor a tree can reach: the tallest bole, its
/// crown, and a margin. The tallest of either scale's old trees
/// (`scale::EARTH_OLD_TRUNK`): a canvas sized for the regional bole would
/// cut the crown off an Earth-scale one, and the apples would be chosen on
/// the trunk.
const ALONE_HEIGHT: i32 = if OLD_TRUNK_TALLEST > scale::EARTH_OLD_TRUNK.1 {
    OLD_TRUNK_TALLEST + 6
} else {
    scale::EARTH_OLD_TRUNK.1 + 6
};

thread_local! {
    /// The array `fruit_cells` draws in, left empty after every use. One
    /// per thread rather than one per tree: a chunk-sized allocation for
    /// every apple tree, in every chunk that can see it, is a cost the
    /// tree pass has been measured free of and would not be.
    static ALONE_TREE: std::cell::RefCell<Vec<BlockId>> =
        std::cell::RefCell::new(vec![BLOCK_AIR; CHUNK_VOLUME]);
}

/// Which leaves of an apple tree carry its fruit, as offsets from the
/// ground under its root.
///
/// `draw` puts the tree into a block array with its root at the given
/// place, in plain apple leaves, as the tree pass draws it. The fruit is
/// chosen on the tree **drawn alone** rather than on the chunk, because
/// the chunk is wrong twice:
///
/// - **it holds only part of the tree.** A crown over a border is drawn by
///   both chunks, each its own half, and a count chosen from what each
///   could see would be two counts. Alone, it is the same tree to both
///   sides, so both choose the same cells and each hangs the ones inside
///   it -- five to seven between them, wherever the border cuts;
/// - **it holds other trees.** A neighbour's crown grown into this one
///   hides which leaves are on the outside.
///
/// Which leaves: those with open air beside them -- **on the outside**, to
/// be seen from a few blocks off -- and of those the lowest rows first, as
/// many rows as hold twice the most apples, so there is a choice and it is
/// made within reach of somebody standing on the ground. The tree's own
/// hash (`salt`) then picks how many and which.
///
/// Rejected: working out each shape's outside cells by formula. Four
/// shapes, four formulas, and the day one shape changes its apples hang in
/// the air beside it. Drawing the tree is the formula.
fn fruit_cells(salt: u32, draw: impl FnOnce(&mut [BlockId], i32, i32, i32)) -> Vec<(i32, i32, i32)> {
    ALONE_TREE.with(|scratch| {
        let mut scratch = scratch.borrow_mut();
        let (ax, ag, az) = ALONE;
        let top = ag + ALONE_HEIGHT;
        draw(&mut scratch, ax, ag, az);

        let mut outside: Vec<(i32, i32, i32)> = Vec::new();
        let at = |x: i32, y: i32, z: i32| {
            if x < 0 || z < 0 || x >= CHUNK_SIZE_X as i32 || z >= CHUNK_SIZE_Z as i32 {
                return BLOCK_AIR;
            }
            scratch[Chunk::index(x as usize, y as usize, z as usize)]
        };
        // Bottom row first, which is the order the rows are chosen in.
        for y in ag..=top {
            for z in 0..CHUNK_SIZE_Z as i32 {
                for x in 0..CHUNK_SIZE_X as i32 {
                    if block_kind(at(x, y, z)) != BLOCK_APPLE_LEAVES {
                        continue;
                    }
                    let open = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                        .iter()
                        .any(|&(dx, dz)| at(x + dx, y, z + dz) == BLOCK_AIR);
                    if open {
                        outside.push((x - ax, y - ag, z - az));
                    }
                }
            }
        }
        scratch[Chunk::index(0, ag as usize, 0)..Chunk::index(0, top as usize + 1, 0)].fill(BLOCK_AIR);

        let mut rows = 0;
        while rows < outside.len() && rows < 2 * FRUIT_MOST {
            let row = outside[rows].1;
            rows += outside[rows..].iter().take_while(|cell| cell.1 == row).count();
        }
        outside.truncate(rows);
        // Hashed with the cell as the tie-break, so two cells that hash
        // alike are still in one order on both sides of a border.
        outside.sort_unstable_by_key(|&(x, y, z)| (hash2(x + 64 * y, z, salt), x, y, z));
        let spread = (FRUIT_MOST - FRUIT_FEWEST + 1) as u32;
        outside.truncate(FRUIT_FEWEST + (salt % spread) as usize);
        outside
    })
}

/// Hangs the fruit `fruit_cells` chose on the tree as this chunk holds it.
///
/// **Over any canopy leaf, not only this tree's own.** Where a neighbour's
/// crown was drawn first, its leaf is in the cell and this tree's never
/// went in; the apple is still this tree's, and hanging it there is what
/// keeps the count. What does take one is wood: a later tree's trunk
/// written through the cell. That is a trunk standing inside this crown --
/// the rarest thing a wood grows, and the least wrong place in it for an
/// apple to be missing.
fn hang_fruit(blocks: &mut [BlockId], lx: i32, ground: i32, lz: i32, fruit: &[(i32, i32, i32)]) {
    for &(dx, dy, dz) in fruit {
        let (x, y, z) = (lx + dx, ground + dy, lz + dz);
        if read_block(blocks, x, y, z).is_some_and(crate::types::is_canopy) {
            put_block(blocks, x, y, z, BLOCK_APPLE_LEAVES_FRUIT, true);
        }
    }
}

fn place_tree(
    blocks: &mut [crate::types::BlockId],
    lx: i32,
    ground: i32,
    lz: i32,
    trunk_height: i32,
    canopy_radius: i32,
    (log, leaves): (BlockId, BlockId),
) {
    let top = ground + trunk_height;
    if top + 2 >= CHUNK_SIZE_Y as i32 {
        return;
    }

    let mut put = |x: i32, y: i32, z: i32, id: crate::types::BlockId, overwrite: bool| {
        if x < 0 || z < 0 || x >= CHUNK_SIZE_X as i32 || z >= CHUNK_SIZE_Z as i32 {
            return; // belongs to a neighbouring chunk
        }
        if y < 0 || y >= CHUNK_SIZE_Y as i32 {
            return;
        }
        let index = Chunk::index(x as usize, y as usize, z as usize);
        if overwrite || blocks[index] == BLOCK_AIR {
            blocks[index] = id;
        }
    };

    // A canopy radius of zero is a dead tree: bare trunk, nothing on
    // top. Without this the taper below would still put a single leaf
    // block on the end of it, which reads as a tree wearing a hat.
    if canopy_radius > 0 {
        // Canopy first, so the trunk overwrites any leaf that lands on
        // it.
        for dy in -2..=2 {
            let y = top + dy;
            // Widest in the middle, tapering to a point: a cylinder of
            // leaves reads as a lollipop, which is what the old fixed
            // radius produced.
            let radius = match dy {
                -2 | -1 => canopy_radius,
                0 => canopy_radius - 1,
                _ => canopy_radius - 2,
            };
            if radius < 0 {
                continue;
            }
            for dz in -radius..=radius {
                for dx in -radius..=radius {
                    // Round the corners off, or every tree is a stack of
                    // squares seen from above.
                    if dx.abs() == radius && dz.abs() == radius && radius > 0 {
                        continue;
                    }
                    put(lx + dx, y, lz + dz, leaves, false);
                }
            }
        }
    }

    for y in ground + 1..=top {
        put(lx, y, lz, log, true);
    }
}

/// Leave one snag in four stripped clean. On the others the foot stays a
/// log, but the shaft and broken limbs are connected branch pieces: an oak
/// twig next to a plain log does not reach its bark (`branch::joins`).
/// The hash belongs to the root, not the chunk drawing the tip across a seam.
fn burnt_snag(blocks: &mut [BlockId], x: i32, ground: i32, z: i32, height: i32, variant: u32) {
    if variant >> 30 == 0 || height < 4 || ground + height + 2 >= CHUNK_SIZE_Y as i32 {
        return;
    }
    let piece = crate::types::branch;
    for level in 2..=height {
        put_block(blocks, x, ground + level, z, piece(branches::trunk_width(level, height)), true);
    }
    let dirs = [(1, 0), (0, 1), (-1, 0), (0, -1)];
    let dir = ((variant >> 8) & 3) as usize;
    let upper = height - ((variant >> 12) & 1) as i32;
    let (dx, dz) = dirs[dir];
    put_block(blocks, x + dx, ground + upper, z + dz, piece(6), false);
    if variant & (1 << 16) != 0 {
        let (dx, dz) = dirs[(dir + 1 + ((variant >> 18) % 3) as usize) % 4];
        put_block(blocks, x + dx, ground + (upper - 2).max(2), z + dz, piece(8), false);
    }
}

/// A fir: rings of branches from low on the trunk, narrowing to a point.
///
/// **Why it is not `place_tree` with a smaller radius.** A broadleaf is
/// a bare trunk with a ball of leaves balanced on the end, and every
/// parameter of it describes that ball. A fir has no ball: it is widest
/// near the bottom, it narrows the whole way up, and the branches start
/// low enough that the trunk is barely visible. Those are different
/// shapes, not the same shape at two sizes -- and the shape is the whole
/// of what tells a cold forest from a temperate one from any distance
/// where you cannot make out a single leaf.
///
/// The rings alternate wide and narrow rather than shrinking one block
/// at a time, which is what gives a fir its layered look; a smooth cone
/// reads as a triangle drawn in blocks. The offset comes from the same
/// hash the trunk height does, so neighbouring trees are not all in
/// step, and the same tree is the same every time the chunk is built.
#[allow(clippy::too_many_arguments)] // a shape, a place and a material
fn place_conifer(
    blocks: &mut [crate::types::BlockId],
    lx: i32,
    ground: i32,
    lz: i32,
    trunk_height: i32,
    canopy_radius: i32,
    variant: u32,
    (log, leaves): (BlockId, BlockId),
) {
    let top = ground + trunk_height;
    if top + 1 >= CHUNK_SIZE_Y as i32 {
        return;
    }

    let mut put = |x: i32, y: i32, z: i32, id: crate::types::BlockId, overwrite: bool| {
        if x < 0 || z < 0 || x >= CHUNK_SIZE_X as i32 || z >= CHUNK_SIZE_Z as i32 {
            return; // belongs to a neighbouring chunk
        }
        if y < 0 || y >= CHUNK_SIZE_Y as i32 {
            return;
        }
        let index = Chunk::index(x as usize, y as usize, z as usize);
        if overwrite || blocks[index] == BLOCK_AIR {
            blocks[index] = id;
        }
    };

    // Where the branches start: a quarter of the way up, so there is a
    // little bare trunk to stand under and the skirt still reaches
    // most of the way down. A third of the way up was too high on the
    // tall trunks the taiga grows -- an eleven-block fir carried its
    // lowest branch nearly four blocks off the ground, which is a
    // lamppost with a bush on it rather than a fir.
    let skirt = ground + 1 + trunk_height / 4;
    let phase = (variant >> 5) & 1;
    for y in skirt..=top {
        let from_top = top - y;
        // Alternating wide and narrow rings, widening down the trunk.
        //
        // **Every ring has leaves in it**, and that is the fix for
        // firs that were bare poles with a tuft on the end. The radius
        // used to be `from_top / 2`, which is zero for the top two
        // rings, and the alternation then subtracted one *from zero's
        // neighbour* -- so the top three rings of every fir came out
        // empty, the trunk was drawn straight through where they
        // should have been, and what was left above the skirt was bare
        // wood. Starting at one and never narrowing below one means
        // the spire tapers to a point instead of stopping short of it.
        let mut radius = (1 + from_top / 2).min(canopy_radius);
        if (from_top as u32 + phase).is_multiple_of(2) && radius > 1 {
            radius -= 1;
        }
        for dz in -radius..=radius {
            for dx in -radius..=radius {
                // Round the corners off, as the broadleaf canopy does --
                // but only once there is a ring wide enough to have
                // corners. Cutting them from a radius of one leaves four
                // leaves in a cross around the trunk, and a spire built
                // of crosses is a fishbone: you can see the wood through
                // every narrow ring of it. A full three by three is
                // eight, which reads as a branch.
                if dx.abs() == radius && dz.abs() == radius && radius > 1 {
                    continue;
                }
                put(lx + dx, y, lz + dz, leaves, false);
            }
        }
    }
    // A point on top, above the last ring.
    put(lx, top + 1, lz, leaves, false);

    for y in ground + 1..=top {
        put(lx, y, lz, log, true);
    }
    // **Dead twigs on the bare trunk under the crown**, in the tree's own bark
    // (`types::piece_in`): the lower limbs a conifer drops as its crown shades
    // them, and a fir's own twig where a player reaches for a stick. One or
    // two, on sides the variant picks, joined into the trunk
    // (`branch::joins`); never overwriting, so a twig does not take a
    // neighbour's leaf.
    let twig = crate::types::piece_in(log, 2 + 2 * ((variant >> 9) & 1) as u8);
    if crate::types::is_twig(twig) && skirt > ground + 2 {
        const SIDES: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];
        for k in 0..1 + ((variant >> 7) & 1) {
            let (dx, dz) = SIDES[((variant >> (11 + 2 * k)) & 3) as usize];
            let y = ground + 2 + ((variant >> (15 + k)) & 1) as i32;
            if y < skirt {
                put(lx + dx, y, lz + dz, twig, false);
            }
        }
    }
}

/// **A spruce, as a planet grows it**: one straight trunk bare for its
/// lowest blocks, and over it a cone of tiers -- a wide ring of boughs with
/// its rim hanging a block, then a ring a block narrower, wide again a
/// little smaller -- from two or three blocks out at the foot of the crown
/// to a single needle at the tip.
///
/// **"У ёлки листья странно лежат и с ветками проблема"**, and it was the
/// shape as well as the crowding (`WorldGen::fir_crowded`). `place_conifer`
/// lays a ring a block wider every two blocks down, with a radius that
/// starts at one under the tip and is capped at the biome's canopy: on a
/// taiga's canopy of two that is a column three blocks across from the tip
/// to the ground's skirt with a ledge every other block -- the owner's squat
/// box of needles on a stump, and a tall one read as a post. A spruce's
/// silhouette is its taper; the cone here is measured from the tip to the
/// foot of the crown, so every tree tapers the whole way whatever its height.
///
/// **The rims hang**: a bough's tip droops under its own needles, and the
/// tiers read as tiers from a distance -- as the skirts of a Christmas tree
/// rather than the shelves of a bookcase -- only when each wide ring's edge
/// is a block lower than where it leaves the trunk. Every needle is in a
/// disc round the trunk or hangs from one, so nothing floats.
///
/// **A planet only**, beside `place_conifer` rather than instead of it:
/// every older world's new chunks have to grow the firs its old chunks grew
/// (`an_old_worlds_new_chunks_are_the_old_generators_to_the_block`), and
/// no change to what the mesher draws can make a column of cubes a cone.
fn place_spruce(
    blocks: &mut [crate::types::BlockId],
    lx: i32,
    ground: i32,
    lz: i32,
    trunk_height: i32,
    variant: u32,
    (log, leaves): (BlockId, BlockId),
) {
    let top = ground + trunk_height;
    if top + 2 >= CHUNK_SIZE_Y as i32 {
        return;
    }
    let mut put = |x: i32, y: i32, z: i32, id: crate::types::BlockId, overwrite: bool| {
        if x < 0 || z < 0 || x >= CHUNK_SIZE_X as i32 || z >= CHUNK_SIZE_Z as i32 {
            return; // belongs to a neighbouring chunk
        }
        if y < 0 || y >= CHUNK_SIZE_Y as i32 {
            return;
        }
        let index = Chunk::index(x as usize, y as usize, z as usize);
        if overwrite || blocks[index] == BLOCK_AIR {
            blocks[index] = id;
        }
    };
    // The widest tier: three blocks out on a tall tree, two on a short one,
    // never past the border the tree pass walks (`TreeKind::reach`). Not the
    // biome's canopy, which is two for every conifer: that is the number
    // that made the box.
    let widest = if trunk_height >= 9 { 3 } else { 2 }.min(MAX_CANOPY_RADIUS);
    // Bare trunk for a fifth of the height, at least a block: the trunk is
    // seen, and on a tall one a player stands under the lowest boughs.
    let skirt = ground + 1 + (trunk_height / 5).max(1);
    let crown = (top - skirt).max(1);
    // A disc of needles round the trunk, rounded so a ring of two or three
    // is not a square; a ring of one is the whole three by three, which hides
    // the trunk where the old notch of a cross showed it.
    let inside = |dx: i32, dz: i32, r: i32| dx * dx + dz * dz <= r * r + r;
    // Which level of its tier a level is: nought the wide ring at the tier's
    // top, one the ring its rim hangs into, two the notch under it. Shifted so
    // the crown's lowest level is a wide ring -- the widest of all.
    let shift = (3 - crown % 3) % 3;
    for y in skirt..=top {
        let from_top = top - y;
        let place = (from_top + shift) % 3;
        // The cone, read at the tier's own top: one at the tip, `widest` at
        // the foot of the crown, so a tier is one width all through. Rounded
        // up, so only the tier under the tip is a block wide: rounded to the
        // nearest, the top third of a tall fir was a post three blocks
        // square with the tip on it.
        let tier = (from_top - place).max(0);
        let cone = 1 + ((widest - 1) * tier + crown - 1) / crown;
        // **Tiers of three blocks**: a wide ring, its rim hanging into the
        // level under it, and under that the boughs' roots -- the notch that
        // makes the next tier read as a tier. A period of two was tried first
        // and the hanging rim filled the ring under it to the edge: a smooth
        // cone, no tiers in it. A notch one block in was tried too, and with
        // tiers a block apart in width it was as wide as the tier under it:
        // a cone of steps. Two in, but never less than the cross round the
        // trunk, which on a short fir keeps the trunk covered.
        let wide = place == 0 || from_top == 0;
        let radius = if wide { cone } else { (cone - 2).max(1) };
        for dz in -radius..=radius {
            for dx in -radius..=radius {
                // ...but the ring under the tip is the cross: a spire ends in
                // a point, not in a cap three blocks square.
                if !inside(dx, dz, radius) || (from_top == 0 && dx != 0 && dz != 0) {
                    continue;
                }
                put(lx + dx, y, lz + dz, leaves, false);
                // The rim of a wide ring hangs a block: its outermost needles
                // also fill the cell under them, which is outside the roots
                // of the ring below and so open air -- never under the skirt.
                if wide && radius >= 2 && !inside(dx, dz, radius - 1) && y > skirt {
                    put(lx + dx, y - 1, lz + dz, leaves, false);
                }
            }
        }
    }
    // The tip: one needle over the last ring.
    put(lx, top + 1, lz, leaves, false);
    for y in ground + 1..=top {
        put(lx, y, lz, log, true);
    }
    // Dead twigs on the bare trunk, as `place_conifer` grows them.
    let twig = crate::types::piece_in(log, 2 + 2 * ((variant >> 9) & 1) as u8);
    if crate::types::is_twig(twig) && skirt > ground + 2 {
        const SIDES: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];
        for k in 0..1 + ((variant >> 7) & 1) {
            let (dx, dz) = SIDES[((variant >> (11 + 2 * k)) & 3) as usize];
            let y = ground + 2 + ((variant >> (15 + k)) & 1) as i32;
            if y < skirt {
                put(lx + dx, y, lz + dz, twig, false);
            }
        }
    }
}

/// A saxaul: a trunk a person's height, and a thin, ragged crown of grey-green
/// twigs round the top of it.
///
/// **Why it is not `place_tree` with smaller numbers.** A broadleaf's crown
/// is a closed ball, and a closed ball of green in a desert is a bush from a
/// meadow somebody put on a post. What says "desert tree" from a dune away
/// is the *gaps*: a saxaul's crown is a tangle of jointed twigs with the sky
/// through it, and one cell in three of this one is left empty, by a hash of
/// the cell so the same tree is the same every time.
///
/// **A straight trunk, not a crooked one**, though a saxaul is crooked. A
/// trunk that stepped across a corner would be felled only to the bend --
/// felling follows a crooked stem only under an acacia's plate, which is
/// what tells a limb from a stair a player built (`logic::felling`). The
/// crown hangs off to one side instead, by the same roll, which reads as a
/// lean from any distance and costs felling nothing.
///
/// Two or three rows of crown from one under the top to one over it, the
/// widest in the middle; the top of the trunk is inside it.
#[allow(clippy::too_many_arguments)] // a shape, a place and a material
fn place_saxaul(
    blocks: &mut [crate::types::BlockId],
    lx: i32,
    ground: i32,
    lz: i32,
    trunk_height: i32,
    canopy_radius: i32,
    variant: u32,
    (log, leaves): (BlockId, BlockId),
) {
    let top = ground + trunk_height;
    if top + 2 >= CHUNK_SIZE_Y as i32 {
        return;
    }
    let mut put = |x: i32, y: i32, z: i32, id: crate::types::BlockId, overwrite: bool| {
        if x < 0 || z < 0 || x >= CHUNK_SIZE_X as i32 || z >= CHUNK_SIZE_Z as i32 {
            return; // belongs to a neighbouring chunk
        }
        if y < 0 || y >= CHUNK_SIZE_Y as i32 {
            return;
        }
        let index = Chunk::index(x as usize, y as usize, z as usize);
        if overwrite || blocks[index] == BLOCK_AIR {
            blocks[index] = id;
        }
    };
    // Which way the crown hangs: one of the four, or straight over the top.
    let (sx, sz) = [(0, 0), (1, 0), (0, 1), (-1, 0), (0, -1)][(variant >> 3) as usize % 5];
    for (dy, radius) in [(-1, canopy_radius - 1), (0, canopy_radius), (1, canopy_radius - 1)] {
        for dz in -radius..=radius {
            for dx in -radius..=radius {
                if dx.abs() == radius && dz.abs() == radius && radius > 0 {
                    continue;
                }
                let (cx, cz) = (dx + sx, dz + sz);
                // The gaps. Off the offset from the root, not the world
                // position, so a tree cut by a chunk border is the same
                // tree on both sides.
                let at = (cx + 17) as u32 * 31 + (dy + 3) as u32 * 7 + (cz + 17) as u32;
                if (variant.rotate_left(at % 29) ^ at.wrapping_mul(0x9E37_79B9)).is_multiple_of(3) && (cx, cz) != (0, 0) {
                    continue;
                }
                put(lx + cx, top + dy, lz + cz, leaves, false);
            }
        }
    }
    // **A saxaul is a stem of pieces**, not a column of log cubes: a gnarled
    // grey stem a hand's width across, thinner at the top, in its own bark
    // (`types::piece_in`) -- a bough to the axe, a twig by hand under the
    // crown. The crown's cells are the same; only the stem changed.
    for y in ground + 1..=top {
        let width = if y == top { 6 } else if y == ground + 1 { 10 } else { 8 };
        put(lx, y, lz, crate::types::piece_in(log, width), true);
    }
}

/// A birch: a bare white mast, a small crown on the end of it, and one
/// whorl of branches halfway down.
///
/// **Why it is not `place_tree` with smaller numbers.** A broadleaf here
/// is a trunk with a ball balanced on top, and every parameter of it
/// describes that ball: five rows of leaves, widest at the bottom,
/// tapering upward. Draw a birch that way and it is an oak painted
/// white -- and what a player actually recognises a birch by, from
/// across a valley where no single leaf is visible, is *bark showing
/// through*. An oak's crown hides its trunk; a birch's does not, and
/// that is the whole silhouette:
///
/// ```text
///        ^          the crown: four rows, small, and widest one row
///       ^^^         down from its top, so it reads as a head rather
///      ^^^^^        than a cap
///       ^^^
///        |          bare trunk -- the part that says "birch"
///        |
///      ^ | ^        one whorl of branches, four leaves round the mast
///        |
///        |
/// ```
///
/// The whorl is the piece that cannot be got out of `place_tree` at any
/// setting, and it is doing real work: without it a tall bare trunk
/// with a tuft on the end is a *palm*, and a stand of them is a beach.
/// One ring of branches partway down puts the eye back on the trunk and
/// says the tree grew there rather than being planted as scenery.
///
/// Four leaves rather than eight -- the cross, no diagonals -- for the
/// reason `place_conifer` gives about narrow rings, read backwards: a
/// full three-by-three would be a second crown, and what this is is a
/// branch.
///
/// `lx`/`lz` may be outside the chunk, exactly as in `place_tree`: the
/// parts that miss belong to the neighbour, which generates them itself
/// from the same inputs.
fn place_birch(
    blocks: &mut [crate::types::BlockId],
    lx: i32,
    ground: i32,
    lz: i32,
    trunk_height: i32,
    canopy_radius: i32,
    (log, leaves): (BlockId, BlockId),
) {
    let top = ground + trunk_height;
    if top + 2 >= CHUNK_SIZE_Y as i32 {
        return;
    }

    let mut put = |x: i32, y: i32, z: i32, id: crate::types::BlockId, overwrite: bool| {
        if x < 0 || z < 0 || x >= CHUNK_SIZE_X as i32 || z >= CHUNK_SIZE_Z as i32 {
            return; // belongs to a neighbouring chunk
        }
        if y < 0 || y >= CHUNK_SIZE_Y as i32 {
            return;
        }
        let index = Chunk::index(x as usize, y as usize, z as usize);
        if overwrite || blocks[index] == BLOCK_AIR {
            blocks[index] = id;
        }
    };

    // The crown, from one row above the trunk down to two below it:
    // one leaf at the tip, then three across, then five, then three.
    // Widest one row *below* the middle, because a crown widest at its
    // base is a cone and reads as a small fir -- and a birch wearing a
    // taiga's silhouette is exactly the confusion those two biomes
    // exist to avoid.
    for dy in -2..=1 {
        let radius = match dy {
            -1 => canopy_radius,
            1 => canopy_radius - 2,
            _ => canopy_radius - 1,
        };
        if radius < 0 {
            continue;
        }
        for dz in -radius..=radius {
            for dx in -radius..=radius {
                // Corners off, as every other canopy here has them: a
                // crown drawn as stacked squares is a box from above.
                if dx.abs() == radius && dz.abs() == radius && radius > 0 {
                    continue;
                }
                put(lx + dx, top + dy, lz + dz, leaves, false);
            }
        }
    }

    // The whorl. Placed from the *bottom* rather than as a fraction of
    // the height, so a short birch and a tall one both keep a couple of
    // blocks of clear trunk under it -- a branch at head height on a
    // six-block tree is a bush, and the player walks through it.
    let whorl = ground + 3 + (trunk_height - 6).max(0) / 2;
    // ...and only if there is bare trunk left between it and the crown.
    // On the shortest birch there is not, and one ring of leaves welded
    // to the bottom of the crown is a longer crown, which is the shape
    // this whole function exists not to draw.
    if whorl <= top - 4 {
        for (dx, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            put(lx + dx, whorl, lz + dz, leaves, false);
        }
    }

    for y in ground + 1..=top {
        put(lx, y, lz, log, true);
    }
}

/// How tall an old tree's bole is, shortest and tallest.
///
/// Eleven to sixteen against a forest's four to seven, and the gap is
/// the point rather than the numbers: an old tree has to clear the
/// canopy around it by enough that you can see it from outside the
/// wood, and half again as tall is not enough to do that. Sixteen is
/// also as much as fits: a forest column tops out at `SEA_LEVEL + 22`
/// (above that `land_biome` calls it mountain and grows nothing), and
/// forty-two plus sixteen plus the two rows of crown above it is sixty,
/// four short of the world's ceiling.
const OLD_TRUNK_SHORTEST: i32 = 11;
const OLD_TRUNK_TALLEST: i32 = 16;

/// How far a branch runs out from the side of the bole.
///
/// Two or three. Three plus the two-wide trunk plus the leaf clump on
/// the end is `OLD_TREE_REACH`, and that constant is what sizes the
/// border the generator walks round every chunk -- so this is not a
/// number that can be raised on its own.
const OLD_BRANCH_SHORTEST: i32 = 2;
const OLD_BRANCH_LONGEST: i32 = 3;

/// How wide the crown of an old tree is, measured from the middle of
/// the bole. Three, which with the two-wide trunk makes a crown eight
/// blocks across -- twice anything else in the wood.
const OLD_CROWN_RADIUS: i32 = 3;

/// An old tree: a bole two columns thick, branches of laid logs coming
/// off it, and a crown twice the span of anything else in the wood.
///
/// ## What it is for
///
/// **A landmark, and only incidentally a tree.** The three shapes above
/// this one are about telling one *wood* from another at a distance;
/// this one is about telling one *place* from another inside a single
/// wood, which is a thing this world could not do at all. A forest was
/// four hundred identical trunks and a player who walked into it had no
/// way of saying where in it they were. See `Biome::old_tree_share`
/// for why there is one every ninety-odd blocks and not one every ten.
///
/// ## Why the branches are laid logs and not more leaves
///
/// A canopy is a shape you read from outside. A branch is a thing you
/// stand under, and what makes it read as a branch rather than as a
/// hole in the leaves is *bark running the wrong way*: a log with an
/// axis (`types::oriented`) shows its cut ends along the run and wraps
/// its bark round the sides, which is the same trick `place_deadfall`
/// uses and for the same reason. Built out of upright logs a branch is
/// a row of stumps hanging in the air -- the one modelling mistake in
/// this world that is obvious from ten blocks away.
///
/// ```text
///        #####          crown: five rows, widest two down from the
///      #########        top, corners cut in doubled coordinates
///      #########        because a two-wide bole has no middle column
///        #####
///       ##||##
///     ###-||   ###      branches: a quarter turn apart as they rise,
///      ## ||-###        a clump of leaves on the end of each
///         ||
///     ###-||
///      ##  ||
///         ||            the bole: two columns by two, all the way up
///         ||
/// ```
///
/// ## Chunk borders
///
/// `lx`/`lz` may be up to `OLD_TREE_REACH` outside the chunk, exactly
/// as in `place_tree`: whatever misses belongs to the neighbour, which
/// draws it itself from the same seed and the same position. Everything
/// here is derived from `variant`, `ground` and nothing else, so the
/// two sides cannot disagree -- and `place_trees` walks a border five
/// wide rather than three so that the neighbour is asked in the first
/// place.
#[cfg(test)]
fn place_old_tree(
    blocks: &mut [crate::types::BlockId],
    lx: i32,
    ground: i32,
    lz: i32,
    variant: u32,
    wood: (BlockId, BlockId),
) {
    place_old_tree_between(blocks, lx, ground, lz, variant, wood, (OLD_TRUNK_SHORTEST, OLD_TRUNK_TALLEST));
}

/// `place_old_tree` with the bole's range given: the regional one, or the
/// Earth's (`WorldGen::old_trunks`). The shape is the same tree taller --
/// the branches are placed as shares of the bole, and the crown on top.
fn place_old_tree_between(
    blocks: &mut [crate::types::BlockId],
    lx: i32,
    ground: i32,
    lz: i32,
    variant: u32,
    (log, leaves): (BlockId, BlockId),
    (shortest, tallest): (i32, i32),
) {
    let span = (tallest - shortest + 1) as u32;
    let trunk_height = shortest + (variant % span) as i32;
    let top = ground + trunk_height;
    // Unreachable in the two biomes that grow these -- see
    // `OLD_TRUNK_TALLEST` for the arithmetic -- and kept because the
    // arithmetic is about a biome threshold rather than about this
    // function, and a threshold moves.
    if top + 2 >= CHUNK_SIZE_Y as i32 {
        return;
    }

    let mut put = |x: i32, y: i32, z: i32, id: crate::types::BlockId, overwrite: bool| {
        if x < 0 || z < 0 || x >= CHUNK_SIZE_X as i32 || z >= CHUNK_SIZE_Z as i32 {
            return; // belongs to a neighbouring chunk
        }
        if y < 0 || y >= CHUNK_SIZE_Y as i32 {
            return;
        }
        let index = Chunk::index(x as usize, y as usize, z as usize);
        if overwrite || blocks[index] == BLOCK_AIR {
            blocks[index] = id;
        }
    };

    // One layer of the crown, rounded.
    //
    // **In doubled coordinates, and that is not a flourish.** The bole
    // occupies columns 0 and 1, so the middle of this tree falls
    // *between* two columns and cannot be written down in whole blocks
    // at all. Working in halves puts the centre at a coordinate that
    // exists: a cell at `dx` is `2 * dx - 1` half-blocks from it, and
    // the test below is an honest circle in those units. Rounding the
    // corners off the way the one-wide canopies do -- comparing
    // `dx.abs()` against the radius -- measures from column zero
    // instead, and draws a crown that is round on one side of the trunk
    // and square on the other.
    let mut ring = |y: i32, radius: i32| {
        if radius < 1 {
            return;
        }
        let limit = (2 * radius + 1) * (2 * radius + 1) + 1;
        for dz in -radius..=radius + 1 {
            for dx in -radius..=radius + 1 {
                let (ax, az) = (2 * dx - 1, 2 * dz - 1);
                if ax * ax + az * az <= limit {
                    put(lx + dx, y, lz + dz, leaves, false);
                }
            }
        }
    };
    // Widest two rows down from the top, so the crown reads as a head
    // rather than as a cone or a cylinder -- the same judgement
    // `place_tree` and `place_birch` make about their own, at twice the
    // size.
    for (dy, radius) in [
        (-3, OLD_CROWN_RADIUS - 1),
        (-2, OLD_CROWN_RADIUS),
        (-1, OLD_CROWN_RADIUS),
        (0, OLD_CROWN_RADIUS - 1),
        (1, OLD_CROWN_RADIUS - 2),
    ] {
        ring(top + dy, radius);
    }

    /// The four ways a branch can run, in the order a quarter turn
    /// takes them.
    const OUT: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];
    // Three or four branches, a quarter turn apart as they rise. A real
    // whorl spirals, and four branches all on one side is not a tree,
    // it is a tree that has already fallen over.
    let branches = 3 + ((variant >> 9) & 1) as i32;
    // Where they live: from two fifths of the way up to five blocks
    // short of the top. Never below four, because a player is two
    // blocks tall and a limb at head height is a thing you walk into
    // rather than under; and never into the crown, because a log
    // buried in leaves is a log nobody will ever see, which is the
    // same as not drawing it.
    //
    // Two fifths rather than half, which is what it was first: on the
    // shortest bole half left three blocks of room for four branches
    // and two of them came out at the same height. They read as a
    // whorl rather than as a mistake, but a tree whose limbs are all
    // in one band is a tree with a tuft, and the tall ones are the
    // ones that were already right.
    let lowest = (trunk_height * 2 / 5).max(4);
    let highest = (trunk_height - 5).max(lowest);
    for i in 0..branches {
        let (dx, dz) = OUT[((variant >> 11) as usize + i as usize) % 4];
        let y = ground + lowest + (highest - lowest) * i / (branches - 1).max(1);
        let length = if (variant >> (13 + i as u32)) & 1 == 0 {
            OLD_BRANCH_SHORTEST
        } else {
            OLD_BRANCH_LONGEST
        };
        // Which of the two columns on that face of the bole the branch
        // leaves from. Without it every branch runs out of the same
        // corner and the tree has a seam down it.
        let side = ((variant >> (17 + i as u32)) & 1) as i32;
        // The face of the bole the branch starts from: column 1 on the
        // far side, column 0 on the near side, and either on the two
        // faces the branch runs along.
        let (from_x, from_z) = (
            if dx > 0 {
                1
            } else if dx < 0 {
                0
            } else {
                side
            },
            if dz > 0 {
                1
            } else if dz < 0 {
                0
            } else {
                side
            },
        );
        let tip = (from_x + dx * length, from_z + dz * length);
        // The clump on the end, written before the branch so the last
        // log of the branch sits in the middle of it rather than under
        // it. A flat plate of leaves would read as a shelf; three rows
        // of it, widest at the branch, read as foliage hanging off the
        // end of a limb.
        for (ddy, spread) in [(-1, 0), (0, 1), (1, 0)] {
            for cz in -spread..=spread {
                for cx in -spread..=spread {
                    put(lx + tip.0 + cx, y + ddy, lz + tip.1 + cz, leaves, false);
                }
            }
        }
        // A branch lies along the way it grew, so its bark wraps the
        // sides and its cut ends face along the run. See the note above
        // on why this matters more here than anywhere else.
        let limb = crate::types::oriented(
            log,
            if dx != 0 {
                crate::types::Axis::X
            } else {
                crate::types::Axis::Z
            },
        );
        for step in 1..=length {
            put(lx + from_x + dx * step, y, lz + from_z + dz * step, limb, true);
        }
    }

    // The bole, last, so it wins every cell a leaf or a branch wanted.
    //
    // Four columns from `ground + 1` exactly as a one-wide trunk does,
    // and that is only correct because `place_trees` will not root one
    // of these unless all four columns are dead level -- see the note
    // there on why "within a block" was not good enough.
    for (dx, dz) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
        for y in ground + 1..=top {
            put(lx + dx, y, lz + dz, log, true);
        }
    }
}

#[cfg(test)]
#[path = "worldgen_tests.rs"]
mod tests;

/// What generating terrain actually costs, and where.
///
/// Ignored by default -- it is a measurement, not an assertion, and the
/// numbers depend on the machine. Run it when changing anything in the
/// generation path:
///
/// ```text
/// cargo test -p primitive_shared --release --lib -- --ignored --nocapture where_the_time_goes
/// ```
#[cfg(test)]
#[path = "worldgen_cost_tests.rs"]
mod cost_tests;

/// What range the climate fields actually cover.
///
/// The tint the client paints on foliage is a lookup into a palette
/// spanning "freezing and bone dry" to "hot and soaking". That palette
/// is only worth having if the world reaches its corners -- and fractal
/// noise summed over two octaves does not reach ±1 anywhere, so the raw
/// fields sit in a band around the middle and every plant in the world
/// comes out the same colour.
///
/// ```text
/// cargo test -p primitive_shared --release --lib -- --ignored --nocapture climate_spread
/// ```
#[cfg(test)]
#[path = "worldgen_climate_tests.rs"]
mod climate_tests;

/// What the *shape* of the ground decides, on top of what its climate
/// does.
#[cfg(test)]
#[path = "worldgen_relief_tests.rs"]
mod relief_tests;

/// Ash, in the woods that burned.
/// Clay and gravel: the two things water leaves behind.
#[cfg(test)]
mod deposit_tests {
    use super::tests::sample_chunks;
    use super::*;
    use crate::types::BlockId;

    /// How many cells of a material a wide sample of the world holds.
    fn count(seed: u32, radius: i32, block: BlockId) -> usize {
        sample_chunks(seed, radius)
            .iter()
            .map(|chunk| super::tests::count_of(chunk, block))
            .sum()
    }

    #[test]
    fn both_deposits_exist_and_neither_takes_over() {
        // A material nobody can find is a material nobody has, and one
        // that is everywhere is what the ground is made of. Both of
        // these are patches by design, so both bounds are the test.
        let (clay, gravel) = (count(99, 4, BLOCK_CLAY), count(99, 4, BLOCK_GRAVEL));
        let cells = 81 * CHUNK_VOLUME;
        assert!(clay > 0, "no clay anywhere in 81 chunks");
        assert!(gravel > 0, "no gravel anywhere in 81 chunks");
        assert!(clay * 6 < cells, "clay is the ground now");
        assert!(gravel * 6 < cells, "gravel is the ground now");
    }

    #[test]
    fn clay_keeps_to_the_water_and_gravel_does_not_bury_the_beaches() {
        // Clay is what still water drops, so it belongs at the
        // waterline and nowhere near a mountain.
        let gen = WorldGen::new(4242);
        let mut clay_above_the_shore = 0;
        for gx in (-600..600).step_by(7) {
            for gz in (-600..600).step_by(31) {
                let height = gen.height_at(gx, gz);
                if height > SEA_LEVEL + 2 && gen.clayey(gx, gz) {
                    let surface = gen.surface_at(gx, gz, height);
                    if surface.top == BLOCK_CLAY {
                        clay_above_the_shore += 1;
                    }
                }
            }
        }
        assert_eq!(
            clay_above_the_shore, 0,
            "clay turned up well above the waterline"
        );
    }

    #[test]
    fn the_two_are_never_in_the_same_place() {
        // One noise field read at both ends: what slow water drops and
        // what fast water leaves cannot be the same spot.
        let gen = WorldGen::new(7);
        for gx in (-400..400).step_by(11) {
            for gz in (-400..400).step_by(13) {
                assert!(
                    !(gen.clayey(gx, gz) && gen.gravelly(gx, gz)),
                    "clay and gravel both claim ({gx}, {gz})"
                );
            }
        }
    }

    #[test]
    fn gravel_falls_like_sand_and_clay_holds_its_bank() {
        // The whole difference between them, and the reason clay is not
        // on the loose list: a bank that slumps the moment you dig it is
        // not a bank.
        use crate::types::{is_affected_by_gravity, is_loose};
        assert!(is_affected_by_gravity(BLOCK_GRAVEL));
        assert!(is_loose(BLOCK_GRAVEL));

        assert!(!is_affected_by_gravity(BLOCK_CLAY));
        assert!(!is_loose(BLOCK_CLAY));
    }
}

#[cfg(test)]
#[path = "worldgen_ore_tests.rs"]
mod ore_tests;

#[cfg(test)]
#[path = "worldgen_ash_tests.rs"]
mod ash_tests;

/// Flint: on the ground above, and on the floor of every cave below.
#[cfg(test)]
#[path = "worldgen_flint_tests.rs"]
mod flint_tests;

/// Loose stones, which are the one thing the ground has in every biome.
#[cfg(test)]
#[path = "worldgen_pebble_tests.rs"]
mod pebble_tests;

/// Hollow logs on the forest floor (`place_deadfall`, `hollow`).
#[cfg(test)]
#[path = "worldgen_hollow_tests.rs"]
mod hollow_tests;

/// **Where one biome meets another.**
///
/// The complaint this exists for: "пустыня и через 2 блока снег". A
/// world where a desert touches a snowfield is not a world with varied
/// weather, it is a world with no weather at all -- the eye reads the
/// seam as a rendering fault rather than as a place.
///
/// Realism here is not a look, it is a *gradient*: climate varies
/// smoothly, so the biomes it selects have to be walked through in
/// order. Sand, then dry steppe, then plain, then conifer, then snow.
/// Skipping four of those in one step is the failure.
#[cfg(test)]
#[path = "worldgen_climate_gradient_tests.rs"]
mod climate_gradient_tests;

/// **How abrupt the ground is between one column and the next.**
///
/// A height field made of smooth octaves cannot produce a vertical
/// face, and `height_at` adds one on purpose: `terracing` pulls the
/// ground toward multiples of `BENCH` so a hillside is a stack of
/// shelves rather than a ramp. That is a deliberate look, and this is what
/// keeps it from becoming a staircase of walls.
#[cfg(test)]
#[path = "worldgen_slope_tests.rs"]
mod slope_tests;

/// The rock under the soil, in three kinds. See `WorldGen::stratum`.
#[cfg(test)]
#[path = "worldgen_strata_tests.rs"]
mod strata_tests;

/// Lakes: standing water above the sea, in basins that hold it. See
/// `WorldGen::lake_site`.
#[cfg(test)]
#[path = "worldgen_lake_tests.rs"]
mod lake_tests;

/// Boulders and scree: what a slope sheds. See `WorldGen::place_boulders`.
#[cfg(test)]
#[path = "worldgen_boulder_tests.rs"]
mod boulder_tests;

/// Peat, in the bogs. See `Biome::surface`.
#[cfg(test)]
#[path = "worldgen_peat_tests.rs"]
mod peat_tests;

/// Bog iron: rusty stones on the banks and in the bogs. See
/// `RUSTY_STONE_SPACING_ON_A_BANK`.
#[cfg(test)]
#[path = "worldgen_bog_iron_tests.rs"]
mod bog_iron_tests;

/// Whether this chunk is even offered a ruin.
///
/// Public so a tool can find one without generating a world: the roll is
/// two integers and a hash, and generating a chunk to ask the question
/// is four orders of magnitude dearer. See `place_ruin`, which asks the
/// same question and then checks the site.
pub fn ruin_offered(gen: &WorldGen, pos: ChunkPos) -> bool {
    hash2(
        gen.wrap_x(pos.x * CHUNK_SIZE_X as i32),
        pos.z * CHUNK_SIZE_Z as i32,
        gen.seed.wrapping_add(0x0DEC),
    )
    .is_multiple_of(2000)
}


#[cfg(test)]
mod hanging_moss_tests {
    use super::tests::{chunks_in, world_for};
    use super::*;
    use crate::types::{is_cross, BLOCK_HANGING_MOSS};

    #[test]
    fn swamp_moss_hangs_one_cell_deep_and_never_down_onto_the_plants_below() {
        // "на болотах под листвой деревьев есть странная трава": moss hung
        // two cells deep, and from a low crown straight onto a fern, and
        // both read as a grass growing on itself.
        let mut moss = 0;
        for seed in [1337u32, 42, 7] {
            let gen = world_for(seed, Biome::Swamp);
            for chunk in chunks_in(&gen, Biome::Swamp, 6) {
                for lz in 0..CHUNK_SIZE_Z {
                    for lx in 0..CHUNK_SIZE_X {
                        for y in 1..CHUNK_SIZE_Y {
                            if chunk.get(lx, y, lz) != BLOCK_HANGING_MOSS {
                                continue;
                            }
                            moss += 1;
                            let under = chunk.get(lx, y - 1, lz);
                            assert!(
                                under != BLOCK_HANGING_MOSS && !is_cross(under),
                                "moss at {lx},{y},{lz} of {:?} hangs onto {under}",
                                chunk.pos
                            );
                        }
                    }
                }
            }
        }
        assert!(moss > 0, "no moss hangs in any swamp at all");
    }
}

#[cfg(test)]
#[path = "worldgen_dripstone_tests.rs"]
mod dripstone_tests;
