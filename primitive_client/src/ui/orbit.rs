//! The view from orbit: a new world's planet, turned with a finger, and
//! the place on it where the player lands.
//!
//! ## A ball, on a grid
//!
//! **A planet of the `Globe` edition is a ball** (`docs/world/sphere_plan.md`,
//! option (a)): each chunk row is a ring as long as its parallel, so the
//! seventieth parallel is a third of the equator's walk, and the overview
//! of such a planet is read on the sphere -- every cell at the latitude and
//! longitude where the ball has that ground (`WorldGen::column_at`). Wrapped
//! on the sphere drawn here, that overview is **the planet as it is, in
//! true areas**: the ice is as small from orbit as it is to walk, and a
//! continent is where it lies on the ball, not where a flat grid would put
//! it. The seam -- the one cut where the rows of the ring meet out of step
//! -- is under open sea by construction (`worldgen::seam`), so the globe
//! shows no line there: water drawn either side of it is the same water.
//!
//! What a tap picks is a latitude and a longitude, and the world column a
//! landing is laid at is the generator's for that place
//! (`WorldGen::world_column_at`): on a globe the column of the row's own
//! ring at that longitude, which is the ground the cell was read from.
//! `the_orbit_globe_picks_the_column_it_draws` holds the two together.
//!
//! The older editions are cylinders: x closes round the equator's lap in
//! every row, and their overview is an equirectangular map of that. **The
//! same sphere draws them**, and what it gets wrong there is *area near
//! the poles*: such a world is as wide at 80 degrees as at the equator,
//! and the globe draws that band small. So their ice looks narrower from
//! orbit than it is to walk -- the forgiving direction to be wrong in, and
//! the panel's walking time from the equator is computed from the world,
//! not from the picture. On a globe the picture is no longer wrong at all.
//!
//! Three ways to show a cylinder were weighed, before there were balls,
//! and the reasons stand for the planet that is one:
//!
//! * **A cylinder**, the old worlds' true shape. It reads as a tin can: the
//!   poles are two flat lids, and the polar ice -- the edge of the world,
//!   which is the thing a player most needs to understand is *far away* --
//!   becomes a rim on the screen's edge. Nobody has ever looked at a planet
//!   and seen that.
//! * **The flat map.** Honest, readable, and not what was asked for: the
//!   owner wants the moment of looking down at a world from orbit, and a
//!   map is a screen of the menu, not a place.
//! * **A sphere, wrapped with the map** -- chosen. What a player chooses
//!   here is a latitude and a longitude, and the sphere keeps both exactly:
//!   every point of the globe is one point of the map and back
//!   (`project` and `pick` are inverses, and a test says so), and the
//!   equator, the tropics and the poles are where a player who has seen
//!   the Earth looks for them.
//!
//! ## Drawn as pixels, on the processor
//!
//! The globe is a grid of square cells over its disc, each one a ray from
//! the eye to the sphere, coloured by the overview cell it lands on, lit,
//! and run-merged along its row into one quad per run of one colour
//! (`map_screen` does the same with the land). Two things were refused:
//! a textured sphere through a new pipeline -- a new shader over the UI's
//! own and a new texture to keep in step with `AtlasSplit` on a phone,
//! for one screen of the menu -- and a tessellated mesh with one quad per
//! map cell, which is thirty thousand quads at the overview's resolution
//! whether the globe is a thumbnail or the whole screen. A grid of cells
//! costs what the screen costs, is drawn by the snapshot harness without
//! a graphics card, and is pixel art, which is what the rest of this game
//! looks like. The hit test is the same arithmetic as the drawing, run
//! backwards, so a tap lands where the land is drawn.
//!
//! ## The planet forming
//!
//! The overview takes seconds on a phone. Its rows are asked for coarse
//! first (`reveal_order`: every sixteenth row, then every eighth, ...), and
//! what has been read is drawn as a **mosaic of square blocks**, each as
//! wide as the rows it stands for are tall (`Orbit::redraw`): a planet at a
//! sixteenth of its resolution, sharpening into coasts as the rows between
//! arrive, under clouds that are thicker where the picture is coarser and
//! clear as it sharpens. The same picture, done, is what the world's
//! loading screen shows.
//!
//! It was drawn the other way first, and the owner called it "a brown
//! ball, then a mess". Each row not yet read was the *nearest read row*,
//! cell for cell: one row of a fine map stretched sixteen rows tall, so
//! every coast that crossed it at a slant became a comb of vertical bars
//! and every lone peak a white line down the globe -- the forming read as
//! a picture tearing, not a planet coming together. And before the first
//! rows came the whole globe was `UNFORMED`, a mauve-black that the air
//! and the clouds over it turned into a brown ball, which on a phone is
//! what a player looked at for the first seconds. A block keeps the read
//! row's colours but not its fine detail across, so the coarse planet is
//! as coarse one way as the other; and the planet before it is read is an
//! ocean under cloud, which is what a world with nothing on it yet would
//! look like from orbit.
//!
//! ## Four ways to draw the same planet
//!
//! The owner found the pixel globe "a little strange" and asked for three
//! others to choose from, one of them the honeycomb RimWorld picks a
//! landing on. They are `PlanetStyle`, a setting (`planet_style`) and an
//! environment switch (`PRIMITIVE_PLANET_STYLE=0|1|2|3`) so each can be
//! photographed without a menu:
//!
//! * **Pixels** -- what is described above, and the default until the
//!   owner chose the chart.
//! * **A smooth globe** (`smooth`): the same overview, sampled between its
//!   cells and laid on a mesh whose colours the card blends across each
//!   triangle, lit by a sun with a soft terminator, a sky round the rim and
//!   a glint on the water.
//! * **Hexagons** (`hex`): a geodesic grid of a thousand cells, each one
//!   biome, picked whole -- the choice is a country, not a pixel.
//! * **An old chart** (`chart`): parchment, washes for the lands, the coasts
//!   in ink and the seas hatched along the parallels -- **the default**, the
//!   one the owner chose, and so the one with marks for its country and
//!   names placed so that none crosses a line (`chart`, `names`).
//!
//! **No new pipeline for any of them.** Every one is triangles through the
//! interface's own pass, flat (`UNTEXTURED`) with a colour at each corner:
//! `hotbar.wgsl` interpolates the tint, so a smooth globe is a smooth mesh
//! and costs no texture unit -- which on a GLES phone is the budget
//! `AtlasSplit` is already spending twelve of sixteen from. The rejected
//! way was a texture of the overview sampled by a new shader: filtered for
//! free, but a second pipeline to keep in step with `specialise` and a
//! texture to upload as the planet forms, for one screen of the menu.
//!
//! **One planet in all four.** They read the same overview through the
//! same `drawn` table, so a seed is one coastline whichever way it is
//! drawn, and they share `project` and `pick`, so the hit test is the
//! drawing run backwards in every style.

use primitive_shared::placenames::{self, Kind, Label};
use primitive_shared::worldgen::{Biome, Edition, Forming, PlanetCell, PlanetSize, Preset, WorldGen, Zone, WALKING_SPEED};

use crate::ui::lang::{Language, Msg};
use crate::ui::widgets::{Painter, Rect};

/// **What this screen is painted in**, in one place, so a restyle of the
/// interface maps it here rather than hunting literals through the file.
/// The planet's own colours are not here: they are the shared overview
/// palette (`PlanetCell::colour`).
pub mod style {
    /// The space behind the globe.
    pub const SPACE: [f32; 4] = [0.012, 0.014, 0.03, 1.0];
    /// The brightest a star is; each is dimmed from it by its own roll.
    pub const STAR: [f32; 3] = [0.95, 0.95, 1.0];
    /// The thin ring of sky round the planet, at its strongest.
    pub const HALO: [f32; 3] = [0.45, 0.62, 0.95];
    pub const HALO_ALPHA: f32 = 0.55;
    /// The air the rim is tinted toward.
    pub const AIR: [f32; 3] = [0.55, 0.72, 1.0];
    /// Cloud.
    pub const CLOUD: [f32; 3] = [0.95, 0.96, 0.98];
    /// A part of the planet not read yet: the open sea, about the blue of
    /// the overview's deep ocean, under `UNFORMED_CLOUDS`. It was the dark
    /// of a world still cooling, `[0.10, 0.07, 0.09]`, and under the air
    /// and the clouds that came out a brown ball -- the first thing a
    /// player saw of the planet, for seconds on a phone.
    pub const UNFORMED: [f32; 3] = [0.11, 0.22, 0.40];
    /// How much cloud hangs over a part not read yet, against the forming
    /// light's own (`Light::FORMING`); a part read coarsely gets a share of
    /// the difference by how coarse (`Orbit::haze_at`).
    pub const UNFORMED_CLOUDS: f32 = 0.72;
    /// The plate under the hint line.
    pub const PLATE: [f32; 4] = [0.02, 0.03, 0.06, 0.55];
    /// The dark a name is outlined in.
    pub const OUTLINE: [f32; 4] = [0.02, 0.02, 0.03, 0.95];
    /// The ink of each kind of name.
    pub const CONTINENT_INK: [f32; 3] = [1.0, 0.95, 0.80];
    pub const SEA_INK: [f32; 3] = [0.74, 0.88, 1.0];
    pub const RANGE_INK: [f32; 3] = [0.92, 0.90, 0.86];
    pub const COUNTRY_INK: [f32; 3] = [1.0, 0.88, 0.66];
    /// The size of each kind of name, against the screen's label size.
    pub const CONTINENT_SIZE: f32 = 1.25;
    pub const SEA_SIZE: f32 = 1.0;
    pub const OTHER_SIZE: f32 = 0.9;
    /// The landing cross: dark ink with a light edge, so it reads on sea,
    /// on sand and on ice alike.
    pub const MARK_INK: [f32; 4] = [0.08, 0.05, 0.04, 1.0];
    pub const MARK_EDGE: [f32; 4] = [0.98, 0.96, 0.90, 0.95];
    /// The forming bar's fill.
    pub const PROGRESS: [f32; 4] = [0.85, 0.66, 0.30, 1.0];
    /// The well the bar and the close-up sit in.
    pub const WELL: [f32; 4] = [0.0, 0.0, 0.0, 0.55];
}

#[path = "orbit_draw.rs"]
mod draw;
#[path = "orbit_smooth.rs"]
mod smooth;
#[path = "orbit_hex.rs"]
pub mod hex;
#[path = "orbit_chart.rs"]
mod chart;
#[path = "orbit_names.rs"]
mod names;

/// **How the planet is drawn on the landing screen.** See the module's
/// head for the four and why there are four. `Chart` is the default: the
/// owner looked at the four side by side and chose it. How a settings file
/// from before that choice is read is `ClientSettings::planet_style_chosen`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanetStyle {
    Pixels,
    Smooth,
    Hexes,
    #[default]
    Chart,
}

impl PlanetStyle {
    pub const ALL: [PlanetStyle; 4] = [PlanetStyle::Pixels, PlanetStyle::Smooth, PlanetStyle::Hexes, PlanetStyle::Chart];

    /// One along the ring, either way.
    pub fn step(self, delta: i32) -> Self {
        let at = Self::ALL.iter().position(|s| *s == self).unwrap_or(0) as i32;
        let count = Self::ALL.len() as i32;
        Self::ALL[(((at + delta) % count + count) % count) as usize]
    }

    /// What the setting's row and the orbit's button call it.
    pub fn msg(self) -> Msg {
        match self {
            PlanetStyle::Pixels => Msg::PlanetPixels,
            PlanetStyle::Smooth => Msg::PlanetGlobe,
            PlanetStyle::Hexes => Msg::PlanetHexes,
            PlanetStyle::Chart => Msg::PlanetChart,
        }
    }

    /// `PRIMITIVE_PLANET_STYLE`, as typed: a number (`0` pixels, `1` the
    /// smooth globe, `2` hexagons, `3` the chart) or the name.
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "0" | "pixels" => Some(PlanetStyle::Pixels),
            "1" | "smooth" | "globe" => Some(PlanetStyle::Smooth),
            "2" | "hexes" | "hex" => Some(PlanetStyle::Hexes),
            "3" | "chart" | "map" => Some(PlanetStyle::Chart),
            _ => None,
        }
    }

    /// The style the screen is drawn in: the environment's, if it names
    /// one, over the setting. **For the reason every hook here has one: a
    /// phone cannot be driven**, and the three styles have to be
    /// photographed from one seed and one view to be compared at all.
    /// Read once.
    pub fn effective(setting: PlanetStyle) -> Self {
        static FORCED: std::sync::OnceLock<Option<PlanetStyle>> = std::sync::OnceLock::new();
        FORCED
            .get_or_init(|| std::env::var("PRIMITIVE_PLANET_STYLE").ok().and_then(|v| PlanetStyle::parse(&v)))
            .unwrap_or(setting)
    }
}

/// The overview's grid: a cell is about 1.4 degrees, which is the finest
/// the globe's own cells can show at the size it is drawn, and half the
/// time of the 360 by 180 the tools draw.
pub const COLUMNS: usize = 256;
pub const ROWS: usize = 128;
/// Rows asked of the generator at once. Small enough that the picture
/// moves several times a second on a phone; big enough that every core
/// has a row.
const BATCH: usize = 8;

/// The order the overview's rows are read in: every sixteenth, then the
/// ones halfway between, and so on down to every row. Coarse first, so the
/// whole planet is there in a fifth of the time and only sharpens after.
pub fn reveal_order(rows: usize) -> Vec<usize> {
    let mut seen = vec![false; rows];
    let mut order = Vec::with_capacity(rows);
    let mut step = 16usize;
    loop {
        for row in (step / 2..rows).step_by(step.max(1)) {
            if !seen[row] {
                seen[row] = true;
                order.push(row);
            }
        }
        if step == 1 {
            break;
        }
        step /= 2;
    }
    for (row, seen) in seen.iter().enumerate() {
        if !seen {
            order.push(row);
        }
    }
    order
}

/// What the job sends back.
enum Arrival {
    /// Rows of the overview, and the great rivers' field over the same
    /// rows where the planet's rivers are wide enough apart to draw
    /// (`WorldGen::planet_great_river_rows`).
    Rows(Vec<usize>, Vec<PlanetCell>, Option<Vec<f32>>),
    /// Cells of rows already sent, read again once the planet's great
    /// rivers were there because a delta changed them (`Forming::Settled`):
    /// `(row, column, cell)`. They replace what their rows brought and are
    /// not rows read -- the progress counts each row once.
    Settled(Vec<(usize, usize, PlanetCell)>),
    /// How high over the sea a great river is still cut
    /// (`WorldGen::river_lowland`): sent first, from the job's own
    /// generator, so the menu's thread never builds one.
    RiverTop(i32),
    Names(Vec<Label>),
}

/// Which way the globe is turned and how close it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    /// The longitude at the middle of the disc, degrees east.
    pub longitude: f32,
    /// The latitude at the middle of the disc: how far the north pole is
    /// tipped toward the eye.
    pub latitude: f32,
    /// One is the whole planet in the area; more is closer.
    pub zoom: f32,
}

impl Default for View {
    fn default() -> Self {
        Self { longitude: 0.0, latitude: 20.0, zoom: 1.0 }
    }
}

/// How close the view can come. Four times is a single country filling the
/// screen at the Earth's size -- past it the overview's cells are bigger
/// than the globe's and the picture is only blocks.
pub const MOST_ZOOM: f32 = 4.0;

/// The disc the globe is drawn in, in interface units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Disc {
    pub cx: f32,
    pub cy: f32,
    pub r: f32,
}

impl Disc {
    pub fn in_area(area: Rect, zoom: f32) -> Self {
        let r = 0.46 * area.width().min(area.height()) * zoom.clamp(1.0, MOST_ZOOM);
        Self { cx: area.centre_x(), cy: area.centre_y(), r }
    }
}

/// A unit vector of the sphere: x east at longitude 90, y north, z toward
/// longitude 0.
fn on_sphere(latitude: f32, longitude: f32) -> [f32; 3] {
    let (la, lo) = (latitude.to_radians(), longitude.to_radians());
    [la.cos() * lo.sin(), la.sin(), la.cos() * lo.cos()]
}

/// A point of the sphere turned into the eye's frame: z toward the eye.
fn to_eye(view: View, p: [f32; 3]) -> [f32; 3] {
    let (s, c) = (-view.longitude.to_radians()).sin_cos();
    let (x, z) = (p[0] * c + p[2] * s, -p[0] * s + p[2] * c);
    let (sp, cp) = view.latitude.to_radians().sin_cos();
    [x, p[1] * cp - z * sp, p[1] * sp + z * cp]
}

/// The eye's frame back onto the sphere: `to_eye` undone.
fn from_eye(view: View, e: [f32; 3]) -> [f32; 3] {
    let (sp, cp) = view.latitude.to_radians().sin_cos();
    let (y, z) = (e[1] * cp + e[2] * sp, -e[1] * sp + e[2] * cp);
    let (s, c) = view.longitude.to_radians().sin_cos();
    [e[0] * c + z * s, y, -e[0] * s + z * c]
}

/// Where a place is drawn, and how far it faces the eye (1 is the middle of
/// the disc, 0 the rim); `None` on the far side.
pub fn project(disc: Disc, view: View, latitude: f32, longitude: f32) -> Option<((f32, f32), f32)> {
    let e = to_eye(view, on_sphere(latitude, longitude));
    (e[2] > 0.0).then_some(((disc.cx + e[0] * disc.r, disc.cy + e[1] * disc.r), e[2]))
}

/// The place under a point of the screen, or `None` off the globe: the
/// exact inverse of `project`, and the arithmetic the drawing runs for
/// every cell.
pub fn pick(disc: Disc, view: View, at: (f32, f32)) -> Option<(f32, f32)> {
    let (u, v) = ((at.0 - disc.cx) / disc.r, (at.1 - disc.cy) / disc.r);
    let d = u * u + v * v;
    if d > 1.0 {
        return None;
    }
    let p = from_eye(view, [u, v, (1.0 - d).sqrt()]);
    Some((p[1].clamp(-1.0, 1.0).asin().to_degrees(), p[0].atan2(p[2]).to_degrees()))
}

/// **The planet turning behind a load**: the globe as it forms -- night
/// side, clouds, the overview arriving coarse first -- turning on the
/// load's own clock, with the landing mark if there is one. Over the world
/// while its first chunks arrive (`frame::interface`) and behind the
/// connecting screen (`Menu::build_connecting`), so the forming the player
/// watched from orbit goes on into the world rather than cutting to a bar.
pub fn paint_loading(p: &mut Painter, orbit: &Orbit, area: Rect, seconds: f32) {
    let view = View { longitude: wrap_degrees(orbit.view.longitude + seconds * 8.0), latitude: 18.0, zoom: 1.0 };
    paint_globe(p, orbit, view, seconds, area, Light::FORMING, None, 1.0);
}

/// The colour a cell is from orbit: the shared palette
/// (`PlanetCell::colour`), so a change to how the planet looks from above
/// shows here without this file knowing.
fn biome_colour(cell: &PlanetCell) -> [f32; 3] {
    let [r, g, b] = cell.colour();
    [f32::from(r) / 255.0, f32::from(g) / 255.0, f32::from(b) / 255.0]
}

/// The colour of a part of the planet not read yet: see `style::UNFORMED`.
const UNFORMED: [f32; 3] = style::UNFORMED;

/// The coarsest block the mosaic draws: the spacing of the first pass of
/// `reveal_order`. A row with no read neighbour to measure a gap against
/// is taken to be this coarse.
const COARSEST: usize = 16;

/// The planet's overview as it arrives, and the view of it.
pub struct Orbit {
    pub size: PlanetSize,
    /// Which world in the list the landing is for.
    pub world: usize,
    cells: Vec<Option<PlanetCell>>,
    /// Per cell of the grid: which read cell is drawn there (an index into
    /// `cells`) -- itself once its row is read, a block's representative
    /// before that, `None` while no row is. See `redraw`.
    drawn: Vec<Option<u32>>,
    /// Per row: how coarsely it is drawn, nought (its own row) to one (not
    /// read at all), smoothed across rows so the extra cloud it brings has
    /// no edge where one block size meets another.
    haze: Vec<f32>,
    rows_read: usize,
    pub labels: Vec<Label>,
    job: Option<std::sync::mpsc::Receiver<Arrival>>,
    pub view: View,
    pub picked: Option<(f32, f32)>,
    /// Seconds since the screen opened: the clouds' drift and the turning.
    pub clock: f32,
    /// Whether anybody has touched the globe yet. Until then it turns on
    /// its own, which is what says "this can be turned".
    touched: bool,
    hold: Option<Hold>,
    /// Two fingers on the globe: how far apart they were last frame.
    pinch: Option<f32>,
    fingers: Vec<(u64, (f32, f32))>,
    /// Where the globe was last drawn: what the pointer is read against.
    pub area: Rect,
    /// How it is drawn -- and so how a tap is read: a hexagon is picked
    /// whole. Set by whoever draws it, from the settings
    /// (`PlanetStyle::effective`).
    pub style: PlanetStyle,
    /// Where the pointer is over the globe, for the hexagon under it to be
    /// lit. `None` with no mouse, which on a phone is always.
    pub hover: Option<(f32, f32)>,
    /// A place the hover is held over, whatever the pointer does:
    /// `PRIMITIVE_ORBIT_HOVER`, so the lit hexagon can be photographed.
    pub hover_place: Option<(f32, f32)>,
    /// How many degrees off the eye the sun stands while picking, for the
    /// styles that light the planet with one: `PRIMITIVE_ORBIT_SUN`. `None`
    /// is each style's own day (`smooth::DAY_SUN`).
    pub sun: Option<f32>,
    /// Per hexagon of `hex::grid`, what the overview read so far says of
    /// it. Rebuilt with `drawn`.
    hexes: Vec<hex::HexSummary>,
    /// The coasts of what is drawn, as pieces of line on the sphere, and
    /// how far each sea cell is from one in cells (capped): the chart's
    /// ink and its hatching. Rebuilt with `drawn`.
    coast: Vec<[[f32; 3]; 2]>,
    sea_reach: Vec<u8>,
    /// The chart's marks of country, at its two spacings (`chart::marks`):
    /// laid out on the sphere once the rows arrive, so a frame only turns
    /// them. Rebuilt with `drawn`.
    marks: chart::Marks,
    marks_fine: chart::Marks,
    /// The great rivers' field per cell, `NaN` where it is not read (or the
    /// planet's rivers are too close together to draw), how high over the
    /// sea a river is still cut, and the rivers traced from them as pieces
    /// of line on the sphere (`chart::rivers`). Rebuilt with `drawn`.
    river_field: Vec<f32>,
    river_top: i32,
    rivers: Vec<[[f32; 3]; 2]>,
    /// Which names were written last frame, and where: what keeps a name
    /// from flicking on and off as the globe turns (`names`).
    names: names::Remembered,
    /// Parts of the globe's area the screen draws over -- the hint's plate,
    /// the buttons in its corner -- which no name is written under. Set by
    /// whoever draws the globe, before it does.
    pub keep_clear: Vec<Rect>,
    /// Per cell of the grid, the colour it is drawn and whether it is open
    /// water (one or nought): `sample` reads sixteen of these a corner of
    /// the mesh, and asking `PlanetCell::colour` for each was most of a
    /// smooth globe's frame -- 19 ms against the pixels' 3, turning.
    palette: Vec<[f32; 4]>,
    /// Set once a world is being opened under the globe: the job reads on
    /// one core from then on (`yield_to_load`).
    loading: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

/// **The finished overview, kept beside a world's save** (`Orbit::kept_in`).
///
/// A picture and nothing else: no chunk, spawn or cut is ever read from it,
/// so a file gone, torn or from another build only means the planet is read
/// again. Keyed by everything the overview is a function of -- and by the
/// game's version, so a build that draws the planet otherwise reads it again
/// rather than showing the old picture of it.
pub mod kept {
    use super::{COLUMNS, ROWS};
    use primitive_shared::worldgen::{Biome, Edition, PlanetCell, PlanetSize, Preset, Zone};

    pub const FILE: &str = "orbit.bin";
    const MAGIC: &[u8; 8] = b"PRIMORB1";
    /// latitude, longitude, height, flags, biome, temperature, rainfall, river.
    const CELL_BYTES: usize = 4 + 4 + 4 + 1 + 1 + 4 + 4 + 4;

    pub struct Kept {
        pub cells: Vec<PlanetCell>,
        /// The great rivers' field per cell, `NaN` where none was read.
        pub rivers: Vec<f32>,
        pub river_top: i32,
    }

    /// What the overview is a function of, as text.
    pub fn key(seed: u32, preset: Preset, zone: Zone, size: PlanetSize, edition: Edition) -> String {
        format!("{} {seed} {preset:?} {zone:?} {size:?} {edition:?} {COLUMNS}x{ROWS}", env!("CARGO_PKG_VERSION"))
    }

    pub fn encode(key: &str, kept: &Kept) -> Vec<u8> {
        let mut out = Vec::with_capacity(16 + key.len() + kept.cells.len() * CELL_BYTES);
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&(key.len() as u32).to_le_bytes());
        out.extend_from_slice(key.as_bytes());
        out.extend_from_slice(&kept.river_top.to_le_bytes());
        for (cell, river) in kept.cells.iter().zip(&kept.rivers) {
            out.extend_from_slice(&cell.latitude.to_le_bytes());
            out.extend_from_slice(&cell.longitude.to_le_bytes());
            out.extend_from_slice(&cell.height.to_le_bytes());
            out.push(u8::from(cell.land) | u8::from(cell.rocky) << 1);
            out.push(Biome::ALL.iter().position(|&b| b == cell.biome).unwrap_or(0) as u8);
            out.extend_from_slice(&cell.temperature.to_le_bytes());
            out.extend_from_slice(&cell.rainfall.to_le_bytes());
            out.extend_from_slice(&river.to_le_bytes());
        }
        out
    }

    /// `None` for anything that is not this key's whole overview.
    pub fn decode(bytes: &[u8], key: &str) -> Option<Kept> {
        let rest = bytes.strip_prefix(MAGIC.as_slice())?;
        let length = u32::from_le_bytes(rest.get(..4)?.try_into().ok()?) as usize;
        let rest = rest.get(4..)?;
        if rest.get(..length)? != key.as_bytes() {
            return None;
        }
        let rest = rest.get(length..)?;
        let river_top = i32::from_le_bytes(rest.get(..4)?.try_into().ok()?);
        let rest = rest.get(4..)?;
        if rest.len() != COLUMNS * ROWS * CELL_BYTES {
            return None;
        }
        let f = |b: &[u8], at: usize| f32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]);
        let mut cells = Vec::with_capacity(COLUMNS * ROWS);
        let mut rivers = Vec::with_capacity(COLUMNS * ROWS);
        for b in rest.chunks_exact(CELL_BYTES) {
            cells.push(PlanetCell {
                latitude: f(b, 0),
                longitude: f(b, 4),
                height: i32::from_le_bytes([b[8], b[9], b[10], b[11]]),
                land: b[12] & 1 != 0,
                rocky: b[12] & 2 != 0,
                biome: *Biome::ALL.get(usize::from(b[13]))?,
                temperature: f(b, 14),
                rainfall: f(b, 18),
            });
            rivers.push(f(b, 22));
        }
        Some(Kept { cells, rivers, river_top })
    }

    pub fn read(file: &std::path::Path, key: &str) -> Option<Kept> {
        decode(&std::fs::read(file).ok()?, key)
    }

    /// Written beside and moved into place, so a game closed halfway leaves
    /// the old file or none -- never half of one, which `decode` would refuse
    /// anyway.
    pub fn write(file: &std::path::Path, key: &str, kept: &Kept) -> std::io::Result<()> {
        let beside = file.with_extension("bin.part");
        std::fs::write(&beside, encode(key, kept))?;
        std::fs::rename(&beside, file)
    }
}

/// A press on the globe, and whether it has travelled far enough to be a
/// turn rather than a tap.
#[derive(Debug, Clone, Copy)]
struct Hold {
    start: (f32, f32),
    last: (f32, f32),
    travelled: bool,
    finger: Option<u64>,
}

/// How far a press may wander and still be a tap, in interface units. A
/// fifth of a finger: a thumb landing is never still, and a tap that
/// turned the globe a degree instead of picking is a tap lost.
const TAP_SLOP: f32 = 0.03;

impl Orbit {
    /// The view of a planet, and the job that reads its overview -- on a
    /// thread of its own, so the menu keeps drawing while it does.
    ///
    /// **A globe is read as a globe** (`Edition::Globe`): its overview is
    /// read on the ball, and a cylinder's map of the same seed is another
    /// planet -- other continents, other ice. Every cylinder is still read
    /// in the first edition, as `planet_only` always read it, whatever
    /// edition the world is: so the orbit of every older world is the
    /// picture it was. That is not quite true of a `Catchments` world --
    /// its chart draws the first edition's great rivers, which such a world
    /// does not have (`planet_great_river_rows` answers `None` for it) --
    /// and it is left as it was on purpose, for the owner to decide, rather
    /// than changed in passing by the step that brought the ball.
    pub fn new(world: usize, seed: u32, preset: Preset, zone: Zone, size: PlanetSize, edition: Edition) -> Self {
        Self::kept_in(world, seed, preset, zone, size, edition, None)
    }

    /// `new`, for a world in the list: **the overview kept in the world's
    /// folder** (`kept::FILE`) once it has been read whole, and read back
    /// from there rather than from the planet every later time.
    ///
    /// Measured on the Earth-sized globe, seed 4242, `--profile quick` on
    /// this four-core machine: reading the overview is 27 s of every core,
    /// and PLAY read it again on every open of a world, for the globe
    /// turning behind the bar -- *beside* the server opening the world, which
    /// wants the same cores for the planet's rivers and the first chunks.
    /// Read back it is a file of under a megabyte. Rejected: keeping it in
    /// the process only, which a game started fresh for each evening's
    /// play -- the case complained of -- would never hit.
    pub fn kept_in(
        world: usize,
        seed: u32,
        preset: Preset,
        zone: Zone,
        size: PlanetSize,
        edition: Edition,
        folder: Option<std::path::PathBuf>,
    ) -> Self {
        let mut orbit = Self::empty(world, size);
        let (send, receive) = std::sync::mpsc::channel();
        let loading = std::sync::Arc::clone(&orbit.loading);
        std::thread::Builder::new()
            .name("orbit".into())
            .spawn(move || {
                let key = kept::key(seed, preset, zone, size, edition);
                let file = folder.map(|f| f.join(kept::FILE));
                if let Some(kept) = file.as_deref().and_then(|f| kept::read(f, &key)) {
                    let rows: Vec<usize> = (0..ROWS).collect();
                    let map = primitive_shared::worldgen::PlanetMap { columns: COLUMNS, rows: ROWS, cells: kept.cells };
                    let rivers = kept.rivers.iter().any(|r| !r.is_nan()).then_some(kept.rivers);
                    let _ = send.send(Arrival::RiverTop(kept.river_top));
                    let _ = send.send(Arrival::Rows(rows, map.cells.clone(), rivers));
                    let _ = send.send(Arrival::Names(placenames::label_planet(seed, &map)));
                    return;
                }
                // The planet alone: the overview is read in the planet's
                // own coordinates, and the coast search that lays a world
                // on it was, on the Earth-sized one, most of a minute of
                // a globe with nothing on it. See `WorldGen::planet_only`.
                let gen = WorldGen::planet_only(seed, preset, zone, size);
                let gen = if edition >= Edition::Globe { gen.in_edition(edition) } else { gen };
                let order = reveal_order(ROWS);
                let mut all = vec![None; COLUMNS * ROWS];
                let mut river_field = vec![f32::NAN; COLUMNS * ROWS];
                let river_top = gen.river_lowland();
                if send.send(Arrival::RiverTop(river_top)).is_err() {
                    return;
                }
                // **One core while a world is being opened under the globe**
                // (`Orbit::yield_to_load`): the server laying the world wants
                // every core for the seam and the rivers, and the picture
                // behind the bar sharpening more slowly costs nobody
                // anything. The cells are the same on any number of threads.
                // One, or nought for a thread a core.
                let threads = || usize::from(loading.load(std::sync::atomic::Ordering::Relaxed));
                // The planet's great rivers are built beside the rows, and
                // the cells a delta changes come again once they are there
                // (`WorldGen::planet_overview_forming`).
                let formed = gen.planet_overview_forming(COLUMNS, ROWS, (&order, BATCH), threads, |formed| match formed {
                    Forming::Rows(batch, cells) => {
                        for (i, &row) in batch.iter().enumerate() {
                            for column in 0..COLUMNS {
                                all[row * COLUMNS + column] = Some(cells[i * COLUMNS + column]);
                            }
                        }
                        let rivers = gen.planet_great_river_rows(COLUMNS, ROWS, &batch);
                        if let Some(rivers) = &rivers {
                            for (i, &row) in batch.iter().enumerate() {
                                river_field[row * COLUMNS..(row + 1) * COLUMNS].copy_from_slice(&rivers[i * COLUMNS..(i + 1) * COLUMNS]);
                            }
                        }
                        // The screen is gone: stop reading a planet nobody
                        // will see.
                        send.send(Arrival::Rows(batch, cells, rivers)).is_ok()
                    }
                    Forming::Settled(cells) => {
                        for &(row, column, cell) in &cells {
                            all[row * COLUMNS + column] = Some(cell);
                        }
                        send.send(Arrival::Settled(cells)).is_ok()
                    }
                });
                if !formed {
                    return;
                }
                let map = primitive_shared::worldgen::PlanetMap {
                    columns: COLUMNS,
                    rows: ROWS,
                    cells: all.into_iter().map(|c| c.expect("every row was read")).collect(),
                };
                if let Some(file) = &file {
                    let kept = kept::Kept { cells: map.cells.clone(), rivers: river_field, river_top };
                    if let Err(e) = kept::write(file, &key, &kept) {
                        eprintln!("could not keep the planet's overview: {e}");
                    }
                }
                let _ = send.send(Arrival::Names(placenames::label_planet(seed, &map)));
            })
            .expect("a thread for the orbit");
        orbit.job = Some(receive);
        orbit
    }

    /// **A world is being opened under this globe**: its overview read on
    /// one core from the next batch on, rather than on all of them.
    ///
    /// Measured: a new Earth-sized world landed while the globe was still
    /// forming made its seam and rivers beside a job reading the overview on
    /// every core: the making took half as long again, or twice (the
    /// numbers are in `CHANGELOG.md`, «Загрузка мира»). Rejected:
    /// stopping the job, which would leave the globe behind the bar
    /// half-formed for the length of the load -- the forming going on into
    /// the world is the point of drawing it there (`paint_loading`).
    pub fn yield_to_load(&self) {
        self.loading.store(true, std::sync::atomic::Ordering::Relaxed);
    }

    fn empty(world: usize, size: PlanetSize) -> Self {
        Self {
            size,
            world,
            cells: vec![None; COLUMNS * ROWS],
            drawn: vec![None; COLUMNS * ROWS],
            haze: vec![1.0; ROWS],
            rows_read: 0,
            labels: Vec::new(),
            job: None,
            view: View::default(),
            picked: None,
            clock: 0.0,
            touched: false,
            hold: None,
            pinch: None,
            fingers: Vec::new(),
            area: Rect::new(-1.0, -1.0, 1.0, 1.0),
            style: PlanetStyle::default(),
            hover: None,
            hover_place: None,
            sun: None,
            hexes: Vec::new(),
            coast: Vec::new(),
            sea_reach: vec![u8::MAX; COLUMNS * ROWS],
            marks: chart::Marks::default(),
            marks_fine: chart::Marks::default(),
            river_field: vec![f32::NAN; COLUMNS * ROWS],
            river_top: 0,
            rivers: Vec::new(),
            names: names::Remembered::default(),
            keep_clear: Vec::new(),
            palette: vec![[UNFORMED[0], UNFORMED[1], UNFORMED[2], 1.0]; COLUMNS * ROWS],
            loading: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        }
    }

    #[cfg(test)]
    /// A finished overview, handed in whole: for tests and the snapshot
    /// harness, which have no frame loop to wait on a thread with.
    pub fn from_map(world: usize, seed: u32, size: PlanetSize, map: &primitive_shared::worldgen::PlanetMap) -> Self {
        assert_eq!((map.columns, map.rows), (COLUMNS, ROWS), "the orbit reads its own grid");
        let mut orbit = Self::empty(world, size);
        let rows: Vec<usize> = (0..ROWS).collect();
        orbit.take_rows(&rows, &map.cells);
        orbit.labels = placenames::label_planet(seed, map);
        orbit
    }

    #[cfg(test)]
    /// The great rivers of the planet `from_map` was handed, read as the
    /// job reads them: for the chart's tests and pictures, which want the
    /// rivers, without every other test paying for them.
    pub fn with_rivers(mut self, seed: u32) -> Self {
        let gen = WorldGen::planet_only(seed, Preset::Normal, Zone::Temperate, self.size);
        let rows: Vec<usize> = (0..ROWS).collect();
        if let Some(field) = gen.planet_great_river_rows(COLUMNS, ROWS, &rows) {
            self.river_field = field;
        }
        self.river_top = gen.river_lowland();
        self.redraw();
        self
    }

    #[cfg(test)]
    /// Only some rows of a finished overview: the planet part-formed, for a
    /// picture of the forming.
    pub fn part_formed(world: usize, size: PlanetSize, map: &primitive_shared::worldgen::PlanetMap, rows: usize) -> Self {
        let mut orbit = Self::empty(world, size);
        let order: Vec<usize> = reveal_order(ROWS).into_iter().take(rows).collect();
        let cells: Vec<PlanetCell> =
            order.iter().flat_map(|&row| (0..COLUMNS).map(move |column| *map.at(column, row))).collect();
        orbit.take_rows(&order, &cells);
        orbit
    }

    fn take_rows(&mut self, rows: &[usize], cells: &[PlanetCell]) {
        for (i, &row) in rows.iter().enumerate() {
            for column in 0..COLUMNS {
                self.cells[row * COLUMNS + column] = Some(cells[i * COLUMNS + column]);
            }
            self.rows_read += 1;
        }
        self.redraw();
    }

    /// **What each cell of the grid is drawn as, from the rows read so far:
    /// a mosaic of square blocks.**
    ///
    /// A row not read is drawn from the nearest row that has been, as it
    /// always was -- but no longer cell for cell. A read row stands for the
    /// rows round it (its *block side*: the wider of the gaps to the read
    /// rows either side), and across it is cut into blocks of that many
    /// columns, each drawn whole as one cell of the row: the commonest kind
    /// of ground in the block, land or sea first, then the biome, the cell
    /// of it nearest the block's middle. So a sixteenth of the rows is a
    /// planet at a sixteenth of the resolution both ways, and it sharpens
    /// evenly as the rows between come in.
    ///
    /// Three ways were weighed. *The nearest row, cell for cell* -- what
    /// this was -- draws the coarse planet fine across and sixteen times
    /// coarser down, and that anisotropy *is* the mess: slanted coasts as
    /// combs of bars, single peaks as lines. *Blending the two read rows
    /// either side* is smooth, and a blend of sea and land is the brown of
    /// neither. *Blocks* are what pixel art already does with a picture too
    /// small to draw, every colour in them is a colour the finished planet
    /// has, and a block is land where the land is.
    ///
    /// The hit test reads the same table (`cell_at`), so a place tapped on
    /// a block of land while the planet forms is land to the LAND button
    /// as well.
    fn redraw(&mut self) {
        let read: Vec<usize> = (0..ROWS).filter(|&row| self.cells[row * COLUMNS].is_some()).collect();
        let mut coarseness = [1.0f32; ROWS];
        for (row, coarse) in coarseness.iter_mut().enumerate() {
            // The nearer of the read rows either side; the upper on a tie.
            let Some(at) = (match read.iter().position(|&r| r >= row) {
                None => read.len().checked_sub(1),
                Some(i) if read[i] == row || i == 0 || row - read[i - 1] > read[i] - row => Some(i),
                Some(i) => Some(i - 1),
            }) else {
                self.drawn[row * COLUMNS..(row + 1) * COLUMNS].fill(None);
                continue;
            };
            let source = read[at];
            let above = at.checked_sub(1).map(|i| source - read[i]);
            let below = read.get(at + 1).map(|&r| r - source);
            let side = match (above, below) {
                (None, None) => COARSEST,
                (a, b) => a.unwrap_or(0).max(b.unwrap_or(0)),
            }
            .clamp(1, COARSEST);
            // Half the haze at the coarsest block: the first pass is the
            // planet, and it must show through.
            *coarse = 0.5 * (side as f32).log2() / (COARSEST as f32).log2();
            let first = source * COLUMNS;
            for start in (0..COLUMNS).step_by(side) {
                let end = (start + side).min(COLUMNS);
                let block: Vec<&PlanetCell> =
                    self.cells[first + start..first + end].iter().map(|c| c.as_ref().expect("a read row is whole")).collect();
                let pick = start + representative(&block);
                self.drawn[row * COLUMNS + start..row * COLUMNS + end].fill(Some((first + pick) as u32));
            }
        }
        // A short box blur down the rows: a block size changing between two
        // rows must not draw a straight edge of cloud across the planet.
        const REACH: usize = 6;
        for row in 0..ROWS {
            let (from, to) = (row.saturating_sub(REACH), (row + REACH).min(ROWS - 1));
            self.haze[row] = coarseness[from..=to].iter().sum::<f32>() / (to - from + 1) as f32;
        }
        // What the other styles read, from the same table, so a hexagon
        // and a coast of ink are land exactly where the pixels are. A
        // few hundred microseconds a batch, sixteen batches a planet.
        self.palette = (0..COLUMNS * ROWS)
            .map(|i| match self.drawn_cell(i) {
                Some(cell) => {
                    let [r, g, b] = biome_colour(cell);
                    [r, g, b, if !cell.land && cell.biome != Biome::IceSheet { 1.0 } else { 0.0 }]
                }
                None => [UNFORMED[0], UNFORMED[1], UNFORMED[2], 1.0],
            })
            .collect();
        self.hexes = hex::summarise(&self.cells, &self.drawn);
        (self.coast, self.sea_reach) = chart::coasts(&self.cells, &self.drawn);
        let (rivers, wet) = chart::rivers(&self.cells, &self.drawn, &self.river_field, self.river_top);
        self.rivers = rivers;
        let keys = chart::mark_keys(&self.cells, &self.drawn, &wet);
        self.marks = chart::marks(&keys, 2);
        self.marks_fine = chart::marks(&keys, 1);
    }

    /// The drawn cell at a place of the grid, by index.
    fn drawn_cell(&self, index: usize) -> Option<&PlanetCell> {
        self.drawn[index].and_then(|source| self.cells[source as usize].as_ref())
    }

    /// **The overview between its cells**: the sixteen drawn cells round a
    /// place, weighed by a cubic B-spline -- the "filtering" the smooth
    /// globe is, done where the colour is decided rather than by a
    /// sampler. Answers the colour and how much of it is open water (for
    /// the glint). A cell not read yet is `UNFORMED` and water.
    ///
    /// **Land and sea are blended apart, then cut.** A plain blend of the
    /// colours draws every coast as a band of the brown that is neither sea
    /// nor land, a cell wide, and the cells show through it as a lattice of
    /// soft squares -- the pixel globe again, out of focus. So the land's
    /// cells are blended among themselves and the sea's among themselves,
    /// and the coast is where the blended share of land crosses a third,
    /// eased over a quarter of the share: a coast drawn as a curve through
    /// the cells. **The four nearest cells were tried first** (bilinear)
    /// and cut the same way they drew every coast as a staircase of
    /// rounded steps, the cells' own squares showing through the cut; the
    /// B-spline's reach of two cells is what rounds them. Cut at a third
    /// rather than a half so an island one cell across -- whose share never
    /// passes 0.44 -- is still drawn, as a small round island, rather than
    /// lost; the price is coasts standing a sixth of a cell out to sea,
    /// under a pixel at the whole planet.
    fn sample(&self, latitude: f32, longitude: f32) -> ([f32; 3], f32) {
        let fr = (90.0 - latitude) / 180.0 * ROWS as f32 - 0.5;
        let fc = (longitude + 180.0) / 360.0 * COLUMNS as f32 - 0.5;
        let (r0, c0) = (fr.floor(), fc.floor());
        let spline = |t: f32| {
            let (t2, t3) = (t * t, t * t * t);
            [(1.0 - t).powi(3) / 6.0, (3.0 * t3 - 6.0 * t2 + 4.0) / 6.0, (-3.0 * t3 + 3.0 * t2 + 3.0 * t + 1.0) / 6.0, t3 / 6.0]
        };
        let (down, across) = (spline(fr - r0), spline(fc - c0));
        let (mut dry, mut wet) = ([0.0f32; 3], [0.0f32; 3]);
        let mut water = 0.0;
        for (i, wr) in down.iter().enumerate() {
            let row = (r0 as i32 - 1 + i as i32).clamp(0, ROWS as i32 - 1) as usize;
            for (j, wc) in across.iter().enumerate() {
                let column = (c0 as i32 - 1 + j as i32).rem_euclid(COLUMNS as i32) as usize;
                let w = wr * wc;
                let [r, g, b, wetness] = self.palette[row * COLUMNS + column];
                let (c, is_water) = ([r, g, b], wetness > 0.5);
                let side = if is_water { &mut wet } else { &mut dry };
                for k in 0..3 {
                    side[k] += c[k] * w;
                }
                if is_water {
                    water += w;
                }
            }
        }
        let wet_colour = if water > 1e-6 { wet.map(|c| c / water) } else { dry.map(|c| c / (1.0 - water)) };
        let dry_colour = if water < 1.0 - 1e-6 { dry.map(|c| c / (1.0 - water)) } else { wet_colour };
        let sea = 1.0 - draw::smoothstep(0.22, 0.48, 1.0 - water);
        (draw::mix(dry_colour, wet_colour, sea), sea)
    }

    /// **What the panel says of a place**: the overview's cell under it --
    /// or, on the hexagons, the hexagon's own account of itself (its
    /// commonest ground, the mean of its climate and height), because the
    /// thing picked there is the hexagon and not the pixel the finger
    /// happened to land on.
    pub fn facts_at(&self, latitude: f32, longitude: f32) -> Option<PlanetCell> {
        match self.style {
            PlanetStyle::Hexes => self.hexes.get(hex::grid().cell_of(latitude, longitude)).and_then(|h| h.facts),
            _ => self.cell_at(latitude, longitude).copied(),
        }
    }

    /// The hexagon under the pointer, while there is one over the globe.
    pub fn hovered_hex(&self) -> Option<usize> {
        if self.style != PlanetStyle::Hexes {
            return None;
        }
        if let Some((latitude, longitude)) = self.hover_place {
            return Some(hex::grid().cell_of(latitude, longitude));
        }
        let at = self.hover?;
        let (latitude, longitude) = pick(Disc::in_area(self.area, self.view.zoom), self.view, at)?;
        Some(hex::grid().cell_of(latitude, longitude))
    }

    /// The hexagon the mark is in.
    pub fn picked_hex(&self) -> Option<usize> {
        self.picked.map(|(latitude, longitude)| hex::grid().cell_of(latitude, longitude))
    }

    /// An orbit of a planet that is all meadow, formed, for the menu's
    /// tests: no thread and no generator, so a layout test costs nothing.
    #[cfg(test)]
    pub fn new_for_test(world: usize) -> Self {
        let mut orbit = Self::empty(world, PlanetSize::Small);
        let rows: Vec<usize> = (0..ROWS).collect();
        let cells: Vec<PlanetCell> = (0..ROWS * COLUMNS)
            .map(|i| PlanetCell {
                latitude: 90.0 - ((i / COLUMNS) as f32 + 0.5) * 180.0 / ROWS as f32,
                longitude: -180.0 + ((i % COLUMNS) as f32 + 0.5) * 360.0 / COLUMNS as f32,
                height: primitive_shared::worldgen::SEA_LEVEL + 10,
                land: true,
                biome: Biome::Plains,
                temperature: 0.5,
                rainfall: 0.5,
                rocky: false,
            })
            .collect();
        orbit.take_rows(&rows, &cells);
        orbit
    }

    /// Stops the globe turning on its own, as a first touch does: for a
    /// view that has been turned to a place on purpose.
    pub fn hold_still(&mut self) {
        self.touched = true;
    }

    /// How much of the overview has been read, nought to one.
    pub fn progress(&self) -> f32 {
        self.rows_read as f32 / ROWS as f32
    }

    /// Whether the whole planet has been read and named.
    pub fn is_formed(&self) -> bool {
        self.rows_read >= ROWS && self.job.is_none()
    }

    /// Takes whatever the job has sent, and moves the clock. Answers whether
    /// anything changed that the picture shows.
    pub fn tick(&mut self, dt: f32) -> bool {
        self.clock += dt;
        let mut changed = !self.touched;
        if let Some(job) = &self.job {
            let mut arrived = Vec::new();
            let mut finished = false;
            loop {
                match job.try_recv() {
                    Ok(arrival) => arrived.push(arrival),
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        finished = true;
                        break;
                    }
                }
            }
            for arrival in arrived {
                changed = true;
                match arrival {
                    Arrival::Rows(rows, cells, rivers) => {
                        if let Some(rivers) = rivers {
                            for (i, &row) in rows.iter().enumerate() {
                                self.river_field[row * COLUMNS..(row + 1) * COLUMNS]
                                    .copy_from_slice(&rivers[i * COLUMNS..(i + 1) * COLUMNS]);
                            }
                        }
                        self.take_rows(&rows, &cells)
                    }
                    Arrival::Settled(cells) => {
                        for (row, column, cell) in cells {
                            self.cells[row * COLUMNS + column] = Some(cell);
                        }
                        self.redraw();
                    }
                    Arrival::RiverTop(top) => self.river_top = top,
                    Arrival::Names(labels) => {
                        self.labels = labels;
                        finished = true;
                    }
                }
            }
            if finished {
                self.job = None;
            }
        }
        if !self.touched {
            // A slow turn, a full one a minute: enough to say "this turns",
            // slow enough to read a coast going by.
            self.view.longitude = wrap_degrees(self.view.longitude + dt * 6.0);
        }
        changed
    }

    /// The cell a place falls in, if that row has been read (or stands in
    /// for one that has not).
    pub fn cell_at(&self, latitude: f32, longitude: f32) -> Option<&PlanetCell> {
        let row = (((90.0 - latitude) / 180.0 * ROWS as f32) as usize).min(ROWS - 1);
        let column = ((((longitude + 180.0) / 360.0).rem_euclid(1.0) * COLUMNS as f32) as usize).min(COLUMNS - 1);
        let source = self.drawn[row * COLUMNS + column]?;
        self.cells[source as usize].as_ref()
    }

    /// The colour a place is drawn, before light.
    fn ground_colour(&self, latitude: f32, longitude: f32) -> [f32; 3] {
        self.cell_at(latitude, longitude).map_or(UNFORMED, biome_colour)
    }

    /// How much of the forming's extra cloud hangs over a latitude: one
    /// where nothing is read, nought where the rows are read whole.
    fn haze_at(&self, latitude: f32) -> f32 {
        let row = (((90.0 - latitude) / 180.0 * ROWS as f32) as usize).min(ROWS - 1);
        self.haze[row]
    }

    /// The continent a place is on, if it is on one with a name: the land
    /// it stands on walked to the label written on it.
    pub fn continent_at(&self, latitude: f32, longitude: f32) -> Option<&Label> {
        let index = |lat: f32, lon: f32| {
            let row = (((90.0 - lat) / 180.0 * ROWS as f32) as usize).min(ROWS - 1);
            let column = ((((lon + 180.0) / 360.0).rem_euclid(1.0) * COLUMNS as f32) as usize).min(COLUMNS - 1);
            row * COLUMNS + column
        };
        let solid = |i: usize| self.cells[i].is_some_and(|c| c.land && c.biome != Biome::IceSheet);
        let start = index(latitude, longitude);
        if !solid(start) {
            return None;
        }
        let owners: Vec<(usize, &Label)> = self
            .labels
            .iter()
            .filter(|l| l.kind == Kind::Continent)
            .map(|l| (index(l.latitude, l.longitude), l))
            .collect();
        let mut seen = vec![false; self.cells.len()];
        let mut queue = vec![start];
        seen[start] = true;
        while let Some(i) = queue.pop() {
            if let Some((_, label)) = owners.iter().find(|(at, _)| *at == i) {
                return Some(label);
            }
            let (column, row) = (i % COLUMNS, i / COLUMNS);
            let mut next = vec![row * COLUMNS + (column + 1) % COLUMNS, row * COLUMNS + (column + COLUMNS - 1) % COLUMNS];
            if row > 0 {
                next.push(i - COLUMNS);
            }
            if row + 1 < ROWS {
                next.push(i + COLUMNS);
            }
            for n in next {
                if !seen[n] && solid(n) {
                    seen[n] = true;
                    queue.push(n);
                }
            }
        }
        None
    }

    // ---- the pointer ----

    /// A mouse press or a finger landing. Answers whether the globe took it.
    pub fn press(&mut self, at: (f32, f32), finger: Option<u64>) -> bool {
        if pick(Disc::in_area(self.area, self.view.zoom), self.view, at).is_none() && !self.area.contains(at.0, at.1) {
            return false;
        }
        if !self.area.contains(at.0, at.1) {
            return false;
        }
        self.hold = Some(Hold { start: at, last: at, travelled: false, finger });
        true
    }

    /// The pointer moved while pressed: the globe turns under it, the point
    /// that was grabbed staying under the finger as nearly as a sphere lets
    /// it.
    pub fn drag(&mut self, at: (f32, f32)) {
        let Some(hold) = self.hold.as_mut() else {
            return;
        };
        let (dx, dy) = (at.0 - hold.last.0, at.1 - hold.last.1);
        hold.last = at;
        if !hold.travelled && ((at.0 - hold.start.0).hypot(at.1 - hold.start.1)) > TAP_SLOP {
            hold.travelled = true;
        }
        if hold.travelled {
            self.touched = true;
            let r = Disc::in_area(self.area, self.view.zoom).r;
            self.view.longitude = wrap_degrees(self.view.longitude - (dx / r).to_degrees());
            self.view.latitude = (self.view.latitude - (dy / r).to_degrees()).clamp(-85.0, 85.0);
        }
    }

    /// The press let go. A press that never travelled is a tap, and a tap
    /// on the globe picks the place under it.
    pub fn release(&mut self) {
        let Some(hold) = self.hold.take() else {
            return;
        };
        if !hold.travelled {
            self.tap(hold.start);
        }
    }

    /// Picks the place under a point, if the point is on the globe.
    ///
    /// **On the hexagons the place is the hexagon's**, not the point: the
    /// land of its commonest ground nearest its middle (`HexSummary::place`),
    /// so LAND puts the player down on the ground the panel described --
    /// and on land, if the hexagon is land at all, where the point itself
    /// may have been a bay. `landed_near` then looks round that for a coast
    /// to wake on, as it does for any mark.
    pub fn tap(&mut self, at: (f32, f32)) {
        if let Some((latitude, longitude)) = pick(Disc::in_area(self.area, self.view.zoom), self.view, at) {
            self.pick_place(latitude, longitude);
        }
    }

    /// Picks a place as a tap on it would: the place itself, or on the
    /// hexagons the hexagon's landing.
    pub fn pick_place(&mut self, latitude: f32, longitude: f32) {
        self.touched = true;
        self.picked = Some(match self.style {
            PlanetStyle::Hexes => {
                let cell = hex::grid().cell_of(latitude, longitude);
                self.hexes.get(cell).and_then(|h| h.place).unwrap_or_else(|| hex::grid().place_of(cell))
            }
            _ => (latitude, longitude),
        });
    }

    /// The wheel: closer or further, a step a notch.
    pub fn wheel(&mut self, lines: f32) {
        self.touched = true;
        self.view.zoom = (self.view.zoom * 1.15f32.powf(lines)).clamp(1.0, MOST_ZOOM);
    }

    /// A finger, raw: one turns and taps, two pinch. Answers whether the
    /// globe took it -- a finger that lands off the globe is left to be an
    /// ordinary tap on whatever button it landed on.
    pub fn touch(&mut self, id: u64, phase: crate::platform::TouchPhase, at: (f32, f32)) -> bool {
        use crate::platform::TouchPhase;
        match phase {
            TouchPhase::Started => {
                if !self.area.contains(at.0, at.1) {
                    return false;
                }
                self.fingers.retain(|(f, _)| *f != id);
                self.fingers.push((id, at));
                if self.fingers.len() == 2 {
                    // A second finger: the first one's press is a pinch now,
                    // never a tap.
                    if let Some(hold) = self.hold.as_mut() {
                        hold.travelled = true;
                    }
                    let (a, b) = (self.fingers[0].1, self.fingers[1].1);
                    self.pinch = Some((a.0 - b.0).hypot(a.1 - b.1));
                    return true;
                }
                self.press(at, Some(id))
            }
            TouchPhase::Moved => {
                let Some(slot) = self.fingers.iter_mut().find(|(f, _)| *f == id) else {
                    return false;
                };
                slot.1 = at;
                if self.fingers.len() >= 2 {
                    let (a, b) = (self.fingers[0].1, self.fingers[1].1);
                    let apart = (a.0 - b.0).hypot(a.1 - b.1);
                    if let Some(before) = self.pinch {
                        if before > 1e-3 {
                            self.touched = true;
                            self.view.zoom = (self.view.zoom * apart / before).clamp(1.0, MOST_ZOOM);
                        }
                    }
                    self.pinch = Some(apart);
                } else if self.hold.is_some_and(|h| h.finger == Some(id)) {
                    self.drag(at);
                }
                true
            }
            _ => {
                let had = self.fingers.iter().any(|(f, _)| *f == id);
                self.fingers.retain(|(f, _)| *f != id);
                if self.fingers.len() < 2 {
                    self.pinch = None;
                }
                if self.hold.is_some_and(|h| h.finger == Some(id)) {
                    self.release();
                }
                had
            }
        }
    }

}

/// The cell a block of the forming mosaic is drawn as (`Orbit::redraw`),
/// as an index into the block: land or sea by the majority (sea on a tie,
/// so a coast block does not grow the land), then the commonest biome of
/// that, then the cell of it nearest the middle.
fn representative(block: &[&PlanetCell]) -> usize {
    let land = block.iter().filter(|c| c.land).count() * 2 > block.len();
    let mut counts: Vec<(Biome, usize)> = Vec::new();
    for cell in block.iter().filter(|c| c.land == land) {
        match counts.iter_mut().find(|(b, _)| *b == cell.biome) {
            Some((_, n)) => *n += 1,
            None => counts.push((cell.biome, 1)),
        }
    }
    // `max_by_key` keeps the last of equals; reversed, the first seen wins.
    let biome = counts.iter().rev().max_by_key(|(_, n)| *n).map(|(b, _)| *b);
    let middle = block.len() / 2;
    (0..block.len())
        .filter(|&i| block[i].land == land && Some(block[i].biome) == biome)
        .min_by_key(|&i| i.abs_diff(middle))
        .unwrap_or(middle)
}

fn wrap_degrees(longitude: f32) -> f32 {
    (longitude + 180.0).rem_euclid(360.0) - 180.0
}

/// How the globe is lit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Light {
    /// A sun that stays in the world and a night side; `false` is a lamp
    /// over the eye's shoulder that lights every place the eye can see,
    /// which is what choosing a place wants.
    pub night: bool,
    /// How much cloud, nought to one.
    pub clouds: f32,
}

impl Light {
    pub const PICKING: Light = Light { night: false, clouds: 0.0 };
    pub const FORMING: Light = Light { night: true, clouds: 0.55 };
}

/// Cheap smooth noise in three dimensions: a hash at the corners of a unit
/// lattice, blended. Enough for clouds on a globe two hundred cells across.
fn noise3(p: [f32; 3]) -> f32 {
    let floor = [p[0].floor(), p[1].floor(), p[2].floor()];
    let f = [p[0] - floor[0], p[1] - floor[1], p[2] - floor[2]];
    let s = [f[0] * f[0] * (3.0 - 2.0 * f[0]), f[1] * f[1] * (3.0 - 2.0 * f[1]), f[2] * f[2] * (3.0 - 2.0 * f[2])];
    let hash = |x: f32, y: f32, z: f32| {
        let n = (x as i32).wrapping_mul(73_856_093) ^ (y as i32).wrapping_mul(19_349_663) ^ (z as i32).wrapping_mul(83_492_791);
        let n = (n as u32).wrapping_mul(0x2C1B_3C6D) ^ ((n as u32) >> 15);
        (n.wrapping_mul(0x297A_2D39) >> 8) as f32 / (1u32 << 24) as f32
    };
    let mut out = 0.0;
    for (dx, dy, dz) in [(0., 0., 0.), (1., 0., 0.), (0., 1., 0.), (1., 1., 0.), (0., 0., 1.), (1., 0., 1.), (0., 1., 1.), (1., 1., 1.)] {
        let w = (if dx > 0.0 { s[0] } else { 1.0 - s[0] })
            * (if dy > 0.0 { s[1] } else { 1.0 - s[1] })
            * (if dz > 0.0 { s[2] } else { 1.0 - s[2] });
        out += w * hash(floor[0] + dx, floor[1] + dy, floor[2] + dz);
    }
    out
}

/// How much cloud is over a point of the sphere `n` (the planet's frame):
/// the light's own cover, more where the overview is still coarse, drifting
/// on the clock. Shared by every style that draws cloud, so a planet forms
/// under the same weather whichever way it is drawn.
fn cloud_cover(orbit: &Orbit, light: Light, clock: f32, n: [f32; 3], latitude: f32) -> f32 {
    let clouds = light.clouds + (style::UNFORMED_CLOUDS - light.clouds).max(0.0) * orbit.haze_at(latitude);
    let drift = clock * 0.05;
    let q = [n[0] * 3.0 + drift, n[1] * 5.0, n[2] * 3.0 - drift * 0.5];
    let w = noise3(q) * 0.65 + noise3([q[0] * 2.3, q[1] * 2.3, q[2] * 2.3]) * 0.35;
    ((w - (1.0 - clouds)) / 0.25).clamp(0.0, 1.0) * 0.85
}

/// Rounds a colour channel to one of thirty-two levels, so a row of cells
/// whose light differs by nothing the eye can see is one run, not forty.
fn level(v: f32) -> f32 {
    (v.clamp(0.0, 1.0) * 31.0).round() / 31.0
}

/// The globe in `area`: the space behind it, the planet, its air, the names
/// and the landing mark. `area` is remembered by the caller as
/// `Orbit::area`, which is what the pointer is read against.
#[allow(clippy::too_many_arguments)]
pub fn paint_globe(
    p: &mut Painter,
    orbit: &Orbit,
    view: View,
    clock: f32,
    area: Rect,
    light: Light,
    language: Option<Language>,
    label_scale: f32,
) {
    let disc = Disc::in_area(area, view.zoom);
    let mark = orbit.picked.and_then(|(latitude, longitude)| project(disc, view, latitude, longitude)).map(|(at, _)| at);
    let ink = if orbit.style == PlanetStyle::Chart { &chart::NAME_INK } else { &NameInk::SPACE };
    // The names are placed before anything is drawn, because the chart
    // keeps its marks and its hatching out from under them.
    let placed = match language {
        Some(language) => names::place(orbit, view, disc, area, language, label_scale, mark, ink, clock),
        None => Vec::new(),
    };
    match orbit.style {
        PlanetStyle::Pixels => paint_pixels(p, orbit, view, clock, area, disc, light),
        PlanetStyle::Smooth => smooth::paint(p, orbit, view, clock, area, disc, light),
        PlanetStyle::Hexes => hex::paint(p, orbit, view, clock, area, disc, light),
        PlanetStyle::Chart => {
            let boxes: Vec<Rect> = placed.iter().map(|n| n.rect).collect();
            chart::paint(p, orbit, view, area, disc, &boxes);
        }
    }
    names::paint(p, &placed, ink);
    match (mark, orbit.style) {
        // The hexagon is the mark: `hex::paint` rings it.
        (_, PlanetStyle::Hexes) | (None, _) => {}
        (Some(at), PlanetStyle::Chart) => paint_mark_in(p, at, label_scale, chart::MARK_EDGE, chart::MARK_INK),
        (Some(at), _) => paint_mark(p, at, label_scale),
    }
}

/// The colours a name is written in: dark outline and light ink on a
/// planet in space, the other way about on parchment.
pub(crate) struct NameInk {
    pub outline: [f32; 4],
    pub continent: [f32; 3],
    pub sea: [f32; 3],
    pub range: [f32; 3],
    pub country: [f32; 3],
}

impl NameInk {
    const SPACE: NameInk = NameInk {
        outline: style::OUTLINE,
        continent: style::CONTINENT_INK,
        sea: style::SEA_INK,
        range: style::RANGE_INK,
        country: style::COUNTRY_INK,
    };
}

/// The pixel globe: see the module's head.
fn paint_pixels(p: &mut Painter, orbit: &Orbit, view: View, clock: f32, area: Rect, disc: Disc, light: Light) {
    // The cell: a hundred and twenty down the area, whatever its size, so
    // the cost is the screen's and not the zoom's.
    let cell = area.height() / 120.0;
    let rows = (area.height() / cell).ceil() as i32;
    let columns = (area.width() / cell).ceil() as i32;
    // The sun: over the eye's left shoulder while picking; going round the
    // planet once in forty seconds while it forms.
    let sun = if light.night {
        let turn = clock * std::f32::consts::TAU / 40.0;
        let s = [turn.sin() * 0.9, 0.35, turn.cos() * 0.9];
        let n = (s[0] * s[0] + s[1] * s[1] + s[2] * s[2]).sqrt();
        [s[0] / n, s[1] / n, s[2] / n]
    } else {
        [-0.45, 0.55, 0.70]
    };
    let halo = 1.045;
    for j in 0..rows {
        let y0 = area.y0 + j as f32 * cell;
        let y1 = (y0 + cell).min(area.y1);
        let cy = (y0 + y1) / 2.0;
        let mut run: Option<(f32, [f32; 4])> = None;
        let flush = |p: &mut Painter, run: &mut Option<(f32, [f32; 4])>, x_end: f32| {
            if let Some((x_start, colour)) = run.take() {
                if colour[3] > 0.0 {
                    p.quad(Rect::new(x_start, y0, x_end, y1), colour);
                }
            }
        };
        for i in 0..columns {
            let x0 = area.x0 + i as f32 * cell;
            let x1 = (x0 + cell).min(area.x1);
            let cx = (x0 + x1) / 2.0;
            let (u, v) = ((cx - disc.cx) / disc.r, (cy - disc.cy) / disc.r);
            let d = u * u + v * v;
            let colour = if d <= 1.0 {
                let e = [u, v, (1.0 - d).sqrt()];
                let n = from_eye(view, e);
                let latitude = n[1].clamp(-1.0, 1.0).asin().to_degrees();
                let longitude = n[0].atan2(n[2]).to_degrees();
                let mut c = orbit.ground_colour(latitude, longitude);
                let lit = if light.night { n } else { e };
                let lambert = (lit[0] * sun[0] + lit[1] * sun[1] + lit[2] * sun[2]).max(0.0);
                let mut bright = if light.night { 0.12 + 0.95 * lambert.powf(0.7) } else { 0.62 + 0.45 * lambert };
                if light.clouds > 0.0 {
                    let cover = cloud_cover(orbit, light, clock, n, latitude);
                    let k = style::CLOUD;
                    c = [c[0] + (k[0] - c[0]) * cover, c[1] + (k[1] - c[1]) * cover, c[2] + (k[2] - c[2]) * cover];
                }
                // The air, thickest at the rim.
                let air = ((0.35 - e[2]) / 0.35).clamp(0.0, 1.0) * 0.45;
                let k = style::AIR;
                c = [c[0] + (k[0] - c[0]) * air, c[1] + (k[1] - c[1]) * air, c[2] + (k[2] - c[2]) * air];
                if light.night && lambert <= 0.0 {
                    bright = 0.12;
                }
                [level(c[0] * bright), level(c[1] * bright), level(c[2] * bright), 1.0]
            } else if d <= halo * halo {
                // A thin ring of sky round the planet.
                let t = 1.0 - (d.sqrt() - 1.0) / (halo - 1.0);
                [style::HALO[0], style::HALO[1], style::HALO[2], level(style::HALO_ALPHA * t)]
            } else {
                [0.0, 0.0, 0.0, 0.0]
            };
            match run {
                Some((_, current)) if current == colour => {}
                _ => {
                    flush(p, &mut run, x0);
                    run = Some((x0, colour));
                }
            }
        }
        flush(p, &mut run, area.x1);
    }
}

/// The landing mark: a thin cross, dark ink on a light edge so it reads on
/// sea, on sand and on ice. A cross because the owner asked for "just a
/// cross" -- the first mark was a red square on a stick, which hid the
/// very coast it was put on.
fn paint_mark(p: &mut Painter, at: (f32, f32), scale: f32) {
    paint_mark_in(p, at, scale, style::MARK_EDGE, style::MARK_INK);
}

/// The cross in two given inks: the chart's is red on paper.
fn paint_mark_in(p: &mut Painter, (x, y): (f32, f32), scale: f32, edge: [f32; 4], ink: [f32; 4]) {
    let arm = 0.03 * scale.max(0.8);
    for (width, colour) in [(0.014 * scale.max(0.8), edge), (0.006 * scale.max(0.8), ink)] {
        for (dx, dy) in [(1.0f32, 1.0f32), (1.0, -1.0)] {
            bar(p, (x - dx * arm, y - dy * arm), (x + dx * arm, y + dy * arm), width, colour);
        }
    }
}

/// A straight bar `width` thick from one point to another: two triangles.
fn bar(p: &mut Painter, a: (f32, f32), b: (f32, f32), width: f32, colour: [f32; 4]) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length = dx.hypot(dy).max(1e-6);
    let (nx, ny) = (-dy / length * width / 2.0, dx / length * width / 2.0);
    let corners = [(a.0 + nx, a.1 + ny), (b.0 + nx, b.1 + ny), (b.0 - nx, b.1 - ny), (a.0 - nx, a.1 - ny)];
    for i in [0, 1, 2, 0, 2, 3] {
        p.vertices.push(crate::ui::hotbar::HotbarVertex {
            position: [corners[i].0, corners[i].1],
            uv: [0.0, 0.0],
            tex_layer: crate::ui::hotbar::UNTEXTURED,
            tint: colour,
        });
    }
}

/// What the globe stands in front of, in the style it is drawn in: space,
/// or -- behind the chart -- the dark of a desk, because stars round a
/// parchment globe read as two pictures stuck together.
pub fn paint_backdrop(p: &mut Painter, area: Rect, planet: PlanetStyle) {
    match planet {
        PlanetStyle::Chart => chart::paint_desk(p, area),
        _ => paint_space(p, area),
    }
}

/// The plate the hint is written on: the night's blue over space, the
/// desk's brown under the chart.
pub fn plate(planet: PlanetStyle) -> [f32; 4] {
    match planet {
        PlanetStyle::Chart => chart::PLATE,
        _ => style::PLATE,
    }
}

/// The space behind the globe: near black, and a scatter of stars that does
/// not move.
pub fn paint_space(p: &mut Painter, area: Rect) {
    p.quad(area, style::SPACE);
    let mut state = 0x5EED_u32;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state as f32 / u32::MAX as f32
    };
    for _ in 0..140 {
        let (x, y, b) = (next(), next(), next());
        let s = 0.003 + 0.004 * b;
        let at = (area.x0 + x * area.width(), area.y0 + y * area.height());
        let shine = 0.35 + 0.6 * b;
        let k = style::STAR;
        p.quad(Rect::new(at.0 - s, at.1 - s, at.0 + s, at.1 + s), [k[0] * shine, k[1] * shine, k[2] * shine, 1.0]);
    }
}

// ---- what the panel says about a place ----

/// A temperature in the player's words. The overview's temperature is the
/// climate at sea level, nought at the poles to one at the equator.
pub fn warmth(temperature: f32) -> Msg {
    match temperature {
        t if t < 0.2 => Msg::OrbitFreezing,
        t if t < 0.4 => Msg::OrbitCold,
        t if t < 0.6 => Msg::OrbitMild,
        t if t < 0.8 => Msg::OrbitWarm,
        _ => Msg::OrbitHot,
    }
}

/// Rain in the player's words, the same way.
pub fn wetness(rainfall: f32) -> Msg {
    match rainfall {
        r if r < 0.2 => Msg::OrbitParched,
        r if r < 0.4 => Msg::OrbitDry,
        r if r < 0.6 => Msg::OrbitSomeRain,
        r if r < 0.8 => Msg::OrbitWet,
        _ => Msg::OrbitSoaked,
    }
}

/// How far a latitude is from the equator, in degrees and in a walk: the
/// walk from this planet's own size and the client's walking speed, as the
/// new-world form's size row reckons it. Two lines, because together they
/// are wider than the panel on a phone; the walk is `None` on the equator.
///
/// **The walk says what it is from**, the equator: the first picture said
/// "1 hours' walk" with nothing after it, and the owner could not tell what
/// it measured. The count is declined in Russian and Polish
/// (`lang::counted`): 1 час, 2 часа, 5 часов.
pub fn from_the_equator(latitude: f32, size: PlanetSize, language: Language) -> (String, Option<String>) {
    let degrees = latitude.abs().round() as i32;
    let side = if degrees == 0 {
        return (language.text(Msg::OrbitOnEquator).to_string(), None);
    } else if latitude > 0.0 {
        Msg::OrbitNorth
    } else {
        Msg::OrbitSouth
    };
    let blocks = f64::from(latitude.abs()) / 360.0 * f64::from(size.circumference());
    let hours = blocks / WALKING_SPEED / 3600.0;
    let amount = if hours < 1.0 {
        language.text(Msg::OrbitWalkUnderHour).to_string()
    } else {
        let (n, one, many) = if hours < 24.0 {
            (hours.round() as u64, Msg::OrbitHour, Msg::OrbitHours)
        } else {
            ((hours / 24.0).round() as u64, Msg::OrbitDay, Msg::OrbitDays)
        };
        let word = match language {
            Language::English | Language::SimpleEnglish if n == 1 => language.text(one),
            _ => crate::ui::lang::counted(language, n, many),
        };
        format!("{n} {word}")
    };
    (language.text(side).replace("{}", &degrees.to_string()), Some(language.text(Msg::OrbitWalkFrom).replace("{}", &amount)))
}

/// What lies within a day's walk of a place, by the overview: the sea, the
/// mountains, forest, desert, ice, marsh, open grass -- each said once, in
/// the order a player planning a first week would ask. A day is twelve
/// hours at walking speed; on a small planet that is most of a hemisphere,
/// so the look is held to four overview cells either way.
///
/// **Measured on the ball** (`arc`, and a step east widened by the cosine of
/// the latitude): on a globe that is the world's own geometry, a day's walk
/// east at sixty degrees covering twice the longitude it does at the
/// equator; on a cylinder it is the picture's, and the reach near the
/// poles a little short of the walk.
///
/// No rivers and no animals: the overview leaves the rivers out
/// (`planet_overview`), and what lives in a country is decided where its
/// chunks are made. The panel says only what the overview knows.
pub fn nearby(orbit: &Orbit, latitude: f32, longitude: f32) -> Vec<Msg> {
    let day = 12.0 * 3600.0 * WALKING_SPEED;
    let degrees = (day / f64::from(orbit.size.circumference()) * 360.0) as f32;
    let cell = 180.0 / ROWS as f32;
    let reach = degrees.clamp(cell, cell * 4.0);
    let mut seen = [false; 7];
    let steps = (reach / cell).ceil() as i32;
    for dy in -steps..=steps {
        for dx in -steps..=steps {
            let lat = latitude + dy as f32 * cell;
            let lon = longitude + dx as f32 * cell / lat.to_radians().cos().max(0.2);
            if crate::ui::orbit::arc(latitude, longitude, lat, lon) > reach {
                continue;
            }
            let Some(c) = orbit.cell_at(lat.clamp(-89.9, 89.9), lon) else { continue };
            let slot = match c.biome {
                _ if !c.land && c.biome != Biome::IceSheet => 0,
                Biome::Mountains | Biome::SnowyPeaks => 1,
                Biome::Forest | Biome::Taiga | Biome::BirchForest => 2,
                Biome::Desert => 3,
                Biome::IceSheet | Biome::Tundra => 4,
                Biome::Swamp | Biome::Bog => 5,
                Biome::Plains | Biome::Savanna => 6,
                _ => continue,
            };
            seen[slot] = true;
        }
    }
    [
        Msg::OrbitNearSea,
        Msg::OrbitNearMountains,
        Msg::OrbitNearForest,
        Msg::OrbitNearDesert,
        Msg::OrbitNearIce,
        Msg::OrbitNearMarsh,
        Msg::OrbitNearGrass,
    ]
    .into_iter()
    .zip(seen)
    .filter_map(|(msg, here)| here.then_some(msg))
    .collect()
}

/// The angle between two places, in degrees.
pub fn arc(lat_a: f32, lon_a: f32, lat_b: f32, lon_b: f32) -> f32 {
    primitive_shared::placenames::arc_degrees((lat_a, lon_a), (lat_b, lon_b))
}

#[cfg(test)]
#[path = "orbit_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "orbit_chart_tests.rs"]
mod chart_tests;
