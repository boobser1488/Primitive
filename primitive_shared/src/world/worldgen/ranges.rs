//! The planet's relief: mountain ranges that are ranges, the foothills that
//! lead up to them, and plains between them a field can be laid on.
//!
//! ## What was asked
//!
//! "Перепиши генерацию мира реалистичнее, с нормальными хребтами,
//! переходами, рельефом и равнинами." Against TerraFirmaCraft's and Vintage
//! Story's country, and against the Earth's.
//!
//! ## What the planet's ground was, and why it read as a heap
//!
//! The relief of every Earth-scale world is `ridges` -- four octaves of the
//! crease of a Perlin field, `1 - |n|` -- squared, scaled by how mountainous
//! the province is and switched on wherever a three-hundred-block erosion
//! field says the ground is young. A crease field is a *net*: it has no
//! direction, so its crests close round every cell of the lattice, and what
//! stands up out of it is a honeycomb of short ridges and round knolls the
//! same in every direction. And the erosion field that switches it on turns
//! over every three hundred blocks, so the honeycomb came and went in
//! patches all over the land -- the hills everywhere the owner described.
//! There was no range to look at from a plain, because there was no plain
//! and no range: there was one rough country, more or less of it.
//!
//! ## What a range is
//!
//! A range on the Earth is a **line**: a main crest tens to hundreds of
//! kilometres long, its height rising and falling along it into peaks and
//! saddles; spurs running off it at right angles with valleys between them
//! that cut back into the flank and end at a col under the crest; one flank
//! often steeper than the other; a skirt of foothills and an apron of
//! outwash -- the piedmont -- easing it down to the plain; and the plain
//! itself, wide and nearly level, between it and the next range. That is the
//! whole of what the ground here is built to be, in that order.
//!
//! * **The crest** is the crest of a wave laid across the country
//!   (`RANGE_SPACING` from crest to crest), bent by a slow field so the line
//!   swings, and closed round the planet's lap the way the rivers' courses
//!   are (`Lap::closed_wavenumber`). A wave's crest lines are open lines: a
//!   range never closes into a ring, which is the one shape no real range
//!   has and the one the crease field drew everywhere.
//! * **The saddles** are the crest's height along its own line
//!   (`SADDLE_WAVELENGTH`): a quarter of the range's height at a pass, the
//!   whole of it at a summit, so a chain is a row of massifs with ways over
//!   between them rather than a wall.
//! * **The spurs** are a second wave, along the crest (`SPUR_SPACING`), whose
//!   troughs are valleys let into the flank -- deepest half way down it, none
//!   at the crest and none at the foot -- so every flank is a comb of spurs
//!   and ravines, and the spurs run down off the crest at right angles to it.
//! * **The asymmetry**: each reach of a range has one flank up to half again
//!   as steep as the other, so a chain read from one side is an escarpment
//!   and from the other a long climb (`ASYMMETRY`).
//! * **The piedmont**: from the foot of the massif out to twice its half
//!   width, a gentle apron rising toward the range, with the country's
//!   hills turned up on it -- the foothills. A range never meets the plain
//!   as a wall, because the massif's profile has no slope at its own foot.
//!
//! ## Where the ranges are
//!
//! **In range country, a field fifteen kilometres across** (`SLOW_RANGES`,
//! on the slow lattice): over a third of the land, two systems of ranges at
//! two strikes, each where the field leans its way, and between them, where
//! it is near nought, open country with no range at all. A mountain belt of
//! the province (`highland`) widens range country until both systems stand
//! together and cross in knots; a lowland narrows it to nothing. So a walk of
//! a kilometre or two crosses a plain with a range in sight, and a day's walk
//! crosses from range country into the open and back.
//!
//! ## Rejected
//!
//! * **Ridged noise along domain-warped axes, the usual answer.** A ridge
//!   field turned by a warp is still a net, only a stretched one, and a warp
//!   strong enough to make its lines long makes them fold. A wave cannot
//!   fold while its bend is under one wavelength a wavelength
//!   (`landforms::BEND_DEPTH` is the same argument for the rivers).
//! * **Plates**: a Voronoi of plates with ranges along their collisions. It
//!   is the right model at the scale of the continents -- and it is what the
//!   belts (`highland`) and the cordilleras along the coasts already draw
//!   from orbit. At the scale of a walk a plate boundary is one range a
//!   thousand kilometres from the next, and a player at home would see none.
//! * **Erosion simulated**: a droplet or stream-power pass over the height
//!   field. It is how the best-looking terrain is made, and it is a question
//!   about a whole basin -- every column depends on every column uphill of
//!   it. The generator makes a chunk without asking its neighbours, and the
//!   spurs-and-ravines wave is the shape that erosion leaves, drawn directly.
//!
//! ## Old worlds
//!
//! Only `Scale::Planet` reads any of this, and `PRIMITIVE_PLANET_RELIEF=0`
//! draws the planet's ground as it was before it (`reworked`), to the block,
//! so the before of every picture in `CHANGELOG.md` is one switch away.

use std::f64::consts::TAU;

use super::planet::Lap;
use super::{smoothstep, WorldGen};

/// Whether the planet is drawn with this module's relief, its climate and
/// its caps: true unless **`PRIMITIVE_PLANET_RELIEF=0`**, read once for the
/// life of the process so no chunk of one world is drawn both ways.
///
/// The hook is `landforms::grain_height`'s kind and exists for its reason:
/// a before that has to be reached by checking out an older tree is a
/// before nobody re-runs. With it, one binary photographs the same place on
/// the same planet both ways.
pub(super) fn reworked() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| !std::env::var("PRIMITIVE_PLANET_RELIEF").is_ok_and(|v| v.trim() == "0"))
}

/// Whether a planet's rivers are drawn to reach the sea: through the ranges
/// (`WorldGen::water_gap`), out through the strand (`PLANET_RIVER_SHORE`),
/// past the rocky coasts' platform (`coasts::rocky_coast_height`) and with
/// their courses held to the slope they were drawn with on a small lap
/// (`landforms::drained_field_on_a_lap`). True unless
/// **`PRIMITIVE_PLANET_RIVERS=0`**, read once for the life of the process --
/// `reworked`'s kind of hook, for its reason: the before of a picture is one
/// switch away in the same binary.
pub(super) fn rivers_reach_the_sea() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| !std::env::var("PRIMITIVE_PLANET_RIVERS").is_ok_and(|v| v.trim() == "0"))
}

/// How far apart the crests of one system of ranges are, in blocks, and how
/// much of that a range's own half width is.
///
/// **Two and a quarter kilometres, a range a kilometre wide.** The
/// valley-and-ridge country of the Appalachians and the Zagros, drawn a
/// little tighter than the Earth's -- because the world is two hundred and
/// fifty-six blocks tall and the sea at sixty-four, a range a hundred blocks
/// high on a base ten kilometres wide would have flanks of a hundredth, a
/// swell nobody could see as a mountain. At a half width of five hundred
/// the flank is steepest by the crest at about a third, a climb that takes
/// a quarter of an hour, and the valley floor between two ranges is still
/// half a kilometre of level ground.
const RANGE_SPACING: f64 = 2_300.0;
const HALF_WIDTH: f64 = 0.22;

/// How tall a range stands over the country at its foot, in blocks: the
/// lowest province's, and how much more the most mountainous one's.
///
/// **At home (`HIGHLAND_AT_HOME`) the two make a hundred and thirty-five,
/// and a mountain belt's ranges two hundred and forty**, with the belt's
/// own uplift under them (`BELT_UPLIFT`). It was ninety and a hundred and
/// fifty-six, in a world 256 tall where everything over 194 was folded to
/// half, and the owner's word for the result was hills: "сделай высоту мира
/// больше, чтобы горы были реальными". The world is 384 tall now
/// (`types::CHUNK_SIZE_Y`) and the fold starts at 264
/// (`scale::PLANET_CEILING_FROM`), so these heights stand as asked and only
/// a belt's hardest crests are folded.
///
/// The spacing did not change, so **the flanks are half again as steep**:
/// the massif's profile is `(1 - u)^PROFILE` over the same half width, and a
/// home range's flank by its crest is a slope of about one in two where it
/// was one in three -- a climb, and faces enough for the benches to stand
/// cliffs in and the scree to lie under. The foot is still level
/// (`PROFILE` has no slope at `u = 1`) and the piedmont still a few
/// hundredths, so the foothills a player walks out from are as walkable as
/// they were; the passes (`SADDLE_FLOOR`) are a tenth of the range, so a
/// pass over a home range is a climb of twenty or so.
///
/// Rejected: **a wider range at the same slope.** A massif half again as wide
/// has room for a real height at the old steepness, and takes the plain
/// between two ranges with it -- the spacing is what keeps a plain a plain
/// (`RANGE_SPACING`), and a range that grows sideways grows into it.
const RANGE_LOW: f64 = 50.0;
const RANGE_SPAN: f64 = 190.0;

/// How many times taller the ranges stand than they did in the world 256
/// tall: 135 against 90 at home, 240 against 156 on a belt. The lapse rate
/// and the mountain line are stretched by it (`WorldGen::lapse_stretch`),
/// so a range taller by half is not a range whiter by half.
pub(super) const RELIEF_GROWTH: f64 = 1.5;

/// How far a range's line swings, in spacings, and over how many spacings:
/// the `landforms::BEND_DEPTH` argument -- under one wavelength of swing a
/// wavelength, a crest line cannot fold back on itself.
const BEND_WAVELENGTHS: f64 = 4.0;
const BEND_DEPTH: f64 = 0.6;

/// The length of a crest's rise and fall, from one pass to the next, in
/// blocks, and how low a pass sinks: a tenth of the range -- low enough
/// that a chain is a row of massifs and not one long arc of crest, which
/// is what it was from orbit with passes at a quarter.
const SADDLE_WAVELENGTH: f64 = 1_900.0;
const SADDLE_FLOOR: f64 = 0.1;

/// How far apart the spurs are along a crest, in blocks, how much of the
/// flank the ravines between them cut away at their deepest, and how much
/// their line wanders.
///
/// **Four hundred blocks spur to spur**, so a ravine is a couple of hundred
/// across at its mouth -- a valley a player walks up rather than a groove --
/// and a flank is a few of them in the width of a view.
const SPUR_SPACING: f64 = 420.0;
const RAVINE_DEPTH: f64 = 0.5;
const SPUR_WANDER: f64 = 0.35;

/// How much steeper one flank of a reach may be than the other: up to half
/// again, on either side, over this many blocks of the range's length.
const ASYMMETRY: f64 = 0.45;
const ASYMMETRY_WAVELENGTH: f64 = 6_000.0;

/// The massif's cross-section is `(1 - u)^PROFILE` of its half width: a
/// sharp crest and concave flanks, and **no slope at its foot**, which is
/// what lets a range meet the plain without a wall.
const PROFILE: f64 = 1.8;

/// **The added height is a horn, not a fatter massif**: the share of a
/// range's height (`HORN_SHARE`) that the 384-tall world gave it stands on
/// a profile of `(1 - u)^HORN`, all of it in the upper half of the flank.
///
/// Measured: with the whole of the new height on the old profile, every
/// flank grew steep half again as far down, and the share of a planet's
/// land a field can be laid on fell from 72..79 per cent to 58..75
/// (`most_of_the_land_is_ground_a_field_can_be_laid_on`, which went red at
/// sixty-five). That is the wrong place for the height: a real massif is
/// concave, a gentle foot and a steep summit block over it, and the
/// valleys between ranges are where people farm. As a horn, the lower
/// flank keeps the old range's slope and the climb steepens toward the top.
const HORN: f64 = 4.5;
const HORN_SHARE: f64 = 1.0 - 1.0 / RELIEF_GROWTH;

/// How far the piedmont reaches, in half widths from the crest, and how
/// tall it stands against the range: the apron of a range's outwash is a
/// slope of a few hundredths, an eighth of the range over a half width.
const PIEDMONT_REACH: f64 = 2.1;
const PIEDMONT_HEIGHT: f64 = 0.13;

/// How far range country reaches: the range-country field (`SLOW_RANGES`)
/// past this, and over this much more, is one system or the other in full.
///
/// **Leaned by the province** (`RANGE_LEAN`): a mountain belt's threshold is
/// under nought, so both systems stand together and cross; a lowland's is
/// over half the field's reach, so ranges are a rarity there.
///
/// **Thirteen hundredths, and it was ten**, since the ranges stood half
/// again as tall: a taller range is steep over more of its flank, and the
/// share of the land a field can be laid on fell two points at every belt
/// (`most_of_the_land_is_ground_a_field_can_be_laid_on`, 65 per cent at ten
/// degrees against a floor of 65). A little less range country gave one of
/// them back, and the horn (`HORN`) the other.
const RANGE_COUNTRY: (f64, f64) = (0.13, 0.12);
const RANGE_LEAN: f64 = 0.65;
/// The range-country field's own spacing, in blocks. See the module note.
pub(super) const RANGE_COUNTRY_SPACING: f64 = 15_000.0;

/// The second system's strike, against the first's, in radians: about
/// sixty-five degrees, so two systems meeting make a knot, not a ladder.
const SECOND_STRIKE: f64 = 1.13;

/// What a column's relief is, from the ranges.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Relief {
    /// How many blocks the ranges stand over the country here.
    pub height: f64,
    /// How much of a range's massif this is, 0 .. 1: 1 on a crest, falling
    /// to 0 at its foot. Young ground: the benches and the roughness read it.
    pub massif: f64,
    /// How much of a river's gap through the ranges this is, 0 .. 1
    /// (`water_gap`): the ranges above are already let down by it, and the
    /// belt's uplift, which is not the ranges', reads it to come down too.
    pub gap: f64,
    /// How much of a range's piedmont this is, 0 .. 1, the massif included:
    /// the foothills read it.
    pub piedmont: f64,
}

impl WorldGen {
    /// The ranges at a planet column. `country` is the range-country field
    /// (`SLOW_RANGES`) and `highland` the province's.
    pub(super) fn ranges(&self, lap: Lap, gx: i32, gz: i32, country: f64, highland: f64) -> Relief {
        let lean = RANGE_LEAN * (highland - super::scale::HIGHLAND_AT_HOME);
        let near = RANGE_COUNTRY.0 - lean;
        let first = smoothstep(near, near + RANGE_COUNTRY.1, country);
        let second = smoothstep(near, near + RANGE_COUNTRY.1, -country);
        if first <= 0.0 && second <= 0.0 {
            return Relief::default();
        }
        let tall = RANGE_LOW + RANGE_SPAN * highland;
        let strike = self.range_strike();
        // How much of the range lay under the ice (`glacial`): its ravines
        // are troughs by as much. Nought in every older edition.
        let ice = self.glaciation_at(gx, gz, highland);
        let mut relief = Relief::default();
        for (strength, angle, salt) in [(first, strike, 0.0), (second, strike + SECOND_STRIKE, 5_011.0)] {
            if strength <= 0.0 {
                continue;
            }
            let one = self.range_system(lap, gx, gz, angle, salt, ice);
            relief.height = relief.height.max(one.height * strength * tall);
            relief.massif = relief.massif.max(one.massif * strength);
            relief.piedmont = relief.piedmont.max(one.piedmont * strength);
        }
        relief
    }

    /// One system of ranges at one strike, 0 .. 1 of its height.
    pub(super) fn range_system(&self, lap: Lap, gx: i32, gz: i32, angle: f64, salt: f64, ice: f64) -> Relief {
        let (sin, cos) = angle.sin_cos();
        let circumference = f64::from(lap.circumference());
        let (x, z) = (f64::from(gx).rem_euclid(circumference), f64::from(gz));
        // Across the strike, in spacings: the wave's phase, bent.
        let bend = lap.noise2(
            &self.warp_noise,
            x,
            z,
            1.0 / (RANGE_SPACING * BEND_WAVELENGTHS),
            (8_111.0 + salt, -3_307.0 - salt),
        ) * BEND_DEPTH;
        let across = lap.closed_wavenumber(sin / RANGE_SPACING) * x + z * cos / RANGE_SPACING + bend + 0.37;
        let offset = (across - across.round()) * RANGE_SPACING;
        // One flank steeper than the other along a reach.
        let lean = lap.noise2(&self.warp_noise, x, z, 1.0 / ASYMMETRY_WAVELENGTH, (-1_201.0 - salt, 7_717.0 + salt));
        let side = if offset >= 0.0 { 1.0 } else { -1.0 };
        let half = HALF_WIDTH * RANGE_SPACING * (1.0 + ASYMMETRY * lean * side);
        let u = offset.abs() / half;
        if u >= PIEDMONT_REACH {
            return Relief::default();
        }
        // The crest's height along its line: summits and passes.
        let saddle = lap.noise2(&self.ridge_noise, x, z, 1.0 / SADDLE_WAVELENGTH, (2_909.0 + salt, 613.0 - salt));
        let crest = SADDLE_FLOOR + (1.0 - SADDLE_FLOOR) * smoothstep(-0.45, 0.35, saddle);
        let piedmont = smoothstep(PIEDMONT_REACH, 0.9, u);
        let apron = PIEDMONT_HEIGHT * crest * smoothstep(PIEDMONT_REACH, 1.0, u);
        if u >= 1.0 {
            return Relief { height: apron, massif: 0.0, gap: 0.0, piedmont };
        }
        let massif = (1.0 - u).powf(PROFILE);
        // The height the taller world added stands as a horn on the massif
        // (`HORN`): see there.
        let horn = (1.0 - u).powf(HORN);
        let shape = massif * (1.0 - HORN_SHARE) + horn * HORN_SHARE;
        // The spurs and the ravines between them: a wave along the crest,
        // its troughs cut into the middle of the flank.
        let wander = lap.noise2(&self.hill_noise, x, z, 1.0 / (SPUR_SPACING * 1.6), (-4_441.0 - salt, 1_999.0 + salt));
        let along = lap.closed_wavenumber(cos / SPUR_SPACING) * x - z * sin / SPUR_SPACING + SPUR_WANDER * wander;
        let ravine = 0.5 - 0.5 * (TAU * along).cos();
        let flank = smoothstep(0.04, 0.35, u) * smoothstep(1.0, 0.7, u);
        // **Under ice a ravine is a trough** (`glacial::trough`): the squared
        // wave is a rounded V, the ramp a flat floor across a third of the
        // spacing between walls a tenth wide, the spurs between truncated --
        // and cut deeper, as a glacier overdeepens what it fills. Rejected: a
        // power of the wave instead of the ramp, which flattens the floor only
        // by flattening the walls with it, and a U is the walls.
        let fold = ravine * ravine;
        let profile = fold + (super::glacial::trough(ravine) - fold) * ice;
        let depth = RAVINE_DEPTH * (1.0 + super::glacial::TROUGH_DEEPER * ice);
        let cut = 1.0 - depth * flank * profile;
        // The rock of the crest: the old crease field, on the massif only,
        // where its knolls are peaks on a line and not a net on a plain.
        let rock = 0.78 + 0.32 * self.ridges(gx, gz).powi(2);
        Relief { height: crest * shape * cut * rock + apron * (1.0 - massif), massif: massif * crest, gap: 0.0, piedmont }
    }

    /// Which way across the country the wave of the ranges at a column runs,
    /// in radians -- the direction the crests are laid out along, whichever
    /// system leans the column's way. For the tests that walk along and
    /// across a range.
    #[cfg(test)]
    pub(super) fn range_strike_at(&self, _lap: Lap, gx: i32, gz: i32) -> f64 {
        let country = self.slow_field(gx, gz, super::scale::SLOW_RANGES);
        self.range_strike() + if country >= 0.0 { 0.0 } else { SECOND_STRIKE }
    }

    /// The first system's strike for this world, radians, off its seed.
    fn range_strike(&self) -> f64 {
        f64::from(super::hash2(0, 0, self.seed.wrapping_add(0x5A11)) % 6_283) / 1_000.0
    }
}

/// How much of the erosion field's young ground the open country between
/// ranges keeps: a third. It was the whole of what decided where the
/// relief, the roughness and the benches stood, and it turns over every
/// three hundred blocks -- the patches of rough ground all over every
/// lowland. A third keeps the open country from being one texture (the
/// roughness still leans on it a little) and leaves the young ground to
/// the ranges.
pub(super) const OPEN_UNWORN: f64 = 0.35;

/// How much of the small hills (`WorldGen::hills`) the open country keeps
/// away from a range's foothills and out of hill country: half. The
/// foothills keep them all, which is what makes them foothills.
pub(super) const OPEN_HILLS: f64 = 0.5;

/// How wide a river's gap through a range is, in the river's own half
/// widths from its line: the floor, where the range is let down all the way,
/// and the wall beyond it, over which the range comes back to its height.
///
/// **A floor of twice the channel**, so the water and a strip of bank each
/// side lie on the open country's ground, and the valley that eases the
/// country down to the river (`RiverOrder::valley`) has a floor to ease.
/// **Walls of five half widths more**: a hundred and sixty blocks for a river,
/// over which a home range of a hundred and thirty-five climbs at about one
/// in one at its steepest -- a gorge, with the benches standing faces in it
/// -- and seven hundred for a great river, whose gap is a wide valley through
/// the range rather than a slot, as the great gaps are.
const GAP_FLOOR: f64 = 2.0;
const GAP_WALL: f64 = 5.0;

/// The blocks between the samples a gap reads its river's slope from:
/// `RIVER_GRADIENT_STEP`'s twelve, which the river's own cut reads.
const GAP_GRADIENT_STEP: f64 = 12.0;

/// How many blocks a range and a belt must stand over the country before a
/// column is worth asking about gaps: under it, nothing a river is stopped by
/// -- the shortest river fades out eighty over the sea, and a range under
/// eight is the piedmont's last apron.
const GAP_WORTH: f64 = 8.0;

/// How much a mountain belt of the province lifts the whole country it
/// crosses, valleys and all, in blocks at its crest.
///
/// **This is what makes a belt a line from orbit.** A range of the belt is
/// two kilometres from the next, and a view from orbit samples one column
/// in tens of kilometres, which falls on a crest or a valley floor by
/// chance -- a belt drawn by its ranges alone was a speckle of grey. Lifted
/// as a whole, its valleys are upland too and the belt reads as one long
/// grey line, which is how the Andes and the Urals read from space.
const BELT_UPLIFT: f64 = 34.0;
const BELT_UPLIFT_FROM: (f64, f64) = (0.62, 0.92);

impl WorldGen {
    /// The ranges at a column of a planet drawn with this module's relief,
    /// or `None` in every other world (`reworked`). `land` is how much of the
    /// relief the column takes for standing out of the sea (`land_before_rivers`):
    /// under the sea no river runs, and no gap is asked for.
    pub(super) fn planet_ranges(&self, gx: i32, gz: i32, highland: f64, land: f64) -> Option<Relief> {
        let lap = self.lap()?;
        if !reworked() {
            return None;
        }
        let country = self.slow_field(gx, gz, super::scale::SLOW_RANGES);
        let relief = self.ranges(lap, gx, gz, country, highland);
        // **No range in a sand sea.** An erg lies in a basin, where the wind
        // drops its sand; a range standing up through the dunes made the walk
        // along a corridor as hard as the walk across the ridges, and the one
        // decision the dunes are for was gone
        // (`a_sand_sea_lies_in_ridges_across_the_wind_with_corridors_between`).
        let open = 1.0 - smoothstep(super::planet::SAND_DESERT, 0.5, self.sand_sea(gx, gz));
        // **And none across a river** (`water_gap`): asked only where there is
        // something standing to let down, since it costs six samples of the
        // river fields and the open country is most of the land.
        let standing = relief.height * open + self.belt_uplift(highland);
        let gap = if land > 0.0 && standing > GAP_WORTH && rivers_reach_the_sea() { self.water_gap(lap, gx, gz) } else { 0.0 };
        let open = open * (1.0 - gap);
        Some(Relief { height: relief.height * open, massif: relief.massif * open, gap, piedmont: relief.piedmont * open })
    }

    /// **How far into a river's gap through a range a column is**, 0 .. 1: 1
    /// on the gorge's floor, either side of a river or great river's line,
    /// falling to nought up its walls (`GAP_FLOOR`, `GAP_WALL`).
    ///
    /// ## Why a range lets a river through
    ///
    /// A river here is a line laid across the country (`landforms::drained_field`)
    /// and the ranges are lines laid across it at their own strike, neither
    /// knowing of the other -- and every channel is cut only where the land is
    /// low (`RiverOrder::fades`). So wherever a range stood across a river's
    /// line the river stopped at its foot, and a river with a range across it
    /// both ways was a trench of standing water closed at both ends. Measured
    /// (`probe_why_a_planets_rivers_stop`, four seeds a size): 17, 62 and 34
    /// per cent of the medium, large and Earth-sized planets' rivers reached
    /// neither the sea nor a wider river, and **of the 82 ends that stopped,
    /// 78 were a range's flank** with low country again a few hundred metres to
    /// a few kilometres on, the other side of the crest; two were a belt's
    /// uplift with a range's foothills on it, and two the ice cap. The
    /// landforms, which have no ranges, lose one river in seventy-five.
    ///
    /// A real river older than the range it crosses keeps its course while the
    /// range rises under it and cuts down as fast -- the water gaps of the
    /// Appalachians, the Danube's Iron Gates, the Indus through the Himalaya
    /// -- and that is the shape drawn here: the range let down to the open
    /// country's own ground along the river's line, so the cut finds low land
    /// there and the channel runs on through, between walls that rise to the
    /// range's full height over a couple of hundred blocks.
    ///
    /// **What it costs**: three samples of each of two river fields, only
    /// where a range or a belt stands eight blocks or more over dry country
    /// (`GAP_WORTH`), and one where the field is far from every line.
    /// Measured with `what_the_planet_ground_costs_a_chunk` (an optimised
    /// build, the least of three rounds, the before with
    /// `PRIMITIVE_PLANET_RIVERS=0`, before and after in turn twice): 12.5 ms
    /// a chunk round the landing to 13.2, 16.1 round a range to 16.6 --
    /// the gaps and the mouths together.
    ///
    /// ## Rejected
    ///
    /// * **Turning the river to run along the range**, as most real rivers
    ///   in range country do. A river here is the zero of a closed-form field
    ///   and has no idea where the range is; bending it round one is a
    ///   question about the whole basin uphill of every column, which a
    ///   chunk made without its neighbours cannot ask (the module note's
    ///   argument against simulated erosion, again).
    /// * **A lake where a range closes a river off.** Every channel holds its
    ///   water at the sea's level, so the stranded reach already *was* a lake
    ///   at that level -- a ditch a few dozen wide and fifty kilometres long,
    ///   which nobody would call one. A basin lake needs water standing over
    ///   the sea, and that is the lakes' business (`lake_site`), not a river's.
    /// * **Moving the passes (`SADDLE_FLOOR`) onto the rivers**: the crest's
    ///   own height let down where a river crosses. A pass is a tenth of the
    ///   range, still over the river's line by thirteen to twenty-four blocks
    ///   at home and more on a belt, and it lowers the crest only -- the flanks
    ///   either side of it stand where the river has to go.
    pub(super) fn water_gap(&self, lap: Lap, gx: i32, gz: i32) -> f64 {
        let (x, z) = (f64::from(gx), f64::from(gz));
        let step = GAP_GRADIENT_STEP;
        let mut gap: f64 = 0.0;
        // The rivers and the great rivers: the orders that have to reach the
        // sea. A brook runs only near the river it feeds and rises in the hills
        // like a brook (`landforms::tributary_reach`).
        // **Not the drainage networks** (`catchments`): their links fall with
        // the broad country, ranges and all, so a network never has a range to
        // cross -- and its graph is laid on this very ground, which a gap read
        // off the graph would be a circle.
        for order in self.river_orders().iter().filter(|order| order.feeds.is_none() && order.catchment.is_none()) {
            let floor = order.half_width * GAP_FLOOR;
            let reach = floor + order.half_width * GAP_WALL;
            let field = self.river_field(order, x, z);
            // `river`'s cull: no field this far from nought is within `reach`.
            if field.abs() > super::scale::RIVER_SLOPE_BOUND * lap.steepest_frequency(order.frequency) * reach {
                continue;
            }
            let (east, south) = (self.river_field(order, x + step, z), self.river_field(order, x, z + step));
            let slope = ((east - field) / step).hypot((south - field) / step);
            if slope <= f64::EPSILON {
                continue;
            }
            gap = gap.max(smoothstep(reach, floor, field.abs() / slope));
        }
        gap
    }

    /// How high a range's crest stands over the country at a highland, the
    /// belt's uplift under it: what the ice line is read against
    /// (`glacial::ICE_LINE`).
    pub(super) fn range_crest(&self, highland: f64) -> f64 {
        RANGE_LOW + RANGE_SPAN * highland + self.belt_uplift(highland)
    }

    /// How much a mountain belt lifts its country. See `BELT_UPLIFT`.
    pub(super) fn belt_uplift(&self, highland: f64) -> f64 {
        BELT_UPLIFT * smoothstep(BELT_UPLIFT_FROM.0, BELT_UPLIFT_FROM.1, highland)
    }
}
