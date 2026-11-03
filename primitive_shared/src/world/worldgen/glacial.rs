//! The country the ice made: troughs with flat floors and steep walls where a
//! range was glaciated, cirques with tarns at their heads, fjords where such a
//! country meets the sea, the moraines the ice left at its edge, erratic
//! boulders on the plains it crossed and the many small lakes of the scoured
//! lowland. For a planet of the `Catchments` edition only (`Edition`).
//!
//! ## What was asked
//!
//! "Нереалистичная генерация", item six: the cold high country and the
//! high-latitude coasts were drawn as if no glacier had ever been there. Every
//! valley in a range was a fold between spurs, every northern coast the same
//! coast as a southern one with a cliff on it, and the plains of the north
//! had no lakes and no boulders more than the plains of the south. On the
//! Earth almost all of that country was under ice twenty thousand years ago,
//! and the ice is what it looks like: Norway, the Alps, the Canadian Shield,
//! Finland.
//!
//! ## Where the ice was
//!
//! **One field, `glaciation`, 0 .. 1: how much of a column lay under the ice
//! at its greatest.** Two causes, the larger taken:
//!
//! * **The lowland sheet**, by latitude: past about fifty degrees the
//!   continents' lowlands were under a sheet hundreds of metres thick
//!   (`SHEET`). Its edge wanders by a few degrees on a slow field, as the
//!   real edge did -- the Laurentide sheet reached thirty-nine degrees in
//!   Ohio and fifty-two in the west of Canada.
//! * **The valley glaciers**, by altitude: a range whose crest stood over the
//!   equilibrium line -- the height over which more snow falls in a year than
//!   melts -- had its valleys full of ice. The line falls from the tropics to
//!   the sea at about seventy degrees (`ICE_LINE`), so the same range is
//!   glaciated to its foot in the north and only at its summits near the
//!   equator, and a tropical range under the line had no ice at all.
//!
//! Both read only slow things -- the latitude, the province's highland and a
//! field turning over in hundreds of kilometres -- so the floor of a valley and
//! the crest over it agree that they were under one glacier. A field that read
//! the column's own height would have glaciated the crests and not the
//! valleys, which is the wrong way round: the ice *flowed down* into them.
//!
//! The polar cap (`planet::polar_cap`) is the ice that is still there; this is
//! the ice that was, and reaches further. Nothing here is drawn on the cap,
//! whose ground is a sheet of ice over everything.
//!
//! ## What the ice left
//!
//! * **A trough, not a fold** (`trough`). A range's ravines (`ranges`: the
//!   wave along the crest whose troughs cut the flank) were a squared cosine
//!   -- a rounded V. Under ice the profile is taken through a ramp: the
//!   floor flat across a third of the spacing, the walls rising over a
//!   tenth, the spurs between them truncated flat on top, and the whole
//!   ravine cut deeper (`TROUGH_DEEPER`). That is the U.
//! * **A cirque at the head of a trough** (`cirque_ground`): a flat floor cut
//!   into the upper flank of a glaciated range, a headwall rising round it
//!   steeper than any slope the range has, and on its downhill side a lip a
//!   block or two over the floor -- the riegel that holds the tarn. Two in
//!   three hold a **tarn**, which is a pond of the ordinary kind
//!   (`lake_site`) tried at the cirque's middle: the floor is flat past the
//!   pond's widest rim, so the proof of a closed basin goes through as it
//!   does in a meadow, and a cirque whose floor the rim test refuses keeps no
//!   tarn.
//! * **A fjord** (`fjord_ground`): where a glaciated, mountainous country
//!   reaches the sea, the zero lines of a slow field are cut down under the
//!   sea's level for a stretch inland from the coast -- troughs the sea came
//!   into when the ice went, branching and winding as a fjord coast's do, a
//!   sound running along the coast where a line does. Not the drainage
//!   network's channels, which were tried first: a planet's mountain coast is
//!   where the network has fewest -- its channels show only on low ground
//!   (`RiverOrder::fades`) and a cold steep coast's nodes mostly reach the sea
//!   in a link or two -- and measured on the small planet not one cold coast
//!   column in twenty-one had a channel near it. The ice did not follow the
//!   rivers either: it cut its own way to the sea, across the grain. Flat-floored, walled within
//!   a few dozen blocks, deepest at the mouth and shoaling toward its head,
//!   where the river that made the valley comes in. Only past
//!   `FJORD_LATITUDE` and only where the province is a range's: a fjord is a
//!   drowned *glacial* valley, and a glacier needed a mountain to come from.
//! * **Moraines** (`moraine`): low ridges of gravel and boulders along the
//!   line where the ice stopped -- the terminal moraine at the field's
//!   half-way contour and a recessional one further in -- across a valley
//!   floor where a glacier's tongue ended, across the plain where the sheet
//!   did. Broken along their length, as moraines are, so a river crosses
//!   one through a gap and a player sees a line of hummocks and not a dyke.
//! * **Erratics** (`erratic_here`): a boulder of the hard rock the ice
//!   carried, lying on the soft ground of the plain where it melted out.
//! * **The lake country** (`scoured`): the cells of a pond are all offered in
//!   the scoured lowland, not one in three (`scale::POND_SHARE`). Each is
//!   still a proved basin; there are simply three times as many tried, which
//!   is what the shield country is -- rock scraped bare, every hollow water.
//!
//! ## Rejected
//!
//! * **A glacier simulated down the drainage graph**, eroding as it went.
//!   It is the honest model and a question about a whole basin uphill of a
//!   column, which a chunk made from its own columns cannot ask (the argument
//!   `landforms` makes against simulated erosion, again). The trough is drawn
//!   where the range already has its valleys.
//! * **A U laid on the river valleys.** On a planet of this edition the
//!   channels fade in only where the broad country is low (`RiverOrder::
//!   fades`), so a glaciated range has no river in it to widen; the valleys a
//!   player walks up in a range are the ranges' own ravines, and those are
//!   what the ice reshapes. **The valleys came later** (`valleys`): every
//!   line of the graph now carries a dry valley up to its spring, a gorge in
//!   a range, and those are *not* made troughs -- they give way to the
//!   range's own trough as far as the ice reached (`cut_graph_order`), so a
//!   glaciated range has one set of valleys, the ice's, and no V cut down
//!   the floor of a U.
//! * **Ice standing in the troughs today.** The glaciers the game has are the
//!   cap's; a valley glacier is a mechanic of its own (crevasses, melt, a
//!   river out of its snout), and drawn as a block of ice it would be a white
//!   wall in a valley. The country is drawn as it is after the ice.
//! * **A twin generator for the north.** The same relief reshaped by one
//!   field means a range that crosses the ice line changes from fold to
//!   trough along its length, as the Alps' southern valleys do.
//!
//! ## Old worlds
//!
//! None of this is asked outside the `Catchments` edition: `glaciation` is
//! nought there, and every hook below returns what it was handed.
//! `PRIMITIVE_ICE_FIRE=0` turns it and the volcanoes off in the newest
//! edition too, for the "before" of a picture.

use std::f64::consts::FRAC_1_SQRT_2;

use super::{hash2, smoothstep, Surface, TileStore, WorldGen, SEA_LEVEL};
use crate::types::{BLOCK_COBBLESTONE, BLOCK_GRAVEL};

/// Whether the ice and the volcanoes are drawn in the newest edition: true
/// unless **`PRIMITIVE_ICE_FIRE=0`**. Read once a process, as
/// `coasts::rocky_coasts` is, so no chunk of one world is drawn both ways.
pub(super) fn ice_and_fire() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| !std::env::var("PRIMITIVE_ICE_FIRE").is_ok_and(|v| v.trim() == "0"))
}

/// The lowland ice sheet's edge, in degrees from the equator: none under the
/// first, all of it past the second. Fifty to fifty-eight is the Earth's last
/// glacial maximum on the continents of the north -- the Thames, Berlin, the
/// Great Lakes -- with the wander below swinging it a few degrees either way.
const SHEET: (f64, f64) = (50.0, 58.0);
/// How far the sheet's edge wanders, in degrees, and over how many degrees of
/// the planet one swing of it runs.
const SHEET_WANDER: f64 = 3.5;
const SHEET_WANDER_SPACING: f64 = 9.0;

/// **The equilibrium line**, in blocks over the sea a range's crest has to
/// reach, by degrees from the equator. The Earth's falls from about five
/// kilometres in the tropics to three at forty-five degrees and to the sea at
/// seventy; these are the same curve in the relief the planet's ranges have
/// (`ranges::RANGE_LOW`, `RANGE_SPAN`: fifty to two hundred and forty blocks
/// of crest over the country, and the belt's uplift under that), so the
/// highest ranges of the tropics just reach it and the home ranges of the
/// north are glaciated to their feet.
const ICE_LINE: [(f64, f64); 6] = [(0.0, 280.0), (25.0, 245.0), (40.0, 180.0), (50.0, 125.0), (60.0, 65.0), (70.0, 0.0)];
/// Over how many blocks of crest above the line a range's ice comes in: under
/// the line none, this far over it all of the valleys.
const ICE_LINE_RAMP: (f64, f64) = (-10.0, 40.0);

/// How a ravine's profile is taken through the trough's ramp: nought on the
/// spur, one on the floor, between the two numbers the wall.
const TROUGH_WALL: (f64, f64) = (0.3, 0.72);
/// How much deeper a ravine is cut under full ice, as a share of its own
/// depth: overdeepened, as every glacial trough is.
pub(super) const TROUGH_DEEPER: f64 = 0.35;

/// The side of a cirque's cell, in blocks: four pond cells, one cirque at
/// most. A cirque and its headwall reach `CIRQUE_REACH` from its middle, and
/// its middle is always in one of the four inner pond cells, so the whole
/// footprint is inside its own cell -- one cell asked per column, as a pond's.
const CIRQUE_CELL: i32 = 4 * super::scale::EARTH_POND_CELL;
/// How far the floor of a cirque reaches from its middle, and how far its
/// headwall and lip reach past that. The floor is wider than the widest pond
/// and its rim (`EARTH_POND_LARGEST` and its wobble, twenty), so a tarn's rim
/// is read off a flat floor.
const CIRQUE_FLOOR: (f64, f64) = (24.0, 32.0);
const CIRQUE_REACH: f64 = 44.0;
/// How steeply the headwall climbs: blocks over the floor at a distance past
/// its edge, squared. Forty-eight blocks up twenty out, a hundred and eight
/// at thirty -- steeper than any flank of the range it is cut into.
const HEADWALL: f64 = 0.12;
/// How far under the ground at its middle a cirque's floor is cut.
const CIRQUE_SINK: f64 = 4.0;
/// How many cirques in three hold a tarn.
const TARN_SHARE: u32 = 2;

/// Where a fjord country starts, in degrees: with the sheet, since a fjord is
/// a valley the sheet's own glaciers cut to the sea.
const FJORD_LATITUDE: f64 = SHEET.0 - SHEET_WANDER;
/// How mountainous a coast has to be for its valleys to be fjords, as the
/// province's highland: under the first none, past the second all.
const FJORD_HIGHLAND: (f64, f64) = (0.4, 0.58);
/// How far out to sea a fjord's trough runs, and how far inland its head is,
/// as the coast spline over the sea's level (`coasts::Coast::base`): out to
/// where the shelf has fallen a few blocks, in to where the country has
/// risen a dozen -- the spline's whole coastal climb, which on every size of
/// planet is the coast's own scale and not the lap's.
const FJORD_MOUTH: f64 = -8.0;
const FJORD_HEAD: f64 = 12.0;
/// How far apart a fjord country's fjords are, in blocks: the spacing of the
/// slow field whose zero lines they follow.
const FJORD_SPACING: f64 = 700.0;
/// A fjord's half width at its floor's edge, the narrowest and the widest:
/// sixty to two hundred across, the size of a Norwegian coast's smaller
/// fjords, on a field of its own so one fjord is a slot and the next a sound.
const FJORD_NARROW: f64 = 30.0;
const FJORD_WIDE: f64 = 100.0;
/// The least slope the fjord field's distance is read off, as field units
/// over `FJORD_SPACING`: under it the field is turning between two lines, and
/// a distance read off a slope of nothing is infinite. See `fjord_ground`.
const FJORD_SLOPE_FLOOR: f64 = 0.6;
/// How steep a fjord's wall climbs, in blocks a block, averaged over its
/// benches: steeper than any slope the country has, short of a cliff.
const FJORD_WALL: f64 = 2.4;
/// How tall a wall's ledges are, and how far its foot wanders.
const FJORD_BENCH: f64 = 6.0;
const FJORD_WOBBLE: f64 = 6.0;
/// How far either side a column looks for a fjord to know it is a remnant
/// between two, in blocks; and how high a skerry left of one stands at most.
const FJORD_SLIVER: f64 = 9.0;
const FJORD_SKERRY: f64 = 6.0;
/// The lattice a fjord's fade is read on, in blocks, and how far past its
/// mouth and head a column is asked at all (`fjord_fade`): the coast spline
/// moves by a few blocks over a cell, and a column between a corner inside
/// the fjord and one outside is outside the range itself.
const FJORD_FADE_CELL: i32 = 16;
const FJORD_FADE_SLACK: f64 = 30.0;
/// How far under the sea's level a fjord's floor lies at its mouth, for the
/// narrowest and the widest: deep water a stone's throw from a cliff.
const FJORD_DEPTH: (f64, f64) = (12.0, 30.0);

/// The moraines: at which contours of the ice field they stand, how high and
/// how wide either side of their crest line, in blocks.
const MORAINES: [(f64, f64); 2] = [(0.45, 4.0), (0.7, 2.5)];
const MORAINE_HALF_WIDTH: f64 = 9.0;
/// The band of the ice field a moraine can stand in: the contours and the
/// furthest their wander and their width carry them on the gentlest field.
pub(super) const MORAINE_BAND: (f64, f64) = (0.3, 0.85);
/// How far a moraine's line wanders either side of its contour, in blocks,
/// and over how many blocks one swing of it runs.
const MORAINE_WANDER: f64 = 70.0;
const MORAINE_WANDER_SPACING: f64 = 240.0;
/// How far apart the gaps in a moraine are along it: one field turning over
/// in about this many blocks, the ridge let down to nothing where it is low.
const MORAINE_BREAKS: f64 = 140.0;
/// The step the ice field's slope is read over, in blocks: far wider than a
/// moraine and far narrower than anything the field does.
const ICE_SLOPE_STEP: f64 = 16.0;

/// One erratic in this many columns of the scoured plain.
pub(super) const ERRATIC_SPACING: u32 = 1_400;

/// How many cirque sites one thread remembers: each is a cell five hundred
/// blocks on a side, so this is a band of mountains ten kilometres wide.
const CIRQUES_KEPT: usize = 512;

thread_local! {
    static CIRQUES: std::cell::RefCell<TileStore<Option<Cirque>>> =
        std::cell::RefCell::new(TileStore::<Option<Cirque>>::new(CIRQUES_KEPT));
}

/// A cirque, once its site has been accepted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Cirque {
    pub x: f64,
    pub z: f64,
    /// The height of its flat floor.
    pub floor: f64,
    /// How far the floor reaches from its middle.
    pub radius: f64,
    /// Whether a tarn is tried on its floor.
    pub tarn: bool,
}

/// Linear between the rows of a table, flat past its ends.
fn along(table: &[(f64, f64)], x: f64) -> f64 {
    let first = table[0];
    if x <= first.0 {
        return first.1;
    }
    for pair in table.windows(2) {
        let ((x0, y0), (x1, y1)) = (pair[0], pair[1]);
        if x <= x1 {
            return y0 + (y1 - y0) * (x - x0) / (x1 - x0);
        }
    }
    table[table.len() - 1].1
}

/// A ravine's share of its depth, through the trough's ramp: what `ranges`
/// cuts with under full ice, in place of the ravine squared.
pub(super) fn trough(ravine: f64) -> f64 {
    smoothstep(TROUGH_WALL.0, TROUGH_WALL.1, ravine)
}

impl WorldGen {
    /// Whether this world draws the ice and the volcanoes: a planet of the
    /// `Catchments` edition, unless switched off for a picture.
    pub(super) fn ice_and_fire(&self) -> bool {
        self.catchments() && ice_and_fire()
    }

    /// **How much of a column lay under the ice at its greatest**, 0 .. 1:
    /// the lowland sheet or a range's valley glaciers. Nought in every world
    /// but the newest edition's, and on the cap. See the module note.
    pub(super) fn glaciation(&self, gx: i32, gz: i32) -> f64 {
        if !self.ice_and_fire() {
            return 0.0;
        }
        self.glaciation_at(gx, gz, self.highland(gx, gz))
    }

    /// `glaciation` at a column whose highland is already in hand: what the
    /// ranges ask, from inside the range they are drawing.
    pub(super) fn glaciation_at(&self, gx: i32, gz: i32, highland: f64) -> f64 {
        if !self.ice_and_fire() {
            return 0.0;
        }
        let Some(lap) = self.lap() else {
            return 0.0;
        };
        let degrees = self.degrees_north(gz).abs();
        let crest = self.range_crest(highland);
        let alpine = smoothstep(ICE_LINE_RAMP.0, ICE_LINE_RAMP.1, crest - along(&ICE_LINE, degrees));
        if degrees < SHEET.0 - SHEET_WANDER {
            return alpine;
        }
        let spacing = SHEET_WANDER_SPACING * lap.blocks_per_degree();
        let wander = self.fbm(&self.warp_noise, f64::from(gx) - 31_013.0, f64::from(gz) + 8_819.0, 1.0 / spacing, 2);
        let sheet = smoothstep(SHEET.0, SHEET.1, degrees + SHEET_WANDER * wander);
        sheet.max(alpine)
    }

    /// Whether a column is in the scoured lowland: the sheet's country, low
    /// and away from a range. For the lakes and the erratics.
    pub(super) fn scoured(&self, gx: i32, gz: i32) -> bool {
        self.glaciation(gx, gz) > 0.6 && self.highland(gx, gz) < 0.55
    }

    // ---- the cirques ----

    /// The cirque of a cirque cell, if its site is accepted; remembered per
    /// thread, as a pond's site is.
    pub(super) fn cirque_site(&self, cell_x: i32, cell_z: i32) -> Option<Cirque> {
        let key = (self.key(), cell_x, cell_z);
        let known = CIRQUES.with(|store| store.borrow().tiles.get(&key).copied());
        if let Some(site) = known {
            return site;
        }
        let site = self.judge_cirque(cell_x, cell_z);
        CIRQUES.with(|store| *store.borrow_mut().get_or_insert(key, || site))
    }

    /// Where a cirque cell would put its cirque's middle, from hashes alone:
    /// in one of its four inner pond cells, a pond's margin in from that
    /// cell's edges, so a tarn tried there fits its own pond cell.
    fn cirque_candidate(&self, cell_x: i32, cell_z: i32) -> (i32, i32) {
        let pond = super::scale::EARTH_POND_CELL;
        let roll = hash2(self.wrap_cell(cell_x, CIRQUE_CELL), cell_z, self.seed.wrapping_add(0xC1C0));
        let (px, pz) = (1 + (roll & 1) as i32, 1 + ((roll >> 1) & 1) as i32);
        let margin = super::scale::EARTH_POND_LARGEST + 8;
        let play = (pond - 2 * margin) as u32;
        (
            cell_x * CIRQUE_CELL + px * pond + margin + ((roll >> 4) % play) as i32,
            cell_z * CIRQUE_CELL + pz * pond + margin + ((roll >> 14) % play) as i32,
        )
    }

    /// The uncached half of `cirque_site`: a cirque is cut where the ice was
    /// thick, high on a range's flank -- under its crest, over its foot --
    /// with ground above it to be the headwall and ground below it for the
    /// lip to look out over.
    fn judge_cirque(&self, cell_x: i32, cell_z: i32) -> Option<Cirque> {
        if !self.ice_and_fire() {
            return None;
        }
        let (cx, cz) = self.cirque_candidate(cell_x, cell_z);
        if self.glaciation(cx, cz) < 0.55 || self.polar_cap(cx, cz) > 0.0 {
            return None;
        }
        let highland = self.highland(cx, cz);
        let relief = self.planet_ranges(cx, cz, highland, 1.0)?;
        if !(0.3..=0.85).contains(&relief.massif) {
            return None;
        }
        let ground = self.laid_land(cx, cz).0;
        if ground < f64::from(SEA_LEVEL) + 40.0 {
            return None;
        }
        let probe = 40;
        let around: Vec<f64> =
            [(probe, 0), (-probe, 0), (0, probe), (0, -probe)].iter().map(|&(dx, dz)| self.laid_land(cx + dx, cz + dz).0).collect();
        let (low, high) = around.iter().fold((f64::MAX, f64::MIN), |(lo, hi), &h| (lo.min(h), hi.max(h)));
        // On a flank: something to cut a headwall into, and somewhere for the
        // floor to look out over. A summit or a saddle is neither.
        if high - ground < 8.0 || ground - low < 6.0 {
            return None;
        }
        // Not where a fjord comes up the valley: the sea would be let into
        // the floor through its lip, and a tarn tried there is half a fjord.
        if self.fjord_ground(cx, cz, ground) < ground {
            return None;
        }
        let roll = hash2(self.wrap_cell(cell_x, CIRQUE_CELL), cell_z, self.seed.wrapping_add(0x7A27));
        let radius = CIRQUE_FLOOR.0 + (CIRQUE_FLOOR.1 - CIRQUE_FLOOR.0) * f64::from(roll % 1_000) / 1_000.0;
        Some(Cirque {
            x: f64::from(cx),
            z: f64::from(cz),
            floor: (ground - CIRQUE_SINK).round(),
            radius,
            tarn: (roll >> 12) % 3 < TARN_SHARE,
        })
    }

    /// The cirque whose footprint a column is in, and how far from its middle.
    fn cirque_near(&self, gx: i32, gz: i32) -> Option<(Cirque, f64)> {
        let (cell_x, cell_z) = (gx.div_euclid(CIRQUE_CELL), gz.div_euclid(CIRQUE_CELL));
        let (cx, cz) = self.cirque_candidate(cell_x, cell_z);
        let (dx, dz) = (f64::from(gx - cx), f64::from(gz - cz));
        let reach = CIRQUE_FLOOR.1 + CIRQUE_REACH;
        if dx * dx + dz * dz > reach * reach {
            return None;
        }
        let cirque = self.cirque_site(cell_x, cell_z)?;
        Some((cirque, dx.hypot(dz)))
    }

    /// The ground with a cirque cut into it: the floor flat, the headwall
    /// over it on the uphill side, a lip built up to the floor's level on the
    /// downhill side and falling away a block a block in front of it. The
    /// ground itself outside every cirque's footprint.
    pub(super) fn cirque_ground(&self, gx: i32, gz: i32, ground: f64) -> f64 {
        let Some((cirque, d)) = self.cirque_near(gx, gz) else {
            return ground;
        };
        if d <= cirque.radius {
            return cirque.floor;
        }
        let out = d - cirque.radius;
        if out >= CIRQUE_REACH {
            return ground;
        }
        let shaped = if ground > cirque.floor {
            ground.min(cirque.floor + HEADWALL * out * out)
        } else {
            ground.max(cirque.floor - 1.1 * out)
        };
        shaped + (ground - shaped) * smoothstep(CIRQUE_REACH - 10.0, CIRQUE_REACH, out)
    }

    /// How much of a cirque's floor and headwall a column is in, 0 .. 1: what
    /// the rocky coast's lift is kept out of (`terrain_height`), as it is
    /// kept out of a valley and a cone. **A cirque near the sea was lifted
    /// with the coast's hinterland**, and the lift is not even -- the coast's
    /// rock and its cliff wander across a few hundred blocks -- so a floor
    /// cut level stood five to twenty blocks out of level, and not one tarn
    /// of thirteen cirques round the glaciated flanks of seed 1337 proved its
    /// basin once the rift coasts had moved the rocky country inland.
    pub(super) fn cirque_cover(&self, gx: i32, gz: i32) -> f64 {
        if !self.ice_and_fire() {
            return 0.0;
        }
        self.cirque_near(gx, gz).map_or(0.0, |(cirque, d)| smoothstep(cirque.radius + CIRQUE_REACH, cirque.radius + 8.0, d))
    }

    /// The tarn a pond cell is to try, if a cirque with one has its middle in
    /// the cell: its middle and the floor's reach, for `lake_candidate`.
    pub(super) fn tarn_in_pond_cell(&self, cell_x: i32, cell_z: i32) -> Option<(i32, i32, i32)> {
        if !self.ice_and_fire() {
            return None;
        }
        let pond = super::scale::EARTH_POND_CELL;
        let per = CIRQUE_CELL / pond;
        let (cirque_x, cirque_z) = (cell_x.div_euclid(per), cell_z.div_euclid(per));
        let (cx, cz) = self.cirque_candidate(cirque_x, cirque_z);
        if (cx.div_euclid(pond), cz.div_euclid(pond)) != (cell_x, cell_z) {
            return None;
        }
        let cirque = self.cirque_site(cirque_x, cirque_z).filter(|c| c.tarn)?;
        // The tarn and its rim within the flat floor.
        let largest = super::scale::EARTH_POND_LARGEST;
        let radius = ((cirque.radius / 1.18) as i32 - 3).min(largest);
        Some((cx, cz, radius))
    }

    /// The pond a cell is to try on a cirque's floor or in a crater, if it
    /// has one: `tarn_in_pond_cell` or `crater_lake_in_pond_cell`.
    pub(super) fn ice_fire_pond(&self, cell_x: i32, cell_z: i32) -> Option<(i32, i32, i32)> {
        if !self.ice_and_fire() {
            return None;
        }
        self.tarn_in_pond_cell(cell_x, cell_z).or_else(|| self.crater_lake_in_pond_cell(cell_x, cell_z))
    }

    // ---- the fjords ----

    /// **The ground with a fjord cut into it**: along the zero lines of a slow
    /// field in a glaciated range country at the coast, from the shelf in to
    /// where the country has climbed `FJORD_HEAD`, the ground let down to a flat floor
    /// under the sea with walls a few dozen blocks wide. `height` is the
    /// terrain with its rivers and its coast; what is handed back is only ever
    /// lower. See the module note.
    pub(super) fn fjord_ground(&self, gx: i32, gz: i32, height: f64) -> f64 {
        if !self.ice_and_fire() || self.degrees_north(gz).abs() < FJORD_LATITUDE {
            return height;
        }
        // **How far inland, by how far the coast spline has climbed**, not by
        // the coast's distance: the distance is the spline over its slope,
        // infinite where the spline lies flat, and a fjord gated on it ended
        // in steps a lattice cell wide wherever a flat came in -- a staircase
        // of sea cut into the shore, measured on the first picture.
        let coast = self.coast_at(gx, gz);
        if !(FJORD_MOUTH - FJORD_FADE_SLACK..FJORD_HEAD + FJORD_FADE_SLACK).contains(&coast.base) {
            return height;
        }
        // The cold rocky coast `coasts` already draws, mountainous: Norway,
        // not the Baltic. The column's own, for the width; where the fjord
        // country and its head end is read off a lattice (`fjord_fade`).
        let country = self.fjord_country(gx, gz, coast.rock);
        let fade = self.fjord_fade(gx, gz);
        if fade <= 0.0 {
            return height;
        }
        // The fjords' own lines: the zero lines of a slow field, a few
        // hundred blocks apart, wherever they cross the coast. Its slope is
        // read over a few blocks, which turns the field's value into a
        // distance from the line.
        //
        // **The slope is floored** (`FJORD_SLOPE_FLOOR`): between two lines
        // that come close the field rises a little and turns back, its slope
        // falls to nothing at the turn, and the distance read off it was
        // infinite -- a column the cut never reached, standing in the middle
        // of the water a block or two thick and as tall as the country: the
        // rock needles the owner found in the first fjord's picture.
        let (x, z) = (f64::from(gx), f64::from(gz));
        let line = |x: f64, z: f64| self.fbm(&self.river_noise, x + 12_011.0, z - 7_717.0, 1.0 / FJORD_SPACING, 2);
        let distance_at = |x: f64, z: f64| {
            let here = line(x, z);
            let step = 4.0;
            let slope = ((line(x + step, z) - here) / step).hypot((line(x, z + step) - here) / step);
            here.abs() / slope.max(FJORD_SLOPE_FLOOR / FJORD_SPACING)
        };
        let distance = distance_at(x, z);
        let size = 0.5 + 0.5 * self.fbm(&self.river_noise, x - 3_303.0, z + 9_901.0, 1.0 / (FJORD_SPACING * 3.0), 1);
        // **Narrower toward the edge of the country, not shallower**: a fjord
        // half as deep as the country is cold was a dip of a few blocks in a
        // coastal meadow, which no one reads as anything. It is a fjord or it
        // is not, and the country decides how big.
        let half = (FJORD_NARROW + (FJORD_WIDE - FJORD_NARROW) * size) * (0.35 + 0.65 * country);
        // Deepest at the mouth, shoaling to a few blocks under the sea at the
        // head, where the river comes in; and the head itself let out over its
        // last two fifths, so the trough runs on up the valley as the river's.
        let inland = (coast.base / FJORD_HEAD).clamp(0.0, 1.0);
        let deep = FJORD_DEPTH.0 + (FJORD_DEPTH.1 - FJORD_DEPTH.0) * size;
        let floor = f64::from(SEA_LEVEL) - 3.0 - (deep - 3.0) * (1.0 - inland);
        // **The walls rise at a slope, not to the country's height in one
        // band** (`FJORD_WALL`): the floor flat across the middle, then a wall
        // climbing a couple of blocks a block from its edge until it meets
        // the country -- the higher the country, the wider the trough at its
        // top, as a glacier's is. The wall's foot wanders a few blocks along
        // its length and the climb is broken into benches (`fjord_benches`),
        // so the top edge is ledges and talus and not one ruled line. It was
        // a share of the height across the outer half of the half width: a
        // wall a hundred and fifty blocks tall over thirty, sheer, with the
        // country's flat top meeting it at a knife edge -- slabs, not rock.
        let wobble = FJORD_WOBBLE * self.fbm(&self.river_noise, x * 0.5 + 811.0, z * 0.5 - 2_207.0, 1.0 / 24.0, 2);
        let flat = 0.55 * half;
        let reach = flat + (height - floor + FJORD_BENCH) / FJORD_WALL + FJORD_WOBBLE;
        // **Where the fjord lets go it narrows, it does not shoal** (`fjord_fade`):
        // the fade moves the column away from the line by as much as the whole
        // trough is wide, so the fjord tapers to its end with its floor and its
        // walls as they are. Blended toward the country instead, a half-faded
        // fjord was a shelf at half the country's height, and the remnants
        // between two of them stood out of the water as fins again.
        let shift = (1.0 - fade) * (reach + FJORD_SLIVER);
        let distance = distance + shift;
        if distance >= reach + FJORD_SLIVER {
            return height;
        }
        let wall = |distance: f64| floor + self.fjord_benches((distance + wobble - flat).max(0.0) * FJORD_WALL, x, z);
        let mut cut = wall(distance);
        // **No sliver between two cuts** (`FJORD_SLIVER`): a column whose two
        // sides, a few blocks off along any of four ways, are both under the
        // water of a fjord is a remnant between two troughs, and goes with them -- to
        // the lower of the two walls there, which leaves a low rounded skerry
        // where the remnant was broad enough to have a body and nothing where
        // it was a fin. Rejected: widening every fjord by as much, which
        // drowns the headlands between two that are honestly apart.
        if cut < height {
            for (dx, dz) in [(1.0, 0.0), (0.0, 1.0), (FRAC_1_SQRT_2, FRAC_1_SQRT_2), (FRAC_1_SQRT_2, -FRAC_1_SQRT_2)] {
                let (ax, az) = (x + dx * FJORD_SLIVER, z + dz * FJORD_SLIVER);
                let (bx, bz) = (x - dx * FJORD_SLIVER, z - dz * FJORD_SLIVER);
                let (da, db) = (distance_at(ax, az) + shift, distance_at(bx, bz) + shift);
                let (wa, wb) = (wall(da), wall(db));
                if wa < f64::from(SEA_LEVEL) && wb < f64::from(SEA_LEVEL) {
                    cut = cut.min(wa.max(wb) + 0.5 * (wall(distance) - floor).min(FJORD_SKERRY));
                }
            }
        }
        height.min(cut)
    }

    /// How much of a fjord country a column's coast is, 0 .. 1: mountainous,
    /// glaciated and rock.
    fn fjord_country(&self, gx: i32, gz: i32, rock: f64) -> f64 {
        smoothstep(FJORD_HIGHLAND.0, FJORD_HIGHLAND.1, self.highland(gx, gz))
            * smoothstep(0.3, 0.6, self.glaciation(gx, gz))
            * smoothstep(0.2, 0.6, rock)
    }

    /// **How much of a fjord's cut a column takes, eased over a lattice**
    /// (`FJORD_FADE_CELL`): its head, where the coast has climbed
    /// `FJORD_HEAD`, and the edge of the fjord country. Both were read at the
    /// column and both turn over in a few blocks on a steep coast -- the
    /// spline climbs three blocks a block, and the province's highland
    /// crossed the country's floor in four -- so a fjord cut full depth on
    /// one column was not cut at all on the next: a wall of the whole
    /// country's height, sheer, along the edge of the country and across the
    /// head. That wall, seen end on from the water, was the row of "обрубки"
    /// in the ground picture. Read at the corners and between them, the
    /// fjord lets go over a cell at the least.
    fn fjord_fade(&self, gx: i32, gz: i32) -> f64 {
        let cell = FJORD_FADE_CELL;
        let (cx, cz) = (gx.div_euclid(cell), gz.div_euclid(cell));
        let side = f64::from(cell);
        let (fx, fz) = (f64::from(gx.rem_euclid(cell)) / side, f64::from(gz.rem_euclid(cell)) / side);
        let corner = |i: i32, j: i32| {
            let (x, z) = ((cx + i) * cell, (cz + j) * cell);
            if self.degrees_north(z).abs() < FJORD_LATITUDE || self.polar_cap(x, z) > 0.0 {
                return 0.0;
            }
            let coast = self.coast_at(x, z);
            if !(FJORD_MOUTH..FJORD_HEAD).contains(&coast.base) {
                return 0.0;
            }
            let inland = (coast.base / FJORD_HEAD).clamp(0.0, 1.0);
            smoothstep(1.0, 0.6, inland) * smoothstep(0.05, 0.3, self.fjord_country(x, z, coast.rock))
        };
        let (a, b, c, d) = (corner(0, 0), corner(1, 0), corner(0, 1), corner(1, 1));
        if a.max(b).max(c).max(d) <= 0.0 {
            return 0.0;
        }
        let (top, bottom) = (a + (b - a) * fx, c + (d - c) * fx);
        top + (bottom - top) * fz
    }

    /// A fjord wall's climb broken into benches: `rise` blocks over the
    /// floor made a flight of ledges `FJORD_BENCH` tall, each riser steep and
    /// each tread sloping back, the phase wandering so no two ledges line up.
    fn fjord_benches(&self, rise: f64, x: f64, z: f64) -> f64 {
        let phase = 0.5 * self.fbm(&self.river_noise, x * 0.5 - 5_101.0, z * 0.5 + 3_301.0, 1.0 / 40.0, 1);
        let t = rise / FJORD_BENCH + phase;
        let step = t.floor();
        let riser = smoothstep(0.0, 0.7, t - step);
        (FJORD_BENCH * (step + riser - phase)).max(0.0).min(rise + FJORD_BENCH)
    }

    // ---- the moraines ----

    /// How high a moraine stands at a column, in blocks: nought off every
    /// moraine. A ridge either side of a contour of the ice field
    /// (`MORAINES`), broken along its length.
    pub(super) fn moraine(&self, gx: i32, gz: i32) -> f64 {
        let ice = self.glaciation(gx, gz);
        // Only in the band of the field the contours are in: most of the
        // world is answered by this compare. Not by a distance in ice units
        // from each contour, which was tried first -- the valley glaciers'
        // field is steep where a province's highland turns, and a refusal
        // in ice units cut the moraine off short at a straight edge there.
        if ice <= MORAINE_BAND.0 || ice >= MORAINE_BAND.1 || self.polar_cap(gx, gz) > 0.0 {
            return 0.0;
        }
        let step = ICE_SLOPE_STEP;
        let east = self.glaciation(gx + step as i32, gz);
        let south = self.glaciation(gx, gz + step as i32);
        let slope = ((east - ice) / step).hypot((south - ice) / step);
        if slope <= 1e-9 {
            return 0.0;
        }
        // **The line wanders in blocks, not in ice**: a contour of a slow
        // field read off a lattice is a run of straight segments, and the
        // first moraines were ruled lines across the country. A loop of the
        // terminal moraine round each lobe of the ice is what a real one is,
        // so the line is pushed about by a field turning over in a couple of
        // hundred blocks -- the same blocks on any planet, since a lobe is the
        // ice's size and not the planet's.
        let wander = MORAINE_WANDER * self.fbm(&self.grain_noise, f64::from(gx) - 9_011.0, f64::from(gz) + 2_203.0, 1.0 / MORAINE_WANDER_SPACING, 2);
        let breaks = smoothstep(-0.25, 0.25, self.fbm(&self.grain_noise, f64::from(gx) + 7_707.0, f64::from(gz) - 3_301.0, 1.0 / MORAINE_BREAKS, 2));
        MORAINES
            .iter()
            .map(|&(at, high)| {
                let off = ((ice - at) / slope + wander).abs() / MORAINE_HALF_WIDTH;
                if off >= 1.0 {
                    0.0
                } else {
                    let bump = 1.0 - off * off;
                    high * bump * bump
                }
            })
            .fold(0.0, f64::max)
            * breaks
    }

    /// The ground with the ice's work laid on it, before the rivers: a cirque
    /// cut into it and a moraine laid over it. The ground itself in any world
    /// but the newest edition's.
    pub(super) fn glacial_ground(&self, gx: i32, gz: i32, ground: f64) -> f64 {
        if !self.ice_and_fire() {
            return ground;
        }
        let ground = self.cirque_ground(gx, gz, ground);
        // A moraine on land only: under the sea it would be a bar no one sees.
        let land = smoothstep(f64::from(SEA_LEVEL) + 1.0, f64::from(SEA_LEVEL) + 4.0, ground);
        if land <= 0.0 {
            return ground;
        }
        ground + self.moraine(gx, gz) * land
    }

    /// **What a moraine is made of**: gravel, with the cobbles the ice
    /// dropped in patches through it. `None` off every moraine.
    pub(super) fn glacial_surface(&self, gx: i32, gz: i32) -> Option<Surface> {
        if !self.ice_and_fire() || self.moraine(gx, gz) < 0.8 {
            return None;
        }
        let roll = hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0x30A1));
        Some(Surface { top: if roll.is_multiple_of(4) { BLOCK_COBBLESTONE } else { BLOCK_GRAVEL }, filler: BLOCK_GRAVEL, soil: 3 })
    }

    /// Whether an erratic lies rooted at this column: one in
    /// `ERRATIC_SPACING` of the scoured plain's columns, by hash first.
    pub(super) fn erratic_here(&self, gx: i32, gz: i32) -> bool {
        self.ice_and_fire()
            && hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0xE7A7)).is_multiple_of(ERRATIC_SPACING)
            && self.glaciation(gx, gz) > 0.35
            && self.highland(gx, gz) < 0.6
    }
}

#[cfg(test)]
#[path = "glacial_tests.rs"]
pub(super) mod tests;
