//! A uniform grid over one tick's positions: who is near whom.
//!
//! ## Why
//!
//! Building snapshots was the one thing in a server that grew with the
//! square of the player count: every player was compared against every
//! other, every tick. The distance check is three subtractions and a dot
//! product, so it stayed cheap for a while and then stopped -- at 256
//! players that is 65,000 comparisons twenty times a second, and all but
//! a handful of them are between players who are nowhere near each other.
//! Dropped items and falling blocks had the same problem against every
//! player.
//!
//! The grid buckets by x/z at the interest radius, so a query reads the
//! 3x3 block of cells around the asker and nothing else. Cost becomes
//! proportional to how many things are actually nearby, which is what the
//! interest radius was always meant to buy.
//!
//! ## What it deliberately does not do
//!
//! It does not bucket by y. A world is far shorter than an interest
//! radius, so a vertical axis would put everything in one layer and cost a
//! dimension of bookkeeping for nothing. The distance test is still fully
//! 3D -- the grid only decides which things are worth testing.
//!
//! It is rebuilt from scratch every tick rather than maintained
//! incrementally. Things move constantly, so an incremental version would
//! be doing the same work in a harder-to-follow way.
//!
//! ## One grid for any thing with a place
//!
//! This was two types in the game until Bad Engine step 10b-ii, one over
//! players (with an id to leave out) and one over entities, the same code
//! twice. Here it is one, over any `T`, with the place of each read once,
//! at [`Grid::build`], by a closure the caller hands in -- not a trait the
//! item implements, because the items are the game's message types and
//! the game's ids, and a trait of the engine's implemented on a tuple of
//! them is one the orphan rule forbids anywhere; and not a closure kept in
//! the grid and called per candidate, which would be a call through a
//! pointer in the server's hottest loop where reading a field was. What a
//! query does with what it finds -- leave the asker out, copy it into a
//! snapshot -- is the caller's ([`Grid::each_near`]).

use std::collections::HashMap;

use bad_engine_core::wrap::{Row, Wrap};

/// A place, in blocks.
pub type At = (f64, f64, f64);

/// The grid. See the module note.
pub struct Grid<T> {
    items: Vec<T>,
    /// Where each item is, read once at `build`, by index.
    places: Vec<At>,
    cells: HashMap<(i32, i32), Vec<u32>>,
    cell_size: f32,
    /// How the world closes east to west. See `each_lap`.
    wrap: Wrap,
}

/// The copies of an origin a grid query has to look round on a planet, as
/// `look(offset, ring)`: the origin itself, and the origin a lap east and a
/// lap west. `ring`, where it is `Some`, is the only ring a thing found
/// round that copy may be on to count.
///
/// **Every position a server keeps is in one range** (`bad_engine_core::
/// wrap`), so two players a stride apart over the date line are a lap apart
/// in the numbers, and a grid asked only round one of them never finds the
/// other -- they stood face to face and neither was in the other's snapshot.
/// Asking round the two copies of the origin a lap away finds them, and
/// costs eighteen more cell look-ups on a planet and none on a plane. The
/// cells need not tile the lap: a copy of the origin carries its own cells
/// with it.
///
/// **On a globe a lap is a row's** (`Wrap::ring`), and the rows within
/// `radius` of the origin are rings of different lengths: a player two rows
/// north and over the date line stands a ring of *their* row away in the
/// numbers, not one of the origin's. So the copies are one pair for every
/// ring among those rows, each counting only what stands on that ring --
/// without the check, a player on the origin's own row would also be found
/// beside a copy a neighbouring ring away, a few blocks from where they
/// stand. A ring met twice (the rows either side of the equator) is looked
/// round once, or what is found there would be told twice. On a cylinder,
/// exactly the three copies and the arithmetic it always had.
fn each_lap(wrap: Wrap, origin_z: f64, radius: f32, mut look: impl FnMut(f64, Option<i32>)) {
    let Some(lap) = wrap.circumference() else {
        look(0.0, None);
        return;
    };
    if !wrap.is_globe() {
        for laps in [0.0, 1.0, -1.0] {
            look(laps * f64::from(lap), None);
        }
        return;
    }
    look(0.0, None);
    let reach = f64::from(radius);
    let (first, last) = (Row::of(origin_z - reach).0, Row::of(origin_z + reach).0);
    for row in first..=last {
        let ring = wrap.ring(Row(row)).unwrap_or(lap);
        if (first..row).any(|earlier| wrap.ring(Row(earlier)) == Some(ring)) {
            continue;
        }
        for sign in [1.0, -1.0] {
            look(sign * f64::from(ring), Some(ring));
        }
    }
}

/// Whether a thing at `z`, found round a copy of an origin that counts only
/// `ring`, stands on that ring (`each_lap`).
fn on_ring(wrap: Wrap, z: f64, ring: Option<i32>) -> bool {
    ring.is_none_or(|ring| wrap.ring(Row::of(z)) == Some(ring))
}

#[inline]
fn cell_of(x: f64, z: f64, cell_size: f32) -> (i32, i32) {
    ((x / f64::from(cell_size)).floor() as i32, (z / f64::from(cell_size)).floor() as i32)
}

/// The squared distance from `origin` to `at`. **The difference first, in
/// `f64`, and only then narrowed**: two places far from the origin of the
/// world differ by a few blocks, and an `f32` taken of each first loses
/// those blocks to the size of the numbers.
#[inline]
pub fn distance_sq(at: At, origin: At) -> f32 {
    let dx = (at.0 - origin.0) as f32;
    let dy = (at.1 - origin.1) as f32;
    let dz = (at.2 - origin.2) as f32;
    dx * dx + dy * dy + dz * dz
}

impl<T> Grid<T> {
    /// Buckets `items` by where `at` says each is, one cell per interest
    /// `radius`: a query then covers 3x3 cells, which is the smallest grid
    /// that can answer without either scanning more cells or missing a thing
    /// at the edge.
    pub fn build(items: Vec<T>, radius: f32, at: impl Fn(&T) -> At) -> Self {
        let cell_size = radius.max(1.0);
        let places: Vec<At> = items.iter().map(at).collect();
        let mut cells: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
        for (index, place) in places.iter().enumerate() {
            cells.entry(cell_of(place.0, place.2, cell_size)).or_default().push(index as u32);
        }
        Self { items, places, cells, cell_size, wrap: Wrap::PLANE }
    }

    /// The same grid over a world that closes round a lap. See `each_lap`.
    pub fn with_wrap(mut self, wrap: Wrap) -> Self {
        self.wrap = wrap;
        self
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// **Everything within `radius` of `origin`**, handed to `found` one at a
    /// time, in a fixed order: the copies of the origin `each_lap` names,
    /// then the 3x3 cells round each, rows of cells south to north, then the
    /// order things were given to `build`.
    ///
    /// A callback rather than a returned `Vec`: this runs once per player
    /// per tick, and the caller fills a buffer it keeps between ticks.
    pub fn each_near(&self, origin: At, radius: f32, mut found: impl FnMut(&T)) {
        let radius_sq = radius * radius;
        each_lap(self.wrap, origin.2, radius, |offset, ring| {
            let origin = (origin.0 + offset, origin.1, origin.2);
            let (cx, cz) = cell_of(origin.0, origin.2, self.cell_size);
            // 3x3 is exact as long as the cell is at least the radius: a
            // thing further than one cell away is further than the radius.
            for dz in -1..=1 {
                for dx in -1..=1 {
                    let Some(bucket) = self.cells.get(&(cx + dx, cz + dz)) else {
                        continue;
                    };
                    for &index in bucket {
                        let place = self.places[index as usize];
                        if distance_sq(place, origin) <= radius_sq && on_ring(self.wrap, place.2, ring) {
                            found(&self.items[index as usize]);
                        }
                    }
                }
            }
        });
    }
}

#[cfg(test)]
#[path = "interest_tests.rs"]
mod tests;
