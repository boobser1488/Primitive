//! The year on the land: which picture a meadow, a crown and a conifer's top
//! wear on a given day.
//!
//! ## What it is for
//!
//! "Winter is just the normal world with snow, nothing noticeably changes."
//! The season was a number on the thermometer and a line on the map where the
//! rain turned to snow (`season`); the meadow was the July meadow in January,
//! and every oak kept its leaves through the frost. Now, where a place has a
//! winter at all:
//!
//! * the turf and what grows in it go **straw-yellow in autumn and dead brown
//!   in winter**, in patches a dozen blocks across rather than all at once,
//!   and green again in the first days of spring;
//! * a broadleaf crown **turns in autumn, thins, and stands bare** through the
//!   winter -- twigs, so a wood in January is still a wood of trees -- and in
//!   spring **buds, comes out light green, and fills**. Each tree on its own
//!   days: the phase is a hash of its trunk, so a wood turns over a week, tree
//!   by tree, and two neighbours drop their leaves on different days;
//! * the meadow under a turning crown is **strewn with that tree's leaves**;
//! * a conifer keeps its needles, and where the season's snow line has passed
//!   over it, **its crown's top is snowed on**.
//!
//! ## Seasons are still weather, not terrain
//!
//! `season`'s rule holds: **no block in the chunk data changes**. A crown is
//! leaves in January, a player collides with it, breaks it and gets leaves
//! from it, and a meadow is turf; what changes is *which picture* the mesher
//! hands a face. A saved world is the same world after a year has gone round,
//! and a server never learns that a tree is bare. Light still passes a bare
//! crown as it passes a full one (two levels a leaf: the light engine reads
//! the block, not the picture) -- what the eye sees of the sun through it is
//! the shadow map's, and the shadow map cuts its casters by the picture's own
//! alpha (`fs_shadow_cutout`), so a bare crown casts twigs and not a blot.
//!
//! ## Why the mesher picks the picture
//!
//! Three ways were weighed:
//!
//! * **The shader picks among neighbouring layers**: every seasonal picture
//!   laid next to its summer one in the atlas, and the fragment shader adding
//!   `turn` to the layer by the day and a hash of where it is. No remeshing at
//!   all. Rejected for two reasons: the shader has the fragment's position and
//!   not its *tree* -- a hash of the position turns a crown block by block, a
//!   speckle of bare and full cells in one tree, where the owner asked for
//!   "tree by tree" -- and it is a per-fragment cost on the pass the phone
//!   already spends 11 ms in (CLAUDE.md, "where the frame goes"), paid every
//!   frame for something that changes once a day. It also rearranges the
//!   atlas into runs a `AtlasSplit` would have to keep inside one array.
//! * **New blocks in the chunk data** -- a bare-oak id, an autumn-grass id --
//!   swapped by the server on a schedule. Every change is a block update sent
//!   to every player, a chunk edit saved in every world, a remesh anyway; and
//!   it breaks the module rule above for a picture.
//! * **The mesher picks the layer (chosen).** It knows the cell, so it can
//!   find the tree a leaf belongs to (the nearest trunk, from the client's
//!   own list of them -- `ChunkManager::trunks_near`), and it costs one table
//!   read per face. What it costs instead is a remesh when the picture
//!   changes, and that is what [`YearKey`] rations: the key moves once a day
//!   in spring and autumn and not at all through summer and winter, so the
//!   world is remeshed twenty times a year (one every half hour of play),
//!   through the same nearest-first dirty queue and `streaming_budget` a
//!   player walking into new ground costs -- never seven hundred chunks in
//!   one frame.
//!
//! ## What the atlas pays
//!
//! A picture's turns are files beside it (`assets/textures/seasons/`, drawn
//! by `tools/textures/draw_seasons.py`), loaded as layers of their own and reached
//! from the summer layer through one table (`FaceLayers::in_year`): about a
//! hundred and ten layers, which leaves the atlas well inside the 2048 a
//! vertex can name and inside the eight GLES arrays (`AtlasSplit`).

use primitive_shared::season;
use primitive_shared::types::{self, BlockId, BLOCK_AIR};

/// A picture's turns: the names of the files beside it, in the order of the
/// table `FaceLayers::in_year` reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Turn {
    /// A ground plant's autumn: straw and tawny. A broadleaf crown's
    /// autumn: its own colours.
    Autumn,
    /// A ground plant's winter: dead brown.
    Winter,
    /// A crown's twigs with the first green on them.
    Bud,
    /// A crown come out in a lighter green, with gaps.
    Young,
    /// A crown with a third of its autumn leaves left.
    Thin,
    /// A crown's bare twigs.
    Bare,
    /// A conifer crown's top with snow lying on it.
    Snow,
    /// The meadow's top strewn with an oak's (and an apple's, a bush's) leaves.
    LitterOak,
    /// ...a birch's.
    LitterBirch,
    /// ...a maple's.
    LitterMaple,
    /// ...a willow's.
    LitterWillow,
    /// **A bare crown drawn as two crossed planes** rather than a cube
    /// ([`planes_of`]): limbs coming in at the bottom and forking up and out,
    /// open round them.
    TwigsBare,
    /// ...the planes with a third of the tree's autumn leaves on them.
    TwigsThin,
    /// ...the planes with the first green on them.
    TwigsBud,
    /// **A turf's side and riser with snow lying on its top**: a cap of
    /// snow over the brow, the winter picture under it, no green.
    Snowed,
}

/// How many turns a picture can have.
pub const TURNS: usize = 15;

impl Turn {
    pub const ALL: [Turn; TURNS] = [
        Turn::Autumn,
        Turn::Winter,
        Turn::Bud,
        Turn::Young,
        Turn::Thin,
        Turn::Bare,
        Turn::Snow,
        Turn::LitterOak,
        Turn::LitterBirch,
        Turn::LitterMaple,
        Turn::LitterWillow,
        Turn::TwigsBare,
        Turn::TwigsThin,
        Turn::TwigsBud,
        Turn::Snowed,
    ];

    /// The file's suffix: `seasons/<picture>.<suffix>.png`.
    pub fn suffix(self) -> &'static str {
        match self {
            Turn::Autumn => "autumn",
            Turn::Winter => "winter",
            Turn::Bud => "bud",
            Turn::Young => "young",
            Turn::Thin => "thin",
            Turn::Bare => "bare",
            Turn::Snow => "snow",
            Turn::LitterOak => "litter_oak",
            Turn::LitterBirch => "litter_birch",
            Turn::LitterMaple => "litter_maple",
            Turn::LitterWillow => "litter_willow",
            Turn::TwigsBare => "twigs_bare",
            Turn::TwigsThin => "twigs_thin",
            Turn::TwigsBud => "twigs_bud",
            Turn::Snowed => "snowed",
        }
    }

    /// Whether this turn is one a switch has taken out of the atlas: the
    /// planes unless `PRIMITIVE_OPT_TWIGS=1`, the snowed sides under
    /// `PRIMITIVE_OPT_SNOWED_TURF=0` (`engine::opt`). A turn not loaded is a
    /// turn the table does not have, and everything that asks for it draws
    /// what it drew before -- the before of a before-and-after, from one
    /// binary.
    pub fn switched_off(self) -> bool {
        match self {
            Turn::TwigsBare | Turn::TwigsThin | Turn::TwigsBud => !crate::engine::opt::twigs(),
            Turn::Snowed => !crate::engine::opt::snowed_turf(),
            _ => false,
        }
    }

    pub fn from_suffix(suffix: &str) -> Option<Turn> {
        Turn::ALL.into_iter().find(|turn| turn.suffix() == suffix)
    }

    #[inline]
    pub fn index(self) -> usize {
        self as usize
    }

    /// The path of this turn of a picture: `plants/leaves.png` ->
    /// `seasons/plants/leaves.bare.png`.
    pub fn path_of(self, picture: &str) -> String {
        let stem = picture.strip_suffix(".png").unwrap_or(picture);
        format!("seasons/{stem}.{}.png", self.suffix())
    }

    /// Which picture and which turn a `seasons/` path is, if it is one.
    pub fn parse(path: &str) -> Option<(String, Turn)> {
        let rest = path.strip_prefix("seasons/")?.strip_suffix(".png")?;
        let (stem, suffix) = rest.rsplit_once('.')?;
        Some((format!("{stem}.png"), Turn::from_suffix(suffix)?))
    }
}

/// The day of the year the mesher draws, quantised so the world is remeshed
/// only when a picture can have changed: **whole days through spring and
/// autumn, one key for all of summer and one for all of winter.** See the
/// module note for why that is the ration.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct YearKey(u8);

/// The day summer is drawn at, whichever day of it it is: every crown full,
/// every meadow green.
const SUMMER_KEY: u8 = 15;
/// ...and winter: every crown bare, every meadow brown, the snow line at its
/// lowest -- so a conifer's top is white wherever winter puts snow at all.
const WINTER_KEY: u8 = 35;

impl YearKey {
    /// The key for a world time (`season`'s days, the hour in the fraction).
    pub fn at(world_time: f32) -> YearKey {
        let day = season::day_of_year(world_time);
        YearKey::of_day(day)
    }

    /// The key for a day of the year, `0..40`.
    pub fn of_day(day: f32) -> YearKey {
        let day = day.rem_euclid(season::YEAR_DAYS);
        let whole = day.floor() as u8;
        match season::Season::at(day - season::WORLD_OPENS_ON_DAY) {
            season::Season::Summer => YearKey(SUMMER_KEY),
            season::Season::Winter => YearKey(WINTER_KEY),
            _ => YearKey(whole.min(39)),
        }
    }

    /// The day of the year this key draws: the middle of its day.
    pub fn day(self) -> f32 {
        f32::from(self.0) + 0.5
    }

    /// A world time on this key's day, for the `season` functions that take
    /// one. Any year will do: they read the day of the year.
    pub fn world_time(self) -> f32 {
        (self.day() - season::WORLD_OPENS_ON_DAY).rem_euclid(season::YEAR_DAYS)
    }
}

/// **A broadleaf crown on a day of the year**, given its tree's phase in
/// `0..1`: `None` is the summer picture.
///
/// The calendar, by the seasons of `season` (spring 0..10, summer 10..20,
/// autumn 20..30, winter 30..40):
///
/// * spring: bare until day 1 + 3·phase, in bud until 3.5 + 3·phase, young
///   until 6 + 3·phase, and full by the ninth day at the latest;
/// * autumn: turns between days 20.5 and 24.5, thins from 24 + 3.5·phase,
///   bare from 26.5 + 3·phase -- the last tree bare half a day before winter;
/// * winter: bare.
///
/// One phase for all three steps of a tree, so the tree that turns first
/// also drops first: a wood goes through autumn as a crowd of trees each at
/// its own point, not as three waves that each reshuffle who is ahead.
pub fn crown_turn(day: f32, phase: f32) -> Option<Turn> {
    let phase = phase.clamp(0.0, 1.0);
    let day = day.rem_euclid(season::YEAR_DAYS);
    if day < 10.0 {
        if day < 1.0 + 3.0 * phase {
            Some(Turn::Bare)
        } else if day < 3.5 + 3.0 * phase {
            Some(Turn::Bud)
        } else if day < 6.0 + 3.0 * phase {
            Some(Turn::Young)
        } else {
            None
        }
    } else if day < 20.0 {
        None
    } else if day < 30.0 {
        if day >= 26.5 + 3.0 * phase {
            Some(Turn::Bare)
        } else if day >= 24.0 + 3.5 * phase {
            Some(Turn::Thin)
        } else if day >= 20.5 + 4.0 * phase {
            Some(Turn::Autumn)
        } else {
            None
        }
    } else {
        Some(Turn::Bare)
    }
}

/// **Which of a crown's turns is drawn as crossed planes rather than a
/// cube**, and the planes' turn for it: the bare twigs, the thinning autumn
/// and the budding spring -- the months a crown is more air than leaf.
///
/// A bare crown was cubes of the twig picture, and a winter wood of them
/// read as a stack of boxes: every cell six square faces of twigs, lined up
/// in a grid, the cube's edges showing as straight lines where the twigs
/// ran off them. Three ways were weighed, and the owner chose the planes:
///
/// * *a sparser twig picture on the same cubes* -- still boxes, only fainter;
/// * *the crown's outside alone, as a shell* -- one box per crown instead of
///   one per cell, and a box all the same;
/// * **two crossed planes a cell, as a plant is drawn (chosen)**: no face of
///   the crown is square to anything, the limbs on the planes are the
///   silhouette, and a cell is two quads where a cube near the player was up
///   to six (`mesh::bare_crown`).
///
/// A crown in leaf -- autumn's colours, spring's young green, summer -- is
/// still a cube: there the leaves are a mass, and a mass is what a cube is.
pub fn planes_of(turn: Turn) -> Option<Turn> {
    match turn {
        Turn::Bare => Some(Turn::TwigsBare),
        Turn::Thin => Some(Turn::TwigsThin),
        Turn::Bud => Some(Turn::TwigsBud),
        _ => None,
    }
}

/// **A ground plant on a day of the year**, given its patch of meadow's own
/// value in `0..1`: `None` is the summer picture.
///
/// Straw from day 20 + 3·patch, brown from 28.5 + 1.5·patch -- every meadow
/// brown by the first day of winter, whose key does not move -- green again by day
/// 2.5 of spring at the latest. **Spring is summer's picture** (the owner's
/// call): the few days of brown at its start are the winter going, so a
/// meadow greens in patches over a morning rather than flipping at midnight
/// on the first day.
pub fn ground_turn(day: f32, patch: f32) -> Option<Turn> {
    let patch = patch.clamp(0.0, 1.0);
    let day = day.rem_euclid(season::YEAR_DAYS);
    if day < 10.0 {
        (day < 2.5 * patch).then_some(Turn::Winter)
    } else if day < 20.0 + 3.0 * patch {
        None
    } else if day < 28.5 + 1.5 * patch {
        Some(Turn::Autumn)
    } else {
        Some(Turn::Winter)
    }
}

/// How far from a leaf its tree's trunk is looked for, in blocks. A grown
/// oak's limbs reach three or four out (`worldgen::branches`), and two
/// trunks closer than this split the crowns between them, which is what a
/// wood's touching crowns are.
pub const TRUNK_REACH: i32 = 7;

/// **A tree's phase in the year**, from where its trunk stands: `0..1`.
pub fn tree_phase(trunk_x: i32, trunk_z: i32) -> f32 {
    let h = crate::engine::mesh::cell_hash(trunk_x, 0x0051_A50E, trunk_z);
    (h >> 8) as f32 / (1u32 << 24) as f32
}

/// The phase of the tree a crown column belongs to: its nearest trunk's,
/// within [`TRUNK_REACH`], or -- for a crown with no trunk near it, a bush or
/// a hedge a player built -- the phase of the four-by-four patch of ground it
/// stands over, so a bush turns as one.
pub fn column_phase(x: i32, z: i32, trunks: &[(i32, i32)]) -> f32 {
    let reach = TRUNK_REACH * TRUNK_REACH;
    let nearest = trunks
        .iter()
        .map(|&(tx, tz)| ((tx - x) * (tx - x) + (tz - z) * (tz - z), (tx, tz)))
        .filter(|&(d, _)| d <= reach)
        // Ties by position, so the answer does not depend on the order the
        // list was gathered in -- two chunks either side of a seam gather
        // theirs differently and must agree about every crown on it.
        .min();
    match nearest {
        Some((_, (tx, tz))) => tree_phase(tx, tz),
        None => tree_phase(x.div_euclid(4) * 4 + 0x7FF, z.div_euclid(4) * 4 - 0x7FF),
    }
}

/// **A patch of meadow's own value**, `0..1`: smooth value noise twelve
/// blocks to a cell, so the turf goes over in drifts and not in a speckle.
pub fn ground_patch(x: i32, z: i32) -> f32 {
    const CELL: i32 = 12;
    let (cx, cz) = (x.div_euclid(CELL), z.div_euclid(CELL));
    let (fx, fz) = ((x.rem_euclid(CELL) as f32 + 0.5) / CELL as f32, (z.rem_euclid(CELL) as f32 + 0.5) / CELL as f32);
    let corner = |dx: i32, dz: i32| {
        let h = crate::engine::mesh::cell_hash(cx + dx, 0x6EA5, cz + dz);
        (h >> 8) as f32 / (1u32 << 24) as f32
    };
    let smooth = |t: f32| t * t * (3.0 - 2.0 * t);
    let (sx, sz) = (smooth(fx), smooth(fz));
    let top = corner(0, 0) * (1.0 - sx) + corner(1, 0) * sx;
    let bottom = corner(0, 1) * (1.0 - sx) + corner(1, 1) * sx;
    top * (1.0 - sz) + bottom * sz
}

/// Whether a block is a crown that sheds: the broadleaf kinds, whose pictures
/// have a bare turn. One list for the mesher's litter, `breeze`'s falling
/// leaves (`breeze::sheds`) and the server's snowfall through a bare crown
/// (`drift::lets_through`), which must agree about which trees drop leaves:
/// it lives with the rules (`types::deciduous`) and is only named here.
#[inline]
pub fn deciduous(id: BlockId) -> bool {
    types::deciduous(id)
}

/// The litter a crown drops on the meadow under it.
pub fn litter_of(id: BlockId) -> Option<Turn> {
    Some(match types::block_kind(id) {
        types::BLOCK_BIRCH_LEAVES => Turn::LitterBirch,
        types::BLOCK_MAPLE_LEAVES => Turn::LitterMaple,
        // A poplar's leaf on the ground is a willow's: one family, the
        // same narrow yellow leaf.
        types::BLOCK_WILLOW_LEAVES | types::BLOCK_POPLAR_LEAVES => Turn::LitterWillow,
        _ if deciduous(id) => Turn::LitterOak,
        _ => return None,
    })
}

/// **How many degrees warmer than the season's snow line a place's midwinter
/// may be and still brown its meadow and bare its oaks**, in the generator's
/// 0..1 climate units: fourteen degrees. Grass stops growing and a broadleaf
/// drops its leaves well above freezing; a place whose January is fourteen
/// degrees past the snow line is the coast of a warm sea, and stays green.
pub const FROST_MARGIN: f32 = 14.0 / season::CLIMATE_SPAN_C;

/// **Whether a place has a winter at all**, by its climate at its surface:
/// its latitude swings enough of the year (`season::seasonal_swing`, half
/// the temperate swing or more) and its midwinter comes within
/// [`FROST_MARGIN`] of the snow line.
///
/// Where it has not -- the tropics, a warm coast -- nothing here turns: the
/// meadow is green and the trees in leaf all year, which is what an evergreen
/// country is. A savanna's ground is its own dry turf already, whose pictures
/// have no turns; it is straw in every month this year has.
pub fn has_winter(surface_temperature: f32, swing: f32) -> bool {
    swing >= 0.5
        && surface_temperature
            < primitive_shared::weather::SNOW_TEMPERATURE
                + season::snow_line_shift(season::MIDWINTER_DAY_OF_YEAR - season::WORLD_OPENS_ON_DAY) * swing
                + FROST_MARGIN
}

/// What one column of a chunk wears on the key's day: the picture each kind
/// of thing in it turns to, or `None` for summer's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pick {
    /// A broadleaf crown's turn, by its tree's phase.
    pub crown: Option<Turn>,
    /// The turf's and the ground plants' turn, by the meadow's patch.
    pub ground: Option<Turn>,
    /// The litter on the meadow's top, from the crown over it.
    pub litter: Option<Turn>,
    /// Whether a conifer's open top here is snowed on.
    pub snow: bool,
}

impl Pick {
    /// The summer picture of everything: what a snapshot nobody told draws.
    pub const SUMMER: Pick = Pick { crown: None, ground: None, litter: None, snow: false };
}

/// What the mesher needs to know of a column to pick for it.
pub struct ColumnFacts {
    /// The climate's temperature at the column's surface, on the generator's
    /// 0..1 scale (`climate_column`, cooled by its height).
    pub surface_temperature: f32,
    /// ...and at the top of whatever stands on it, for the snow on a crown.
    pub top_temperature: f32,
    /// `season::seasonal_swing` at its latitude.
    pub swing: f32,
    /// The phase of the tree whose crown is over it ([`column_phase`]).
    pub phase: f32,
    /// The meadow's patch value ([`ground_patch`]).
    pub patch: f32,
    /// The highest broadleaf crown block in the column, if there is one.
    pub crown: Option<BlockId>,
}

/// **The pick for one column**, from its facts and the key's day.
pub fn pick(key: YearKey, facts: &ColumnFacts) -> Pick {
    let day = key.day();
    // **Winter's, and only where winter puts snow.** It was the snow line
    // alone, and the snow line of the north stands over the tops of its firs
    // in July: the first photograph of the taiga in summer was a forest of
    // white crowns over green ground. A crown is snowed on when the season is
    // the one that snows and the line has come down past it.
    let snow = season::Season::at(key.world_time()) == season::Season::Winter
        && season::falls_as_snow_with_swing(facts.top_temperature, key.world_time(), facts.swing);
    if !has_winter(facts.surface_temperature, facts.swing) {
        return Pick { snow, ..Pick::SUMMER };
    }
    let crown = crown_turn(day, facts.phase);
    let ground = ground_turn(day, facts.patch);
    // Leaves lie under a crown from the day it turns to the last day of
    // autumn; the winter's meadow is brown under the trees as round them.
    let litter = match (crown, facts.crown) {
        (Some(Turn::Autumn | Turn::Thin | Turn::Bare), Some(leaf)) if (20.0..30.0).contains(&day) => litter_of(leaf),
        _ => None,
    };
    Pick { crown, ground, litter, snow }
}

/// The highest broadleaf crown block in a column, walking down from `top`
/// and stopping at the first solid thing that is not a leaf -- a crown under
/// a roof drops nothing on the floor of the room.
pub fn crown_over(top: i32, block: impl Fn(i32) -> BlockId) -> Option<BlockId> {
    for y in (0..top).rev() {
        let id = block(y);
        if id == BLOCK_AIR || types::is_air(id) {
            continue;
        }
        if deciduous(id) {
            return Some(id);
        }
        if types::is_leafy(id) || !types::is_collidable(id) {
            continue;
        }
        return None;
    }
    None
}

#[cfg(test)]
#[path = "year_tests.rs"]
mod tests;
