//! Volcanoes: the cones of an active margin's arc, the shields of the ocean
//! islands, the lava fields round them and the cinder cones on their flanks.
//! For a planet of the `Catchments` edition only (`Edition`), and a landform
//! only.
//!
//! ## What was asked
//!
//! "Нереалистичная генерация", item seven. The plates already say where the
//! lava comes up (`plates`: the active margins, the hot spots under the ocean
//! islands) and the province's rock says so (`WorldGen::province_rock`:
//! andesite on an arc's ranges, basalt on its coast and on an island) -- but
//! nothing on the ground did. An arc was a range of andesite shaped exactly as
//! a range of limestone, and over the granite line (`stratum`) its summits
//! were granite, the one rock an arc's peaks are not.
//!
//! ## What is drawn
//!
//! * **A stratovolcano** on an active margin: a cone standing a hundred and
//!   forty to two hundred and twenty blocks over the country it was built
//!   on, steep at its summit and spreading at its foot (`STRATO_PROFILE`), a
//!   crater at the top with a flat floor, and in one crater in two a lake on
//!   that floor -- a pond tried there like any other (`lake_site`), so it is
//!   a proved basin, and refused where the floor will not hold it. Andesite
//!   to its summit: the granite line is not asked of a volcano.
//! * **One volcano to a cell** (`volcano_cell`), tried at a few places in the
//!   cell and placed at the first where the margin is strong, and only one
//!   cell in `VOLCANO_SHARE`: the Andes' and the Cascades' great cones are
//!   fifty to a hundred kilometres apart along the arc, and the cell is sixteen
//!   kilometres on a planet of the Earth's size. On a small planet the cell
//!   shrinks to four, because the arc does: a planet sixty-five kilometres
//!   round has a margin a kilometre wide.
//! * **Out at sea** -- the arc's sea side is over the trench -- the cone
//!   stands up through the water as a volcanic island, as the Aleutians and
//!   the Lesser Antilles do. Nothing special makes it: the cone is laid on
//!   the sea floor and the sea floor is the country it was built on.
//! * **A shield on every ocean island** (`island_shield`): the hot spot's
//!   island rises as a broad dome a seventh as high as it is wide, basalt
//!   through, and a big one has a caldera at its summit. The island's own
//!   field still lays its shore and its slope into the abyss.
//! * **Lava fields** (`lava`): tongues of rough basalt running out from a
//!   cone over its apron, a couple of blocks over the ground they buried,
//!   jagged block to block and with nothing growing on them -- trees root in
//!   turf (`place_trees`), and a flow is bare rock. Between the tongues the
//!   older ground keeps its turf, so a lava country is black and green in
//!   stripes.
//! * **Cinder cones** (`Cinder`): three to six small steep cones of scoria --
//!   tuff, with basalt gravel on top -- on a volcano's flanks and apron, each
//!   with its own little crater.
//!
//! The snow on a cone is the snow every summit has (`land_biome`): a cone
//! over the mountain line is snowy peaks by its temperature and height, and
//! the summits of the tropics stay bare.
//!
//! ## Deliberately not here
//!
//! **No eruption, no hot rock, no lava block.** An active volcano is a
//! mechanic -- a danger with a timetable, ash on the crops, a reason to leave
//! a valley -- and it wants to be designed as one, with the server owning its
//! clock. This draws the mountain an eruption would come out of. A crater is
//! cold rock; a lava field is basalt.
//!
//! ## Rejected
//!
//! * **Cones out of a noise field**, every peak of a field over a line made
//!   into a cone. It is the cheaper lookup and the wrong distribution: a
//!   field's peaks are where its octaves agree, which is everywhere at once,
//!   and an arc's volcanoes are a line along the margin, spaced by the depth
//!   the plate melts at. A list per cell, placed off the margin field, is
//!   both.
//! * **A volcano in every cell on the arc.** Measured from orbit the arc was
//!   a row of pimples a few kilometres apart; real arcs are tens.
//! * **Laying the cones into the drainage networks' ground** so the rivers
//!   run round them. A region of the network is seconds of work and its
//!   ground is read twenty thousand times a region; a volcano is a few square
//!   kilometres in thousands. The rivers end at a cone's foot instead
//!   (`volcanic_cover`), as they end at the ice -- a river dammed by a cone is
//!   what happens on the ground, too.
//!
//! ## Old worlds
//!
//! None of this is asked outside the `Catchments` edition; `ice_and_fire`
//! says so, and `PRIMITIVE_ICE_FIRE=0` turns it off in that edition as well.

use super::{hash2, smoothstep, Surface, TileStore, WorldGen, MAX_HEIGHT};
use crate::types::{BlockId, BLOCK_ANDESITE, BLOCK_BASALT, BLOCK_BASALT_GRAVEL, BLOCK_BASALT_SAND, BLOCK_GRAVEL, BLOCK_SAND, BLOCK_SNOW, BLOCK_TUFF};

/// How strong the active margin has to be (`plates::Continents::arc`, the
/// slow field `SLOW_ARC`) where a volcano stands: well inside the arc, where
/// the plate under it is at the depth it melts.
const ARC_LINE: f64 = 0.6;
/// One cell in this many on the arc holds a volcano.
const VOLCANO_SHARE: u32 = 2;
/// How many places in a cell a volcano is tried at before the cell is
/// refused: the arc is narrower than a cell, and one try would miss it.
const VOLCANO_TRIES: u32 = 10;

/// A stratovolcano's height over the country it was built on, in blocks:
/// the lowest and highest rolled.
const STRATO_HEIGHT: (f64, f64) = (140.0, 220.0);
/// How far a cone's foot reaches, as a share of its height: a cone three
/// and a third times as wide as it is high at the foot, which with the
/// profile's power is about thirty degrees at the summit and a few at the
/// foot -- Fuji's shape, and Rainier's.
const STRATO_SPREAD: f64 = 3.3;
/// The power of a cone's profile: `(1 - t)^p` from the summit out. Over one
/// the cone is concave, steep at the top and spreading at the foot.
const STRATO_PROFILE: f64 = 1.8;
/// A crater's flat floor, from its middle, and how far its inner wall rises
/// past that to the rim. The floor is wider than the widest pond and its
/// rim (twenty), so a crater lake's rim is read off a flat floor.
const CRATER_FLOOR: (f64, f64) = (26.0, 34.0);
const CRATER_WALL: f64 = 22.0;
/// How deep a crater's floor lies under its rim.
const CRATER_DEPTH: (f64, f64) = (16.0, 28.0);

/// How far out a cone's lava tongues run, as shares of its foot's reach:
/// from part way up its flank to past its foot.
const LAVA_REACH: (f64, f64) = (0.35, 1.65);
/// How many tongues a cone's lava runs out in, round it.
const LAVA_TONGUES: f64 = 7.0;
/// How thick a flow stands over what it buried, in blocks, before the
/// roughness.
const LAVA_THICKNESS: f64 = 2.0;

/// A cinder cone's reach and height, and how many a volcano has.
const CINDER_RADIUS: (f64, f64) = (38.0, 64.0);
const CINDER_HEIGHT: (f64, f64) = (16.0, 32.0);
const CINDERS: (u32, u32) = (3, 6);
/// How far from a volcano's middle its cinder cones stand, as shares of its
/// foot's reach.
const CINDER_RING: (f64, f64) = (0.8, 1.9);
const CINDERS_MOST: usize = 6;

/// How far everything of a volcano reaches from its middle at most: the
/// widest cone's lava, and its furthest cinder cone with its own reach.
/// Its cell keeps the volcano's middle this far in from every edge, so a
/// column asks one cell.
const VOLCANO_REACH: f64 = STRATO_HEIGHT.1 * STRATO_SPREAD * CINDER_RING.1 + CINDER_RADIUS.1 + 4.0;

/// A shield's height as a share of its island's reach, and the most it
/// stands: a seventh, so its slopes are the few degrees Mauna Loa's are.
const SHIELD_RISE: f64 = 0.14;
const SHIELD_HIGHEST: f64 = 40.0;
/// How far a shield spreads past its island's radius.
const SHIELD_SPREAD: f64 = 1.15;
/// How big an island has to be for a caldera, and the caldera's reach and
/// depth.
const CALDERA_FROM: f64 = 110.0;
const CALDERA_SHARE: f64 = 0.12;
const CALDERA_DEPTH: f64 = 7.0;

/// How far a cone's outline wanders in and out of its circle, as a share of
/// its distance, and over how many blocks the wander turns.
const CONE_WOBBLE: f64 = 0.16;
const CONE_WOBBLE_SPACING: f64 = 380.0;

/// How many volcano cells one thread remembers.
const VOLCANOES_KEPT: usize = 64;

thread_local! {
    static VOLCANOES: std::cell::RefCell<TileStore<Option<Volcano>>> =
        std::cell::RefCell::new(TileStore::<Option<Volcano>>::new(VOLCANOES_KEPT));
    /// Where each cell's volcano would stand, before it is built
    /// (`volcano_middle`): a few bytes a cell, so it keeps a wider band
    /// than the volcanoes themselves.
    static MIDDLES: std::cell::RefCell<TileStore<Option<(i32, i32)>>> =
        std::cell::RefCell::new(TileStore::<Option<(i32, i32)>>::new(4 * VOLCANOES_KEPT));
}

/// A cinder cone: where, the ground it stands on, its reach and height.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Cinder {
    pub x: f64,
    pub z: f64,
    pub base: f64,
    pub radius: f64,
    pub height: f64,
}

/// A stratovolcano, once its cell has placed it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Volcano {
    pub x: f64,
    pub z: f64,
    /// The ground it was built on.
    pub base: f64,
    /// How high it stands over that.
    pub height: f64,
    /// How far its foot reaches.
    pub radius: f64,
    /// Its crater's flat floor's reach, and the height of that floor.
    pub crater: f64,
    pub crater_floor: f64,
    /// Whether a lake is tried on the crater's floor.
    pub lake: bool,
    pub cinders: [Cinder; CINDERS_MOST],
    pub count: usize,
}

impl Volcano {
    /// The cone's surface at a distance from its middle, before its crater.
    fn cone(&self, d: f64) -> f64 {
        let t = (d / self.radius).min(1.0);
        self.base + self.height * (1.0 - t).powf(STRATO_PROFILE)
    }

    /// The crater's rim and what reaches it.
    fn rim(&self) -> (f64, f64) {
        let reach = self.crater + CRATER_WALL;
        (reach, self.cone(reach))
    }
}

/// A unit number off a hash.
fn unit(bits: u32) -> f64 {
    f64::from(bits % 10_000) / 10_000.0
}

impl WorldGen {
    /// The side of a volcano's cell on this planet: sixteen kilometres, the
    /// island's cell, on a planet big enough to have arcs that long; four on
    /// the smallest, whose arcs are a kilometre wide; eight between. Every one
    /// a power of two under `LAP_UNIT`, so the cells tile every lap.
    ///
    /// **Chosen by how long a degree is**, not by the lap: a margin is so many
    /// degrees wide on any planet, and a degree is the one length a planet
    /// that stops being a cylinder will still have.
    pub(super) fn volcano_cell(&self) -> i32 {
        let degree = self.lap().map_or(0.0, |lap| lap.blocks_per_degree());
        match degree {
            d if d <= 200.0 => 4_096,
            d if d <= 1_500.0 => 8_192,
            _ => super::scale::ISLAND_CELL,
        }
    }

    /// How much of an active margin a column is in, read off the plates
    /// exactly (`plates::Continents::arc`).
    ///
    /// **Not off the slow lattice** (`slow_field_pair`), which was tried
    /// first: a cell's tries are kilometres apart, and every one of them
    /// built a tile of eleven slow fields at twenty-five lattice points to
    /// read one of them -- the spawn search, which asks columns all over a
    /// continent, went from five seconds to twenty and to a hundred and fifty
    /// on a medium planet in a debug build. The plates' own answer is a walk
    /// over a dozen pieces.
    pub(super) fn margin_at(&self, gx: i32, gz: i32) -> f64 {
        self.planet_continents(gx, gz).map_or(0.0, |c| c.arc)
    }

    /// The volcano of a cell, if it has one; remembered per thread.
    pub(super) fn volcano_site(&self, cell_x: i32, cell_z: i32) -> Option<Volcano> {
        let key = (self.key(), cell_x, cell_z);
        let known = VOLCANOES.with(|store| store.borrow().tiles.get(&key).copied());
        if let Some(site) = known {
            return site;
        }
        let site = self.place_volcano(cell_x, cell_z);
        VOLCANOES.with(|store| *store.borrow_mut().get_or_insert(key, || site))
    }

    /// **Every place a cell's volcano may stand**, in the order they are
    /// tried, from hashes alone; `None` for a cell the share refuses. The
    /// volcano, if the cell has one, stands at exactly one of these
    /// (`volcano_middle`), which is what lets `volcano_near` refuse a column
    /// out of reach of all of them without asking the plates anything.
    fn volcano_tries(&self, cell_x: i32, cell_z: i32) -> Option<[(i32, i32); VOLCANO_TRIES as usize]> {
        let cell = self.volcano_cell();
        let wrapped = self.wrap_cell(cell_x, cell);
        let salt = self.seed.wrapping_add(0x7011_CA70);
        if !hash2(wrapped, cell_z, salt).is_multiple_of(VOLCANO_SHARE) {
            return None;
        }
        let pond = super::scale::EARTH_POND_CELL;
        let margin = (VOLCANO_REACH.ceil() as i32).div_euclid(pond) + 1;
        let play = (cell / pond - 2 * margin) as u32;
        // The middle of a pond cell, so a crater lake tried there fits its
        // own pond cell (`crater_lake_in_pond_cell`).
        let mut tries = [(0, 0); VOLCANO_TRIES as usize];
        for (try_, at) in (0..VOLCANO_TRIES).zip(tries.iter_mut()) {
            let roll = hash2(wrapped, cell_z, salt ^ (0x9E37_79B9u32.wrapping_mul(try_ + 1)));
            let px = (cell_x * cell / pond + margin + (roll % play) as i32) * pond + pond / 2;
            let pz = (cell_z * cell / pond + margin + ((roll >> 16) % play) as i32) * pond + pond / 2;
            *at = (px, pz);
        }
        Some(tries)
    }

    /// **Where a cell's volcano stands, before it is built**: the first of
    /// its tries well inside an active margin and off the polar cap, or
    /// `None`; remembered per thread. The cone's height, its crater and its
    /// cinder cones are `place_volcano`'s, which reads the laid ground at
    /// eleven columns round this one.
    fn volcano_middle(&self, cell_x: i32, cell_z: i32) -> Option<(i32, i32)> {
        let key = (self.key(), cell_x, cell_z);
        if let Some(middle) = MIDDLES.with(|store| store.borrow().tiles.get(&key).copied()) {
            return middle;
        }
        let middle = self.volcano_tries(cell_x, cell_z).and_then(|tries| {
            tries.into_iter().find(|&(px, pz)| self.margin_at(px, pz) > ARC_LINE && self.polar_cap(px, pz) <= 0.0)
        });
        MIDDLES.with(|store| *store.borrow_mut().get_or_insert(key, || middle))
    }

    /// The uncached half of `volcano_site`.
    fn place_volcano(&self, cell_x: i32, cell_z: i32) -> Option<Volcano> {
        if !self.ice_and_fire() {
            return None;
        }
        let salt = self.seed.wrapping_add(0x7011_CA70);
        let (cx, cz) = self.volcano_middle(cell_x, cell_z)?;
        let roll = hash2(cx, cz, salt ^ 0x51DE);
        let wanted = STRATO_HEIGHT.0 + (STRATO_HEIGHT.1 - STRATO_HEIGHT.0) * unit(roll);
        let radius = wanted * STRATO_SPREAD;
        // The country it was built on: its middle and four points half way to
        // its foot, so a cone on a ridge is not lifted by the ridge.
        let half = (radius * 0.5) as i32;
        let base = [(0, 0), (half, 0), (-half, 0), (0, half), (0, -half)]
            .iter()
            .map(|&(dx, dz)| self.laid_land(cx + dx, cz + dz).0)
            .sum::<f64>()
            / 5.0;
        // Under the roof of the world, with room for the snow on its summit.
        let height = wanted.min(f64::from(MAX_HEIGHT) - 12.0 - base);
        if height < 60.0 {
            return None;
        }
        let crater = CRATER_FLOOR.0 + (CRATER_FLOOR.1 - CRATER_FLOOR.0) * unit(roll >> 8);
        let depth = CRATER_DEPTH.0 + (CRATER_DEPTH.1 - CRATER_DEPTH.0) * unit(roll >> 16);
        let mut volcano = Volcano {
            x: f64::from(cx),
            z: f64::from(cz),
            base,
            height,
            radius,
            crater,
            crater_floor: 0.0,
            lake: (roll >> 24).is_multiple_of(2),
            cinders: [Cinder::default(); CINDERS_MOST],
            count: 0,
        };
        volcano.crater_floor = (volcano.rim().1 - depth).round();
        let count = (CINDERS.0 + (roll >> 4) % (CINDERS.1 - CINDERS.0 + 1)) as usize;
        for i in 0..count {
            let bits = hash2(cx + i as i32, cz, salt ^ 0xC1DE);
            let angle = unit(bits) * std::f64::consts::TAU;
            let out = radius * (CINDER_RING.0 + (CINDER_RING.1 - CINDER_RING.0) * unit(bits >> 7));
            let (x, z) = (volcano.x + angle.cos() * out, volcano.z + angle.sin() * out);
            let ground = self.laid_land(x.round() as i32, z.round() as i32).0;
            let on_cone = if out < radius { volcano.cone(out) } else { f64::MIN };
            volcano.cinders[i] = Cinder {
                x,
                z,
                base: ground.max(on_cone),
                radius: CINDER_RADIUS.0 + (CINDER_RADIUS.1 - CINDER_RADIUS.0) * unit(bits >> 13),
                height: CINDER_HEIGHT.0 + (CINDER_HEIGHT.1 - CINDER_HEIGHT.0) * unit(bits >> 19),
            };
        }
        volcano.count = count;
        Some(volcano)
    }

    /// The volcano whose reach a column is in, and how far from its middle --
    /// **as the cone reckons it**: pushed in and out a seventh by a field of
    /// its own, so its foot and its lava are a wandering outline. Measured as
    /// a compass circle, the first cones stood out of the country and the sea
    /// as discs, the one shape nothing else on the ground has. Not near the
    /// summit, whose crater stays round: a crater is.
    ///
    /// **A column out of reach is refused before the volcano is built**,
    /// and before the plates are asked if it can be: the overview and the
    /// seam's search ask one column in each of thousands of cells, and
    /// building every cell's volcano to answer "nothing here" cost 0.36 ms
    /// of the overview's cell and the island's shield another 0.5
    /// (`what_volcanic_ground_costs_a_column_of_the_overview`). The
    /// answer is the same to the bit: the distance is the one measured
    /// below, from the same whole-block middle the built volcano has.
    pub(super) fn volcano_near(&self, gx: i32, gz: i32) -> Option<(Volcano, f64)> {
        if !self.ice_and_fire() {
            return None;
        }
        let cell = self.volcano_cell();
        let (cell_x, cell_z) = (gx.div_euclid(cell), gz.div_euclid(cell));
        let out_of_reach = |(x, z): (i32, i32)| (f64::from(gx) - f64::from(x)).hypot(f64::from(gz) - f64::from(z)) >= VOLCANO_REACH;
        let built = VOLCANOES.with(|store| store.borrow().tiles.get(&(self.key(), cell_x, cell_z)).copied());
        if built.is_none() {
            // Out of reach of every place the volcano may stand: hashes and
            // ten distances. Then of the one it does stand at: the plates.
            if self.volcano_tries(cell_x, cell_z)?.into_iter().all(out_of_reach) {
                return None;
            }
            if out_of_reach(self.volcano_middle(cell_x, cell_z)?) {
                return None;
            }
        }
        let volcano = match built {
            Some(site) => site?,
            None => self.volcano_site(cell_x, cell_z)?,
        };
        let d = (f64::from(gx) - volcano.x).hypot(f64::from(gz) - volcano.z);
        if d >= VOLCANO_REACH {
            return None;
        }
        let wobble = self.fbm(&self.ash_noise, f64::from(gx) + 1_103.0, f64::from(gz) + 4_409.0, 1.0 / CONE_WOBBLE_SPACING, 2);
        let wobble = CONE_WOBBLE * wobble * smoothstep(volcano.radius * 0.1, volcano.radius * 0.35, d);
        Some((volcano, d / (1.0 + wobble)))
    }

    /// How much of a lava tongue a column is in, 0 .. 1: tongues radiating
    /// from the cone, wandering on a slow field, out to `LAVA_REACH`.
    fn lava(&self, volcano: &Volcano, gx: i32, gz: i32, d: f64) -> f64 {
        let (inner, outer) = (volcano.radius * LAVA_REACH.0, volcano.radius * LAVA_REACH.1);
        if d < inner || d > outer {
            return 0.0;
        }
        let (x, z) = (f64::from(gx), f64::from(gz));
        let angle = (z - volcano.z).atan2(x - volcano.x);
        let wander = self.fbm(&self.ash_noise, x + 9_103.0, z - 2_207.0, 1.0 / 260.0, 2);
        let tongues = 0.5 + 0.5 * (LAVA_TONGUES * angle + 2.5 * wander + volcano.x * 0.001).cos();
        let edge = self.fbm(&self.ash_noise, x - 5_501.0, z + 6_607.0, 1.0 / 60.0, 2);
        let fade = smoothstep(outer, outer * 0.75, d) * smoothstep(inner, inner * 1.2, d);
        smoothstep(0.45, 0.6, tongues * fade + 0.25 * edge)
    }

    /// **The ground with a volcano on it**, before the rivers: the lava laid
    /// over the country, the cone over that, its crater cut into its summit,
    /// and the cinder cones over all of it. The ground itself away from every
    /// volcano, and in every world but the newest edition's. See the module
    /// note.
    pub(super) fn volcanic_ground(&self, gx: i32, gz: i32, ground: f64) -> f64 {
        let ground = self.island_shield(gx, gz, ground);
        let Some((volcano, d)) = self.volcano_near(gx, gz) else {
            return ground;
        };
        let mut height = ground;
        let lava = self.lava(&volcano, gx, gz, d);
        if lava > 0.0 {
            // Aa: a flow's top is clinker, a block up or down column to column.
            let rough = f64::from(hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0x1A7A)) % 3) - 1.0;
            height += lava * (LAVA_THICKNESS + rough);
        }
        if d < volcano.radius {
            // Eased in over the outer quarter of its reach, so the foot of the
            // cone meets the country it stands in rather than stepping onto it.
            let cone = volcano.cone(d);
            let feet = smoothstep(volcano.radius, volcano.radius * 0.75, d);
            height = height.max(ground + (cone - ground) * feet);
            let (reach, rim) = volcano.rim();
            if d < reach {
                // The crater: flat across its floor, the inner wall rising to
                // the rim. Never anything else -- a ridge of the country under
                // the summit is buried under the cone, crater and all.
                let wall = smoothstep(volcano.crater, reach, d);
                height = volcano.crater_floor + (rim - volcano.crater_floor) * wall * wall.sqrt();
            }
        }
        for cinder in &volcano.cinders[..volcano.count] {
            let c = (f64::from(gx) - cinder.x).hypot(f64::from(gz) - cinder.z);
            if c >= cinder.radius {
                continue;
            }
            height = height.max(Self::cinder_surface(cinder, c));
        }
        height
    }

    /// A cinder cone's surface at a distance from its middle: a steep
    /// truncated cone with a bowl let into its top.
    fn cinder_surface(cinder: &Cinder, c: f64) -> f64 {
        let top = cinder.radius * 0.3;
        let rise = smoothstep(cinder.radius, top, c);
        let cone = cinder.base + cinder.height * rise;
        if c < top {
            // The bowl, a third of the cone's height deep.
            let bowl = smoothstep(top, 0.0, c);
            cone - cinder.height * 0.35 * bowl
        } else {
            cone
        }
    }

    /// **The shield of an ocean island**: a broad dome on the island's own
    /// ground, a seventh as high as its reach, and a caldera at the summit
    /// of a big one. The ground itself off every island.
    fn island_shield(&self, gx: i32, gz: i32, ground: f64) -> f64 {
        let Some(island) = self.island_at(gx, gz) else {
            return ground;
        };
        // Under the polar cap an island is buried in the sheet, and a dome
        // stood up through the ice as a hill of rock in a field of snow.
        if self.polar_cap(gx, gz) > 0.0 {
            return ground;
        }
        let reach = island.radius * SHIELD_SPREAD;
        let d = (f64::from(gx) - island.x).hypot(f64::from(gz) - island.z);
        if d >= reach {
            return ground;
        }
        let t = d / reach;
        let rise = (island.radius * SHIELD_RISE).min(SHIELD_HIGHEST);
        let dome = rise * (1.0 - t * t).powf(1.2);
        let height = ground + dome;
        if island.radius < CALDERA_FROM {
            return height;
        }
        let caldera = island.radius * CALDERA_SHARE;
        if d >= caldera + 6.0 {
            return height;
        }
        // A pit with a flat floor and walls a few blocks out.
        let floor = ground + rise - CALDERA_DEPTH;
        let wall = smoothstep(caldera, caldera + 6.0, d);
        floor + (height - floor) * wall
    }

    /// The ocean island whose shield a column is on, if any: the one of its
    /// group whose shield reaches it and is nearest.
    fn island_at(&self, gx: i32, gz: i32) -> Option<super::scale::Island> {
        if !self.ice_and_fire() {
            return None;
        }
        let cell = super::scale::ISLAND_CELL;
        let (cell_x, cell_z) = (gx.div_euclid(cell), gz.div_euclid(cell));
        let candidate = self.island_candidate(cell_x, cell_z)?;
        // **Out of the group's reach, refused before the group is judged**,
        // as `island_field` refuses it: judging it reads the open sea and
        // the basin at its centre, kilometres from the column -- a tile of
        // slow fields built for one answer -- and the overview and the
        // seam's search ask a column in each of thousands of cells. Exact:
        // an island stands within the spread of the centre, and its shield
        // (`SHIELD_SPREAD`) reaches less far than its land and slope do.
        let reach = super::scale::island_group_reach(candidate.2);
        let (dx, dz) = (f64::from(gx - candidate.0), f64::from(gz - candidate.1));
        if dx * dx + dz * dz > reach * reach {
            return None;
        }
        let group = self.island_group(cell_x, cell_z, candidate)?;
        group.islands[..group.count]
            .iter()
            .map(|island| (*island, (f64::from(gx) - island.x).hypot(f64::from(gz) - island.z)))
            .filter(|(island, d)| *d < island.radius * SHIELD_SPREAD)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(island, _)| island)
    }

    /// How much of a volcano's edifice a column is under, 0 .. 1: what a
    /// river's cut is faded by (`terrain_height`), so a channel ends at the
    /// cone's foot rather than being cut through it to the sea's level.
    pub(super) fn volcanic_cover(&self, gx: i32, gz: i32) -> f64 {
        let Some((volcano, d)) = self.volcano_near(gx, gz) else {
            return 0.0;
        };
        let cone = smoothstep(volcano.radius, volcano.radius * 0.7, d);
        volcano.cinders[..volcano.count].iter().fold(cone, |cover, cinder| {
            let c = (f64::from(gx) - cinder.x).hypot(f64::from(gz) - cinder.z);
            cover.max(smoothstep(cinder.radius, cinder.radius * 0.6, c))
        })
    }

    /// **The rock of a volcano**, and how thick it lies, for `stratum`: tuff
    /// in a cinder cone, andesite in a cone, basalt in a lava tongue. `None`
    /// off every edifice. Its caller asks no granite line of it: a volcano is
    /// its own rock to the summit.
    pub(super) fn volcanic_rock(&self, gx: i32, gz: i32) -> Option<(BlockId, i32)> {
        let (volcano, d) = self.volcano_near(gx, gz)?;
        for cinder in &volcano.cinders[..volcano.count] {
            let c = (f64::from(gx) - cinder.x).hypot(f64::from(gz) - cinder.z);
            if c < cinder.radius * 0.9 {
                return Some((BLOCK_TUFF, cinder.height as i32 + 6));
            }
        }
        if d < volcano.radius * 0.9 {
            return Some((BLOCK_ANDESITE, (volcano.cone(d) - volcano.base) as i32 + 12));
        }
        (self.lava(&volcano, gx, gz, d) > 0.3).then_some((BLOCK_BASALT, 6))
    }

    /// **What a volcano's ground is made of** where it is not the biome's: a
    /// lava tongue bare basalt, a cinder cone scoria over tuff, a crater's
    /// floor gravel of its own rock, and the sand of a beach on a volcanic
    /// coast black. `None` everywhere else.
    pub(super) fn volcanic_surface(&self, gx: i32, gz: i32, surface: Surface) -> Option<Surface> {
        // A black beach: the sand an ocean island's or a cone's surf grinds
        // out of basalt.
        let black = |surface: Surface| {
            (surface.top == BLOCK_SAND).then_some(Surface { top: BLOCK_BASALT_SAND, filler: BLOCK_BASALT_SAND, soil: surface.soil })
        };
        let Some((volcano, d)) = self.volcano_near(gx, gz) else {
            return self.island_at(gx, gz).and_then(|_| black(surface));
        };
        for cinder in &volcano.cinders[..volcano.count] {
            let c = (f64::from(gx) - cinder.x).hypot(f64::from(gz) - cinder.z);
            if c < cinder.radius * 0.9 {
                return Some(Surface { top: BLOCK_BASALT_GRAVEL, filler: BLOCK_TUFF, soil: 2 });
            }
        }
        // Over the snow line the snow lies on the crater and the flows as on
        // everything else: a summit is white, whatever it is made of.
        if surface.top == BLOCK_SNOW {
            return None;
        }
        if d < volcano.rim().0 {
            return Some(Surface { top: BLOCK_GRAVEL, filler: BLOCK_GRAVEL, soil: 2 });
        }
        if self.lava(&volcano, gx, gz, d) > 0.3 {
            return Some(Surface { top: BLOCK_BASALT, filler: BLOCK_BASALT, soil: 0 });
        }
        if d < volcano.radius {
            return black(surface);
        }
        None
    }

    /// The crater lake a pond cell is to try, if a volcano with one has its
    /// middle in the cell: its middle and the floor's reach.
    pub(super) fn crater_lake_in_pond_cell(&self, cell_x: i32, cell_z: i32) -> Option<(i32, i32, i32)> {
        if !self.ice_and_fire() {
            return None;
        }
        let pond = super::scale::EARTH_POND_CELL;
        let per = self.volcano_cell() / pond;
        let volcano = self.volcano_site(cell_x.div_euclid(per), cell_z.div_euclid(per)).filter(|v| v.lake)?;
        let (cx, cz) = (volcano.x as i32, volcano.z as i32);
        if (cx.div_euclid(pond), cz.div_euclid(pond)) != (cell_x, cell_z) {
            return None;
        }
        let radius = ((volcano.crater / 1.18) as i32 - 3).min(super::scale::EARTH_POND_LARGEST);
        Some((cx, cz, radius))
    }
}

#[cfg(test)]
#[path = "volcanoes_tests.rs"]
mod tests;
