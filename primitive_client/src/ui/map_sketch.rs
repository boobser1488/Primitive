//! The map as a sketch: ink and wash on paper, drawn a tile at a time and
//! kept.
//!
//! ## What it replaced, and why the work moved
//!
//! The map used to be flat colour: one quad for every run of one ground
//! along a row of cells, laid out again every time the view moved. That
//! is cheap per cell and it is a monitor's picture -- squares of colour,
//! "пиксели монитора" -- and the owner asked for a sketch on paper
//! instead: a coast inked and echoed out into the water, the sea hatched,
//! hills drawn as roofs of strokes, woods as crowns, rivers as thin lines,
//! the walk dotted across it, all in sepia with a little watercolour.
//!
//! None of that is a quad a cell. A coast is a line at a *distance* from
//! the land; hatching is a row every few pixels that fades out away from
//! the shore; a crown is a stamp placed where the wood is. That is work a
//! pixel, and a map that redid it every time it moved would be a map that
//! stutters under a finger -- which is exactly when it is being read.
//!
//! So the land is cut into **tiles**, each drawn once on the processor
//! (`draw_tile`), uploaded once into a texture array the interface pipeline
//! can sample (`engine::map_paper`), and kept (`Sketchbook`). A moving map
//! is then a few dozen textured quads over a sheet of paper, and a drag
//! costs what a few dozen quads cost.
//!
//! Rejected: **drawing the sketch in the fragment shader** from a texture
//! of the columns. The phone would pay for every distance, every hatch row
//! and every stamp placement on every pixel of every frame, for a picture
//! that does not change; and the drawing would live in WGSL, out of reach
//! of `ui::snapshot`, which is how a picture is argued about here.
//! Rejected: **one picture of the whole page**, drawn whenever the view
//! changes. A drag changes the view every frame.
//!
//! ## Levels
//!
//! A tile is always [`TILE`] texels a side. At level 0 it covers 4 blocks
//! (sixty-four texels a block, a camp drawn the size of the page), and each
//! level up covers twice as much. The view takes the level whose texels are
//! nearest the screen's own pixels, so a tile is never stretched or
//! squeezed by more than about one and a half -- and a stroke the width of
//! a pen is the width of a pen at every zoom. Stamps and hatching are laid
//! out in a level's own pixels, which is what a cartographer's symbols
//! are: a hill is a hill-sized mark whatever the scale.
//!
//! ## Everything is anchored to the world
//!
//! Every pattern -- the hatch rows, the dashes in them, where a crown
//! falls, which mountain is which -- is a function of the world position
//! of the pixel at that level, never of which tile it is in. That is what
//! makes two tiles meet without a seam, and it is what
//! `two_tiles_side_by_side_are_one_picture` holds them to: a region drawn
//! as one and the same region drawn as two tiles are the same pixels.
//!
//! ## What is cached, and when it is drawn again
//!
//! A tile is drawn again only when the ground under it changed: a chunk
//! surveyed for the first time or after an edit, or the server telling the
//! player they have walked somewhere new (`ExploredMap::take_changes`). A
//! tile with nothing walked in it is not drawn at all and costs no room.
//! Drawing is rationed like every other streaming phase (`streaming_budget`
//! in `lib.rs`): nearest the middle of the view first, a slice of the
//! frame at most.
//!
//! ## A page is shown whole or not at all
//!
//! A tile that has been drawn is not on the page yet: it is *published*
//! only when every tile the view wants is drawn (`Sketchbook::prepare`),
//! and until then the page goes on showing the last whole page there was
//! -- the old level, stretched or squeezed to the new zoom
//! (`map_screen::paint`).
//!
//! It used to put each tile on the page the moment it was drawn, with the
//! coarser tile over it standing in for the ones not drawn yet. On a zoom
//! in that was a blurred page sharpening a square at a time; on a zoom
//! out no coarser tile was kept, so it was paper with the land arriving a
//! square at a time -- "при приближении и отдалении она как будто
//! подгружается кусками". Rejected: **raising the budget while a zoom
//! settles**, which only shortens the pieces; and **drawing the next level
//! in advance**, which for a zoom in is four times the tiles of the page
//! on show, and the card holds [`SLOTS`] of them.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use crate::logic::map::{byte_height, ExploredMap, Ground};

/// Texels along one side of a tile.
pub const TILE: usize = 256;
/// Blocks along one side of a tile at level 0.
///
/// **Four, and it was thirty-two.** Eight texels a block was the finest
/// there was, and the map zooms in to forty-three screen pixels a block on
/// a 1080-line window (`map_screen::MAX_SCALE`): every step past the third
/// was the same tile stretched -- five and a half times at the last --
/// and the owner's word for it was "карта выглядит в низком разрешении".
/// Three levels finer reach sixty-four texels a block, a texel a pixel at
/// the closest zoom on a 1440-line window too
/// (`every_zoom_the_map_reaches_is_drawn_about_a_texel_a_pixel`).
const LEVEL0_BLOCKS: i32 = 4;
/// How many levels there are. Level 9 is two blocks a texel at a quarter
/// of the coarsest zoom anybody reaches on the smallest window; the map
/// asks for a coarser level only when the finer one would not fit.
pub const LEVELS: u8 = 10;

/// The layers of the map's texture array: the paper, the ink sheet, then
/// the tiles.
pub const PAPER_LAYER: u32 = 0;
pub const INK_LAYER: u32 = 1;
const FIRST_TILE_LAYER: u32 = 2;
/// How many tiles are kept at once. A 2400-pixel-wide phone map at the
/// worst level boundary shows about seventy, and a tile is a quarter of a
/// megabyte: ninety-six is 24 MB, which is the whole of the budget the map
/// is given on a device that shares its memory with everything else.
pub const SLOTS: usize = 96;
/// The size of the array, in layers.
pub const LAYERS: u32 = FIRST_TILE_LAYER + SLOTS as u32;
/// A `tex_layer` at or above this is a layer of the map's array --
/// `MAP_BASE + layer`. Far above any atlas or font layer (those are a few
/// thousand at most) and below `UNTEXTURED`, which `hotbar.wgsl` tests
/// first. Must match `MAP_BASE` in that file.
pub const MAP_BASE: u32 = 0xFFF0_0000;

/// How far past its own edges a tile looks at the ground, in its own
/// texels. Every distance the drawing measures -- the coast's echoes, the
/// hatching's reach, the fade at the edge of the known, a stamp's half
/// width -- is shorter than this, which is what lets a tile be drawn
/// without its neighbours and still meet them.
const MARGIN_PX: f32 = 64.0;
/// How far out from the shore the drawing measures, in texels: past this
/// the sea is simply "far from land". Kept under the margin with a cell
/// to spare for the softening, so every tile measures it alike.
const SHORE_REACH_PX: f32 = 40.0;
/// Water wider than twice this, in texels, is a sea or a lake big
/// enough on the page to be drawn as one -- echoed and scalloped. A pond
/// a finger across with rings round it inside was a target, not a pond.
const WIDE_PX: f32 = 26.0;
/// Narrower than this, in blocks, water is a river: banks inked, no
/// hatching and no scallops. A brook through a meadow drawn as a sea
/// would be a ribbon of hatching across the page.
const RIVER_BLOCKS: f32 = 4.0;
/// How far the wash fades in from the edge of what is known, in texels:
/// the "лёгкий туман по краю", the sketch thinning out into bare paper
/// rather than stopping at a line.
const FADE_PX: f32 = 18.0;

/// Blocks along one side of a tile at `level`.
pub fn blocks_across(level: u8) -> i32 {
    LEVEL0_BLOCKS << level
}

/// Texels a block at `level`: sixty-four at level 0, eight at level 3, a
/// half at level 7.
pub fn texels_per_block(level: u8) -> f32 {
    TILE as f32 / blocks_across(level) as f32
}

/// The level whose texels are nearest `pixels_per_block` screen pixels,
/// in the ratio rather than the difference -- a tile half as sharp as the
/// screen and one twice as sharp are equally far off.
pub fn level_for(pixels_per_block: f32) -> u8 {
    if !(pixels_per_block.is_finite() && pixels_per_block > 0.0) {
        return 0;
    }
    let ideal = (texels_per_block(0) / pixels_per_block).log2().round();
    ideal.clamp(0.0, f32::from(LEVELS - 1)) as u8
}

/// One tile: its level, and which square of the world it is at that level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TileKey {
    pub level: u8,
    pub x: i32,
    pub z: i32,
}

impl TileKey {
    /// The block at the tile's north-west corner.
    pub fn origin(self) -> (i32, i32) {
        let b = blocks_across(self.level);
        (self.x * b, self.z * b)
    }
}

/// Every tile at `level` that a world rectangle touches, nearest its
/// middle first -- the order they are drawn in, so the place the player
/// is looking at sharpens first.
pub fn tiles_over(level: u8, (x0, z0, x1, z1): (f32, f32, f32, f32)) -> Vec<TileKey> {
    let b = blocks_across(level) as f32;
    let (tx0, tx1) = ((x0 / b).floor() as i32, ((x1 / b).ceil() as i32 - 1).max((x0 / b).floor() as i32));
    let (tz0, tz1) = ((z0 / b).floor() as i32, ((z1 / b).ceil() as i32 - 1).max((z0 / b).floor() as i32));
    let (mx, mz) = ((x0 + x1) / 2.0 / b - 0.5, (z0 + z1) / 2.0 / b - 0.5);
    let mut keys: Vec<TileKey> = (tz0..=tz1)
        .flat_map(|z| (tx0..=tx1).map(move |x| TileKey { level, x, z }))
        .collect();
    keys.sort_by(|a, b| {
        let d = |k: &TileKey| (k.x as f32 - mx).powi(2) + (k.z as f32 - mz).powi(2);
        d(a).partial_cmp(&d(b)).unwrap_or(std::cmp::Ordering::Equal)
    });
    keys
}

// ---- colour ----

/// sRGB byte to linear light, the way an `Rgba8UnormSrgb` fetch reads it.
fn linear(byte: u8) -> f32 {
    let c = f32::from(byte) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn srgb_byte(value: f32) -> u8 {
    let c = value.clamp(0.0, 1.0);
    let encoded = if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    (encoded * 255.0).round() as u8
}

fn rgb(bytes: [u8; 3]) -> [f32; 3] {
    [linear(bytes[0]), linear(bytes[1]), linear(bytes[2])]
}

/// The paper's own colour, which a texel with nothing on it is given so
/// that filtering at the edge of the drawing blends towards the paper it
/// lies on rather than towards black.
const PAPER: [u8; 3] = [229, 214, 182];
/// Sepia ink: the coast, the hills' strokes, the hatching on a slope.
const INK: [u8; 3] = [66, 47, 32];
/// The ink water is drawn in: the same pen, dipped in something bluer.
const WATER_INK: [u8; 3] = [54, 72, 90];
/// What is built: a brick-brown hatch.
const BUILT_INK: [u8; 3] = [112, 58, 38];

/// The watercolour a ground is washed with, and how heavily. Muted, and
/// apart in lightness as well as hue -- the old palette's rule, for its
/// reason: a map read by somebody who cannot tell green from brown still
/// separates wood from field.
fn wash(ground: Ground) -> ([u8; 3], f32) {
    match ground {
        Ground::Unseen => ([0, 0, 0], 0.0),
        Ground::Water => ([126, 156, 168], 0.52),
        Ground::Sand => ([224, 198, 142], 0.42),
        Ground::Grass => ([178, 184, 122], 0.40),
        Ground::Forest => ([124, 148, 98], 0.50),
        Ground::Snow => ([247, 245, 238], 0.70),
        Ground::Rock => ([166, 154, 134], 0.46),
        Ground::Soil => ([186, 150, 108], 0.42),
        Ground::Built => ([180, 112, 82], 0.48),
    }
}

// ---- noise ----

fn hash(a: i32, b: i32, salt: u32) -> u32 {
    let mut h = (a as u32).wrapping_mul(0x8da6_b343) ^ (b as u32).wrapping_mul(0xd816_3841) ^ salt.wrapping_mul(0xcb1a_b31f);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297a_2d39);
    h ^= h >> 15;
    h
}

fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / 16_777_216.0
}

/// Smooth noise on a lattice `cell` apart: the unevenness of a wash, the
/// ragged reach of a fade. Never used for anything a single texel shows.
fn value_noise(x: f32, z: f32, cell: f32, salt: u32) -> f32 {
    let (fx, fz) = (x / cell, z / cell);
    let (x0, z0) = (fx.floor(), fz.floor());
    let (tx, tz) = (fx - x0, fz - z0);
    let (tx, tz) = (tx * tx * (3.0 - 2.0 * tx), tz * tz * (3.0 - 2.0 * tz));
    let (ix, iz) = (x0 as i32, z0 as i32);
    let at = |dx: i32, dz: i32| unit(hash(ix + dx, iz + dz, salt));
    let top = at(0, 0) * (1.0 - tx) + at(1, 0) * tx;
    let bottom = at(0, 1) * (1.0 - tx) + at(1, 1) * tx;
    top * (1.0 - tz) + bottom * tz
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

// ---- the sheets ----

/// One stamp of the ink sheet, as premultiplied linear light, at two
/// sizes: its own 32 texels and a box-filtered 16 for the small marks, so
/// a crown drawn twelve texels wide is not a 32-texel crown sampled at a
/// third of its texels.
struct Stamp {
    full: Vec<[f32; 4]>,
    half: Vec<[f32; 4]>,
}

/// Where each mark is on the ink sheet: its cell, eight to a row.
pub mod cell {
    pub const MOUNTAIN: usize = 0;
    pub const SNOWY: usize = 4;
    pub const CROWN: usize = 8;
    pub const FIR: usize = 12;
    pub const BUSH: usize = 14;
    pub const TUFT: usize = 16;
    pub const CAIRN: usize = 24;
    pub const BLAZE: usize = 25;
    pub const BAG: usize = 26;
    pub const SPAWN: usize = 27;
}

/// Texels a side of one cell of the ink sheet.
const CELL: usize = 32;

/// Where a cell of the ink sheet is, as `(u0, v0, u1, v1)` on its layer --
/// half a texel in from each edge, so filtering never reaches the cell
/// beside it.
pub fn ink_uv(index: usize) -> (f32, f32, f32, f32) {
    let side = TILE as f32;
    let (x, y) = ((index % 8 * CELL) as f32, (index / 8 * CELL) as f32);
    ((x + 0.5) / side, (y + 0.5) / side, (x + CELL as f32 - 0.5) / side, (y + CELL as f32 - 0.5) / side)
}

struct Sheets {
    stamps: Vec<Stamp>,
}

fn decode(bytes: &[u8]) -> image::RgbaImage {
    image::load_from_memory(bytes).expect("a map sheet compiled into the game").to_rgba8()
}

/// The paper, as the game ships it: `tools/textures/draw_map_sheets.py`.
pub fn paper() -> image::RgbaImage {
    decode(crate::embedded::MAP_PAPER)
}

/// The ink sheet, as the game ships it.
pub fn ink() -> image::RgbaImage {
    decode(crate::embedded::MAP_INK)
}

fn sheets() -> &'static Sheets {
    static SHEETS: OnceLock<Sheets> = OnceLock::new();
    SHEETS.get_or_init(|| {
        let ink = ink();
        let stamps = (0..64)
            .map(|index| {
                let (ox, oy) = ((index % 8 * CELL) as u32, (index / 8 * CELL) as u32);
                let full: Vec<[f32; 4]> = (0..CELL * CELL)
                    .map(|i| {
                        let p = ink.get_pixel(ox + (i % CELL) as u32, oy + (i / CELL) as u32).0;
                        let a = f32::from(p[3]) / 255.0;
                        [linear(p[0]) * a, linear(p[1]) * a, linear(p[2]) * a, a]
                    })
                    .collect();
                let h = CELL / 2;
                let half = (0..h * h)
                    .map(|i| {
                        let (x, y) = (i % h * 2, i / h * 2);
                        let mut sum = [0.0; 4];
                        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                            let t = full[(y + dy) * CELL + x + dx];
                            for c in 0..4 {
                                sum[c] += t[c] * 0.25;
                            }
                        }
                        sum
                    })
                    .collect();
                Stamp { full, half }
            })
            .collect();
        Sheets { stamps }
    })
}

// ---- the fields a tile is drawn from ----

const FAR: f64 = 1e20;

/// Exact Euclidean distance, in cells, from every cell of an `n`-square
/// grid to the nearest cell where `mask` is set (Felzenszwalb and
/// Huttenlocher: two passes of a one-dimensional lower envelope).
///
/// Rejected: a chamfer distance. Its octagons are where the coast's
/// echoes would show corners, and an echo is the line a reader's eye runs
/// along.
fn distance(mask: &[bool], n: usize) -> Vec<f32> {
    let mut grid: Vec<f64> = mask.iter().map(|&m| if m { 0.0 } else { FAR }).collect();
    let mut f = vec![0.0f64; n];
    let mut d = vec![0.0f64; n];
    let mut v = vec![0usize; n];
    let mut z = vec![0.0f64; n + 1];
    for x in 0..n {
        for y in 0..n {
            f[y] = grid[y * n + x];
        }
        envelope(&f, &mut d, &mut v, &mut z);
        for y in 0..n {
            grid[y * n + x] = d[y];
        }
    }
    for y in 0..n {
        f.copy_from_slice(&grid[y * n..(y + 1) * n]);
        envelope(&f, &mut d, &mut v, &mut z);
        grid[y * n..(y + 1) * n].copy_from_slice(&d);
    }
    grid.into_iter().map(|g| if g >= FAR * 0.5 { 1e6 } else { g.sqrt() as f32 }).collect()
}

fn envelope(f: &[f64], d: &mut [f64], v: &mut [usize], z: &mut [f64]) {
    let n = f.len();
    let mut k = 0usize;
    v[0] = 0;
    z[0] = f64::NEG_INFINITY;
    z[1] = f64::INFINITY;
    for q in 1..n {
        let mut s;
        loop {
            let p = v[k];
            s = ((f[q] + (q * q) as f64) - (f[p] + (p * p) as f64)) / (2.0 * (q as f64 - p as f64));
            if s <= z[k] && k > 0 {
                k -= 1;
            } else {
                break;
            }
        }
        k += 1;
        v[k] = q;
        z[k] = s;
        z[k + 1] = f64::INFINITY;
    }
    k = 0;
    for (q, out) in d.iter_mut().enumerate() {
        while z[k + 1] < q as f64 {
            k += 1;
        }
        let p = v[k];
        *out = (q as f64 - p as f64).powi(2) + f[p];
    }
}

/// A three-by-three average, edges held.
fn soften(field: &[f32], n: usize) -> Vec<f32> {
    let mut out = vec![0.0; n * n];
    for y in 0..n {
        for x in 0..n {
            let mut sum = 0.0;
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    let sx = (x as i32 + dx).clamp(0, n as i32 - 1) as usize;
                    let sy = (y as i32 + dy).clamp(0, n as i32 - 1) as usize;
                    sum += field[sy * n + sx];
                }
            }
            out[y * n + x] = sum / 9.0;
        }
    }
    out
}

/// Everything a tile is drawn from: the ground sampled on a grid a little
/// bigger than the tile, and the distances measured on it.
struct Ground2 {
    n: usize,
    /// Texels a grid cell.
    cell_px: f32,
    /// Grid cells of margin on each side.
    margin: usize,
    ground: Vec<Ground>,
    /// Signed distance to the shore, in cells: positive in the water.
    coast: Vec<f32>,
    /// One where water is part of something wider than a river.
    open: Vec<f32>,
    /// One where water is wide enough on the page to be echoed and
    /// scalloped (`WIDE_PX`).
    wide: Vec<f32>,
    /// Distance from the nearest column nobody has walked to, in cells.
    known: Vec<f32>,
    /// The heights, softened, in blocks.
    height: Vec<f32>,
    /// Blocks a grid cell.
    stride: f32,
    /// One where something was built.
    built: Vec<f32>,
    /// One under a wood, softened like `built`: how much of a texel is
    /// under the trees, for the hatching that stays off them.
    forest: Vec<f32>,
    /// The wash, premultiplied: what each cell is painted with.
    wash: Vec<[f32; 4]>,
}

impl Ground2 {
    fn bilinear(&self, field: &[f32], fx: f32, fz: f32) -> f32 {
        let n = self.n;
        let fx = fx.clamp(0.0, (n - 1) as f32);
        let fz = fz.clamp(0.0, (n - 1) as f32);
        let (x0, z0) = (fx.floor() as usize, fz.floor() as usize);
        let (x1, z1) = ((x0 + 1).min(n - 1), (z0 + 1).min(n - 1));
        let (tx, tz) = (fx - x0 as f32, fz - z0 as f32);
        let top = field[z0 * n + x0] * (1.0 - tx) + field[z0 * n + x1] * tx;
        let bottom = field[z1 * n + x0] * (1.0 - tx) + field[z1 * n + x1] * tx;
        top * (1.0 - tz) + bottom * tz
    }

    fn wash_at(&self, fx: f32, fz: f32) -> [f32; 4] {
        let n = self.n;
        let fx = fx.clamp(0.0, (n - 1) as f32);
        let fz = fz.clamp(0.0, (n - 1) as f32);
        let (x0, z0) = (fx.floor() as usize, fz.floor() as usize);
        let (x1, z1) = ((x0 + 1).min(n - 1), (z0 + 1).min(n - 1));
        let (tx, tz) = (fx - x0 as f32, fz - z0 as f32);
        let mut out = [0.0; 4];
        for (i, w) in [
            (z0 * n + x0, (1.0 - tx) * (1.0 - tz)),
            (z0 * n + x1, tx * (1.0 - tz)),
            (z1 * n + x0, (1.0 - tx) * tz),
            (z1 * n + x1, tx * tz),
        ] {
            for (o, c) in out.iter_mut().zip(self.wash[i]) {
                *o += c * w;
            }
        }
        out
    }

    /// The ground in the cell under a texel of the tile.
    fn ground_at(&self, px: f32, pz: f32) -> Ground {
        let x = ((px / self.cell_px).floor() as i32 + self.margin as i32).clamp(0, self.n as i32 - 1) as usize;
        let z = ((pz / self.cell_px).floor() as i32 + self.margin as i32).clamp(0, self.n as i32 - 1) as usize;
        self.ground[z * self.n + x]
    }

    /// A texel's position on the grid, for `bilinear`: cell centres at
    /// whole numbers.
    fn grid(&self, px: f32, pz: f32) -> (f32, f32) {
        (px / self.cell_px + self.margin as f32 - 0.5, pz / self.cell_px + self.margin as f32 - 0.5)
    }
}

/// Samples and measures the ground for the region of `size` texels whose
/// north-west texel is `origin` (in the level's own texels, counted from
/// the world's origin). `None` if nothing in the region proper is known.
fn survey(map: &ExploredMap, level: u8, origin: (i64, i64), size: usize) -> Option<Ground2> {
    let tpb = texels_per_block(level);
    // A grid cell is a block until a block is smaller than a texel, and
    // then a power of two of them -- lined up with the world's own grid,
    // which is what kept the old map's coast from boiling when it moved.
    let stride = (1.0 / tpb).max(1.0) as i32;
    let cell_px = tpb * stride as f32;
    let margin = (MARGIN_PX / cell_px).ceil() as usize + 2;
    let across = (size as f32 / cell_px).ceil() as usize;
    let n = across + 2 * margin;
    let x0 = (origin.0 as f64 / f64::from(tpb)).floor() as i32 - margin as i32 * stride;
    let z0 = (origin.1 as f64 / f64::from(tpb)).floor() as i32 - margin as i32 * stride;
    let samples = map.sample(x0, z0, stride, n, n);

    let inside = |i: usize| {
        let (x, z) = (i % n, i / n);
        (margin..margin + across).contains(&x) && (margin..margin + across).contains(&z)
    };
    if !samples.iter().enumerate().any(|(i, s)| s.is_some() && inside(i)) {
        return None;
    }

    let ground: Vec<Ground> = samples.iter().map(|s| s.map_or(Ground::Unseen, |(g, _)| g)).collect();
    let water: Vec<bool> = ground.iter().map(|&g| g == Ground::Water).collect();
    let land: Vec<bool> = ground.iter().map(|&g| g != Ground::Water && g != Ground::Unseen).collect();
    let unknown: Vec<bool> = ground.iter().map(|&g| g == Ground::Unseen).collect();
    let to_land = distance(&land, n);
    let to_water = distance(&water, n);
    let known = distance(&unknown, n);

    // The shore as a signed distance, zero half way between a wet cell and
    // a dry one. Ground nobody walked counts as open water here: the line
    // it makes against the land is faded out with everything else at the
    // edge of the known, and counting it as land would draw a coast round
    // every unwalked lake bed.
    let coast: Vec<f32> = (0..n * n)
        .map(|i| if land[i] { 0.5 - to_water[i] } else { (to_land[i] - 0.5).min(SHORE_REACH_PX / cell_px) })
        .collect();
    // Smoothed where a cell is two texels or more, which rounds the
    // block-stair of a voxel shore into the line a pen would draw along
    // it. At a texel a cell there is no stair to see.
    let coast = if cell_px >= 2.0 { soften(&coast, n) } else { coast };

    // Open water: within a river's half-width of somewhere more than a
    // river's half-width from land -- the opening of the water by a disc,
    // which keeps a lake's own edges and loses a brook entirely.
    let reach = (RIVER_BLOCKS / 2.0 / stride as f32).max(1.0);
    let deep: Vec<bool> = (0..n * n).map(|i| water[i] && to_land[i] > reach).collect();
    let near_deep = distance(&deep, n);
    let open: Vec<f32> = (0..n * n).map(|i| if water[i] && near_deep[i] <= reach + 0.5 { 1.0 } else { 0.0 }).collect();
    let open = soften(&open, n);
    // Wide water, the same opening by a bigger disc measured on the page.
    let wide_reach = (WIDE_PX / cell_px).max(reach + 1.0);
    let very: Vec<bool> = (0..n * n).map(|i| water[i] && to_land[i] > wide_reach).collect();
    let near_very = distance(&very, n);
    let wide: Vec<f32> = (0..n * n).map(|i| if water[i] && near_very[i] <= wide_reach + 0.5 { 1.0 } else { 0.0 }).collect();
    let wide = soften(&wide, n);

    // Heights, with the unknown standing at the height of the known beside
    // it rather than at zero: a cliff at the edge of every walk would be
    // hatched as one.
    let mut height: Vec<f32> = samples.iter().map(|s| s.map_or(f32::NAN, |(_, h)| byte_height(h))).collect();
    for _ in 0..3 {
        let copy = height.clone();
        for i in 0..n * n {
            if copy[i].is_nan() {
                let (x, z) = ((i % n) as i32, (i / n) as i32);
                let (mut sum, mut count) = (0.0, 0);
                for (dx, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                    let (sx, sz) = (x + dx, z + dz);
                    if sx >= 0 && sz >= 0 && (sx as usize) < n && (sz as usize) < n {
                        let h = copy[sz as usize * n + sx as usize];
                        if !h.is_nan() {
                            sum += h;
                            count += 1;
                        }
                    }
                }
                if count > 0 {
                    height[i] = sum / count as f32;
                }
            }
        }
    }
    let height: Vec<f32> = height.into_iter().map(|h| if h.is_nan() { 64.0 } else { h }).collect();
    let height = soften(&soften(&height, n), n);

    let built: Vec<f32> = ground.iter().map(|&g| if g == Ground::Built { 1.0 } else { 0.0 }).collect();
    let built = if cell_px >= 2.0 { soften(&built, n) } else { built };
    let forest: Vec<f32> = ground.iter().map(|&g| if g == Ground::Forest { 1.0 } else { 0.0 }).collect();
    let forest = if cell_px >= 2.0 { soften(&forest, n) } else { forest };

    let wash: Vec<[f32; 4]> = ground
        .iter()
        .map(|&g| {
            let (colour, alpha) = wash(g);
            let c = rgb(colour);
            [c[0] * alpha, c[1] * alpha, c[2] * alpha, alpha]
        })
        .collect();
    // Softened like the shore, so a meadow speckled with single cells of
    // snow or sand is washed as a meadow going pale, not as a scatter of
    // squares -- the "пиксели монитора" this drawing is for getting rid of.
    let wash = if cell_px >= 2.0 {
        let channel = |c: usize| soften(&wash.iter().map(|w| w[c]).collect::<Vec<f32>>(), n);
        let (r, g, b, a) = (channel(0), channel(1), channel(2), channel(3));
        (0..n * n).map(|i| [r[i], g[i], b[i], a[i]]).collect()
    } else {
        wash
    };

    Some(Ground2 { n, cell_px, margin, ground, coast, open, wide, known, height, stride: stride as f32, built, forest, wash })
}

// ---- drawing ----

/// A canvas of premultiplied linear light.
struct Canvas {
    w: usize,
    h: usize,
    px: Vec<[f32; 4]>,
}

impl Canvas {
    fn over(&mut self, i: usize, colour: [f32; 3], alpha: f32) {
        if alpha <= 0.0 {
            return;
        }
        let a = alpha.min(1.0);
        let p = &mut self.px[i];
        for c in 0..3 {
            p[c] = colour[c] * a + p[c] * (1.0 - a);
        }
        p[3] = a + p[3] * (1.0 - a);
    }

    fn over_premultiplied(&mut self, i: usize, src: [f32; 4], alpha: f32) {
        let a = src[3] * alpha;
        if a <= 0.0 {
            return;
        }
        let p = &mut self.px[i];
        for c in 0..3 {
            p[c] = src[c] * alpha + p[c] * (1.0 - a);
        }
        p[3] = a + p[3] * (1.0 - a);
    }
}

/// How much of a texel a line of half-width `half` covers, at a distance
/// `d` texels from its middle.
fn coverage(d: f32, half: f32) -> f32 {
    (half + 0.5 - d.abs()).clamp(0.0, 1.0)
}

/// A stamp to be put down, in the region's texels.
struct Placed {
    stamp: usize,
    /// Where its foot is.
    at: (f32, f32),
    size: f32,
    alpha: f32,
}

/// How big the marks are drawn at a level, in texels: (crown, mountain).
/// A little bigger close in, where a hill is a big thing on the page.
///
/// The finest levels keep the closest size there was before them (eight
/// texels a block): a crown drawn bigger still would be a tree the size of
/// a field at the closest zoom.
fn mark_sizes(level: u8) -> (f32, f32) {
    match level {
        0..=3 => (20.0, 40.0),
        4 => (16.0, 32.0),
        _ => (13.0, 27.0),
    }
}

/// Draws the region whose north-west texel is `origin` (counted from the
/// world's origin at `level`) and `size` texels square. Premultiplied
/// linear light, or `None` where nothing in it is known.
fn draw_region(map: &ExploredMap, level: u8, origin: (i64, i64), size: usize) -> Option<Canvas> {
    let g = survey(map, level, origin, size)?;
    let mut canvas = Canvas { w: size, h: size, px: vec![[0.0; 4]; size * size] };
    let ink = rgb(INK);
    let water_ink = rgb(WATER_INK);
    let built_ink = rgb(BUILT_INK);
    let shade_ink = rgb([92, 70, 48]);
    let points = scallop_points(&g, origin, size);

    for py in 0..size {
        for px in 0..size {
            let i = py * size + px;
            let (lx, lz) = (px as f32 + 0.5, py as f32 + 0.5);
            // The texel's place in the world at this level: every pattern
            // below is a function of this and never of `px`.
            let (gx, gz) = (origin.0 + px as i64, origin.1 + py as i64);
            let (wx, wz) = (gx as f32, gz as f32);
            let (fx, fz) = g.grid(lx, lz);

            let ragged = (value_noise(wx, wz, 17.0, 11) - 0.5) * 10.0;
            let known = g.bilinear(&g.known, fx, fz) * g.cell_px - g.cell_px * 0.5 + ragged;
            let fade = smoothstep(0.0, FADE_PX, known);
            if fade <= 0.0 {
                continue;
            }

            // The wash, uneven the way watercolour is.
            let w = g.wash_at(fx, fz);
            // Two sizes of unevenness, so neither one's lattice shows.
            let blotch = 0.8 + 0.25 * value_noise(wx, wz, 53.0, 3) + 0.15 * value_noise(wx + 17.0, wz - 29.0, 19.0, 5);
            if w[3] > 0.0 {
                let a = (w[3] * blotch * fade).min(1.0);
                canvas.over(i, [w[0] / w[3], w[1] / w[3], w[2] / w[3]], a);
            }

            let shore = g.bilinear(&g.coast, fx, fz) * g.cell_px;
            let open = g.bilinear(&g.open, fx, fz);
            let wide = g.bilinear(&g.wide, fx, fz);

            if shore < -0.75 {
                // Land: a slope away from the light (it is from the north
                // west, as the old map's shading had it) is washed a shade
                // darker, and a steep one hatched across with strokes
                // running down to the south-west.
                let step = 1.0 / g.stride;
                let hx = (g.bilinear(&g.height, fx + 1.0, fz) - g.bilinear(&g.height, fx - 1.0, fz)) * 0.5 * step;
                let hz = (g.bilinear(&g.height, fx, fz + 1.0) - g.bilinear(&g.height, fx, fz - 1.0)) * 0.5 * step;
                let away = -(hx + hz) * std::f32::consts::FRAC_1_SQRT_2;
                if away > 0.05 {
                    canvas.over(i, shade_ink, (away * 0.22).min(0.16) * fade);
                }
                // Not under the trees: the height there is the top of a
                // canopy, every crown a hill, and a wood hatched as a
                // range of them was the first picture of one.
                //
                // **By how much of the texel is wood, softened, and not by
                // the block under it.** The block under it was the rule,
                // and at eight texels a block its stair was a ragged edge
                // nobody saw; the finer levels draw a block forty pixels
                // across, and the hatching stopped against every wood in
                // straight lines and right angles -- the edge of a
                // rectangle, which on a page that is drawn in tiles reads as
                // a tile that has not finished.
                let open_ground = 1.0 - smoothstep(0.25, 0.75, g.bilinear(&g.forest, fx, fz));
                if away > 0.3 && (gx + gz).rem_euclid(5) == 0 && open_ground > 0.0 {
                    canvas.over(i, shade_ink, ((away - 0.3) * 0.7).min(0.42) * fade * open_ground);
                }
                // Built ground, cross-hatched in brick.
                let built = g.bilinear(&g.built, fx, fz);
                if built > 0.5 && ((gx + gz).rem_euclid(4) == 0 || (gx - gz).rem_euclid(4) == 0) {
                    canvas.over(i, built_ink, 0.38 * fade);
                }
                if (built - 0.5).abs() < 0.14 && g.cell_px >= 2.0 {
                    canvas.over(i, built_ink, 0.7 * fade);
                }
            }

            if shore > 0.0 && open > 0.5 {
                // The water, hatched: a row every four texels, broken into
                // dashes -- close and steady by the shore, thinning out
                // past it, the way a hand hatches a sea and tires of it.
                // Straight rows: a wave drawn as a wave is the one thing
                // water must not be ("что за волнистая текстура").
                if gz.rem_euclid(4) == 0 && shore > 11.0 {
                    let row = gz.div_euclid(4) as i32;
                    let length = 22.0 + 12.0 * unit(hash(row, 0, 41));
                    let along = wx + unit(hash(row, 1, 41)) * 40.0;
                    let dash = (along / length).floor() as i32;
                    let thinning = smoothstep(12.0, SHORE_REACH_PX, shore);
                    let kept = unit(hash(row, dash, 47)) > 0.15 + 0.45 * thinning;
                    if kept {
                        canvas.over(i, water_ink, (0.45 - 0.17 * thinning) * fade);
                    }
                }
            }
            if shore > 0.0 && wide > 0.5 {
                // The echo: a broken line ten texels out, a pen run once
                // more round the coast.
                let echo = coverage(shore - 10.0, 0.45);
                if echo > 0.0 && value_noise(wx, wz, 7.0, 29) > 0.38 {
                    canvas.over(i, water_ink, echo * 0.55 * fade);
                }
                // The scallops ("ракушки"): the edge of a ring of small
                // discs strung along the shore, a little way out.
                if shore > 1.5 && shore < 9.0 {
                    if let Some(d) = points.nearest((lx, lz)) {
                        let line = coverage(d - SCALLOP_RADIUS, 0.45);
                        if line > 0.0 && shore > SCALLOP_RADIUS * 0.55 {
                            canvas.over(i, water_ink, line * 0.75 * fade);
                        }
                    }
                }
            }

            // The shore itself, last of the lines so it is on top: the
            // coast in full ink, a river's bank lighter and finer.
            let (half, strength) = if open > 0.5 || shore < -0.5 { (0.75, 0.9) } else { (0.5, 0.65) };
            let line = coverage(shore, half);
            if line > 0.0 {
                canvas.over(i, ink, line * strength * fade);
            }
        }
    }

    for placed in stamps(&g, level, origin, size) {
        put(&mut canvas, &placed);
    }
    Some(canvas)
}

/// The radius of the scallops, and how far apart their centres are, in
/// texels.
const SCALLOP_RADIUS: f32 = 5.5;
const SCALLOP_SPACING: f32 = 8.0;

/// The centres the scallops are strung on: one shore cell in each
/// world-anchored square of `SCALLOP_SPACING` texels, chosen by its hash
/// so the choice is the same from whichever tile it is asked.
struct Scallops {
    buckets: HashMap<(i32, i32), Vec<(f32, f32)>>,
    origin: (i64, i64),
}

impl Scallops {
    fn nearest(&self, (lx, lz): (f32, f32)) -> Option<f32> {
        let (gx, gz) = (self.origin.0 as f32 + lx, self.origin.1 as f32 + lz);
        let (bx, bz) = ((gx / SCALLOP_SPACING).floor() as i32, (gz / SCALLOP_SPACING).floor() as i32);
        let mut best: Option<f32> = None;
        for dz in -1..=1 {
            for dx in -1..=1 {
                if let Some(list) = self.buckets.get(&(bx + dx, bz + dz)) {
                    for &(px, pz) in list {
                        let d = (px - gx).hypot(pz - gz);
                        best = Some(best.map_or(d, |b: f32| b.min(d)));
                    }
                }
            }
        }
        best
    }
}

fn scallop_points(g: &Ground2, origin: (i64, i64), size: usize) -> Scallops {
    let mut chosen: HashMap<(i32, i32), (u32, (f32, f32))> = HashMap::new();
    let n = g.n;
    for z in 0..n {
        for x in 0..n {
            let i = z * n + x;
            // A wet cell beside the land, in open water.
            if g.ground[i] != Ground::Water || g.wide[i] < 0.5 || g.coast[i] > 1.2 {
                continue;
            }
            // The cell's middle, in world texels at this level.
            let lx = (x as f32 - g.margin as f32 + 0.5) * g.cell_px;
            let lz = (z as f32 - g.margin as f32 + 0.5) * g.cell_px;
            if lx < -MARGIN_PX || lz < -MARGIN_PX || lx > size as f32 + MARGIN_PX || lz > size as f32 + MARGIN_PX {
                continue;
            }
            let (gx, gz) = (origin.0 as f32 + lx, origin.1 as f32 + lz);
            let bucket = ((gx / SCALLOP_SPACING).floor() as i32, (gz / SCALLOP_SPACING).floor() as i32);
            let rank = hash(gx.round() as i32, gz.round() as i32, 53);
            let entry = chosen.entry(bucket).or_insert((u32::MAX, (gx, gz)));
            if rank < entry.0 {
                *entry = (rank, (gx, gz));
            }
        }
    }
    let mut buckets: HashMap<(i32, i32), Vec<(f32, f32)>> = HashMap::new();
    for (bucket, (_, point)) in chosen {
        buckets.entry(bucket).or_default().push(point);
    }
    Scallops { buckets, origin }
}

/// Where the marks go: mountains on rock and snow, crowns in the woods,
/// tufts here and there in a meadow. Each kind on a lattice anchored to
/// the world at this level, jittered by the hash of its lattice point,
/// and kept only where the ground under its foot -- and a little either
/// side -- is the ground it stands for, so a mark does not hang off the
/// edge of what it marks. Drawn north to south, the nearer in front.
fn stamps(g: &Ground2, level: u8, origin: (i64, i64), size: usize) -> Vec<Placed> {
    let (crown, mountain) = mark_sizes(level);
    let mut placed = Vec::new();
    let reach = MARGIN_PX - 2.0;
    let fade_at = |lx: f32, lz: f32| {
        let (fx, fz) = g.grid(lx, lz);
        let known = g.bilinear(&g.known, fx, fz) * g.cell_px - g.cell_px * 0.5;
        smoothstep(0.0, FADE_PX, known)
    };
    let window = Window { origin, size, reach };
    window.lattice(
        &mut placed,
        mountain * 1.05,
        101,
        &mut |lx, lz, h| {
            let is = |g: Ground| matches!(g, Ground::Rock | Ground::Snow);
            let foot = g.ground_at(lx, lz);
            let side = mountain * 0.32;
            if !(is(foot) && is(g.ground_at(lx - side, lz)) && is(g.ground_at(lx + side, lz)) && is(g.ground_at(lx, lz - side * 1.2))) {
                return None;
            }
            // A range drawn as hills with gaps between them, not as a
            // pavement of roofs: the first picture of one was that.
            if unit(h.rotate_left(11)) < 0.2 {
                return None;
            }
            let fade = fade_at(lx, lz);
            if fade < 0.4 {
                return None;
            }
            let snowy = g.ground_at(lx, lz - side * 1.2) == Ground::Snow || foot == Ground::Snow;
            let first = if snowy { cell::SNOWY } else { cell::MOUNTAIN };
            Some((first + (h % 4) as usize, mountain * (0.85 + 0.3 * unit(h >> 3)), fade))
        },
    );
    window.lattice(
        &mut placed,
        crown * 0.72,
        211,
        &mut |lx, lz, h| {
            if g.ground_at(lx, lz) != Ground::Forest || g.ground_at(lx, lz - crown * 0.4) != Ground::Forest {
                return None;
            }
            let fade = fade_at(lx, lz);
            if fade < 0.4 {
                return None;
            }
            let (fx, fz) = g.grid(lx, lz);
            // High woods are firs: the cold has them where the old map
            // could not tell one tree from another.
            let high = g.bilinear(&g.height, fx, fz) > 150.0;
            let stamp = if high {
                cell::FIR + (h % 2) as usize
            } else if h % 7 == 0 {
                cell::BUSH + ((h >> 4) % 2) as usize
            } else {
                cell::CROWN + ((h >> 4) % 4) as usize
            };
            Some((stamp, crown * (0.9 + 0.25 * unit(h >> 6)), fade))
        },
    );
    window.lattice(
        &mut placed,
        15.0,
        307,
        &mut |lx, lz, h| {
            if g.ground_at(lx, lz) != Ground::Grass || unit(h) > 0.3 {
                return None;
            }
            let fade = fade_at(lx, lz);
            if fade < 0.5 {
                return None;
            }
            Some((cell::TUFT + ((h >> 5) % 4) as usize, 12.0, fade * 0.8))
        },
    );
    placed.sort_by(|a, b| {
        a.at.1.partial_cmp(&b.at.1).unwrap_or(std::cmp::Ordering::Equal).then(a.at.0.partial_cmp(&b.at.0).unwrap_or(std::cmp::Ordering::Equal))
    });
    placed
}

/// The square of the world a region is drawn for, and how far past it a
/// mark may stand and still reach into it.
struct Window {
    origin: (i64, i64),
    size: usize,
    reach: f32,
}

impl Window {
    /// One kind of mark, on its lattice: `decide` is asked about every
    /// jittered lattice point near the region, with the point's hash, and
    /// answers the stamp, its size and its strength, or nothing.
    #[allow(clippy::type_complexity)] // one closure, said once
    fn lattice(&self, placed: &mut Vec<Placed>, spacing: f32, salt: u32, decide: &mut dyn FnMut(f32, f32, u32) -> Option<(usize, f32, f32)>) {
        let (ox, oz) = (self.origin.0 as f32, self.origin.1 as f32);
        let first = (((ox - self.reach) / spacing).floor() as i32, ((oz - self.reach) / spacing).floor() as i32);
        let last = (
            ((ox + self.size as f32 + self.reach) / spacing).ceil() as i32,
            ((oz + self.size as f32 + self.reach) / spacing).ceil() as i32,
        );
        for j in first.1..=last.1 {
            for i in first.0..=last.0 {
                let jx = 0.15 + 0.7 * unit(hash(i, j, salt));
                let jz = 0.15 + 0.7 * unit(hash(i, j, salt + 1));
                // On a sixteenth of a texel, in the world's texels: so the
                // position measured from one tile's corner and from its
                // neighbour's are both exact, and the two draw the stamp
                // to the same bit. Left to land anywhere, a crown on the
                // seam came out one step of alpha apart on either side.
                let snap = |v: f64| (v * 16.0).round() / 16.0;
                let gx = snap((f64::from(i) + f64::from(jx)) * f64::from(spacing));
                let gz = snap((f64::from(j) + f64::from(jz)) * f64::from(spacing));
                let (lx, lz) = ((gx - self.origin.0 as f64) as f32, (gz - self.origin.1 as f64) as f32);
                if let Some((stamp, size, alpha)) = decide(lx, lz, hash(i, j, salt + 2)) {
                    let size = (size * 16.0).round() / 16.0;
                    placed.push(Placed { stamp, at: (lx, lz), size, alpha });
                }
            }
        }
    }
}

/// Puts one stamp down: its cell's (16, 25) at the foot, scaled to `size`
/// texels, sampled between texels.
fn put(canvas: &mut Canvas, placed: &Placed) {
    let sheet = sheets();
    let stamp = &sheet.stamps[placed.stamp];
    let (texels, side) = if placed.size < 22.0 { (&stamp.half, CELL / 2) } else { (&stamp.full, CELL) };
    let scale = placed.size / CELL as f32;
    let left = placed.at.0 - 16.0 * scale;
    let top = placed.at.1 - 25.0 * scale;
    let (x0, x1) = ((left.floor() as i32).max(0), ((left + placed.size).ceil() as i32).min(canvas.w as i32));
    let (y0, y1) = ((top.floor() as i32).max(0), ((top + placed.size).ceil() as i32).min(canvas.h as i32));
    let per = side as f32 / placed.size;
    for y in y0..y1 {
        for x in x0..x1 {
            let u = (x as f32 + 0.5 - left) * per - 0.5;
            let v = (y as f32 + 0.5 - top) * per - 0.5;
            if u < -0.5 || v < -0.5 || u > side as f32 - 0.5 || v > side as f32 - 0.5 {
                continue;
            }
            let (u0, v0) = (u.floor(), v.floor());
            let (tu, tv) = (u - u0, v - v0);
            let fetch = |a: f32, b: f32| -> [f32; 4] {
                let (a, b) = (a as i32, b as i32);
                if a < 0 || b < 0 || a >= side as i32 || b >= side as i32 {
                    [0.0; 4]
                } else {
                    texels[b as usize * side + a as usize]
                }
            };
            let (p00, p10, p01, p11) = (fetch(u0, v0), fetch(u0 + 1.0, v0), fetch(u0, v0 + 1.0), fetch(u0 + 1.0, v0 + 1.0));
            let mut s = [0.0; 4];
            for c in 0..4 {
                s[c] = (p00[c] * (1.0 - tu) + p10[c] * tu) * (1.0 - tv) + (p01[c] * (1.0 - tu) + p11[c] * tu) * tv;
            }
            canvas.over_premultiplied(y as usize * canvas.w + x as usize, s, placed.alpha);
        }
    }
}

/// Straight alpha in sRGB bytes, which is what the texture holds -- with
/// the paper's colour wherever nothing was drawn (see [`PAPER`]).
fn to_bytes(canvas: &Canvas) -> Vec<u8> {
    let mut out = Vec::with_capacity(canvas.px.len() * 4);
    for p in &canvas.px {
        if p[3] < 0.5 / 255.0 {
            out.extend_from_slice(&[PAPER[0], PAPER[1], PAPER[2], 0]);
        } else {
            let a = p[3].min(1.0);
            out.extend_from_slice(&[srgb_byte(p[0] / a), srgb_byte(p[1] / a), srgb_byte(p[2] / a), (a * 255.0).round() as u8]);
        }
    }
    out
}

/// Draws one tile: `TILE` texels square, RGBA in sRGB with straight alpha,
/// or `None` if nobody has walked anywhere in it.
pub fn draw_tile(map: &ExploredMap, key: TileKey) -> Option<Vec<u8>> {
    let origin = (i64::from(key.x) * TILE as i64, i64::from(key.z) * TILE as i64);
    draw_region(map, key.level, origin, TILE).map(|canvas| to_bytes(&canvas))
}

/// The same for any square of the world at a level, for the test that
/// holds two tiles to one region.
#[cfg(test)]
fn draw_square(map: &ExploredMap, level: u8, origin: (i64, i64), size: usize) -> Option<Vec<u8>> {
    draw_region(map, level, origin, size).map(|canvas| to_bytes(&canvas))
}

// ---- the cache ----

#[derive(Debug, Clone, Copy)]
struct Slot {
    key: TileKey,
    used: u64,
    stale: bool,
    /// On the page: drawn, and every tile of the view it was drawn for
    /// was drawn too (see "A page is shown whole" at the top).
    published: bool,
}

/// The tiles that have been drawn, where they are in the array, and what
/// is waiting to go up to the card.
#[derive(Default)]
pub struct Sketchbook {
    slots: Vec<Option<Slot>>,
    held: HashMap<TileKey, usize>,
    /// Tiles with nothing walked in them: no slot, nothing drawn.
    blank: HashSet<TileKey>,
    clock: u64,
    generation: u64,
    /// The level of the last whole page, which is what the map shows
    /// while the next one is being drawn.
    page: Option<u8>,
    uploads: Vec<(u32, Vec<u8>)>,
    /// How many tiles have been drawn, ever. For the tests and the log.
    drawn: u64,
}

impl Sketchbook {
    /// An empty book. The game's starts as `Default`, which has no slots
    /// until the first `prepare` makes them; the tests start here.
    #[cfg(test)]
    pub fn new() -> Self {
        Self { slots: vec![None; SLOTS], ..Self::default() }
    }

    /// Bumped whenever a tile lands, which is what an open map rebuilds
    /// on (`Journal::ui_key`).
    pub fn generation(&self) -> u64 {
        self.generation
    }

    #[cfg(test)]
    pub fn drawn(&self) -> u64 {
        self.drawn
    }

    /// The array layer a tile is in, if it has been drawn, on the page or
    /// not yet.
    #[cfg(test)]
    pub fn layer_of(&self, key: TileKey) -> Option<u32> {
        self.held.get(&key).map(|&slot| FIRST_TILE_LAYER + slot as u32)
    }

    /// The tile a layer holds, for the tests that ask what a page showed.
    #[cfg(test)]
    pub fn key_of_layer(&self, layer: u32) -> Option<TileKey> {
        let slot = layer.checked_sub(FIRST_TILE_LAYER)? as usize;
        self.slots.get(slot).copied().flatten().map(|s| s.key)
    }

    /// The array layer a tile is in, if it is on the page: drawn, and
    /// published with the rest of its page. Stale or not -- the picture
    /// before an edit is a better thing to show for a frame than paper.
    pub fn shown_layer(&self, key: TileKey) -> Option<u32> {
        let slot = *self.held.get(&key)?;
        self.slots[slot].filter(|s| s.published).map(|_| FIRST_TILE_LAYER + slot as u32)
    }

    /// The level of the last whole page, if there has been one.
    pub fn page_level(&self) -> Option<u8> {
        self.page
    }

    /// Every tile on the page at `level`, with its layer, in a fixed order.
    pub fn shown_at(&self, level: u8) -> Vec<(TileKey, u32)> {
        let mut shown: Vec<(TileKey, u32)> = self
            .slots
            .iter()
            .enumerate()
            .filter_map(|(i, s)| s.filter(|s| s.published && s.key.level == level).map(|s| (s.key, FIRST_TILE_LAYER + i as u32)))
            .collect();
        shown.sort_by_key(|(key, _)| (key.z, key.x));
        shown
    }

    pub fn is_blank(&self, key: TileKey) -> bool {
        self.blank.contains(&key)
    }

    /// What has been drawn since the last call, for the card: array layer
    /// and pixels.
    pub fn take_uploads(&mut self) -> Vec<(u32, Vec<u8>)> {
        std::mem::take(&mut self.uploads)
    }

    /// Marks whatever the ground's changes touched as needing drawing
    /// again. A change is a rectangle of blocks in the server's range; a
    /// tile is in the player's frame, so on a planet the two are brought
    /// beside each other first.
    fn note_changes(&mut self, map: &mut ExploredMap) {
        let changes = map.take_changes();
        if changes.is_empty() {
            return;
        }
        let wrap = map.wrap();
        let touches = |key: TileKey, change: &(i32, i32, i32, i32)| {
            let b = blocks_across(key.level);
            let margin = (MARGIN_PX / texels_per_block(key.level)).ceil() as i32 + 1;
            let (x0, z0) = key.origin();
            // The ring of the change's north edge: a change is a few blocks
            // across, inside one or two rows.
            let shift = wrap.near_block(change.0, primitive_shared::wrap::Row::of_block(change.1), x0) - change.0;
            let (cx0, cx1) = (change.0.saturating_add(shift), change.2.saturating_add(shift));
            cx1 > x0 - margin && cx0 < x0 + b + margin && change.3 > z0 - margin && change.1 < z0 + b + margin
        };
        for slot in self.slots.iter_mut().flatten() {
            if changes.iter().any(|c| touches(slot.key, c)) {
                slot.stale = true;
            }
        }
        self.blank.retain(|&key| !changes.iter().any(|c| touches(key, c)));
    }

    /// Draws what the view wants that is not drawn, nearest first, until
    /// `budget` is spent. Answers whether every wanted tile is now drawn --
    /// and when it is, puts the whole of them on the page at once.
    ///
    /// Several tiles a call are drawn side by side on the processor's
    /// spare cores: a tile is a pure function of the map, and opening the
    /// map onto a country walked for an evening is thirty of them at once.
    pub fn prepare(&mut self, map: &mut ExploredMap, wanted: &[TileKey], budget: Duration) -> bool {
        if self.slots.len() != SLOTS {
            self.slots = vec![None; SLOTS];
        }
        self.note_changes(map);
        self.clock += 1;
        let started = Instant::now();
        let want: HashSet<TileKey> = wanted.iter().copied().collect();
        let mut todo = Vec::new();
        for &key in wanted {
            if self.blank.contains(&key) {
                continue;
            }
            match self.held.get(&key) {
                Some(&slot) => {
                    let s = self.slots[slot].as_mut().expect("a held tile has a slot");
                    s.used = self.clock;
                    if s.stale {
                        todo.push(key);
                    }
                }
                None => todo.push(key),
            }
        }
        let mut all = true;
        let workers = std::thread::available_parallelism().map_or(1, |n| n.get().saturating_sub(1)).clamp(1, 4);
        let mut queue = todo.into_iter().peekable();
        while queue.peek().is_some() {
            if started.elapsed() >= budget {
                all = false;
                break;
            }
            let batch: Vec<TileKey> = queue.by_ref().take(workers).collect();
            let shared: &ExploredMap = map;
            let drawn: Vec<(TileKey, Option<Vec<u8>>)> = if batch.len() == 1 {
                batch.iter().map(|&key| (key, draw_if_walked(shared, key))).collect()
            } else {
                std::thread::scope(|scope| {
                    let handles: Vec<_> = batch
                        .iter()
                        .map(|&key| scope.spawn(move || (key, draw_if_walked(shared, key))))
                        .collect();
                    handles.into_iter().map(|h| h.join().expect("a map tile drawing panicked")).collect()
                })
            };
            for (key, pixels) in drawn {
                self.drawn += 1;
                match pixels {
                    None => {
                        if let Some(slot) = self.held.remove(&key) {
                            self.slots[slot] = None;
                        }
                        self.blank.insert(key);
                        self.generation += 1;
                    }
                    Some(pixels) => {
                        let held = self.held.get(&key).copied();
                        let Some(slot) = held.or_else(|| self.free_slot(&want)) else {
                            all = false;
                            continue;
                        };
                        // A tile drawn again over an edit is on the page
                        // already, and its new pixels go up in the frame the
                        // interface is laid out in: there is no half-drawn
                        // page to hide.
                        let published = held.and_then(|slot| self.slots[slot]).is_some_and(|s| s.published);
                        self.slots[slot] = Some(Slot { key, used: self.clock, stale: false, published });
                        self.held.insert(key, slot);
                        self.uploads.push((FIRST_TILE_LAYER + slot as u32, pixels));
                        if published {
                            self.generation += 1;
                        }
                    }
                }
            }
        }
        if all {
            self.publish(wanted);
        }
        all
    }

    /// Puts a whole page on the paper: every wanted tile is drawn, so all
    /// of them go on at once, and their level is the page's from now on.
    fn publish(&mut self, wanted: &[TileKey]) {
        let mut changed = false;
        for key in wanted {
            if let Some(&slot) = self.held.get(key) {
                if let Some(s) = self.slots[slot].as_mut() {
                    changed |= !s.published;
                    s.published = true;
                }
            }
        }
        let level = wanted.first().map(|key| key.level);
        if level.is_some() && level != self.page {
            self.page = level;
            changed = true;
        }
        if changed {
            self.generation += 1;
        }
    }

    /// An empty slot, or the one least recently wanted that is not wanted
    /// now -- **and not on the page while there is anything else**: the
    /// page on show is the old one until the new one is whole, and a tile
    /// taken out of it is a hole in the picture the player is looking at.
    fn free_slot(&mut self, want: &HashSet<TileKey>) -> Option<usize> {
        if let Some(free) = self.slots.iter().position(Option::is_none) {
            return Some(free);
        }
        let page = self.page;
        let victim = self
            .slots
            .iter()
            .enumerate()
            .filter_map(|(i, s)| s.map(|s| (i, s)))
            .filter(|(_, s)| !want.contains(&s.key))
            .min_by_key(|(_, s)| (s.published && Some(s.key.level) == page, s.used))
            .map(|(i, _)| i)?;
        if let Some(old) = self.slots[victim].take() {
            self.held.remove(&old.key);
        }
        Some(victim)
    }
}

fn draw_if_walked(map: &ExploredMap, key: TileKey) -> Option<Vec<u8>> {
    let (x0, z0) = key.origin();
    let b = blocks_across(key.level);
    if !map.walked_any(x0, z0, x0 + b, z0 + b) {
        return None;
    }
    draw_tile(map, key)
}

// ---- what `ui::snapshot` paints with ----

/// The map's layers as the card holds them, for the painter that stands
/// in for the card in the pictures (`ui::preview`). One per thread,
/// because the tests that paint run side by side.
#[cfg(test)]
pub mod held_for_pictures {
    use std::cell::RefCell;
    use std::collections::HashMap;

    thread_local! {
        static LAYERS: RefCell<HashMap<u32, image::RgbaImage>> = RefCell::new(HashMap::new());
    }

    /// What the card would be sent.
    pub fn upload(uploads: &[(u32, Vec<u8>)]) {
        LAYERS.with(|layers| {
            let mut layers = layers.borrow_mut();
            if layers.is_empty() {
                layers.insert(super::PAPER_LAYER, super::paper());
                layers.insert(super::INK_LAYER, super::ink());
            }
            for (layer, pixels) in uploads {
                let image = image::RgbaImage::from_raw(super::TILE as u32, super::TILE as u32, pixels.clone()).expect("a tile is a tile");
                layers.insert(*layer, image);
            }
        });
    }

    /// One layer, if the card would have it.
    pub fn with_layer<T>(layer: u32, read: impl FnOnce(&image::RgbaImage) -> T) -> Option<T> {
        LAYERS.with(|layers| {
            let mut layers = layers.borrow_mut();
            if layers.is_empty() {
                layers.insert(super::PAPER_LAYER, super::paper());
                layers.insert(super::INK_LAYER, super::ink());
            }
            layers.get(&layer).map(read)
        })
    }
}

#[cfg(test)]
#[path = "map_sketch_tests.rs"]
mod tests;
