//! The land cover following the ground: a wood along every river even in dry
//! country, dry turf on the ridges, a bog in the floor of a hollow that does
//! not drain, the shaded side of a hill wetter than the sunny one, and the
//! tree line lower where the wind has the ground. What the `Catchments`
//! edition of a planet adds to the choice of a biome (`Edition`); every older
//! world chooses its biomes as it always did.
//!
//! ## What was asked
//!
//! The owner's list of what is not real about the generation, item ten:
//! the biomes were a climate map laid over the ground. Temperature and rain
//! are fields kilometres across, and a river through a steppe ran between
//! banks of the same dry grass as the watershed -- where on the Earth the
//! one wood in a day's walk of the steppe is the line of willow and poplar
//! along its river, and a desert's river is a green ribbon a satellite sees
//! from orbit. The country decides the cover as much as the sky does.
//!
//! ## What the ground does
//!
//! Every quantity is one the generator already has, read where the biome is
//! chosen (`WorldGen::land_biome`):
//!
//! * **A gallery along the water** (`gallery`): within a river's floodplain
//!   -- near the channel, and low over the water -- the rain the trees get is
//!   the river's, not the sky's. The column is classified as though it were
//!   at least as wet as `GALLERY_HUMIDITY`, a forest's rain and not a
//!   marsh's: a steppe has a wood in its valleys, a desert a ribbon of trees,
//!   a tundra a line of firs down its river -- the forest-tundra's whole
//!   shape. **A river bank drains**: the gallery does not make a bog or a
//!   marsh of a bank the climate would not already have made one, because
//!   the water table there falls toward the river, which is why the trees
//!   are there and the sedge is not.
//! * **Ridges dry, hollows wet** (`relief`): the column's height over the
//!   broad country the network was drawn on (`catchments::Lie`). A crest is
//!   where the rain runs off and the wind dries the turf, and a fold is where
//!   the water gathers -- the downs' groves in their hollows and their open
//!   crowns, made true of every country.
//! * **A bog in a closed hollow** (`SUMP_WET`): a floor of the broad country
//!   whose drainage ends in a pit, never reaching the sea (`catchments::Lie::
//!   sump`). The water that falls there leaves only by the air. It is wetter
//!   by a good share of the humidity, and it counts as low ground for the bog
//!   and the marsh wherever it lies -- a raised bog on a plateau, where the
//!   rule "a marsh is near the sea's level" never let one be. **In an arid
//!   climate it is no wetter at all** (`SUMP_ARID`): the floor of an
//!   endorheic basin there is a salt flat, which the generator has no ground
//!   for yet, and not the green patch the first try put in every hollow of
//!   the dry belt.
//! * **The shaded slope** (`shade`): a slope facing the pole gets less sun,
//!   loses less water and is cooler. In the forest-steppe of the Earth that
//!   is the whole pattern -- woods on the north side of every ravine, grass
//!   on the south -- and on a mountain it puts the tree line lower on the
//!   shaded face. Read off the broad country's slope, so it is the side of a
//!   range or a long hill, not of a single down.
//! * **The tree line by exposure** (`tree_line`): a crest is where the wind
//!   is, and the trees stop lower on a ridge than up a sheltered valley; and
//!   lower on the shaded face than on the sunny one.
//!
//! ## Rejected
//!
//! * **A riparian biome of its own.** It would need its own turf, trees and
//!   cover, and a river through a taiga, a steppe and a desert is three
//!   different galleries -- fir, oak, and the desert's own -- which the
//!   biomes already are. A gallery is a wood where the climate would not
//!   grow one, so it is the climate's own wood, chosen by the river's water.
//! * **Adding the river's water to the rain** rather than raising the rain
//!   to a floor. Added, a river through a wet country made its banks a marsh
//!   and a river through a dry one made them nothing much; raised to a
//!   forest's rain, every river has its wood and none has more than one.
//! * **Slope and aspect from the column's neighbours** -- the heights four
//!   columns round. Every caller of a biome would then pay four heights for
//!   one (a server asking the biome under a player's feet builds the height
//!   tiles round it), and at a block's distance the aspect is the step of
//!   the next block: a hillside of turf and wood in stripes a column wide.
//!   The broad country's slope turns over in a hundred blocks and is in
//!   hand already.
//! * **A wetness index from the accumulated flow** (TOPMODEL's `ln(a/tan b)`)
//!   -- the hydrologist's answer, and the count of country draining through
//!   a node is in hand (`catchments`). It is capped at a channel's spring
//!   and saturates at the river's full width, so between the channels, where
//!   the cover is decided, it is a node's own one cell almost everywhere and
//!   says nothing the height over the broad country does not.
//!
//! **Not the tint.** The leaves and the grass are coloured by the climate
//! (`WorldGen::climate_at`), which this does not touch: a gallery in a
//! steppe is a wood of the steppe's straw-green, and a bog on a plateau is
//! the plateau's colour of moss.

use super::catchments::{BROOK, CATCHMENT_RIVERS, RIVER};
use super::{smoothstep, WorldGen, SEA_LEVEL};

/// The rain a gallery's trees are classified at, at the least: a little
/// over the forest's line (`WET`), and well under the marsh's (0.34), so a
/// river's banks are a wood and not a marsh.
const GALLERY_HUMIDITY: f64 = 0.2;

/// How far past a channel's bank its gallery reaches, in blocks: a brook's
/// and a river's ends of the network (`catchments::RiverOrder::between`),
/// and a great river's. A brook in a steppe has a line of willows on each
/// bank; a river a wood a bowshot wide; the great river's floodplain a
/// forest a few minutes across.
const GALLERY: (f64, f64) = (8.0, 40.0);
const GALLERY_GREAT: f64 = 90.0;

/// How high over the water a gallery climbs, in blocks: all of it on the
/// floodplain and the first terrace (`GALLERY_RISE.1`), none of it past the
/// second (`GALLERY_RISE.0`). A valley's bluffs are the country's own, and
/// the steppe begins at the top of them.
const GALLERY_RISE: (f64, f64) = (9.0, 4.0);

/// How much wetter the floor of a closed hollow is, and over what rain of
/// its own it gets that water.
///
/// **Four tenths**: a meadow's floor a marsh, a taiga's a bog, a steppe's a
/// wood. Three tenths was tried first and a temperate hollow stayed meadow
/// -- a marsh wants 0.34 and a meadow's rain is about nought -- so the
/// floors of the closed hollows came out bog or marsh one column in
/// fourteen, three times their rims and still a meadow to look at.
///
/// **Nothing where the climate is arid** (`SUMP_ARID`): what runs into a
/// desert's closed basin is gone into the air before it stands, and the
/// floor is a salt flat, not a marsh. Measured before this was there: the
/// floors of the dry belt's hollows turned savanna, a green patch in every
/// desert hollow from orbit, which is the opposite of the Earth's.
const SUMP_WET: f64 = 0.4;
const SUMP_ARID: (f64, f64) = (-0.3, 0.0);

/// How dry a crest is and how wet a fold, in the humidity's units, and over
/// what height above or below the broad country, in blocks.
///
/// **A seventh at the most for a crest**: a meadow's crown turns to steppe
/// turf (dry country is grass, not a desert), and a wood's to open meadow
/// only where the wood was at the edge of its rain.
const CREST_DRY: f64 = 0.14;
const CREST: (f64, f64) = (4.0, 22.0);
const FOLD_WET: f64 = 0.08;
const FOLD: (f64, f64) = (-2.0, -14.0);

/// How steep the broad country has to be, in blocks a block, for a slope to
/// be all shade or all sun: one in twenty, the side of a long hill.
const SHADE_SLOPE: f64 = 0.05;
/// How much wetter a shaded slope is and how much cooler (a degree and a
/// half), in the units of the humidity and the temperature.
const SHADE_WET: f64 = 0.1;
const SHADE_COOL: f64 = 0.035;

/// How many blocks lower the tree line stands on a bare crest, and on a
/// fully shaded face (higher by as many on a sunny one).
const CREST_LINE: f64 = 8.0;
const SHADE_LINE: f64 = 5.0;

/// What the ground does to the choice of a column's biome. See the module
/// note for each part.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Lay {
    /// How much of a river's gallery the column is in, 0 .. 1.
    pub gallery: f64,
    /// Added to the humidity, for the ridges, folds and shade.
    pub wetness: f64,
    /// How much of the floor of a closed hollow the column is in, 0 .. 1:
    /// low ground for the bog and the marsh wherever it lies.
    pub sodden: f64,
    /// Taken off the temperature: the shaded slope's chill.
    pub chill: f64,
    /// How far the tree line moves here, in blocks: negative is lower.
    pub tree_line: f64,
}

impl Lay {
    /// The humidity a column is classified at for its trees: its own, or the
    /// gallery's where that is more. Not for the bog and the marsh, which a
    /// river bank is not (the module note).
    pub(super) fn wooded(&self, humidity: f64) -> f64 {
        humidity.max(humidity + (GALLERY_HUMIDITY - humidity) * self.gallery)
    }

    /// The humidity with the ground's wetness added: the ridges, folds and
    /// shade, and the water a closed hollow's floor holds where the climate
    /// is not too dry to hold any (`SUMP_ARID`).
    pub(super) fn soaked(&self, humidity: f64) -> f64 {
        humidity + self.wetness + SUMP_WET * self.sodden * smoothstep(SUMP_ARID.0, SUMP_ARID.1, humidity)
    }
}

/// Whether the ground has its say: `PRIMITIVE_GROUND_COVER=0` is the
/// "before" of a photograph, the `Catchments` edition's biomes as the
/// climate alone chose them, in the same binary. Read once.
fn ground_has_its_say() -> bool {
    #[cfg(test)]
    if LIE_OFF.with(std::cell::Cell::get) {
        return false;
    }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("PRIMITIVE_GROUND_COVER").map_or(true, |v| v.trim() != "0"))
}

#[cfg(test)]
thread_local! {
    /// The tests' "before", on this thread only. See `ground_has_its_say`.
    static LIE_OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Runs `ask` with the ground's say switched off on this thread: the
/// biomes the climate alone would choose. For the tests and the maps.
#[cfg(test)]
pub(super) fn without_the_ground<R>(ask: impl FnOnce() -> R) -> R {
    LIE_OFF.with(|off| off.set(true));
    let answer = ask();
    LIE_OFF.with(|off| off.set(false));
    answer
}

impl WorldGen {
    /// What the ground does to a planet column's biome, at its height;
    /// `None` on every world but a planet of the `Catchments` edition, and
    /// for the overview, which reads the provinces alone (`province_only`).
    pub(super) fn lay(&self, gx: i32, gz: i32, height: i32) -> Option<Lay> {
        if !self.catchments() || super::scale::province_only_now() || !ground_has_its_say() {
            return None;
        }
        let lie = self.catchment_lie(gx, gz);
        let relief = f64::from(height) - lie.ground;
        let crest = smoothstep(CREST.0, CREST.1, relief);
        let fold = smoothstep(FOLD.0, FOLD.1, relief);
        // Downhill toward the pole: +z is north (`degrees_north`), and in the
        // south the pole is the other way.
        let pole = if self.degrees_north(gz) >= 0.0 { 1.0 } else { -1.0 };
        let shade = (-lie.slope.1 * pole / SHADE_SLOPE).clamp(-1.0, 1.0);
        // The floor of a closed hollow, and not a down standing in it.
        let sodden = lie.sump * smoothstep(4.0, 0.0, relief);
        Some(Lay {
            gallery: self.gallery(gx, gz, height),
            wetness: -CREST_DRY * crest + FOLD_WET * fold + SHADE_WET * shade,
            sodden,
            chill: SHADE_COOL * shade,
            tree_line: -CREST_LINE * crest - SHADE_LINE * shade,
        })
    }

    /// How much of a river's gallery a column is in, 0 .. 1: near the
    /// channel of the network or of the great river, and low over its water.
    /// See `GALLERY`.
    fn gallery(&self, gx: i32, gz: i32, height: i32) -> f64 {
        let sea = f64::from(SEA_LEVEL);
        let low = smoothstep(sea + GALLERY_RISE.0, sea + GALLERY_RISE.1, f64::from(height));
        // Cheapest first: most of the land is over the floodplains, and the
        // network's reach is the nodes round the column again.
        if low <= 0.0 {
            return 0.0;
        }
        let network = self.catchment_reach(gx, gz).map_or(0.0, |reach| {
            let half = BROOK.half_width + (RIVER.half_width - BROOK.half_width) * reach.share;
            let past = GALLERY.0 + (GALLERY.1 - GALLERY.0) * reach.share;
            // All of it to the gallery's edge, and easing out over half as
            // far again: eased from the bank, a brook's gallery was a
            // sixth of itself six blocks from the water, and four desert
            // banks in five stayed sand.
            smoothstep(half + 1.5 * past + 4.0, half + past, reach.distance) * reach.fade
        });
        let great = &CATCHMENT_RIVERS[0];
        let cut = self.river(great, gx, gz, f64::from(height));
        let trunk = smoothstep(great.half_width + 1.5 * GALLERY_GREAT, great.half_width + GALLERY_GREAT, cut.bank.distance) * cut.mask;
        network.max(trunk) * low
    }
}

/// **The desert poplar's country**: the climate's own rain (before the
/// gallery raises it) under this -- the desert and the dry steppe, about
/// three hundred millimetres a year and less -- and the warmth over that,
/// which keeps it out of the forest-tundra, whose river galleries are fir.
/// Populus euphratica lines the Tarim, the Amu Darya and the Euphrates and
/// stands through a Xinjiang winter of thirty below, so the warmth is a
/// floor well under the temperate.
///
/// Rejected: **every gallery a poplar.** The oak and the willow line the
/// rivers of wet country, and a turanga wood in a meadow is a tree out of
/// its place as much as an oak in the Karakum was.
const POPLAR_DRY: f64 = -0.08;
const POPLAR_WARM: f64 = -0.3;
/// How much of a gallery a column has to be in for its tree to be a
/// poplar: the bank, not the gallery's thinning edge out in the steppe.
const POPLAR_GALLERY: f64 = 0.5;
/// How tall a desert poplar's trunk is, in blocks.
pub(super) const POPLAR_TRUNK: (i32, i32) = (8, 14);

impl WorldGen {
    /// **Whether the tree rooted at a planet column is a desert poplar**: in
    /// a river's gallery (`gallery`), in arid or semi-arid country
    /// (`POPLAR_DRY`). `false` on every world but a planet of the
    /// `Catchments` edition, which grows its galleries as it did.
    pub(super) fn poplar_at(&self, gx: i32, gz: i32, height: i32) -> bool {
        let Some(lay) = self.lay(gx, gz, height) else {
            return false;
        };
        lay.gallery >= POPLAR_GALLERY && self.humidity(gx, gz) < POPLAR_DRY && self.temperature(gx, gz) > POPLAR_WARM
    }
}

#[cfg(test)]
#[path = "lie_tests.rs"]
mod tests;
