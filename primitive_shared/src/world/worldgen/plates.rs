//! A planet's continents: one supercontinent, rifted and drifted apart.
//!
//! ## What was asked
//!
//! "Сделай сами материки реалистичнее, сейчас это просто каша. На Земле они
//! подходят друг к другу и имеют формы не слишком круглые и не слишком
//! рваные." Seen from orbit, the planet's land was the zero line of a
//! six-octave noise field: blobs the same in every direction, ragged at every
//! scale down to the overview's own pixel, and a sea full of specks.
//!
//! ## What a continent is
//!
//! The Earth's continents are the pieces of one: Pangaea broke along rifts,
//! and the pieces drifted apart -- which is why the bulge of Brazil fits the
//! Bight of Benin, and why the coasts either side of the Atlantic are long,
//! smooth and quiet. The edge a piece drifts *toward* is where it rides over
//! an ocean plate, and that edge is a cordillera with a deep trench off it:
//! the Andes, the Rockies. Where two pieces drifted into each other the
//! ground between them buckled into the highest ranges there are: the
//! Himalaya.
//!
//! So that is what is drawn, once per world, from the seed (`Layout`):
//!
//! * **The supercontinent**: an ellipse a planet across, its outline moved by
//!   a fractal noise whose octaves fall off at a fixed ratio
//!   (`OUTLINE_PERSISTENCE`) -- big peninsulas and gulfs at the scale of the
//!   whole, finer and finer bays below them, which is what gives a real
//!   coastline its dimension of a little over one.
//! * **The rifts**: the supercontinent split into `pieces` by the cells of a
//!   handful of seeds, the cell walls warped by a fractal field so a rift is
//!   a winding line. **The warp is the same field for every piece** -- it is
//!   read in the supercontinent's own coordinates -- so the two coasts of
//!   one rift are one line, and they fit. In the `Catchments` edition each
//!   coast of a rift then gets the outline's finer octaves of its own
//!   (`RIFT_FRINGE_FROM`): the fit holds at the scale of a continent, and
//!   below it a rift coast is as ragged as the outer one.
//! * **The drift**: each piece moved out from the supercontinent's middle by
//!   its own factor, more east and west than north and south (the planet is
//!   a lap round and only half a lap from pole to pole). The pieces near the
//!   middle hardly move and stay joined -- a Eurasia of two or three -- and
//!   the far ones cross oceans; a piece that drifts faster than its
//!   neighbour runs into it, and that is a collision.
//!
//! What a column of the planet reads is the largest of every piece's own
//! signed distance to its coast -- positive inland, negative out to sea --
//! which is the basin field every other line of the generator already reads
//! (`SLOW_BASIN`): the coast, the shelf, the abyss, the rain off the sea, the
//! dunes and the spawn all see a continent the way they saw the old one.
//! **On the slow lattice only**: a lattice point asks every piece, a few
//! dozen samples of noise, and a chunk reads it between points.
//!
//! The ranges it gives the province (`highland`): a cordillera along the
//! edge of each piece that faces its own drift, and a suture range where two
//! pieces overlap. The old belts stay as the worn ranges of the interiors.
//!
//! ## On a globe
//!
//! A planet of the `Globe` edition (`planet`, "The globe") draws the same
//! layout on the ball, not on the lap's flat coordinates:
//!
//! * **The supercontinent is a cap of the sphere**: its flat coordinates are
//!   read as an azimuthal equidistant chart about its middle (`Ball`), so a
//!   point a fraction of the lap from the middle is that fraction of a great
//!   circle from it, in its own bearing. The outline, the warp and the rift
//!   walls are the flat ones, read through the chart: **one field for every
//!   piece still**, so the two coasts of a rift are still one line and still
//!   fit, and the walls are the cells' walls measured along the ball near
//!   the middle -- a spherical Voronoi where the pieces are, which is the
//!   only place it is read.
//! * **The drift is a rotation about each piece's Euler pole**: the one that
//!   carries its seed along a great circle to where the flat drift put it
//!   (`BallPiece::drift`), and the piece's own turn a rotation about its
//!   seed. A piece is moved whole, so nothing in it stretches as it goes
//!   poleward, and a piece that drifts past a pole comes down the other side
//!   rather than off the edge of a chart.
//! * **The chart is shortened on the ball** (`BALL_REACH`), so the
//!   supercontinent is the cylinder's share of the smaller planet and its
//!   pieces do not drift round into each other behind its antipode.
//!
//! Rejected: **a spherical Voronoi of its own** (the seeds as points of the
//! ball, the walls great circles). The cells would be right far from the
//! middle, where no piece is, and the warp that makes a rift wind would have
//! to be a field on the ball read at a point the rift does not move with --
//! the two coasts would no longer be one line once the pieces turned.
//!
//! ## Rejected
//!
//! * **A Voronoi of plates with land thresholded on top**: the plates' edges
//!   are where the mountains are, but the land is still a noise field's zero
//!   line, and two coasts that face each other fit only by accident. Fitting
//!   coasts need the land itself to be cut, which is what the rift does.
//! * **Simulated tectonics** -- plates moving, colliding, eroding over time
//!   steps. It is the model, and it is a whole planet's state stepped
//!   through millions of years before the first chunk; a column of this
//!   generator has to be answerable from the seed alone in microseconds.
//! * **Fewer octaves on the old basin**: smoother, and still blobs that fit
//!   nothing -- the problem was the shape's origin, not its detail.

use noise::NoiseFn;

use super::{smoothstep, WorldGen};

/// The supercontinent's half axes, east-west and north-south, as fractions
/// of the lap: about three tenths of the planet's surface before the outline
/// is moved, which is the Earth's share of land.
const PANGAEA: (f64, f64) = (0.3, 0.17);

/// How far the outline moves, as a fraction of the lap, at its first octave,
/// how fast the octaves fall off, how many there are, and the first's
/// wavelength. **Persistence 0.7 over seven octaves**: at 0.55 over six the
/// box-count read 1.06 off the overview's coast -- a smooth blob -- and the
/// Earth's coasts read 1.2 to 1.3.
const OUTLINE_REACH: f64 = 0.055;
const OUTLINE_PERSISTENCE: f64 = 0.7;
const OUTLINE_OCTAVES: u32 = 7;
const OUTLINE_WAVELENGTH: f64 = 0.2;

/// How far the rifts wind, as a fraction of the lap, over what wavelength,
/// and how fast the warp's octaves fall off: a rift swings in bends of
/// thousands of kilometres with smaller ones on them, never a straight cut.
/// **At three hundredths over an eighth of the lap** the rifts were long
/// straight channels, several of them parallel -- a cracked tile, not a
/// continent that came apart.
const RIFT_WARP: f64 = 0.06;
const RIFT_WAVELENGTH: f64 = 0.3;
const RIFT_PERSISTENCE: f64 = 0.65;
/// How far a piece turns as it drifts, radians either way: the two coasts of
/// one rift still fit, and no longer lie parallel across their ocean.
const TURN: f64 = 0.3;
/// How wide the sea a rift opens is before any drift, as a fraction of the
/// lap: two pieces that hardly moved are still two, with a strait between.
const RIFT_GAP: f64 = 0.002;

/// **The rift coasts' own fine octaves**, in the `Catchments` edition: the
/// outline's octaves from this one down (`OUTLINE_OCTAVES`), at the
/// outline's own reach and persistence, read for each piece apart.
///
/// The owner, of the overview: "в обводке все гладкое". The outer coast of
/// the supercontinent had bays, headlands and islets at every scale down to
/// the outline's last octave, and the coast of every rift -- most of the
/// coast of a continent that drifted -- was a smooth arc: the rifts were
/// warped by one shared field (which is what makes the two coasts of one
/// rift fit), and the shared field stops at a fiftieth of the lap, far
/// above where a coast gets ragged. From the fourth octave down -- a
/// wavelength of an eightieth of the lap, under the shared warp's finest --
/// the two coasts of a rift are drawn apart, each with its own bays and
/// islets: they still fit as Africa fits Brazil, and no longer as the two
/// halves of a broken tile.
///
/// Rejected:
/// * **The fine octaves added to the shared warp.** Both coasts would get the
///   same bays -- a bay on one shore is a headland that fills it on the other
///   -- which is a crack, not a coast.
/// * **A fringe that only ever takes land away**, so that two coasts never
///   grow into each other: every rift coast would stand back by half the
///   fringe's reach, and the straits between pieces that hardly drifted --
///   the Eurasia of two or three pieces the module note promises -- would
///   open into seas. Instead the fringe is let in by how far the two pieces
///   drifted apart (`RIFT_FRINGE_OPEN`), so a strait stays a strait.
const RIFT_FRINGE_FROM: u32 = 4;

/// How far two pieces have to have drifted apart across their rift, as a
/// fraction of the lap, for its coasts to get the whole of their fringe:
/// none at the first number, all of it from the second. The fringe moves a
/// coast about a hundredth of the lap either way, so pieces less than that
/// apart would grow into each other and buckle a range where they touched
/// (`SUTURE`).
const RIFT_FRINGE_OPEN: (f64, f64) = (0.01, 0.04);

/// **How far along the ball a fraction of the lap in the chart reaches, on
/// a globe** (`Ball`): the supercontinent, its outline, its rifts and its
/// drift all shortened alike, so the pieces still fit and still part.
///
/// **Why not one**: the ball has 2/π of the cylinder's ground -- the
/// cylinder's high latitudes are as wide as its equator -- and `PANGAEA` is
/// fractions of the lap, so the same chart laid on the ball was a bigger
/// share of a smaller planet. Its ellipse is 6.3 steradians of chart, a cap
/// of 5.3 on the ball (the azimuthal chart overstates area away from its
/// middle) out of 4π: 42%, where the cylinder's land is 32% -- and the globe
/// measured 40% (step 2b). Shortened to 0.85, the cap is 4.0 steradians,
/// 32%.
///
/// **And the sutures**: a piece's drift reached 0.47 of the lap east or
/// west of the middle (0.85 of `PANGAEA`'s 0.3, times 1.85), 170 degrees
/// round the ball. Every great circle out of the middle meets every other
/// at its antipode, so pieces drifting apart east and west converged again
/// behind it and ran into each other, where on the cylinder's flat lap they
/// stayed their north-south distance apart: 3.5 times the cylinder's
/// sutures. At 0.85 the farthest drift is 145 degrees.
///
/// Rejected: **`PANGAEA` itself smaller on a globe.** It shrinks the
/// pieces and their drift, but not the outline's reach or the rifts'
/// fringe (`OUTLINE_REACH`, `RIFT_FRINGE_OPEN`), which are fractions of the
/// lap too: a smaller continent with the same ragged edge is more edge and
/// more islands, not the same continent on a smaller ball.
const BALL_REACH: f64 = 0.85;

/// How much each piece moves out from the middle: east-west between the
/// first two numbers, north-south between the last two.
const DRIFT_EAST: (f64, f64) = (1.25, 1.85);
const DRIFT_NORTH: (f64, f64) = (1.0, 1.6);

/// How a piece's signed distance becomes the basin field: a continent's
/// interior a twentieth of the lap from its coast reads as the old basin's
/// deep interior (`INTERIOR_SPAN`).
const BASIN_PER_LAP: f64 = 5.0;

/// The cordillera along a piece's leading edge: how far inland it stands,
/// as the piece's own distance to its coast in fractions of the lap, and
/// how squarely the coast has to face the drift.
const CORDILLERA: (f64, f64, f64, f64) = (0.0005, 0.002, 0.005, 0.009);
const LEADING: (f64, f64) = (0.0, 0.4);
/// How near two pieces have to come for the ground between them to buckle,
/// as the second piece's distance to its coast.
const SUTURE: (f64, f64) = (-0.004, 0.004);

/// One piece of the supercontinent: its rift seed, in the supercontinent's
/// coordinates (fractions of the lap from its middle), and where it drifted.
#[derive(Clone, Copy, Debug)]
struct Piece {
    seed: (f64, f64),
    offset: (f64, f64),
    /// How far it turned as it drifted, as a sine and a cosine.
    turn: (f64, f64),
    /// Which way it drifted, unit length.
    heading: (f64, f64),
}

/// The supercontinent and its pieces, for one world. A function of the
/// seed and the planet's size alone, and a few dozen hashes to make, so it
/// is made where it is asked rather than kept.
#[derive(Clone, Debug)]
pub(super) struct Layout {
    middle: (f64, f64),
    pieces: Vec<Piece>,
    /// The same layout on the ball, for a globe; `None` on a cylinder.
    ball: Option<Ball>,
}

/// A layout's chart on the ball (see the module note, "On a globe"): the
/// middle and its east and north, and each piece's drift and turn as
/// rotations.
#[derive(Clone, Debug)]
struct Ball {
    middle: [f64; 3],
    east: [f64; 3],
    north: [f64; 3],
    pieces: Vec<BallPiece>,
}

#[derive(Clone, Copy, Debug)]
struct BallPiece {
    /// The seed, a point of the ball.
    seed: [f64; 3],
    /// The Euler pole the piece drifted about, and the sine and cosine of
    /// how far.
    pole: [f64; 3],
    drift: (f64, f64),
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// `v` turned about the unit `axis` by the angle whose sine and cosine are
/// given (Rodrigues).
fn turned_about(v: [f64; 3], axis: [f64; 3], (sin, cos): (f64, f64)) -> [f64; 3] {
    let k = cross(axis, v);
    let along = dot(axis, v) * (1.0 - cos);
    std::array::from_fn(|i| v[i] * cos + k[i] * sin + axis[i] * along)
}

/// The point of the ball at a longitude and latitude, in radians.
pub(super) fn ball_point(longitude: f64, latitude: f64) -> [f64; 3] {
    let (sin_lat, cos_lat) = latitude.sin_cos();
    let (sin_lon, cos_lon) = longitude.sin_cos();
    [cos_lat * cos_lon, cos_lat * sin_lon, sin_lat]
}

impl Ball {
    fn new(middle: (f64, f64), pieces: &[Piece]) -> Ball {
        let longitude = middle.0 * std::f64::consts::TAU;
        let latitude = (middle.1 * 360.0 + f64::from(super::PLANET_ORIGIN_DEGREES)).to_radians();
        let (sin_lat, cos_lat) = latitude.sin_cos();
        let (sin_lon, cos_lon) = longitude.sin_cos();
        let mut ball = Ball {
            middle: ball_point(longitude, latitude),
            east: [-sin_lon, cos_lon, 0.0],
            north: [-sin_lat * cos_lon, -sin_lat * sin_lon, cos_lat],
            pieces: Vec::new(),
        };
        ball.pieces = pieces
            .iter()
            .map(|piece| {
                let seed = ball.unchart(piece.seed);
                let to = ball.unchart((piece.seed.0 + piece.offset.0, piece.seed.1 + piece.offset.1));
                let axis = cross(seed, to);
                let sin = dot(axis, axis).sqrt();
                let pole = if sin < 1e-12 { ball.north } else { axis.map(|a| a / sin) };
                BallPiece { seed, pole, drift: (sin, dot(seed, to)) }
            })
            .collect();
        ball
    }

    /// The point of the ball at chart coordinates, in fractions of the lap
    /// east and north of the middle along the great circle of that bearing,
    /// shortened by `BALL_REACH`.
    fn unchart(&self, (u, v): (f64, f64)) -> [f64; 3] {
        let reach = u.hypot(v);
        if reach < 1e-15 {
            return self.middle;
        }
        let (sin, cos) = (reach * std::f64::consts::TAU * BALL_REACH).sin_cos();
        std::array::from_fn(|i| self.middle[i] * cos + (self.east[i] * u + self.north[i] * v) / reach * sin)
    }

    /// The chart coordinates of a point of the ball: `unchart` turned round.
    fn chart(&self, p: [f64; 3]) -> (f64, f64) {
        let (e, n) = (dot(p, self.east), dot(p, self.north));
        let across = e.hypot(n);
        if across < 1e-15 {
            return (0.0, 0.0);
        }
        let reach = across.atan2(dot(p, self.middle)) / std::f64::consts::TAU / BALL_REACH;
        (e / across * reach, n / across * reach)
    }
}

/// What the continents say at a column: the basin field, and how much
/// cordillera and suture range stands there, 0 .. 1.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Continents {
    pub basin: f64,
    pub ranges: f64,
    /// How much of an active margin the column is in, 0 .. 1: the edge of a
    /// piece that faces its drift, from the trench off its coast to the
    /// inland foot of its cordillera -- where one plate goes down under
    /// another and the rock that comes up is lava. See `ACTIVE_MARGIN`.
    pub arc: f64,
    /// How much of a collision the column is in, 0 .. 1: the suture between
    /// two pieces that ran together, where the rock of both was buried and
    /// baked. The suture half of `ranges`, on its own.
    pub suture: f64,
}

/// The active margin, as a piece's own distance to its coast in fractions of
/// the lap: rising over the first two numbers from out at sea -- the trench
/// and the arc of islands over it -- and falling over the last two inland,
/// past the cordillera (`CORDILLERA`) to the plain behind it. Two to three
/// hundred kilometres of land on the Earth's lap, which is the width of the
/// Andes' volcanic country from the coast to the altiplano.
const ACTIVE_MARGIN: (f64, f64, f64, f64) = (-0.004, -0.001, 0.007, 0.011);

fn unit(seed: u32, a: i32, b: i32) -> f64 {
    f64::from(super::hash2(a, b, seed) % 1_000_000) / 1_000_000.0
}

/// A column as the plates read it: see `WorldGen::plate_point`.
#[derive(Clone, Copy)]
enum PlatePoint {
    Flat(f64, f64),
    Ball([f64; 3]),
}

/// A column in the supercontinent's coordinates as piece `i` sees it:
/// moved back by its drift and turned back about its own seed.
fn piece_chart(layout: &Layout, i: usize, at: PlatePoint) -> (f64, f64) {
    let piece = layout.pieces[i];
    match at {
        PlatePoint::Ball(p) => {
            // Back about its Euler pole, back about its seed, and read
            // through the chart (module note, "On a globe").
            let ball = layout.ball.as_ref().expect("a point of the ball is only asked of a globe's layout");
            let own = ball.pieces[i];
            let back = turned_about(p, own.pole, (-own.drift.0, own.drift.1));
            let back = turned_about(back, own.seed, (-piece.turn.0, piece.turn.1));
            ball.chart(back)
        }
        PlatePoint::Flat(pu, pv) => {
            // Round the lap to the copy nearest the middle...
            let du = (pu - piece.offset.0 - layout.middle.0 + 0.5).rem_euclid(1.0) - 0.5;
            let dv = pv - piece.offset.1 - layout.middle.1;
            // ...and turned back about its own seed.
            let (su, sv) = piece.seed;
            let (sin, cos) = piece.turn;
            (su + (du - su) * cos + (dv - sv) * sin, sv - (du - su) * sin + (dv - sv) * cos)
        }
    }
}

thread_local! {
    /// The last world's layout, so a lattice point does not roll the seeds
    /// again: the generator threads each make one world's chunks at a time.
    static LAYOUT: std::cell::RefCell<Option<(super::WorldKey, Layout)>> = const { std::cell::RefCell::new(None) };
}

impl WorldGen {
    /// The continents at a planet column of a world drawn with
    /// `ranges::reworked`, or `None` for every other world.
    pub(super) fn planet_continents(&self, gx: i32, gz: i32) -> Option<Continents> {
        if self.lap().is_none() || !super::ranges::reworked() {
            return None;
        }
        let key = self.key();
        LAYOUT.with(|kept| {
            let mut kept = kept.borrow_mut();
            if kept.as_ref().is_none_or(|(at, _)| *at != key) {
                *kept = Some((key, self.plate_layout()?));
            }
            kept.as_ref().map(|(_, layout)| self.continents(layout, gx, gz))
        })
    }

    /// The supercontinent and its pieces. See `Layout`.
    pub(super) fn plate_layout(&self) -> Option<Layout> {
        let lap = self.lap()?;
        let salt = self.seed.wrapping_add(0x9_1A7E);
        let pieces = match lap.size() {
            super::PlanetSize::Small => 5,
            super::PlanetSize::Medium => 6,
            super::PlanetSize::Large => 7,
            super::PlanetSize::Earth => 8,
        };
        // The supercontinent's middle: anywhere round the lap, within twenty
        // degrees of the equator, in fractions of the lap from the planet's
        // row zero (`PLANET_ORIGIN_DEGREES`).
        // **Off the equator, one way or the other**, so the pieces drifting
        // poleward reach the high latitudes and the ice has land to cover.
        let away = 8.0 + 18.0 * unit(salt, 1, 0);
        let latitude = if unit(salt, 1, 1) < 0.5 { away } else { -away };
        let middle = (unit(salt, 2, 0), (latitude - f64::from(super::PLANET_ORIGIN_DEGREES)) / 360.0);
        let (a, b) = PANGAEA;
        let mut seeds: Vec<(f64, f64)> = Vec::new();
        let spacing = 0.75 / f64::from(pieces).sqrt();
        for attempt in 0..400 {
            if seeds.len() == pieces as usize {
                break;
            }
            let (t, angle) = (unit(salt, 3, attempt), unit(salt, 4, attempt) * std::f64::consts::TAU);
            let (u, v) = (0.85 * t.sqrt() * angle.cos(), 0.85 * t.sqrt() * angle.sin());
            if seeds.iter().all(|&(su, sv)| ((su - u).powi(2) + (sv - v).powi(2)).sqrt() > spacing) {
                seeds.push((u, v));
            }
        }
        let pieces = seeds
            .iter()
            .enumerate()
            .map(|(i, &(u, v))| {
                let i = i as i32;
                let east = DRIFT_EAST.0 + (DRIFT_EAST.1 - DRIFT_EAST.0) * unit(salt, 5, i);
                let north = DRIFT_NORTH.0 + (DRIFT_NORTH.1 - DRIFT_NORTH.0) * unit(salt, 6, i);
                let seed = (u * a, v * b);
                let offset = (seed.0 * (east - 1.0), seed.1 * (north - 1.0));
                let length = offset.0.hypot(offset.1).max(1e-9);
                let turn = (TURN * (2.0 * unit(salt, 7, i) - 1.0)).sin_cos();
                Piece { seed, offset, turn, heading: (offset.0 / length, offset.1 / length) }
            })
            .collect::<Vec<Piece>>();
        let ball = self.globe().then(|| Ball::new(middle, &pieces));
        Some(Layout { middle, pieces, ball })
    }

    /// Where a planet column lies for the plates: its point of the ball on
    /// a globe, its place on the lap's flat coordinates -- longitude and
    /// row in fractions of the lap -- on a cylinder.
    fn plate_point(&self, gx: i32, gz: i32) -> PlatePoint {
        if self.globe() {
            let (longitude, latitude) = self.on_the_ball(gx, gz);
            return PlatePoint::Ball(ball_point(longitude, latitude));
        }
        let lap = f64::from(self.circumference().unwrap_or(1));
        PlatePoint::Flat(f64::from(gx).rem_euclid(lap) / lap, f64::from(gz) / lap)
    }

    /// The continents at a planet column. See the module note.
    pub(super) fn continents(&self, layout: &Layout, gx: i32, gz: i32) -> Continents {
        let at = self.plate_point(gx, gz);
        let (mut best, mut second, mut ranges, mut arc) = (f64::MIN, f64::MIN, 0.0f64, 0.0f64);
        for i in 0..layout.pieces.len() {
            let (du, dv) = piece_chart(layout, i, at);
            let (own, leading) = self.piece_distance(layout, i, du, dv);
            if own > best {
                second = best;
                best = own;
                // The cordillera of the piece that holds the column.
                let (a, b, c, d) = CORDILLERA;
                let band = smoothstep(a, b, own) * smoothstep(d, c, own);
                let facing = smoothstep(LEADING.0, LEADING.1, leading);
                ranges = band * facing;
                let (a, b, c, d) = ACTIVE_MARGIN;
                arc = smoothstep(a, b, own) * smoothstep(d, c, own) * facing;
            } else if own > second {
                second = own;
            }
        }
        // Two pieces at once: the ground between them buckles.
        let suture = if best > 0.0 { smoothstep(SUTURE.0, SUTURE.1, second) } else { 0.0 };
        ranges = ranges.max(suture);
        Continents { basin: best * BASIN_PER_LAP, ranges, arc, suture }
    }

    /// One piece's signed distance to its own coast at a point of the
    /// supercontinent, in fractions of the lap, and how squarely the coast
    /// nearest the point faces the piece's drift (-1 .. 1).
    fn piece_distance(&self, layout: &Layout, i: usize, du: f64, dv: f64) -> (f64, f64) {
        let piece = layout.pieces[i];
        // The outline: an ellipse moved by a fractal noise.
        let (a, b) = PANGAEA;
        let r = ((du / a).powi(2) + (dv / b).powi(2)).sqrt();
        let mut outline = (1.0 - r) * b;
        let (mut amplitude, mut wavelength) = (OUTLINE_REACH, OUTLINE_WAVELENGTH);
        for octave in 0..OUTLINE_OCTAVES {
            let shift = f64::from(octave) * 17.31;
            outline += amplitude * self.continent_noise.get([du / wavelength + shift, dv / wavelength - shift]);
            amplitude *= OUTLINE_PERSISTENCE;
            wavelength *= 0.5;
        }
        // The rifts: the walls of the seeds' cells, warped by a field read
        // in the supercontinent's own coordinates so both coasts of a rift
        // are one line.
        let (mut wu, mut wv) = (du, dv);
        let (mut amplitude, mut wavelength) = (RIFT_WARP, RIFT_WAVELENGTH);
        for octave in 0..5 {
            let shift = f64::from(octave) * 7.77 + 101.0;
            wu += amplitude * self.warp_noise.get([du / wavelength + shift, dv / wavelength]);
            wv += amplitude * self.warp_noise.get([du / wavelength, dv / wavelength - shift]);
            amplitude *= RIFT_PERSISTENCE;
            wavelength *= 0.5;
        }
        let own = piece.seed;
        let to_own = (wu - own.0).powi(2) + (wv - own.1).powi(2);
        let fringe = if self.catchments() { self.rift_fringe(i, du, dv) } else { 0.0 };
        let mut rift = f64::MAX;
        for (k, other) in layout.pieces.iter().enumerate() {
            if k == i {
                continue;
            }
            let (ou, ov) = other.seed;
            let apart = (ou - own.0).hypot(ov - own.1).max(1e-9);
            let to_other = (wu - ou).powi(2) + (wv - ov).powi(2);
            let wall = (to_other - to_own) / (2.0 * apart);
            // Each wall's own share of the fringe, by how far apart its two
            // pieces drifted: the drift along the line between their seeds.
            // A min over walls each continuous is continuous, so a coast
            // does not jump where the nearest wall changes.
            let wall = if fringe == 0.0 {
                wall
            } else {
                let (au, av) = ((own.0 - ou) / apart, (own.1 - ov) / apart);
                let drifted = (piece.offset.0 - other.offset.0) * au + (piece.offset.1 - other.offset.1) * av;
                wall - fringe * smoothstep(RIFT_FRINGE_OPEN.0, RIFT_FRINGE_OPEN.1, drifted)
            };
            rift = rift.min(wall);
        }
        // How squarely the coast faces the drift: the column's bearing from
        // the piece's own seed against the heading.
        let (ru, rv) = (du - own.0, dv - own.1);
        let reach = ru.hypot(rv).max(1e-9);
        let leading = (ru * piece.heading.0 + rv * piece.heading.1) / reach;
        (outline.min(rift - RIFT_GAP), leading)
    }

    /// One piece's own fine octaves for its rift coasts, in fractions of the
    /// lap: the outline's octaves from `RIFT_FRINGE_FROM` down, each shifted
    /// by the piece so no two pieces share a bay. See `RIFT_FRINGE_FROM`.
    fn rift_fringe(&self, piece: usize, du: f64, dv: f64) -> f64 {
        let own = 311.0 + 91.7 * piece as f64;
        let mut fringe = 0.0;
        for octave in RIFT_FRINGE_FROM..OUTLINE_OCTAVES {
            let amplitude = OUTLINE_REACH * OUTLINE_PERSISTENCE.powi(octave as i32);
            let wavelength = OUTLINE_WAVELENGTH * 0.5f64.powi(octave as i32);
            let shift = own + f64::from(octave) * 17.31;
            fringe += amplitude * self.continent_noise.get([du / wavelength + shift, dv / wavelength - shift]);
        }
        fringe
    }

    /// The basin at a planet column, and whether the coast that bounds the
    /// piece holding it there is a rift's rather than the outer outline's:
    /// what the tests measure the two kinds of coast apart by.
    #[cfg(test)]
    pub(super) fn coast_kind(&self, layout: &Layout, gx: i32, gz: i32) -> (f64, bool) {
        let at = self.plate_point(gx, gz);
        let mut best = (f64::MIN, false);
        for i in 0..layout.pieces.len() {
            let (du, dv) = piece_chart(layout, i, at);
            let (own, _) = self.piece_distance(layout, i, du, dv);
            if own > best.0 {
                // The outline alone at this point: the coast is a rift's
                // where the rift, not the outline, is what bounds the piece.
                let (a, b) = PANGAEA;
                let r = ((du / a).powi(2) + (dv / b).powi(2)).sqrt();
                let mut outline = (1.0 - r) * b;
                let (mut amplitude, mut wavelength) = (OUTLINE_REACH, OUTLINE_WAVELENGTH);
                for octave in 0..OUTLINE_OCTAVES {
                    let shift = f64::from(octave) * 17.31;
                    outline += amplitude * self.continent_noise.get([du / wavelength + shift, dv / wavelength - shift]);
                    amplitude *= OUTLINE_PERSISTENCE;
                    wavelength *= 0.5;
                }
                best = (own, outline > own + 1e-12);
            }
        }
        best
    }

}
