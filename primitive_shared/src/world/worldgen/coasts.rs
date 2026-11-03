//! A planet's rocky coasts: cliffs, a wave-cut platform at the foot of them,
//! shingle in the coves and boulders on the rock -- and the beaches kept for
//! the sheltered, gentle shores.
//!
//! ## What was asked
//!
//! The coasts were mostly sand. Measured (`coasts_tests::probe_coasts`)
//! on the Earth-sized planet, the size a new world is: half to two thirds of the shores
//! were a beach, the rest the gravel the deposit field drops at any
//! waterline, and **in two hundred shores not one stood more than five blocks
//! over the sea within three of it**. The land met the sea the same way
//! everywhere -- a strip of sand at the water and a meadow rising behind it at
//! a block in fifteen -- because the coast spline that draws every coast is
//! one curve, and the relief that could have made a coast high is faded out
//! toward the water on purpose (`land` in `land_before_rivers`), so the
//! ranges never reached the sea.
//!
//! ## What a rocky coast is, and where
//!
//! On the Earth about three quarters of the coastline is rock and a third or
//! less is beach, and which a shore is has three causes this generator
//! already knows:
//!
//! * **The edge of a plate.** A continent's leading edge rides over an ocean
//!   plate and stands up as a cordillera with the sea at its foot -- the
//!   Andes, the coast of British Columbia -- and its trailing edges are the
//!   long quiet coasts of sand. The planet's continents carry exactly that
//!   (`plates`: a cordillera along the edge of each piece that faces its
//!   drift), and it is in the province's `highland`.
//! * **Hard rock.** A headland is where the rock is hard and a bay where it is
//!   soft: the sea eats the soft rock back into a cove and leaves the hard
//!   standing. The rock region that holds up the ridges inland
//!   (`landforms::hardness`) holds up the headlands.
//! * **Ice.** The coasts the glaciers scoured are rock to the water -- Norway,
//!   Labrador, the Hebrides -- and there was no ice age to leave sand. Past
//!   about fifty degrees the coasts lean rocky.
//!
//! And a field a few hundred blocks across on top, so that along any coast the
//! headlands and the bays alternate rather than a whole province being one or
//! the other ([`HEADLAND_SPACING`]). `WorldGen::rockiness` is their sum.
//!
//! ## How the ground is made rocky
//!
//! **The land behind a rocky shore stands higher** (`WorldGen::coast_lift`):
//! the cliff's height, laid on every column of the rocky country from a line
//! a few blocks back from the water. Where that line crosses the coast is the
//! cliff, three to twenty blocks; what is in front of it is the wave-cut
//! platform, held at the sea's own level; and inland the lift is simply the
//! country standing higher, fading out with the rockiness over hundreds of
//! blocks -- a coastal plateau, which is what the land behind a cliffed coast
//! is. The cliff's face is steep enough that the slope rule strips it to the
//! rock (`surface_for`), so its face is the strata it is cut through.
//!
//! **Measured from the coast spline, not from the height.** The face stands
//! a distance back from where `coast_profile` crosses the sea's level
//! (`WorldGen::coast_at`), and the spline only climbs from the sea into a
//! continent: a lowland behind the coast, a lake, a marsh at the sea's level
//! a mile inland is still "inland" by it, so the face is never a wall round
//! a hollow. The height has a say only in how much of the lift a column
//! takes -- none until the ground is a block over the sea -- and the ground
//! inland rises gently, so a marsh behind a rocky coast is met by a slope up
//! to the plateau, not by a cliff. The height alone would have walled every
//! low place in the rocky country.
//!
//! **Not where a river runs.** The lift is laid after the rivers are cut and
//! takes itself out of their valleys, by the valley the cut worked out --
//! with none of the masks it fades a river by near the sea, which would have
//! let the lift close every mouth (`cut_rivers`). A river reaching a rocky
//! coast comes out through a gap in the cliffs, which is what an estuary in
//! cliffs is. And the lift stands only where the land has started up out of
//! the sea, so a river crossing a flat at the water's level, which the cut
//! deepens only to a block or two, crosses it still -- and the platform is
//! kept off a river's line where the cut has not reached at all
//! (`rocky_coast_height`).
//!
//! **And the shore itself is rock** (`WorldGen::rocky_shore`): the platform
//! and the surf in front of it are the bare bed of the country, shingle where
//! a cove gathers it, boulders lying on it (`place_boulders`); the beach's
//! sand is left to the bays.
//!
//! ## Rejected
//!
//! * **A cliff as a ridge along the coast**, raised in a band a few dozen
//!   blocks deep and falling away behind. It is the cheaper lift and the
//!   wrong country: a sea wall with a valley behind it, along every rocky
//!   shore of the world.
//! * **Sharpening the coast spline** where the coast is rocky. The spline is
//!   one curve for the whole world, read by the rain, the shelf, the islands
//!   and the spawn; a cliff drawn into it moves all of them, and a cliff that
//!   is steep enough to be one is steeper than the spline can represent
//!   without the shelf in front of it going too.
//! * **Letting the ranges' relief through to the sea** (`land` taken off
//!   where the coast is rocky). It reaches only the coasts a range already
//!   stands on, and there it brings the flank down to the water as a long
//!   slope rather than a face -- while the lowland coasts of hard rock and of
//!   the north, which are most of what should be rock, would not change.
//!
//! ## Old worlds
//!
//! Only `Scale::Planet` reads any of it, and `PRIMITIVE_ROCKY_COAST=0` draws
//! the planet's coasts as they were, to the block, for the "before" of a
//! picture.

use super::{smoothstep, Biome, Surface, TileStore, WorldGen, SEA_LEVEL};
use crate::types::{BLOCK_GRAVEL, BLOCK_SAND, BLOCK_STONE};

/// Whether a planet's coasts are rocky where `rockiness` says: true unless
/// **`PRIMITIVE_ROCKY_COAST=0`**. Read once for the life of the process, so
/// no chunk of one world is drawn both ways -- `ranges::reworked`'s kind of
/// hook, for its reason.
pub(super) fn rocky_coasts() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| !std::env::var("PRIMITIVE_ROCKY_COAST").is_ok_and(|v| v.trim() == "0"))
}

/// How far apart a coast's headlands are, in blocks: the field's lobes are
/// about half of this, so a walk along a coast passes a headland and a bay
/// every few hundred blocks.
const HEADLAND_SPACING: f64 = 1_400.0;
/// How far the score has to be over the line before the shore is wholly
/// rock: a short ramp, so the cliff dies down into a bay over a hundred
/// blocks or so rather than at a seam.
const ROCKY_RAMP: f64 = 0.14;
/// Where the score says rock. **Measured, not chosen** (`probe_coasts`): with
/// the line here a third of the Earth-sized planet's shores are a rocky coast
/// (31 and 38% on two seeds) and a little over half the small one's (47 and
/// 57%, its provinces folded small), the Earth-sized planet keeps a beach at
/// more than a third of its shores, and all of it is inside the bounds
/// `a_planets_coasts_are_rock_and_beach_in_measure` holds.
const ROCKY_LINE: f64 = 0.18;

/// The lowest and highest a cliff stands over the sea, the owner's three to
/// twenty.
const CLIFF_LOW: f64 = 3.0;
const CLIFF_HIGH: f64 = 20.0;
/// How fast a cliff's height changes along a coast: a field turning over in
/// about two hundred blocks, so one headland is a bluff and the next a wall.
const CLIFF_SPACING: f64 = 220.0;

/// How far the cliff stands back from the water, in blocks: the width of
/// the wave-cut platform at its foot, two to ten.
const PLATFORM_NARROW: f64 = 2.0;
const PLATFORM_WIDE: f64 = 10.0;
/// How far out past the waterline the platform reaches, in blocks: its
/// seaward lip, awash, before the surf.
const PLATFORM_LIP: f64 = 1.5;
/// How many blocks the face takes to rise: two, which is a face the slope
/// rule strips to the rock (`ROCK_SLOPE`) at any height of cliff.
const FACE: f64 = 2.0;
/// How wide one stretch of platform is before the next is a different width.
const PLATFORM_SPACING: f64 = 90.0;

/// How far either side of a river's line the platform is kept off a mouth,
/// in the river's half widths: the channel and as much again, so the water
/// that comes out is not met by a ledge at its edge.
const MOUTH_REACH: f64 = 2.0;

/// How far apart the corners are that the rockiness, the cliff and the
/// platform are worked out at. See `WorldGen::coast_at`.
const COAST_LATTICE: i32 = 16;

/// One corner of that lattice.
#[derive(Clone, Copy, Debug)]
struct CoastCorner {
    /// The coast spline over the sea's level, and the half block a height
    /// rounds by: nought at the waterline.
    base: f32,
    rock: f32,
    cliff: f32,
    width: f32,
}

/// What the coast is at one column. See `WorldGen::coast_at`.
#[derive(Clone, Copy, Debug)]
pub(super) struct Coast {
    /// How rocky, 0 to 1.
    pub rock: f64,
    /// How high its cliff stands, three to twenty blocks.
    pub cliff: f64,
    /// How wide the platform at the cliff's foot is, in blocks.
    pub width: f64,
    /// How far from the waterline, in blocks: positive inland.
    pub distance: f64,
    /// The coast spline over the sea's level, read between the corners:
    /// how far up out of the sea the country has started. Continuous where
    /// `distance` is not -- a flat spline is an infinite distance -- which
    /// is why the fjords measure inland by it (`glacial::fjord_ground`).
    pub base: f64,
}

thread_local! {
    /// The corners one thread has worked out lately: four thousand, a square
    /// of country a kilometre on a side, which is more than a thread's walk
    /// through the chunks round a player ever leaves -- kept as the height
    /// tiles are (`TileStore`).
    static COAST_CORNERS: std::cell::RefCell<TileStore<CoastCorner>> =
        std::cell::RefCell::new(TileStore::<CoastCorner>::new(4_096));
}

/// How wide a shingle cove is on a rocky shore, and how much of the shore
/// is one: about one stretch in three.
const COVE_SPACING: f64 = 70.0;
const COVE_LINE: f64 = 0.15;

impl WorldGen {
    /// **How rocky the coast is here**, 0 to 1: the plate's edge, the hardness
    /// of the rock, the cold and the headlands' field, summed and taken over
    /// a line. Nought on anything but a planet. See the module note.
    pub(super) fn rockiness(&self, gx: i32, gz: i32) -> f64 {
        self.coast_at(gx, gz).rock
    }

    /// Everything the coast needs at a column, read between the corners of
    /// the lattice it is worked out on (`COAST_LATTICE`).
    ///
    /// **On a lattice because it is asked of every column of land.** The lift
    /// is a plateau, so every column of a rocky country needs its numbers,
    /// and worked out per column -- six fractal samples and two of the slow
    /// fields, and near the sea the coast spline three times over for its
    /// slope, and the river field for the mouths -- a chunk round a headland
    /// took 24 ms where it had taken 10. Every field here turns over in a
    /// hundred blocks or more, so sixteen apart and read between is the same
    /// coast, at four remembered corners a column: 10.6 ms against 9.8 with
    /// the coasts off, the least of four runs each on a busy machine
    /// (`coasts_tests::what_a_rocky_coast_costs_a_chunk`). Twelve now, the
    /// ring round the cell as well, for the slope's sake (below) -- lookups in
    /// the same store, the corners themselves no more often worked out.
    ///
    /// **The distance from the water** is the coast spline (`coast_profile`)
    /// read between the corners, over the slope of what was read. The spline
    /// only climbs from the sea into a continent, and near the water the
    /// ground is it to within the faded relief, so the waterline is where it
    /// crosses half a block under the sea's level (a height rounds), and the
    /// distance to that line is how far under or over it the spline stands
    /// over how fast it climbs.
    ///
    /// Rejected first: **a level of the spline** for where the cliff stands.
    /// Measured wrong: on the Earth-sized planet the ground eight blocks in
    /// from the sea stands a tenth to a half of a block over it, so a cliff
    /// put at half a block of the spline stood dozens of blocks inland behind
    /// a platform as wide, and the shores the probe read had hardly risen
    /// (`probe_coasts`).
    pub(super) fn coast_at(&self, gx: i32, gz: i32) -> Coast {
        if self.lap.is_none() || !rocky_coasts() {
            return Coast { rock: 0.0, cliff: 0.0, width: 0.0, distance: f64::INFINITY, base: f64::INFINITY };
        }
        let (cx, cz) = (gx.div_euclid(COAST_LATTICE), gz.div_euclid(COAST_LATTICE));
        let side = f64::from(COAST_LATTICE);
        let (fx, fz) = (f64::from(gx.rem_euclid(COAST_LATTICE)) / side, f64::from(gz.rem_euclid(COAST_LATTICE)) / side);
        let key = self.key();
        // The four corners of the cell and the ring of eight round them: the
        // ring is what each corner's slope is read from.
        let ring = COAST_CORNERS.with(|store| {
            let mut store = store.borrow_mut();
            let mut at = |x: i32, z: i32| *store.get_or_insert((key, x, z), || self.coast_corner(x, z));
            let mut ring = [[None; 4]; 4];
            for (j, row) in ring.iter_mut().enumerate() {
                for (i, cell) in row.iter_mut().enumerate() {
                    let (dx, dz) = (i as i32 - 1, j as i32 - 1);
                    // The four corners of the square of sixteen are not read.
                    if (dx == -1 || dx == 2) && (dz == -1 || dz == 2) {
                        continue;
                    }
                    *cell = Some(at(cx + dx, cz + dz));
                }
            }
            ring
        });
        let corner = |i: usize, j: usize| ring[j][i].expect("a corner of the cell or its ring");
        let corners = [corner(1, 1), corner(2, 1), corner(1, 2), corner(2, 2)];
        let between = |pick: fn(&CoastCorner) -> f32| {
            let [a, b, c, d] = corners.map(|corner| f64::from(pick(&corner)));
            let (top, bottom) = (a + (b - a) * fx, c + (d - c) * fx);
            top + (bottom - top) * fz
        };
        let base = between(|c| c.base);
        // **The slope at each corner, and the slope read between them.** The
        // slope was the cell's own -- the difference of its corners over
        // sixteen -- which is one number across a cell and another across the
        // next, so the distance it divides changed in a step at every line of
        // the lattice, and the face (`rocky_coast_height`) came up a whole
        // cliff on one side of a line and not on the other: straight walls of
        // five to eight blocks running due north or east along chunk edges,
        // the line a chunk ends on, which is where a player looks for a seam
        // (`sweep_tests`). Read at the corners from their neighbours either
        // side, and between the corners as everything else is, it is the
        // same slope on both sides of every line.
        let slope_at = |i: usize, j: usize| {
            let base = |i: usize, j: usize| f64::from(corner(i, j).base);
            ((base(i + 1, j) - base(i - 1, j)) / (2.0 * side), (base(i, j + 1) - base(i, j - 1)) / (2.0 * side))
        };
        let slopes = [slope_at(1, 1), slope_at(2, 1), slope_at(1, 2), slope_at(2, 2)];
        let mix = |pick: fn(&(f64, f64)) -> f64| {
            let [a, b, c, d] = slopes.map(|slope| pick(&slope));
            let (top, bottom) = (a + (b - a) * fx, c + (d - c) * fx);
            top + (bottom - top) * fz
        };
        let climb = mix(|s| s.0).hypot(mix(|s| s.1));
        let distance = if climb > 1e-6 {
            base / climb
        } else if base > 0.0 {
            f64::INFINITY
        } else {
            f64::NEG_INFINITY
        };
        Coast { rock: between(|c| c.rock), cliff: between(|c| c.cliff), width: between(|c| c.width), distance, base }
    }

    /// The three numbers at one corner of the lattice, worked out exactly.
    fn coast_corner(&self, cx: i32, cz: i32) -> CoastCorner {
        let (gx, gz) = (cx * COAST_LATTICE, cz * COAST_LATTICE);
        let (x, z) = (f64::from(gx), f64::from(gz));
        let headland = self.fbm(&self.deposit_noise, x + 13_007.0, z - 9_311.0, 1.0 / HEADLAND_SPACING, 2);
        let highland = self.highland(gx, gz);
        let cold = smoothstep(48.0, 62.0, self.degrees_north(gz).abs());
        let hard = smoothstep(0.0, 0.4, self.rock_region(gx, gz));
        let score = headland + 0.45 * smoothstep(0.5, 0.8, highland) + 0.25 * hard + 0.35 * cold - ROCKY_LINE;
        // The cliff: three to twenty, higher on a plate's edge and in the
        // north, and changing along a coast on a field of its own.
        let along = self.fbm(&self.strata_noise, x - 21_011.0, z + 5_903.0, 1.0 / CLIFF_SPACING, 2);
        let share = (0.3 + 0.9 * along + 0.45 * smoothstep(0.5, 0.85, highland) + 0.2 * cold).clamp(0.0, 1.0);
        let platform = 0.5 + 0.5 * self.fbm(&self.strata_noise, x + 3_331.0, z + 17_077.0, 1.0 / PLATFORM_SPACING, 1);
        let basin = self.basin(gx, gz);
        let base = self.coast_profile(self.open_sea(gx, gz, basin), basin) - SEA_LEVEL as f64 + 0.5;
        CoastCorner {
            base: base as f32,
            rock: smoothstep(0.0, ROCKY_RAMP, score) as f32,
            cliff: (CLIFF_LOW + (CLIFF_HIGH - CLIFF_LOW) * share) as f32,
            width: (PLATFORM_NARROW + (PLATFORM_WIDE - PLATFORM_NARROW) * platform) as f32,
        }
    }

    /// **The ground a rocky coast stands on**: `height` -- the terrain with
    /// its rivers cut -- with the cliff's lift laid on it and the platform in
    /// front of it held at the sea's level. `land` is the ground before the
    /// rivers, `valley` how far into a river's valley the column is, as the
    /// cut worked it out with none of its masks for the land's height
    /// (`cut_rivers`). See the module note for each part.
    pub(super) fn rocky_coast_height(&self, gx: i32, gz: i32, land: f64, height: f64, valley: f64, island: bool) -> f64 {
        // Deep water has no coast, and an island keeps its own shore
        // (`scale::island_shore`); the ice sheet is a coast of ice.
        if island || land < SEA_LEVEL as f64 - 6.0 || self.lap.is_none() || !rocky_coasts() {
            return height;
        }
        let coast = self.coast_at(gx, gz);
        if coast.rock <= 0.0 || self.polar_cap(gx, gz) > 0.0 {
            return height;
        }
        // The face: a couple of blocks up from the platform's back edge, and
        // only where the land itself has started up out of the sea. A coast
        // that lies flat at the water for a hundred blocks -- much of the
        // Earth-sized planet's -- keeps its flat as a strand in front of a
        // cliff standing back where the ground begins to rise, which is a
        // raised beach under an old sea cliff; and it keeps every river that
        // crosses the flat, which the cut deepens there by a block or two at
        // most (`PLANET_RIVER_SHORE`) and a lift would have dammed.
        let face = smoothstep(coast.width, coast.width + FACE, coast.distance)
            * smoothstep(SEA_LEVEL as f64 + 0.2, SEA_LEVEL as f64 + 1.2, land);
        // Out of the rivers' way, so a river comes out through the cliffs.
        let open = (1.0 - valley).clamp(0.0, 1.0);
        let lifted = height + coast.rock * coast.cliff * face * open;
        // The platform: everything in front of the face, down to the surf,
        // held up to the sea's own level -- a shelf of rock awash at the foot
        // of the cliff rather than a slope of sand into the water. Not across
        // a river's mouth, which would dam it.
        //
        // **...and not across one the cut never reached.** `valley` is nought
        // where the ground was already under the water, because a river is not
        // cut there (`PLANET_RIVER_SHORE`) -- and that is exactly the surf a
        // platform is raised out of. So the platform stood across a mouth as a
        // bar of rock at the sea's level, the river's water on one side and
        // the sea's on the other: one of the two mouths in two hundred and
        // eight that `probe_a_planets_river_mouths` found still shut once the
        // cut ran out to the water. Asked only of a column the platform would lift.
        if coast.rock > 0.5
            && open > 0.5
            && coast.distance > -PLATFORM_LIP
            && coast.distance < coast.width
            && !(lifted < SEA_LEVEL as f64 && self.in_a_river_mouth(gx, gz))
        {
            lifted.max(SEA_LEVEL as f64)
        } else {
            lifted
        }
    }

    /// Whether a column lies on a river's line, within its channel and a
    /// bank's width more, whatever the ground under it -- for the platform,
    /// which must not close a mouth. The cull is `river`'s.
    fn in_a_river_mouth(&self, gx: i32, gz: i32) -> bool {
        let Some(lap) = self.lap.filter(|_| super::ranges::rivers_reach_the_sea()) else {
            return false;
        };
        let (x, z) = (f64::from(gx), f64::from(gz));
        self.river_orders().iter().any(|order| {
            if let Some(network) = order.catchment {
                return self
                    .network_reach(network, gx, gz)
                    .is_some_and(|r| r.fade > 0.0 && r.distance < super::scale::RiverOrder::of_network(network, r.share).half_width * MOUTH_REACH);
            }
            let reach = order.half_width * MOUTH_REACH;
            let field = self.river_field(order, x, z);
            if field.abs() > super::scale::RIVER_SLOPE_BOUND * lap.steepest_frequency(order.frequency) * reach {
                return false;
            }
            let step = 12.0;
            let (east, south) = (self.river_field(order, x + step, z), self.river_field(order, x, z + step));
            let slope = ((east - field) / step).hypot((south - field) / step);
            slope > f64::EPSILON && field.abs() / slope < reach && self.tributary_reach(order, x, z) > 0.0
        })
    }

    /// **What a rocky shore is made of**, for a column of the beach or the
    /// surf in front of one: the bare rock of the platform, or shingle where a
    /// cove has gathered it. `None` where the shore is a beach, or not a
    /// shore. The rock itself is the column's own, laid by the caller once
    /// the stratum is known, as a tor's is.
    pub(super) fn rocky_shore(&self, gx: i32, gz: i32, height: i32, biome: Biome, surface: Surface) -> Option<Surface> {
        if !matches!(biome, Biome::Beach | Biome::Ocean) || !(SEA_LEVEL - 3..=SEA_LEVEL + 2).contains(&height) {
            return None;
        }
        // Only what was sand: the shelf's silt, a clay bay and the gravel
        // the deposit field already dropped keep what they are.
        if surface.top != BLOCK_SAND || self.rockiness(gx, gz) <= 0.5 {
            return None;
        }
        let cove = self.fbm(&self.deposit_noise, gx as f64 - 4_441.0, gz as f64 + 27_113.0, 1.0 / COVE_SPACING, 1);
        Some(if cove > COVE_LINE {
            Surface { top: BLOCK_GRAVEL, filler: BLOCK_GRAVEL, soil: 2 }
        } else {
            Surface { top: BLOCK_STONE, filler: BLOCK_STONE, soil: 0 }
        })
    }
}
