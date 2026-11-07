//! The world at the scale of the Earth.
//!
//! ## What was asked
//!
//! The player asked for "the scale of biomes and everything else one to one
//! with the real world" -- a block is a metre, the equator was already at
//! its real distance -- and, asked how, chose both answers: **countries as
//! big as the Earth's** (a forest, a steppe or a desert runs for hundreds of
//! kilometres, and the country changes over hours and days of walking) **and
//! relief and things at their real size** (trees as tall as their kind,
//! rivers as wide as their order, mountains and lakes of real extent).
//!
//! The world this replaced was one scale repeated everywhere: an archipelago
//! of islands a kilometre across, to the horizon and past it, with a climate
//! whose weather turned over every seven kilometres. `scale_maps` draws it:
//! four hundred kilometres of it is an even speckle of sea and land.
//!
//! ## Five scales, laid one over another
//!
//! ```text
//! scale       size of a thing      what it decides                    where
//! planet      10 000 km            latitude                           WARMTH_BY_LATITUDE
//! continent   thousands of km      oceans, continents, the coast      basin
//! province    hundreds of km       forest or steppe country, a        rain_mix, weather_mix,
//!                                  mountain belt, a lowland           highland
//! landscape   1 to 50 km           rivers by order, lakes, uplands    EARTH_RIVERS, wide lakes, rolling
//! mosaic      100 m to 3 km        glades, groves, floodplain marsh,  mosaic_wetness, the local
//!                                  ponds, brooks, hills               climate fields, hills
//! ```
//!
//! **The slow scales choose the mix and the fast one chooses the place.** A
//! forest province is humid enough that the mosaic seldom drops a column
//! under the forest line -- a glade, a burnt patch, a meadow in a river bend
//! -- and a steppe province is dry enough that it seldom lifts one over it:
//! a grove in a hollow, a wood along a river. Between them the two meet at
//! the forest line in proportion, which is what a forest-steppe is, and its
//! width is set by how fast the slow field crosses the line.
//!
//! ## The planet's origin stays neutral
//!
//! Every slow field here is Perlin noise read at a whole-number offset in
//! noise space (`far`), so every one of them is zero at the origin of every
//! seed, as the weather already was: the planet's own origin is on a coast,
//! in middling hills -- neither a plain with no stone showing nor a glacier
//! -- and in forest-steppe, where there are trees and open ground both
//! within a minute's walk.
//!
//! **That point is forty-five degrees north and it is one point, not one
//! per world** (`worldgen::PLANET_ORIGIN_DEGREES`). It used to be every
//! world's origin, because a world laid in the tropics was the same fields
//! read at the same coordinates with a different latitude term over them --
//! and that is exactly what made two zones of a seed one landscape instead
//! of two places. A world is cut from where it actually sits on the globe
//! now, so only a temperate world's origin is the neutral one, and the
//! others buy the same three promises back by hand: `meridian_with_land`
//! slides a world along its parallel until there is land under it, and
//! `WorldGen::spawn_quality` asks for the zone's climate band. What is far
//! from the planet's origin is decided by the seed; what is at it is what
//! the game was built on.
//!
//! ## Oceans, and a coast a player can reach
//!
//! **Chosen: a basin field thousands of kilometres across, multiplied up and
//! added to the kilometre-scale coast field** (`basin`, `BASIN_GAIN`). Where
//! the basin is far from zero the coast field cannot cross the waterline at
//! all -- open ocean or unbroken land -- and within a few tens of kilometres
//! of its zero the coast field draws the shore it always drew: bays,
//! headlands, islands and inlets, crisp at the waterline, because the steep
//! coast spline still does the crossing. So an ocean is thousands of
//! kilometres of water, a continent thousands of kilometres of land, and the
//! coast between them a belt of islands and bays a raft can explore.
//!
//! Rejected:
//! * *The old field alone.* An archipelago of kilometre islands everywhere
//!   is not a planet, and no walk ever leaves the coast.
//! * *An Earth-sized field with no coast field in it.* A field that turns
//!   over every thousand kilometres crosses the steep part of the coast
//!   spline over tens of kilometres, and a band of ground that wide within a
//!   block of the waterline is exactly the speckled marsh the spline was
//!   built to cure (see the module note of `worldgen`).
//! * *Dividing the field by its gradient to get a true distance to the
//!   coast.* Correct, and five evaluations of a six-octave field for every
//!   column of the world.
//!
//! ## Mountains: Earth's width, folded into the height the world has
//!
//! A mountain country is as wide as the Earth's: a belt about a hundred
//! kilometres across and a thousand long, with uplands and basins hundreds
//! of kilometres wide beside it (`highland`). Its heights are not: the world
//! is 256 blocks tall with the sea at 64, and a peak of four kilometres does
//! not fit in a hundred and ninety. **The ridges and valleys inside a range
//! keep the spacing their height wants** -- the ridge field is unchanged,
//! only its amplitude grows with the country -- so a slope in the high
//! country is as steep as a real one, and a range is a range to climb.
//!
//! Rejected:
//! * *Real ridge spacing under folded height.* A hundred and fifty blocks
//!   of relief spread over ten kilometres between ridges is a slope of one
//!   degree: a plain that happens to be high.
//! * *A taller world.* `CHUNK_SIZE_Y` from 64 to 256 doubled generation
//!   (2.25 to 4.51 ms a chunk) and more than doubled meshing (48 to 113 ms
//!   for 64 chunks), and four times more would still not fit a range of real
//!   height. Memory came back only through section packing, which a world of
//!   tall mountains would spend again.
//!
//!   **Taken in part since, from 256 to 384** (`types::CHUNK_SIZE_Y`), when
//!   the section packing, the skyline-bounded mesher and a light pass that
//!   skips the open sky had made a storey of air cost next to nothing --
//!   measured there. Only a planet builds in it: its belts' crests stand
//!   200 to 250 over the sea where they were folded under 194. The argument
//!   above still holds for the rest of the way to four kilometres.
//!
//! ## Old worlds keep their country
//!
//! A save is the player's edits, not chunks (`edits.bin`): every chunk is
//! regenerated from the seed whenever it is needed. A new scale under an old
//! save would put every house a player built into the side of a hill that
//! was not there. So the scale is written into the world like the seed, the
//! preset and the zone (`Scale`), a world that never wrote one is
//! `Scale::Regional`, and the regional world is drawn by exactly the
//! arithmetic it was drawn by before this existed: every hook below answers
//! the old number, not an approximation of it.

use std::cell::RefCell;

use noise::NoiseFn;

use crate::types::{BLOCK_GRAVEL, BLOCK_SAND, BLOCK_STONE};

use super::{
    hash2, smoothstep, spline, Biome, Field, Lake, Surface, TileStore, WorldGen, CONTINENT_SPLINE, FREEZING, LAKE_CELL, LAKE_MAX_RADIUS,
    LAKE_MIN_WATER, LAKE_WOBBLE, OLD_TRUNK_SHORTEST, OLD_TRUNK_TALLEST, RIVER_DEPTH, RIVER_HALF_WIDTH,
    SEA_LEVEL,
};

/// Which scale a world's country is drawn at.
///
/// **Written beside the seed, the preset and the zone** -- in `world.toml`,
/// in the server's settings and in the handshake -- for their reason: the
/// same edits over a world drawn at another scale are the same buildings on
/// ground that never existed. See the module note.
///
/// Serialised by name, as the others are: a person reads `world.toml`.
///
/// **It is the generator's version now, not only its scale.** The landforms
/// -- hill and plain country, rivers that run to the sea, relief that follows
/// the rock -- change the ground of every chunk nobody has walked into yet,
/// and an Earth world's saved edits stand on the ground the Earth generator
/// drew. So they are a third value here rather than a change to the second.
///
/// Rejected: a separate `generator = 2` beside the scale. Every place a scale
/// goes -- `world.toml`, the server's settings, the handshake, the key the
/// column tiles are remembered under -- is exactly where a version has to go,
/// and a second field is a second thing each of them could forget. Two
/// fields would also admit a regional world at generator two, which is a
/// world nobody ever made.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scale {
    /// The world as 1.5.0 drew it: one scale of country everywhere, an
    /// archipelago of islands a kilometre across under a climate whose
    /// weather turns over every seven kilometres. Every world made before
    /// the Earth scale is this one, so its saved buildings stay on the
    /// ground they were built on.
    Regional,
    /// Oceans and continents thousands of kilometres across, forest and
    /// steppe provinces and mountain belts hundreds, rivers by order, lakes,
    /// and trees as tall as their kind. Every world made from 1.5 until the
    /// landforms.
    Earth,
    /// The Earth's scale with landforms in it: rolling hill country and open
    /// steppe, rivers whose courses run out to the sea instead of round in
    /// rings, and ridges where the rock is hard. Every new world. See
    /// `landforms`.
    Landforms,
    /// The landforms on a planet: the same country, closed from east to west
    /// round a lap whose length the player chose (`PlanetSize`), with ice at
    /// either pole, a rain shadow behind every range and sand seas in the
    /// driest of it. Every new world. See `planet`.
    ///
    /// **A fourth value and not a flag on the third**, for the reason the
    /// third was not a flag on the second: a landformed world already on a
    /// disk is a plane, its edits stand on the plane's ground, and the
    /// planet's ground is other ground -- every field read round a lap moves
    /// by the rounding that closes it, and the latitude of a small planet is
    /// not the Earth's.
    #[default]
    Planet,
}

impl Scale {
    /// Every scale, oldest first.
    pub const ALL: &'static [Scale] = &[Scale::Regional, Scale::Earth, Scale::Landforms, Scale::Planet];

    /// What `world.toml` and `settings.toml` call it.
    pub fn name(self) -> &'static str {
        match self {
            Scale::Regional => "regional",
            Scale::Earth => "earth",
            Scale::Landforms => "landforms",
            Scale::Planet => "planet",
        }
    }

    /// The scale a configuration file names, or `None`. Case-insensitive.
    pub fn parse(name: &str) -> Option<Scale> {
        Scale::ALL.iter().copied().find(|scale| name.eq_ignore_ascii_case(scale.name()))
    }

    /// The scale of a world that never wrote one down: every such world
    /// was made before the Earth scale existed. For `#[serde(default)]` on a
    /// saved field, where `Scale::default` -- the scale of a *new* world --
    /// would be the wrong answer about an old one.
    pub fn unrecorded() -> Scale {
        Scale::Regional
    }

    /// Whether the country is drawn at the Earth's scale -- either of the two
    /// generators that do. Every question the Earth scale answered differently
    /// from the regional world, the landforms answer the Earth's way.
    pub fn earthly(self) -> bool {
        self != Scale::Regional
    }

    /// Whether the country has the landforms in it: hill and plain country,
    /// rivers that run out to the sea, relief that follows the rock. The
    /// landforms' own scale and the planet, which is the landforms laid on a
    /// lap -- every question `Scale::Landforms` answered its own way, the
    /// planet answers the same way.
    pub fn landformed(self) -> bool {
        matches!(self, Scale::Landforms | Scale::Planet)
    }
}

/// Fractal noise for the planet's slow fields, read at a whole-number offset
/// in noise space.
///
/// `spacing` is the lattice spacing of the first octave in blocks; a lobe of
/// Perlin noise is about half of it. Each octave is shifted by its own whole
/// number of lattice cells, so the octaves do not all pass through one point
/// the way a plain `fbm` does, **and every one of them is still zero at the
/// origin** -- which is what keeps a new player's country the zone's own. See
/// the module note.
///
/// **Each octave turned about the origin by its own angle**, and the first
/// pictures are why. The noise's gradients include the four axis directions,
/// so along a lattice line every octave is nearly zero -- and an octave
/// shifted by whole cells has a lattice line through the origin along both
/// world axes, in every octave at once. A great river drawn off such a field
/// ran dead straight along z = 0 for fifty kilometres through every spawn.
/// Turned, the octaves' lattice lines cross the axes and each other at
/// angles, and the origin -- the one point a turn leaves where it was -- is
/// still a lattice point of every one of them.
///
/// Rejected: a new `Perlin` for every slow field. The generator reads the
/// fields it already has at offsets for the same reason `burnt` and
/// `fertility_at` do, and the permutation table repeats every 256 cells, so
/// a slow field read at an offset shares nothing a player could see with the
/// fast one on the same table.
fn far(noise: &Field, gx: i32, gz: i32, spacing: f64, octaves: u32, persistence: f64, lattice: f64) -> f64 {
    let (x, z) = (f64::from(gx) / spacing, f64::from(gz) / spacing);
    let (mut sum, mut amplitude, mut total, mut stretch) = (0.0, 1.0, 0.0, 1.0);
    for octave in 0..octaves {
        let shift = lattice + f64::from(octave) * 31.0;
        let (x, z) = turned(x, z, octave);
        sum += noise.get([x * stretch + shift, z * stretch - shift]) * amplitude;
        total += amplitude;
        amplitude *= persistence;
        stretch *= 2.0;
    }
    (sum / total).clamp(-1.0, 1.0)
}

/// The sine and cosine of each octave's turn, `0.61 + 1.37 * octave` radians,
/// written out. The turn is asked of every octave of every slow field at every
/// lattice point and of every river sample, and a `sin_cos` of a constant is a
/// constant; `the_turns_are_the_angles_they_say_they_are` holds the table to
/// the formula.
const TURNS: [(f64, f64); 6] = [
    (0.5728674601004813, 0.8196480178454796),
    (0.9174379552818098, -0.397878873789916),
    (-0.20690197167339974, -0.9783616785819341),
    (-0.9999710363300245, 0.0076109461341487905),
    (-0.19198591672995416, 0.981397680747901),
    (0.9233879612755193, 0.3838680410915191),
];
const _: () = assert!(BASIN_OCTAVES as usize <= TURNS.len(), "a slow field with more octaves than turns");

/// A point turned about the origin by an octave's own angle. See `far`: no
/// two octaves share an angle, and none is a multiple of a right angle.
pub(super) fn turned(x: f64, z: f64, octave: u32) -> (f64, f64) {
    let (sin, cos) = TURNS[octave as usize];
    (x * cos - z * sin, x * sin + z * cos)
}

// ---- the slow fields, remembered ----

/// Which slow field a lattice point holds, by index.
pub(super) const SLOW_BASIN: usize = 0;
pub(super) const SLOW_HIGHLAND: usize = 1;
pub(super) const SLOW_WEATHER: usize = 2;
pub(super) const SLOW_RAIN: usize = 3;
const SLOW_ROLLING: usize = 4;
/// Hill country or plain country, -1 .. 1: read only by a world with
/// landforms, and left at zero on every lattice point of any other, so an
/// Earth world pays nothing for it. See `landforms`.
const SLOW_LANDFORM: usize = 5;
/// How much drier the rain shadow of a range leaves a column, or wetter its
/// windward slope, -1 .. 1 of the humidity: read only on a planet and nought
/// on every lattice point of any other world. See `planet::rain_shadow`.
pub(super) const SLOW_SHADOW: usize = 6;
/// How much of a sand sea a column is in, 0 .. 1: read only on a planet. See
/// `planet::sand_sea_exact`.
pub(super) const SLOW_SAND: usize = 7;
/// Range country, -1 .. 1: which of the two systems of ranges a column is
/// in, or neither near nought. Read only on a planet. See `ranges`.
pub(super) const SLOW_RANGES: usize = 8;
/// The plates' history, 0 .. 1 each: how much of an active margin and how
/// much of a collision a column is in (`plates::Continents`). Read only on a
/// planet of the `Catchments` edition, for its rock (`WorldGen::province`),
/// and nought on every lattice point of any other world.
pub(super) const SLOW_ARC: usize = 9;
pub(super) const SLOW_SUTURE: usize = 10;
/// What the ocean's currents do to a column's climate, in the units of the
/// temperature and of the humidity: warmer and wetter up a continent's east
/// coast, colder and drier down its west coast in the dry belt, milder and
/// wetter on its west coast in the westerlies. Read only on a planet of the
/// `Catchments` edition, and nought on every lattice point of any other
/// world. See `gyres`.
pub(super) const SLOW_SEA_WARMTH: usize = 11;
pub(super) const SLOW_SEA_WET: usize = 12;
pub(super) const SLOW_FIELDS: usize = 13;

/// How far apart the slow fields are sampled, how many of those steps a
/// remembered tile is on a side, and how many tiles a thread keeps.
///
/// **Sampled on a lattice and read in between, because they are slow.** The
/// first Earth-scale generator read every slow field at every column, the
/// basin twice over, and `what_each_country_costs_to_generate` measured it in
/// release at 7.8 to 10.6 ms a chunk against 2.7 to 3.4 before: a quarter of a
/// hundred octaves of noise per column to learn which ocean, province and
/// mountain country it is in, when the answer does not change across a
/// kilometre. The finest of them is the rolling land, whose smallest octave
/// is a kilometre and a half; read linearly between points sixty-four blocks
/// apart it is out by a few hundredths of a block, and every other field by
/// less. A lattice point is the field itself, so the origin is still exactly
/// where every field is zero, and two chunks read one column the same way
/// because the points it lies between are a function of the world alone.
///
/// **Tiles of a quarter of a kilometre**, not a kilometre: a tile is built
/// the first time anything in it is asked, and the tests and tools that
/// sample the planet a few kilometres apart ask each tile once. At a
/// kilometre a side that was 289 points for every sample; at a quarter, 25.
///
/// Rejected: the slow fields once per chunk, at its middle. Two chunks would
/// then disagree about the columns along their seam -- a coast or a
/// province boundary stepping sideways at every chunk border.
pub(super) const SLOW_STEP: i32 = 64;
const SLOW_CELLS: i32 = 4;
const SLOW_POINTS: i32 = SLOW_CELLS + 1;
const SLOW_TILES_KEPT: usize = 64;
/// A slow tile's side in blocks, which every planet's lap is a multiple of
/// (`planet::LAP_UNIT`).
pub(super) const SLOW_TILE_SIDE: i32 = SLOW_STEP * SLOW_CELLS;

/// One tile's lattice of slow fields: `SLOW_POINTS` a side, row by row, the
/// far edge included so a tile never has to ask its neighbour.
struct SlowTile {
    points: Box<[[f64; SLOW_FIELDS]]>,
}

/// A column -- its world and where -- and every slow field at it. See `slow`.
type LastSlow = ((super::WorldKey, i32, i32), [f64; SLOW_FIELDS]);

thread_local! {
    /// Whether the climate is read as its province alone: the local lobes
    /// of the weather and the rain, and the glades of the mosaic, left out.
    /// Set only while the planet's overview reads a cell
    /// (`WorldGen::province_only`).
    static PROVINCE_ONLY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static SLOW_TILES: RefCell<TileStore<SlowTile>> = RefCell::new(TileStore::<SlowTile>::new(SLOW_TILES_KEPT));
    /// The last column `slow` answered, and its fields. See `slow`.
    static LAST_SLOW: std::cell::Cell<Option<LastSlow>> = const { std::cell::Cell::new(None) };
}

/// Whether the climate is being read as its province alone, for the
/// overview (`WorldGen::province_only`): what the ground does to the cover
/// (`lie`) is left out with the local lobes, for their reason.
pub(super) fn province_only_now() -> bool {
    PROVINCE_ONLY.with(std::cell::Cell::get)
}

impl WorldGen {
    /// Every slow field at a column, read from the noise: what a lattice
    /// point holds. See `SLOW_STEP`.
    pub(super) fn slow_exact(&self, gx: i32, gz: i32) -> [f64; SLOW_FIELDS] {
        let mut fields = [0.0; SLOW_FIELDS];
        // A planet's continents are the pieces of one (`plates`); every
        // other world's are the basin field's lobes.
        let continents = self.planet_continents(gx, gz);
        fields[SLOW_BASIN] = match continents {
            Some(continents) => continents.basin,
            None => self.far_field(&self.continent_noise, gx, gz, BASIN_SPACING, BASIN_OCTAVES, BASIN_PERSISTENCE, 1_331.0),
        };
        if let Some(continents) = continents.filter(|_| self.catchments()) {
            fields[SLOW_ARC] = continents.arc;
            fields[SLOW_SUTURE] = continents.suture;
        }
        fields[SLOW_HIGHLAND] = self.highland_exact(gx, gz);
        fields[SLOW_WEATHER] = self.far_field(&self.temperature_noise, gx, gz, WEATHER_SPACING, 3, 0.5, 3_301.0);
        fields[SLOW_RAIN] = self.far_field(&self.humidity_noise, gx, gz, RAIN_SPACING, 3, 0.5, 4_409.0);
        fields[SLOW_ROLLING] = self.far_field(&self.hill_noise, gx, gz, ROLLING_SPACING, 3, 0.5, 977.0);
        if self.scale.landformed() {
            fields[SLOW_LANDFORM] =
                self.far_field(&self.hill_noise, gx, gz, super::landforms::LANDFORM_SPACING, 2, 0.45, 2_203.0);
        }
        // The planet's two: the rain shadow, which needs the highland of the
        // country upwind, and the sand seas, which need every field above.
        // On the lattice and not per column, for the lattice's reason: both
        // turn over in tens of kilometres at the least.
        if self.lap().is_some() {
            fields[SLOW_SHADOW] = self.rain_shadow(gx, gz, fields[SLOW_HIGHLAND]);
            // The sea's currents before the sand, which reads them: a cold
            // current's fog desert is where the Namib's dunes are.
            (fields[SLOW_SEA_WARMTH], fields[SLOW_SEA_WET]) = self.sea_climate(gx, gz, fields[SLOW_SHADOW]);
            fields[SLOW_SAND] = self.sand_sea_exact(gz, &fields);
            if super::ranges::reworked() {
                fields[SLOW_RANGES] =
                    self.far_field(&self.ridge_noise, gx, gz, super::ranges::RANGE_COUNTRY_SPACING, 2, 0.45, 6_007.0);
            }
        }
        fields
    }

    /// How much of a mountain country a column is in, read from the noise:
    /// what `highland` interpolates. Apart so the rain shadow can ask it of
    /// the country upwind.
    pub(super) fn highland_exact(&self, gx: i32, gz: i32) -> f64 {
        let upland = self.far_field(&self.erosion_noise, gx, gz, UPLAND_SPACING, 3, 0.5, 1_777.0);
        let line = self.far_field(&self.ridge_noise, gx, gz, BELT_SPACING, 3, 0.5, 2_113.0);
        let belt = 1.0 - smoothstep(0.0, BELT_HALF_WIDTH, (line + BELT_LINE).abs());
        // A planet's mountain country is where its plates meet, with the
        // belts worn down inland (`planet_belts`).
        let belt = if self.lap().is_some() && super::ranges::reworked() { self.planet_belts(gx, gz, belt) } else { belt };
        (HIGHLAND_AT_HOME + UPLAND_WEIGHT * upland + BELT_WEIGHT * belt).clamp(0.0, 1.0)
    }

    /// A planet's mountain country, 0 .. 1 as a belt's own, in place of the
    /// belts: **the young ranges where the plates meet** (`plates`) -- a
    /// cordillera along the edge of every piece of the supercontinent that
    /// faces its drift, a suture range where two pieces ran into each other
    /// -- and **the old belts and their branches, worn down** to a share of
    /// their height (`OLD_BELTS`), as the interior ranges of a continent.
    /// Read only on a planet drawn with `ranges`.
    ///
    /// The belts alone were one winding line in two thousand kilometres that
    /// knew nothing of where the continents were, and from orbit the planet
    /// had no mountain chain anybody could point at. The Earth's highest
    /// ranges are where the plates meet, and its old ones -- the Urals, the
    /// Appalachians -- are the worn sutures of collisions long past, lower
    /// and inland.
    pub(super) fn planet_belts(&self, gx: i32, gz: i32, belt: f64) -> f64 {
        let line = self.far_field(&self.ridge_noise, gx, gz, BRANCH_SPACING, 3, 0.5, 7_331.0);
        let branch = BRANCH_WEIGHT * (1.0 - smoothstep(0.0, BRANCH_HALF_WIDTH, (line - BRANCH_LINE).abs()));
        let young = self.planet_continents(gx, gz).map_or(0.0, |c| c.ranges);
        young.max(OLD_BELTS * belt.max(branch))
    }

    /// A slow field's noise: `far` on a plane, closed round the lap on a
    /// planet (`planet::Lap::far`), and read on the ball on a globe
    /// (`planet::Lap::far_on_ball`).
    // `far`'s own seven arguments and the receiver: the same call, so that
    // the plane's and the lap's slow fields read side by side line for line.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn far_field(&self, noise: &Field, gx: i32, gz: i32, spacing: f64, octaves: u32, persistence: f64, lattice: f64) -> f64 {
        match self.lap() {
            Some(lap) if self.globe() => {
                lap.far_on_ball(noise, self.on_the_ball(gx, gz), spacing, octaves, persistence, lattice)
            }
            Some(lap) => lap.far(noise, gx, gz, spacing, octaves, persistence, lattice),
            None => far(noise, gx, gz, spacing, octaves, persistence, lattice),
        }
    }

    /// The plates' two province fields at a column, `(arc, suture)`: see
    /// `SLOW_ARC`.
    pub(super) fn slow_field_pair(&self, gx: i32, gz: i32) -> (f64, f64) {
        let slow = self.slow(gx, gz);
        (slow[SLOW_ARC], slow[SLOW_SUTURE])
    }

    /// One slow field at a column, off the lattice. For the planet's fields,
    /// whose accessors live beside the rest of the planet.
    pub(super) fn slow_field(&self, gx: i32, gz: i32, field: usize) -> f64 {
        self.slow(gx, gz)[field]
    }

    /// Runs `ask` with the slow fields of one column remembered as their
    /// exact values, so every accessor `ask` calls at that column reads them
    /// without building the tile round it.
    ///
    /// **For the planet's overview** (`planet_overview`), which asks one
    /// column in every few kilometres and would otherwise build a whole tile
    /// -- twenty-five lattice points of every slow field -- for each. The
    /// remembered answer is `slow`'s own last-column memory, so nothing new
    /// can disagree with it; a lattice point *is* the field, which is what
    /// the interpolation reads anyway.
    pub(super) fn with_exact_slow<R>(&self, gx: i32, gz: i32, ask: impl FnOnce() -> R) -> R {
        let fields = self.slow_exact(gx, gz);
        LAST_SLOW.with(|last| last.set(Some(((self.key(), gx, gz), fields))));
        ask()
    }

    /// `with_exact_slow`, and the remembered column forgotten after: for a
    /// caller whose last column could be a column the terrain asks next
    /// (`catchments`' nodes), which must then read the lattice's blend and
    /// not the exact value, or the ground at a node would be one number
    /// after a region was built there and another before.
    pub(super) fn with_exact_slow_forgotten<R>(&self, gx: i32, gz: i32, ask: impl FnOnce() -> R) -> R {
        let answer = self.with_exact_slow(gx, gz, ask);
        LAST_SLOW.with(|last| last.set(None));
        answer
    }

    /// Runs `ask` with the climate read as its province alone: the local
    /// lobes of the weather and the rain, which turn over in a few
    /// kilometres, left out.
    ///
    /// **For the overview** (`planet_overview`), whose cell is fifty
    /// kilometres of the Earth's lap. One column of it read with its local
    /// lobes is a coin toss between a wood and a meadow, and a map of such
    /// tosses was salt and pepper -- tan and green pixel by pixel where the
    /// country is a forest belt with meadows in it. A map shows the
    /// province, as an atlas does.
    pub(super) fn province_only<R>(&self, ask: impl FnOnce() -> R) -> R {
        PROVINCE_ONLY.with(|on| on.set(true));
        let answer = ask();
        PROVINCE_ONLY.with(|on| on.set(false));
        answer
    }

    /// Hill country or plain country at a column, -1 .. 1, read off the
    /// lattice. Zero in any world without landforms. See `landforms`.
    pub(super) fn landform_field(&self, gx: i32, gz: i32) -> f64 {
        if !self.scale.landformed() {
            return 0.0;
        }
        self.slow(gx, gz)[SLOW_LANDFORM]
    }

    /// Every slow field at a column, read between the lattice points round
    /// it. Only ever asked by an Earth-scale world: a regional one answers
    /// its constants before it gets here.
    fn slow(&self, gx: i32, gz: i32) -> [f64; SLOW_FIELDS] {
        // **The last column's answer, remembered.** One column asks for its
        // slow fields four to six times in a row -- the basin, the highland,
        // the rolling land, the landform, the weather and the rain, each
        // through its own accessor -- and every ask was a hashed look-up in
        // the tile store and a blend of all six fields: about a tenth of a
        // microsecond, measured, for a column that costs two or three. The
        // landforms added three more asks a column (`landform` in the height
        // and again, with `highland`, in the biome), which was most of what
        // they cost a chunk (`what_the_landforms_cost_a_chunk`). The same
        // numbers either way: a remembered answer is the answer.
        //
        // Rejected: one `slow` per column handed down to every accessor. It
        // would thread a six-field array through a dozen signatures, and the
        // next accessor written would ask for itself again.
        let key = (self.key(), gx, gz);
        if let Some(fields) = LAST_SLOW.with(|last| last.get().filter(|(at, _)| *at == key).map(|(_, fields)| fields)) {
            return fields;
        }
        let fields = self.slow_uncached(gx, gz);
        LAST_SLOW.with(|last| last.set(Some((key, fields))));
        fields
    }

    fn slow_uncached(&self, gx: i32, gz: i32) -> [f64; SLOW_FIELDS] {
        let side = SLOW_STEP * SLOW_CELLS;
        if self.globe() {
            return self.slow_in_longitude(gx, gz);
        }
        let (tx, tz) = (gx.div_euclid(side), gz.div_euclid(side));
        let (lx, lz) = (gx.rem_euclid(side), gz.rem_euclid(side));
        let (cx, cz) = (lx / SLOW_STEP, lz / SLOW_STEP);
        let fx = f64::from(lx % SLOW_STEP) / f64::from(SLOW_STEP);
        let fz = f64::from(lz % SLOW_STEP) / f64::from(SLOW_STEP);
        SLOW_TILES.with(|store| {
            let mut store = store.borrow_mut();
            // Built under the borrow: a lattice point is noise and nothing
            // else, and never asks this store.
            let tile = store.get_or_insert((self.key(), tx, tz), || {
                let mut points = Vec::with_capacity((SLOW_POINTS * SLOW_POINTS) as usize);
                for pz in 0..SLOW_POINTS {
                    for px in 0..SLOW_POINTS {
                        points.push(self.slow_exact(tx * side + px * SLOW_STEP, tz * side + pz * SLOW_STEP));
                    }
                }
                SlowTile { points: points.into_boxed_slice() }
            });
            let at = |px: i32, pz: i32| tile.points[(pz * SLOW_POINTS + px) as usize];
            let (a, b, c, d) = (at(cx, cz), at(cx + 1, cz), at(cx, cz + 1), at(cx + 1, cz + 1));
            std::array::from_fn(|i| {
                let near = a[i] + (b[i] - a[i]) * fx;
                let far_row = c[i] + (d[i] - c[i]) * fx;
                near + (far_row - near) * fz
            })
        })
    }

    /// **A globe's slow lattice, laid in longitude**: its points at
    /// `SLOW_STEP` blocks of the *equator* apart east-west, every row the
    /// same number of them round (the frame of the great rivers' lattice,
    /// `trunks`, "On a globe"), each point the fields at its own row's
    /// column of that longitude.
    ///
    /// The lattice used to lie on the walked grid, as a cylinder's does.
    /// There, a point sixty-four rows north of another at the same x is
    /// `x · (1/ring(z1) - 1/ring(z2))` laps further round -- the shear --
    /// and a column between them read a blend of two longitudes thirty
    /// blocks of the equator apart at half a ring from home: a sea node of
    /// the great rivers read as land at 76.8 against its exact 36.9 (step
    /// 2c), and a great river laid on the exact fields ran beside its own
    /// valley. In longitude the blend is the fields' own at every distance
    /// from home, and the lattice closes round the ball exactly (the lap is
    /// whole tiles, `LAP_UNIT`): the slow fields have no cut at all.
    ///
    /// A point's column is rounded to the block, half a block of longitude
    /// at most: a slow field turns over in kilometres.
    fn slow_in_longitude(&self, gx: i32, gz: i32) -> [f64; SLOW_FIELDS] {
        let side = SLOW_STEP * SLOW_CELLS;
        let lap = f64::from(self.circumference().unwrap_or(side));
        let frame = self.longitude_lap(f64::from(gx), gz) * lap;
        let tx = (frame / f64::from(side)).floor() as i32;
        let along = frame - f64::from(tx * side);
        let cx = ((along / f64::from(SLOW_STEP)).floor() as i32).clamp(0, SLOW_CELLS - 1);
        let fx = ((along - f64::from(cx * SLOW_STEP)) / f64::from(SLOW_STEP)).clamp(0.0, 1.0);
        let tz = gz.div_euclid(side);
        let lz = gz.rem_euclid(side);
        let cz = lz / SLOW_STEP;
        let fz = f64::from(lz % SLOW_STEP) / f64::from(SLOW_STEP);
        SLOW_TILES.with(|store| {
            let mut store = store.borrow_mut();
            let tile = store.get_or_insert((self.key(), tx, tz), || {
                let mut points = Vec::with_capacity((SLOW_POINTS * SLOW_POINTS) as usize);
                for pz in 0..SLOW_POINTS {
                    let row = tz * side + pz * SLOW_STEP;
                    for px in 0..SLOW_POINTS {
                        let longitude = f64::from(tx * side + px * SLOW_STEP) / lap;
                        let column = self.column_of_longitude(longitude, row).round() as i32;
                        points.push(self.slow_exact(column, row));
                    }
                }
                SlowTile { points: points.into_boxed_slice() }
            });
            let at = |px: i32, pz: i32| tile.points[(pz * SLOW_POINTS + px) as usize];
            let (a, b, c, d) = (at(cx, cz), at(cx + 1, cz), at(cx, cz + 1), at(cx + 1, cz + 1));
            std::array::from_fn(|i| {
                let near = a[i] + (b[i] - a[i]) * fx;
                let far_row = c[i] + (d[i] - c[i]) * fx;
                near + (far_row - near) * fz
            })
        })
    }
}

// ---- oceans and continents ----

/// The lattice spacing of the basin field: lobes of ocean and continent
/// about fifteen hundred kilometres across, down to a finest octave of about
/// fifty. Persistence a little over a half, because the Earth's coasts have
/// gulfs and peninsulas at every scale and a half makes the middle scales too
/// faint to bend a coast.
const BASIN_SPACING: f64 = 3_000_000.0;
const BASIN_OCTAVES: u32 = 6;
const BASIN_PERSISTENCE: f64 = 0.55;

/// How much of the continent field the basin is, per unit of it.
///
/// **This number is the width of the coast.** The coast field runs about
/// ±0.7, so the islands and bays it draws reach as far from the basin's zero
/// as the basin takes to climb 0.7 / gain. Forty-five was tried first, and
/// `scale_maps` drew a belt of skerries forty kilometres deep on both sides
/// of every coast: the old archipelago with a continent behind it. Ninety and
/// a hundred and sixty still drew skerries ten to twenty kilometres deep
/// along every coast of the maps -- and the origin is always on a coast, so
/// the whole forty-kilometre country round a new player was islands. At four
/// hundred the belt is a few kilometres: bays, headlands and islands off a
/// mainland shore, and everything further out is open sea or unbroken land.
const BASIN_GAIN: f64 = 400.0;

/// How far the coast leans toward the land, in units of the continent field:
/// the origin, where the basin is zero, lies on the mainland side of its
/// coast rather than in the middle of the islands -- a new player's first
/// walk is along a shore with bays in it, not from one islet to the next.
const COAST_LEAN: f64 = 0.2;

/// The furthest into the coast spline an Earth-scale continent reads, before
/// its interior rises by the basin instead.
///
/// **The land of the old world stood on the lower half of the spline**,
/// because the kilometre field was seldom far over zero: sixty-seven to
/// seventy-four over the sea for most of it, and every rule written against
/// height -- the mountain line, the snow line, where the rivers fade -- was
/// measured on that. A continent carries the field far past one, and read
/// straight every column of its interior stood at eighty-one: a fifth of a
/// temperate continent went over the mountain line and into snow.
///
/// **0.35 was tried next and left a sixth of it there**, against a
/// sixteenth before the Earth's scale. The old land was lower than its spline
/// said as well as low on it: every island's relief was damped along its
/// coast (`land` in `terrain_height`), and an archipelago is nothing but
/// coast. A continent's interior has no coast to damp it, so it stands a
/// little lower on the spline to stand as high as the old land did.
const INLAND_CAP: f64 = 0.2;

/// How the dryness of the interior is split between the coast and the
/// continent, and how far into a continent its middle is, in units of the
/// basin.
///
/// **The kilometre coast field alone saturates twenty kilometres inland**:
/// read the way a regional world reads it, every column of a thousand-
/// kilometre continent past its coastal belt was as far from the sea as
/// anything could be, and the first maps were a tropics that was sixty per
/// cent desert and a temperate zone with three per cent of its land in woods.
/// So the coast field keeps half of the share -- a coast is wetter than the
/// ground a few kilometres behind it -- and the basin carries the rest over
/// hundreds of kilometres, which is how far rain actually carries inland.
pub(super) const COAST_SHARE: f64 = 0.5;
pub(super) const INTERIOR_SHARE: f64 = 0.35;
pub(super) const INTERIOR_SPAN: f64 = 0.25;

/// How much higher the deep interior of a continent stands than its coastal
/// plain, and how much deeper the open ocean is than its shelf, in blocks.
/// The continent spline flattens past ±1, which the kilometre-scale field
/// never left; the basin carries the field far past it, and without these a
/// continent a thousand kilometres wide would be one plateau at the height
/// of its coastal hills, and an ocean one plain at the depth of the shelf's
/// foot.
///
/// **Two blocks, not nine.** The lapse rate here is many times the air's
/// -- it is what puts snow on a hill -- and nine blocks of interior under the
/// rolling uplands put a fifth of a temperate continent into tundra; three
/// still left a tenth of it there.
const INTERIOR_RISE: f64 = 2.0;

/// How far the open ocean falls below the foot of the shelf, in blocks,
/// and how quickly it gets there.
///
/// **"Сделай океан глубже".** Measured before this
/// (`how_deep_the_sea_is`): swimming straight out from a shore and going
/// on for two hundred kilometres, the deepest water in the way was
/// **twenty-two blocks** on one seed and **six** on another. The drop was
/// fourteen blocks and it was spread over `continent` from -1 to -14 --
/// a range the field only reaches in the middle of a true basin, which is
/// a thousand kilometres from anywhere a player starts. So the number
/// existed and nobody could ever swim to it.
///
/// It is thirty now, and it is spent between -0.30 and -3.0: just past the
/// shelf break, which is where a real sea floor falls away and where this
/// one was flat. Near the coast nothing changes -- the surf, the beach and
/// the shelf are the spline's own shallow end and untouched -- so what
/// this buys is that swimming *out* stops being a walk on a wet meadow.
///
/// Deep water is dark water: sunlight is worth two levels a block down
/// here, so the floor of the open ocean is black, and a diver who means to
/// reach it is a diver who brought a light and watched their breath. That
/// is the point of it.
///
/// **Only at the Earth's scale.** A regional world keeps the sea it was
/// made with, which is what `Scale` is for.
const ABYSS_DROP: f64 = 30.0;
const ABYSS_FROM: f64 = -0.30;
const ABYSS_TO: f64 = -3.0;

impl WorldGen {
    /// Which scale this world is drawn at. See `Scale`.
    pub fn scale(&self) -> Scale {
        self.scale
    }

    /// The ocean basins and the continents between them: 0 on the macro
    /// coast, positive inland. Always 0 in a regional world.
    pub(super) fn basin(&self, gx: i32, gz: i32) -> f64 {
        if self.scale == Scale::Regional {
            return 0.0;
        }
        self.slow(gx, gz)[SLOW_BASIN]
    }

    /// What the basin adds to the continent field: the basin multiplied up
    /// (`BASIN_GAIN`) and a lean toward the land (`COAST_LEAN`) at the
    /// Earth's scale, and nothing at all in a regional world.
    pub(super) fn basin_lift(&self, basin: f64) -> f64 {
        match self.scale {
            Scale::Regional => 0.0,
            Scale::Earth | Scale::Landforms | Scale::Planet => basin * BASIN_GAIN + COAST_LEAN,
        }
    }

    /// How far inland a column is, for the rain: -1 out at sea to +1 in the
    /// deep interior. A regional world reads the continent field clamped, as
    /// it always did; the Earth's splits it between the coast and the basin.
    /// See `COAST_SHARE`.
    pub(super) fn inland(&self, gx: i32, gz: i32, basin: f64) -> f64 {
        let coast = self.continent_on(gx, gz, basin).clamp(-1.0, 1.0);
        match self.scale {
            Scale::Regional => coast,
            Scale::Earth | Scale::Landforms | Scale::Planet => COAST_SHARE * coast + INTERIOR_SHARE * (basin / INTERIOR_SPAN).clamp(-1.0, 1.0),
        }
    }

    /// The height of the ground before any relief: the coast spline, read
    /// exactly as it always was in a regional world. At the Earth's scale the
    /// land reads it no further than `INLAND_CAP` and rises into a continent's
    /// interior by the basin instead, and the open ocean falls past the
    /// spline's deep end.
    pub(super) fn coast_profile(&self, continent: f64, basin: f64) -> f64 {
        match self.scale {
            Scale::Regional => spline(CONTINENT_SPLINE, continent),
            Scale::Earth | Scale::Landforms | Scale::Planet if continent >= 0.0 => {
                spline(CONTINENT_SPLINE, continent.min(INLAND_CAP)) + INTERIOR_RISE * smoothstep(0.02, 0.3, basin)
            }
            Scale::Earth | Scale::Landforms | Scale::Planet => {
                spline(CONTINENT_SPLINE, continent)
                    - ABYSS_DROP * smoothstep(ABYSS_FROM, ABYSS_TO, continent)
            }
        }
    }
}

// ---- islands in the open ocean ----

/// Side of the square one island group is drawn in, in blocks.
///
/// **The open ocean was empty.** Measured (`how_real_the_water_is`): over
/// three hundred thousand square kilometres of water deeper than twenty-five
/// blocks round two seeds, not one sample of dry land further than three
/// kilometres from a coast. The coast field draws islands, but only within a
/// few kilometres of a continent's shore (`BASIN_GAIN`), so a raft that left
/// the shelf left everything: thousands of kilometres of the same water, and
/// no reason to have gone.
///
/// Sixteen kilometres, so a group is a day's sailing from the next group
/// when the ocean has any, and most of the ocean has none.
pub(super) const ISLAND_CELL: i32 = 16_384;

/// How deep the open ocean has to be where a group is centred, as the
/// continent field without the islands: well out over the abyss, past the
/// point where `ABYSS_DROP` has most of the way to its floor.
///
/// **This is the whole of what keeps islands away from where a player
/// wakes.** A new player's origin is lowland within a walk of the sea
/// (`meridian_with_land`), which is a continent's coast, and the field is
/// this far under the waterline only kilometres out past its shelf -- so an
/// island is a voyage, never the view from the first beach. The spawn search
/// refuses island ground as well (`spawn_quality`), so if a seed ever put
/// both within reach the player still wakes on the mainland.
const ISLAND_DEEP: f64 = -2.5;

/// How many cells in `ISLAND_ROLL` hold an archipelago, and how many more a
/// lone island: one in ten and one in six.
const ISLAND_ROLL: u32 = 60;
const ARCHIPELAGO_ROLLS: u32 = 6;
const LONE_ROLLS: u32 = 10;

/// How far from its group's centre an archipelago's islands are strewn.
const ARCHIPELAGO_SPREAD: f64 = 2_500.0;
/// The most islands in one group.
const ARCHIPELAGO_MOST: usize = 9;

/// The smallest and largest an island's land reaches from its centre, in
/// blocks: a lone island eighty metres to half a kilometre across, one of an
/// archipelago's forty to three hundred. Rolled as a square, so most are
/// small.
const LONE_RADII: (f64, f64) = (40.0, 260.0);
const ARCHIPELAGO_RADII: (f64, f64) = (20.0, 150.0);

/// How far an island's shore wanders in and out of its radius, as a share
/// of it. Enough that no island is a disc and a small one can pinch into
/// two; the field turns over a few times round each island, so a big one
/// has bays and headlands and a small one a lopsided shape.
const ISLAND_WOBBLE: f64 = 0.35;

/// How far out from an island's shore its slope reaches the abyss, in
/// blocks: forty and three fifths of its radius. **A seamount, not a
/// shelf**: a continent's shelf is kilometres of shallow water, and an
/// ocean island rises straight off the deep floor -- a player swimming off
/// its beach is out of their depth in a stone's throw, and a diver sees the
/// slope fall away into the dark.
fn island_slope(radius: f64) -> f64 {
    40.0 + radius * 0.6
}

/// The deepest the island slope reads, as the continent field: past the far
/// end of `ABYSS_TO`, so the slope meets the floor rather than a step.
const ISLAND_FOOT: f64 = -3.2;

/// One island: where, how far its land reaches, and how high the continent
/// field stands at its middle.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Island {
    pub x: f64,
    pub z: f64,
    pub radius: f64,
    pub top: f64,
}

/// An accepted group: its islands, the first `count` of the array.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct IslandGroup {
    pub islands: [Island; ARCHIPELAGO_MOST],
    pub count: usize,
}

/// How many island groups one thread remembers: each is sixteen kilometres
/// on a side, so this is a band of ocean wider than anybody sails in a
/// sitting.
const ISLAND_GROUPS_KEPT: usize = 64;

thread_local! {
    static ISLAND_GROUPS: RefCell<TileStore<Option<IslandGroup>>> =
        RefCell::new(TileStore::<Option<IslandGroup>>::new(ISLAND_GROUPS_KEPT));
}

/// How far from its group's centre anything of a group can reach: the
/// spread, and the largest island's land and slope past it.
pub(super) fn island_group_reach(archipelago: bool) -> f64 {
    let (spread, largest) = if archipelago { (ARCHIPELAGO_SPREAD, ARCHIPELAGO_RADII.1) } else { (0.0, LONE_RADII.1) };
    let land = largest * (1.0 + ISLAND_WOBBLE);
    spread + land + island_slope(largest) + 2.0
}

impl WorldGen {
    /// The continent field with no island in it: the coast field and the
    /// basin. What an island is judged against, and what `continent_on` was.
    pub(super) fn open_sea(&self, gx: i32, gz: i32, basin: f64) -> f64 {
        let (x, z) = self.warped(gx, gz);
        self.fbm(&self.continent_noise, x, z, 0.0009, 2) + self.basin_lift(basin)
    }

    /// Where a cell's group would be and what kind it is, from hashes alone:
    /// `None` for the cells that have none, which is most of them.
    pub(super) fn island_candidate(&self, cell_x: i32, cell_z: i32) -> Option<(i32, i32, bool)> {
        let salt = self.seed.wrapping_add(0x151A_4D00);
        let roll = hash2(self.wrap_cell(cell_x, ISLAND_CELL), cell_z, salt) % ISLAND_ROLL;
        let archipelago = roll < ARCHIPELAGO_ROLLS;
        if !archipelago && roll >= ARCHIPELAGO_ROLLS + LONE_ROLLS {
            return None;
        }
        let margin = island_group_reach(true).ceil() as i32 + 2;
        let play = (ISLAND_CELL - 2 * margin) as u32;
        let x = cell_x * ISLAND_CELL + margin + (hash2(self.wrap_cell(cell_x, ISLAND_CELL), cell_z, salt ^ 0x0C0A) % play) as i32;
        let z = cell_z * ISLAND_CELL + margin + (hash2(cell_z, self.wrap_cell(cell_x, ISLAND_CELL), salt ^ 0x5EA5) % play) as i32;
        Some((x, z, archipelago))
    }

    /// The group of a cell, if its centre is over the abyss; remembered per
    /// thread, like a lake.
    pub(super) fn island_group(&self, cell_x: i32, cell_z: i32, (x, z, archipelago): (i32, i32, bool)) -> Option<IslandGroup> {
        let key = (self.key(), cell_x, cell_z);
        let known = ISLAND_GROUPS.with(|store| store.borrow().tiles.get(&key).copied());
        if let Some(group) = known {
            return group;
        }
        let group = (self.open_sea(x, z, self.basin(x, z)) < ISLAND_DEEP).then(|| {
            let salt = self.seed.wrapping_add(0x1517_0000) ^ hash2(self.wrap_cell(cell_x, ISLAND_CELL), cell_z, 0x7A11);
            let count = if archipelago { 4 + (hash2(self.wrap_cell(cell_x, ISLAND_CELL), cell_z, salt) % 6) as usize } else { 1 };
            let (smallest, largest) = if archipelago { ARCHIPELAGO_RADII } else { LONE_RADII };
            let mut islands = [Island::default(); ARCHIPELAGO_MOST];
            for (i, island) in islands.iter_mut().enumerate().take(count) {
                let n = i as i32;
                let unit = |bits: u32| f64::from(hash2(n, bits as i32, salt) % 10_000) / 10_000.0;
                let (angle, out) = (unit(1) * std::f64::consts::TAU, unit(2).sqrt());
                let spread = if archipelago { ARCHIPELAGO_SPREAD } else { 0.0 };
                let share = unit(3) * unit(3);
                *island = Island {
                    x: f64::from(x) + angle.cos() * out * spread,
                    z: f64::from(z) + angle.sin() * out * spread,
                    radius: smallest + (largest - smallest) * share,
                    // Bigger islands stand higher: a cay is a sandbar with
                    // grass on it and an island of half a kilometre has a hill.
                    top: 0.05 + 0.2 * share + 0.06 * unit(4),
                };
            }
            IslandGroup { islands, count }
        });
        ISLAND_GROUPS.with(|store| *store.borrow_mut().get_or_insert(key, || group))
    }

    /// The continent field an island raises at a column, or `None` where no
    /// island's slope reaches. Always `None` in a regional world.
    ///
    /// **A cone in the continent field, not a heap of blocks.** Raising the
    /// field and letting everything downstream of it read the island is what
    /// gives an island a beach, a surf, a shelf of sand and a slope into the
    /// dark, grass or palms or tundra by its latitude, hills if it is big
    /// enough to have any -- every rule that makes a coast a coast, for
    /// nothing, and all of it agreeing with itself, because `biome_from`
    /// asks the same field whether a shore is the sea's.
    ///
    /// Inside the shore the field falls from the island's top to zero -- the
    /// waterline -- and outside it on to `ISLAND_FOOT` over `island_slope`:
    /// continuous at the shore, and taken as the greater of it and the open
    /// sea, so an island never lowers anything.
    pub(super) fn island_field(&self, gx: i32, gz: i32) -> Option<f64> {
        if self.scale == Scale::Regional {
            return None;
        }
        let (cell_x, cell_z) = (gx.div_euclid(ISLAND_CELL), gz.div_euclid(ISLAND_CELL));
        let candidate = self.island_candidate(cell_x, cell_z)?;
        let reach = island_group_reach(candidate.2);
        let (dx, dz) = (f64::from(gx - candidate.0), f64::from(gz - candidate.1));
        if dx * dx + dz * dz > reach * reach {
            return None;
        }
        let group = self.island_group(cell_x, cell_z, candidate)?;
        let mut best: Option<f64> = None;
        for (i, island) in group.islands[..group.count].iter().enumerate() {
            let slope = island_slope(island.radius);
            let outer = island.radius * (1.0 + ISLAND_WOBBLE) + slope;
            let (dx, dz) = (f64::from(gx) - island.x, f64::from(gz) - island.z);
            let d2 = dx * dx + dz * dz;
            if d2 > outer * outer {
                continue;
            }
            let wobble = self.fbm(
                &self.lake_noise,
                f64::from(gx) + 40_000.0 + 977.0 * i as f64,
                f64::from(gz) - 40_000.0,
                2.0 / island.radius,
                2,
            );
            let shore = island.radius * (1.0 + ISLAND_WOBBLE * wobble);
            let d = d2.sqrt();
            let field = if d < shore { island.top * (1.0 - d / shore) } else { (d - shore) / slope * ISLAND_FOOT };
            best = Some(best.map_or(field, |b: f64| b.max(field)));
        }
        best
    }

    /// Whether a column's ground is an island's rather than the open sea's
    /// or a continent's: the island field stands over the field without it.
    /// For the spawn search, which wakes nobody on one, and the cold shore.
    pub(crate) fn on_island(&self, gx: i32, gz: i32) -> bool {
        self.island_field(gx, gz).is_some_and(|island| island > self.open_sea(gx, gz, self.basin(gx, gz)))
    }
}

/// How cold an island's shore has to be before it is stone and shingle
/// rather than sand, on the generator's temperature scale.
///
/// **A northern island is a rock.** Sand is what warm seas grind shells and
/// coral into and what a long shelf sorts out of a river's load; an island
/// rising off the deep floor of a cold sea has neither, and its shore is the
/// island's own stone broken by ice. So past this line an island beach is
/// gravel over stone -- which is also the place a player who sailed north
/// finds flint and stone for the axe they lost -- and a mainland beach keeps
/// the sand it always had.
const ROCKY_SHORE: f64 = FREEZING + 0.22;

impl WorldGen {
    /// An island's shore in a cold sea, or `surface` unchanged. See
    /// `ROCKY_SHORE`. Asked of beach columns only, so the island lookup and
    /// the temperature are spent on a strip of the world.
    pub(super) fn island_shore(&self, gx: i32, gz: i32, biome: Biome, surface: Surface) -> Surface {
        if self.scale == Scale::Regional || biome != Biome::Beach || surface.top != BLOCK_SAND {
            return surface;
        }
        if self.temperature(gx, gz) >= ROCKY_SHORE || !self.on_island(gx, gz) {
            return surface;
        }
        Surface { top: BLOCK_GRAVEL, filler: BLOCK_STONE, soil: 1 }
    }
}

// ---- mountain countries ----

/// How high the country is at the origin of every world: middling, the hills
/// the world always had round its spawn -- and what the regional world is
/// everywhere. See `highland`.
pub(super) const HIGHLAND_AT_HOME: f64 = 0.45;

/// Uplands and lowland basins: lobes about four hundred kilometres across,
/// and how far they move the country from middling. Measured down from 0.6,
/// at which a sixth of every continent stood over the mountain line against
/// a sixteenth before the Earth's scale -- and the last thing the player
/// asked of the relief was fewer mountains.
const UPLAND_SPACING: f64 = 800_000.0;
const UPLAND_WEIGHT: f64 = 0.4;

/// Mountain belts: the line where a second slow field crosses `BELT_LINE`,
/// lobes about a thousand kilometres long, and how wide the belt is in units
/// of that field. **A line rather than a blob**, because the Earth's
/// mountains are ranges: the crossing of a smooth field is a winding line,
/// and a band either side of it is a belt a thousand kilometres long and a
/// hundred wide. Not at zero, so the origin -- where the field is zero -- is
/// never on one.
///
/// The half width was 0.07 first, and the belts were a fifth of the land.
const BELT_SPACING: f64 = 2_000_000.0;
const BELT_LINE: f64 = 0.2;
const BELT_HALF_WIDTH: f64 = 0.04;
const BELT_WEIGHT: f64 = 0.75;

/// A planet's branches of the belts (`WorldGen::planet_belts`): lobes about
/// seven hundred kilometres long, the line off nought for the belts' reason,
/// thinner than a belt, and not quite as high.
const BRANCH_SPACING: f64 = 1_400_000.0;
const BRANCH_LINE: f64 = 0.15;
const BRANCH_HALF_WIDTH: f64 = 0.03;
const BRANCH_WEIGHT: f64 = 0.8;

/// How much of their height a planet's old belts keep (`planet_belts`):
/// enough to stand as uplands with ranges on them, not so much that they
/// outrank the young ranges at the plates' edges.
const OLD_BELTS: f64 = 0.6;

/// How tall the ridges of the lowest and of the highest country are, in
/// blocks. At the origin (`HIGHLAND_AT_HOME`) the two give 76, a little under
/// the eighty the world was measured at since it went to 256 blocks -- for
/// `INLAND_CAP`'s reason: a continent has no coast to damp its relief the way
/// every island of the old archipelago had.
const RELIEF_LOWLAND: f64 = 12.0;
const RELIEF_SPAN: f64 = 142.0;

/// The rolling of the land between a hill and a province: broad rises and
/// uplands a few kilometres across, and how tall they are in the lowest and
/// the highest country.
///
/// Cut from four and twenty-four to one and a half and eight, for
/// `INTERIOR_RISE`'s reason: every block an upland stands higher is a block
/// colder, and the uplands were the white speckle across the first map of a
/// temperate continent. What is left is a rise you see across a valley, not
/// a plateau.
const ROLLING_SPACING: f64 = 6_000.0;
const ROLLING_LOW: f64 = 1.5;
const ROLLING_SPAN: f64 = 8.0;

/// Where the highest ground starts to be folded down, in blocks: over it
/// every block of height the fields ask for is half a block. The sum of every
/// term at its peak reaches past the world's ceiling; a peak clamped at
/// `MAX_HEIGHT` is a table, and a folded one is still a peak.
const CEILING_FROM: f64 = (SEA_LEVEL + 130) as f64;
/// ...and where a planet's is, since the world is 384 tall
/// (`types::CHUNK_SIZE_Y`): two hundred over the sea, and over it a block
/// asked for is three tenths of a block (`PLANET_FOLD`), not a half.
///
/// **Measured, not chosen.** A belt's range is 240 tall with 34 of uplift
/// under it, and the hard rock's gain (`hardness`, up to 1.4) multiplies
/// the lot: the tallest crest on seed 1337 asked for 446 blocks, and
/// folded at 294 by half it stood at 370 -- six under the limit, a summit
/// with no room for its own snow. Folded here it stands at 326, 262 over
/// the sea and fifty under the limit; a belt's ordinary crests stand 200
/// to 250 over the sea, and a home range's 120 to 160 are not folded.
///
/// **A planet's only, and only with its relief** (`ranges::reworked`):
/// Earth and landforms worlds were made, and saved, under the old fold,
/// and `PRIMITIVE_PLANET_RELIEF=0` is the planet as it was, to the block.
const PLANET_CEILING_FROM: f64 = (SEA_LEVEL + 200) as f64;
const PLANET_FOLD: f64 = 0.3;

impl WorldGen {
    /// How much of a mountain country this is: 0 a lowland, 1 the crest of a
    /// mountain belt, `HIGHLAND_AT_HOME` at every origin and everywhere in a
    /// regional world.
    pub(super) fn highland(&self, gx: i32, gz: i32) -> f64 {
        if self.scale == Scale::Regional {
            return HIGHLAND_AT_HOME;
        }
        self.slow(gx, gz)[SLOW_HIGHLAND]
    }

    /// How tall the ridges are in this country. Eighty in a regional world.
    pub(super) fn relief_amplitude(&self, highland: f64) -> f64 {
        match self.scale {
            Scale::Regional => 80.0,
            Scale::Earth | Scale::Landforms | Scale::Planet => RELIEF_LOWLAND + RELIEF_SPAN * highland,
        }
    }

    /// How far the erosion window leans toward young ground: a mountain
    /// country has more of its land in ridges, and a lowland less. Zero in a
    /// regional world and at every origin.
    ///
    /// **Gently up and steeply down.** A lean the same both ways gains more
    /// mountain in the high country than it loses in the low, because the
    /// relief there is taller too; an upland keeps most of its meadows, and a
    /// lowland is smoothed nearly flat.
    pub(super) fn unworn_lean(&self, highland: f64) -> f64 {
        match self.scale {
            Scale::Regional => 0.0,
            Scale::Earth | Scale::Landforms | Scale::Planet if highland > HIGHLAND_AT_HOME => 0.25 * (highland - HIGHLAND_AT_HOME),
            Scale::Earth | Scale::Landforms | Scale::Planet => 0.6 * (highland - HIGHLAND_AT_HOME),
        }
    }

    /// The broad rises of the land: only ever up, so a lowland is a plain
    /// with uplands in it rather than a plain with basins under the sea's
    /// level, which would flood as lakes nobody dug. Zero in a regional world.
    pub(super) fn rolling(&self, gx: i32, gz: i32, highland: f64) -> f64 {
        if self.scale == Scale::Regional {
            return 0.0;
        }
        let rise = self.slow(gx, gz)[SLOW_ROLLING];
        smoothstep(-0.2, 0.6, rise) * (ROLLING_LOW + ROLLING_SPAN * highland)
    }

    /// The highest ground folded under the ceiling. See `CEILING_FROM`.
    pub(super) fn soft_ceiling(&self, height: f64) -> f64 {
        let (from, fold) =
            if self.scale == Scale::Planet && super::ranges::reworked() { (PLANET_CEILING_FROM, PLANET_FOLD) } else { (CEILING_FROM, 0.5) };
        if self.scale == Scale::Regional || height <= from {
            height
        } else {
            from + (height - from) * fold
        }
    }
}

// ---- climate provinces ----

/// How the weather half of the temperature is split between the provinces
/// and the local lobes, and how big a province is: lobes about eight hundred
/// kilometres across. The local lobes keep a share because a province has
/// cool hollows and warm slopes in it, and a birch wood is where they fall.
const WEATHER_LOCAL: f64 = 0.62;
pub(super) const WEATHER_REGIONAL: f64 = 0.7;
const WEATHER_SPACING: f64 = 1_600_000.0;

/// The same for rainfall, with provinces about three hundred and fifty
/// kilometres across -- rain is the more local of the two on a real map, and
/// it is the whole of what tells a forest country from a steppe. The local
/// lobes keep a little over half their old weight: enough that the origin's
/// forest-steppe has woods and meadows in it, not so much that a province is
/// the old mottle with an offset.
const RAIN_LOCAL: f64 = 0.6;
pub(super) const RAIN_REGIONAL: f64 = 1.0;
const RAIN_SPACING: f64 = 700_000.0;

/// The mosaic inside a province: glades in a forest, groves in a steppe.
///
/// **The cube of a field, not the field.** A field used straight moves every
/// column a little and the forest line a lot; its cube is near zero over
/// most of the ground and reaches its full weight rarely, which is what a
/// glade is -- a clearing now and then in a wood that is otherwise closed,
/// with an edge. Lobes about three hundred metres across.
const GLADE_FREQUENCY: f64 = 0.0016;
const GLADE_WEIGHT: f64 = 2.2;

/// How much wetter the ground is in a floodplain, a coastal flat or the
/// bottom of a valley than on the slope above it: where a marsh is in a
/// forest country, and where the wood is in a steppe one.
///
/// **Down from a fifth, and over a narrower band**: at a fifth every coastal
/// flat of the north was a bog, and the spawn search -- which looks for the
/// flattest dry ground near the sea -- woke all six northern test players in
/// one.
const LOWLAND_WETNESS: f64 = 0.14;

/// How much wetter the ground is at a pond's shore, and how far from its
/// water that eases off to nothing, in blocks -- in the `Catchments` edition.
///
/// **A lake waters the country round it** (TFC raises the rain by up to
/// forty-five millimetres round one): the trees close in on a pond in a
/// steppe and the grass stands thick on its shore, so a lake is a place you
/// see from a rise before you see the water. A third of a unit, twice the
/// valley's own (`LOWLAND_WETNESS`), over forty blocks: a grove round a pond,
/// not a forest province.
const LAKE_DAMP: f64 = 0.3;
const LAKE_DAMP_REACH: f64 = 40.0;

impl WorldGen {
    /// The weather half of the temperature: the local lobes it always was
    /// in a regional world, and a province under them at the Earth's scale.
    pub(super) fn weather_mix(&self, gx: i32, gz: i32, local: f64) -> f64 {
        let local = if PROVINCE_ONLY.with(std::cell::Cell::get) { 0.0 } else { local };
        match self.scale {
            Scale::Regional => local,
            Scale::Earth | Scale::Landforms | Scale::Planet => WEATHER_LOCAL * local + WEATHER_REGIONAL * self.slow(gx, gz)[SLOW_WEATHER],
        }
    }

    /// The rainfall: the local lobes, and a province under them. See
    /// `RAIN_SPACING`.
    pub(super) fn rain_mix(&self, gx: i32, gz: i32, local: f64) -> f64 {
        let local = if PROVINCE_ONLY.with(std::cell::Cell::get) { 0.0 } else { local };
        match self.scale {
            Scale::Regional => local,
            Scale::Earth | Scale::Landforms | Scale::Planet => RAIN_LOCAL * local + RAIN_REGIONAL * self.slow(gx, gz)[SLOW_RAIN],
        }
    }

    /// What the ground itself adds to the rain when a biome is chosen:
    /// glades and groves, and the wet bottoms of valleys. Zero in a regional
    /// world. See `GLADE_WEIGHT` and `LOWLAND_WETNESS`.
    ///
    /// **Added where the biome is chosen and nowhere else.** The tint of the
    /// leaves, the fertility of a field and the air a player feels read the
    /// rain without it: a glade is a hole in the trees, not a change of
    /// weather.
    pub(super) fn mosaic_wetness(&self, gx: i32, gz: i32, height: i32) -> f64 {
        if self.scale == Scale::Regional || PROVINCE_ONLY.with(std::cell::Cell::get) {
            return 0.0;
        }
        let patch = self.fbm(&self.ash_noise, f64::from(gx) - 90_017.0, f64::from(gz) + 60_013.0, GLADE_FREQUENCY, 2);
        let low = smoothstep(f64::from(SEA_LEVEL + 7), f64::from(SEA_LEVEL + 2), f64::from(height));
        let lake = if self.catchments() { LAKE_DAMP * self.lake_damp(gx, gz) } else { 0.0 };
        GLADE_WEIGHT * patch * patch * patch + LOWLAND_WETNESS * low + lake
    }

    /// How near a pond's water a column is, 1 at the shore and nothing past
    /// `LAKE_DAMP_REACH`. See `LAKE_DAMP`.
    ///
    /// **Four cells, not nine**: a pond and its rim are inside their cell
    /// (`earth_pond_candidate`) and the reach is under half a cell, so only
    /// the column's own cell and the three in its quarter can hold a pond
    /// near enough. The candidate is hashes; the basin is proved only where
    /// the candidate is near, and remembered (`lake_site`).
    pub(super) fn lake_damp(&self, gx: i32, gz: i32) -> f64 {
        let cell = EARTH_POND_CELL;
        let (cx, cz) = (gx.div_euclid(cell), gz.div_euclid(cell));
        let toward = |v: i32| if v.rem_euclid(cell) < cell / 2 { -1 } else { 1 };
        let (qx, qz) = (toward(gx), toward(gz));
        let mut damp: f64 = 0.0;
        for (dx, dz) in [(0, 0), (qx, 0), (0, qz), (qx, qz)] {
            let (lx, lz, radius, _) = self.earth_pond_candidate(cx + dx, cz + dz);
            let from_water = f64::from(gx - lx).hypot(f64::from(gz - lz)) - f64::from(radius);
            if from_water >= LAKE_DAMP_REACH || !self.pond_offered(cx + dx, cz + dz) {
                continue;
            }
            if self.lake_site(cx + dx, cz + dz).is_some() {
                damp = damp.max(smoothstep(LAKE_DAMP_REACH, 0.0, from_water));
            }
        }
        damp
    }
}

// ---- rivers by order ----

/// One order of river: a brook, a river or a great river.
///
/// Each is its own slow field read as a distance to its zero contour, as the
/// one river always was (`WorldGen::river`), with its own width, its own
/// valley and its own bed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct RiverOrder {
    /// How fast the field turns over; the rivers of an order are about half
    /// of one over this apart.
    pub frequency: f64,
    /// Whole lattice cells the field is shifted by, so two orders are two
    /// networks. `None` for the regional river, which is read exactly as the
    /// one field it always was.
    pub lattice: Option<f64>,
    /// Half the width of the channel, banks included, in blocks.
    pub half_width: f64,
    /// Half the width of the valley the channel lies in, in blocks.
    pub valley: f64,
    /// How far under the sea the bed is cut.
    pub depth: i32,
    /// Above the sea, in blocks: no river at or over the first, all of one
    /// at or under the second.
    pub fades: (f64, f64),
    /// The meander, as a wavelength and a reach in blocks: how the field is
    /// pushed about before it is read.
    ///
    /// **A river's field turns over far slower than a river bends.** A great
    /// river drawn off a field fifty kilometres across was a straight band a
    /// hundred metres wide for as far as anyone could see, and a real one
    /// swings through loops a few kilometres long. Pushing the point the
    /// field is read at, by a field of that size, bends the channel without
    /// changing how far apart the rivers are. `None` where the field is
    /// already as small as a bend: the brook, and the regional river.
    pub meander: Option<(f64, f64)>,
    /// How fast its water runs, calm and in a rapid. See `currents`.
    ///
    /// **Per order, because size is speed.** A great river is deep and
    /// heavy and runs at a walking pace through the flattest plain, and it
    /// seldom breaks into a rapid; a river of thirty metres is lazy on the
    /// flat and white where it leaves the hills; a brook is quick and shallow
    /// and a wading player stands in it whatever it does.
    pub flow: super::currents::Flow,
    /// Which way this order's courses run, in radians before the world's own
    /// turn, and how far off the origin the nearest one lies, as a share of a
    /// wave: `Some` only at `Scale::Landforms`, whose rivers are drawn as
    /// lines that cross the country rather than as the zero of a field that
    /// closes on itself. See `landforms::drained_field`.
    pub course: Option<(f64, f64)>,
    /// The order this one is a tributary of, by index in its world's list:
    /// `Some` only for the landforms' brooks, which run only near the river
    /// they feed. See `landforms::tributary_reach`.
    pub feeds: Option<usize>,
    /// Which drainage graph this order is read off, or `None` for a field's
    /// zero line: `Some` only in the `Catchments` edition, whose great rivers
    /// are a continent's drainage (`trunks`) and whose brooks and rivers the
    /// network that drains into them (`catchments`). `WorldGen::river` reads
    /// either off its graph.
    pub catchment: Option<Network>,
}

/// The two graphs of the `Catchments` edition's water. See `trunks` and
/// `catchments`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Network {
    /// A continent's drainage, counted to its last square kilometre on a
    /// lattice laid over the whole planet: the great rivers.
    Trunk,
    /// The 128-block lattice's brooks and rivers, five kilometres of each
    /// channel above the sea or the great river it falls into.
    Branches,
}

/// The regional world's one river: every number what it was.
pub(super) const REGIONAL_RIVERS: [RiverOrder; 1] = [RiverOrder {
    frequency: 0.0021,
    lattice: None,
    half_width: RIVER_HALF_WIDTH,
    valley: RIVER_HALF_WIDTH * WorldGen::RIVER_VALLEY_SPREAD,
    depth: RIVER_DEPTH,
    fades: (80.0, 25.0),
    meander: None,
    flow: super::currents::Flow { calm: 0.6, rapid: 2.2, reach: 48.0 },
    course: None,
    feeds: None,
    catchment: None,
}];

/// The Earth's three orders, widest first -- the order they are cut in, so a
/// brook's channel lies in the floor of a river's valley and not the other
/// way round.
///
/// * **A great river**: about a hundred and sixty metres of water, measured
///   across it (`a_brook_a_river_and_a_great_river_are_each_as_wide_as_their_order`),
///   eight deep in its channel, in a floodplain two kilometres wide, one
///   every twenty-odd kilometres of lowland. Nobody wades it.
/// * **A river**: twenty-five to thirty-five metres and four deep, a valley
///   six hundred wide, a few kilometres apart -- a swim, and in a fast reach
///   one that carries the swimmer (`WorldGen::river_current`).
/// * **A brook**: three or four metres and a block deep, in a dip seventy
///   wide, a few hundred metres apart -- and only in low country, where
///   water gathers rather than runs off.
///
/// **Measured against the Earth, a block a metre** (`how_real_the_water_is`,
/// two seeds, 640 km of straight walks each). Before: the great river 108
/// wide and 6 deep, the river 11 wide and 3 deep, the brook **one block**
/// wide and one deep, crossed 10 to 22 times a hundred kilometres. A river
/// eleven metres across is a stream on any map, and a brook one block wide
/// is a gutter a player steps over without seeing: the hierarchy had the
/// right shape and every rung a size too small. What a real country has is a
/// stream two to five metres wide and under a metre deep, a river fifteen to
/// sixty and two to five deep, and a large river a hundred to three hundred;
/// the widths below are those, and the brook is also closer together, since
/// a walk in wet lowland crosses a stream every kilometre or two and not
/// every five.
///
/// **The great river's floodplain was five kilometres**, and it cost the
/// generator more than any other field: the slope of a river's field is only
/// skipped where the field is further from zero than the valley is wide, and
/// a valley that wide is almost everywhere. Two kilometres is still a flat
/// that takes half an hour to cross, and the cull works over most of it.
///
/// Rejected: branching networks that join. A tributary meeting its river
/// needs the land to slope toward it, and every channel here holds water at
/// the sea's level; three networks that cross is what the water model can
/// keep, and a player following one downstream still reaches wider water.
///
/// Rejected too, for the brook: deeper. A stream two blocks deep is a swim
/// in a meadow, and the ford -- the place a stream can be walked across
/// without the current taking hold of anyone -- is the decision a river is
/// for (`river_current`). A block of water is wading.
pub(super) const EARTH_RIVERS: [RiverOrder; 3] = [
    RiverOrder {
        frequency: 0.000_019,
        lattice: Some(307.0),
        half_width: 140.0,
        valley: 900.0,
        depth: 8,
        fades: (110.0, 45.0),
        meander: Some((3_500.0, 450.0)),
        flow: super::currents::Flow { calm: 0.9, rapid: 1.4, reach: 240.0 },
        course: None,
        feeds: None,
        catchment: None,
    },
    RiverOrder {
        frequency: 0.000_14,
        lattice: Some(211.0),
        half_width: 32.0,
        valley: 300.0,
        depth: 4,
        fades: (80.0, 25.0),
        meander: Some((900.0, 110.0)),
        flow: super::currents::Flow { calm: 0.7, rapid: 2.6, reach: 64.0 },
        course: None,
        feeds: None,
        catchment: None,
    },
    // **Fourteen and six, not thirty and ten.** The water of every river here
    // stands at the sea's level, so a brook up a hillside is a ditch down to
    // the sea, and a channel five columns wide cut a trench into ground
    // fifteen blocks over its bed with walls six blocks tall -- found by
    // `a_hillside_is_a_stack_of_shelves_rather_than_a_flight_of_walls`, a wall
    // across a meadow slope where people walk. A brook runs where the land is
    // within a few blocks of the water, which is where one gathers anyway.
    //
    // **Seven across its half, for three or four of water.** A brook is a
    // block deep, so its water is only the middle of the cut where the bank
    // has come all the way down: two fifths of the half width either side.
    RiverOrder {
        frequency: 0.001_8,
        lattice: Some(101.0),
        half_width: 7.0,
        valley: 36.0,
        depth: 1,
        fades: (14.0, 6.0),
        meander: None,
        flow: super::currents::Flow { calm: 0.4, rapid: 1.2, reach: 24.0 },
        course: None,
        feeds: None,
        catchment: None,
    },
];

/// The steepest a two-octave river field ever gets, in units of its
/// frequency. What lets a column far from every river skip the four samples
/// that measure the field's slope: the distance to the line is at least
/// `|field| / (bound * frequency)`, so a field further from zero than the
/// valley is wide times that is a column no river reaches.
///
/// Measured rather than derived -- `the_river_cull_is_steeper_than_the_river_field_ever_gets`
/// samples the field's true slope and holds this number over it. **Four was
/// the guess, and it was wrong**: the regional field reaches 4.8 somewhere
/// in two hundred thousand samples, and a cull under the true slope skips
/// columns a valley reaches -- a river ending in a straight line, in a world
/// whose ground was promised not to move. Eight since the meanders, which
/// steepen a field where they squeeze it.
pub(super) const RIVER_SLOPE_BOUND: f64 = 8.0;

impl WorldGen {
    /// The orders of river this world's land is cut by.
    pub(super) fn river_orders(&self) -> &'static [RiverOrder] {
        match self.scale {
            Scale::Regional => &REGIONAL_RIVERS,
            Scale::Earth => &EARTH_RIVERS,
            Scale::Planet if self.catchments() => &super::catchments::CATCHMENT_RIVERS,
            Scale::Landforms | Scale::Planet => &super::landforms::LANDFORM_RIVERS,
        }
    }

    /// An order's river field at a point, -1..1, zero along its rivers: two
    /// octaves, each shifted by its own whole number of lattice cells so the
    /// orders are three networks and not one drawn three times. The regional
    /// river is the plain `fbm` it always was.
    pub(super) fn river_field(&self, order: &RiverOrder, x: f64, z: f64) -> f64 {
        // **A network has no field.** Its distance is a distance to a graph's
        // links (`catchment_reach`), and every reader of a river's field asks
        // the network its own way; one that forgot to is told "no river
        // here", which is a dry column and never a channel nobody can find.
        if order.catchment.is_some() {
            return 1.0;
        }
        let frequency = order.frequency;
        match order.lattice {
            None => self.fbm(&self.river_noise, x, z, frequency, 2),
            // Turned, for `far`'s reason: a river on a lattice line is a
            // straight line fifty kilometres long.
            Some(shift) => {
                if let Some(course) = order.course {
                    return self.drained_field(order, x, z, shift, course);
                }
                // The meander first, off the warp field at its own whole
                // offsets -- so the origin is still where it was. See
                // `RiverOrder::meander`.
                let (x, z) = self.meandered(order, x, z, shift);
                self.river_octaves(x, z, frequency, shift)
            }
        }
    }

    /// A river's point pushed about by its meander (`RiverOrder::meander`),
    /// or the point itself for an order that has none. On a planet the push
    /// is closed round the lap, so a meandering point is still a point of it.
    pub(super) fn meandered(&self, order: &RiverOrder, x: f64, z: f64, shift: f64) -> (f64, f64) {
        match (order.meander, self.lap()) {
            (Some((wavelength, reach)), None) => (
                x + self.warp_noise.get([x / wavelength + shift, z / wavelength - shift]) * reach,
                z + self.warp_noise.get([x / wavelength - shift - 17.0, z / wavelength + shift + 17.0]) * reach,
            ),
            (Some((wavelength, reach)), Some(lap)) => (
                x + lap.noise2(&self.warp_noise, x, z, 1.0 / wavelength, (shift, -shift)) * reach,
                z + lap.noise2(&self.warp_noise, x, z, 1.0 / wavelength, (-shift - 17.0, shift + 17.0)) * reach,
            ),
            (None, _) => (x, z),
        }
    }

    /// An order's two octaves of river noise at a point, -1 .. 1.
    ///
    /// **Half a cell off the lattice**, where every slow field is whole cells
    /// off. A whole-cell field is zero at the origin, which is what a
    /// province must be and what a river must not: every order's zero ran
    /// through every spawn, and the great river's floodplain flattened the
    /// country round it in every world -- a first day with no hill, no cliff
    /// and no copper.
    ///
    /// On a planet the octaves are not turned -- a turn mixes x into z and
    /// a turned field cannot close round a lap (`planet::Lap::far`) -- and
    /// the half cell keeps them off every lattice line just the same.
    pub(super) fn river_octaves(&self, x: f64, z: f64, frequency: f64, shift: f64) -> f64 {
        let (first, second) = match self.lap() {
            Some(lap) => (
                lap.noise2(&self.river_noise, x, z, frequency, (shift + 0.5, -shift + 0.37)),
                lap.noise2(&self.river_noise, x, z, frequency * 2.0, (shift + 31.29, -shift - 30.55)),
            ),
            None => {
                let (ax, az) = turned(x * frequency, z * frequency, 0);
                let (bx, bz) = turned(x * frequency * 2.0, z * frequency * 2.0, 1);
                (
                    self.river_noise.get([ax + shift + 0.5, az - shift + 0.37]),
                    self.river_noise.get([bx + shift + 31.29, bz - shift - 30.55]),
                )
            }
        };
        ((first + second * 0.5) / 1.5).clamp(-1.0, 1.0)
    }
}

// ---- ponds at the Earth's scale ----

/// Side of the square one Earth pond's site is drawn in, and the narrowest
/// and widest its bed reaches from its centre.
///
/// **A pond is tens of metres across.** The regional pond is three to six
/// from its centre, seven to thirteen blocks of water, and measured
/// (`how_real_the_water_is`) that is what every pond at the Earth's scale was
/// too: a pool a player jumps half across. A real pond -- a field pond, a
/// kettle hole, an old flooded pit -- is fifteen to fifty metres of water,
/// and so is this one, six to sixteen from its centre with its shore wobbling
/// a fifth of that in and out.
///
/// **In cells of a hundred and twenty-eight, not forty-eight**, because the
/// pond and its rim have to fit in its own cell (`lake_candidate`), and
/// because a bigger pond is not to be a more frequent one: the player said
/// the lakes were too many. See `POND_SHARE`.
pub(super) const EARTH_POND_CELL: i32 = 128;
pub(super) const EARTH_POND_SMALLEST: i32 = 6;
pub(super) const EARTH_POND_LARGEST: i32 = 16;
const EARTH_POND_SHALLOWEST: i32 = 2;
const EARTH_POND_DEEPEST: i32 = 5;
/// How far an Earth pond's shore wanders, as a share of its radius: the
/// regional two blocks on a radius of sixteen is a circle again.
const EARTH_POND_WOBBLE: f64 = 0.18;
const _: () = assert!(2 * (EARTH_POND_LARGEST + 5) < EARTH_POND_CELL, "a pond and its rim do not fit in their cell");

/// One pond cell in this many is offered a pond at the Earth's scale.
///
/// **A pond is a find again.** The regional world had sixty-seven ponds to a
/// square kilometre, and the Earth's flatter lowlands let a hundred and
/// seventeen through the same rim test (`scale_water`): a pond every ninety
/// metres, which is a marsh country everywhere rather than a meadow with
/// water in it. A third of the cells was about forty to the square
/// kilometre, and the wide lakes now carry the standing water a country has.
///
/// **A sixth was about twenty**, because forty was still "озёра слишком
/// частые": a pond every hundred and sixty metres meant a player never
/// once had to carry water or think about where to camp.
///
/// **A third again, of cells seven times the area**, since the ponds grew to
/// their real size (`EARTH_POND_CELL`): a cell a hundred and twenty-eight on a
/// side holds a pond of forty metres where one of forty-eight held one of
/// ten, and a wider rim is refused more often, so the count per square
/// kilometre fell to a few however the share was set. The number that has
/// to stay down is how often a walk meets standing water, and it did -- see
/// the CHANGELOG for the before and after.
const POND_SHARE: u32 = 3;

/// One spring in this many gets a lake at its head. See `head_lake`.
const HEAD_LAKE_SHARE: u32 = 3;
/// Blocks of bank between a head lake's shore and its spring.
const HEAD_LAKE_GAP: f64 = 4.0;

impl WorldGen {
    /// Whether a pond's cell is offered one at all, before its rim is read:
    /// always in a regional world, one in `POND_SHARE` at the Earth's scale.
    /// Asked first because it is a hash and the rim is forty columns of
    /// terrain.
    pub(super) fn pond_offered(&self, cell_x: i32, cell_z: i32) -> bool {
        self.scale == Scale::Regional
            || hash2(self.wrap_cell(cell_x, EARTH_POND_CELL), cell_z, self.seed.wrapping_add(0x90D5)).is_multiple_of(POND_SHARE)
            || self.head_lake(cell_x, cell_z).is_some()
            // A tarn or a crater lake is always tried (`glacial`,
            // `volcanoes`), and every cell of the scoured lake country is.
            || self.ice_fire_pond(cell_x, cell_z).is_some()
            || (self.ice_and_fire() && self.scoured(cell_x * EARTH_POND_CELL + EARTH_POND_CELL / 2, cell_z * EARTH_POND_CELL + EARTH_POND_CELL / 2))
    }

    /// **A lake at the head of a river**, in the `Catchments` edition: the
    /// spring in this pond's cell (`catchments::spring_in_cell`), one in
    /// `HEAD_LAKE_SHARE` of them, as the point the water leaves the lake
    /// and which way it goes. TFC gives a lake to one source in three, and
    /// it is the place a river is *from* -- a player who follows a brook up
    /// finds where it came out of, not a channel that stops in a meadow.
    ///
    /// **Still a proved basin** (`judge_lake_site`): only the place the pond
    /// is tried at moves, a lake's width upstream of the spring so the
    /// brook's channel is not cut through its rim -- a rim with a channel
    /// through it is refused, and a pond whose rim is refused is no pond.
    ///
    /// Rejected: **a lake at every head.** A third is TFC's number, and a
    /// pond at the top of every brook is a string of beads, a pattern a
    /// player reads as a rule within an hour.
    pub(super) fn head_lake(&self, cell_x: i32, cell_z: i32) -> Option<((f64, f64), (f64, f64))> {
        if !self.catchments()
            || !hash2(self.wrap_cell(cell_x, EARTH_POND_CELL), cell_z, self.seed.wrapping_add(0x4EAD)).is_multiple_of(HEAD_LAKE_SHARE)
        {
            return None;
        }
        self.spring_in_cell(cell_x, cell_z)
    }

    /// The side of a pond's cell at this world's scale.
    pub(super) fn pond_cell(&self) -> i32 {
        match self.scale {
            Scale::Regional => LAKE_CELL,
            Scale::Earth | Scale::Landforms | Scale::Planet => EARTH_POND_CELL,
        }
    }

    /// How far a pond's shore wanders at this radius: the regional two
    /// blocks, or a share of the radius at the Earth's scale.
    pub(super) fn pond_wobble(&self, radius: i32) -> f64 {
        match self.scale {
            Scale::Regional => LAKE_WOBBLE,
            Scale::Earth | Scale::Landforms | Scale::Planet => (f64::from(radius) * EARTH_POND_WOBBLE).max(LAKE_WOBBLE),
        }
    }

    /// The radii a pond is drawn between at this world's scale.
    #[cfg(test)]
    pub(super) fn pond_radii(&self) -> std::ops::RangeInclusive<i32> {
        match self.scale {
            Scale::Regional => 3..=LAKE_MAX_RADIUS,
            Scale::Earth | Scale::Landforms | Scale::Planet => EARTH_POND_SMALLEST..=EARTH_POND_LARGEST,
        }
    }

    /// Where an Earth pond's cell would put its pond, before the ground is
    /// asked: the regional arithmetic with the Earth's sizes, and more small
    /// ponds than large -- the radius is the square of an even roll.
    pub(super) fn earth_pond_candidate(&self, cell_x: i32, cell_z: i32) -> (i32, i32, i32, i32) {
        let salt = self.seed.wrapping_add(0x1A4E);
        let margin = EARTH_POND_LARGEST + self.pond_wobble(EARTH_POND_LARGEST).ceil() as i32 + 2;
        let play = (EARTH_POND_CELL - 2 * margin) as u32;
        let centre_x = cell_x * EARTH_POND_CELL + margin + (hash2(self.wrap_cell(cell_x, EARTH_POND_CELL), cell_z, salt) % play) as i32;
        let centre_z = cell_z * EARTH_POND_CELL + margin + (hash2(cell_z, self.wrap_cell(cell_x, EARTH_POND_CELL), salt ^ 0x7B1D) % play) as i32;
        let even = f64::from(hash2(self.wrap_cell(cell_x, EARTH_POND_CELL), cell_z, salt ^ 0x3A11) % 1_000) / 1_000.0;
        let radius = EARTH_POND_SMALLEST + (f64::from(EARTH_POND_LARGEST - EARTH_POND_SMALLEST) * even * even).round() as i32;
        let depth = EARTH_POND_SHALLOWEST
            + (hash2(self.wrap_cell(cell_x, EARTH_POND_CELL), cell_z, salt ^ 0xD3E9) % (EARTH_POND_DEEPEST - EARTH_POND_SHALLOWEST + 1) as u32) as i32;
        // On a cirque's floor or a crater's, where the cell has one: the
        // pond at the floor's middle, as wide as the floor lets its rim lie
        // flat, and as deep as a tarn is.
        if let Some((x, z, wide)) = self.ice_fire_pond(cell_x, cell_z) {
            return (x, z, wide, EARTH_POND_DEEPEST);
        }
        // At a river's head, where the cell has one (`head_lake`): the pond
        // upstream of the spring by its own width and a little, kept inside
        // the cell's play like any other, and not moved at all if keeping it
        // in would put it back over the channel.
        if let Some(((sx, sz), (dx, dz))) = self.head_lake(cell_x, cell_z) {
            let back = f64::from(radius) + self.pond_wobble(radius) + HEAD_LAKE_GAP;
            let (lx, lz) = ((sx - dx * back).round() as i32, (sz - dz * back).round() as i32);
            let low = (cell_x * EARTH_POND_CELL + margin, cell_z * EARTH_POND_CELL + margin);
            let high = (low.0 + play as i32 - 1, low.1 + play as i32 - 1);
            let (cx, cz) = (lx.clamp(low.0, high.0), lz.clamp(low.1, high.1));
            if (f64::from(cx) - sx).hypot(f64::from(cz) - sz) >= back - 1.0 {
                return (cx, cz, radius, depth);
            }
        }
        (centre_x, centre_z, radius, depth)
    }
}

// ---- lakes wider than a pond ----

/// Side of the square one wide lake's site is drawn in, in blocks.
pub(super) const WIDE_LAKE_CELL: i32 = 2_048;
/// The narrowest and widest a wide lake's bed reaches from its centre.
///
/// **A lake is hundreds of metres to a kilometre across.** It was fourteen
/// to forty-eight from the centre -- thirty to a hundred metres of water,
/// measured (`how_real_the_water_is`): a pond with a name, and nothing a
/// player would call a lake on a map. Forty to four hundred and twenty is
/// eighty metres to most of a kilometre, rolled as a square so most lakes are
/// a couple of hundred metres and one in a few is a water to plan a crossing
/// round. The cell grew with it, to two kilometres: measured, that is about
/// one lake to a hundred square kilometres, a lake a day's walk apart --
/// four kilometres was one to seven hundred, and a player could live out a
/// world without seeing one.
///
/// **Wider than any pond**, which the assertion under it holds: a pond's rim
/// is refused inside a lake's footprint (`wide_lake_within`), and a lake that
/// could be smaller than a pond would be a pond judged twice.
pub(super) const WIDE_LAKE_SMALLEST: i32 = 40;
pub(super) const WIDE_LAKE_LARGEST: i32 = 420;
const _: () = assert!(WIDE_LAKE_SMALLEST > EARTH_POND_LARGEST && WIDE_LAKE_SMALLEST > LAKE_MAX_RADIUS);
/// How far under the water the middle of a wide lake's bed lies: five to
/// twenty-five, deeper with the lake -- a real lake of a few hundred metres
/// is five to thirty deep, and the old four to nine was a pond's.
const WIDE_LAKE_SHALLOWEST: i32 = 5;
const WIDE_LAKE_DEEPEST: i32 = 25;
/// How far a wide lake's shore wanders in and out of its radius, as a share
/// of it: a pond's wobble of two blocks on a radius of forty is a circle.
const WIDE_LAKE_WOBBLE: f64 = 0.22;
/// The highest the ground under a wide lake's centre may stand: lakes are a
/// lowland's and a plateau's, not a mountainside's.
const WIDE_LAKE_HIGHEST: i32 = SEA_LEVEL + 60;
/// How many wide lake sites one thread remembers. A site is two kilometres
/// on a side, so this is a band of the world far wider than anybody streams.
const WIDE_LAKE_SITES_KEPT: usize = 64;

/// How far out from a wide lake's shore its banks are eased down to the
/// water, in blocks, for a radius: twelve and a fifth of the radius.
///
/// **A lake of four hundred metres is not a pond with its rim test
/// scaled.** The rim of a pond is a ring of a hundred columns that may rise
/// three blocks, and ground that level for a hundred columns is common; a
/// ring three kilometres round that level is not, and at a pond's spread
/// almost no lake of a real size would ever be accepted. So a wide lake may
/// sit in ground that rises well over its water round it (`wide_rim_spread`)
/// -- and then its water would meet the higher side as a wall. The skirt is what makes that a shore:
/// every column within it that stands over the water is pulled toward a
/// block over it, eased over the skirt's width, the way `river` eases a
/// valley down to its floodplain. Only ever downward and never under a block
/// over the water, so no column that held the lake in stops holding it.
///
/// Rejected: filling a noise field's local hollows. Real-looking and cheap,
/// and it has no rim to prove closed -- the one thing a lake here must have,
/// because water is conserved and a lake that leaks runs into the wood on its
/// first tick.
pub(super) fn wide_skirt(radius: i32) -> i32 {
    12 + radius / 5
}

/// How far the rim of a wide lake may rise over its water and still hold
/// the lake: three quarters of the skirt, which eases a rise that size into a
/// slope of about one in one at its steepest -- a lake in hills, with a
/// steep shore on its high side, which is what a lake in hills has.
///
/// **Measured, not guessed** (`why_wide_lakes_are_refused`): round the
/// sites a temperate world offers, the ring of a lake of eighty to eight
/// hundred metres rises twenty to eighty blocks from its lowest column to its
/// highest. At a pond's three blocks -- which is what the wide lake was held
/// to -- one site in two hundred and fifty-six was accepted, and none of a
/// real size. The ground here is hills; a lake that waits for a plain a
/// kilometre across finds none.
fn wide_rim_spread(radius: i32) -> i32 {
    wide_skirt(radius) * 3 / 4
}

/// How far under a wide lake's water a few columns of its rim may lie, as a
/// sill the lake raises to its own level.
///
/// **The water is not set by the lowest column of the rim any more**, and
/// this is why. A ring kilometres round crosses a dip somewhere -- a gully, a
/// fold of a hill -- and water at the lowest column is a lake set by the one
/// low place on its shore, tens of blocks under the country round it: a pit.
/// So the water stands at the lowest tenth of the ring (`judge_wide_lake`),
/// and the columns of the ring under it, which may be no further under it
/// than this, are raised to it: a sill a block or three high, which is what
/// holds a real lake in at its outlet. Deeper than that is a valley, and a
/// lake across a valley is a dam; refused.
const WIDE_LAKE_SILL: i32 = 3;

thread_local! {
    static WIDE_LAKE_SITES: RefCell<TileStore<Option<Lake>>> =
        RefCell::new(TileStore::<Option<Lake>>::new(WIDE_LAKE_SITES_KEPT));
}

/// How far out a wide lake's rim ring is judged from, for a radius.
fn wide_edge(radius: i32) -> i32 {
    radius + (f64::from(radius) * WIDE_LAKE_WOBBLE).ceil() as i32
}

impl WorldGen {
    /// Where the wide lake of a cell would be, before the ground is asked.
    /// Kept wholly inside its cell, rim ring and skirt and all, as a pond is
    /// in its.
    ///
    /// **More small lakes than large**: the radius is the square of an even
    /// roll, so a lake of four hundred is a find and a lake of eighty is a
    /// lake. Deeper with its size, and a little either way.
    pub(super) fn wide_lake_candidate(&self, cell_x: i32, cell_z: i32) -> (i32, i32, i32, i32) {
        let salt = self.seed.wrapping_add(0x71DE_1A4E);
        let margin = wide_edge(WIDE_LAKE_LARGEST) + wide_skirt(WIDE_LAKE_LARGEST) + 2;
        let play = (WIDE_LAKE_CELL - 2 * margin) as u32;
        let centre_x = cell_x * WIDE_LAKE_CELL + margin + (hash2(self.wrap_cell(cell_x, WIDE_LAKE_CELL), cell_z, salt) % play) as i32;
        let centre_z = cell_z * WIDE_LAKE_CELL + margin + (hash2(cell_z, self.wrap_cell(cell_x, WIDE_LAKE_CELL), salt ^ 0x9E37) % play) as i32;
        let even = f64::from(hash2(self.wrap_cell(cell_x, WIDE_LAKE_CELL), cell_z, salt ^ 0x51ED) % 1_000) / 1_000.0;
        let share = even * even;
        let radius = WIDE_LAKE_SMALLEST + (f64::from(WIDE_LAKE_LARGEST - WIDE_LAKE_SMALLEST) * share).round() as i32;
        let spread = WIDE_LAKE_DEEPEST - WIDE_LAKE_SHALLOWEST;
        let depth = WIDE_LAKE_SHALLOWEST
            + (f64::from(spread) * 0.7 * share).round() as i32
            + (hash2(self.wrap_cell(cell_x, WIDE_LAKE_CELL), cell_z, salt ^ 0xDEE9) % (spread * 3 / 10 + 1) as u32) as i32;
        (centre_x, centre_z, radius, depth)
    }

    /// The wide lake of a cell, if the ground holds one; remembered per
    /// thread like a pond's. Judged exactly as a pond is -- the rim ring read
    /// before the bed exists, the water at its lowest column, and refused if
    /// the ring spreads further than `wide_rim_spread` -- so the closure is
    /// proved the same way. See `WorldGen::lake_site`.
    pub(super) fn wide_lake_site(&self, cell_x: i32, cell_z: i32) -> Option<Lake> {
        if self.scale == Scale::Regional {
            return None;
        }
        let key = (self.key(), cell_x, cell_z);
        let known = WIDE_LAKE_SITES.with(|store| store.borrow().tiles.get(&key).copied());
        if let Some(site) = known {
            return site;
        }
        let site = self.judge_wide_lake(cell_x, cell_z);
        WIDE_LAKE_SITES.with(|store| *store.borrow_mut().get_or_insert(key, || site))
    }

    fn judge_wide_lake(&self, cell_x: i32, cell_z: i32) -> Option<Lake> {
        let (cx, cz, radius, depth) = self.wide_lake_candidate(cell_x, cell_z);
        // **No lake on the polar cap**, in the newest edition: the sheet is
        // the flattest ground there is, so its ring passed the judge as a
        // basin's -- and the lake it made was a ring a kilometre across, its
        // skirt cutting the sheet down a dozen blocks to water that was never
        // there to freeze (`whole_region.png`, the ring on the ice). The
        // first edition keeps the lakes it already drew.
        if self.ice_and_fire() && self.polar_cap(cx, cz) > 0.0 {
            return None;
        }
        let centre = self.terrain_height(cx, cz);
        if !(LAKE_MIN_WATER..=WIDE_LAKE_HIGHEST).contains(&centre) {
            return None;
        }
        // Whatever the water turns out to be, every column of the ring has
        // to lie between a sill under it and the spread over it, so a ring
        // wider than both together is refused as soon as it is seen to be.
        let widest = wide_rim_spread(radius) + WIDE_LAKE_SILL;
        let edge = wide_edge(radius);
        let (inner, outer) = (edge * edge, (edge + 1) * (edge + 1));
        let (mut lowest, mut highest) = (i32::MAX, i32::MIN);
        let mut ring: Vec<i32> = Vec::with_capacity((7 * edge + 8) as usize);
        // Row by row, and only as far along each row as the ring reaches:
        // the square round a lake of four hundred is a million columns and
        // its ring three thousand.
        for dz in -(edge + 1)..=(edge + 1) {
            let far = f64::from(outer - dz * dz).sqrt().floor() as i32;
            for dx in -far..=far {
                let d2 = dx * dx + dz * dz;
                if d2 <= inner || d2 > outer {
                    continue;
                }
                let h = self.terrain_height(cx + dx, cz + dz);
                lowest = lowest.min(h);
                highest = highest.max(h);
                if highest - lowest > widest || lowest < LAKE_MIN_WATER - WIDE_LAKE_SILL {
                    return None;
                }
                ring.push(h);
            }
        }
        ring.sort_unstable();
        let water = ring[ring.len() / 10];
        if water < LAKE_MIN_WATER || lowest < water - WIDE_LAKE_SILL || highest - water > wide_rim_spread(radius) {
            return None;
        }
        Some(Lake { centre_x: cx, centre_z: cz, radius, depth, water, wide: true })
    }

    /// How far a wide lake's water reaches at this column, squared. See
    /// `WIDE_LAKE_WOBBLE`.
    ///
    /// **The wobble's field turns over with the lake's size**, so a lake of
    /// four hundred has bays and points a hundred metres long rather than
    /// the same forty-metre ripple a lake of forty has, which on a shore that
    /// long is a saw blade.
    pub(super) fn wide_lake_reach2(&self, radius: i32, gx: i32, gz: i32) -> i32 {
        let frequency = 0.018 * f64::from(WIDE_LAKE_SMALLEST) / f64::from(radius.max(WIDE_LAKE_SMALLEST));
        let wobble = self.fbm(&self.lake_noise, f64::from(gx) + 7_001.0, f64::from(gz) - 3_003.0, frequency, 2)
            * WIDE_LAKE_WOBBLE
            * f64::from(radius);
        let reach = (f64::from(radius) + wobble).max(1.0);
        (reach * reach).round() as i32
    }

    /// The wide lake whose footprint -- bed or rim ring -- this column is in,
    /// and the squared distance to its centre.
    pub(super) fn wide_lake_near(&self, gx: i32, gz: i32) -> Option<(Lake, i32)> {
        if self.scale == Scale::Regional {
            return None;
        }
        let (cell_x, cell_z) = (gx.div_euclid(WIDE_LAKE_CELL), gz.div_euclid(WIDE_LAKE_CELL));
        let (cx, cz, radius, _) = self.wide_lake_candidate(cell_x, cell_z);
        let (dx, dz) = (gx - cx, gz - cz);
        let d2 = dx * dx + dz * dz;
        let outer = wide_edge(radius) + 1;
        if d2 > outer * outer {
            return None;
        }
        self.wide_lake_site(cell_x, cell_z).map(|lake| (lake, d2))
    }

    /// The ground at a column with a wide lake's banks eased down to it, and
    /// its sill raised to its water. See `wide_skirt` and `WIDE_LAKE_SILL`.
    /// `terrain` itself everywhere no lake's shore reaches, and in a regional
    /// world.
    pub(super) fn wide_lake_shore(&self, gx: i32, gz: i32, terrain: i32) -> i32 {
        if self.scale == Scale::Regional {
            return terrain;
        }
        let (cell_x, cell_z) = (gx.div_euclid(WIDE_LAKE_CELL), gz.div_euclid(WIDE_LAKE_CELL));
        let (cx, cz, radius, _) = self.wide_lake_candidate(cell_x, cell_z);
        let (dx, dz) = (gx - cx, gz - cz);
        let d2 = dx * dx + dz * dz;
        let skirt = wide_skirt(radius);
        let edge = wide_edge(radius);
        let outer = edge + 1 + skirt;
        if d2 > outer * outer {
            return terrain;
        }
        let Some(lake) = self.wide_lake_site(cell_x, cell_z) else {
            return terrain;
        };
        // **The ring is the lake's wall**: every column of it at least the
        // water, which is the whole of why the water cannot leave. The judge
        // let no column of it lie more than a sill under.
        if d2 > edge * edge && d2 <= (edge + 1) * (edge + 1) && terrain < lake.water {
            return lake.water;
        }
        let bank = lake.water + 1;
        if terrain <= bank {
            return terrain;
        }
        let shore = f64::from(self.wide_lake_reach2(radius, gx, gz)).sqrt();
        let out = ((f64::from(d2).sqrt() - shore) / f64::from(skirt)).clamp(0.0, 1.0);
        let eased = bank + (f64::from(terrain - bank) * smoothstep(0.0, 1.0, out)).round() as i32;
        terrain.min(eased)
    }

    /// Whether any wide lake's footprint or skirt comes within `reach` of a
    /// column, on either axis. A pond that would is refused
    /// (`judge_lake_site`): a pond in a lake's rim would be judged on ground
    /// the lake then floods, and one in its skirt on ground the skirt then
    /// lowers from under the pond's own water.
    pub(super) fn wide_lake_within(&self, gx: i32, gz: i32, reach: i32) -> bool {
        if self.scale == Scale::Regional {
            return false;
        }
        for cell_z in (gz - reach).div_euclid(WIDE_LAKE_CELL)..=(gz + reach).div_euclid(WIDE_LAKE_CELL) {
            for cell_x in (gx - reach).div_euclid(WIDE_LAKE_CELL)..=(gx + reach).div_euclid(WIDE_LAKE_CELL) {
                let (cx, cz, radius, _) = self.wide_lake_candidate(cell_x, cell_z);
                let span = wide_edge(radius) + 1 + wide_skirt(radius) + reach;
                if (gx - cx).abs() > span || (gz - cz).abs() > span {
                    continue;
                }
                if self.wide_lake_site(cell_x, cell_z).is_some() {
                    return true;
                }
            }
        }
        false
    }
}

// ---- trees as tall as their kind ----

/// How tall an old tree's bole is at the Earth's scale, shortest and tallest.
///
/// **Taller than the tallest ordinary crown of its wood by a head**, for the
/// landmark's reason (`Biome::old_tree_share`): a forest oak's trunk reaches
/// thirteen with its branch height (`trunks` plus `branches::BRANCH_TALLER`)
/// and its crown two or three over that, and an old tree of sixteen to twenty
/// with its crown over it clears that wood from outside it.
///
/// **It was twenty-three to thirty**, with every oak round it at twenty, and
/// the player's words for that wood were "не все деревья высотой с 10ти
/// этажный дом". A landmark is a tree a head over its neighbours, not a tower
/// over a wood of towers; see `trunks` for the wood.
pub(super) const EARTH_OLD_TRUNK: (i32, i32) = (16, 20);

impl WorldGen {
    /// The trunk range a biome's trees grow at this world's scale:
    /// `regional`, the biome's own `tree_shape` range, in a regional world.
    ///
    /// **Heights a player reads as trees, most of them eight to sixteen to the
    /// top of the wood.** A block is a metre, and the regional trunks were four
    /// to eleven: an oak the height of a house. The Earth's scale first set
    /// them as tall as the kind grows at its tallest -- a forest oak seventeen
    /// to twenty-four metres to its crown, a fir sixteen to twenty-four -- and
    /// the wood that made was the player's "деревья высотой с 10ти этажный
    /// дом": measured (`how_tall_the_trees_stand`), the middle oak's wood
    /// topped out at nineteen, the middle fir and birch at nineteen, the middle
    /// maple at twenty-one, and a third of the oaks stood over twenty. A player
    /// is two blocks tall and sees a wood from inside it, where a crown twenty
    /// up is a ceiling nobody looks at, and the tallest trees of a kind are
    /// what the *old* trees are for (`EARTH_OLD_TRUNK`).
    ///
    /// So the ordinary trunks are what a wood's middle tree is rather than
    /// its tallest: an oak's six to ten (nine to thirteen with its branch
    /// height, and the crown over that), a birch's seven to eleven, a fir's
    /// ten to fourteen, a swamp tree's five to eight -- the shortest a crown
    /// still clears a walking player under (`a_swamp_tree_holds_its_crown_
    /// over_a_standing_player`) -- and a dead wood's snags six to eleven. The
    /// acacia keeps five to nine, which was already its height. The tundra's
    /// firs stay stunted, as the regional table has them.
    ///
    /// **Not wider.** A tree's reach is the border the tree pass walks and
    /// the width of every chunk's column cache (`OLD_TREE_REACH`,
    /// `FEATURE_MARGIN`), and a crown five columns from its trunk is what a
    /// forest-grown tree has -- the broad spreading crown is an oak alone in a
    /// field, and those are the old trees.
    ///
    /// **Only the heights.** Which trees stand where, what they are made of
    /// and how they grow from a sapling are the tree tables' and the growth
    /// rules' (`tree_spacing`, `branches::tree_stage_cells`), and a tree a
    /// player grows from a sapling is a young one: it stops at the height a
    /// sapling reaches in a lifetime, shorter than the old forest round it.
    pub(super) fn trunks(&self, biome: Biome, regional: (i32, i32)) -> (i32, i32) {
        if self.scale == Scale::Regional {
            return regional;
        }
        match biome {
            Biome::Forest | Biome::Plains | Biome::Hills | Biome::Steppe => (6, 10),
            Biome::BirchForest => (7, 11),
            Biome::Swamp => (5, 8),
            Biome::Taiga => (10, 14),
            Biome::Savanna => (5, 9),
            Biome::DeadForest => (6, 11),
            _ => regional,
        }
    }

    /// An old tree's trunk range at this world's scale.
    pub(super) fn old_trunks(&self) -> (i32, i32) {
        match self.scale {
            Scale::Regional => (OLD_TRUNK_SHORTEST, OLD_TRUNK_TALLEST),
            Scale::Earth | Scale::Landforms | Scale::Planet => EARTH_OLD_TRUNK,
        }
    }
}

/// Measurements of scale, and pictures of it. Nothing here asserts.
///
/// ```text
/// PRIMITIVE_SCALE_DUMP=C:/absolute/dir PRIMITIVE_SCALE_TAG=after \
///     cargo test -p primitive_shared --release --lib -- --ignored --nocapture scale::tools
/// ```
///
/// **Give `PRIMITIVE_SCALE_DUMP` an absolute directory**: a test runs in the
/// crate's own directory, and a relative path writes the pictures somewhere
/// nobody looks. `PRIMITIVE_SCALE=regional` measures a world from before the
/// Earth scale instead, which is how a regional world is checked against the
/// numbers it had.
#[cfg(test)]
#[path = "scale_tools_tests.rs"]
mod tools;

#[cfg(test)]
#[path = "scale_tests.rs"]
mod tests;

#[cfg(test)]
mod island_scratch {
    use super::super::*;
    #[test]
    #[ignore = "scratch"]
    fn why_is_the_island_wet() {
        let gen = WorldGen::new(7);
        let (x, z) = (-126059, -644595);
        let basin = gen.basin(x, z);
        println!("open {} island {:?} continent {} base {} terrain {} height {} biome {:?}", gen.open_sea(x, z, basin), gen.island_field(x, z), gen.continent(x, z), gen.coast_profile(gen.continent(x, z), basin), gen.terrain_height(x, z), gen.height_at(x, z), gen.biome_at(x, z));
        for order in gen.river_orders() {
            println!("order {} field {}", order.half_width, gen.river_field(order, f64::from(x), f64::from(z)));
        }
    }
}
