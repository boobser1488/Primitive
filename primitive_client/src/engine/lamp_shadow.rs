//! Shadows from fire: a hearth, a kiln, a seam of glowstone -- anything that
//! pours light into the light map -- casting the shadows of the blocks round
//! it, hard-edged, the way a lamp in a room of pillars does.
//!
//! **What the light map cannot do.** Block light is a flood fill: a level
//! steps down by one for every cell it walks, and it walks *round* things. A
//! pillar between a fire and the floor takes one level off the floor behind
//! it, which is nothing, so a camp at night was lit in an even disc and the
//! pillar, the wall and the trunk threw no shadow at all. The report was a
//! picture of a lamp in a dark room with a hard spoke of shadow running
//! outward from every edge in it, and "думаю это будет даже менее дорого".
//!
//! ## How
//!
//! The opaque cells round the player go up once into a small 3D texture, a
//! byte a cell ([`SIDE`] a side), and the fires are found in the same walk
//! ([`Volume::gather`]). Every frame the nearest [`MAX_LAMPS`] of them are
//! handed to the shadowed terrain shader, and a fragment with any block light
//! walks the grid from itself to each fire in reach (`lamp_ray_clear` in
//! `shader.wgsl`, a line-for-line copy of [`Volume::ray_is_clear`]). A fire it
//! cannot see gives it `LAMP_BLOCKED_SHARE` of what the flood fill gave; one it
//! can see gives all of it. The edge of the shadow is the edge of a block, in
//! every direction and at every distance, with no picture to have a
//! resolution -- which is the look the report asked for and the reason this
//! is not the sun's shadow map pointed at a fire.
//!
//! **Soft** ([`Mode::Soft`](crate::engine::shadow::Mode)) walks four rays to
//! four corners of a small cube inside the fire's cell and averages them: a
//! penumbra the width of the flame, for four times the walking.
//!
//! **The volume is not taken every frame.** It is a picture of the blocks,
//! and it is taken again only when the eye has walked [`RECENTRE_AFTER`] from
//! its middle or a chunk it covers has a new mesh ([`needs_new`]).
//!
//! ## Rejected
//!
//! * **A cube shadow map per fire.** Six depth pictures a fire, every frame
//!   anything near it moves -- eight campfires in a village is forty-eight
//!   passes over the terrain, on a renderer whose own measurements say the
//!   terrain pass is vertex-bound (`renderer::solid_ranges_facing`).
//! * **Lines of sight baked into the flood fill.** Free to draw, but a light
//!   map that knows what can see what has to be re-lit in a sphere every time
//!   a block changes near a fire, through the streaming budget -- and the
//!   light map is shared with the server, so a look would change what is
//!   *true* about light.
//! * **The same walk toward the sun** -- rejected in `engine::shadow`, and
//!   for the reason this is affordable: a fire's ray is at most fourteen
//!   cells long, and a sun's has to cross the loaded world up to the sky.
//!
//! ## The sun, at the Hard step
//!
//! "ты сделал тени как я просил но от солнца нету": the fires' shadows were
//! the look asked for, and the sun's -- a depth picture -- were not. At the
//! Hard step the sun walks the same volume: from the fragment toward the sun,
//! cell by cell, until it enters a cell that casts ([`STOPS_SUN`] -- leaves and
//! thick wood as well as whole blocks, because a canopy that let the sun
//! through would be no canopy), or rises above the highest thing in the
//! volume, which is open sky. A ray that leaves through a side of the volume
//! first, or crosses more than `MAX_SUN_COLUMNS`, has not found out, and the sun's
//! map answers for it (`sun_visibility` in `shader.wgsl`) -- so a low sun
//! still has its long shadows from a hill two hundred blocks off, and within
//! twenty blocks of the player every shadow is the edge of a block.
//!
//! ## What it does not do
//!
//! Only whole opaque blocks cast a fire's light (`types::is_opaque`, the flood
//! fill's own test). A table, a fence or a leaf casts nothing from a fire: a
//! byte a cell cannot hold the shape of a table, and a leaf that cast a
//! cell-sized solid shadow would be a worse canopy than none. The sun's walk
//! is not left as blind: a cell with a model in it, or a block short of a
//! whole one (a slab, a lip), hands the ray to the map, which has its shape
//! ([`ASKS_THE_MAP`]). Animals, players and dropped things are lit as
//! they were -- the walk is in the terrain's two shadowed pipelines only. The
//! torch in the player's own hand casts nothing: its shadows would fall
//! exactly behind what the eye sees, where the eye cannot see them.

use bytemuck::Zeroable;
use glam::Vec3;
use primitive_shared::types::{branch_width, is_leafy, is_opaque, light_emission, BlockId, BLOCK_AIR};

use crate::engine::shadow::PlantShadows;

/// A cell that stops every light: a whole opaque block. What a fire's ray
/// stops at, and the sun's.
pub const STOPS_ALL: u8 = 255;

/// A cell that stops the sun and not a fire: leaves, and wood as thick as a
/// bough. **Must stay under the shader's `LAMP_STOPS` cut and over its
/// `SUN_STOPS` one** (0.75 and 0.25 of 255).
///
/// Two answers because the two lights ask different questions. A crown is what
/// shade under a tree *is*, so the sun must not pass it; a fire under the same
/// crown lights the camp round it, and leaves that cast whole cells of black
/// from a hearth would put the camp in the dark. Wood thinner than a bough --
/// a twig two sixteenths across -- casts nothing: a cell of shadow from it
/// would be sixteen times the twig.
pub const STOPS_SUN: u8 = 128;

/// A cell with a model in it -- a workbench, a chest, a drying rack, a door --
/// whose shape a byte cannot hold: the walk hands a ray that enters one to the
/// sun's map, which drew the model's own boxes. **Must stay under the shader's
/// `SUN_STOPS` cut and over its `MAP_STOPS` one** (0.25 and 0.1 of 255).
///
/// **The bug it is for**: "верстак, колода каменотёса, гончарный круг и
/// скорняжный стол не отбрасывают тень". At the Hard step a ray the walk saw
/// rise over everything that casts is called open sky and the map is never
/// asked -- and a model's cell cast nothing, so inside the volume, the thirty
/// two blocks round the player where shadows are looked at, no piece of
/// furniture and no door had a shadow at all. At the Soft step the map answers
/// everywhere and they always did; `what_models_and_plants_cast` photographs
/// both.
///
/// Weighed:
///
/// * **Casting the whole cell**, as a leaf does (`STOPS_SUN`). A stool would
///   throw the shadow of a cube, a rack a black square with no gap in it --
///   the module note's "a byte a cell cannot hold the shape of a table", and
///   it is right.
/// * **Asking the map as well wherever the walk said open sky.** The map's
///   edge is a filtered texel and the walk's is the block's own; every cube's
///   shadow would grow the map's soft rim back round its sharp one, which is
///   the thing the Hard step exists not to have ("край размыт").
/// * **The map, but only for what passed a model (chosen).** Everything else
///   keeps the walk's answer to the bit, and the only pixels that change are
///   the ones whose sun a model is in the way of -- or might be, which the
///   map, holding the model's real boxes, then decides.
pub const ASKS_THE_MAP: u8 = 48;

/// The most columns a ray toward the sun crosses. **Must match `SUN_COLUMNS`
/// in `shader.wgsl`.** At noon a ray is above the highest thing in the volume
/// within a column or two; a low sun's ray runs along the ground, and past this
/// many columns the sun's map answers instead.
#[cfg(test)]
pub const MAX_SUN_COLUMNS: usize = 32;

/// What a cell does to the light: see [`STOPS_ALL`], [`STOPS_SUN`] and
/// [`ASKS_THE_MAP`] -- the plants the way the player asked
/// (`shadow::PlantShadows`), so the walk and the map agree about them: a crown
/// turned off is air to both, and a tuft turned on is handed to the map, which
/// has its blades.
fn stopping(block: BlockId, plants: PlantShadows) -> u8 {
    use primitive_shared::types::{is_cross, is_flat};
    if is_opaque(block) {
        STOPS_ALL
    } else if branch_width(block).is_some_and(|width| width >= 8) {
        STOPS_SUN
    } else if is_leafy(block) {
        if plants.crowns_cast() {
            STOPS_SUN
        } else {
            0
        }
    } else if crate::engine::mesh::drawn_as_model(block) && (plants.sprites_cast() || !(is_cross(block) || is_flat(block))) {
        // A sprite is left out unless the player asked for plants' shadows:
        // it is not in the map's picture otherwise, and asking the map about
        // it would be a lookup for nothing on every blade of a meadow.
        ASKS_THE_MAP
    } else if is_part_of_a_block(block) {
        ASKS_THE_MAP
    } else {
        0
    }
}

/// A block drawn in the solid pass that does not fill its cell: a slab, a
/// turf lip, a floor dug down, a wall part way up, a step, a hearth half a
/// cell high. **Not opaque** (`types::is_opaque` says why each of them
/// must not be), so the walk took every one of them for air.
///
/// **The bug it is for**: at the Hard step a roof of slabs threw no shadow at
/// all within the thirty-two blocks round the player -- the posts under it
/// did, the roof did not -- and the Soft step, which asks the map everywhere,
/// drew the same roof's shadow on the same ground
/// (`what_layers_plants_and_caves_cast`, `slab_roof`). The lips the generator
/// lays along every slope and a bitten wall were the same air to the walk. The map has all of them: they are solid
/// geometry, drawn by the solid caster. So the walk hands a ray that meets
/// one to the map, as it does a model's cell -- rather than stopping it
/// (`STOPS_SUN`), which would cast a whole cell for a slab half a cell deep,
/// the thing `ASKS_THE_MAP` was written to avoid.
///
/// Liquids are not here: water lets the light through, and the map does not
/// draw it.
fn is_part_of_a_block(block: BlockId) -> bool {
    use primitive_shared::types::{collision_depth, is_cross, is_flat, is_liquid, is_partial, is_step};
    !is_liquid(block)
        && !is_cross(block)
        && !is_flat(block)
        && (is_partial(block) || primitive_shared::dig::is_part(block) || is_step(block) || collision_depth(block).is_some())
}

/// Where a ray toward the sun ended. See the module note.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SunRay {
    /// It entered a cell that casts.
    Blocked,
    /// It rose above everything in the volume that casts.
    OpenSky,
    /// It left through a side, or ran out of steps: the map decides.
    Unknown,
}

/// Cells along each side of the volume. **Must match `LAMP_SIDE` in
/// `shader.wgsl`** (`the_shader_walks_the_grid_this_file_fills`).
///
/// Sixty-four is a quarter of a megabyte a picture, filled in a few
/// milliseconds once every dozen blocks walked. The brightest fire reaches
/// fourteen cells, so a volume re-centred [`RECENTRE_AFTER`] from its middle
/// still holds every fire that lights anything within twenty blocks of the
/// eye, together with every block between it and what it lights.
pub const SIDE: usize = 64;

/// How far the eye walks from the middle of the volume, along any axis,
/// before it is taken again.
pub const RECENTRE_AFTER: i32 = 12;

/// Fires handed to the shader in a frame, nearest the eye first. **Must
/// match the array in `Lamps` in `shader.wgsl`.**
///
/// Sixteen, because the shader's loop over them is paid on every lit
/// fragment. A fire past the sixteenth still lights the world through the
/// flood fill; it only stops casting, and it is the furthest one.
pub const MAX_LAMPS: usize = 16;

/// How many of the fires round the player throw a shadow
/// (`ClientSettings::fire_shadows`).
///
/// **The one number in this whole mechanism a player can afford to move.**
/// Everything else here is fixed by what the shader and this file have to
/// agree about: the grid is [`SIDE`] cells because the shader says
/// `LAMP_SIDE`, a ray is [`MAX_STEPS`] long because it says `LAMP_STEPS`,
/// the volume is taken again after [`RECENTRE_AFTER`] blocks. Change any of
/// those and the CPU's copy of the walk and the GPU's stop being the same
/// walk. The *count* is different: it is `lamps.volume.w`, a number in a
/// uniform the shader's loop reads at run time, so it moves between one
/// frame and the next with no pipeline rebuilt and no texture rewritten --
/// which is what lets this row apply while the player is still looking at
/// it, the way `GraphicsState::set_msaa` does the hard way.
///
/// And it is the number that costs: the loop in `lamp_visibility` walks up
/// to [`MAX_STEPS`] cells per fire per lit fragment, times four at the Soft
/// step. A fire dropped from the list still lights the world exactly as it
/// did -- the flood fill is the server's and this setting cannot reach it --
/// it just stops putting pillars between itself and the floor.
///
/// **Off is not the same as turning shadows off**, and that is the point of
/// having the row: the sun keeps its map and its walk, and only the hearths
/// stop casting. It is also the one step that can take the whole shadowed
/// pipeline out of a *night* frame, where the sun is down and the fires were
/// the only reason to be in it (`renderer::render`, `lamps_lit`).
///
/// **What each step costs** (`renderer::lighting_tools::what_the_fires_shadows_cost`,
/// a camp of forty-nine hearths at midnight seen from among them, 1920x1080
/// with four samples on a GTX 1050 Ti -- a deliberately worst case):
///
/// ```text
///          fires    hard, ms   soft, ms
/// Off      0        2.131      2.033
/// One      1        4.201      8.563
/// Few      4        5.567     13.442
/// All      16       7.984     18.039
/// ```
///
/// Two things to read off it. The Soft edge is four rays, so the row costs
/// about four times as much there -- sixteen milliseconds between the ends,
/// more than a whole frame. And sixteen fires are under three times one
/// fire, not sixteen, because a fire that cannot beat one already seen is
/// never walked to.
///
/// Rejected: **a distance in blocks.** It reads like the shadow-distance row
/// above it and it would be a lie -- a fire's reach is its light level, at
/// most fourteen cells (`MAX_STEPS`), and every fire inside the volume is
/// already within twenty blocks of the eye. There is no distance left to
/// give away; there is only a number of hearths.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FireShadows {
    /// No hearth casts. The light map's even disc, which is what the game
    /// drew before `lamp_shadow` existed.
    Off,
    /// The nearest one only -- the fire the player is sitting at.
    One,
    /// The nearest four: a camp, rather than a village.
    Few,
    /// Every fire the volume holds, up to [`MAX_LAMPS`]. What the game did
    /// before this row, and therefore the default.
    #[default]
    All,
}

impl FireShadows {
    /// Every step, cheapest first -- the order the settings row walks, so
    /// that pressing *right* makes the picture better, as on every other row.
    pub const ALL: [FireShadows; 4] = [FireShadows::Off, FireShadows::One, FireShadows::Few, FireShadows::All];

    /// How many fires are handed to the shader.
    ///
    /// Four for `Few` rather than eight: four is a hearth, a kiln and the two
    /// torches of one camp, which is the scene this row exists for, and the
    /// shader's loop skips a fire that cannot beat one already seen -- so
    /// past the first few the count costs less than it looks.
    pub fn lamps(self) -> usize {
        match self {
            FireShadows::Off => 0,
            FireShadows::One => 1,
            FireShadows::Few => 4,
            FireShadows::All => MAX_LAMPS,
        }
    }

    /// Walked, not wrapped, for the reason `Setting::Lighting` gives.
    pub fn step(self, delta: i32) -> Self {
        let at = Self::ALL.iter().position(|step| *step == self).unwrap_or(3) as i32;
        Self::ALL[(at + delta).clamp(0, Self::ALL.len() as i32 - 1) as usize]
    }
}

/// The most cells one ray steps through. **Must match `LAMP_STEPS` in
/// `shader.wgsl`.** Fourteen cells of reach walked in three axes is at most
/// forty-two crossings -- and only on the exact diagonal, where the reach
/// runs out long before.
///
/// Built for tests only, with the walk it bounds: the game's walk is the
/// shader's, and this file's copy of it exists to be tested.
#[cfg(test)]
pub const MAX_STEPS: usize = 32;

/// **Whether a block is a wildfire's flame** -- a burning crown, a burning
/// tuft or turf, a burning trunk or wall -- rather than a fire somebody lit
/// and keeps: a hearth, a kiln, a torch.
///
/// A wildfire's flames still light the world through the flood fill; they
/// are only left out of the fires that throw a shadow. "fps 90 → 60 → 45 →
/// 20 and back": a wood alight is hundreds of burning cells inside the
/// volume (a crown alone is eighty), so every frame of it filled all
/// [`MAX_LAMPS`] slots, and the shader marched sixteen rays -- four each at
/// the Soft step -- through every lit fragment on the screen, the cost
/// [`FireShadows`] tabulates for a worst-case camp, for as long as the wood
/// burned. Measured on the `night` world, a GTX 1050 Ti, 1600x900, standing
/// over four lightning strikes in a dry wood: the GPU's frame went from 5.8
/// to 10.3 ms as the fire spread, the solid and cut-out passes carrying all
/// of it (78-89 fps); with the flames left out the same fire holds it at
/// 6.0-6.5 ms (125-137 fps). And nothing was bought by it: a blaze lights from every side at
/// once, and the pillar-shadows of one flame are washed out by the next.
///
/// Rejected: **casting only the nearest few once the volume is crowded.**
/// Which fires are nearest changes with every cell that catches or goes out,
/// so the shadows would jump from one flame to another across the floor
/// several times a second -- a flicker paid for at full price. And a hearth
/// in a burning village would lose its shadow to a burning roof beside it.
pub fn is_wildfire_flame(block: BlockId) -> bool {
    use primitive_shared::types::{
        block_kind, BLOCK_BURNING_GRASS, BLOCK_BURNING_LEAVES, BLOCK_BURNING_LOG, BLOCK_BURNING_PLANKS,
    };
    matches!(
        block_kind(block),
        BLOCK_BURNING_LEAVES | BLOCK_BURNING_GRASS | BLOCK_BURNING_LOG | BLOCK_BURNING_PLANKS
    )
}

/// One fire: the cell it is in and the level it gives out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lamp {
    pub cell: [i32; 3],
    pub level: u8,
}

/// The blocks round the player, as the shader's walk sees them.
#[derive(Debug, Clone, PartialEq)]
pub struct Volume {
    /// The world cell at the volume's lowest corner.
    pub min: [i32; 3],
    /// One byte a cell, x fastest, then y, then z -- the order
    /// `Queue::write_texture` reads a 3D texture in: [`STOPS_ALL`],
    /// [`STOPS_SUN`] or 0.
    pub cells: Vec<u8>,
    /// Every fire inside it.
    pub lamps: Vec<Lamp>,
    /// The highest row, counted from the corner, with anything in it that
    /// casts; -1 for an empty volume. A ray toward the sun above it is in the
    /// open, and stops walking there.
    pub top: i32,
    /// One byte a column, x fastest, then z: the row over the highest cell in
    /// it that casts, counted from the corner; nought for an empty column.
    /// What lets the sun's walk pass a column it is above without looking at
    /// a cell of it (`sun_ray`).
    pub heights: Vec<u8>,
    /// The same, the other way round: one over the *lowest* cell in the
    /// column that casts, nought for an empty column.
    ///
    /// **What keeps the walk out of the air under a crown.** The walk goes
    /// up a column from the fragment to that column's height, a cell at a
    /// time; under an oak that is twenty cells of empty air looked up one
    /// by one before the first leaf is reached, on every sunlit pixel of
    /// the ground in a wood. With the floor of the column as well, the
    /// walk starts at the lowest thing there is in it and the air costs
    /// nothing. It answers exactly what it answered before -- the cells
    /// skipped are cells the gather saw were empty.
    pub lows: Vec<u8>,
}

/// `Lamps` in `shader.wgsl`, byte for byte.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct LampUniform {
    /// xyz: the volume's lowest corner, relative to the render origin;
    /// w: how many of `lamps` are filled.
    pub volume: [f32; 4],
    /// x: 1 when a volume has been written at all -- nought, and a ray toward
    /// the sun has nothing to walk and asks the map; y: the row over
    /// [`Volume::top`], counted from the corner.
    pub grid: [f32; 4],
    /// xyz: the middle of the fire's cell, relative to the render origin;
    /// w: its level.
    pub lamps: [[f32; 4]; MAX_LAMPS],
    /// The sun's near picture (`shadow::NearPlan::uniform`), all nought when
    /// there is none. Here rather than in the globals because only the
    /// shadowed entry points read it, and last so a shader from before it
    /// (`SHADOW_MAP_WGSL`) still finds the fires where they were.
    pub near: [[f32; 4]; 2],
}

/// The volume's corner for an eye at `eye`: the eye in its middle cell.
pub fn corner_for(eye: glam::DVec3) -> [i32; 3] {
    let half = (SIDE / 2) as i32;
    [eye.x.floor() as i32 - half, eye.y.floor() as i32 - half, eye.z.floor() as i32 - half]
}

/// Where the volume should be taken, if it has to be taken at all: when there
/// is none, when something it covers changed (`stale`), or when the eye has
/// walked [`RECENTRE_AFTER`] from its middle along any axis.
pub fn needs_new(current: Option<[i32; 3]>, stale: bool, eye: glam::DVec3) -> Option<[i32; 3]> {
    let wanted = corner_for(eye);
    match current {
        Some(min) if !stale && (0..3).all(|axis| (wanted[axis] - min[axis]).abs() <= RECENTRE_AFTER) => None,
        _ => Some(wanted),
    }
}

impl Volume {
    /// Reads the blocks of the volume whose lowest corner is `min`.
    ///
    /// `column(x, z, y0, out)` fills `out` with the blocks of the column at
    /// world `(x, z)` from height `y0` up -- air where nothing is loaded. A
    /// column at a time because that is how the chunk manager answers
    /// cheaply: finding the chunk once and reading [`SIDE`] cells of it,
    /// rather than hashing a chunk position for each of a quarter of a
    /// million cells (see `ChunkManager::column`).
    ///
    /// With the plants at their default: the tests and the tools, which have
    /// no settings. The game asks [`gather_for`](Self::gather_for).
    #[cfg(test)]
    pub fn gather(min: [i32; 3], column: impl FnMut(i32, i32, i32, &mut [BlockId])) -> Self {
        Self::gather_for(min, PlantShadows::default(), column)
    }

    /// [`gather`](Self::gather), with the plants cast the way `plants` says.
    ///
    /// **A wildfire's flames light but do not cast** (`is_wildfire_flame`).
    pub fn gather_for(min: [i32; 3], plants: PlantShadows, mut column: impl FnMut(i32, i32, i32, &mut [BlockId])) -> Self {
        let mut cells = vec![0u8; SIDE * SIDE * SIDE];
        let mut lamps = Vec::new();
        let mut top = -1i32;
        let mut heights = vec![0u8; SIDE * SIDE];
        let mut lows = vec![0u8; SIDE * SIDE];
        let mut blocks = vec![BLOCK_AIR; SIDE];
        for z in 0..SIDE {
            for x in 0..SIDE {
                let (gx, gz) = (min[0] + x as i32, min[2] + z as i32);
                column(gx, gz, min[1], &mut blocks);
                for (y, &block) in blocks.iter().enumerate() {
                    let stops = stopping(block, plants);
                    if stops != 0 {
                        cells[x + SIDE * (y + SIDE * z)] = stops;
                        top = top.max(y as i32);
                        heights[x + SIDE * z] = (y + 1) as u8;
                        if lows[x + SIDE * z] == 0 {
                            lows[x + SIDE * z] = (y + 1) as u8;
                        }
                    }
                    let level = light_emission(block);
                    if level > 0 && !is_wildfire_flame(block) {
                        lamps.push(Lamp { cell: [gx, min[1] + y as i32, gz], level });
                    }
                }
            }
        }
        Self { min, cells, lamps, top, heights, lows }
    }

    /// The uniform for a frame: the fires nearest `eye` that `fires` asks
    /// for, and where they and the volume are relative to `render_origin`.
    ///
    /// The render origin is a whole number of blocks, so every coordinate
    /// here is a small whole number (and a half) exactly, however far out the
    /// world is -- the subtraction is done in `f64` before anything is
    /// narrowed.
    ///
    /// **`grid` is written whatever the count is**, including at
    /// [`FireShadows::Off`]: it is the sun's flag, not the fires'. The Hard
    /// step walks this same volume toward the sun (see the module note), and
    /// a player who turned the hearths' shadows off and lost every block edge
    /// the sun draws within twenty blocks of them would rightly call that a
    /// bug in the shadows row rather than a setting.
    pub fn uniform(&self, eye: Vec3, render_origin: Vec3, fires: FireShadows) -> LampUniform {
        let origin = render_origin.as_dvec3();
        let relative = |cell: [i32; 3], half: f64| {
            [
                (f64::from(cell[0]) + half - origin.x) as f32,
                (f64::from(cell[1]) + half - origin.y) as f32,
                (f64::from(cell[2]) + half - origin.z) as f32,
            ]
        };
        let mut nearest: Vec<&Lamp> = self.lamps.iter().collect();
        let apart = |lamp: &Lamp| {
            let centre = Vec3::new(lamp.cell[0] as f32, lamp.cell[1] as f32, lamp.cell[2] as f32) + 0.5;
            centre.distance_squared(eye)
        };
        nearest.sort_by(|a, b| apart(a).total_cmp(&apart(b)));
        nearest.truncate(fires.lamps());
        let mut uniform = LampUniform::zeroed();
        let corner = relative(self.min, 0.0);
        uniform.volume = [corner[0], corner[1], corner[2], nearest.len() as f32];
        uniform.grid = [1.0, (self.top + 1) as f32, 0.0, 0.0];
        for (slot, lamp) in uniform.lamps.iter_mut().zip(nearest) {
            let centre = relative(lamp.cell, 0.5);
            *slot = [centre[0], centre[1], centre[2], f32::from(lamp.level)];
        }
        uniform
    }

    /// Whether the cell at `cell`, counted from the volume's corner, stops
    /// the light. Outside the volume nothing does.
    #[cfg(test)]
    fn stops(&self, cell: [i32; 3]) -> bool {
        let side = SIDE as i32;
        if cell.iter().any(|&c| c < 0 || c >= side) {
            return false;
        }
        let [x, y, z] = cell.map(|c| c as usize);
        self.cells[x + SIDE * (y + SIDE * z)] == STOPS_ALL
    }

    /// Where a ray from `from` (counted from the corner) toward the sun ends.
    /// **`sun_ray` in `shader.wgsl` is this, line for line.** A walk over
    /// columns rather than cells -- see the shader for the measurement that
    /// made it one: over each column the ray crosses it looks at the rows it
    /// passes through below that column's [`heights`](Self::heights), and it
    /// ends when something casts, when it is above [`top`](Self::top), or when
    /// it cannot tell.
    #[cfg(test)]
    pub fn sun_ray(&self, from: Vec3, toward_sun: Vec3) -> SunRay {
        let side = SIDE as i32;
        let origin = from.floor().as_ivec3().to_array();
        if origin.iter().any(|&c| c < 0 || c >= side) {
            return SunRay::Unknown;
        }
        let dir = toward_sun;
        if dir.y <= 0.0 {
            return SunRay::Unknown;
        }
        let index = |c: [i32; 3]| c[0] as usize + SIDE * (c[1] as usize + SIDE * c[2] as usize);
        // Standing in a model's cell -- the grass under a table, the shelf
        // under a bench's top -- the model is the thing in the way, and only
        // the map has its shape. See `ASKS_THE_MAP`.
        if self.cells[index(origin)] == ASKS_THE_MAP {
            return SunRay::Unknown;
        }
        let from_caster = self.cells[index(origin)] != 0;
        let mut column = [origin[0], origin[2]];
        let flat = [dir.x, dir.z];
        let stride = flat.map(|d| if d > 0.0 { 1 } else if d < 0.0 { -1 } else { 0 });
        let inverse = flat.map(|d| 1.0 / d.abs().max(1e-6));
        let start = [from.x, from.z];
        let mut t_max = [0.0f32; 2];
        for axis in 0..2 {
            let base = column[axis] as f32;
            let boundary = if flat[axis] > 0.0 { base + 1.0 - start[axis] } else { start[axis] - base };
            t_max[axis] = boundary * inverse[axis];
        }
        let mut t_enter = 0.0f32;
        for _ in 0..MAX_SUN_COLUMNS {
            let t_exit = t_max[0].min(t_max[1]);
            let y_enter = (from.y + dir.y * t_enter).floor() as i32;
            if y_enter > self.top {
                return SunRay::OpenSky;
            }
            let y_exit = (from.y + dir.y * t_exit).floor() as i32;
            let own_column = column == [origin[0], origin[2]];
            let height = i32::from(self.heights[column[0] as usize + SIDE * column[1] as usize]);
            let low = i32::from(self.lows[column[0] as usize + SIDE * column[1] as usize]) - 1;
            let last = y_exit.min(height - 1).min(side - 1);
            // From the lowest thing in the column, not from where the ray
            // came in: see `lows` for the twenty cells of air under a crown
            // this skips.
            for y in y_enter.max(0).max(low)..=last {
                if own_column && y == origin[1] {
                    continue;
                }
                // Wood does not shade the wood it grows from: see `sun_ray` in
                // the shader for the trunk that was dark on its sunny side.
                let stops = self.cells[index([column[0], y, column[1]])];
                if stops == ASKS_THE_MAP {
                    return SunRay::Unknown;
                }
                if stops != 0 && !(from_caster && stops != STOPS_ALL && own_column) {
                    return SunRay::Blocked;
                }
            }
            if y_exit > self.top {
                return SunRay::OpenSky;
            }
            let axis = if t_max[0] < t_max[1] { 0 } else { 1 };
            column[axis] += stride[axis];
            t_max[axis] += inverse[axis];
            t_enter = t_exit;
            if column.iter().any(|&c| c < 0 || c >= side) {
                return SunRay::Unknown;
            }
        }
        SunRay::Unknown
    }

    /// Where a Soft ray aims at the fire whose middle is `flame`: `off` from
    /// it, or the middle itself when that lands in a cell that stops light.
    /// **`flame_aim` in `shader.wgsl` is this, line for line**; see it for the
    /// floor that lost half of every hearth's light.
    #[cfg(test)]
    pub fn flame_aim(&self, flame: Vec3, off: Vec3) -> Vec3 {
        let aim = flame + off;
        if self.stops(aim.floor().as_ivec3().to_array()) {
            flame
        } else {
            aim
        }
    }

    /// Whether a straight line from `from` to `to` -- both counted in blocks
    /// from the volume's corner -- reaches the cell `to` is in without
    /// entering a cell that stops the light.
    ///
    /// **`lamp_ray_clear` in `shader.wgsl` is this, line for line**, and the
    /// tests of this file are the tests of that. A grid walk (Amanatides and
    /// Woo): step into whichever neighbouring cell the line reaches first,
    /// until the fire's own cell. Neither end is tested -- the fire's cell is
    /// allowed to be opaque (glowstone is) and the start is the air in front
    /// of the face being lit.
    ///
    /// **Ties go to x, then y**, the order the shader's comparisons take. A
    /// line through the exact corner of two blocks meeting at an edge
    /// therefore slips between them if the cell the tie picks is air, which is
    /// a crack a pixel wide on a line nobody stands on.
    ///
    /// **Built for tests only**: the game walks in the shader, and a copy the
    /// game never called would be dead code clippy rightly complains of.
    #[cfg(test)]
    pub fn ray_is_clear(&self, from: Vec3, to: Vec3) -> bool {
        let dir = to - from;
        let mut cell = from.floor().as_ivec3().to_array();
        let end = to.floor().as_ivec3().to_array();
        let stride = [dir.x, dir.y, dir.z].map(|d| if d > 0.0 { 1 } else if d < 0.0 { -1 } else { 0 });
        let inverse = [dir.x, dir.y, dir.z].map(|d| 1.0 / d.abs().max(1e-6));
        let start = from.to_array();
        let mut t_max = [0.0f32; 3];
        for axis in 0..3 {
            let base = cell[axis] as f32;
            let boundary = if dir[axis] > 0.0 { base + 1.0 - start[axis] } else { start[axis] - base };
            t_max[axis] = boundary * inverse[axis];
        }
        for _ in 0..MAX_STEPS {
            if cell == end {
                return true;
            }
            let axis = if t_max[0] < t_max[1] && t_max[0] < t_max[2] {
                0
            } else if t_max[1] < t_max[2] {
                1
            } else {
                2
            };
            // Past the far end without landing in its cell -- only a line
            // ending on a cell's very face can do that, and it has arrived.
            if t_max[axis] > 1.0 {
                return true;
            }
            cell[axis] += stride[axis];
            t_max[axis] += inverse[axis];
            if cell == end {
                return true;
            }
            if self.stops(cell) {
                return false;
            }
        }
        true
    }

    /// Whether a face looking along `normal`, lit at `at` (the point
    /// `LAMP_LIFT` in front of it, as the shader is handed it), can see the
    /// point `aim` of the fire whose middle is `flame` at all: `aim` on the
    /// side of the face's plane the face looks out on, or the face lying on
    /// the fire's own cell. **`lamp_faces` in `shader.wgsl` is this, line for
    /// line**, and says why the walk ([`ray_is_clear`](Self::ray_is_clear))
    /// cannot answer it alone. A `normal` of nought is a face with no side.
    #[cfg(test)]
    pub fn faces(at: Vec3, normal: Vec3, flame: Vec3, aim: Vec3) -> bool {
        let face = at - normal * LAMP_LIFT;
        let cell = flame.floor() + 0.5;
        if (face - cell).abs().cmple(Vec3::splat(0.5 + LAMP_FACE_SLACK)).all() {
            return true;
        }
        normal.dot(aim - face) > -LAMP_FACE_SLACK
    }
}

/// How far in front of its face the shader looks for fires from
/// (`LAMP_LIFT` in `shader.wgsl`).
#[cfg(test)]
pub const LAMP_LIFT: f32 = 0.05;

/// How far behind a face's plane a fire may be and still be faced
/// (`LAMP_FACE_SLACK` in `shader.wgsl`, and `lamp_faces` says why).
#[cfg(test)]
pub const LAMP_FACE_SLACK: f32 = 0.01;

#[cfg(test)]
#[path = "lamp_shadow_tests.rs"]
mod tests;
