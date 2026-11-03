//! The ocean's circulation in the climate: warm water up the east coast of a
//! continent, cold water down its west coast, and the westerlies carrying
//! the warm water's mildness onto the west coasts of the middle latitudes.
//! What the `Catchments` edition of a planet adds to its temperature and its
//! rain (`Edition`); every older world keeps the climate it was made with.
//!
//! ## What was asked
//!
//! The owner's list of what is not real about the generation, item eight:
//! the climate knows the prevailing winds and the rain shadow of a range
//! (`planet::rain_shadow`), and nothing about the sea. On the Earth the
//! sea is half of why a coast is the coast it is. Lisbon and Washington lie
//! on one parallel; one is a dry summer under olive trees and the other a
//! wet heat under oaks. Bergen and the north of Labrador lie on one parallel
//! too; one grows a broadleaf wood and the other is tundra. The Atacama and
//! the Namib are deserts on the shore of an ocean, which no rule "rain comes
//! off the sea" can make.
//!
//! ## The model: a subtropical gyre in every wide ocean
//!
//! **Chosen: the wind-driven gyre, read off the land mask a row at a time.**
//! The trade winds and the westerlies (`planet::prevailing_wind`) turn the
//! water of every ocean wide enough to have room for it in a ring -- clockwise
//! in the north, the other way in the south -- and the Earth turning piles
//! the ring up against the *western* side of the ocean. So every wide ocean
//! has:
//!
//! * **A western boundary current**, warm, narrow and fast, running poleward
//!   along the ocean's western shore -- which is a continent's **east coast**
//!   (the Gulf Stream, the Kuroshio, the Brazil, the Agulhas, the East
//!   Australian). The coast is warm, and the onshore summer air off the warm
//!   water is wet: Florida, the south of China, Natal. Poleward of the gyre
//!   the same shore meets the subpolar gyre's cold return (the Labrador, the
//!   Oyashio), and the winter wind there blows off the continent: the east
//!   coasts of the forties and fifties are colder than their latitude.
//! * **An eastern boundary current**, cold, broad and slow, running toward
//!   the equator down the ocean's eastern shore -- a continent's **west
//!   coast** (the California, the Canary, the Humboldt, the Benguela). The
//!   wind along the shore drives the surface water off it and cold water
//!   wells up from below: the air over it is cooled from beneath, it is too
//!   stable to rain, and the coast is a fog desert -- the Atacama, the Namib,
//!   Baja.
//! * **The drift**: north of the gyre the warm water is carried across the
//!   ocean on the westerlies to its eastern side, and the same westerlies
//!   blow it ashore. The west coasts of the forties to the sixties are mild
//!   and wet a long way inland -- Europe to Poland, British Columbia to the
//!   Coast Mountains -- and the **range in the way stops it**: behind the
//!   Coast Mountains the winter is continental again. So the drift's share is
//!   taken off behind a range, by the same rain shadow that dries the country
//!   there.
//!
//! **How it is reckoned.** A grid of the planet in degrees of longitude and of
//! latitude (`CELL_DEGREES`), its rows built when first asked (`Row`): each
//! row samples the
//! plates' land mask at its cells' middles (`plates::Continents::basin`), and
//! each cell finds along its parallel the nearest coast with sea to the
//! east and with sea to the west, and how wide that sea is. A land cell with
//! a wide ocean to its east is on a western boundary; one with a wide ocean
//! to its west is on an eastern boundary; a sea cell is on whichever side of
//! its ocean it is near. The latitude of the row says what each boundary is
//! doing there (`WARM_UP_THE_EAST_COAST` and the tables under it), and each
//! effect falls off inland -- or out to sea -- over a reach of its own. A
//! column reads the grid between the four cells round it, on the slow lattice
//! (`scale::SLOW_SEA_WARMTH`), so a chunk pays nothing for it beyond the
//! lattice's own blend.
//!
//! **Degrees, not blocks and not shares of the lap**, and the latitude only
//! through `degrees_north`: the planet is to become a sphere
//! (`docs/world/sphere_plan.md`), whose parallels are shorter toward the
//! poles. A grid in degrees is the sphere's latitude-longitude lattice
//! already; what changes there is only how many blocks a degree of a
//! parallel is, which no number in this file says.
//!
//! What it costs: a row is `COLUMNS` readings of the plates, about a
//! millisecond in a release build, made once per thread for the world --
//! and a world's player crosses a row of the Earth's grid in a day's walk.
//!
//! ## Rejected
//!
//! * **Simulating the ocean** -- a shallow-water model of the basin driven
//!   by the wind field, the currents read off its stream function. It is
//!   the model, and it is a whole planet's state stepped to equilibrium
//!   before the first chunk; this generator answers a column from the seed
//!   in microseconds (`plates`' second rejection, for the same reason).
//! * **The basin field's gradient**: the continent's own signed distance,
//!   whose slope says which way the nearest coast is. It is free -- the basin
//!   is on the lattice already -- and it knows nothing of what is beyond the
//!   coast: a strait two hundred kilometres wide and the Pacific read the
//!   same, and a rift's narrow sea grew a Gulf Stream. The width of the
//!   ocean is the first thing a gyre needs, and only walking the parallel
//!   knows it.
//! * **A fixed coastal band by latitude** -- every west coast between fifteen
//!   and thirty degrees a desert a set width deep. It is what the drawing
//!   on a classroom wall says, and it puts a fog desert on the shore of a
//!   gulf, and none behind a coast that is ten kilometres of sand spit in
//!   front of a sea.
//!
//! **What it does not see.** A coast that runs east and west -- a continent's
//! south shore -- has its sea to the north or south, and a row's walk finds
//! no boundary there: such a shore keeps the climate of its latitude. The
//! Gulf of Mexico is the Earth's example, and it is warm for the gyre's
//! reason all the same; on this planet it would be warm only where the walk
//! along the parallel reaches the ocean to its east.

use std::cell::RefCell;

use super::{along_latitude, smoothstep, TileStore, WorldGen};

/// A cell of the grid, in degrees of longitude and of latitude, and how many
/// cells go round a parallel. A cell is a hundred and fifty-six kilometres of
/// the Earth's equator and two hundred and fifty-six blocks of the smallest
/// planet's.
///
/// **Two hundred and fifty-six round**, not five hundred and twelve: a drainage
/// region (`catchments`) is twenty kilometres of country whose nodes all
/// read the slow lattice exactly, and on the smallest planet that is eighty
/// rows of this grid. At five hundred and twelve it was a hundred and sixty
/// rows, a third of a second of plates for every region built. The narrowest
/// thing the grid draws, a cold current's coast, is still a cell and a half
/// deep on every planet.
const CELL_DEGREES: f64 = 360.0 / COLUMNS as f64;
const COLUMNS: i32 = 256;

/// How many rows a thread keeps: the whole of every meridian a region of the
/// smallest planet reaches into, twice over.
const ROWS_KEPT: usize = 256;

/// How wide a sea has to be, in degrees of longitude, before it turns a
/// gyre, and how wide before the gyre is whole: seven to twenty-two degrees,
/// eight hundred to two and a half thousand kilometres of the Earth's
/// equator. The North Atlantic is forty-five degrees, the Pacific a hundred
/// and forty; the Mediterranean, at its widest north and south, under seven.
/// A rift that has only just opened (`plates::RIFT_GAP`) is a strait, and a
/// strait has no boundary current.
const OCEAN_WIDTH: (f64, f64) = (7.2, 21.6);

/// How far each effect reaches from its coast, in degrees of longitude (the
/// Earth's kilometres at the equator in brackets): inland on a continent,
/// and out to sea.
///
/// * The cold current's chill and its fog desert hold to the shore
///   (2.2 degrees, 240 km): the Atacama is a strip between the sea and the Andes,
///   and the Namib a hundred and fifty kilometres deep.
/// * The warm current's heat and its wet summers reach further (4.3 and
///   5.4 degrees, 500-600 km): the humid south of China and the American south-east
///   are a country wide, not a shore.
/// * The cold east coast of the middle latitudes (2.9 degrees, 320 km): Labrador's
///   cold is the sea's and the winter wind's together.
/// * **The drift's mildness furthest** (14.4 degrees, 1 600 km): the westerlies carry
///   it, and Europe's broadleaf woods go a long way east before the winter
///   is continental. Its rain a little less far (9 degrees).
const REACH_COLD: f64 = 2.16;
const REACH_WARM: f64 = 4.32;
const REACH_SUMMER_RAIN: f64 = 5.4;
const REACH_CHILL: f64 = 2.88;
const REACH_DRIFT: f64 = 14.4;
const REACH_DRIFT_RAIN: f64 = 9.0;

/// What the western boundary current does to the temperature of the shore it
/// runs along, by latitude, in the units of the temperature field (a tenth
/// is about four and a half degrees Celsius of yearly mean, by the span
/// `WARMTH_BY_LATITUDE` lays between the equator and the pole).
///
/// **Warm through the gyre** (fifteen to forty degrees): the Gulf Stream
/// keeps Florida's winter mild and the Kuroshio Shanghai's, about four
/// degrees over the zonal mean. **Cold past it**, where the subpolar gyre's
/// return comes down the same shore and the winter wind blows off the
/// continent: Labrador and Okhotsk, about four under.
const WARM_UP_THE_EAST_COAST: [(f64, f64); 6] = [(0.0, 0.0), (12.0, 0.03), (18.0, 0.09), (36.0, 0.09), (43.0, 0.0), (90.0, 0.0)];
const CHILL_DOWN_THE_EAST_COAST: [(f64, f64); 5] = [(0.0, 0.0), (44.0, 0.0), (50.0, -0.09), (62.0, -0.09), (72.0, 0.0)];

/// What the western boundary current does to the rain of its shore: the
/// warm water's moist air and the summer monsoon off it, through the gyre's
/// latitudes. Nothing past it: the cold east coasts of the fifties are not
/// dry, and the latitude's rain belt already says what they are.
const RAIN_ON_THE_EAST_COAST: [(f64, f64); 5] = [(0.0, 0.04), (10.0, 0.14), (34.0, 0.14), (45.0, 0.0), (90.0, 0.0)];

/// What the eastern boundary current does to its shore: the upwelling's
/// chill, from the equator -- the cold tongue off Peru reaches it -- to the
/// gyre's poleward edge, and the fog desert, driest where the dry belt is.
///
/// **Three tenths of the humidity** is a forest province to a desert, and a
/// desert to the driest there is: the Atacama has places no rain has been
/// recorded in. The latitude's own dry belt (`planet::RAIN_BELTS`) already
/// dries the interior at these latitudes; this is what makes the *coast*
/// drier than the interior, which nothing else in the climate does.
const CHILL_DOWN_THE_WEST_COAST: [(f64, f64); 5] = [(0.0, -0.04), (8.0, -0.08), (30.0, -0.08), (40.0, 0.0), (90.0, 0.0)];
const FOG_DESERT: [(f64, f64); 5] = [(0.0, -0.10), (10.0, -0.30), (28.0, -0.30), (38.0, 0.0), (90.0, 0.0)];

/// What the drift does to the west coasts of the middle latitudes: mild and
/// wet, from where the gyre ends to where the polar easterlies begin.
///
/// **Twelve hundredths at the most**, about five and a half degrees: Bergen's
/// yearly mean is that over the zonal mean at sixty, and the freezing line
/// (`FREEZING`) moves from fifty-eight degrees to past sixty-four on a west
/// coast with the drift on it -- a birch and oak country where the latitude
/// alone says taiga, which is Norway's coast.
const MILD_WEST_COAST: [(f64, f64); 6] = [(0.0, 0.0), (40.0, 0.0), (47.0, 0.09), (62.0, 0.12), (72.0, 0.04), (80.0, 0.0)];
const RAIN_ON_THE_WEST_COAST: [(f64, f64); 5] = [(0.0, 0.0), (38.0, 0.0), (47.0, 0.08), (64.0, 0.08), (74.0, 0.0)];

/// One row of the grid: per cell, what the sea does to the climate there, in
/// four parts -- the warmth and the rain of the currents along the shore, and
/// the warmth and the rain the drift carries onshore, which a range takes off
/// behind it (`WorldGen::sea_climate`).
struct Row {
    cells: Box<[[f32; 4]]>,
}

thread_local! {
    static ROWS: RefCell<TileStore<Row>> = RefCell::new(TileStore::<Row>::new(ROWS_KEPT));
}

/// Where a cell stands to the oceans either side of it along its parallel:
/// how far, in degrees of longitude, to the shore of a wide ocean lying to the
/// east and to the west, and how wide that ocean is. `None` where the walk
/// finds no such shore -- a row of land or of sea all the way round.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Shore {
    pub distance: f64,
    pub width: f64,
}

/// Which shores a cell of a row has, east and west, from the row's land
/// mask. For a land cell the shore is the coast it is inland of; for a sea
/// cell it is the land on the far side of the water it is in -- the ocean's
/// western boundary for the shore to its west.
pub(super) fn shores(land: &[bool], i: usize) -> (Option<Shore>, Option<Shore>) {
    let n = land.len();
    let at = |k: isize| land[k.rem_euclid(n as isize) as usize];
    let here = land[i];
    let walk = |step: isize| -> Option<Shore> {
        // To the first cell that is not what this one is...
        let mut k = 1;
        while k < n as isize && at(i as isize + step * k) == here {
            k += 1;
        }
        if k >= n as isize {
            return None;
        }
        // ...and the width of the sea: past the coast for a land cell, the
        // whole run this one is in for a sea cell.
        let width = if here {
            let mut w = 0;
            while w < n as isize && !at(i as isize + step * (k + w)) {
                w += 1;
            }
            w
        } else {
            let mut back = 1;
            while back < n as isize && !at(i as isize - step * back) {
                back += 1;
            }
            k + back - 1
        };
        let cell = 360.0 / n as f64;
        (width < n as isize).then_some(Shore {
            distance: (k as f64 - 0.5) * cell,
            width: width as f64 * cell,
        })
    };
    (walk(1), walk(-1))
}

/// How much of an effect reaching `reach` a cell this far from its shore
/// has, across an ocean this wide.
fn felt(shore: Option<Shore>, reach: f64) -> f64 {
    shore.map_or(0.0, |s| smoothstep(reach, 0.0, s.distance) * smoothstep(OCEAN_WIDTH.0, OCEAN_WIDTH.1, s.width))
}

/// What the sea does to one cell at a latitude, in `Row`'s four parts, from
/// its shores. A land cell with the ocean to its east is on that ocean's
/// western boundary; a sea cell with the land to its west is too.
pub(super) fn sea_effect(land: bool, degrees: f64, (east, west): (Option<Shore>, Option<Shore>)) -> [f64; 4] {
    let (western_boundary, eastern_boundary) = if land { (east, west) } else { (west, east) };
    let at = |profile: &[(f64, f64)]| along_latitude(profile, degrees);
    let warmth = at(&WARM_UP_THE_EAST_COAST) * felt(western_boundary, REACH_WARM)
        + at(&CHILL_DOWN_THE_EAST_COAST) * felt(western_boundary, REACH_CHILL)
        + at(&CHILL_DOWN_THE_WEST_COAST) * felt(eastern_boundary, REACH_COLD);
    let wet = at(&RAIN_ON_THE_EAST_COAST) * felt(western_boundary, REACH_SUMMER_RAIN)
        + at(&FOG_DESERT) * felt(eastern_boundary, REACH_COLD);
    let drift = at(&MILD_WEST_COAST) * felt(eastern_boundary, REACH_DRIFT);
    let drift_wet = at(&RAIN_ON_THE_WEST_COAST) * felt(eastern_boundary, REACH_DRIFT_RAIN);
    [warmth, drift, wet, drift_wet]
}

impl WorldGen {
    /// What the sea does to a planet column's climate: how much warmer and
    /// how much wetter it is for the currents, in the units of the
    /// temperature and the humidity. `shadow` is the column's rain shadow
    /// (`planet::rain_shadow`), whose lee takes the drift off. Nought on
    /// every world but a planet of the `Catchments` edition.
    pub(super) fn sea_climate(&self, gx: i32, gz: i32, shadow: f64) -> (f64, f64) {
        let Some(lap) = self.lap().filter(|_| self.catchments()) else {
            return (0.0, 0.0);
        };
        // The column in degrees, east of the lap's start and north of the
        // south pole.
        // On a globe, the column's longitude: the gyres' grid is in degrees
        // (`CELL_DEGREES`) and a ring's column is not one.
        let east = if self.globe() {
            self.longitude_lap(f64::from(gx), gz) * 360.0
        } else {
            f64::from(lap.wrap(gx)) / lap.blocks_per_degree()
        };
        let north = self.degrees_north(gz) + 90.0;
        let (fx, fz) = (east / CELL_DEGREES - 0.5, north / CELL_DEGREES - 0.5);
        let (i, r) = (fx.floor() as i32, fz.floor() as i32);
        let (tx, tz) = (fx - fx.floor(), fz - fz.floor());
        let mut sum = [0.0f64; 4];
        ROWS.with(|rows| {
            let mut rows = rows.borrow_mut();
            for (dz, wz) in [(0, 1.0 - tz), (1, tz)] {
                let row = rows.get_or_insert((self.key(), r + dz, 0), || self.sea_row(r + dz));
                for (dx, wx) in [(0, 1.0 - tx), (1, tx)] {
                    let cell = row.cells[(i + dx).rem_euclid(COLUMNS) as usize];
                    for (s, c) in sum.iter_mut().zip(cell) {
                        *s += wz * wx * f64::from(c);
                    }
                }
            }
        });
        // **Behind a range the drift is gone**: the lee that dries the
        // country (`planet::rain_shadow`) is the range the westerlies' mild
        // air did not get over.
        let open = 1.0 - smoothstep(0.05, 0.3, shadow);
        (sum[0] + sum[1] * open, sum[2] + sum[3] * open)
    }

    /// One row of the grid, from the plates. See the module note.
    fn sea_row(&self, row: i32) -> Row {
        let (land, degrees, _) = self.sea_row_land(row);
        // **On a globe a degree of longitude is a degree of the equator times
        // the cosine of the latitude**, and every width and reach here was
        // given in degrees of the equator (`OCEAN_WIDTH`, `REACH_WARM`...):
        // on the cylinder the two are one, on the ball a sea forty degrees
        // of longitude wide at sixty north is twenty degrees of ocean, too
        // narrow for the gyre a sea of forty would turn at the equator.
        // So the shores' distances and widths are taken in degrees of the
        // equator, which is a row of cells as many as its parallel is long
        // without changing the grid. Rejected: **rows of fewer cells
        // toward the poles** (columns as the cosine), which is the same
        // measure at a coarser resolution, and every reading between two
        // rows would have had to find its cell in two grids of two sizes.
        let along = if self.globe() { degrees.to_radians().cos() } else { 1.0 };
        let on_the_ball = |shore: Option<Shore>| shore.map(|s| Shore { distance: s.distance * along, width: s.width * along });
        let cells = (0..COLUMNS as usize)
            .map(|i| {
                let (east, west) = shores(&land, i);
                let shores = if self.globe() { (on_the_ball(east), on_the_ball(west)) } else { (east, west) };
                sea_effect(land[i], degrees, shores).map(|v| v as f32)
            })
            .collect();
        Row { cells }
    }

    /// A row of the grid's land mask, its latitude, and the planet row its
    /// cells' middles lie on: row nought is the band north of the south pole.
    pub(super) fn sea_row_land(&self, row: i32) -> (Vec<bool>, f64, i32) {
        let degrees = (f64::from(row) + 0.5) * CELL_DEGREES - 90.0;
        let z = self.planet_row_at(degrees);
        // On a globe the cell's middle is a longitude, and its column is
        // the row's ring's (`planet::column_of_longitude`), not a column of
        // the equator's lap.
        let column = |i: i32| {
            if self.globe() {
                self.column_of_longitude((f64::from(i) + 0.5) * CELL_DEGREES / 360.0, z).round() as i32
            } else {
                self.sea_cell_x(i)
            }
        };
        let land = (0..COLUMNS).map(|i| self.planet_continents(column(i), z).is_some_and(|c| c.basin > 0.0)).collect();
        (land, self.degrees_north(z), z)
    }

    /// The planet column at the middle of a cell of the grid, east of the
    /// lap's start.
    pub(super) fn sea_cell_x(&self, i: i32) -> i32 {
        let per_degree = self.lap().map_or(1.0, |lap| lap.blocks_per_degree());
        ((f64::from(i) + 0.5) * CELL_DEGREES * per_degree).round() as i32
    }

    /// The planet row at a latitude: `degrees_north` turned round.
    fn planet_row_at(&self, degrees: f64) -> i32 {
        let per_degree = self.lap().map_or(1.0, |lap| lap.blocks_per_degree());
        ((degrees - f64::from(super::PLANET_ORIGIN_DEGREES)) * per_degree).round() as i32
    }
}

#[cfg(test)]
#[path = "gyres_tests.rs"]
pub(super) mod tests;
