//! The world as a planet: closed from east to west, and ice from the last
//! forest to either pole.
//!
//! ## What was decided
//!
//! The owner's words were that the world is a planet and that its size is the
//! player's choice when the world is made, up to the Earth's own: forty
//! thousand and seventy-five kilometres round the equator, a block a metre.
//! Every world before this one was a plane that went on for ever, cut from a
//! globe that existed only as a latitude (`BLOCKS_PER_DEGREE`).
//!
//! ## A ball, on a grid
//!
//! **Chosen: each chunk row is a ring as long as its parallel, on a flat
//! grid** -- a sinusoidal projection (`docs/world/sphere_plan.md`, option
//! (a); the `Globe` edition, see "The globe" below). Walk east for long
//! enough and you come back from the west, sooner the further north you
//! are: the seventieth parallel is a third of the equator's walk, as on the
//! Earth. Walk north and the country turns to taiga, tundra and then ice
//! that does not end -- the polar cap is the edge of the world, a place
//! with weather in it rather than a wall nobody can see. A meridian is half
//! the circumference long, so the climate bands are where a player who
//! knows the Earth expects them, and **the share of the planet poleward of
//! sixty-six degrees is the sphere's 8.6%**. Up is +y in every column,
//! every block is a block and grid north is north, as before: the one
//! place the rows meet out of step is a seam laid under open sea
//! (`worldgen::seam`), and the poles end in a tube of ice no narrower than
//! twice the widest view (`bad_engine_core::wrap::P_MIN`).
//!
//! Rejected, and **kept as the older editions**: **a cylinder** -- x read
//! round the equator's lap in every row and z from pole to pole. It was the
//! first planet and every world made before the ball is still one, to the
//! block. Its lie is that a parallel near the pole is as long as the
//! equator: poleward of sixty-six degrees was 26.7% of the planet where a
//! sphere has 8.6%, and walking round the seventieth parallel took as long
//! as round the equator. That was meant to be a lie told in country nobody
//! lives in (`POLAR_CAP`); once the ice and the tundra were drawn, it was a
//! quarter of the world.
//!
//! Rejected: **a cube-sphere** -- six flat faces glued at their edges, and
//! with it every other true sphere. "Up" is +y in every line of this game --
//! the physics, the light, the water, the generator, the anticheat, the
//! mesher and the wire all mean the same thing by it -- and a cube turns the
//! horizontal frame by a quarter at each of twelve edges, with eight corners
//! where only three quarters of a turn of ground meet, in temperate country
//! at about thirty-five degrees. Every oriented block, every yaw on the wire
//! and every neighbour lookup would be rotated across faces: more than a
//! hundred files, for seams where a block is not a block in the middle of
//! the land. The ball on a grid keeps its one seam in the sea.
//!
//! Rejected too: **an equal-area cylinder** (z as the sine of latitude),
//! which swaps a lie about area for a lie about shape -- eight to one at
//! seventy degrees -- and **a torus**, z wrapping as x does, which would
//! bring a player walking north back from the south through the other pole
//! without ever having been cold.
//!
//! ## Where the seam is, and why nothing sees it
//!
//! *On a cylinder* -- every older edition; a globe's seam is a path under
//! the sea (`worldgen::seam`) and "The globe" below says how its fields
//! close. The planet is `circumference` blocks round. Its own x runs from nought to
//! one short of that, and the line where it closes is the planet's date
//! line: a world's origin is laid half a lap away from it
//! (`meridian_with_land`), so a new player starts on the far side of the
//! globe from the one meridian where the numbers jump.
//!
//! **Every field the generator reads is periodic in x with exactly the
//! circumference**, so the column one block west of the seam and the column
//! one block east of it are as continuous as any two columns anywhere:
//!
//! * The noise fields read through a lattice that closes (`Lap::noise2`):
//!   along x the frequency is rounded to a whole number of lattice cells a
//!   lap, and the lattice index is taken round that number before it is
//!   hashed, through the very permutation table the plane's noise used.
//!   **The same table and the same gradient arithmetic**, so a field on the
//!   planet has exactly the distribution it had on the plane and every
//!   threshold in this generator -- tuned on the plane over years -- means
//!   what it meant. Rounding the frequency moves a field by under a tenth
//!   of a percent on the Earth's lap, and by a few per cent on the
//!   smallest.
//! * Everything rolled from a hash -- a tree, a lake, a ruin, an island --
//!   is rolled from a coordinate taken round the lap first (`WorldGen::wrap_x`,
//!   `WorldGen::wrap_cell`), and every cell a site is drawn in divides the
//!   circumference (`LAP_UNIT`).
//!
//! Rejected: **reading the noise on a circle in three dimensions** -- x as
//! an angle, the field sampled at `(r cos a, r sin a, z)`. It is what was
//! asked for in the first sketch, and it is seamless, and it is not the same
//! noise: a slice of three-dimensional Perlin noise has another spread of
//! values than the two-dimensional field every threshold here was measured
//! on, so every biome share, every coast and every river would have had to
//! be measured again. It also costs twice the lattice corners. The lattice
//! that closes is periodic for the same reason and is the plane's own noise.
//!
//! Rejected too: **blending the two sides across a band.** A blend of two
//! fields is a field with half the contrast in the middle of the band, and a
//! tree, a lake or a ruin cannot be blended at all -- it is either there or
//! not, and a band where it is both is the seam.
//!
//! **Old worlds do not move.** Every arithmetic here is under
//! `WorldGen::lap`, which is `None` for every scale but `Scale::Planet`, and
//! the prints of all three older generators are held to the bit
//! (`an_old_worlds_new_chunks_are_the_old_generators_to_the_block`,
//! `the_planet_moves_no_older_worlds_ground_in_any_zone`).
//!
//! ## The sizes
//!
//! See `PlanetSize`. The smallest is a lap a player walks in an afternoon and
//! the largest is the Earth; each is a multiple of `LAP_UNIT`.
//!
//! **A small planet keeps its country the size of the Earth's** -- a tree is
//! still as tall as its kind and a river as wide as its order -- **and folds
//! its provinces down to fit**: a slow field whose lobes would be wider than
//! a sixth of the lap is read at a sixth of the lap instead (`MIN_CELLS`),
//! so a small planet has oceans and continents and mountain belts, smaller
//! than the Earth's, rather than being one province all the way round. The
//! latitude is the lap's own, so the walk from the equator to the ice is a
//! quarter of whatever the lap is.
//!
//! ## The climate
//!
//! Latitude first, as it always was (`WARMTH_BY_LATITUDE`,
//! `RAIN_BY_LATITUDE`): the equator wet, the dry belt at twenty to thirty
//! degrees, the westerlies wet, the poles dry and dead cold. On the Earth's
//! lap those bands are thousands of kilometres wide, so **what puts variety
//! within a day's walk is the ground**:
//!
//! * height, through the lapse rate the generator always had -- a range is
//!   colder than its foothills and white above the snow line;
//! * the sea against the middle of a continent (`WorldGen::inland`);
//! * and, new here, **the rain shadow** (`rain_shadow`): the prevailing wind
//!   of each latitude band (`prevailing_wind` -- trades, westerlies, polar
//!   easterlies) drops its rain on the windward side of a mountain belt, and
//!   the country behind the belt is dry for hundreds of kilometres.
//!
//! The great sand seas lie where the planet is driest: the dry belt, and the
//! shadow of a range. See `dunes`.
//!
//! **The polar cap** (`POLAR_CAP`) is an ice sheet over land and sea alike,
//! rising toward the pole, under air that is the coldest the climate scale
//! has. It is meant to kill an unprepared player, because it is the edge of
//! the world and an edge that does not is a wall with a picture on it.
//!
//! ## The globe
//!
//! The cylinder's lie stopped being told in country nobody lives in once
//! the ice and the tundra were drawn: poleward of 66 degrees was 26.7% of
//! the planet where the Earth has 8.6%. A planet of the `Globe` edition
//! (`docs/world/sphere_plan.md`, option (a)) keeps every line above -- up is
//! +y, a block is a block, grid north is north -- and closes **each chunk row
//! round its own parallel** (`bad_engine_core::wrap::Wrap::rings`), so the
//! seventieth parallel is a third of the equator's walk.
//!
//! * **x is longitude scaled by the parallel through the block's row**,
//!   measured from the landing meridian (`longitude_lap`, `parallel_of`):
//!   the ring closes the row, the parallel says how far round it a column
//!   is, and only the second is smooth from row to row. The projection is centred on the world's
//!   origin, so home is never sheared, and the lean of a far continent on
//!   the walked map is λ·sin φ, which on a Small planet shows a few
//!   kilometres out.
//! * **The slow fields are read on the sphere** (`Lap::far_on_ball`): three
//!   dimensional noise at the point of the unit ball under (λ, φ), scaled by
//!   the planet's radius, so a lobe of ocean is as round at sixty degrees as
//!   at the equator. Rescaled (`BALL_GAIN`) so that a field read there has
//!   the spread the plane's field had, which is what every threshold in
//!   this generator was tuned on; `the_sphere_read_slow_fields_keep_the_
//!   planes_distribution` holds that. The plates and the sea's gyres take
//!   their longitude from the same place (`longitude_lap`).
//! * **The local fields stay on the grid**: a hill, a tree, a cave and the
//!   coast's fine wander are read at the block as they always were, so the
//!   ground underfoot is the plane's ground and nothing a player stands on
//!   is distorted.
//!
//! * **The plates, the great rivers, the gyres and the cap are on the
//!   ball** (steps 2b and 2c of the plan), and **the seam** where a ring's
//!   local fields meet themselves runs from ice to ice under open sea
//!   (`worldgen::seam`, step 3). Every new world is a globe since step 6
//!   (`Edition::NEWEST`); `PRIMITIVE_EDITION=catchments`
//!   (`Edition::for_new_worlds`) still makes a cylinder.
//!
//! ## What the client draws
//!
//! The horizon falls away by the square of the distance
//! (`curvature_drop`), which on the Earth's lap is two centimetres at the
//! edge of sight and on the smallest a dozen blocks. The physics never sees
//! it; see the client's `engine::curvature`.

use noise::core::perlin::{perlin_2d, perlin_3d};
use noise::permutationtable::{NoiseHasher, PermutationTable};

use super::{Field, WorldGen};

// ---------------------------------------------------------------------
// The sizes
// ---------------------------------------------------------------------

/// How big the planet is, chosen when a world is made and never again.
///
/// **Written beside the scale** -- in `world.toml`, in the server's settings
/// and in the handshake -- for the scale's reason: a lap of another length
/// is another planet under the same edits. Read only by a world drawn at
/// `Scale::Planet`; any other scale ignores it.
///
/// **Four sizes, a factor of about eight apart**, from a lap walked in an
/// afternoon to the Earth's. Each was weighed by one question -- how long is
/// the walk round the equator -- because that is what a person deciding
/// between them can picture:
///
/// * `Small`, 65 536 blocks: about four hours on foot without a stop. A
///   planet a player can say they have been round, with every climate
///   band a few kilometres wide.
/// * `Medium`, 524 288: a day and a half of walking. A long expedition, and
///   bands tens of kilometres wide.
/// * `Large`, 4 194 304: eleven days. Continents a raft crosses in an
///   evening's sailing to the next coast.
/// * `Earth`, 40 075 264: a hundred and eight days. The Earth's own lap to
///   a quarter of a kilometre -- see `circumference` for why not to the
///   metre.
///
/// **The Earth is the default**, and that is not an endorsement of walking
/// for a hundred days: it is that every distance this generator was built
/// on -- a province of hundreds of kilometres, a climate band of thousands
/// -- is the Earth's, so the Earth-sized planet is the country the game was
/// tuned in with the plane closed into a lap. The smaller sizes fold the
/// latitude; that is their point, and it is a choice a player makes.
///
/// Serialised by name, as the scale is: a person reads `world.toml`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanetSize {
    Small,
    Medium,
    Large,
    #[default]
    Earth,
}

/// How fast a player walks, blocks a second, for the honest line under each
/// size on the new-world form. The client's `physics::DEFAULT_MOVE_SPEED`,
/// and a test there holds the two together: a form that promised four hours
/// to a player who walks at three blocks a second would be a form that lies.
pub const WALKING_SPEED: f64 = 4.3;

/// What every circumference is a multiple of, and every cell any site of
/// this generator is drawn in divides: the ocean island's sixteen
/// kilometres, the wide lake's two, the pond's hundred and twenty-eight and
/// every power of two under them.
///
/// **This is what lets a site cross the seam.** A lake whose cell is the
/// last one before the date line and a column one block past the date line
/// that asks for its neighbour's lake must find the same lake, and they do
/// only if the cells tile the lap exactly. The grids of the older generators
/// that are not powers of two -- the cave water's forty-eight, the ruins'
/// hundred and ninety-two, the finds' hundred and forty-four to two hundred
/// and twenty-four and the sea boulders' nine -- are read on a planet at the
/// power of two under them, with a share of their cells offered so the
/// count on the ground is the plane's (`PLANET_CAVE_WATER_CELL`,
/// `ruins::cell_of`, `features::FeatureKind::planet_cell`,
/// `WorldGen::sea_boulder_grid`).
///
/// Rejected: **a lap that every one of those grids divides.** The least such
/// number is sixteen thousand three hundred and eighty-four times three
/// hundred and fifteen, five million blocks, and the smallest planet would
/// be a hundred and fifty kilometres round where the owner asked for one a
/// player walks round in an afternoon.
pub(super) const LAP_UNIT: i32 = 16_384;

impl PlanetSize {
    /// Every size, smallest first, the order the form steps through.
    pub const ALL: &'static [PlanetSize] = &[PlanetSize::Small, PlanetSize::Medium, PlanetSize::Large, PlanetSize::Earth];

    /// What `world.toml` and `settings.toml` call it.
    pub fn name(self) -> &'static str {
        match self {
            PlanetSize::Small => "small",
            PlanetSize::Medium => "medium",
            PlanetSize::Large => "large",
            PlanetSize::Earth => "earth",
        }
    }

    /// The size a configuration file names, or `None`. Case-insensitive.
    pub fn parse(name: &str) -> Option<PlanetSize> {
        PlanetSize::ALL.iter().copied().find(|size| name.eq_ignore_ascii_case(size.name()))
    }

    /// The next size along, for a form that steps through them. Stops at
    /// either end rather than wrapping: the smallest planet one press after
    /// the Earth would be a slip of the thumb that costs a world.
    pub fn step(self, delta: i32) -> PlanetSize {
        let at = PlanetSize::ALL.iter().position(|size| *size == self).unwrap_or(0) as i32;
        PlanetSize::ALL[(at + delta).clamp(0, PlanetSize::ALL.len() as i32 - 1) as usize]
    }

    /// The length of the equator, in blocks.
    ///
    /// **The Earth is 40 075 264, not 40 075 017**: the nearest multiple of
    /// `LAP_UNIT`, two hundred and forty-seven metres longer than the real
    /// one -- six parts in a million, and the price of every site on the
    /// planet tiling its lap.
    pub fn circumference(self) -> i32 {
        match self {
            PlanetSize::Small => 4 * LAP_UNIT,
            PlanetSize::Medium => 32 * LAP_UNIT,
            PlanetSize::Large => 256 * LAP_UNIT,
            PlanetSize::Earth => 2_446 * LAP_UNIT,
        }
    }

    /// The planet's radius in blocks, for the curve of the horizon.
    pub fn radius(self) -> f64 {
        f64::from(self.circumference()) / std::f64::consts::TAU
    }

    /// How many hours a player walking without a stop takes to go round the
    /// equator. See `WALKING_SPEED`.
    pub fn hours_round_on_foot(self) -> f64 {
        f64::from(self.circumference()) / WALKING_SPEED / 3_600.0
    }

    /// Which size, as a small number: the tile caches' key (`WorldKey`).
    pub(super) fn index(self) -> u8 {
        PlanetSize::ALL.iter().position(|size| *size == self).unwrap_or(0) as u8
    }
}

const _: () = {
    // Every circumference a whole number of chunks, of every cell size the
    // generator lays sites in, and of the slow lattice's tiles. See
    // `LAP_UNIT`.
    assert!(LAP_UNIT % super::scale::ISLAND_CELL == 0);
    assert!(LAP_UNIT % super::scale::WIDE_LAKE_CELL == 0);
    assert!(LAP_UNIT % super::scale::EARTH_POND_CELL == 0);
    assert!(LAP_UNIT % super::scale::SLOW_TILE_SIDE == 0);
    assert!(LAP_UNIT % (crate::types::CHUNK_SIZE_X as i32) == 0);
    assert!(LAP_UNIT % PLANET_CAVE_WATER_CELL == 0);
    assert!(LAP_UNIT % PLANET_RUIN_CELL == 0);
    assert!(LAP_UNIT % PLANET_SEA_BOULDER_GRID == 0);
};

/// The cave water's cell on a planet: thirty-two where the plane's is
/// forty-eight, with four cells in nine offering a seed, so a planet's caves
/// flood as often as the plane's (`cave_water::find_cave_pool`).
///
/// **Smaller and thinned, never bigger.** A cell is at most one site, so the
/// power of two over the plane's cell -- sixty-four -- is a planet with half
/// the sites, and nothing a cell can do buys them back; the power of two
/// under it with a share of its cells offered is exactly the plane's count.
/// The same argument sets the ruins' cell and the finds'.
pub(super) const PLANET_CAVE_WATER_CELL: i32 = 32;
/// The ruins' cell on a planet: a hundred and twenty-eight where the plane's
/// is a hundred and ninety-two, four cells in nine offered
/// (`ruins::cell_offered`).
pub(super) const PLANET_RUIN_CELL: i32 = 128;
/// The sea boulders' grid on a planet: eight where the plane's is nine. A
/// boulder is one in four cells either way, so a planet's sea floor has a
/// quarter more of them, which nobody counting stones under the sea would
/// see.
pub(super) const PLANET_SEA_BOULDER_GRID: i32 = 8;

// ---------------------------------------------------------------------
// The lap
// ---------------------------------------------------------------------

/// The fewest lattice cells any field may have round a lap.
///
/// **A slow field on a small planet is read at a sixth of the lap or
/// finer.** The basin's lobes are fifteen hundred kilometres across; on a
/// lap of sixty-five, read at its own frequency, it would be one number all
/// the way round -- a planet that is all ocean or all continent, and
/// wherever the seed put it. With six cells a lap a small planet has two or
/// three oceans and as many continents, and the mountain belts and the
/// rainfall provinces fold down with them.
///
/// It applies to both axes, so a folded field's lobes stay round instead of
/// being stretched into bands from pole to pole. On the Earth's lap it
/// touches nothing: six cells a lap is a lobe of three thousand kilometres,
/// and the slowest field the generator has is half that.
const MIN_CELLS: f64 = 6.0;

/// What one octave of the slow fields read on the ball (`Lap::far_on_ball`)
/// is multiplied by, so that its spread is the plane's: the plane's standard
/// deviation over the ball's, measured over a million samples of each
/// (`the_balls_gain_is_the_ratio_of_the_two_spreads`).
pub(super) const BALL_GAIN: f64 = 1.361;

/// The planet's lap, and the arithmetic that closes a field round it.
///
/// `Copy` and a few bytes, so a `WorldGen` carries it by value and every
/// accessor reads it without a borrow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Lap {
    size: PlanetSize,
    circumference: i32,
}

/// A permutation table whose first lattice coordinate closes after `cells`.
///
/// The point is handed in already taken round the lap, so the first
/// coordinate of a corner is `0 ..= cells`, and the corner one past the last
/// cell is the first: a compare, not a division, for each of the four (or
/// eight) corners a sample reads.
struct Lapped<'a> {
    table: &'a PermutationTable,
    cells: isize,
}

impl NoiseHasher for Lapped<'_> {
    fn hash(&self, to_hash: &[isize]) -> usize {
        let mut corner = [0isize; 3];
        let n = to_hash.len().min(3);
        corner[..n].copy_from_slice(&to_hash[..n]);
        if corner[0] >= self.cells {
            corner[0] -= self.cells;
        }
        self.table.hash(&corner[..n])
    }
}

impl Lap {
    pub(super) fn new(size: PlanetSize) -> Self {
        Self { size, circumference: size.circumference() }
    }

    pub(super) fn size(self) -> PlanetSize {
        self.size
    }

    pub(super) fn circumference(self) -> i32 {
        self.circumference
    }

    /// A planet column taken round the lap: `0 .. circumference`.
    pub(super) fn wrap(self, x: i32) -> i32 {
        x.rem_euclid(self.circumference)
    }

    /// A cell index taken round the lap, for a grid of cells `size` blocks
    /// wide. See `LAP_UNIT` for why `size` always divides the lap.
    pub(super) fn wrap_cell(self, cell: i32, size: i32) -> i32 {
        cell.rem_euclid(self.circumference / size)
    }

    /// How many blocks make a degree of latitude: a meridian is half the
    /// lap, from pole to pole.
    pub(super) fn blocks_per_degree(self) -> f64 {
        f64::from(self.circumference) / 360.0
    }

    /// A field's frequency on this lap: its own, or `MIN_CELLS` a lap if
    /// that is faster.
    fn frequency(self, frequency: f64) -> f64 {
        frequency.max(MIN_CELLS / f64::from(self.circumference))
    }

    /// The frequency a field is read at on this lap (`frequency`), for a
    /// field that has to agree with another the lap folded
    /// (`landforms::drained_field_on_a_lap`).
    pub(super) fn folded(self, frequency: f64) -> f64 {
        self.frequency(frequency)
    }

    /// How much of a field's own pace survives on this lap: its frequency
    /// over the one it is read at, 1 where nothing was folded and under it
    /// where `MIN_CELLS` sped the field up. A field whose *slope* matters,
    /// and not only where its lobes lie, scales its amplitude by this to keep
    /// the slope it was drawn with (`landforms::drained_field_on_a_lap`).
    pub(super) fn pace(self, frequency: f64) -> f64 {
        frequency / self.frequency(frequency)
    }

    /// The fastest a field read at `frequency` can turn over on this lap,
    /// for a cull that bounds a field's slope by its frequency
    /// (`scale::RIVER_SLOPE_BOUND`): the folded frequency, a cell's worth of
    /// rounding on top, and a tenth to spare.
    pub(super) fn steepest_frequency(self, frequency: f64) -> f64 {
        let lap = f64::from(self.circumference);
        self.frequency(frequency).max((MIN_CELLS + 1.0) / lap) * 1.1 + 1.0 / lap
    }

    /// The lattice along x for a frequency: how many whole cells a lap, and
    /// the frequency that makes exactly that many.
    fn cells(self, frequency: f64) -> (f64, f64) {
        let lap = f64::from(self.circumference);
        let cells = (lap * frequency).round().max(1.0);
        (cells, cells / lap)
    }

    /// One sample of a field at a planet point, closed round the lap:
    /// what `field.get([x * frequency + shift.0, z * frequency + shift.1])`
    /// is on the plane.
    ///
    /// `x` may be any number -- a column a lap or two away, a warped point,
    /// a negative one west of the date line: it is taken round the lap
    /// before anything else, so the answer is the same for every copy of a
    /// point.
    pub(super) fn noise2(self, field: &Field, x: f64, z: f64, frequency: f64, shift: (f64, f64)) -> f64 {
        let frequency = self.frequency(frequency);
        let (cells, across) = self.cells(frequency);
        let lap = f64::from(self.circumference);
        let u = (x.rem_euclid(lap) * across + shift.0).rem_euclid(cells);
        let v = z * frequency + shift.1;
        perlin_2d([u, v], &Lapped { table: &field.table, cells: cells as isize })
    }

    /// `noise2` in three dimensions, y unclosed: the caves, the veins, the
    /// dykes. `frequency` is across the ground and `vertical` up it.
    pub(super) fn noise3(self, field: &Field, (x, y, z): (f64, f64, f64), frequency: f64, vertical: f64) -> f64 {
        let frequency = self.frequency(frequency);
        let (cells, across) = self.cells(frequency);
        let lap = f64::from(self.circumference);
        let u = (x.rem_euclid(lap) * across).rem_euclid(cells);
        perlin_3d([u, y * vertical, z * frequency], &Lapped { table: &field.table, cells: cells as isize })
    }

    /// Fractal noise closed round the lap: the plane's `fbm`, octave for
    /// octave, each octave its own whole number of cells.
    pub(super) fn fbm(self, field: &Field, x: f64, z: f64, base_frequency: f64, octaves: u32) -> f64 {
        let (mut sum, mut amplitude, mut frequency, mut total) = (0.0, 1.0, base_frequency, 0.0);
        for _ in 0..octaves {
            sum += self.noise2(field, x, z, frequency, (0.0, 0.0)) * amplitude;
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

    /// The slow fields' fractal noise (`scale::far`) closed round the lap.
    ///
    /// **Not turned.** The plane's `far` turns each octave by its own angle so
    /// that no octave's lattice lines run along the world's axes through the
    /// origin, where every octave was shifted by whole cells and a great
    /// river ran dead straight along z = 0. A turn mixes x into z, and a
    /// field read along a turned axis is not periodic in x at all. Here the
    /// octaves are shifted by **fractional** cells instead, each by its own
    /// fraction, so no two octaves share a lattice line anywhere -- which was
    /// the whole of what the turn was for. The origin is not where every
    /// field is zero on a planet; nothing needs it to be, because a planet's
    /// origin is searched for (`meridian_with_land`).
    // `far`'s own seven arguments and the receiver: the same call, so that
    // the plane's and the lap's slow fields read side by side line for line.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn far(self, field: &Field, gx: i32, gz: i32, spacing: f64, octaves: u32, persistence: f64, lattice: f64) -> f64 {
        const FRACTIONS: [f64; 6] = [0.37, 0.71, 0.13, 0.53, 0.89, 0.29];
        let (x, z) = (f64::from(gx), f64::from(gz));
        let (mut sum, mut amplitude, mut total, mut stretch) = (0.0, 1.0, 0.0, 1.0);
        for octave in 0..octaves {
            let shift = lattice + f64::from(octave) * 31.0 + FRACTIONS[octave as usize % FRACTIONS.len()];
            sum += self.noise2(field, x, z, stretch / spacing, (shift, -shift)) * amplitude;
            total += amplitude;
            amplitude *= persistence;
            stretch *= 2.0;
        }
        (sum / total).clamp(-1.0, 1.0)
    }

    /// **A slow field read on the ball** (`WorldGen::far_field` on a globe):
    /// `far`, octave for octave, but each octave three-dimensional noise at
    /// the point of a sphere the planet's radius round, under `(longitude,
    /// latitude)` in radians.
    ///
    /// **The sphere closes itself**, so nothing here is lapped: the lattice
    /// is the plain one, and the date line is not a line of this field. The
    /// fold to `MIN_CELLS` a lap is kept, for its reason -- a small planet
    /// with two oceans rather than one.
    ///
    /// **Each octave rescaled by `BALL_GAIN`.** A two-dimensional slice
    /// through three-dimensional Perlin noise is not the two-dimensional
    /// field: it is narrower (measured: a standard deviation 0.73 of
    /// the plane's), so a threshold tuned on the plane -- the basin's zero,
    /// a sand sea at -0.34 -- would fall at another share of the planet.
    /// The gain puts the spread back; the shape of the two is close enough
    /// that the shares at every threshold that matters land within a
    /// percent or two (`the_sphere_read_slow_fields_keep_the_planes_
    /// distribution`). Rejected: **a quantile table** mapping one
    /// distribution onto the other exactly. It is more numbers to keep, and
    /// the fbm's sum of octaves is near enough to normal either way that the
    /// tails the gain leaves were inside the seeds' own scatter.
    ///
    /// The sine and the cosine are the platform's, as the plates' turns
    /// are: the server draws every chunk a client stands in, and a field
    /// that moves in its last bit moves a threshold's crossing by a
    /// millionth of a block.
    // `far`'s own arguments, and the point in place of the column.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn far_on_ball(
        self,
        field: &Field,
        (longitude, latitude): (f64, f64),
        spacing: f64,
        octaves: u32,
        persistence: f64,
        lattice: f64,
    ) -> f64 {
        const FRACTIONS: [f64; 6] = [0.37, 0.71, 0.13, 0.53, 0.89, 0.29];
        let radius = f64::from(self.circumference) / std::f64::consts::TAU;
        let (sin_lat, cos_lat) = latitude.sin_cos();
        let (sin_lon, cos_lon) = longitude.sin_cos();
        let point = (radius * cos_lat * cos_lon, radius * cos_lat * sin_lon, radius * sin_lat);
        let (mut sum, mut amplitude, mut total, mut stretch) = (0.0, 1.0, 0.0, 1.0);
        for octave in 0..octaves {
            let shift = lattice + f64::from(octave) * 31.0 + FRACTIONS[octave as usize % FRACTIONS.len()];
            let frequency = self.frequency(stretch / spacing);
            let at = [point.0 * frequency + shift, point.1 * frequency - shift, point.2 * frequency + 0.5 * shift];
            sum += perlin_3d(at, &field.table) * BALL_GAIN * amplitude;
            total += amplitude;
            amplitude *= persistence;
            stretch *= 2.0;
        }
        (sum / total).clamp(-1.0, 1.0)
    }

    /// One sample of a field at a point of the unit ball, as `noise2` is one
    /// on the lap: three-dimensional noise at the point scaled to the
    /// planet's radius in blocks, at `frequency` (folded as `noise2` folds
    /// it), times `BALL_GAIN` so it spreads as the plane's field did.
    pub(super) fn noise_on_ball(self, field: &Field, point: [f64; 3], frequency: f64, shift: (f64, f64)) -> f64 {
        let scale = f64::from(self.circumference) / std::f64::consts::TAU * self.frequency(frequency);
        let at = [point[0] * scale + shift.0, point[1] * scale + shift.1, point[2] * scale + 0.5 * (shift.0 - shift.1)];
        perlin_3d(at, &field.table) * BALL_GAIN
    }

    /// The x part of a wave's direction closed round the lap: the nearest
    /// direction whose crests meet themselves after one lap.
    ///
    /// A straight wave `sin(2π f (x sin a + z cos a))` comes back to itself
    /// after a lap only if `f sin a` is a whole number of waves a lap. The
    /// landforms' river courses and the dunes are waves of this kind, and
    /// this is what turns them by the least that closes them: on the Earth's
    /// lap a great river's course moves by a few thousandths of a degree,
    /// and on the smallest by a few degrees.
    pub(super) fn closed_wavenumber(self, waves_per_block: f64) -> f64 {
        let lap = f64::from(self.circumference);
        (waves_per_block * lap).round() / lap
    }
}

impl WorldGen {
    /// The lap this world closes round, or `None` for a plane: every scale
    /// but `Scale::Planet`.
    pub(super) fn lap(&self) -> Option<Lap> {
        self.lap
    }

    /// How big this world's planet is, or `None` for a world that is not one.
    pub fn planet_size(&self) -> Option<PlanetSize> {
        self.lap.map(Lap::size)
    }

    /// The length of this world's equator in blocks, or `None` for a plane.
    ///
    /// **The one number the server and the client need to close the world**:
    /// a block x and the same x plus this are the same block, and the
    /// server takes every position round it (`wrap_world_x`).
    pub fn circumference(&self) -> Option<i32> {
        self.lap.map(Lap::circumference)
    }

    /// A planet column taken round the lap before it is hashed; the column
    /// itself on a plane. See the module note: **every hash of an x goes
    /// through this or `wrap_cell`**, or whatever it rolls is one thing west
    /// of the date line and another east of it.
    #[inline]
    pub(super) fn wrap_x(&self, x: i32) -> i32 {
        match self.lap {
            Some(lap) => lap.wrap(x),
            None => x,
        }
    }

    /// A cell index taken round the lap before it is hashed, for cells
    /// `size` blocks wide; the index itself on a plane.
    #[inline]
    pub(super) fn wrap_cell(&self, cell: i32, size: i32) -> i32 {
        match self.lap {
            Some(lap) => lap.wrap_cell(cell, size),
            None => cell,
        }
    }

    /// The world's fractal noise: the plane's `fbm`, or the lap's on a
    /// planet. Every `fbm` this generator reads goes through here, so an
    /// older world reads exactly the arithmetic it always did.
    #[inline]
    pub(super) fn fbm(&self, field: &Field, x: f64, z: f64, base_frequency: f64, octaves: u32) -> f64 {
        match self.lap {
            Some(lap) => lap.fbm(field, x, z, base_frequency, octaves),
            None => super::fbm(field, x, z, base_frequency, octaves),
        }
    }

    /// A world x taken round the lap into the one range the server keeps
    /// every position in: the planet's own x from nought to the
    /// circumference, counted from this world's origin. The x itself in a
    /// world that is not a planet.
    ///
    /// **The range ends at the date line**, which is where the generator's
    /// lap closes (`planet_origin`) moved to the chunk edge west of it
    /// (`Wrap::round` says why), so the place where the numbers jump is
    /// the one meridian a new player starts furthest from -- and the same
    /// meridian a test, a scenario or a player who reads the coordinates can
    /// find.
    pub fn wrap_world_x(&self, x: f64, z: f64) -> f64 {
        self.wrap().wrap(x, crate::wrap::Row::of(z))
    }

    /// The closure of this world for the server and the client: the lap and
    /// the range they keep positions in, or `Wrap::PLANE` for a world that is
    /// not a planet. See `crate::wrap`.
    ///
    /// **A globe's rows are rings** (`Wrap::rings`): the equator is at the
    /// planet's own latitude zero, in this world's z.
    pub fn wrap(&self) -> crate::wrap::Wrap {
        match self.lap {
            // **Every row kept from its own cut** (`Wrap::rings_from_cuts`):
            // the column the server names is the column the generator draws.
            // It was centred on home (`rings_about_home`), "bookkeeping, not
            // the cut" -- until longitude was read over the smooth parallel
            // (step 5b), and every column between the cut and the end of the
            // centred range was drawn from a copy a ring away, a different
            // number in every chunk row: a coast there stepped 77 blocks at
            // each.
            Some(lap) if self.globe() => {
                let rings = self.rings();
                crate::wrap::Wrap::rings_from_cuts(lap.circumference(), 0, equator_row(lap) - self.planet_origin.1, self.cuts(lap, rings))
            }
            Some(lap) => crate::wrap::Wrap::round(lap.circumference(), -self.planet_origin.0),
            None => crate::wrap::Wrap::PLANE,
        }
    }

    /// `wrap` without the cuts: each globe row's ring, its range centred on
    /// home. For `ring_of`, which the cuts are made from, and which does not
    /// depend on where a range begins.
    pub(super) fn rings(&self) -> crate::wrap::Wrap {
        match self.lap {
            Some(lap) if self.globe() => {
                crate::wrap::Wrap::rings_about_home(lap.circumference(), 0, equator_row(lap) - self.planet_origin.1)
            }
            _ => self.wrap(),
        }
    }

    /// How many blocks round the ring of a planet row is: the lap on a
    /// cylinder, the row's parallel on a globe (`Wrap::ring`).
    pub(super) fn ring_of(&self, pz: i32) -> f64 {
        let row = crate::wrap::Row::of_block(pz.wrapping_sub(self.planet_origin.1));
        f64::from(self.rings().ring(row).unwrap_or(1))
    }

    /// **How many blocks round a planet row of blocks the ground is**, for
    /// reading longitude: on a globe the parallel through the block's
    /// middle, smooth from one row of blocks to the next and not rounded to
    /// a chunk (`wrap::parallel_blocks`); the ring on a cylinder, which is
    /// the lap.
    ///
    /// **The ring is where a row closes; this is how far round it a column
    /// is.** Longitude used to be read over the ring (`ring_of`), which is
    /// one number for a chunk row and jumps by a chunk or more at the next:
    /// at `x` from home every chunk row read its slow fields `x · Δring /
    /// ring` further round than the row beside it, and a coast 16.7 km east
    /// of home at fifty degrees north stood as a staircase of 32-block
    /// steps, one a chunk row (`a_coast_half_a_ring_from_home_runs_without_a_step_at_a_chunk_row`).
    /// Over the parallel the rows lean into one another a few blocks at a
    /// time. Where the ring and the parallel disagree -- up to half a chunk
    /// and half a chunk row's change of the parallel -- is met once round
    /// the row, at the cut (`seam`), under open sea.
    ///
    /// Rejected: **blending the slow lattice across each chunk row's edge.**
    /// It would smooth the slow fields and leave every other reader of
    /// longitude -- the plates, the gyres, the cap, the great rivers' frame --
    /// stepping at the same edges.
    pub(super) fn parallel_of(&self, pz: i32) -> f64 {
        match self.lap {
            Some(lap) if self.globe() => {
                crate::wrap::parallel_blocks(lap.circumference(), f64::from(pz) + 0.5 - f64::from(equator_row(lap)))
            }
            _ => self.ring_of(pz),
        }
    }

    /// The landing meridian's own longitude on a globe, in laps east of the
    /// date line: the origin's column over the origin row's parallel. See
    /// `longitude_lap`.
    pub(super) fn home_longitude(&self) -> f64 {
        f64::from(self.planet_origin.0) / self.parallel_of(self.planet_origin.1)
    }

    /// **Where round its parallel a planet column is**, in laps east of the
    /// date line, 0 .. 1: the column over the lap on a cylinder.
    ///
    /// On a globe, the column's offset from the landing meridian over its
    /// own row's parallel (`parallel_of`), added to the landing meridian's
    /// own longitude -- the origin's column over the origin row's
    /// parallel. **That last is what keeps a landing where the search
    /// found it**: the search (`landed_near`) reads the planet with the
    /// origin at column nought, where a column `px` of row `pz` lies
    /// `px / parallel(pz)` laps round; the
    /// world it lands is laid with its origin at that `px`, and this puts
    /// the origin back at the same longitude, so the slow fields under the
    /// first footstep are the ones the search judged. Rejected: the
    /// origin's column over the *equator's* lap, which is the cylinder's
    /// longitude of it -- a landing at sixty degrees then woke the player
    /// half as far round the planet again as the country the search chose.
    pub(super) fn longitude_lap(&self, px: f64, pz: i32) -> f64 {
        let lap = f64::from(self.circumference().unwrap_or(1));
        if !self.globe() {
            return px.rem_euclid(lap) / lap;
        }
        let origin = f64::from(self.planet_origin.0);
        let east = ((px - origin) / self.parallel_of(pz) + 0.5).rem_euclid(1.0) - 0.5;
        (self.home_longitude() + east).rem_euclid(1.0)
    }

    /// The point of the ball under a planet column: longitude and latitude in
    /// radians. For the slow fields of a globe (`Lap::far_on_ball`).
    pub(super) fn on_the_ball(&self, gx: i32, gz: i32) -> (f64, f64) {
        let longitude = self.longitude_lap(f64::from(gx), gz) * std::f64::consts::TAU;
        (longitude, self.degrees_north(gz).to_radians())
    }

    /// The x a landing search's column is laid at: taken round the lap on a
    /// cylinder, as it always was, and **left as found on a globe**. There
    /// the origin's own longitude is its column over its row's parallel
    /// (`longitude_lap`), and a lap of the equator is not a whole number of
    /// that parallel: the column taken round it would be another longitude, and
    /// the world would wake its player in country the search never read.
    pub(super) fn landed_x(&self, lap: Lap, x: i32) -> i32 {
        if self.globe() {
            x
        } else {
            lap.wrap(x)
        }
    }

    /// `wrap_world_x` for a block column.
    pub fn wrap_world_block_x(&self, x: i32, z: i32) -> i32 {
        self.wrap().wrap_block(x, crate::wrap::Row::of_block(z))
    }
}

impl WorldGen {
    /// Where a planet's world is laid: its origin's meridian and row.
    ///
    /// **Half a lap from the date line, at the zone's latitude, on a low
    /// coast** -- `meridian_with_land`'s search, from the meridian furthest
    /// from the seam and never more than a quarter of a lap from it, so the
    /// one meridian where the numbers jump is always on the far side of the
    /// globe from a new player.
    ///
    /// **And then the parallels beside it**, a degree at a time to eight
    /// either way, which a plane never needed: there the zone's row was
    /// searched for four thousand kilometres, and a planet's whole quarter
    /// lap can be one ocean -- measured, a medium planet of seed 1 had not
    /// one dry sample along its temperate parallel for sixty-five kilometres
    /// either side, and woke its player in the sea. Eight degrees keeps the
    /// zone's promise (`spawn_quality` asks for its band besides), and only
    /// past all of them is the whole lap searched, date line or not.
    pub(super) fn landing(&self) -> (i32, i32) {
        let Some(lap) = self.lap() else {
            return self.planet_origin;
        };
        let home = lap.circumference() / 2;
        let row = self.planet_origin.1;
        if self.preset == super::Preset::Test {
            return (home, row);
        }
        let reach = (lap.circumference() / 4).min(Self::MERIDIAN_REACH);
        let step = |degrees: i32| row_of(lap, self.origin_degrees + degrees);
        for off in 0..=8 {
            for degrees in if off == 0 { vec![0] } else { vec![off, -off] } {
                let row = step(degrees);
                if let Some(x) = self.meridian_on_row(row, home, reach) {
                    return (x, row);
                }
            }
        }
        match self.meridian_on_row(row, home, lap.circumference() / 2) {
            Some(x) => (x, row),
            None => (home, row),
        }
    }
}

impl WorldGen {
    /// **This planet's world laid where the player chose from orbit**: its
    /// origin moved to the chunk under a latitude and longitude, or to the
    /// nearest dry ground round it. A world that is not a planet is handed
    /// back as it was.
    ///
    /// The origin moves rather than the spawn, for the reason the world is
    /// cut from the planet at all (`spawn_column`'s note): a player put down
    /// four thousand kilometres from the origin stands where an `f32` step is
    /// bigger than a walking one. So a landing is a new cut of the same
    /// planet, and the spawn search then runs round it exactly as it runs
    /// round any other world's origin -- the same flatness, the same refusal
    /// of a marsh, a beach or a cave roof.
    ///
    /// The overview the place was chosen on is a cell a degree and more
    /// across, and the coast it drew is that coarse: a tap on a cell that
    /// was land can be sea at the column under it. The search for dry ground
    /// walks out in rings of `STEP` to `REACH`, which is a few overview cells
    /// on any planet; past it the chosen column is kept and the spawn search
    /// does what it does with a world laid at sea.
    ///
    /// Only ever asked of a new world: the cut is where every chunk of the
    /// world comes from, so the landing is written into `world.toml` before
    /// the world is first played and never changes after.
    pub fn landed_at(mut self, latitude: f64, longitude: f64) -> Self {
        /// Between samples of the search for dry ground, in blocks.
        const STEP: i32 = 256;
        /// How many steps out it looks.
        const REACH: i32 = 48;
        let Some(lap) = self.lap() else {
            return self;
        };
        // Short of the ice sheet's edge (`POLAR_CAP`), which is a place to
        // walk to, not to wake up on.
        let latitude = latitude.clamp(-72.0, 72.0);
        let (px, pz) = planet_column(lap, latitude, longitude);
        let dry = |x: i32, z: i32| self.height_on_planet(lap.wrap(x), z) > super::SEA_LEVEL + 1;
        let mut found = (px, pz);
        'rings: for ring in 0..=REACH {
            let r = ring * STEP;
            for i in -ring..=ring {
                for (dx, dz) in [(i * STEP, -r), (i * STEP, r), (-r, i * STEP), (r, i * STEP)] {
                    if dry(px + dx, pz + dz) {
                        found = (px + dx, pz + dz);
                        break 'rings;
                    }
                }
            }
        }
        let chunk_x = crate::types::CHUNK_SIZE_X as i32;
        let chunk_z = crate::types::CHUNK_SIZE_Z as i32;
        // Whole chunks, for `planet_origin_z`'s reason.
        self.planet_origin = (self.landed_x(lap, found.0).div_euclid(chunk_x) * chunk_x, found.1.div_euclid(chunk_z) * chunk_z);
        self.origin_degrees = latitude.round() as i32;
        self.landed = Some((latitude, longitude));
        self
    }

    /// Where the player chose to land this world from orbit, as it was asked
    /// of `landed_at` -- the server sends it to every client, which lands its
    /// own generator at the same place and so cuts the same world.
    pub fn landed_place(&self) -> Option<(f64, f64)> {
        self.landed
    }

    /// `landed_at`, for an answer that may be none.
    pub fn landed_at_if(self, landing: Option<(f64, f64)>) -> Self {
        match landing {
            Some((latitude, longitude)) => self.landed_at(latitude, longitude),
            None => self,
        }
    }

    /// **`landed_at`, bounded**: the same cut of the planet under a mark, the
    /// dry ground round it found in a few hundred columns rather than in up to
    /// nine thousand -- for a world being made now, which has no ground of its
    /// own yet for a different answer to move.
    ///
    /// `landed_at` walks squares out from the mark a column every 256 blocks,
    /// 48 of them, and every column it reads is a full read of the plates, the
    /// ranges and the climate. Where there is dry ground within a block or two
    /// it stops at once; where there is none -- the sea off a coast, the pack
    /// ice of the far north, which is where the owner's own world was landed --
    /// it reads all nine thousand and keeps the mark anyway. Measured on the
    /// Earth-sized planet at 70.4° north, on one of the owner's seeds: 108 s
    /// on a busy machine, at every start of the server and once more on the
    /// client's main thread.
    ///
    /// This reads the nearest squares the same way, then circles that double
    /// in radius out to a quarter of the planet's way round, 32 columns each
    /// (`NEAR_BUDGET` in all): a coast a thousand kilometres off is found,
    /// which `landed_at` never did, in the time it used to spend on the first
    /// few kilometres of sea. Each column is read the way the overview reads
    /// one (`coarse_ground`), which is most of the saving. Rejected: the
    /// overview's own cells, read for land first. A cell is 1.4° of the
    /// planet -- a hundred and fifty kilometres of the Earth -- and says
    /// "land" for a cell whose column under the mark is sea, so the local
    /// search would still be needed and the cells would only have added a
    /// second picture to disagree with.
    ///
    /// **Not `landed_at`'s answer**, and that is why a world keeps whichever
    /// answer it was first cut with: the server stores the origin beside the
    /// save (`WorldOrigin`), and a save made before that is cut with
    /// `landed_at`, once, and stored -- see `primitive_server::logic::world`.
    pub fn landed_near(mut self, latitude: f64, longitude: f64) -> Self {
        let Some(lap) = self.lap() else {
            return self;
        };
        // Short of the ice sheet's edge, as `landed_at` is.
        let latitude = latitude.clamp(-72.0, 72.0);
        // **On a globe the mark is read on the ball** (`column_at`): the
        // column of the mark's own row's ring at its longitude, and every
        // column the search reads after it kept as found (`landed_x`) --
        // `longitude_lap` closes a globe's row round its ring by itself.
        // Taken round the equator's lap, as a cylinder's are, a mark at sixty
        // degrees was read at twice its longitude from the search's
        // meridian, and the world woke its player in country nobody chose.
        let (px, pz) = self.column_at(lap, latitude, longitude);
        let dry = |x: i32, z: i32| self.coarse_ground(self.landed_x(lap, x), z) > super::SEA_LEVEL + 1;
        let band = (planet_column(lap, -72.0, 0.0).1, planet_column(lap, 72.0, 0.0).1);
        // **On a globe the search walks the ball, not the walked grid**
        // (`nearest_on_ball`). The grid's circles are circles only on home's
        // meridian: a column of another row is another longitude there by
        // the shear, λ·sin φ, and a mark half a lap from the unlaid world's
        // meridian -- the date line, where a landing at -179.95 is -- read
        // its "circle" of a few hundred kilometres as a smear across a
        // quarter of the ocean. With the grid's doubling radii on top, the
        // Earth's mark at thirty south woke its player at 12.6 south, 17
        // degrees off, past dry ground far nearer (step 4c's sweep).
        //
        // **And never on an ocean island**, which the spawn search will not
        // wake a player on (`spawn_quality`): it reads its three kilometres
        // round the origin for ground that is not an island, finds none,
        // and puts the player down at the origin anyway. Measured on seed
        // 4242: the Large planet's mark at thirty south, read finely enough,
        // came down on an island three hundred blocks across 33 km off, and
        // the spawn search spent 30 s of a debug build reading the sea round
        // it. Asked of the ball's rings only (a cylinder lands as it always
        // did), and only of dry ground, so a read of the sea costs what it
        // did.
        let ashore = |x: i32, z: i32| dry(x, z) && !self.with_exact_slow(x, z, || self.on_island(x, z));
        let on_ball = if self.globe() { self.nearest_on_ball(lap, (latitude, longitude), ashore) } else { None };
        let mut found = match on_ball {
            Some(at) => at,
            None => near_first(lap, (px, pz), band, |x, z| dry(x, z).then_some(())).map_or((px, pz), |(at, ())| at),
        };
        // **And then off the ice, toward the equator.** The clamp to
        // seventy-two above was the whole of keeping a landing off the cap
        // when the cap was a parallel at seventy-six; since the cap follows
        // the land (`CAP_EDGE`) a continent is a sheet down to the sixties,
        // and the sheet's flat top stands two over the sea -- "dry" to the
        // read above. A mark at the top of the globe on the Earth-sized
        // planet was moved eighteen degrees east onto the sheet's edge, where
        // the exact ground is the sea under pack ice; the spawn search then
        // read every column for three kilometres round (11.6 s of a debug
        // build, at every new world) for ground fit to wake on, found none,
        // and woke the player on a floe at the origin.
        //
        // Walked down the meridian rather than asked of the search above:
        // "dry and off the ice" as the search's own question was tried, and
        // its circles, a few hundred kilometres between samples that far
        // out, step over the strip of tundra in front of the sheet -- the
        // Earth-sized planet's landing at the pole came down at thirty-seven
        // degrees, in a birch wood. The ice's front is a line across every
        // meridian, so the meridian finds it, an eighth of a degree at a
        // time, and the ground in front of the ice is what a landing in the
        // far north is for. Nothing changes for a landing that was not on
        // the ice.
        //
        // **Where the sheet's front is the sea**, as an ice-capped island's
        // is, the meridian finds only water, and only then is the search's
        // own circles asked for dry ground off the ice -- far, perhaps, but
        // ground; a floe at the origin is no start at all.
        let on_ice = |x: i32, z: i32| self.polar_cap(self.landed_x(lap, x), z) > 0.0;
        if on_ice(found.0, found.1) {
            let equator = planet_column(lap, 0.0, 0.0).1;
            let toward = (equator - found.1).signum();
            // An eighth of a degree a step, and thirty-five degrees at the
            // most -- an ice continent ringed by a southern ocean has its
            // nearest ground off the ice that far up the meridian -- and no
            // further: on a small planet a step is a degree and more, and a
            // walk with no end crossed the equator.
            let step = (lap.blocks_per_degree() / 8.0).max(256.0);
            let steps = (35.0 * lap.blocks_per_degree() / step).ceil() as i32;
            let step = step as i32;
            let walked = (1..=steps)
                .map(|i| (found.0, found.1 + toward * step * i))
                .find(|&(x, z)| dry(x, z) && !on_ice(x, z))
                .or_else(|| near_first(lap, (px, pz), band, |x, z| (dry(x, z) && !on_ice(x, z)).then_some(())).map(|(at, ())| at));
            if let Some(off) = walked {
                found = off;
            }
        }
        let chunk_x = crate::types::CHUNK_SIZE_X as i32;
        let chunk_z = crate::types::CHUNK_SIZE_Z as i32;
        self.planet_origin = (self.landed_x(lap, found.0).div_euclid(chunk_x) * chunk_x, found.1.div_euclid(chunk_z) * chunk_z);
        self.origin_degrees = latitude.round() as i32;
        self.landed = Some((latitude, longitude));
        self
    }

    /// **The column nearest a mark on the ball that `accept` takes**, on a
    /// globe: rings round the mark at true distances and bearings, each a
    /// sixteenth of its radius (and never under 256 blocks) beyond the last
    /// and sampled as finely, out to a quarter of the lap, every point read
    /// at its own row's column (`column_at`) and kept off the ice's
    /// latitudes as `landed_near`'s mark is. The first answer is within a
    /// sixteenth again of the nearest ground the sampling can see, wherever
    /// the mark is -- which `near_first`'s doubling radii are not: there the
    /// first answer could be twice as far as the nearest.
    ///
    /// Rejected: `near_first` with finer radii. Its offsets are blocks of
    /// the walked grid, which away from home's meridian are not the ball's:
    /// see `landed_near`.
    ///
    /// Tried and taken back (step 6c): a second read of the middle of the
    /// disc at a fortieth of the answer's distance, which is how finely the
    /// globe sweep's own scan reads it (`woken_off_the_mark`). It found the
    /// island 33 km off the Large planet's mark at thirty south, and the
    /// island was the trouble rather than the cure (`landed_near`); with
    /// islands passed by, no landing of the sweep needed it, and it cost a
    /// third more columns.
    fn nearest_on_ball(&self, lap: Lap, mark: (f64, f64), accept: impl Fn(i32, i32) -> bool) -> Option<(i32, i32)> {
        use std::f64::consts::TAU;
        let radius = f64::from(lap.circumference()) / TAU;
        let reach = f64::from(lap.circumference()) / 4.0;
        let (lat0, lon0) = (mark.0.to_radians(), mark.1.to_radians());
        let mut distance = 0.0f64;
        while distance <= reach {
            let step = (distance / 16.0).max(256.0);
            let bearings = ((TAU * distance / step).ceil() as u32).max(1);
            let arc = distance / radius;
            for b in 0..bearings {
                let bearing = f64::from(b) * TAU / f64::from(bearings);
                let lat = (lat0.sin() * arc.cos() + lat0.cos() * arc.sin() * bearing.cos()).asin();
                let lon = lon0 + (bearing.sin() * arc.sin() * lat0.cos()).atan2(arc.cos() - lat0.sin() * lat.sin());
                let lon = (lon.to_degrees() + 540.0).rem_euclid(360.0) - 180.0;
                let (x, z) = self.column_at(lap, lat.to_degrees().clamp(-72.0, 72.0), lon);
                if accept(x, z) {
                    return Some((x, z));
                }
            }
            distance += step;
        }
        None
    }

    /// **`landing`, bounded**: where a planet's world is laid when nobody
    /// chose a place -- the ANYWHERE button, and every world before the view
    /// from orbit existed. `landing` walks the zone's parallel a column every
    /// two kilometres out to a quarter of the way round and, finding nothing,
    /// half of it: 230 s for the Earth-sized planet on the owner's seed. This
    /// looks for the same thing -- low dry ground by the sea that is not an
    /// ocean island -- in the pattern `landed_near` uses, kept within eight
    /// degrees of the zone's latitude as `landing` is, and settles for the
    /// first dry ground of the pattern when no coast answers.
    pub(super) fn settled_near_zone(mut self) -> Self {
        let Some(lap) = self.lap() else {
            return self;
        };
        if self.preset == super::Preset::Test {
            self.planet_origin = self.landing();
            return self;
        }
        // The meridian half a lap from the date line, as it always was --
        // on a globe the column of its own row's ring there (`column_at`),
        // and every column after it kept as found (`landed_x`; see
        // `landed_near`).
        let home = (self.column_at(lap, self.degrees_north(self.planet_origin.1), 0.0).0, self.planet_origin.1);
        let band = (row_of(lap, self.origin_degrees - 8), row_of(lap, self.origin_degrees + 8));
        const LOWLAND: std::ops::RangeInclusive<i32> = 3..=24;
        let mut first_dry: Option<(i32, i32)> = None;
        /// How far off the sea may be, as `sea_within` has it.
        const SHORE: f64 = 1_200.0;
        let sea_near = |x: i32, z: i32| {
            (0..8).any(|k| {
                let angle = f64::from(k) * std::f64::consts::TAU / 8.0;
                let (dx, dz) = ((SHORE * angle.cos()) as i32, (SHORE * angle.sin()) as i32);
                self.coarse_ground(self.landed_x(lap, x + dx), z + dz) <= super::SEA_LEVEL
            })
        };
        let coast = near_first(lap, home, band, |x, z| {
            let x = self.landed_x(lap, x);
            let rise = self.coarse_ground(x, z) - super::SEA_LEVEL;
            if rise > 1 && first_dry.is_none() {
                first_dry = Some((x, z));
            }
            (LOWLAND.contains(&rise) && sea_near(x, z) && !self.with_exact_slow(x, z, || self.on_island(x, z))).then_some(())
        })
        .map(|(at, ())| at);
        // **No ground at all in the zone's band is not a reason to land in
        // the sea.** Three seeds in ten of the Earth-sized planet read the
        // whole pattern round the parallel and found nothing dry, and the
        // world was laid at its centre regardless: an ocean forty-five
        // blocks deep, where the spawn search then read three kilometres of
        // water and woke the player swimming with no shore in sight. So the
        // same pattern is asked again across the latitudes people live in,
        // for the first dry ground, and the world's latitude is wherever
        // that is -- a colder or a hotter start than the zone promised, but
        // a start. Rejected: the unbounded `landing`, which is the 230 s
        // this function exists to avoid; and the same circles again over a
        // wider band, which were tried and still stepped over the land of a
        // seed whose northern half is all sea -- thirty-two columns on a
        // circle thousands of kilometres round is a sieve. A grid of every
        // second degree, read nearest first, is at most eleven thousand
        // columns of the overview and usually a handful.
        let wider = || {
            let circumference = f64::from(lap.circumference());
            let home_latitude = f64::from(super::PLANET_ORIGIN_DEGREES) + f64::from(home.1) / lap.blocks_per_degree();
            let home_longitude = if self.globe() {
                self.longitude_lap(f64::from(home.0), home.1) * 360.0 - 180.0
            } else {
                f64::from(home.0) / circumference * 360.0 - 180.0
            };
            let mut grid: Vec<(f64, f64, f64)> = (-LIVED_IN / 2..=LIVED_IN / 2)
                .flat_map(|lat| (-90..90).map(move |lon| (f64::from(lat * 2), f64::from(lon * 2))))
                .map(|(latitude, longitude)| {
                    let east = (longitude - home_longitude + 540.0).rem_euclid(360.0) - 180.0;
                    let far = (latitude - home_latitude).powi(2) + (east * latitude.to_radians().cos()).powi(2);
                    (far, latitude, longitude)
                })
                .collect();
            grid.sort_by(|a, b| a.0.total_cmp(&b.0));
            // Low ground in the zone's own latitudes first -- the climate
            // the player asked for, and ground the spawn search will take
            // (at fifty-six degrees on the first seed found, the search read
            // its three kilometres for fourteen seconds and settled on a
            // hilltop) -- and only then any dry ground at all.
            let zone = f64::from(self.origin_degrees);
            let low = grid
                .iter()
                .filter(|&&(_, latitude, _)| (latitude - zone).abs() <= 8.0)
                .map(|&(_, latitude, longitude)| self.column_at(lap, latitude, longitude))
                .find(|&(x, z)| LOWLAND.contains(&(self.coarse_ground(self.landed_x(lap, x), z) - super::SEA_LEVEL)));
            low.or_else(|| {
                grid.iter()
                    .map(|&(_, latitude, longitude)| self.column_at(lap, latitude, longitude))
                    .find(|&(x, z)| self.coarse_ground(self.landed_x(lap, x), z) > super::SEA_LEVEL + 1)
            })
        };
        let (found, moved) = match coast.or(first_dry) {
            Some(at) => (at, false),
            None => wider().map_or((home, false), |at| (at, true)),
        };
        let chunk_x = crate::types::CHUNK_SIZE_X as i32;
        let chunk_z = crate::types::CHUNK_SIZE_Z as i32;
        self.planet_origin = (self.landed_x(lap, found.0).div_euclid(chunk_x) * chunk_x, found.1.div_euclid(chunk_z) * chunk_z);
        if moved {
            let latitude = f64::from(super::PLANET_ORIGIN_DEGREES) + f64::from(self.planet_origin.1) / lap.blocks_per_degree();
            self.origin_degrees = latitude.round() as i32;
        }
        self
    }
}

impl WorldGen {
    /// **The ground at a column as the overview reads it**: before rivers
    /// and lakes cut it, with the slow fields read exactly at the column
    /// rather than interpolated from a tile of them.
    ///
    /// For the searches that read columns kilometres apart -- `landed_near`,
    /// `settled_near_zone` -- where each `height_on_planet` built a whole
    /// tile of every slow field for the one column it was asked (`scale::
    /// with_exact_slow` says why that is the expensive part), and a lake or
    /// a river is not a reason to land somewhere else. Measured in a test
    /// build: a polar landing of a few hundred columns took 3.3 s through
    /// `height_on_planet`.
    ///
    /// **The ground as it was laid, without the ice's work and the
    /// volcanoes'** (`laid_land`, not `land_before_rivers`): since the
    /// searches ask in the edition the world is drawn in, every column read
    /// also judged a cirque's site, a moraine's three samples of the ice and
    /// the cones round it -- and the Earth-sized planet's landing at 72°
    /// south went from inside its second to 1.1 s. None of them moves a
    /// coast, which is all a search asks: a moraine lies on land, a cirque
    /// is cut into a range forty blocks up, and a cone out of the sea is an
    /// island, which no search lands on. The same number in every older
    /// edition, where the two are one.
    pub(super) fn coarse_ground(&self, x: i32, z: i32) -> i32 {
        self.with_exact_slow(x, z, || self.laid_land(x, z).0.round() as i32)
    }
}

/// How many columns `near_first` reads at most: the 81 of the four nearest
/// squares and 32 on each of the circles. A test holds it.
pub const NEAR_BUDGET: usize = 81 + 32 * 12;

/// The first column round `centre` that `accept` answers, in the order
/// `landed_near` reads them: the centre, the four nearest squares a column
/// every 256 blocks (the order `landed_at` reads its first four), then
/// circles of 32 columns doubling in radius from two kilometres to a
/// quarter of the planet's way round. Rows are kept inside `band`.
pub(super) fn near_first<T>(
    lap: Lap,
    centre: (i32, i32),
    band: (i32, i32),
    mut accept: impl FnMut(i32, i32) -> Option<T>,
) -> Option<((i32, i32), T)> {
    const STEP: i32 = 256;
    let (low, high) = (band.0.min(band.1), band.0.max(band.1));
    let (px, pz) = centre;
    let mut ask = |x: i32, z: i32| -> Option<((i32, i32), T)> {
        let z = z.clamp(low, high);
        accept(x, z).map(|answer| ((x, z), answer))
    };
    for ring in 0..=4 {
        let r = ring * STEP;
        if ring == 0 {
            if let Some(found) = ask(px, pz) {
                return Some(found);
            }
            continue;
        }
        for i in -ring..ring {
            for (dx, dz) in [(i * STEP, -r), (-i * STEP, r), (-r, -i * STEP), (r, i * STEP)] {
                if let Some(found) = ask(px + dx, pz + dz) {
                    return Some(found);
                }
            }
        }
    }
    let reach = (lap.circumference() / 4).max(2 * STEP * 4);
    let mut radius = 2 * 1024;
    for _ in 0..12 {
        if radius > reach {
            break;
        }
        for k in 0..32 {
            let angle = f64::from(k) * std::f64::consts::TAU / 32.0;
            let dx = (f64::from(radius) * angle.cos()).round() as i32;
            let dz = (f64::from(radius) * angle.sin()).round() as i32;
            if let Some(found) = ask(px + dx, pz + dz) {
                return Some(found);
            }
        }
        radius *= 2;
    }
    None
}

/// The row a latitude is on a planet, in blocks north of the planet's own
/// row zero (`PLANET_ORIGIN_DEGREES`), rounded to a whole chunk for
/// `planet_origin_z`'s reason.
/// The latitudes ANYWHERE looks across, either side of the equator, when the
/// zone's own band has no ground: past them is ice and the tundra in front
/// of it, which is a landing nobody asked for by pressing ANYWHERE.
const LIVED_IN: i32 = 60;

pub(super) fn row_of(lap: Lap, degrees: i32) -> i32 {
    let chunk = f64::from(crate::types::CHUNK_SIZE_Z as i32);
    let blocks = f64::from(degrees - super::PLANET_ORIGIN_DEGREES) * lap.blocks_per_degree();
    (blocks / chunk).round() as i32 * crate::types::CHUNK_SIZE_Z as i32
}

// ---------------------------------------------------------------------
// The wind and the rain shadow
// ---------------------------------------------------------------------

/// Which way the prevailing wind of a latitude blows, as the east and north
/// parts of where it is going -- not normalised: its length falls toward
/// nought in the calm belts between two wind systems, the doldrums and the
/// horse latitudes.
///
/// **The Earth's three cells**, because they are what puts the deserts and
/// the forests where a player who knows the Earth expects them: the trade
/// winds from the north-east (south-east in the south) between the equator
/// and thirty degrees, the westerlies from the south-west (north-west)
/// between thirty and sixty, and the polar easterlies beyond. Each blows a
/// little toward the low that draws it -- the trades toward the equator, the
/// westerlies toward the pole -- which is the `TILT` of every dune ridge.
pub(super) fn prevailing_wind(degrees: f64) -> (f64, f64) {
    let a = degrees.abs();
    // +1 where the wind runs east, -1 where it runs west, through nought in
    // the calm belts at thirty and sixty.
    let east = -1.0 + 2.0 * smoothstep(26.0, 34.0, a) - 2.0 * smoothstep(56.0, 64.0, a);
    // Equatorward in the easterlies, poleward in the westerlies: the same
    // sign as `east` in the north, the opposite in the south.
    let poleward = east * TILT;
    (east, if degrees >= 0.0 { poleward } else { -poleward })
}

/// How far off due east or west the prevailing wind blows, as the tangent:
/// about twenty-four degrees, the trades' north-easterly and the westerlies'
/// south-westerly.
const TILT: f64 = 0.45;

/// How far upwind a range keeps the rain off the country behind it, in
/// blocks, on the Earth's lap. **Four hundred and fifty kilometres**: the
/// Earth's great shadow deserts -- the Atacama, Patagonia, the Gobi behind
/// the Himalaya -- lie within a few hundred kilometres of the range that
/// makes them. A smaller planet's reach is a twelfth of its lap at the most,
/// so a shadow does not reach round a small world into the range's own
/// windward side.
const SHADOW_REACH: f64 = 450_000.0;

/// How much drier a full shadow leaves the country behind a range, and how
/// much wetter a windward slope is, in units of the humidity.
///
/// **A shadow worth four tenths** turns a temperate forest province into a
/// steppe and a steppe into a desert -- one band, which is what a range does
/// to the country behind it on the Earth: the Great Basin is a desert behind
/// the forests of the Sierra, not a tundra. The windward share is smaller
/// because the coast already does most of that work (`WorldGen::inland`).
const SHADOW_DRYING: f64 = 0.4;
const SHADOW_WETTING: f64 = 0.15;

impl WorldGen {
    /// The rain shadow at a column, in units of the humidity: positive is
    /// drier, behind a range; negative is wetter, on its windward slope.
    /// `here` is the column's own highland. On the slow lattice only
    /// (`scale::SLOW_SHADOW`); see the module note for why the rain is
    /// decided by the ground as well as by the latitude.
    ///
    /// **Three samples upwind, and the highest wins.** The highland field is
    /// a belt a hundred kilometres wide and a thousand long, so one sample
    /// at the full reach would step over a belt that lay half way; three
    /// catch any belt the wind has crossed. Rejected: tracing the wind to
    /// the coast and integrating the rain it lost on the way -- the right
    /// model, and a hundred samples a lattice point for a field this coarse.
    pub(super) fn rain_shadow(&self, gx: i32, gz: i32, here: f64) -> f64 {
        let Some(lap) = self.lap() else {
            return 0.0;
        };
        let (east, north) = prevailing_wind(self.degrees_north(gz));
        let length = (east * east + north * north).sqrt();
        if length < 1e-6 {
            return 0.0;
        }
        let (east, north) = (east / length, north / length);
        let reach = SHADOW_REACH.min(f64::from(lap.circumference()) / 12.0);
        let mut upwind = 0.0f64;
        // **On a globe the walk upwind is a walk on the ball**: so many
        // blocks of the row's own parallel west, then the column of the row
        // upwind at that longitude. Walked on the grid instead, a row a
        // few thousand blocks north lies at another longitude the further
        // the column is from the landing meridian (the projection's shear),
        // and the same column's lee was one thing in the landing search and
        // another in the world laid from it.
        let along = self.globe().then(|| self.longitude_lap(f64::from(gx), gz));
        for step in 1..=3 {
            let d = reach * f64::from(step) / 3.0;
            let uz = (f64::from(gz) - north * d) as i32;
            let ux = match along {
                Some(longitude) => self.column_of_longitude(longitude - east * d / self.parallel_of(gz), uz) as i32,
                None => (f64::from(gx) - east * d) as i32,
            };
            upwind = upwind.max(self.highland_exact(ux, uz));
        }
        // **Scaled by how strong the wind is**: in a calm belt there is no
        // prevailing wind to have a lee.
        let lee = smoothstep(0.05, 0.35, upwind - here.max(super::scale::HIGHLAND_AT_HOME));
        let windward = smoothstep(0.05, 0.3, here - upwind.max(super::scale::HIGHLAND_AT_HOME));
        (SHADOW_DRYING * lee - SHADOW_WETTING * windward) * length.min(1.0)
    }

    /// The rain shadow at a column, off the lattice; nought on a plane.
    pub(super) fn shadow_at(&self, gx: i32, gz: i32) -> f64 {
        if self.lap().is_none() {
            return 0.0;
        }
        self.slow_field(gx, gz, super::scale::SLOW_SHADOW)
    }
}

// ---------------------------------------------------------------------
// The polar caps
// ---------------------------------------------------------------------

/// Where the ice sheet begins and where it is whole, in degrees from the
/// equator.
///
/// **Seventy-six to eighty**, past the tundra and the sea ice: the sea
/// freezes for good further south than this on its own (`WorldGen::freezes`
/// at the latitude's own cold), so the walk north is taiga, tundra, a frozen
/// coast, and then the sheet -- the order the Earth's north has. The cap is
/// a twentieth of every meridian, which on the Earth's lap is a thousand
/// kilometres of ice and on the smallest planet a kilometre and a half.
pub(super) const POLAR_CAP: (f64, f64) = (76.0, 80.0);

/// How high the ice stands over the sea at the pole, in blocks. The sheet
/// rises from the cap's edge to the pole, so walking toward it is a long
/// climb into wind, not a wall.
pub(super) const ICE_DOME: f64 = 36.0;

/// How deep the ice of the sheet goes under its snow, in blocks
/// (`Biome::IceSheet`'s soil). Deep enough that a hole dug for shelter is a
/// hole in ice, which is what a player who reached the cap has left to dig.
pub(super) const ICE_DEPTH: i32 = 14;

/// How much colder the air is on the cap than the latitude alone makes it,
/// in units of the temperature. Enough that no weather province warms the
/// sheet out of the coldest the climate has: the cap kills an unprepared
/// player because it is the edge of the world (the module note).
const POLAR_CHILL: f64 = 0.6;

/// Where the ice ends, in degrees from the equator, and how it wanders: the
/// cap of a planet drawn with `ranges::reworked`.
///
/// ## Why the edge is not a parallel
///
/// The first cap began at seventy-six degrees and was whole at eighty, the
/// same at every longitude: from orbit a ruled white band across the top of
/// the map, and from the ground a wall of ice running due east and west for
/// ever. The Earth's ice does neither, because what holds ice is cold and
/// what makes cold is land: a continent near a pole is a sheet down to sixty
/// degrees and less -- Greenland's reaches sixty, Antarctica's the
/// sixties all round -- while the sea beside it stays open further north,
/// and its edge is pack ice, broken into floes with water between them.
///
/// So the edge is **sixty-seven degrees over a continent's interior**
/// (`CAP_LAND_REACH`, on the basin field -- the continents at the scale of
/// the plates), moved a few degrees by a field thousands of kilometres
/// across (`CAP_WANDER`); **over the open sea it lies further out and swings
/// fifteen degrees either way with the longitude** (`SEA_SWING`, never
/// nearer the equator than the land's edge), so some meridians are open
/// water into the high eighties and others frozen far out -- the first try
/// swung three and from orbit the sea ice was still one band round the map;
/// **the last degrees round the pole are ice whatever the sea does**
/// (`POLE_ICE`); and the edge is **ragged at the scale of a walk**
/// (`CAP_FRINGE`), so the margin a player reaches is a lobed front of ice
/// and not a line. Over the sea, a fringe equatorward of the shelf is **pack
/// ice** (`PACK_DEGREES`): fields of ice hundreds of kilometres across with
/// open water between them, and in them floes of a few dozen blocks
/// (`FLOE_SIZE`), thicker toward the shelf, with leads between.
///
/// The cold that goes with the cap (`POLAR_CHILL`) follows the same edge on
/// a wide ramp, so the tundra lies in front of the ice wherever the ice is,
/// and the forest in front of the tundra.
const CAP_EDGE: f64 = 76.0;
const CAP_LAND_REACH: f64 = 9.0;
const CAP_WANDER: f64 = 3.0;
/// How far the edge swings over the open sea, in degrees either way: further
/// than over land, so the sea ice opens and closes round the pole rather
/// than standing at one latitude as a band.
const SEA_SWING: f64 = 15.0;
/// How much further from the equator the sea's edge lies than the land's,
/// in degrees: sea ice is thinner than a sheet and the sea under it warmer.
const SEA_LATER: f64 = 2.0;
/// Where the ice is whole whatever the sea does, in degrees: the last few
/// degrees round the pole, which is the edge of the world and stays ice
/// (`ICE_DOME`).
const POLE_ICE: (f64, f64) = (86.0, 88.5);
/// The wander's lobes, in blocks: a few thousand kilometres on the Earth's
/// lap (and folded on a small planet, `MIN_CELLS`).
const CAP_WANDER_SPACING: f64 = 2_400_000.0;
/// How far the edge wanders at the scale of a walk, in blocks -- or a
/// degree and a fifth, whichever is less, so a small planet's ragged edge
/// does not swallow its tundra.
const CAP_FRINGE: f64 = 900.0;
/// How big a floe of the pack is, in blocks across, and how far the pack
/// reaches out from the shelf, in fringes.
const FLOE_SIZE: f64 = 40.0;
const PACK_REACH: f64 = 4.0;
/// How far the pack reaches out from the shelf at the scale of the planet,
/// in degrees: on the Earth's lap the fringes of a walk are a hundredth of
/// a degree, and a pack that narrow is no pack at all from orbit -- the
/// cap's edge was a ruled line round the pole.
const PACK_DEGREES: f64 = 3.5;
/// Below this latitude no edge can reach, whatever the land and the wander:
/// every column nearer the equator answers nought for the price of a compare.
const CAP_NEAREST: f64 = CAP_EDGE - CAP_LAND_REACH - 1.5 * CAP_WANDER - PACK_DEGREES - 2.0;

impl WorldGen {
    /// How much of the polar cap a column is in, 0 .. 1; nought on a plane.
    /// See `CAP_EDGE` for where the edge is and why.
    pub(super) fn polar_cap(&self, gx: i32, gz: i32) -> f64 {
        let Some(lap) = self.lap() else {
            return 0.0;
        };
        let degrees = self.degrees_north(gz).abs();
        if !super::ranges::reworked() {
            return smoothstep(POLAR_CAP.0, POLAR_CAP.1, degrees);
        }
        if degrees < CAP_NEAREST {
            return 0.0;
        }
        let (edge, land) = self.cap_edge(lap, gx, gz);
        let per_degree = lap.blocks_per_degree();
        let fringe = CAP_FRINGE.min(1.2 * per_degree);
        let ragged = self.cap_noise(lap, &self.warp_noise, gx, gz, 1.0 / (fringe * 4.0), (19_301.0, -7_103.0)) * fringe
            + self.cap_noise(lap, &self.warp_noise, gx, gz, 1.0 / (fringe * 0.7), (-3_911.0, 12_007.0)) * fringe * 0.3;
        // How far past the edge the column is, in blocks.
        let past = (degrees - edge) * per_degree + ragged;
        let width = 0.25 * fringe;
        let sheet = smoothstep(-width, width, past).max(smoothstep(POLE_ICE.0, POLE_ICE.1, degrees));
        // **The tube is ice from wall to wall** on a globe: past the least
        // ring (`wrap::P_MIN`) a row is no shorter however near the pole it
        // lies, and the ground there is the same few thousand blocks seen
        // round and round. Ice, so that what repeats is a white plain, and
        // ramped in over the degree before it so the sheet does not step.
        let sheet = match self.tube_degrees(lap) {
            Some(tube) => sheet.max(smoothstep(tube - 1.0, tube, degrees)),
            None => sheet,
        };
        let reach = (PACK_DEGREES * per_degree).max(PACK_REACH * fringe);
        if land >= 1.0 || past <= -reach {
            return sheet;
        }
        // The pack: thicker toward the shelf, in fields of ice hundreds of
        // kilometres across with open water between (what orbit sees), each
        // field floes and leads (what a raft sees).
        let pack = smoothstep(-reach, 0.0, past);
        let field = 0.5 + 0.5 * self.cap_noise(lap, &self.warp_noise, gx, gz, 1.0 / (reach * 0.35), (-6_101.0, 3_301.0));
        let floe = 0.5 + 0.5 * self.cap_noise(lap, &self.grain_noise, gx, gz, 1.0 / FLOE_SIZE, (6_607.0, 2_203.0));
        let floes = smoothstep(-0.04, 0.04, pack * 1.2 - 0.2 - 0.55 * field - 0.45 * floe);
        sheet.max(floes * (1.0 - land))
    }

    /// One of the cap's noise fields at a column: the lap's on a cylinder, as
    /// it always was, and read on the ball on a globe (`Lap::noise_on_ball`).
    ///
    /// **Every one of them, the floes too**, though the floes are forty
    /// blocks across and every other field that fine stays on the grid. The
    /// cap is where the rings are shortest: a field periodic in the equator's
    /// lap meets itself out of step across the meridian opposite home by
    /// the difference between the lap and the ring, and in the cap that is
    /// most of the lap -- the edge of the ice stood a band of latitude
    /// higher on one side of that meridian than the other. A field on the
    /// ball has no meridian of its own.
    fn cap_noise(&self, lap: Lap, field: &Field, gx: i32, gz: i32, frequency: f64, shift: (f64, f64)) -> f64 {
        if self.globe() {
            let (longitude, latitude) = self.on_the_ball(gx, gz);
            return lap.noise_on_ball(field, super::plates::ball_point(longitude, latitude), frequency, shift);
        }
        lap.noise2(field, f64::from(lap.wrap(gx)), f64::from(gz), frequency, shift)
    }

    /// Where a globe's tube begins, in degrees from the equator: the
    /// latitude whose parallel is the least ring (`wrap::P_MIN`). `None` on
    /// a cylinder, whose every row is the lap.
    fn tube_degrees(&self, lap: Lap) -> Option<f64> {
        let least = f64::from(crate::wrap::P_MIN) / f64::from(lap.circumference());
        self.globe().then(|| least.min(1.0).acos().to_degrees())
    }

    /// The broad edge of the cap at a column, in degrees from the equator,
    /// and how much of a continent's interior the column is in. See
    /// `CAP_EDGE`.
    fn cap_edge(&self, lap: Lap, gx: i32, gz: i32) -> (f64, f64) {
        // **On a globe, the plates' own basin at the column**, not the slow
        // lattice's blend of it. The lattice is laid on the walked grid, and
        // a row's lattice points lie at other longitudes in the next row by
        // the projection's shear -- opposite shears either side of the
        // meridian opposite home -- so the blend there stepped by a few
        // hundred blocks of basin, and the edge of the ice, which turns on
        // a few hundredths of it, stood ten degrees apart across one block.
        // A few microseconds a column, and only poleward of `CAP_NEAREST`.
        let on_the_ball = if self.globe() { self.planet_continents(gx, gz) } else { None };
        let basin = on_the_ball.map_or_else(|| self.basin(gx, gz), |continents| continents.basin);
        let land = smoothstep(-0.005, 0.06, basin);
        let wander = self.cap_noise(lap, &self.warp_noise, gx, gz, 1.0 / CAP_WANDER_SPACING, (4_409.0, -9_133.0))
            + 0.5 * self.cap_noise(lap, &self.warp_noise, gx, gz, 8.0 / CAP_WANDER_SPACING, (-2_207.0, 5_501.0));
        // Over the sea the edge swings further than over land: sea ice is
        // what the currents push about, and some longitudes stay open water
        // far toward the pole while others freeze far out.
        let on_land = CAP_EDGE - CAP_LAND_REACH + CAP_WANDER * wander;
        // ...never nearer the equator than the land's own edge can come.
        let on_sea = (CAP_EDGE + SEA_LATER + SEA_SWING * wander).max(CAP_EDGE - CAP_LAND_REACH);
        (on_sea + (on_land - on_sea) * land, land)
    }

    /// How much colder the cap's air is: subtracted from the temperature.
    /// On the cap's own broad edge, ramped over five degrees, so the tundra
    /// is in front of the ice wherever the ice reaches (`CAP_EDGE`).
    pub(super) fn polar_chill(&self, gx: i32, gz: i32) -> f64 {
        let Some(lap) = self.lap() else {
            return 0.0;
        };
        if !super::ranges::reworked() {
            return POLAR_CHILL * self.polar_cap(gx, gz);
        }
        let degrees = self.degrees_north(gz).abs();
        if degrees < CAP_NEAREST {
            return 0.0;
        }
        let (edge, _) = self.cap_edge(lap, gx, gz);
        POLAR_CHILL * smoothstep(edge - 4.0, edge + 1.0, degrees).max(smoothstep(POLE_ICE.0 - 4.0, POLE_ICE.1, degrees))
    }

    /// The ground with the ice sheet on it: lifted to a little over the sea
    /// wherever the cap is -- a shelf over the ocean, a sheet over the land --
    /// and domed toward the pole. The ground itself on a plane and south of
    /// the cap.
    pub(super) fn under_the_ice(&self, gx: i32, gz: i32, ground: f64) -> f64 {
        let cap = self.polar_cap(gx, gz);
        if cap <= 0.0 {
            return ground;
        }
        let from = match self.lap() {
            Some(lap) if super::ranges::reworked() => self.cap_edge(lap, gx, gz).0 + 1.0,
            _ => POLAR_CAP.1,
        };
        let pole = smoothstep(from, 90.0, self.degrees_north(gz).abs());
        let sheet = f64::from(super::SEA_LEVEL) + 2.0 + ICE_DOME * pole;
        ground + (ground.max(sheet) - ground) * cap
    }
}

// ---------------------------------------------------------------------
// The sand seas
// ---------------------------------------------------------------------

/// How dry the rainfall a slow field promises has to be before the ground is
/// a sand sea, and how much drier it is when the sea is whole: in the
/// humidity's units, where the desert line is -0.22 (`DESERT_HUMIDITY`).
///
/// **Well inside the desert, and not at its edge.** Most of a real desert is
/// gravel and rock -- the reg and the hamada -- and the dune seas are its
/// driest cores: the Rub' al Khali, the Great Sand Sea, the Taklamakan behind
/// its mountains. So the line is a tenth drier than the desert's own, and the
/// rest of every desert is the sand-and-salt flat the generator always drew.
const SAND_SEA: (f64, f64) = (-0.34, -0.5);

/// How much wetter the rain a sand sea needs has to look in country that is
/// not hot: added to the slow rain in full where the warmth is at the bottom
/// of `SAND_HEAT`, and not at all at its top.
///
/// **A sand sea is a hot desert's, nearly always.** Without this the line was
/// one line at every latitude, and on an Earth-sized planet -- whose
/// continents are deep enough that their interiors are as dry as the dry
/// belt's -- two fifths of the temperate belt's land was dunes: the default
/// landing latitude, where a new player wakes, a coin's toss from an erg. The
/// Gobi and the Taklamakan are real and stay possible, in the driest cores of
/// the coolest deserts; with this the temperate belt's land is about a
/// seventh sand and the dry belt's nearly two thirds
/// (`the_climate_belts_lie_in_order_from_the_equator_to_the_ice`).
const SAND_COOL: f64 = 0.4;

/// The warmth (`WARMTH_BY_LATITUDE` blended with the regional weather, as the
/// temperature reads it) between which a sand sea goes from needing
/// `SAND_COOL` more dryness to needing none.
const SAND_HEAT: (f64, f64) = (-0.25, 0.25);

/// The planet's rain belts: added to the humidity by latitude, in place of
/// the plane's `RAIN_BY_LATITUDE`, and read by the sand seas too.
///
/// **The plane's belts were tuned for a world laid at one latitude**, where
/// they only had to move the meadow a little wetter or drier. On a planet the
/// belts have to win against the depth of a continent: at the plane's weight
/// the interior of an equatorial continent was drier than the coast of the
/// dry belt, and the equator was nearly half desert -- the Sahara in the
/// Congo the belts were written to prevent. Weighing the whole plane's table
/// more (tried at 1.6) mended the equator only by a third and made the dry
/// belt four fifths desert, because the table's wet belt is narrow and its
/// dry belt is wide; so the planet has a table of its own, its rains wider
/// and wetter at the equator, its dry belt where the plane's is and drier,
/// and **nought at forty-five, exactly the plane's**, so the temperate
/// country every threshold in `land_biome` was tuned on is the same country.
/// The plane's table is not touched: an older world in the tropics keeps
/// its rain.
pub(super) const PLANET_RAIN_BY_LATITUDE: [(f64, f64); 11] = [
    (0.0, 0.5),
    (8.0, 0.42),
    (14.0, 0.15),
    (20.0, -0.3),
    (28.0, -0.42),
    (35.0, -0.15),
    (45.0, 0.0),
    (55.0, 0.1),
    (65.0, 0.0),
    (75.0, -0.22),
    (90.0, -0.38),
];

/// The rain belts of a planet drawn with `ranges::reworked`, and how much
/// drier the middle of a continent is than its coast there.
///
/// **The continents became the pieces of one** (`plates`), and the pieces
/// are wide: a third of the Earth's land is more than a thousand kilometres
/// from the sea, and under the first table and the plane's continentality
/// the dry belt was two thirds desert, the equator a quarter and even the
/// temperate belt a sixth -- from orbit, a tan planet. The Earth's deserts
/// are a fifth of its land, and almost all of them in the dry belt and the
/// lee of its ranges. So the dry belt is a little less dry, its edges are
/// wetter (the monsoon country either side of it), and the interior of a
/// continent is drier than its coast by a third of what the plane said:
/// the Amazon is two thousand kilometres inland and a rainforest. Measured
/// (`the_continents_are_green_from_orbit`, the Earth's lap, seed 1337):
/// desert and dead wood 37 per cent of the land before, 13 after.
/// Nought at forty-five still, for `PLANET_RAIN_BY_LATITUDE`'s reason.
pub(super) const RAIN_BELTS: [(f64, f64); 11] = [
    (0.0, 0.55),
    (8.0, 0.5),
    (14.0, 0.32),
    (20.0, 0.04),
    (27.0, -0.08),
    (34.0, 0.06),
    (45.0, 0.0),
    (55.0, 0.12),
    (65.0, 0.04),
    (75.0, -0.2),
    (90.0, -0.38),
];
pub(super) const PLANET_CONTINENTALITY: f64 = 0.15;

/// The planet's rain belt at a latitude and its continentality: the tables
/// above, or the first ones under `PRIMITIVE_PLANET_RELIEF=0`.
pub(super) fn rain_belt(degrees: f64) -> (f64, f64) {
    if super::ranges::reworked() {
        (super::along_latitude(&RAIN_BELTS, degrees), PLANET_CONTINENTALITY)
    } else {
        (super::along_latitude(&PLANET_RAIN_BY_LATITUDE, degrees), super::CONTINENTALITY)
    }
}

/// How much of a sand sea a column has to be in before its biome is desert
/// whatever else it would be, and its sand stays sand on a slip face
/// (`land_biome`, `build_column_tile`): where a dune stands a twentieth of
/// its full height, which is the first block of ridge a player sees.
pub(super) const SAND_DESERT: f64 = 0.05;

/// How much of a sand sea a column has to be in before nothing grows on it:
/// no acacia, no cactus (`WorldGen::tree_at`, the cacti in `place_ground_cover`).
///
/// **An erg is bare.** The dunes were a desert biome's like any other, and
/// a desert grows a thin scatter of acacias and cacti -- which is right on
/// the gravel plain and wrong on a ridge of moving sand, where nothing
/// roots: the first photographs of a sand sea were a savanna on waves. A
/// third of the way in, so the fringe of an erg still has its last trees
/// and the bare sand is the sea itself.
pub(super) const SAND_BARE: f64 = 0.35;

/// How much of the country's own small relief a whole sand sea buries:
/// nine parts in ten of the hills, the grain and the roughness between the
/// broad swell of the land and the dunes on it (`land_before_rivers`). Not
/// all of it, because an erg lies over a country and not over a table: the
/// long rises under it still show as a corridor that climbs.
pub(super) const SAND_BURIES: f64 = 0.9;

/// How far apart two crests of a dune field are, in blocks, how tall the
/// tallest stands, and how the length of one wave is shared between the
/// flat corridor, the long windward slope and the steep lee face.
///
/// **The lee is a slope of a half at the tallest crest, and no steeper**:
/// fourteen blocks over twenty-nine columns. A sand face is steeper than that
/// on the Earth -- the angle of repose is a little over thirty degrees -- but
/// a body steps half a block (`geometry::PLAYER_STEP_HEIGHT`), and a slope of
/// a half is the steepest the lips (`lips`) turn into a ramp of half steps.
/// Steeper, and every lee face was a flight of jumps for a player and a wall
/// for a horse; this way crossing the ridges is slow -- up a long climb and
/// down a face, six times a kilometre -- and still a walk. Walking along a
/// corridor between two ridges is flat ground. That difference is the
/// decision the dunes are for.
///
/// The windward slope is a smoothstep over half the wave, at its steepest a
/// quarter: the long climb a dune is from the side the wind comes from.
const DUNE_SPACING: f64 = 160.0;
const DUNE_HEIGHT: f64 = 14.0;
const CORRIDOR: f64 = 0.32;
const WINDWARD: f64 = 0.5;
const LEE: f64 = 1.0 - CORRIDOR - WINDWARD;
const _: () = assert!(DUNE_HEIGHT / (LEE * DUNE_SPACING) <= 0.5, "a dune's lee face steeper than a body can walk up");

/// How far the crests wander from straight lines, in waves, and over what
/// distance: enough that a ridge snakes and two neighbours touch now and
/// then, never so much that a corridor closes into a hollow.
const DUNE_WANDER: f64 = 0.2;
const DUNE_WANDER_WAVELENGTH: f64 = 1_600.0;
/// The length of a stretch of one ridge between two of its breaks, in
/// blocks: where the crest field falls under its line the ridge is broken by
/// a gap, and a gap is the way through for whoever finds it.
const DUNE_CREST_WAVELENGTH: f64 = 420.0;

/// One wave of a transverse dune with the wind blowing toward +x, 0 .. 1:
/// the corridor, the windward climb, the brink, the slip face.
fn dune_profile(f: f64) -> f64 {
    if f < CORRIDOR {
        0.0
    } else if f < CORRIDOR + WINDWARD {
        smoothstep(CORRIDOR, CORRIDOR + WINDWARD, f)
    } else {
        1.0 - (f - CORRIDOR - WINDWARD) / LEE
    }
}

impl WorldGen {
    /// How much of a sand sea a lattice point is in, 0 .. 1, from the slow
    /// fields beside it (`slow_exact`).
    ///
    /// **From the slow fields alone, not from a column's own rain**, and
    /// that is a choice about cost and about shape both. A column's
    /// humidity is the local lobes and the coast on top of the province, and
    /// asking it of every column of the world to decide whether to raise a
    /// dune would add a fifth to the cost of a column; and a sand sea is a
    /// country hundreds of kilometres across, not a patch of the mottle.
    /// What it reads is the rain the province, the latitude, the shadow and
    /// the depth of the continent promise, which is the dry core of a
    /// desert -- and the biome under every dune is made desert to agree
    /// (`land_biome`), so a ridge of sand never stands in a savanna.
    pub(super) fn sand_sea_exact(&self, gz: i32, fields: &[f64; super::scale::SLOW_FIELDS]) -> f64 {
        use super::scale::{
            COAST_SHARE, INTERIOR_SHARE, INTERIOR_SPAN, RAIN_REGIONAL, SLOW_BASIN, SLOW_HIGHLAND, SLOW_RAIN, SLOW_SEA_WARMTH,
            SLOW_SEA_WET, SLOW_SHADOW, SLOW_WEATHER, WEATHER_REGIONAL,
        };
        let degrees = self.degrees_north(gz);
        // The rain, as `humidity` reads it with the local lobes at their mean
        // and the column well inland of its coast.
        let inland = COAST_SHARE + INTERIOR_SHARE * (fields[SLOW_BASIN] / INTERIOR_SPAN).clamp(-1.0, 1.0);
        let (belt, continentality) = rain_belt(degrees);
        let rain = RAIN_REGIONAL * fields[SLOW_RAIN] + belt
            - continentality * inland
            - fields[SLOW_SHADOW];
        let warmth = super::LATITUDE_WEIGHT * super::along_latitude(&super::WARMTH_BY_LATITUDE, degrees)
            + (1.0 - super::LATITUDE_WEIGHT) * WEATHER_REGIONAL * fields[SLOW_WEATHER];
        // **And the sea's currents**, in the `Catchments` edition only
        // (`gyres`): the fog desert of a cold current is a sand sea's country
        // -- the Namib's dunes run down to the surf. Not added in any other
        // edition, where both fields are nought and the sum would be the
        // same number by luck rather than by construction.
        let (rain, warmth) = if self.catchments() {
            (rain + fields[SLOW_SEA_WET], warmth + fields[SLOW_SEA_WARMTH])
        } else {
            (rain, warmth)
        };
        // Drier still where it is not hot (`SAND_COOL`).
        let cool = 1.0 - smoothstep(SAND_HEAT.0, SAND_HEAT.1, warmth);
        let dry = smoothstep(SAND_SEA.0, SAND_SEA.1, rain + SAND_COOL * cool);
        // Not frozen: a cold desert has dunes -- the Gobi's are -- but not
        // under permanent snow.
        let thawed = smoothstep(super::FREEZING + 0.05, super::FREEZING + 0.25, warmth);
        // A lowland or a basin: the sand gathers where the wind drops it,
        // and a mountain country is where it is blown off.
        let low = smoothstep(0.62, 0.5, fields[SLOW_HIGHLAND]);
        // And land: a basin over the sea has no sand sea to have.
        let land = smoothstep(0.0, 0.05, fields[SLOW_BASIN]);
        dry * thawed * low * land
    }

    /// How much of a sand sea a world column is in, 0 .. 1; nought on a plane.
    /// Public for the tools that photograph the dunes and for a view from
    /// orbit that wants to draw an erg as an erg.
    pub fn sand_sea_at(&self, gx: i32, gz: i32) -> f64 {
        let (px, pz) = self.on_planet(gx, gz);
        self.sand_sea(px, pz)
    }

    /// Which way the prevailing wind of a world row blows, as the east and
    /// north parts of where it goes (`prevailing_wind`); `None` on a plane,
    /// whose latitude is not a planet's. Public for the weather, which
    /// carries its own wind today and could lean it on this.
    pub fn prevailing_wind_at(&self, gz: i32) -> Option<(f64, f64)> {
        self.lap()?;
        let (_, pz) = self.on_planet(0, gz);
        Some(prevailing_wind(self.degrees_north(pz)))
    }

    /// How much of a sand sea a column is in, 0 .. 1, off the lattice;
    /// nought on a plane.
    pub(super) fn sand_sea(&self, gx: i32, gz: i32) -> f64 {
        if self.lap().is_none() {
            return 0.0;
        }
        self.slow_field(gx, gz, super::scale::SLOW_SAND)
    }

    /// How tall the dunes stand on a column, in blocks: nought outside a sand
    /// sea and on a plane, and at most `DUNE_HEIGHT` on the crest of the
    /// tallest ridge.
    ///
    /// ## Why ridges across the wind, and how they close round the lap
    ///
    /// A sand sea under one prevailing wind piles its sand in **transverse
    /// ridges** -- long crests at right angles to the wind, a long gentle
    /// slope on the side it comes from and a steep slip face in the lee,
    /// with flat corridors between -- and that is the shape here: a wave
    /// along the wind, `dune_profile` each wave long, turned so its steep
    /// face is downwind of the latitude's wind (`prevailing_wind`).
    ///
    /// The wave's phase is `x k + Φ(z)`: `k` is a whole number of waves a
    /// lap (`Lap::closed_wavenumber`), so the ridges meet themselves across
    /// the date line, and `Φ` tilts the crests by the wind's own north part
    /// -- the integral of the tilt over the meridian, in closed form, so the
    /// ridges swing smoothly from the trades' tilt to the westerlies' with
    /// no seam where the belts change. Through the calm belts the steep face
    /// changes sides, and there the profile is the mean of both ways round:
    /// a symmetric ridge, which is what a dune with no one wind is.
    ///
    /// Rejected: **star dunes and barchans.** Both are real, and both are
    /// the shapes of a sand sea where the wind is not one wind or the sand is
    /// thin; the decision a transverse field puts in front of a player --
    /// slow across, quick along -- is the one the owner asked for.
    pub(super) fn dunes(&self, gx: i32, gz: i32, sand: f64) -> f64 {
        let Some(lap) = self.lap() else {
            return 0.0;
        };
        if sand <= 0.0 {
            return 0.0;
        }
        let (x, z) = (f64::from(lap.wrap(gx)), f64::from(gz));
        let degrees = self.degrees_north(gz);
        let k = lap.closed_wavenumber(1.0 / DUNE_SPACING);
        // Φ(z) = k TILT ∫ tanh(lat / 15°) dz, with dz = blocks_per_degree dlat.
        let tilt = k * TILT * lap.blocks_per_degree() * 15.0 * (degrees / 15.0).cosh().ln();
        let wander =
            DUNE_WANDER * lap.noise2(&self.warp_noise, x, z, 1.0 / DUNE_WANDER_WAVELENGTH, (71_003.0, -52_211.0));
        let f = (x * k + tilt + wander).rem_euclid(1.0);
        let (east, _) = prevailing_wind(degrees);
        let east = east.clamp(-1.0, 1.0);
        let profile = 0.5 * (1.0 + east) * dune_profile(f) + 0.5 * (1.0 - east) * dune_profile(1.0 - f);
        let crest = smoothstep(
            -0.6,
            0.2,
            lap.noise2(&self.grain_noise, x, z, 1.0 / DUNE_CREST_WAVELENGTH, (-33_107.0, 18_119.0)),
        );
        DUNE_HEIGHT * sand.min(1.0) * crest * profile
    }
}

// ---------------------------------------------------------------------
// The overview
// ---------------------------------------------------------------------

/// One cell of a planet's overview (`WorldGen::planet_overview`): what the
/// planet is like round one point of a latitude-longitude grid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlanetCell {
    /// Degrees north of the equator, -90 .. 90, at the middle of the cell.
    pub latitude: f32,
    /// Degrees east of the planet's prime meridian, -180 .. 180. The date
    /// line, where the lap closes, is ±180; a new world's origin is near 0.
    pub longitude: f32,
    /// The ground's height in blocks, rivers and lakes left out. The sea is
    /// at `SEA_LEVEL`.
    pub height: i32,
    /// Whether the ground stands above the sea.
    pub land: bool,
    /// What the generator would classify the point as -- the same
    /// classifier the chunks use, on the overview's height.
    pub biome: super::Biome,
    /// The climate at sea level, each 0 .. 1 as `climate_column` gives it:
    /// polar to equatorial, and arid to rainforest.
    pub temperature: f32,
    pub rainfall: f32,
    /// Whether the cell is a coast of rock rather than of sand
    /// (`coasts`): a beach cell where the shore is cliffs and platform.
    /// Always false off a beach.
    pub rocky: bool,
}

/// The colour a cell of the overview is painted, from orbit: its biome's,
/// lit by its height over the sea, and the sea darker with depth so the
/// shelf along every coast shows as the lighter band it is.
///
/// **A savanna and a steppe are grass, and are painted as grass**: they
/// were two tans a shade off the desert's, and from orbit every grassland of
/// the planet read as one desert with the real one inside it. The tundra was
/// a grey that read as bare rock beside the mountains; it is the olive of
/// moss and dwarf shrub. One function, so the tools that draw the planet
/// and the tests that judge its colours see one palette.
pub fn overview_colour(cell: &PlanetCell) -> [u8; 3] {
    use super::Biome;
    let [r, g, b] = match cell.biome {
        // **A rocky coast is the grey of its rock** from orbit, and the sand
        // stays for the beaches: a planet whose every coast was ruled round
        // in tan would say nothing about where the cliffs are.
        Biome::Beach if cell.rocky => [138, 130, 120],
        Biome::Ocean => [38, 74, 130],
        Biome::River => [58, 104, 168],
        Biome::Beach => [222, 210, 160],
        Biome::Desert => [226, 196, 120],
        Biome::Savanna => [160, 166, 78],
        Biome::Plains => [128, 170, 86],
        Biome::Steppe => [158, 168, 96],
        Biome::Hills => [110, 154, 80],
        Biome::Forest => [54, 116, 50],
        Biome::BirchForest => [86, 140, 74],
        Biome::DeadForest => [140, 120, 92],
        Biome::Swamp => [70, 104, 70],
        Biome::Bog => [92, 96, 70],
        Biome::Taiga => [52, 92, 72],
        Biome::Tundra => [138, 146, 118],
        // Darker than the grassland round it, so a range reads as a line.
        Biome::Mountains => [116, 104, 94],
        Biome::SnowyPeaks => [236, 240, 244],
        Biome::IceSheet => [214, 230, 246],
    };
    // Lighter over two hundred blocks, not a hundred and twenty: a home
    // range stands 135 over its country now and a belt's crest 250, and a
    // ramp that was full at 120 drew both the same white-grey, so the belts
    // that are the planet's great ranges did not read as greater from orbit.
    let light = if cell.land {
        0.75 + 0.5 * ((cell.height - super::SEA_LEVEL) as f32 / 200.0).clamp(0.0, 1.0)
    } else {
        0.5 + 0.5 * ((cell.height - (super::SEA_LEVEL - 40)) as f32 / 40.0).clamp(0.0, 1.0)
    };
    let shade = |c: u8| (f32::from(c) * light).clamp(0.0, 255.0) as u8;
    [shade(r), shade(g), shade(b)]
}

/// A planet's overview: `rows` rows from the north pole to the south, each
/// `columns` cells from the date line east round to it again.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanetMap {
    pub columns: usize,
    pub rows: usize,
    /// Row by row, north first; `at` reads one.
    pub cells: Vec<PlanetCell>,
}

impl PlanetCell {
    /// **The colour this cell is seen from orbit**: its biome, lighter where
    /// the ground stands higher, the sea one blue darker with depth.
    ///
    /// One palette, here, for every picture of the planet from above -- the
    /// view from orbit (`ui::orbit` on the client) and whatever tool draws
    /// an overview -- so a change to how the planet looks is made once and
    /// shows in all of them. A palette per picture is how the menu's globe
    /// and the tools' maps would come to disagree about what a desert is.
    ///
    /// The palette itself is `overview_colour`, the one the relief's tests
    /// judge (the green share, the dry share): the globe drawing a palette
    /// of its own would let the menu show a desert planet the tests had
    /// already passed as green.
    pub fn colour(&self) -> [u8; 3] {
        overview_colour(self)
    }
}

/// What `WorldGen::planet_overview_forming` hands on as it reads.
#[derive(Debug)]
pub enum Forming {
    /// Rows of the overview, in the order read, and their cells row after
    /// row. A cell read before the great rivers were there may be put off
    /// and come again in `Settled`.
    Rows(Vec<usize>, Vec<PlanetCell>),
    /// Cells read again once the great rivers were there, because a delta
    /// changed them: `(row, column, cell)`, each to replace the one its row
    /// brought.
    Settled(Vec<(usize, usize, PlanetCell)>),
}

/// A batch of overview rows read with its delta questions put off
/// (`WorldGen::putting_off_deltas`): the rows and threads to read it again
/// on, what it read, and every column a cell of it asked about.
pub(super) struct PutOff {
    rows: Vec<usize>,
    threads: usize,
    cells: Vec<PlanetCell>,
    asked: Asked,
}

/// The planet columns a batch's cells asked `in_delta` about.
type Asked = Vec<(i32, i32)>;

impl PutOff {
    /// How many delta questions the batch put off.
    #[cfg(test)]
    pub(super) fn asked(&self) -> usize {
        self.asked.len()
    }
}

/// The latitude and longitude, in degrees, at the middle of a cell of an
/// overview's grid.
fn grid_point(columns: usize, rows: usize, row: usize, column: usize) -> (f64, f64) {
    (90.0 - (row as f64 + 0.5) * 180.0 / rows as f64, -180.0 + (column as f64 + 0.5) * 360.0 / columns as f64)
}

impl PlanetMap {
    /// The cell in a column (west to east) and a row (north to south).
    pub fn at(&self, column: usize, row: usize) -> &PlanetCell {
        &self.cells[row * self.columns + column]
    }
}

impl WorldGen {
    /// **A coarse map of the whole planet, without making a chunk.** For
    /// the view from orbit, for choosing where to land and for laying out the
    /// names of places: on a grid of `columns` by `rows` cells of latitude and
    /// longitude, each cell's height, land or sea, biome, temperature and
    /// rainfall. `None` for a world that is not a planet.
    ///
    /// ## What it reads, and what it leaves out
    ///
    /// Each cell is one column of the planet, read exactly as a chunk reads
    /// it up to the rivers: the oceans, the continents, the mountain belts,
    /// the landforms, the climate provinces, the latitude, the rain shadow,
    /// the sand seas and the ice. **Left out are the rivers and the lakes**,
    /// which are tens to hundreds of metres across and invisible at any
    /// grid this is asked for, and which are most of what a column costs.
    /// The biome is the real classifier run on that height, so a cell says
    /// desert where a player standing there would see desert.
    ///
    /// ## What it costs
    ///
    /// Each column's slow fields are read exactly, not from the tiles the
    /// generator interpolates them out of (`with_exact_slow`): a tile is
    /// twenty-five lattice points of every slow field, and an overview asks
    /// one column in every few hundred kilometres, so building the tile round
    /// each would cost twenty-five times the answer. See
    /// `the_planet_overview_is_quick` for the measurement.
    ///
    /// The rows are shared out across threads, which is safe for the reason
    /// every generator thread is: the caches are per thread.
    ///
    /// ## Coordinates
    ///
    /// A cell's world column is `world_column_at(latitude, longitude)`, and
    /// back with `coordinates_of`; a landing site chosen off this map is a
    /// world column, a spawn the server can put a player at.
    pub fn planet_overview(&self, columns: usize, rows: usize) -> Option<PlanetMap> {
        let lap = self.lap()?;
        let (columns, rows) = (columns.max(1), rows.max(1));
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(rows);
        let band = rows.div_ceil(threads);
        let mut cells = vec![None; columns * rows];
        std::thread::scope(|scope| {
            for (index, out) in cells.chunks_mut(band * columns).enumerate() {
                scope.spawn(move || {
                    for (at, slot) in out.iter_mut().enumerate() {
                        let row = index * band + at / columns;
                        let column = at % columns;
                        let latitude = 90.0 - (row as f64 + 0.5) * 180.0 / rows as f64;
                        let longitude = -180.0 + (column as f64 + 0.5) * 360.0 / columns as f64;
                        *slot = Some(self.overview_cell(lap, latitude, longitude));
                    }
                });
            }
        });
        Some(PlanetMap { columns, rows, cells: cells.into_iter().map(|cell| cell.expect("every cell is filled")).collect() })
    }

    /// **Some rows of the overview**, in the order asked: `which` names rows
    /// of the `columns` by `rows` grid `planet_overview` would make, and the
    /// answer is their cells, row after row, each exactly the cell the whole
    /// overview has there.
    ///
    /// For the view from orbit, which shows the planet forming while it is
    /// read: a whole overview is one call that answers nothing for a second
    /// or two (several on a phone), and a screen that waits that long on a
    /// still picture reads as a hang. Asked in batches, the rows arrive as
    /// they are made. The threads share the batch out as `planet_overview`
    /// shares the rows.
    pub fn planet_overview_rows(&self, columns: usize, rows: usize, which: &[usize]) -> Option<Vec<PlanetCell>> {
        self.planet_overview_rows_on(columns, rows, which, 0)
    }

    /// `planet_overview_rows` on at most `threads` threads, nought for one a
    /// core: for the view from orbit while a world is opened under it, which
    /// gives the server the rest (`Orbit::yield_to_load`). The cells are the
    /// same on any number.
    pub fn planet_overview_rows_on(&self, columns: usize, rows: usize, which: &[usize], threads: usize) -> Option<Vec<PlanetCell>> {
        self.overview_rows(columns, rows, which, threads, false).map(|(cells, _)| cells)
    }

    /// `planet_overview_rows_on`, and with `put_off` every delta question
    /// put off (`WorldGen::putting_off_deltas`): the cells as they are
    /// without the deltas, and every column a cell asked about, for the
    /// batch to be settled once the great rivers are there
    /// (`settled_overview`).
    fn overview_rows(&self, columns: usize, rows: usize, which: &[usize], threads: usize, put_off: bool) -> Option<(Vec<PlanetCell>, Asked)> {
        let lap = self.lap()?;
        let (columns, rows) = (columns.max(1), rows.max(1));
        if which.is_empty() {
            return Some((Vec::new(), Vec::new()));
        }
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
        let threads = if threads == 0 { cores } else { threads.min(cores) }.min(which.len());
        let band = which.len().div_ceil(threads);
        let mut cells = vec![None; columns * which.len()];
        let asked: Vec<(i32, i32)> = std::thread::scope(|scope| {
            let parts: Vec<_> = cells
                .chunks_mut(band * columns)
                .enumerate()
                .map(|(index, out)| {
                    scope.spawn(move || {
                        let mut asked = Vec::new();
                        for (at, slot) in out.iter_mut().enumerate() {
                            let row = which[index * band + at / columns].min(rows - 1);
                            let column = at % columns;
                            let (latitude, longitude) = grid_point(columns, rows, row, column);
                            *slot = Some(if put_off {
                                let (cell, columns_asked) = self.putting_off_deltas(|| self.overview_cell(lap, latitude, longitude));
                                asked.extend(columns_asked);
                                cell
                            } else {
                                self.overview_cell(lap, latitude, longitude)
                            });
                        }
                        asked
                    })
                })
                .collect();
            parts.into_iter().flat_map(|part| part.join().expect("an overview thread")).collect()
        });
        Some((cells.into_iter().map(|cell| cell.expect("every cell is filled")).collect(), asked))
    }

    /// A batch of `planet_overview_rows_on` with its delta questions put off:
    /// its cells, and what to settle it with (`settled_overview`).
    pub(super) fn put_off_rows(&self, columns: usize, rows: usize, which: &[usize], threads: usize) -> Option<(Vec<PlanetCell>, PutOff)> {
        let (cells, asked) = self.overview_rows(columns, rows, which, threads, true)?;
        Some((cells.clone(), PutOff { rows: which.to_vec(), threads, cells, asked }))
    }

    /// **The cells of batches put off that a delta changes**, now the great
    /// rivers are there: `(row, column, cell)`, each the cell
    /// `planet_overview_rows_on` reads there in that batch. Waits for the
    /// great rivers if they are still being built.
    ///
    /// A batch none of whose asked columns is a delta was already what it
    /// would have been, and gives nothing: the questions only answered "no"
    /// early. One with a delta in it is **read again as the batch it was** --
    /// the same rows on the same threads -- and not cell by cell, because an
    /// overview cell is not quite the same number read alone as read after
    /// the cells before it on its thread: the per-thread tiles a cell leaves
    /// behind move a neighbour's temperature and rain in the fifth decimal
    /// (measured on the small globe, seed 1337: 30 cells of the 32 768 read
    /// in the menu's batches differ so from `planet_overview`'s, with no
    /// delta put off at all). Read again as its batch, a cell is the cell
    /// the menu read before the rows stopped waiting for the rivers, to the
    /// bit.
    pub(super) fn settled_overview(&self, columns: usize, rows: usize, put_off: Vec<PutOff>) -> Vec<(usize, usize, PlanetCell)> {
        let columns = columns.max(1);
        let mut settled = Vec::new();
        for batch in put_off {
            if !batch.asked.iter().any(|&(gx, gz)| self.in_delta(gx, gz)) {
                continue;
            }
            let Some((again, _)) = self.overview_rows(columns, rows, &batch.rows, batch.threads, false) else {
                continue;
            };
            for (i, (cell, before)) in again.into_iter().zip(&batch.cells).enumerate() {
                if cell != *before {
                    settled.push((batch.rows[i / columns], i % columns, cell));
                }
            }
        }
        settled
    }

    /// **The overview as the view from orbit reads it while the planet
    /// forms**: `order`'s rows `batch` at a time, each batch handed to
    /// `take` as it is read, on `threads()` threads (nought for one a core,
    /// asked afresh every batch), until `take` answers `false` -- the screen
    /// is gone -- or every row is read. Answers whether every row was.
    ///
    /// **The planet's great rivers are built beside it, on a thread of their
    /// own, and the rows do not wait for them.** A sea cell asks whether it
    /// is a delta (`biome_from` -> `in_delta`), which needs the whole river
    /// network, and the first sea cell of the first row used to build it:
    /// measured on the Earth-sized globe, seed 4242, the first batch took
    /// 4.4 s and every later one 70-100 ms -- the coarse planet, a sixteenth
    /// of the rows, waited four seconds on rivers it cannot even show. Now
    /// a batch read while the rivers are building has its delta questions
    /// put off (`WorldGen::putting_off_deltas`), and settled once the rivers
    /// are there (`Forming::Settled`): one look at the network clears a
    /// batch none of whose cells is in a delta, and the few batches that
    /// have one are read again, so **the finished overview is the one the
    /// menu read before, cell for cell**
    /// (`the_overview_formed_before_its_rivers_ends_as_the_overview_read_with_them`).
    /// The rivers built here are the process's (`trunks::shared_drainage`):
    /// a server laying a world on the same unlaid planet takes them, or
    /// waits on this build rather than starting its own.
    ///
    /// Rejected: **only starting the rivers early**, with the creation
    /// screen. The rows start with the screen too, so there was no idle time
    /// to start them in: the first sea cell would still have waited on them.
    /// And **drawing the coarse pass without deltas and re-reading every sea
    /// cell after**: two thirds of the cells are sea, and every one of them
    /// asks; read again whole they would have cost the overview most of
    /// itself a second time, where one look at the network settles all but
    /// the batches with a delta in them.
    pub fn planet_overview_forming(
        &self,
        columns: usize,
        rows: usize,
        (order, batch): (&[usize], usize),
        threads: impl Fn() -> usize,
        mut take: impl FnMut(Forming) -> bool,
    ) -> bool {
        if self.lap().is_none() {
            return false;
        }
        // Only a planet of the `Catchments` edition has a network a delta
        // is read off; every other one answers "no delta" without it.
        let rivers = self.catchments().then(|| {
            let gen = self.clone();
            std::thread::Builder::new()
                .name("planet rivers".into())
                .spawn(move || gen.lay_rivers())
                .expect("a thread for the planet's rivers")
        });
        let mut put_off = Vec::new();
        for rows_now in order.chunks(batch.max(1)) {
            let built = rivers.as_ref().is_none_or(std::thread::JoinHandle::is_finished);
            if built && !put_off.is_empty() {
                let settled = self.settled_overview(columns, rows, std::mem::take(&mut put_off));
                if !settled.is_empty() && !take(Forming::Settled(settled)) {
                    return false;
                }
            }
            let threads = threads();
            let cells = if built {
                self.planet_overview_rows_on(columns, rows, rows_now, threads)
            } else {
                self.put_off_rows(columns, rows, rows_now, threads).map(|(cells, batch)| {
                    put_off.push(batch);
                    cells
                })
            };
            let Some(cells) = cells else {
                return false;
            };
            if !take(Forming::Rows(rows_now.to_vec(), cells)) {
                return false;
            }
        }
        if let Some(rivers) = rivers {
            let _ = rivers.join();
        }
        let settled = self.settled_overview(columns, rows, put_off);
        settled.is_empty() || take(Forming::Settled(settled))
    }

    /// **The great rivers' field at some rows of the overview's grid**, in
    /// the order asked, as `planet_overview_rows` asks them: per grid point
    /// the field whose zero lines are the great rivers (`river_field` of
    /// the widest order, -1 .. 1), so a chart can trace them where they
    /// run. `None` for a world that is not a planet, **and for a planet
    /// whose great rivers lie closer together than the grid can draw** --
    /// fewer than six cells between two of them, which is every planet
    /// larger than the medium one at the orbit's grid: sampled that
    /// coarsely the field's zero lines are not the rivers but noise, and a
    /// chart of noise would be a promise of water the player would not
    /// find. The river is cut only where the land is low enough
    /// (`RiverOrder::fades`); `river_lowland` says how low, for the caller
    /// to hold its lines to it.
    pub fn planet_great_river_rows(&self, columns: usize, rows: usize, which: &[usize]) -> Option<Vec<f32>> {
        let lap = self.lap()?;
        // **A planet of the `Catchments` edition has no field to trace**: its
        // great rivers are a graph's links (`trunks`), and a field read off
        // them would be a promise of lines the chart cannot keep. No lines,
        // as for a planet whose waves are too close to draw.
        if self.catchments() {
            return None;
        }
        let (columns, rows) = (columns.max(1), rows.max(1));
        let order = self.river_orders().first()?;
        let blocks_per_cell = f64::from(lap.circumference()) / columns as f64;
        let between = 0.5 / lap.frequency(order.frequency) / blocks_per_cell;
        if between < 6.0 {
            return None;
        }
        let mut out = Vec::with_capacity(columns * which.len());
        for &row in which {
            let latitude = 90.0 - (row.min(rows - 1) as f64 + 0.5) * 180.0 / rows as f64;
            for column in 0..columns {
                let longitude = -180.0 + (column as f64 + 0.5) * 360.0 / columns as f64;
                let (px, pz) = planet_column(lap, latitude, longitude);
                out.push(self.river_field(order, f64::from(px), f64::from(pz)) as f32);
            }
        }
        Some(out)
    }

    /// The height over the sea, in blocks, above which the great river is
    /// not cut at all: the top of its order's fade (`RiverOrder::fades`).
    pub fn river_lowland(&self) -> i32 {
        self.river_orders().first().map_or(0, |order| order.fades.0.round() as i32)
    }

    /// One cell of the overview. See `planet_overview`.
    fn overview_cell(&self, lap: Lap, latitude: f64, longitude: f64) -> PlanetCell {
        let (px, pz) = self.column_at(lap, latitude, longitude);
        let normalise = |v: f64| (((v + 1.0) * 0.5).clamp(0.0, 1.0)) as f32;
        let (height, temperature, rainfall) = self.with_exact_slow(px, pz, || {
            let (ground, _) = self.land_before_rivers(px, pz);
            self.province_only(|| (ground.round() as i32, self.temperature(px, pz), self.humidity(px, pz)))
        });
        let height = height.clamp(super::MIN_HEIGHT, super::MAX_HEIGHT);
        let biome = self.with_exact_slow(px, pz, || self.province_only(|| self.biome_from(px, pz, height)));
        PlanetCell {
            latitude: latitude as f32,
            longitude: longitude as f32,
            height,
            land: height > super::SEA_LEVEL,
            biome,
            temperature: normalise(temperature),
            rainfall: normalise(rainfall),
            rocky: biome == super::Biome::Beach && self.with_exact_slow(px, pz, || self.rockiness(px, pz)) > 0.5,
        }
    }

    /// The world column at a latitude and longitude of this planet, or
    /// `None` for a world that is not one. The inverse of `coordinates_of`.
    ///
    /// On a globe, the column the chunks draw that longitude at
    /// (`drawn_column_of_longitude`), which asks for the seam: the copy
    /// nearest home is another longitude past the cut.
    pub fn world_column_at(&self, latitude: f64, longitude: f64) -> Option<(i32, i32)> {
        let lap = self.lap()?;
        let (px, pz) = self.column_at(lap, latitude, longitude);
        let px = if self.globe() {
            self.drawn_column_of_longitude((longitude + 180.0) / 360.0, pz).floor() as i32
        } else {
            px
        };
        Some(self.wrap_off_planet(px, pz))
    }

    /// Where on this planet a world column is: degrees north and degrees
    /// east of the prime meridian, the date line at ±180. `None` for a
    /// world that is not a planet.
    pub fn coordinates_of(&self, gx: i32, gz: i32) -> Option<(f64, f64)> {
        let lap = self.lap()?;
        let (px, pz) = self.on_planet(gx, gz);
        let longitude = if self.globe() {
            self.longitude_lap(f64::from(px), pz) * 360.0 - 180.0
        } else {
            f64::from(lap.wrap(px)) / f64::from(lap.circumference()) * 360.0 - 180.0
        };
        Some((self.degrees_north(pz), longitude))
    }

    /// `planet_column` for this world: on a globe, the column of the row's
    /// ring that `longitude_lap` puts at that longitude, nearest the landing
    /// meridian -- so the overview of a globe is a map of the ball, every
    /// cell where the sphere has it.
    pub(super) fn column_at(&self, lap: Lap, latitude: f64, longitude: f64) -> (i32, i32) {
        let (px, pz) = planet_column(lap, latitude, longitude);
        if !self.globe() {
            return (px, pz);
        }
        (self.column_of_longitude((longitude + 180.0) / 360.0, pz).floor() as i32, pz)
    }

    /// The column of a globe's row `pz` at a longitude given in laps east of
    /// the date line: the inverse of `longitude_lap`, the copy nearest the
    /// landing meridian.
    pub(super) fn column_of_longitude(&self, longitude_lap: f64, pz: i32) -> f64 {
        let origin = f64::from(self.planet_origin.0);
        let east = (longitude_lap - self.home_longitude() + 0.5).rem_euclid(1.0) - 0.5;
        origin + east * self.parallel_of(pz)
    }

    /// A planet column back in this world's coordinates, taken round the lap
    /// into the range the server keeps positions in (`wrap_world_x`).
    pub(super) fn wrap_off_planet(&self, px: i32, pz: i32) -> (i32, i32) {
        let (x, z) = self.off_planet(px, pz);
        (self.wrap_world_block_x(x, z), z)
    }
}

#[cfg(test)]
pub(super) fn planet_column_for_tests(lap: Lap, latitude: f64, longitude: f64) -> (i32, i32) {
    planet_column(lap, latitude, longitude)
}

/// The planet z of the equator: the planet's row zero is at
/// `PLANET_ORIGIN_DEGREES`, so the equator lies that many degrees south.
pub(super) fn equator_row(lap: Lap) -> i32 {
    (-f64::from(super::PLANET_ORIGIN_DEGREES) * lap.blocks_per_degree()).round() as i32
}

/// The planet column at a latitude and longitude: x from the date line,
/// z from the planet's own row zero (`PLANET_ORIGIN_DEGREES`).
fn planet_column(lap: Lap, latitude: f64, longitude: f64) -> (i32, i32) {
    let x = ((longitude + 180.0) / 360.0 * f64::from(lap.circumference())).floor() as i32;
    let z = ((latitude - f64::from(super::PLANET_ORIGIN_DEGREES)) * lap.blocks_per_degree()).round() as i32;
    (lap.wrap(x), z)
}

use super::smoothstep;
