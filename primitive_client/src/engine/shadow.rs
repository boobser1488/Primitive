//! The sun's shadows: one depth picture of the world taken from the sun,
//! laid over the ground around the player.
//!
//! **Off unless the player asks** (`ClientSettings::shadows`), and off
//! means off: no pass, no texture, no extra instruction in any shader
//! the frame runs. The terrain shader has separate *shadowed* entry
//! points (`vs_main_shadowed`, `fs_solid_shadowed`, `fs_cutout_shadowed`)
//! and the game switches pipelines rather than testing a flag per pixel,
//! so a player who never opens the setting runs byte for byte the
//! pipelines that ran before it existed. A uniform branch around the
//! lookup was the other way to write it and was turned down for that
//! reason alone: "costs nothing when off" is then a measurement that has
//! to be repeated on every GPU, where two pipelines make it a fact.
//!
//! ## How it works
//!
//! While the sun is up, the terrain around the player is drawn into a
//! depth texture through an orthographic camera looking along the
//! sunlight ([`LightView`]). The terrain pass then projects every
//! fragment into that picture and asks whether something nearer the sun
//! is in the way. What a "yes" takes away is **only the direct beam**:
//! the half-Lambert term goes down to a floor, and the sky fill, the
//! torches and the ambient floor are untouched. So a torch still lights a
//! shaded wall, and a cave -- which has no sky light for the beam to be a
//! share of -- looks the way it always did.
//!
//! **The picture is not taken every frame.** It is a picture of the world
//! in world coordinates, and most frames change nothing in it; which
//! frames do is [`ShadowCache`]'s decision.
//!
//! ## What it would otherwise get wrong
//!
//! * **Crawling edges.** An orthographic box that follows the camera
//!   smoothly moves its texel grid under the world every frame, and every
//!   shadow edge crawls one texel back and forth as the player walks.
//!   The box is moved in whole texels instead, in `f64`, so a still block
//!   lands on the same texel whatever the camera does, including across
//!   a jump of the render origin.
//! * **Shimmer under a moving sun** -- the same crawl, from the other
//!   thing that moves the grid. The camera looks along the beam, so the
//!   picture turns with the sun, and a grid that turns cannot be held
//!   still by snapping. The sun the shadows are drawn from moves in
//!   steps ([`SUN_STEP`]) and turns about the picture's own centre, so
//!   between two steps nothing moves at all and a step moves the grid
//!   under the player by a fraction of a texel.
//! * **Acne.** A surface compared against its own depth shadows itself
//!   in a moiré. Solid casters are drawn **back faces only** (front-face
//!   culled): a face turned toward the sun is then compared against the
//!   far side of whatever it belongs to, a block's thickness away, and
//!   the only faces that can meet their own depth are the ones turned
//!   away from the sun -- which the lighting has already put on the floor
//!   and which a shadow therefore cannot darken. A small offset along the
//!   receiver's normal covers what is left at the foot of a wall.
//! * **Light through a canopy.** A crown of leaves is not a solid, and
//!   back faces alone left only its underside casting. See
//!   [`LEAF_CASTER_CULL`].
//! * **The sun at the horizon.** Shadows grow as `1 / tan(elevation)`;
//!   at two degrees a fence post's is thirty blocks long and its texels
//!   are smeared along it. Strength fades in over the first eleven
//!   degrees of the day ([`strength`]), the pass is skipped entirely
//!   while it is zero -- all night, and under a closed storm deck -- and
//!   the lookup is skipped for faces the beam does not reach.
//!
//! ## Rejected
//!
//! * **Cascaded shadow maps** (three or four maps nested by distance).
//!   The standard answer for a sharp shadow at the feet and a shadow on a
//!   far hill in one frame, and it is three or four extra passes over the
//!   terrain on a renderer whose own measurements say the terrain pass is
//!   vertex-bound (see `renderer::solid_ranges_facing`). One map around
//!   the player is what "simple shadows" asked for; past its radius the
//!   baked sky light already darkens what is under a canopy or overhang.
//! * **Marching rays through the voxel grid** toward the sun. Exact, no
//!   acne, no resolution -- and a per-pixel loop through a 3D texture of
//!   the loaded world that the renderer does not have, re-uploaded on
//!   every block change, in a fragment shader the phone already finds
//!   dear (see `mottled_shade`).
//! * **Baking sun occlusion into the light map** on the CPU. Free to
//!   draw, but the sun moves: every chunk re-lit several times an hour,
//!   through the streaming budget that exists to keep chunk work off the
//!   frame.

use glam::{DMat4, DVec3, Mat4, Vec3};

/// The depth texture's format -- the frame's own, which every backend
/// this game runs on renders and compares.
pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// What the sun's pictures and their spares -- main and near -- are made
/// for: drawn into and read. **And copied out, in tests only**, so that a
/// spare taken in strips can be held texel for texel against the picture
/// taken whole (`the_next_step_taken_in_strips_is_the_picture_taken_whole`,
/// `the_next_step_s_near_picture_taken_in_strips_is_the_one_taken_whole`); the
/// game's texture carries no usage it has no use for.
const PICTURE_USAGE: wgpu::TextureUsages = if cfg!(test) {
    wgpu::TextureUsages::RENDER_ATTACHMENT.union(wgpu::TextureUsages::TEXTURE_BINDING).union(wgpu::TextureUsages::COPY_SRC)
} else {
    wgpu::TextureUsages::RENDER_ATTACHMENT.union(wgpu::TextureUsages::TEXTURE_BINDING)
};

/// Which shadows the player asked for (`ClientSettings::shadows`): none,
/// hard-edged, or softened.
///
/// **One row for the sun's shadows and the fire's** (`engine::lamp_shadow`).
/// The player asked for one look -- a lamp in a dark room throwing hard
/// shadows -- and two rows free to disagree would be a camp at dusk with a
/// hard shadow from its fire beside a soft one from the sun. What the step
/// changes is the edge of both: Hard takes the sun's map in one filtered
/// lookup and walks one ray to a fire; Soft takes the taps `sunlit_share` has
/// always taken and walks four rays to four points of the flame.
///
/// **Hard is the cheaper step**, the opposite of what the words suggest in
/// most games' menus: here the soft edge is the extra work.
///
/// Carried to the shader as `shadow_bias.w`, one for Hard and nought for
/// Soft -- that way round so every offscreen tool that fills the globals
/// itself, and so leaves the spare slot at nought, keeps drawing the soft
/// shadows its measurements were taken of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Off,
    Hard,
    Soft,
}

impl Mode {
    pub const ALL: [Mode; 3] = [Mode::Off, Mode::Hard, Mode::Soft];

    pub fn is_on(self) -> bool {
        self != Mode::Off
    }

    /// The step `delta` along, **round rather than walked to an end**: the
    /// settings row is one wide switch (`Setting::is_toggle`), and a switch
    /// that stopped answering at its last value would read as broken.
    pub fn step(self, delta: i32) -> Self {
        let at = Self::ALL.iter().position(|mode| *mode == self).unwrap_or(0) as i32;
        Self::ALL[(at + delta).rem_euclid(Self::ALL.len() as i32) as usize]
    }
}

/// **A file written while shadows were a switch still opens as it was.**
/// `shadows = true` meant the only shadows there were, which are Soft's; read
/// as a string that is not there it would have been a parse error, and
/// `ClientSettings::parse` answers a parse error with every setting in the
/// file back at its default.
impl<'de> serde::Deserialize<'de> for Mode {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(serde::Deserialize)]
        #[serde(untagged)]
        enum Written {
            Switch(bool),
            Named(String),
        }
        Ok(match Written::deserialize(deserializer)? {
            Written::Switch(false) => Mode::Off,
            Written::Switch(true) => Mode::Soft,
            Written::Named(name) => match name.as_str() {
                "hard" => Mode::Hard,
                "soft" => Mode::Soft,
                _ => Mode::Off,
            },
        })
    }
}

/// Which plants throw the sun's shadow (`ClientSettings::plant_shadows`).
///
/// * **Off**: none -- not a tuft, not a crown. A wood is lit like a meadow,
///   which is the cheapest pass there is and the look of the game before it
///   had shadows under trees.
/// * **Trees** (the default, and what the game did before the row existed):
///   the crowns cast (`ShadowPass::cast_leaves`); grass, flowers, ferns,
///   crops and bushes drawn as sprites do not.
/// * **All**: the sprites as well, through their own caster
///   ([`ShadowMap::plant_caster`]).
///
/// **Why sprites were left out, and still are by default**: they are the
/// densest geometry in the world, a tuft's shadow is a few texels of speckle
/// that crawls as the sun steps, and in open country they would roughly
/// double the pass (`ShadowPass::draw`, "What is left out"). A choice a player
/// makes for a field of wheat with a long evening shadow, not a price every
/// player pays.
///
/// Rejected: **a switch for the sprites alone.** Turning the crowns off is the
/// one thing a player on a weak card asks of this row that nothing else gives
/// them -- a forest is where the pass is dearest (`LEAF_CASTER_CULL`) -- and a
/// second row for it would be two rows about one question.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlantShadows {
    Off,
    #[default]
    Trees,
    All,
}

impl PlantShadows {
    pub const ALL: [PlantShadows; 3] = [PlantShadows::Off, PlantShadows::Trees, PlantShadows::All];

    /// Whether leaves go into the picture -- and into the Hard step's walk,
    /// which the caller of `lamp_shadow::Volume::gather` answers.
    pub fn crowns_cast(self) -> bool {
        self != PlantShadows::Off
    }

    /// Whether the sprites -- tufts, flowers, ferns, crops -- go in.
    pub fn sprites_cast(self) -> bool {
        self == PlantShadows::All
    }

    /// Walked, not wrapped, for the reason `Setting::Lighting` gives.
    pub fn step(self, delta: i32) -> Self {
        let at = Self::ALL.iter().position(|p| *p == self).unwrap_or(1) as i32;
        Self::ALL[(at + delta).clamp(0, Self::ALL.len() as i32 - 1) as usize]
    }
}

/// Texels along each side of the shadow map.
///
/// **Smaller on a phone**, where the texture is a quarter of the memory
/// and a quarter of the fill: 1024 over a 64-block radius and its margin
/// is a seventh of a block a texel, against 2048 over 96 on a desktop,
/// which is a tenth. Both are finer than a texture's pixel is at arm's
/// length, which is the scale the eye judges a shadow's edge against.
pub const RESOLUTION: u32 = if cfg!(target_os = "android") { 1024 } else { 2048 };

/// How far from the eye shadows reach, in blocks.
///
/// Ninety-six on a desktop: six chunks, past the place a player is doing
/// anything in and inside the fog of any render distance above eight.
/// Beyond it shadows fade out over the last seventh (`FADE_FROM`) rather
/// than ending on a line.
pub const RADIUS: f32 = if cfg!(target_os = "android") { 64.0 } else { 96.0 };

/// How far past [`RADIUS`] the picture reaches on every side of its own
/// centre, in blocks: the room the camera has to walk in before the
/// picture has to be taken again.
///
/// **The picture lags the camera on purpose.** A box that followed the eye
/// moved a texel on nearly every frame of walking, and each of those frames
/// drew the whole world from the sun again, although nothing in the
/// picture had changed but where its edge lay. With half a chunk of slack
/// a walking player retakes it about once in two seconds; the price is
/// texels an eleventh coarser -- a block in 9.8 against 10.7 on a desktop
/// -- which is less than the filtered edge is wide.
pub const MARGIN: f32 = 8.0;

/// The height of the world, which is as far above a receiver as a
/// caster can be.
const WORLD_TOP: f64 = primitive_shared::types::CHUNK_SIZE_Y as f64;

/// The band of sun elevation -- as the sine, which is what
/// `-sun_direction.y` is -- over which shadows arrive in the morning and
/// leave in the evening. Two and a third degrees to eleven and a half.
///
/// Below the bottom of it the shadow of a two-block player is fifty
/// blocks long, is mostly off the map, and would be drawn from texels
/// stretched twenty-five times along it; that is a picture of the
/// filtering, not of a shadow.
const RISE: (f32, f32) = (0.04, 0.20);

/// Where the fade toward the edge of the map begins, as a share of the
/// radius.
const FADE_FROM: f32 = 6.0 / 7.0;

/// How far a receiver's lookup point is pushed out along its own face
/// normal, in texels.
///
/// **The fix for the foot of a wall.** Ground touching the shaded side
/// of a block sits exactly where that side's back face ends, so its own
/// depth and the stored one agree to the last bit and the comparison is
/// a coin toss -- a speckled seam along every wall. Pushed one and a half
/// texels up off the ground, the point looks past the wall's foot into
/// the wall, which is nearer the sun, and the answer is the right one.
const NORMAL_OFFSET_TEXELS: f32 = 1.5;

/// Taken off a receiver's depth before the comparison, in blocks.
///
/// Small, because the back-face casters already keep a lit face a
/// block's thickness from anything it can be compared against; this is
/// for the float arithmetic and nothing else. Large biases are what
/// lift a shadow off its caster ("peter-panning"), which on a world of
/// one-block steps reads as every step floating.
const DEPTH_BIAS_BLOCKS: f64 = 0.02;

/// How far apart the four filtered lookups are, in texels: sharper at
/// noon, softer when the sun is low and a real shadow's edge has a long
/// way to blur over.
///
/// **A fifth of a texel at noon, where it was six tenths.** The spread was
/// there to hide the grid's staircase, and the staircase is gone from every
/// edge a block has along x or z (`LightView::around`). What was left was
/// the blur itself, and at 13:24 a one-block step's shadow is 0.38 of a
/// block -- under four texels -- so a filter that spread it over 0.20 of a
/// block from dark to lit (`what_a_step_casts_and_a_pale_wall_is_lit`,
/// `corner`) never let the shadow reach its own darkness: the floor beside
/// the wall came down to 0.62 of lit where the shadow is 0.57, and read as
/// a smudge. With the lookups together the edge goes over 0.08 of a block
/// and reaches 0.57. A fifth keeps a little of the spread for the edges
/// still diagonal -- an upright's, a crown's -- at a cost of a few
/// hundredths of a block of edge.
const SOFTNESS_TEXELS: (f32, f32) = (0.2, 1.4);

/// How far the sun turns between two pictures of its shadows: a tenth of a
/// degree, in radians, about the axis its path turns on.
///
/// **This is the shimmer.** The sun's camera looks along the beam, so as
/// the sun moves the picture turns, and snapping the box to whole texels
/// -- which holds a still block on its texel while the camera *walks* --
/// holds nothing while the camera *turns*. It was worse than that: the
/// snapping anchored the grid at the world's zero, and a grid turning about
/// a point a kilometre away slides under the player a kilometre's lever arm
/// at a time. At the default 900-second day that is seven blocks a second,
/// more than a texel every frame, so every shadow edge and every hole in a
/// canopy's shadow was rasterised afresh at a new sub-texel phase sixty
/// times a second, and boiled -- in the offscreen measurement
/// (`what_the_shadows_do_between_frames`) as tens of thousands of pixels a
/// frame changing under a camera that had not moved.
///
/// So the sun the shadows are drawn from moves in steps. Between two steps
/// nothing turns and the snapping holds exactly; a step turns the grid
/// about the picture's own centre ([`ShadowCache::plan`]), which is never
/// more than [`MARGIN`] from the player, and so moves a point twenty blocks
/// away by a third of a texel rather than by whatever a kilometre makes of
/// it. A shadow ten blocks long moves 0.017 of a block per step -- a sixth
/// of a texel, inside the filtered edge. At the default day that is a new
/// picture every quarter of a second.
///
/// Only the shadow's direction is stepped. The lighting reads the true sun,
/// and a tenth of a degree between the two is not visible in a lambert
/// term or anywhere else.
const SUN_STEP: f64 = 0.1 * std::f64::consts::PI / 180.0;

/// How much further than half a step the sun must have gone before the
/// next step is taken, as a share of a step.
///
/// A sun sitting on the line between two steps would otherwise round to
/// one on this frame and the other on the next -- the `f32` direction is
/// renormalised every frame and differs in its last bits -- and the
/// picture would be retaken on every frame and flick between the two.
/// The sun only ever goes one way, so the give costs a quarter-step's
/// delay and nothing else.
const SUN_STEP_GIVE: f64 = 0.25;

/// Units of the beam's tilt out of its plane, per unit: the tilt is part of
/// a step's key, and it is held as an integer for the reason
/// [`SunKey`] gives. `Sky` keeps the tilt constant, so this decides
/// nothing but the key.
const TILT_UNITS: f64 = 4096.0;

/// How often the picture is retaken while something that moves stands in
/// the world, in seconds.
///
/// **Thirty times a second.** The animals and the falling blocks cast
/// shadows and move on every frame, and the only way to move a shadow in a
/// depth picture is to take the picture again. At thirty the shadow of a
/// running boar trails it by at most a fifteenth of a block, and at sixty
/// frames a second and above that is the pass saved on every other frame
/// or better. Rejected: a second, smaller map for the moving casters
/// alone, which doubles the lookups of every receiver on every frame to
/// save a pass on some; and keeping a copy of the terrain's picture to
/// draw the animals over, which is sixteen megabytes copied a frame to
/// avoid drawing them.
///
/// **On the clock's thirtieths, not a thirtieth after the last picture.**
/// The first version compared the time since the last picture with this,
/// and at sixty frames a second two frames are a thirtieth to the last bit
/// -- so a frame that came in a hair early waited for a third, and a herd's
/// shadow stepped at thirty and twenty a second by turns: 45 pictures in two
/// seconds where there should be 60, which is how the test found it.
/// Retaking the picture on the first frame of each thirtieth of the clock
/// keeps thirty a second on average at any frame rate, and above sixty
/// frames a second it is never taken on two frames running.
const MOVING_CASTERS_EVERY: f64 = 1.0 / 30.0;

/// Which faces of the leaves are drawn into the depth picture: **the ones
/// looking at the sun**, and not the ones looking away.
///
/// **The leak through a canopy.** Solid casters are drawn back faces only
/// (see the module note on acne), and so were the leaves; but a crown is
/// not a solid. The mesher draws the plane two leaf cells share once, as
/// the lower cell's *top* face (`mesh::face_visible`), so while the sun is
/// up every plane inside a crown looks at the sun and was culled. A crown
/// five leaves deep cast the one lace of its underside -- a quarter of it
/// holes -- and the ground under an oak at noon was dappled like the
/// ground under a single leaf.
/// `a_canopy_casts_every_layer_of_itself_and_not_only_its_underside`
/// counts the planes on the line of the sun, and with back faces only it
/// was one of six.
///
/// The cure was to draw **all** of them, and half of that was waste: a
/// depth picture wants the nearest surface to the sun, and a face turned
/// away from the sun is by construction behind the face of the same cell
/// that is turned toward it. Measured on the forest of
/// `where_the_shadows_spend_the_frame` at 1920x1080, the crowns were 1.39
/// ms of a 2.42 ms pass at the golden hour -- more than half of it, on
/// geometry drawn from both sides through an alpha test, which is the one
/// pipeline in the pass with a fragment stage at all. Front faces only
/// keeps every plane the old rule kept (they all look at the sun, which is
/// the whole point of the note above) and drops the ones that could never
/// have won the depth test.
///
/// A face drawn toward the sun is also a receiver, and compared against
/// its own depth it would shade itself; so the shader draws such a face
/// [`LEAF_PUSH_BLOCKS`] behind itself (`vs_shadow_cutout`) -- which is now
/// every face this pipeline draws.
pub const LEAF_CASTER_CULL: Option<wgpu::Face> = Some(wgpu::Face::Back);

/// Which faces of the animals, the falling blocks and a dropped model are
/// drawn into the picture: **all of them**, as the leaves were.
///
/// **Their own pipeline, and the reason is thickness.** A limb is a
/// quarter of a block through, and the push that keeps a lit face from
/// shading itself is three quarters of one ([`LEAF_PUSH_BLOCKS`]): drawn
/// front faces only, a sheep's leg would write its depth further from the
/// sun than the leg's own far side, and the leg would stop casting. A leaf
/// cell is a whole block and does not have that problem. So the saving
/// above is taken on the geometry it is safe on, and a figure keeps the
/// rule it had.
pub const ENTITY_CASTER_CULL: Option<wgpu::Face> = None;

/// Which faces of solid terrain are drawn into the main depth picture: those
/// turned away from the sun. See the module note on acne, and
/// [`NEAR_SOLID_CASTER_CULL`] for the near picture, which draws them all.
pub const SOLID_CASTER_CULL: Option<wgpu::Face> = Some(wgpu::Face::Front);

/// Which faces of solid terrain are drawn into the near picture
/// ([`NearCache`]): **all of them** -- those turned away from the sun where
/// they are, and those looking at it [`LEAF_PUSH_BLOCKS`] behind themselves
/// (`vs_shadow`).
///
/// **With the faces turned away from the sun alone, rock is hollow in the
/// picture.** A beam that goes into the ground through a sunlit top and
/// never comes out into air crosses no face turned away from the sun, so the
/// texel it stands for holds nothing and says "sun" at any depth. Nothing is
/// lit by such a texel directly -- there is rock all the way down it -- but
/// the filter reads its neighbours too: on a wall of a tunnel lit through a
/// shaft, the lookups past the edge of the ceiling, past the corner of a
/// mouth and past the foot of a wall landed in the rock beside them and
/// counted sun. Under ground that is a full beam (`sun_sky` takes the whole
/// sky wherever the sun gets through), against a wall lit by a few
/// sixteenths of sky: a line of light along every edge of the tunnel, a few
/// pixels wide and twenty-five to forty levels over the stone beside it
/// ("в углах и у блоков есть полоска света",
/// `what_a_mine_looks_like_in_the_sun`). The outdoor half of the same thing
/// is the seam at the foot of a wall on its shaded side, which the near
/// picture had narrowed and not closed; it is closed now too.
///
/// **Both, and not the lit faces alone, the way the leaves are drawn**: a
/// lit face pushed most of a block back stops casting anything thinner than
/// the push, so a slab, a step of a path or a table would lose its shadow
/// at its own foot. The faces turned away from the sun keep that, exactly as
/// before; the lit ones only fill what was hollow.
///
/// **The near picture only, because of what it costs.** Drawn into both, the
/// pass's solid triangles doubled and so nearly did the pass: on the GTX
/// 1050 Ti in the bench world at the owner's 8192 and 192 blocks, with the
/// pictures retaken thirty times a second for the animals in view, the
/// `shadow` stage went from 2.2-2.5 ms a frame to 4.5-4.8 and the frame
/// from 6.6-7.4 ms to 9.7-10.7. The main picture covers a radius of a couple
/// of hundred blocks and the near one forty-eight blocks across, so it is
/// the main one that holds those triangles, and the main one is read only
/// past the twenty-odd blocks the near one covers -- where its filter's
/// reach is under a pixel at noon and two or three in a low sun, at a
/// distance a tunnel lit by its sky is rarely looked into from. Drawn into
/// the near one alone, the same runs read 2.06-2.25 ms against 2.08-2.28
/// before, and a frame of 6.58 ms against 6.37-6.55: noise
/// (`PRIMITIVE_OPT_HOLLOW_ROCK`, two runs of each in turn).
///
/// **And under ground it costs nothing either**, asked again after a mine
/// at noon read `shadow 4.288` on the owner's `[F3]` line. The same GTX
/// 1050 Ti, the owner's settings (r15, 192 blocks, near picture 4096), the
/// owner's seed, the near picture retaken thirty times a second; the stage's
/// median over the last fourteen seconds of forty, two quiet rounds each,
/// before and after in turn from one binary:
///
/// ```text
///                         hollow (before)   closed (now)
/// on the ground, 14:40    0.23 / 0.42 ms    0.30 / 0.41 ms
/// 25 under it, 14:40      0.29 / 0.31 ms    0.37 / 0.27 ms
/// ```
///
/// and offline, the pass alone four hundred times over the generator's
/// ground with a mine dug in it
/// (`mine_seam::what_the_near_picture_costs_over_real_ground`): 0.44-1.12 ms
/// a pass before, 0.45-1.25 after, the same within the spread. What the
/// near pass pays for is the picture -- clearing and writing sixteen million
/// texels -- and not the few tens of thousands of triangles the lit faces
/// add. **What did read four milliseconds** was a GPU somebody else was
/// using: with a second copy of the game open beside the bench, the
/// `shadow` stage alone rose to 2-9 ms under both rules, the hollow one
/// included, while `sky` and `ui` beside it stayed where they were -- the
/// first pass of the frame is where another program's work lands. Cutting
/// the lit faces to the sections the sky reaches was written and measured:
/// 12-20% fewer triangles in the near picture, no time, and a line of sun
/// back wherever a shaft runs more than fifteen blocks along the sun's own
/// slant; it was taken out again.
///
/// Rejected: **a deeper normal offset or a narrower filter on the
/// receivers**, which move the line or thin it and leave the rock hollow --
/// the near picture already did that once for the foot of a wall; and
/// **clearing the picture to "shade" instead of "sun"**, which shades the
/// open sky wherever nothing stands.
pub const NEAR_SOLID_CASTER_CULL: Option<wgpu::Face> = None;

/// **The rule `NEAR_SOLID_CASTER_CULL` replaced, for a before from the same
/// binary**: `PRIMITIVE_OPT_HOLLOW_ROCK=1` draws the near picture's solid
/// casters as the main picture's are drawn -- faces turned away from the sun
/// only, picked by direction group -- so the mine's lines are photographed
/// (`what_a_mine_looks_like_in_the_sun`) and what closing the rock costs is
/// read off the `[F3]` line's `shadow` stage, against this build and nothing
/// else. See `opt::hollow_rock`.
pub fn hollow_rock() -> bool {
    crate::engine::opt::hollow_rock()
}

/// **Whether a crown is drawn into the picture with its holes**, or as
/// whole cells: with them at [`Mode::Soft`], without them at
/// [`Mode::Hard`].
///
/// "тени от листвы мягкие... а должна быть такой же чёткой по клеткам, как
/// от блоков". At the Hard step the sun is walked through the voxel volume
/// (`lamp_shadow`, "The sun, at the Hard step"), and there a leaf cell
/// stops the sun *whole* -- [`lamp_shadow::STOPS_SUN`] is a cell and not a
/// picture. The map, which answers everywhere the walk cannot reach -- past
/// the volume's thirty-two cells, or past `SUN_COLUMNS` of run -- drew the
/// same crown as a lace of alpha holes, and the comparison filter averaged
/// that lace into a smooth grey. So one crown cast a cell-sharp shadow ten
/// blocks from the player and a soft blob forty blocks away, in the same
/// frame, at the step whose whole promise is a hard edge.
/// `what_a_canopy_casts` photographs both.
///
/// Drawn whole, the map says what the walk says: a leaf cell is opaque, a
/// gap between two leaf cells is a gap, and the shadow of a wood is the
/// grid of its crowns at every distance.
///
/// **Soft keeps its lace**, because there the dapple under a tree is the
/// look that was asked for and the filter is meant to be averaging
/// something.
///
/// It is also the cheaper pipeline -- no texture fetch, no `discard`, so
/// the depth test runs before the fragment instead of after it -- which is
/// why `where_the_shadows_spend_the_frame` prices the crowns at all.
///
/// [`lamp_shadow::STOPS_SUN`]: crate::engine::lamp_shadow::STOPS_SUN
pub fn leaf_caster_is_cut_out(mode: Mode) -> bool {
    mode != Mode::Hard
}

/// **Which level of a leaf's picture its holes are cut from in a shadow
/// picture whose texel is `texel` blocks**, for pictures `picture_texels`
/// wide: the finest level whose texels are no smaller than the shadow
/// picture's -- and the holes are its texels, fetched whole
/// (`caster_alpha` in `shader.wgsl`), not a filtered alpha.
///
/// "Тени от листвы как векторные блики и пятна": the sand inside a palm's
/// shadow at 08:19 was a grey ripple like light under water. Every caster
/// with holes -- the crowns, the fronds, the tufts -- took its alpha
/// `textureSampleLevel` at level 1, and a level above nought is
/// *minification*, so the block sampler's linear filter answered: the alpha
/// between eight texels a block was blended bilinearly, and the cut-off drew
/// the contour of that blend -- round-cornered curves that follow no texel.
/// In the main picture (ten texels a block) a contour is a texel and nobody
/// could see its shape. The near picture is eight times as dense, eighty
/// texels a block on a desktop, and draws it exactly: under a frond's
/// diagonal leaflets the ground got smooth wavy bands, stretched three to one
/// along a morning sun, while the frond overhead was drawn in square texels
/// (`crisp_uv`). The shadow of pixel art was not pixel art. The grass at
/// noon -- "гладкие светлые пятна на пиксельной траве" -- was the same
/// contours from the tufts.
///
/// **Half of it.** With the holes made of texels the palm's shadow was still
/// a ripple: its leaflets hang on tilted planes, and a low sun lays each of
/// their texels on the sand as a sliver -- geometry, not filtering. The other
/// half is on the receiving side, `texel_snapped` in `shader.wgsl`.
///
/// **Level nought in the near picture, a texel each.** A leaf's sixteen
/// texels a block over eighty of the picture's are five texels of the map
/// to one of the leaf's, so the shadow is the leaf's own squares -- turned
/// into the parallelograms a low sun makes of them, which is geometry and
/// right -- and holds still while the sun steps. In the main picture the
/// same rule picks the level it always used, one, at the desktop's ten
/// texels a block; at the player's 8192 over 192 blocks (twenty a block) it
/// picks nought, which is still no finer than the picture.
///
/// Rejected:
///
/// * **Nearest on the sampler** -- one sampler serves the whole terrain and
///   is linear on every axis because anisotropy demands it
///   (`texture::build_sampler`); a second sampler is a binding in a layout
///   every pipeline over the atlas shares (`AtlasSplit::layout_entries`).
///   `textureLoad` needs neither.
/// * **Level nought everywhere** -- what the mip level was moved off: in the
///   main picture sixteen leaf texels fall on ten map texels, a different
///   half of the holes survives each step of the sun, and the dapple under a
///   tree changes pattern rather than position.
/// * **Wider soft filtering on leaf shadows** -- blurs the ripple into a
///   smudge; it does not make the shadow the shape of the leaf.
/// * **Leaves cast as whole cells, as at the Hard step** -- a palm's frond is
///   a sprite and not a cell, and Soft keeps its lace because the dapple is
///   the look that was asked for ([`leaf_caster_is_cut_out`]).
///
/// [`leaf_caster_is_cut_out`]: leaf_caster_is_cut_out
pub fn leaf_shadow_level(texel: f32, picture_texels: u32) -> f32 {
    // How many leaf texels at level nought fall on one texel of the map; the
    // level halves that until it is one or fewer.
    let crowded = (texel * picture_texels.max(1) as f32).max(1.0);
    crowded.log2().ceil().min(4.0)
}

/// What the casters are told about a picture's leaves: its level, or below
/// nought for the filtered fetch from level one the casters used before
/// (`opt::smooth_leaf_shadow`).
pub fn leaf_shadow_uniform(texel: f32, picture_texels: u32) -> f32 {
    if crate::engine::opt::smooth_leaf_shadow() {
        -1.0
    } else {
        leaf_shadow_level(texel, picture_texels)
    }
}

/// How far a leaf face that looks at the sun is drawn behind itself in the
/// depth picture, in blocks.
///
/// **Most of a cell, and not all of it.** Pushed back, the lit face meets
/// the comparison a solid block's lit face meets against the block's far
/// side, and does not shade itself. Pushed back a whole cell, the plane
/// under an exposed top of a crown would be lit through that top at noon:
/// the sun is nearly overhead, the two planes are only a hair more than a
/// block apart along the beam, and the lookup is lifted a little toward
/// the sun as well. Three quarters keeps both.
const LEAF_PUSH_BLOCKS: f64 = 0.75;

fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How much of the direct light a shadow takes away right now, 0..1.
///
/// **Follows the beam, not the clock.** Zero from sunset to sunrise --
/// the moon is not given shadows; its light is a cool floor over the
/// whole world and a moon shadow at that brightness is an effect nobody
/// could see -- rising through [`RISE`] as the sun clears the horizon.
///
/// **And the weather takes it away.** A shadow is the absence of a
/// direct beam, and under cloud there is no beam to be absent: the sun's
/// colour already goes to the sky's white with the overcast
/// (`Sky::sun_color`), and the shadows go with it, gone entirely under a
/// closed storm deck. The eased figure, so they thin as a front comes in
/// rather than switching off when the packet lands.
pub fn strength(sun_direction: Vec3, overcast: f32) -> f32 {
    let elevation = -sun_direction.normalize_or_zero().y;
    smoothstep(RISE.0, RISE.1, elevation) * (1.0 - overcast.clamp(0.0, 1.0))
}

/// One step of the sun, as the shadows see it: how many [`SUN_STEP`]s round
/// its path, and its tilt out of that path.
///
/// **Integers, so that one step is equal to itself on every frame.** The
/// direction arrives renormalised from `f32` each frame and differs in its
/// last bits; kept as a direction, "has the sun moved?" would be yes on
/// every frame and the picture would be taken every frame, which is the
/// cost this whole arrangement exists to avoid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SunKey {
    turn: i64,
    tilt: i64,
}

impl SunKey {
    /// The nearest step to a direction. The turn is measured about the
    /// world's z axis, which is the axis `Sky::sun_direction` turns the sun
    /// on.
    fn of(sun_direction: Vec3) -> Self {
        let beam = sun_direction.as_dvec3().normalize_or(DVec3::NEG_Y);
        Self {
            turn: (beam.y.atan2(beam.x) / SUN_STEP).round() as i64,
            tilt: (beam.z * TILT_UNITS).round() as i64,
        }
    }

    /// This step, or the nearest one to where the sun is now if it has
    /// gone [`SUN_STEP_GIVE`] past the halfway line.
    fn follow(self, sun_direction: Vec3) -> Self {
        let beam = sun_direction.as_dvec3().normalize_or(DVec3::NEG_Y);
        let tilt = (beam.z * TILT_UNITS).round() as i64;
        if self.turned(sun_direction).abs() <= 0.5 + SUN_STEP_GIVE && tilt == self.tilt {
            self
        } else {
            Self::of(sun_direction)
        }
    }

    /// How many steps, and what share of one, the sun has gone from this
    /// step: signed, the short way round.
    fn turned(self, sun_direction: Vec3) -> f64 {
        let beam = sun_direction.as_dvec3().normalize_or(DVec3::NEG_Y);
        let steps_round = (std::f64::consts::TAU / SUN_STEP).round();
        let turned = beam.y.atan2(beam.x) / SUN_STEP - self.turn as f64;
        // The short way round, so midnight's wrap from +pi to -pi is a
        // step and not a whole turn.
        turned - (turned / steps_round).round() * steps_round
    }

    /// The direction the light travels at this step, unit length.
    fn beam(self) -> DVec3 {
        let z = (self.tilt as f64 / TILT_UNITS).clamp(-1.0, 1.0);
        let round = (1.0 - z * z).max(0.0).sqrt();
        let angle = self.turn as f64 * SUN_STEP;
        DVec3::new(angle.cos() * round, angle.sin() * round, z)
    }
}

/// How far a point slides across the picture per block it stands higher:
/// the beam's run over its drop, in x and in z.
///
/// **This is what keeps a block's edge on the grid.** The picture is taken
/// along the beam and laid out in the world's own x and z -- an oblique
/// projection, `x - shear.0 * y` and `z - shear.1 * y` -- so every edge a
/// block has along x or along z is a line of whole texels in the picture,
/// at every height. See `LightView::around` for the staircase this ended.
fn shear(beam: DVec3) -> (f64, f64) {
    let drop = beam.y.min(-1e-3);
    (beam.x / drop, beam.z / drop)
}

/// The sun's camera for one frame.
#[derive(Debug, Clone, Copy)]
pub struct LightView {
    /// Frame-relative world position (see `FrameParams::render_origin`)
    /// to the shadow map's clip space: x and y in -1..1 across the map,
    /// depth 0 at the sun's end of the box and 1 at the far side of the
    /// player's surroundings.
    pub view_proj: Mat4,
    /// See [`strength`].
    pub strength: f32,
    /// The size of one texel, in blocks.
    pub texel: f32,
    /// How far from the eye shadows reach, which is what they fade toward.
    /// The picture itself covers [`MARGIN`] more than this on every side
    /// of its own centre.
    pub radius: f32,
    /// Blocks from the near plane to the far one, which turns a distance
    /// in blocks into one in depth.
    depth_range: f32,
    softness_texels: f32,
    /// The direction the light travels -- the stepped sun's, which is the
    /// one the picture was taken along.
    pub direction: Vec3,
}

impl LightView {
    /// A picture with no history: centred on `eye` (world coordinates),
    /// looking along the stepped sun, expressed relative to
    /// `render_origin`.
    ///
    /// What a single still asks for -- the tools' pictures and the tests.
    /// The game asks [`ShadowCache::plan`], which decides where the centre
    /// goes and whether the pass has to run at all.
    ///
    /// **Built for tests only**, because only tests call it: the game never
    /// wants a picture without a history, and in the game's own build this
    /// was dead code that clippy, rightly, would not stay quiet about.
    #[cfg(test)]
    pub fn new(
        sun_direction: Vec3,
        eye: Vec3,
        render_origin: Vec3,
        radius: f32,
        resolution: u32,
        strength: f32,
    ) -> Self {
        Self::around(SunKey::of(sun_direction).beam(), eye.as_dvec3(), render_origin, radius, resolution, strength)
    }

    /// The sun's camera looking along `beam` at a square [`MARGIN`] wider
    /// than `radius` about `centre`, laid out in the world's x and z.
    ///
    /// **An oblique projection, not a camera turned to face the sun.** A
    /// point lands at `(x - sx * y, z - sz * y)` about the centre, where
    /// `(sx, sz)` is [`shear`] -- the beam's run over its drop -- and its
    /// depth is how far it stands below the top of the world. Everything on
    /// one line of the beam lands on one texel, which is all a shadow map
    /// needs, and the grid of texels lies along the world's own axes.
    ///
    /// **Why, measured.** The camera this replaced looked down the beam with
    /// its axes square to it, and the sun's path is tilted off the world's
    /// axes (`Sky::sun_direction`), so on the ground the texel grid lay at
    /// thirty-odd degrees to every block edge. A one-block step at 13:24
    /// casts a shadow 0.38 of a block wide -- under four texels -- and its
    /// edge crossed the grid diagonally: the filter voted over a staircase,
    /// and from a player's eye two blocks away each stair was tens of pixels.
    /// The player's report was a blotchy smear beside every step that did
    /// not follow it (`what_a_step_casts_and_a_pale_wall_is_lit`): with the
    /// filter's lookups drawn together, the place the shadow turns back to
    /// lit wandered 0.024 of a block along a wall through the turned camera
    /// and 0.006 through this one. Laid out
    /// along x and z, an edge a block has along either axis is a straight
    /// line of whole texels at any height and any hour; only the upright
    /// edges of a block are left diagonal, and they end a shadow rather than
    /// run along it.
    ///
    /// What it costs: the square covers the ground around the centre at the
    /// centre's own height, and a receiver far above or below slides across
    /// by `shear` times the difference -- at an elevation of twenty degrees,
    /// nearly three blocks for every block of height. A hillside a long way
    /// up-sun at dawn can fall off the picture, and `sunlit_share` fades a
    /// shadow out toward the picture's rim rather than cutting it there. The
    /// turned camera kept a sphere; this keeps the ground, which is where
    /// shadows are looked at.
    ///
    /// **Depth is height.** Along a beam that comes down, nearer the sun is
    /// higher, so the depth runs from the top of the world down to the
    /// lowest receiver the square is for: linear, the same for every texel,
    /// and a flat floor has one depth across all of it -- so no floor can
    /// meet its own depth at a slant, which is where acne comes from.
    ///
    /// **In `f64` until the last line.** The centre is a world coordinate,
    /// and a million blocks out an `f32` holds one to a sixteenth of a
    /// block, which is coarser than a texel. The render origin is taken off
    /// first, and only the small numbers left are narrowed.
    ///
    /// The winding is the turned camera's: a face toward the sun comes out
    /// counter-clockwise, which `SOLID_CASTER_CULL` relies on
    /// (`a_face_turned_to_the_sun_is_drawn_counter_clockwise_in_the_picture`).
    fn around(
        beam: DVec3,
        centre: DVec3,
        render_origin: Vec3,
        radius: f32,
        resolution: u32,
        strength: f32,
    ) -> Self {
        use glam::DVec4;
        let half = f64::from(radius + MARGIN);
        let texel = 2.0 * half / f64::from(resolution.max(1));
        let (sx, sz) = shear(beam);
        let origin = render_origin.as_dvec3();
        let c = centre - origin;
        // From the top of the world, or of the square if the player is above
        // it, down to the lowest receiver.
        let top = WORLD_TOP.max(centre.y + half) - origin.y;
        let range = top - (c.y - half);
        // x' = (x - cx - sx (y - cy)) / half
        // y' = -(z - cz - sz (y - cy)) / half    (negated: see the winding)
        // z' = (top - y) / range
        let view_proj = DMat4::from_cols(
            DVec4::new(1.0 / half, 0.0, 0.0, 0.0),
            DVec4::new(-sx / half, sz / half, -1.0 / range, 0.0),
            DVec4::new(0.0, -1.0 / half, 0.0, 0.0),
            DVec4::new((sx * c.y - c.x) / half, (c.z - sz * c.y) / half, top / range, 1.0),
        );
        let elevation = (-beam.y).max(1e-3) as f32;
        Self {
            view_proj: view_proj.as_mat4(),
            strength,
            texel: texel as f32,
            radius,
            depth_range: range as f32,
            softness_texels: SOFTNESS_TEXELS.1
                + (SOFTNESS_TEXELS.0 - SOFTNESS_TEXELS.1) * smoothstep(0.2, 0.7, elevation),
            direction: beam.as_vec3(),
        }
    }

    /// The camera [`around`](Self::around) replaced -- turned to look down
    /// the beam, its grid square to it -- centred on `eye`: kept for the step
    /// tool, which draws the same frame through both to show what the
    /// turned grid did to a step's shadow.
    #[cfg(test)]
    pub fn turned_with_the_sun(sun_direction: Vec3, eye: Vec3, render_origin: Vec3, radius: f32, resolution: u32, strength: f32) -> Self {
        let beam = SunKey::of(sun_direction).beam();
        let reference = if beam.y.abs() > 0.999 { DVec3::Z } else { DVec3::Y };
        let up = beam.cross(reference).normalize().cross(beam);
        let half = f64::from(radius + MARGIN);
        let centre = eye.as_dvec3();
        let reach = ((WORLD_TOP - (centre.y - half)).max(0.0) / (-beam.y).max(1e-3)).min(768.0);
        let relative = centre - render_origin.as_dvec3();
        let view = DMat4::look_at_rh(relative, relative + beam, up);
        let projection = DMat4::orthographic_rh(-half, half, -half, half, -(half + reach), half);
        let elevation = (-beam.y).max(1e-3) as f32;
        Self {
            view_proj: (projection * view).as_mat4(),
            strength,
            texel: (2.0 * half / f64::from(resolution.max(1))) as f32,
            radius,
            depth_range: (2.0 * half + reach) as f32,
            softness_texels: SOFTNESS_TEXELS.1
                + (SOFTNESS_TEXELS.0 - SOFTNESS_TEXELS.1) * smoothstep(0.2, 0.7, elevation),
            direction: beam.as_vec3(),
        }
    }

    /// Where a frame-relative point lands: x and y in -1..1 across the
    /// map (y up), z the depth the comparison uses.
    pub fn project(&self, relative: Vec3) -> Vec3 {
        self.view_proj.project_point3(relative)
    }

    /// Whether anything inside a frame-relative box could shade a
    /// receiver inside the map: whether the box, seen from the sun,
    /// overlaps the map and is not wholly behind its far plane.
    ///
    /// Asked of every loaded chunk on a frame that takes the picture, so
    /// it is eight matrix multiplies and no allocation. Conservative in the
    /// one direction that is safe -- a chunk whose corners straddle the map
    /// is kept -- and never keeps a chunk the GPU would clip in full.
    pub fn might_shade(&self, min: Vec3, max: Vec3) -> bool {
        self.footprint(min, max).is_some()
    }

    /// Where a frame-relative box lands in the picture, as the clip
    /// rectangle `[x0, y0, x1, y1]` round its corners, if it
    /// [`might_shade`](Self::might_shade) at all: what a part of the picture
    /// taken alone (`Plan::patches`) asks of each chunk.
    pub fn footprint(&self, min: Vec3, max: Vec3) -> Option<[f32; 4]> {
        let mut low = Vec3::splat(f32::INFINITY);
        let mut high = Vec3::splat(f32::NEG_INFINITY);
        for corner in 0..8 {
            let point = Vec3::new(
                if corner & 1 == 0 { min.x } else { max.x },
                if corner & 2 == 0 { min.y } else { max.y },
                if corner & 4 == 0 { min.z } else { max.z },
            );
            let at = self.project(point);
            low = low.min(at);
            high = high.max(at);
        }
        (high.x >= -1.0 && low.x <= 1.0 && high.y >= -1.0 && low.y <= 1.0 && low.z <= 1.0).then_some([low.x, low.y, high.x, high.y])
    }

    /// The three `Globals` fields the shadowed entry points read:
    /// the matrix, then `[strength, fade from, fade to, tap spacing in
    /// uv]`, then `[normal offset in blocks, depth bias, leaf push, 0]`,
    /// the last two in depth.
    pub fn globals(&self, resolution: u32) -> ([[f32; 4]; 4], [f32; 4], [f32; 4]) {
        let depth_range = f64::from(self.depth_range.max(1.0));
        (
            self.view_proj.to_cols_array_2d(),
            [
                self.strength,
                self.radius * FADE_FROM,
                self.radius,
                self.softness_texels / resolution.max(1) as f32,
            ],
            [
                self.texel * NORMAL_OFFSET_TEXELS,
                (DEPTH_BIAS_BLOCKS / depth_range) as f32,
                (LEAF_PUSH_BLOCKS / depth_range) as f32,
                0.0,
            ],
        )
    }
}

/// What the shadow map holds, and when it has to be taken again.
///
/// **The picture is kept.** It is a depth image of the world, and nothing
/// in it goes stale when the camera turns, or walks a few blocks, or when
/// the day's strength or the cloud changes -- those are uniforms the
/// receivers read, not the picture. It has to be taken again only when
///
/// * the sun has turned a [`SUN_STEP`];
/// * the camera has walked [`MARGIN`] from the picture's centre;
/// * a chunk that could cast into it has a new mesh, or none
///   ([`ShadowCache::touch`]);
/// * something that moves is in the world -- but no more often than
///   [`MOVING_CASTERS_EVERY`].
///
/// On every other frame the receivers read the picture through the camera
/// it was taken with, rebuilt for the frame's render origin, and the pass
/// does not run. On a desktop with the default day, a still player with no
/// animals about takes it four times a second instead of sixty, a walking
/// one about as often, and one watching a herd thirty times.
///
/// **A new picture's centre moves in whole texels from the old one's**, in
/// the new picture's own axes, so the grid stays where it was on the world
/// under the player: exactly, if the sun has not turned since, and by the
/// step's angle times the distance from the centre if it has. That is the
/// anchor the shimmer needed (see [`SUN_STEP`]).
///
/// The alternative was a pass every frame at the texel-snapped eye, which
/// is what this replaced, and what `what_the_shadows_cost_while_the_world_moves`
/// times it against.
///
/// **The next step, taken ahead** (the spare, [`ShadowCache::set_spare`]).
/// Everything above made the frames between two steps cheap, and left the
/// step itself: at ULTRA the whole picture, 10.5 ms on the owner's GTX 1050
/// Ti in a forest, and the near one after it, four times a second at the
/// default day -- a median frame of 9 ms with every fifteenth at 24. But the
/// sun only goes one way, so the step it will need next is known as soon as
/// this one is taken. Where the picture is big enough to pay
/// ([`spare_wanted`]), that step is drawn into a second texture in
/// [`SPARE_PIECES`] strips, one or two a frame, spread by how far the sun
/// has gone ([`SPARE_FINISH`]) rather than by frames, so a short day or a
/// slow frame rate spreads them the same; the receivers go on reading the
/// old picture meanwhile. When `follow` turns to that step the two
/// textures change places (`Plan::swapped`) and only the parts that
/// changed since their strip was drawn are taken again in it, as any
/// patch is: a chunk's new mesh ([`touch`](Self::touch) notes it in both
/// pictures), and every moving caster where it stands now -- the strips
/// are drawn **without** the moving casters, so a boar that crossed the
/// picture while it was being assembled is not in it in three places.
///
/// **The near picture, taken ahead** ([`set_near_spare`](Self::set_near_spare)).
/// The near picture ([`NearCache`]) is placed in the main one's axes, so a
/// new step is a new near picture too, and with the main one swapped in
/// it was still retaken whole on the swap frame -- 10-12 ms at ULTRA in
/// `frame_bench`'s wood, which made that frame the worst one left. So the
/// near picture of the next step is taken ahead beside the main one: into
/// a second near texture, in the same [`SPARE_PIECES`] strips on the same
/// frames, through the spare's camera narrowed about the eye as
/// `NearCache::plan` narrows the picture's (its centre in whole near
/// texels of the spare's axes). On the swap the two near textures change
/// places with the two main ones (`Plan::near_swap`,
/// `ShadowMap::swap_near_spare`), the near cache adopts the spare's centre
/// (`NearCache::adopt`), and the near picture is patched where the main
/// one is -- every moving caster, the player's own figure among them, and
/// the chunks that changed under strips already drawn -- plus the chunks
/// that changed under its own strips, which the main spare's list need not
/// hold (a near strip is not the main strip of the same number). Started
/// again when the eye walks [`NEAR_RECENTRE`] from its centre while it is
/// assembled, since the swap would refuse it; not finished by the swap, it
/// is the whole near picture on that frame, as before.
///
/// Rejected for the near picture: **copying the near spare in** rather
/// than swapping (64 MB read and written on the frame meant to be cheap,
/// as for the main one); **drawing its strips on the frames between the
/// main strips** (at sixty frames a second a step has fifteen frames and
/// the main strips take eight of the first eleven -- there are not eight
/// more, and the late quarter is kept for a slow frame); **holding the
/// swap for an unfinished near spare** (the rest of its strips on the
/// held frame is no cheaper than the whole near picture on the swap
/// frame, and the sun a frame late besides); **one picture's worth of
/// near casters patched in place on the swap**, the near picture kept in
/// the old axes -- every receiver reads the near picture through the main
/// one's clip coordinates (`near_place` in `shader.wgsl`), and a near
/// picture in the old step's axes is every near shadow off by the step.
///
/// What it does when it cannot help:
///
/// * *The strips are not all drawn when the sun gets there* (a frame rate
///   too low for the day): the step waits a frame and the rest of the
///   strips are drawn on it -- never more than the whole picture, and a
///   frame late is a fraction of a twentieth of a degree.
/// * *The picture is retaken whole for any other reason* -- the walk past
///   [`MARGIN`], a resolution, too many changes -- **the spare is started
///   again**, because its centre is placed from the picture's own centre
///   (the texel anchor above), and a spare placed from the old one would be
///   a spare whose walk the swap then refuses: strips spent for nothing.
/// * *Too many changes land in strips already drawn* ([`MAX_PATCHES`]): the
///   spare starts again rather than become a whole picture's worth of
///   patches on the swap frame.
///
/// Rejected: **a coarser step on the big pictures**, which is fewer hops
/// and every hop bigger -- the shimmer [`SUN_STEP`] exists to keep under a
/// sixth of a texel comes back at the size of the step, and the frame that
/// pays is still whole. **Two pictures blended across the step**, the old
/// and the new read together with a weight, which hides the hop but
/// doubles every receiver's lookups on every frame to save one pass in
/// fifteen. **Copying the spare over the picture** instead of swapping
/// the two: 256 MB read and written on the frame of the step, which is a
/// pass's worth of bandwidth on the frame meant to be cheap.
#[derive(Debug, Default)]
pub struct ShadowCache {
    drawn: Option<Drawn>,
    /// Something that casts into the picture changed since it was taken,
    /// over more of it than [`patches`](Plan::patches) would be worth.
    stale: bool,
    /// The parts of the picture something changed in since it was taken,
    /// as clip rectangles of it (`[x0, y0, x1, y1]`): a chunk's new mesh
    /// ([`touch`](Self::touch)). Retaken on the next frame, alone.
    dirty: Vec<[f64; 4]>,
    /// Where the moving casters stand in the picture as it holds them, and
    /// where they stand now ([`movers`](Self::movers)): the old place has
    /// to be cleared of them as surely as the new one has to get them.
    /// `None` until the renderer says, and then a moving caster retakes the
    /// whole picture as it always did.
    /// World boxes, because a picture taken whole moves the clip space.
    movers_drawn: Option<Vec<[DVec3; 2]>>,
    movers_now: Option<Vec<[DVec3; 2]>>,
    /// Whether the map has a spare texture to take the next step into
    /// ([`set_spare`](Self::set_spare)). Off in a cache nobody told -- every
    /// tool and test -- which is the cache as it was before.
    spare_on: bool,
    /// The next step as far as it has been taken.
    spare: Option<Spare>,
    /// Whether the map has a near spare beside the spare
    /// ([`set_near_spare`](Self::set_near_spare)): off where nobody said.
    near_spare_on: bool,
    /// Which way the sun's steps go, +1 or -1, learned from the last step it
    /// took one at a time; 0 until it has, and then there is no spare.
    heading: i64,
}

/// **How many strips the next step's picture is taken in**, and by what
/// share of the step the last of them is due: the strips are drawn as the
/// sun goes from where the last step was taken -- [`SUN_STEP_GIVE`] past
/// halfway, a quarter-step short of the step's own key -- to where the
/// next is, the last of them three quarters of the way, and the quarter
/// left over is for a frame that came late. Eight, because at sixty frames
/// a second a step is fifteen frames: a strip on about every other frame,
/// never two on one, and a strip costs about an eighth of the picture --
/// measured at ULTRA on a GTX 1050 Ti in `frame_bench`'s wood, 3.3-4.1 ms a
/// strip against 32-37 ms for the whole (CHANGELOG, "Шаг солнца
/// снимается заранее"). Fewer, bigger strips would leave more frames
/// untouched and make the ones they touch the spike again.
pub const SPARE_PIECES: u32 = 8;
const SPARE_FINISH: f64 = 0.75;

/// **The most strips drawn on one frame**, when they have fallen behind --
/// a spare started late, a slow frame -- so that catching up is never the
/// whole picture on one frame again.
const SPARE_PIECES_A_FRAME: u32 = 2;

/// **The smallest picture that gets a spare**, in texels a side: the
/// spare is a second texture as big as the picture, 256 MB at ULTRA's 8192
/// and 64 MB at 4096, and below 4096 the whole picture costs less than the
/// hop is worth -- 2.6 ms at 4096 is already a quarter of ULTRA's.
pub const SPARE_FROM_RESOLUTION: u32 = 4096;

/// Whether a picture of `resolution` texels a side is taken ahead into a
/// spare: big enough, not on a phone (whose memory a quarter of a gigabyte
/// does not fit, and whose pictures are small anyway), and not switched off
/// (`PRIMITIVE_OPT_SUN_SPARE=0`).
pub fn spare_wanted(resolution: u32) -> bool {
    !cfg!(target_os = "android") && resolution >= SPARE_FROM_RESOLUTION && crate::engine::opt::sun_spare()
}

/// Whether a map of `resolution` texels a side takes the near picture of
/// the next step ahead too (`ShadowCache`, "The near picture, taken
/// ahead"): wherever there is a main spare, unless
/// `PRIMITIVE_OPT_NEAR_SPARE=0`. Another 64 MB at a near picture of 4096.
pub fn near_spare_wanted(resolution: u32) -> bool {
    spare_wanted(resolution) && crate::engine::opt::near_spare()
}

/// The next step's picture, as far as it has been taken.
#[derive(Debug, Clone)]
struct Spare {
    /// The picture it will be: the next step's sun, its centre placed from
    /// the current picture's centre as a whole retake would place it.
    drawn: Drawn,
    /// How many strips are in it, from the top.
    pieces: u32,
    /// What changed in strips already drawn, in its own clip rectangles:
    /// taken again on the frame it becomes the picture.
    dirty: Vec<[f64; 4]>,
    /// Its near picture, as far as it has been taken: see `ShadowCache`,
    /// "The near picture, taken ahead".
    near: Option<NearSpare>,
}

/// The next step's near picture, as far as it has been taken.
#[derive(Debug, Clone)]
struct NearSpare {
    /// Where it is in the spare's clip x and y, as `NearCache` keeps it.
    drawn: NearDrawn,
    /// The eye it was placed round, world coordinates: what its strips
    /// cull the casters below the lowest receiver by -- one eye for every
    /// strip, so the strips are one picture and not eight frames' worth.
    eye: DVec3,
    /// How many strips are in it, from the top, and what changed in them
    /// since, in its own clip rectangles: as for [`Spare`].
    pieces: u32,
    dirty: Vec<[f64; 4]>,
}

/// Something changed under `rect` of a picture taken in strips, `pieces`
/// of which are drawn: kept for the swap if a strip already drawn holds
/// any of it, and too many start the strips again.
fn note_in_strips(pieces: &mut u32, dirty: &mut Vec<[f64; 4]>, rect: [f64; 4]) {
    let edge = 1.0 - 2.0 * f64::from(*pieces) / f64::from(SPARE_PIECES);
    if rect[3] < edge {
        return;
    }
    dirty.push([rect[0], rect[1].max(edge), rect[2], rect[3]]);
    if dirty.len() > MAX_PATCHES {
        *pieces = 0;
        dirty.clear();
    }
}

/// Strip `k` of the spare (of [`SPARE_PIECES`]), from the top, as a clip
/// rectangle. Exact multiples of the picture's side for every power of two,
/// so neighbours share their edge row and neither gap nor overlap
/// (`patch_scissor`).
pub fn spare_strip(k: u32) -> [f32; 4] {
    let step = 2.0 / SPARE_PIECES as f32;
    [-1.0, 1.0 - step * (k + 1) as f32, 1.0, 1.0 - step * k as f32]
}

impl Spare {
    /// Something changed under `rect` (its own clip): kept for the swap if
    /// a strip already drawn holds any of it. Too many, and the strips start
    /// again.
    ///
    /// Its near picture's too, where its own strips hold any of it: the
    /// rectangle is the main spare's, scaled into the near one's clip --
    /// grown by the main picture's pad, which is more than the near one's.
    fn note(&mut self, rect: [f64; 4]) {
        if let Some(near) = &mut self.near {
            if let Some(inner) = near.drawn.main_rect_in(rect, self.drawn.resolution) {
                note_in_strips(&mut near.pieces, &mut near.dirty, inner);
            }
        }
        note_in_strips(&mut self.pieces, &mut self.dirty, rect);
    }
}

/// The strips of the next step's picture this frame draws: see
/// `ShadowCache`, "The next step, taken ahead".
#[derive(Debug, Clone)]
pub struct SparePlan {
    /// The next step's camera.
    pub view: LightView,
    /// Its strips to draw, as clip rectangles of it. Empty on a frame that
    /// draws only strips of its near picture (`near`), which catches up
    /// after it was started again.
    pub pieces: Vec<[f32; 4]>,
    /// Its centre, world coordinates: what the pass culls the casters
    /// below by, as the eye is for the picture itself.
    pub centre: DVec3,
    /// The strips of its near picture this frame draws, if any.
    pub near: Option<NearSparePlan>,
}

/// The strips of the next step's near picture this frame draws: see
/// `ShadowCache`, "The near picture, taken ahead".
#[derive(Debug, Clone)]
pub struct NearSparePlan {
    /// The near picture's camera: the spare's, narrowed about its centre.
    pub view: LightView,
    /// Its strips, as clip rectangles of it.
    pub pieces: Vec<[f32; 4]>,
    /// The eye it was placed round, world coordinates.
    pub eye: DVec3,
}

/// **The near picture taken ahead, become the near picture**: what the
/// near cache adopts on the swap frame (`NearCache::adopt`), and what is
/// taken again in it that its strips did not hold -- the chunks that
/// changed under strips already drawn, as clip rectangles of it. The
/// moving casters are in the main picture's patches, which the near
/// picture takes as it always does.
#[derive(Debug, Clone)]
pub struct NearSwap {
    drawn: NearDrawn,
    pub patches: Vec<[f32; 4]>,
}

/// **The most parts of the picture retaken alone in one frame**, and the
/// most of its area they may cover between them: past either, the whole
/// picture is retaken instead. A part costs the chunks under it once more
/// each (`LightView::footprint`), so a few dozen small ones are still far
/// cheaper than the picture; but at a quarter of the area the parts redraw
/// most of the casters anyway, and one pass is the simpler frame.
const MAX_PATCHES: usize = 32;
const MAX_PATCH_SHARE: f64 = 0.25;

/// How far round a caster's own box a part of the picture is taken, in
/// texels: the rasteriser's rounding, and the leaves' sway, which moves a
/// crown's shadow by less than a texel between two pictures.
const PATCH_PAD_TEXELS: f64 = 2.0;

/// The picture as it was taken.
#[derive(Debug, Clone, Copy)]
struct Drawn {
    sun: SunKey,
    /// World coordinates.
    centre: DVec3,
    /// Half the picture's side in blocks, and its texels along a side --
    /// which change only with the map, but a picture read through the
    /// wrong size is every shadow in the wrong place, so they are checked.
    half: f64,
    resolution: u32,
    /// The frame clock when it was taken.
    at: f64,
}

impl Drawn {
    /// How far across the picture's square a camera at `eye` stands from
    /// its centre, as the picture lays it out (`LightView::around`): the
    /// walk across, less what the camera's height slides it back -- or the
    /// camera's height from the centre, if that is the more.
    fn slid(&self, eye: DVec3) -> f64 {
        let (sx, sz) = shear(self.sun.beam());
        let d = eye - self.centre;
        (d.x - sx * d.y).hypot(d.z - sz * d.y).max(d.y.abs())
    }

    /// Where a world box lands in the picture, as a clip rectangle
    /// `[x0, y0, x1, y1]` grown by [`PATCH_PAD_TEXELS`] and cut to the
    /// picture -- or `None` if nothing in it could cast into the picture:
    /// off its square, or wholly below the lowest receiver.
    fn rect(&self, min: DVec3, max: DVec3) -> Option<[f64; 4]> {
        let (sx, sz) = shear(self.sun.beam());
        // Nothing under the lowest receiver shades one, and a chunk's box
        // reaches down to the bottom of the world: at a low sun its foot
        // alone would slide the rectangle half the picture across.
        let min = DVec3::new(min.x, min.y.max(self.centre.y - self.half).min(max.y), min.z);
        let mut low = DVec3::splat(f64::INFINITY);
        let mut high = DVec3::splat(f64::NEG_INFINITY);
        for corner in 0..8 {
            let point = DVec3::new(
                if corner & 1 == 0 { min.x } else { max.x },
                if corner & 2 == 0 { min.y } else { max.y },
                if corner & 4 == 0 { min.z } else { max.z },
            );
            let d = point - self.centre;
            let at = DVec3::new(d.x - sx * d.y, d.z - sz * d.y, point.y);
            low = low.min(at);
            high = high.max(at);
        }
        let h = self.half;
        let (bottom, top) = (self.centre.y - h, WORLD_TOP.max(self.centre.y + h));
        let inside = high.x >= -h && low.x <= h && high.y >= -h && low.y <= h && high.z >= bottom && low.z <= top;
        if !inside {
            return None;
        }
        // Clip y is the picture's z negated (`LightView::around`).
        let pad = PATCH_PAD_TEXELS * 2.0 / f64::from(self.resolution.max(1));
        Some([
            (low.x / h - pad).max(-1.0),
            (-high.y / h - pad).max(-1.0),
            (high.x / h + pad).min(1.0),
            (-low.y / h + pad).min(1.0),
        ])
    }
}

/// **Where a new picture's centre goes**: at the eye's height, moved
/// across from `anchor` -- the last picture's centre -- by whatever keeps
/// every still point on the texel it had: a point lands at
/// `x - cx - sx (y - cy)`, so raising `cy` by `rise` is made good by moving
/// `cx` by `sx * rise`, and the rest of the way to the eye goes in whole
/// texels. The spare is placed by the same rule from the same anchor, so a
/// spare swapped in is the picture a whole retake would have taken.
fn placed(sun: SunKey, anchor: DVec3, eye: DVec3, half: f64, resolution: u32) -> DVec3 {
    let (sx, sz) = shear(sun.beam());
    let texel = 2.0 * half / f64::from(resolution.max(1));
    let rise = eye.y - anchor.y;
    let whole = |d: f64| (d / texel).round() * texel;
    DVec3::new(
        anchor.x + sx * rise + whole(eye.x - anchor.x - sx * rise),
        eye.y,
        anchor.z + sz * rise + whole(eye.z - anchor.z - sz * rise),
    )
}

/// One frame's shadow camera, and whether the pass has to run to fill it.
#[derive(Debug, Clone)]
pub struct Plan {
    pub view: LightView,
    /// The whole picture is to be taken.
    pub redraw: bool,
    /// **Or only these parts of it**, as clip rectangles `[x0, y0, x1, y1]`
    /// of the picture (y up): where a chunk's mesh changed, and where a
    /// moving caster was and is. Empty when `redraw` is set, and when
    /// nothing is to be drawn. See [`ShadowCache::movers`].
    pub patches: Vec<[f32; 4]>,
    /// **The spare is the picture from this frame on**: the map's two
    /// textures change places before anything draws or reads
    /// (`ShadowMap::swap_spare`), and `patches` are then parts of the new
    /// one. The near picture is retaken whole with it -- unless its own
    /// spare comes in with it (`near_swap`).
    pub swapped: bool,
    /// **The near picture taken ahead comes in with the spare**: only on a
    /// frame that is `swapped`, and only if all its strips were drawn.
    pub near_swap: Option<NearSwap>,
    /// The next step's strips to draw this frame, after the picture's own
    /// pass, into the spare texture.
    pub spare: Option<SparePlan>,
}

impl Plan {
    /// Whether the shadow pass runs at all this frame, whole or in parts.
    pub fn draws(&self) -> bool {
        self.redraw || !self.patches.is_empty()
    }
}

impl ShadowCache {
    /// This frame's camera, and whether the picture has to be taken.
    ///
    /// `eye` and `render_origin` are world coordinates, `now` a clock in
    /// seconds that only goes forward (a clock that goes back retakes the
    /// picture rather than trusting it), and `moving_casters` whether
    /// anything that moves is being drawn this frame. See the type's note
    /// for the rule.
    #[allow(clippy::too_many_arguments)]
    pub fn plan(
        &mut self,
        sun_direction: Vec3,
        eye: DVec3,
        render_origin: Vec3,
        radius: f32,
        resolution: u32,
        strength: f32,
        moving_casters: bool,
        now: f64,
    ) -> Plan {
        let half = f64::from(radius + MARGIN);
        let followed = match self.drawn {
            Some(drawn) => drawn.sun.follow(sun_direction),
            None => SunKey::of(sun_direction),
        };
        // Which thirtieth of the clock a moment falls in. See
        // `MOVING_CASTERS_EVERY` for why a tick and not an interval.
        let tick = |seconds: f64| (seconds / MOVING_CASTERS_EVERY).floor();
        // Whether the picture as it stands has to be taken whole for a
        // reason that is not the sun's step.
        let stale = self.stale;
        let front_whole = |drawn: &Drawn| {
            stale
                || drawn.half != half
                || drawn.resolution != resolution
                // **The walk measured the way the picture sees it.** A
                // camera that drops a block lands `shear` blocks across the
                // picture -- nearly six at dawn -- so a player falling off
                // a ledge under a low sun had left the square long before
                // they were eight blocks from its centre.
                || drawn.slid(eye) > f64::from(MARGIN)
                || now < drawn.at
        };
        // **The spare, when the sun has come to its step**: swapped in if it
        // is whole, waited for if it is not (see the type's note).
        let mut sun = followed;
        let mut swap = false;
        if let (Some(drawn), Some(spare)) = (self.drawn, &self.spare) {
            let fits = followed != drawn.sun
                && spare.drawn.sun == followed
                && spare.drawn.half == half
                && spare.drawn.resolution == resolution
                && spare.drawn.slid(eye) <= f64::from(MARGIN)
                && now >= drawn.at
                && self.movers_now.is_some();
            if fits && spare.pieces >= SPARE_PIECES {
                swap = true;
            } else if fits && !front_whole(&drawn) {
                sun = drawn.sun;
            }
        }
        let holding = sun != followed;
        let mut patches: Vec<[f32; 4]> = Vec::new();
        let mut swapped = false;
        let mut near_swap = None;
        if let (Some(drawn), Some(spare)) = (self.drawn.filter(|_| swap), self.spare.take_if(|_| swap)) {
            // The new picture has no moving casters in it (the strips are
            // drawn without them), so each one goes in where it stands now,
            // and the changes that landed in strips already drawn go in
            // again. Too many of either, and it is the whole picture after
            // all, as it would have been without a spare.
            let Spare { drawn: mut next, dirty: mut rects, near, .. } = spare;
            next.at = now;
            if let Some(is) = &self.movers_now {
                rects.extend(is.iter().filter_map(|[min, max]| next.rect(*min, *max)));
            }
            let area: f64 = rects.iter().map(|r| (r[2] - r[0]) * (r[3] - r[1])).sum();
            if rects.len() <= MAX_PATCHES && area <= MAX_PATCH_SHARE * 4.0 {
                self.learn_heading(drawn.sun, next.sun);
                self.drawn = Some(next);
                self.dirty.clear();
                self.stale = false;
                self.movers_drawn.clone_from(&self.movers_now);
                patches = rects.iter().map(|r| r.map(|v| v as f32)).collect();
                swapped = true;
                // Its near picture with it, if it is whole; the movers come
                // in through `patches`, which the near picture takes too.
                near_swap = near.filter(|near| near.pieces >= SPARE_PIECES).map(|near| NearSwap {
                    drawn: near.drawn,
                    patches: near.dirty.iter().map(|r| r.map(|v| v as f32)).collect(),
                });
            }
        }
        let redraw = match self.drawn {
            _ if swapped => false,
            None => true,
            Some(drawn) => {
                let whole = drawn.sun != sun || front_whole(&drawn);
                let movers_due = moving_casters && tick(now) > tick(drawn.at);
                // **Where something changed, and only there.** A chunk's new
                // mesh, or an animal that took a step, changes a few dozen
                // texels of a picture sixty-seven million texels big, and
                // the whole of it was taken again for them: on the owner's
                // GTX 1050 Ti at ULTRA, in a swamp forest, 23.6 ms a picture,
                // thirty pictures a second while anything walked -- "то 60,
                // то 10-15". See `ShadowPass::draw` for how a part is taken.
                let mut rects = std::mem::take(&mut self.dirty);
                let mut movers_unknown = false;
                if movers_due {
                    match (&self.movers_drawn, &self.movers_now) {
                        (Some(was), Some(is)) => {
                            rects.extend(was.iter().chain(is).filter_map(|[min, max]| drawn.rect(*min, *max)));
                        }
                        _ => movers_unknown = true,
                    }
                }
                let area: f64 = rects.iter().map(|r| (r[2] - r[0]) * (r[3] - r[1])).sum();
                if whole || movers_unknown || rects.len() > MAX_PATCHES || area > MAX_PATCH_SHARE * 4.0 {
                    true
                } else {
                    if movers_due {
                        self.movers_drawn.clone_from(&self.movers_now);
                        if let Some(drawn) = &mut self.drawn {
                            drawn.at = now;
                        }
                    }
                    patches = rects.iter().map(|r| r.map(|v| v as f32)).collect();
                    false
                }
            }
        };
        if redraw {
            self.dirty.clear();
            self.movers_drawn.clone_from(&self.movers_now);
            let anchor = self.drawn.map_or(eye, |drawn| drawn.centre);
            if let Some(drawn) = self.drawn {
                self.learn_heading(drawn.sun, sun);
            }
            self.drawn = Some(Drawn { sun, centre: placed(sun, anchor, eye, half, resolution), half, resolution, at: now });
            self.stale = false;
            // Started again from the new centre: see the type's note.
            self.spare = None;
        }
        let drawn = self.drawn.expect("a picture was just planned if there was none");
        let spare = self.spare_pieces(drawn, sun_direction, eye, render_origin, radius, strength, holding, now);
        Plan {
            view: LightView::around(drawn.sun.beam(), drawn.centre, render_origin, radius, resolution, strength),
            redraw,
            patches,
            swapped,
            near_swap,
            spare,
        }
    }

    /// **The strips of the next step this frame draws**, if any: the spare
    /// made for the step after `drawn`'s if there is none, and as many of
    /// its strips as the sun's way to that step says are due
    /// ([`SPARE_FINISH`]) -- all of them while the step waits (`holding`),
    /// never more than [`SPARE_PIECES_A_FRAME`] at once.
    #[allow(clippy::too_many_arguments)]
    fn spare_pieces(
        &mut self,
        drawn: Drawn,
        sun_direction: Vec3,
        eye: DVec3,
        render_origin: Vec3,
        radius: f32,
        strength: f32,
        holding: bool,
        now: f64,
    ) -> Option<SparePlan> {
        // A tool that never says where the moving casters are cannot have
        // them put back on the swap, and the strips leave them out.
        if !self.spare_on || self.heading == 0 || self.movers_now.is_none() {
            self.spare = None;
            return None;
        }
        let next = SunKey { turn: drawn.sun.turn + self.heading, tilt: drawn.sun.tilt };
        let current =
            |spare: &Spare| spare.drawn.sun == next && spare.drawn.half == drawn.half && spare.drawn.resolution == drawn.resolution;
        if !self.spare.as_ref().is_some_and(current) {
            let centre = placed(next, drawn.centre, eye, drawn.half, drawn.resolution);
            self.spare = Some(Spare {
                drawn: Drawn { sun: next, centre, half: drawn.half, resolution: drawn.resolution, at: now },
                pieces: 0,
                dirty: Vec::new(),
                near: None,
            });
        }
        let near_on = self.near_spare_on;
        let spare = self.spare.as_mut().expect("made just above");
        let view = LightView::around(next.beam(), spare.drawn.centre, render_origin, radius, drawn.resolution, strength);
        // How far the sun has gone toward the next step since this one was
        // taken, in steps: 0 on the frame it was taken, 1 on the frame the
        // next is due.
        let taken_at = 0.5 + SUN_STEP_GIVE - 1.0;
        let gone = drawn.sun.turned(sun_direction) * self.heading as f64 - taken_at;
        // **While the step waits, the rest at once.** Two a frame there too
        // would never catch up at twelve frames a second: three frames a
        // step at the default day, and eight strips at two a frame are four,
        // so every step would come a frame later than the last until the
        // sun had gone two steps and the picture was taken whole after all.
        // The rest of a spare is never more than the whole picture, and it
        // is drawn on a frame that is already late.
        let (due, most) = if holding {
            (SPARE_PIECES, SPARE_PIECES)
        } else {
            let due = (gone / SPARE_FINISH * f64::from(SPARE_PIECES)).floor().clamp(0.0, f64::from(SPARE_PIECES)) as u32;
            (due, spare.pieces + SPARE_PIECES_A_FRAME)
        };
        let to = due.min(most);
        let pieces: Vec<[f32; 4]> = (spare.pieces..to.max(spare.pieces)).map(spare_strip).collect();
        spare.pieces = spare.pieces.max(to);

        // **Its near picture, on the same frames** (see the type's note):
        // placed round the eye in the spare's axes, and placed again if the
        // eye has walked as far from it as `NearCache::plan` would recentre
        // for -- the swap would refuse it. Its strips are due as the main
        // ones are, so the two go in step; one started again catches up two
        // a frame, all of them while the step waits.
        let eye_relative = (eye - render_origin.as_dvec3()).as_vec3();
        let ratio = near_ratio(&view, drawn.resolution).filter(|_| near_on);
        if ratio.is_none() {
            spare.near = None;
        }
        let near = ratio.and_then(|ratio| {
            let keep = |near: &NearSpare| near.drawn.ratio == ratio && near.drawn.off(&view, eye_relative) <= NEAR_RECENTRE;
            if !spare.near.as_ref().is_some_and(keep) {
                spare.near = Some(NearSpare {
                    drawn: NearDrawn::round(&view, eye_relative, drawn.resolution, ratio),
                    eye,
                    pieces: 0,
                    dirty: Vec::new(),
                });
            }
            let near = spare.near.as_mut().expect("placed just above");
            let most = if holding { SPARE_PIECES } else { near.pieces + SPARE_PIECES_A_FRAME };
            let to = due.min(most);
            if to <= near.pieces {
                return None;
            }
            let pieces = (near.pieces..to).map(spare_strip).collect();
            near.pieces = to;
            Some(NearSparePlan { view: near.drawn.laid(&view, drawn.resolution).view, pieces, eye: near.eye })
        });
        if pieces.is_empty() && near.is_none() {
            return None;
        }
        Some(SparePlan { view, pieces, centre: spare.drawn.centre, near })
    }

    /// Which way the sun steps, from a step it took: one step exactly, at
    /// one tilt. A jump -- the clock set, the first picture of a morning --
    /// says nothing about the next step and leaves what was known.
    fn learn_heading(&mut self, from: SunKey, to: SunKey) {
        let turn = to.turn - from.turn;
        if to.tilt == from.tilt && turn.abs() == 1 {
            self.heading = turn;
        }
    }

    /// **Whether the map has a spare texture** to take the next step into
    /// (`ShadowMap::spare`), told before `plan` on every frame. Off, and
    /// whatever was taken ahead is dropped: the cache is the one it was
    /// before there were spares.
    pub fn set_spare(&mut self, on: bool) {
        self.spare_on = on;
        if !on {
            self.spare = None;
        }
    }

    /// **Whether the map has a near spare** beside the spare
    /// (`SparePicture::near`), told before `plan` as `set_spare` is. Off,
    /// and the spare's near picture is dropped, and the near picture is
    /// retaken whole on every swap as before.
    pub fn set_near_spare(&mut self, on: bool) {
        self.near_spare_on = on;
        if let (false, Some(spare)) = (on, &mut self.spare) {
            spare.near = None;
        }
    }

    /// **Where everything that moves and casts stands this frame**, as world
    /// boxes (`caster_boxes`): the animals, the falling blocks, the players.
    /// Told before `plan` on every frame the renderer knows them. Once it
    /// has been told, a moving caster retakes only the parts of the picture
    /// it was in and is in (`Plan::patches`); a cache never told -- a tool,
    /// a test -- retakes the whole picture for one, as before.
    pub fn movers(&mut self, boxes: &[[DVec3; 2]]) {
        let now = self.movers_now.get_or_insert_with(Vec::new);
        now.clear();
        now.extend_from_slice(boxes);
    }

    /// **Whether the main picture has to be retaken for the player's own
    /// figure**, or the near one alone will do (`NearCache::figure_due`).
    /// Asked before `plan`, of the picture already taken.
    ///
    /// The near one alone will do while the figure as the main picture holds
    /// it -- where the eye was when it was taken, `slid` from here, spread
    /// over its reach and over its height sheared along the beam -- lies
    /// inside the part of the near picture the receivers read alone, with
    /// the near picture's centre up to `NEAR_RECENTRE` off the eye. Then the
    /// main picture's copy of the figure is never read, and retaking it is a
    /// whole shadow pass for nothing. A low sun shears a standing figure
    /// across tens of blocks of picture, and then it is retaken as before.
    pub fn figure_needs_main(&self, eye: DVec3, radius: f32, resolution: u32) -> bool {
        let (Some(drawn), Some(near_half)) = (self.drawn, near_half_blocks(radius, resolution)) else {
            return true;
        };
        let (sx, sz) = shear(drawn.sun.beam());
        let spread = FIGURE_REACH + FIGURE_HEIGHT * sx.hypot(sz);
        drawn.slid(eye) + NEAR_RECENTRE + spread > NEAR_FULL * near_half
    }

    /// The geometry inside a world-space box changed: the next frame
    /// retakes the picture if anything in the box could cast into it.
    ///
    /// Asked whenever a chunk's mesh arrives or goes, so that a block
    /// broken in the shadows is gone from them on the next frame, and a
    /// chunk streamed in at the edge of a render distance of twenty-four
    /// does not cost a picture.
    pub fn touch(&mut self, min: DVec3, max: DVec3) {
        // The next step's picture too, where its strips already hold the
        // box: the change goes in again on the frame it is swapped in.
        if let Some(spare) = &mut self.spare {
            if let Some(rect) = spare.drawn.rect(min, max) {
                spare.note(rect);
            }
        }
        let Some(drawn) = self.drawn else {
            return;
        };
        if self.stale {
            return;
        }
        // Where the box's corners land in the picture's square, as `around`
        // lays it out, and whether any of the box is between the top of the
        // world and the lowest receiver: that part, and no more, is taken
        // again (`Plan::patches`).
        if let Some(rect) = drawn.rect(min, max) {
            self.dirty.push(rect);
            if self.dirty.len() > MAX_PATCHES {
                self.stale = true;
                self.dirty.clear();
            }
        }
    }

    /// Forgets the picture: the map it was in has been made again, or the
    /// world it was of is gone.
    pub fn forget(&mut self) {
        *self = Self::default();
    }
}

/// [`ShadowMap::patch_clear`]'s shader: one triangle that covers the whole
/// target, at the depth a cleared picture holds (1, nothing in the way).
const PATCH_CLEAR_WGSL: &str = "
@vertex
fn vs_patch_clear(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let x = f32((index << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(index & 2u) * 2.0 - 1.0;
    return vec4<f32>(x, y, 1.0, 1.0);
}
";

/// A clip rectangle of a picture (`Plan::patches`) as the texels of a
/// target `resolution` a side that hold it -- `[x, y, width, height]`, y
/// down as a render target lays them out -- or `None` if it holds none.
pub fn patch_scissor(patch: [f32; 4], resolution: u32) -> Option<[u32; 4]> {
    let side = resolution as f32;
    let column = |clip: f32| ((clip + 1.0) * 0.5 * side).clamp(0.0, side);
    let row = |clip: f32| ((1.0 - clip) * 0.5 * side).clamp(0.0, side);
    let (x0, x1) = (column(patch[0]).floor() as u32, column(patch[2]).ceil() as u32);
    let (y0, y1) = (row(patch[3]).floor() as u32, row(patch[1]).ceil() as u32);
    (x1 > x0 && y1 > y0).then_some([x0, y0, x1 - x0, y1 - y0])
}

/// Whether two clip rectangles `[x0, y0, x1, y1]` overlap.
pub fn patches_meet(a: [f32; 4], b: [f32; 4]) -> bool {
    a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3]
}

/// **Each thing that moves, as a box**, from the vertices of the mesh that
/// draws them all (frame-relative, as built): what [`ShadowCache::movers`]
/// is told.
///
/// The animals and the players are each built whole into one buffer one
/// after another, so a run of vertices is one figure; a vertex further than
/// [`MOVER_GAP`] from the box being grown starts the next. Two animals
/// standing together come out as one box, which retakes the same texels
/// either way.
pub fn caster_boxes(positions: impl Iterator<Item = Vec3>, boxes: &mut Vec<[Vec3; 2]>) {
    for at in positions {
        match boxes.last_mut() {
            Some([low, high]) if at.cmpge(*low - MOVER_GAP).all() && at.cmple(*high + MOVER_GAP).all() => {
                *low = low.min(at);
                *high = high.max(at);
            }
            _ => boxes.push([at, at]),
        }
    }
}

/// How far a vertex may stand from the figure being boxed and still be part
/// of it, in blocks: more than a limb or a held pole reaches from the body,
/// less than two animals standing apart.
const MOVER_GAP: f32 = 2.0;

/// The most texels a side the near picture has. Four thousand on a desktop
/// -- 64 MB, against the 256 the player's own 8192 main picture already
/// takes -- and the main picture's own size on a phone.
pub const NEAR_RESOLUTION: u32 = if cfg!(target_os = "android") { 1024 } else { 4096 };

/// About how far the near picture reaches from its centre, in blocks: the
/// distance a player looks at a shadow's edge from. A whole number of near
/// texels to a main one is worth more than this exact figure, so the real
/// half-width is whatever that ratio makes of it (25 at the player's 8192
/// over 192, 26 at the desktop's 2048 over 96).
const NEAR_HALF: f64 = 24.0;

/// How far the eye may walk from the near picture's centre, in blocks,
/// before it is taken again round where the eye now is.
const NEAR_RECENTRE: f64 = 4.0;

/// One texel of the near picture, in blocks, for a main picture of `radius`
/// blocks and `resolution` texels -- or of the main one where there is no
/// near picture. What `NearCache::figure_due` measures a figure's shift
/// against.
pub fn near_texel(radius: f32, resolution: u32) -> f32 {
    match near_half_blocks(radius, resolution) {
        Some(half) => (2.0 * half / f64::from(near_resolution(resolution).max(1))) as f32,
        None => (2.0 * f64::from(radius + MARGIN) / f64::from(resolution.max(1))) as f32,
    }
}

/// How many of the near picture's texels the player's own figure may move
/// before its shadow is retaken on that very frame, rather than on the
/// clock's next thirtieth (`NearCache::figure_due`).
///
/// Half a texel: below it the picture would draw the figure where it already
/// draws it, so the retake would change nothing a receiver reads; above it a
/// shadow drawn a thirtieth late is a shadow that steps.
const FIGURE_FOLLOW_TEXELS: f32 = 0.5;

/// The near picture's side for a main picture of `resolution`.
pub fn near_resolution(resolution: u32) -> u32 {
    resolution.min(NEAR_RESOLUTION)
}

/// **A second, smaller picture of the same shadows, round the player**:
/// "резкие тени от модели игрока или животного превращаются в лесенку, а не
/// чёткие векторные линии", and "в углах и стыках блоков есть просветы".
///
/// Both were the size of a texel. The main picture spreads its texels over
/// the whole radius -- 8192 over 400 blocks is a twentieth of a block, 2048
/// over 208 a tenth -- and two blocks from the eye a twentieth of a block is
/// thirteen pixels. A diagonal edge in such a picture is a staircase of
/// thirteen-pixel steps, and no filter takes it out: the edge was drawn into
/// the picture a whole texel at a time, and a filter can only blur the
/// steps or keep them (worked out on a half-plane rasterised a texel at a
/// time and read back the way `filtered_share` reads it: at twelve degrees
/// off an axis the edge wobbles by 0.89 of a texel through one lookup, 0.68
/// through four half a texel apart and still 0.28 through sixteen -- grey
/// for a texel and a half either side, and still stepped). And a wider
/// filter reaches further, which is the other report: where a wall stands
/// on the ground, the texels under the
/// wall's own footprint hold nothing -- the beam goes in through its sunlit
/// top, which is not drawn (`SOLID_CASTER_CULL`), and out through its
/// bottom, which the mesher never made -- so lookups that reach a texel and
/// a half past the foot of a wall count light there, and the foot of every
/// wall has a seam of sun along it (`where_soft_shadows_leak`). (In the near
/// picture that footprint is not empty any more: it draws the lit faces too,
/// pushed behind themselves -- [`NEAR_SOLID_CASTER_CULL`].)
///
/// So the few dozen blocks the player looks at shadows in are drawn again,
/// from the same sun, into a picture four times as dense, and read instead
/// of the main one there; past it the main picture answers as before, over
/// a band where the two are blended. The same oblique projection, the same
/// depth -- the near picture is the main one scaled about a point, which
/// is what lets the receivers find their place in it from the coordinate
/// they already have (`near_place` in `shader.wgsl`) rather than from
/// another interpolant on every fragment of the frame.
///
/// Its texels are a whole fraction of the main one's, and its centre moves
/// in whole near texels in the main picture's own axes, so a still edge
/// stays on its texel between pictures as it does in the main one
/// (`a_still_block_stays_on_its_texel_while_the_camera_walks`).
///
/// Weighed:
///
/// * **A wider filter** -- Poisson taps turned by a noise per pixel. It
///   turns the staircase into grain, which on a game with no temporal
///   accumulation stays grain, and it widens the seam at a wall's foot.
/// * **A bigger main picture** -- the player already runs 8192, and its
///   texel is still thirteen pixels at two blocks. Four times the side is
///   sixteen times the memory and the fill for the whole radius.
/// * **A picture of the moving things alone** -- crisp figures, but the
///   blocks' own edges and the seams at their feet stay what they were.
#[derive(Debug, Default)]
pub struct NearCache {
    drawn: Option<NearDrawn>,
    /// When the near picture was last retaken for the player's own figure
    /// alone (`figure_due`).
    figure_at: Option<f64>,
    /// How far, at most, any corner of the player's own figure has moved
    /// since the picture last had it, in blocks: the frames' shifts summed,
    /// which is never less than the true distance (`figure_due`).
    figure_drift: f32,
}

/// The near picture's half-width in blocks for a main one of `radius` blocks
/// and `resolution` texels, or `None` where there is no near picture: the
/// arithmetic of `NearCache::plan`, asked before there is a light to plan
/// with.
pub fn near_half_blocks(radius: f32, resolution: u32) -> Option<f64> {
    let main_half = f64::from(radius + MARGIN);
    let near_resolution = f64::from(near_resolution(resolution));
    let ratio = (main_half * near_resolution / (f64::from(resolution.max(1)) * NEAR_HALF)).round();
    (ratio >= 2.0).then(|| main_half * near_resolution / (f64::from(resolution.max(1)) * ratio))
}

/// Where the receivers stop reading the near picture alone, as a share of
/// its half-width: `NEAR_BLEND.x` in `shader.wgsl`, which
/// `the_near_picture_s_own_share_is_the_shader_s` holds to this.
pub const NEAR_FULL: f64 = 0.78;

/// How far the player's own figure reaches from the eye across the ground,
/// in blocks -- an arm out and what it holds -- and over how much height,
/// from the feet to a tool raised over the head. Generous: they only decide
/// when the main picture is retaken anyway (`ShadowCache::figure_needs_main`).
const FIGURE_REACH: f64 = 2.0;
const FIGURE_HEIGHT: f64 = 2.5;

#[derive(Debug, Clone, Copy, PartialEq)]
struct NearDrawn {
    /// The centre, in the main picture's clip x and y.
    centre: [f64; 2],
    /// How many near texels a main texel is.
    ratio: u32,
}

/// How many near texels a main one is, for the main picture `main` of
/// `resolution` texels -- or `None` where the main picture is already as
/// dense as a near one would be, and there is no near picture.
fn near_ratio(main: &LightView, resolution: u32) -> Option<u32> {
    let main_half = f64::from(main.radius + MARGIN);
    let ratio = (main_half * f64::from(near_resolution(resolution)) / (f64::from(resolution.max(1)) * NEAR_HALF)).round();
    (ratio >= 2.0).then_some(ratio as u32)
}

impl NearDrawn {
    /// A near picture round the eye, its centre in whole near texels of
    /// the main picture's axes.
    fn round(main: &LightView, eye_relative: Vec3, resolution: u32, ratio: u32) -> Self {
        // Main clip units a near picture's texel is, and where the eye is in them.
        let step = 2.0 / (f64::from(resolution) * f64::from(ratio));
        let eye = main.project(eye_relative).as_dvec3();
        let whole = |at: f64| (at / step).round() * step;
        Self { centre: [whole(eye.x), whole(eye.y)], ratio }
    }

    /// How far the eye stands from the centre, in blocks, the way the
    /// recentring measures it.
    fn off(&self, main: &LightView, eye_relative: Vec3) -> f64 {
        let eye = main.project(eye_relative).as_dvec3();
        (eye.x - self.centre[0]).abs().max((eye.y - self.centre[1]).abs()) * f64::from(main.radius + MARGIN)
    }

    /// From the main picture's clip x and y to this one's: the scale, and
    /// the offset.
    fn scale(&self, resolution: u32) -> f64 {
        f64::from(resolution) * f64::from(self.ratio) / f64::from(near_resolution(resolution))
    }

    /// A clip rectangle of the main picture as one of this near picture,
    /// cut to it -- or `None` if none of it is in it.
    fn main_rect_in(&self, rect: [f64; 4], resolution: u32) -> Option<[f64; 4]> {
        let scale = self.scale(resolution);
        let [x0, y0, x1, y1] = [
            (rect[0] - self.centre[0]) * scale,
            (rect[1] - self.centre[1]) * scale,
            (rect[2] - self.centre[0]) * scale,
            (rect[3] - self.centre[1]) * scale,
        ];
        (x1 >= -1.0 && x0 <= 1.0 && y1 >= -1.0 && y0 <= 1.0).then(|| [x0.max(-1.0), y0.max(-1.0), x1.min(1.0), y1.min(1.0)])
    }

    /// Its camera and its uniform, laid out in `main`'s axes; `redraw`
    /// false, for the caller to say.
    fn laid(&self, main: &LightView, resolution: u32) -> NearPlan {
        let near_resolution = near_resolution(resolution);
        let main_half = f64::from(main.radius + MARGIN);
        let scale = self.scale(resolution);
        let half = main_half / scale;
        let offset = [-self.centre[0] * scale, -self.centre[1] * scale];
        let narrow = DMat4::from_cols(
            glam::DVec4::new(scale, 0.0, 0.0, 0.0),
            glam::DVec4::new(0.0, scale, 0.0, 0.0),
            glam::DVec4::new(0.0, 0.0, 1.0, 0.0),
            glam::DVec4::new(offset[0], offset[1], 0.0, 1.0),
        );
        let view = LightView {
            view_proj: (narrow * main.view_proj.as_dmat4()).as_mat4(),
            texel: (2.0 * half / f64::from(near_resolution)) as f32,
            radius: (half - f64::from(MARGIN)).max(1.0) as f32,
            ..*main
        };
        let uniform = [
            [scale as f32, offset[0] as f32, offset[1] as f32, 1.0],
            [main.softness_texels / near_resolution as f32, (2.0 * half) as f32, 0.0, 0.0],
        ];
        NearPlan { view, redraw: false, uniform }
    }
}

/// What [`NearCache::plan`] decided for this frame.
#[derive(Debug, Clone, Copy)]
pub struct NearPlan {
    /// The near picture's camera, as a [`LightView`] so the pass that draws
    /// it is the pass that draws the main one.
    pub view: LightView,
    /// Whether it has to be drawn this frame.
    pub redraw: bool,
    /// `Lamps::near` and `Lamps::near_soft` in `shader.wgsl`: the scale and
    /// the offset from the main picture's clip x and y to the near one's,
    /// and one; then the lookups' spread in the near picture's uv and how
    /// many blocks it is across.
    pub uniform: [[f32; 4]; 2],
}

impl NearCache {
    /// Where the near picture is this frame, and whether to draw it: always
    /// when the main one was (`main_redrawn`) -- the near picture is placed
    /// in the main one's axes and has to follow them, and the main one is
    /// retaken for every reason the near one would be -- and when the eye
    /// has walked [`NEAR_RECENTRE`] from its centre. `None` when the main
    /// picture is already as dense as a near one would be.
    pub fn plan(&mut self, main: &LightView, main_redrawn: bool, eye_relative: Vec3, resolution: u32) -> Option<NearPlan> {
        let Some(ratio) = near_ratio(main, resolution) else {
            self.drawn = None;
            return None;
        };
        let redraw = main_redrawn
            || self.drawn.is_none_or(|drawn| drawn.ratio != ratio || drawn.off(main, eye_relative) > NEAR_RECENTRE);
        if redraw {
            self.drawn = Some(NearDrawn::round(main, eye_relative, resolution, ratio));
        }
        let drawn = self.drawn.expect("planned just above if there was none");
        Some(NearPlan { redraw, ..drawn.laid(main, resolution) })
    }

    /// **The near picture taken ahead becomes the near picture**
    /// (`Plan::near_swap`): told on the swap frame, before `plan`, which
    /// then lays it out in the new picture's axes and recentres it only if
    /// the eye has walked off it since -- as for any near picture kept.
    pub fn adopt(&mut self, swap: &NearSwap) {
        self.drawn = Some(swap.drawn);
    }

    /// **Whether the near picture alone is to be retaken for the player's
    /// own figure this frame**: on every frame the figure has moved half a
    /// near texel since the picture last had it ([`FIGURE_FOLLOW_TEXELS`]),
    /// and otherwise at most once a [`MOVING_CASTERS_EVERY`], as the main
    /// one is for anything that moves.
    ///
    /// **"тень игрока двигается будто в 40 фпс".** It was the thirtieths
    /// alone, whatever the figure did, and at a hundred frames a second and
    /// more a walking player's shadow stood still for two or three frames
    /// and then jumped: the body moved on every frame (`figures_rebuild_due`)
    /// and its shadow on every third. Now a stride, a swing or a turn of the
    /// head -- hundredths of a block a frame -- is followed on every frame,
    /// and a breath, a thousandth of a block a frame and never half a texel
    /// in a thirtieth, keeps the thirtieths, which is where the saving
    /// below was. `shift` is how far the figure moved at this frame's build
    /// (`frame::scene::FigureShift`); `texel` the near picture's texel in
    /// blocks ([`near_texel`]).
    ///
    /// **What it costs, measured** (`frame_bench`, the `near` stage, which
    /// exists for this): on a GTX 1050 Ti at the owner's settings -- soft
    /// shadows, see-through leaves everywhere, 1920x1080 at four samples --
    /// in the oak wood, one near picture is 1.78 ms (1.77-1.93 over sixteen
    /// retakes; the main one 4.03). Walking at 144 frames a second that was
    /// thirty pictures a second, 0.37 ms on the average frame and a 1.78 ms
    /// frame every fifth; now it is 1.78 ms on every frame the figure
    /// strides. Standing, nothing changes. The price of a smooth shadow is a
    /// wood's crowns drawn again from the sun round the eye on every frame;
    /// the way to most of it back, not taken yet, is the terrain's half of
    /// the near picture kept and only the figure drawn over a copy of it --
    /// sixty-four megabytes a copy at 4096 texels a side, which has to be
    /// measured against the crowns before it is taken.
    ///
    /// Rejected: a frame rate cap on the retakes (sixty a second, say). The
    /// player who sees the step is the one at 144, and a cap below the frame
    /// rate is the same step a little smaller. And rejected: asking the
    /// player's state -- walking, swinging -- instead of the corners. A head
    /// turned, a pose eased into, a horse under the player all move the
    /// figure without any of those, which is the reason [`FigureWatch`]
    /// compares rather than infers.
    ///
    /// [`FigureWatch`]: crate::frame::scene::FigureWatch
    ///
    /// **The main picture does not need the player's own figure, and it was
    /// retaken thirty times a second for it.** The figure breathes
    /// (`player_pose::BREATH`), so a player standing still is a moving
    /// caster, and the whole world was drawn again from the sun thirty times
    /// a second -- in the bench world on a GTX 1050 Ti, 0.42 ms of the
    /// average frame and every sixth frame 2.4 ms longer than the rest, which
    /// was the frame's p95. Now: the shadow stage 0.03 ms, the p95 8.4-9.1 ms
    /// down to 5.9-6.4, the near picture retaken thirty times a second and
    /// the main one twice (`[F3]`'s `shadow pictures/s`). But nothing reads
    /// the main picture where
    /// the figure is: in the picture's own plane the figure stands where the
    /// eye stands, the eye is never more than [`NEAR_RECENTRE`] from the
    /// near picture's centre, and the receivers take the near picture alone
    /// out to `NEAR_BLEND.x` of its half -- nineteen blocks at the usual
    /// twenty-five (`near_place` in `shader.wgsl`). A shadow cast along the
    /// beam is in the same place in the picture as the figure casting it,
    /// however long it lies on the ground, so a stale figure in the main
    /// picture is never looked at. The near picture is drawn over a few
    /// chunks rather than the whole radius (`LightView::might_shade`).
    ///
    /// Only the player's own figure: another player, or an animal, can be
    /// anywhere in the radius, and the main picture is still retaken for
    /// them as before.
    ///
    /// **A frame that retakes the main picture retakes the figure with it**
    /// (`main_redrawn`), and counts as this thirtieth's picture of it. The
    /// first version kept its own clock beside the main one's, and with an
    /// animal walking near -- the main picture retaken thirty times a second
    /// for it -- the near one was taken sixty times a second, thirty with
    /// the main one and thirty more for the figure a frame later, which was
    /// more than before this existed (`shadow pictures/s` read 31/61).
    pub fn figure_due(&mut self, now: f64, main_redrawn: bool, shift: f32, texel: f32) -> bool {
        self.figure_drift += shift;
        if main_redrawn {
            self.figure_at = Some(now);
            self.figure_drift = 0.0;
            return false;
        }
        let tick = |seconds: f64| (seconds / MOVING_CASTERS_EVERY).floor();
        let due = self.figure_drift > FIGURE_FOLLOW_TEXELS * texel
            || self.figure_at.is_none_or(|at| now < at || tick(now) > tick(at));
        if due {
            self.figure_at = Some(now);
            self.figure_drift = 0.0;
        }
        due
    }

    pub fn forget(&mut self) {
        *self = Self::default();
    }
}

/// Everything the shadow pass owns on the GPU. Built when the setting
/// goes on and dropped when it goes off, so a player who never turns it
/// on never pays for the sixteen megabytes of depth texture either.
pub struct ShadowMap {
    /// Kept alive for `view`, which is all anyone draws into.
    _texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    pub resolution: u32,
    /// The near picture ([`NearCache`]): the same world, from the same sun,
    /// over the few dozen blocks round the player at several times the
    /// density. Its own offsets and sub-draws, because both pictures can be
    /// taken in one frame and a buffer written twice before a submit holds
    /// only the second writing.
    _near_texture: wgpu::Texture,
    pub near_view: wgpu::TextureView,
    pub near_offsets: wgpu::Buffer,
    pub near_indirect: wgpu::Buffer,
    /// Group 2 of the shadowed terrain pipelines: the depth picture and
    /// the comparison sampler it is read through.
    pub bind_group: wgpu::BindGroup,
    /// Solid terrain into the depth picture: back faces only. See the
    /// module note on acne for why that is the whole fix.
    pub solid_caster: wgpu::RenderPipeline,
    /// Solid terrain into the near picture: every face, the lit ones pushed
    /// behind themselves, so that rock is not hollow where the player looks
    /// at it. See [`NEAR_SOLID_CASTER_CULL`].
    pub near_solid_caster: wgpu::RenderPipeline,
    /// Leaves and the entities, cut out by their texture's alpha and
    /// drawn from both sides -- see [`LEAF_CASTER_CULL`] for why a canopy
    /// needs both.
    pub cutout_caster: wgpu::RenderPipeline,
    /// The same, **without the cut-out**: a leaf fills its cell. What the
    /// Hard step draws its crowns with; see [`leaf_caster_is_cut_out`].
    pub whole_leaf_caster: wgpu::RenderPipeline,
    /// The cut-out again, drawn from both sides: the animals and the
    /// falling blocks. See [`ENTITY_CASTER_CULL`].
    pub entity_caster: wgpu::RenderPipeline,
    /// The players -- everybody else's figure and the player's own, whole --
    /// in their own vertex format, from both sides like the animals. See
    /// `vs_shadow_actor`.
    pub actor_caster: wgpu::RenderPipeline,
    /// Grass, flowers, ferns and crops, when [`PlantShadows::All`] asks: see
    /// `vs_shadow_plant` for why not the leaves' pipeline.
    pub plant_caster: wgpu::RenderPipeline,
    /// **A part of a picture put back to nothing** before it is taken again
    /// alone (`Plan::patches`): one triangle over the whole picture at the
    /// clear's own depth, written whatever was there, inside the scissor.
    /// A render pass can only clear all of its target, and the point of a
    /// part is not to.
    pub patch_clear: wgpu::RenderPipeline,
    /// The terrain's own two pipelines, reading the shadow.
    pub solid: wgpu::RenderPipeline,
    pub cutout: wgpu::RenderPipeline,
    /// `cutout` over the depth `renderer::CutoutPrepass::depth` laid down:
    /// `LessEqual`, no depth write. See `opt::cutout_prepass`.
    pub cutout_shade: wgpu::RenderPipeline,
    /// The prints in the ground on a shadowed frame (`fs_track_shadowed`):
    /// their relief is the sun's, and goes where the sun does.
    pub track: wgpu::RenderPipeline,
    /// Where each caster chunk is, one entry per draw -- the shadow
    /// pass's own copy of `chunk_offsets`, because it draws a different
    /// set of chunks from the camera's in a different order.
    pub offsets: wgpu::Buffer,
    /// The shadow pass's sub-draws, for the same reason.
    pub indirect: wgpu::Buffer,
    /// Which cells round the player stop a fire's light, and the fires
    /// nearest the eye: group 2's other two bindings. See
    /// `engine::lamp_shadow`.
    pub lamp_cells: wgpu::Texture,
    pub lamp_heights: wgpu::Texture,
    pub lamp_buffer: wgpu::Buffer,
    /// The texture the sun's next step is taken into, where the picture is
    /// big enough for that to pay ([`spare_wanted`]); `None` elsewhere, and
    /// then the step is the whole picture on one frame, as it always was.
    pub spare: Option<SparePicture>,
}

/// The second sun picture: see `ShadowCache`, "The next step, taken ahead".
pub struct SparePicture {
    /// Kept alive for `view`.
    _texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    /// Group 2 with this texture for the sun's picture, for the frame it
    /// becomes the picture ([`ShadowMap::swap_spare`]).
    bind_group: wgpu::BindGroup,
    /// Where each caster chunk of a strip is: `ShadowMap::offsets` for the
    /// spare.
    pub offsets: wgpu::Buffer,
    /// The next step's near picture, where it is taken ahead too
    /// ([`near_spare_wanted`]).
    pub near: Option<NearSparePicture>,
}

/// The second near picture: see `ShadowCache`, "The near picture, taken
/// ahead".
///
/// **Four bind groups between the two spares, not two.** Group 2 holds the
/// main picture *and* the near one, and either pair can change places
/// alone, so every pairing is made once: the map's own group is (picture,
/// near), the spare's (spare, near), and here (picture, near spare) and
/// (spare, near spare). A swap is then handles changing places, as it was
/// with one spare; a bind group made on the swap frame was the other way,
/// and is a driver allocation on the one frame this exists to keep cheap.
pub struct NearSparePicture {
    /// Kept alive for `view`.
    _texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    /// Its strips' caster offsets, because they are drawn in the frame the
    /// near picture's own patches and the main spare's strips are.
    pub offsets: wgpu::Buffer,
    /// Group 2 with the sun's picture and this near one.
    with_picture: wgpu::BindGroup,
    /// ...and with the main spare and this near one.
    with_spare: wgpu::BindGroup,
}

/// Which of the map's pictures a pass draws into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// The sun's picture the receivers read.
    Main,
    /// The near picture ([`NearCache`]).
    Near,
    /// The next step's, taken ahead ([`ShadowMap::spare`]).
    Spare,
    /// The next step's near picture, taken ahead ([`SparePicture::near`]).
    NearSpare,
}

impl Target {
    /// Whether it is a near picture, drawn with the near casters and at the
    /// near picture's size.
    pub fn is_near(self) -> bool {
        matches!(self, Self::Near | Self::NearSpare)
    }
}

impl ShadowMap {
    /// Builds the texture and the four pipelines.
    ///
    /// The terrain shader is compiled again here rather than handed in.
    /// This runs once, when the setting is switched on, and a module
    /// passed from `GraphicsState::new` would have to be kept alive on
    /// the struct for the whole session for the sake of a switch most
    /// players never touch.
    ///
    /// **Compiled for the lighting step**, like the terrain's own
    /// pipelines: the shadowed receivers shade with the same `shade_lit`,
    /// and a shadow drawn with Simple's colours on a Balanced frame would
    /// be the one patch of ground lit by a different sun. The step also
    /// decides the filter -- High takes a second ring of taps (see
    /// `sunlit_share`) -- so the map is rebuilt when the step changes.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        device: &wgpu::Device,
        globals_layout: &wgpu::BindGroupLayout,
        texture_layout: &wgpu::BindGroupLayout,
        colour_format: wgpu::TextureFormat,
        depth_format: wgpu::TextureFormat,
        sample_count: u32,
        resolution: u32,
        offsets_bytes: u64,
        indirect_bytes: u64,
        lighting: crate::engine::lighting::Quality,
        atlas: crate::engine::texture::AtlasSplit,
    ) -> Self {
        use crate::engine::mesh::Vertex;

        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("shadow map"),
            size: wgpu::Extent3d {
                width: resolution,
                height: resolution,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: PICTURE_USAGE,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let near_resolution = near_resolution(resolution);
        let near_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("near shadow map"),
            size: wgpu::Extent3d { width: near_resolution, height: near_resolution, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: PICTURE_USAGE,
            view_formats: &[],
        });
        let near_view = near_texture.create_view(&wgpu::TextureViewDescriptor::default());
        // **Linear, with a comparison**: the hardware compares the four
        // texels around the point and blends the four answers, which is
        // a 2x2 filtered lookup for the price of one call. Clamped, so a
        // lookup just off the map reads its edge rather than the far side
        // of it.
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("shadow sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        // The fires' half (`engine::lamp_shadow`): which cells round the
        // player stop light, and where the nearest fires are. In the same
        // group as the sun's map because they are read by the same entry
        // points and made and dropped by the same setting.
        use crate::engine::lamp_shadow;
        let lamp_side = lamp_shadow::SIDE as u32;
        let lamp_cells = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("lamp shadow cells"),
            size: wgpu::Extent3d { width: lamp_side, height: lamp_side, depth_or_array_layers: lamp_side },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            // Read with `textureLoad`, never filtered: a cell stops light or
            // it does not, and a blend of two cells is a wall made of fog.
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let lamp_view = lamp_cells.create_view(&wgpu::TextureViewDescriptor::default());
        let lamp_heights = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("lamp shadow heights"),
            size: wgpu::Extent3d { width: lamp_side, height: lamp_side, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            // Two bytes a column: the row over the highest thing in it, and
            // the row over the lowest. See `lamp_shadow::Volume::lows` for
            // the air under a crown the second one keeps the walk out of.
            format: wgpu::TextureFormat::Rg8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let heights_view = lamp_heights.create_view(&wgpu::TextureViewDescriptor::default());
        let lamp_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("lamp shadow lamps"),
            size: std::mem::size_of::<lamp_shadow::LampUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shadow bind group layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D3,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                // The near picture, read through the same comparison sampler.
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let bind = |view: &wgpu::TextureView, near_view: &wgpu::TextureView| device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("shadow bind group"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&lamp_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: lamp_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&heights_view),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(near_view),
                },
            ],
        });
        let bind_group = bind(&view, &near_view);
        // The next step's picture (`ShadowCache`, "The next step, taken
        // ahead"): the same texture again, its own bind group so that the
        // swap is two handles changing places, and its own caster offsets
        // because its strips are drawn in the frame the picture's patches
        // are, and a buffer written twice before a submit holds only the
        // second writing.
        let spare = spare_wanted(resolution).then(|| {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("shadow map spare"),
                size: wgpu::Extent3d { width: resolution, height: resolution, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: FORMAT,
                usage: PICTURE_USAGE,
                view_formats: &[],
            });
            let spare_view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            let bind_group = bind(&spare_view, &near_view);
            let offsets = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("shadow spare caster offsets"),
                size: offsets_bytes,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            // Its near picture (`ShadowCache`, "The near picture, taken
            // ahead"): the near texture again, and every pairing of it.
            let near = near_spare_wanted(resolution).then(|| {
                let texture = device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("near shadow map spare"),
                    size: wgpu::Extent3d { width: near_resolution, height: near_resolution, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: FORMAT,
                    usage: PICTURE_USAGE,
                    view_formats: &[],
                });
                let near_spare_view = texture.create_view(&wgpu::TextureViewDescriptor::default());
                let offsets = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("near shadow spare caster offsets"),
                    size: offsets_bytes,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                NearSparePicture {
                    with_picture: bind(&view, &near_spare_view),
                    with_spare: bind(&spare_view, &near_spare_view),
                    _texture: texture,
                    view: near_spare_view,
                    offsets,
                }
            });
            SparePicture { _texture: texture, view: spare_view, bind_group, offsets, near }
        });

        // **An older shader, for a before-and-after from one binary**: the
        // offscreen tools' `SHADOW_MAP_WGSL=<a copy of shader.wgsl>` builds
        // these pipelines from it, so a change to the shadowed entry points is
        // timed against what it replaced with nothing else different -- not
        // the build, not the scene, not the card's temperature an hour later.
        // Test builds only; the game compiles the text beside this file.
        #[cfg(test)]
        let text: std::borrow::Cow<'static, str> = match std::env::var("SHADOW_MAP_WGSL") {
            Ok(path) => std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}")).into(),
            Err(_) => include_str!("shader.wgsl").into(),
        };
        #[cfg(not(test))]
        let text: std::borrow::Cow<'static, str> = include_str!("shader.wgsl").into();
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("chunk shader, for the shadow pipelines"),
            // Graded like the ordinary receivers, or a sunny day with shadows on
            // would be the one picture `PRIMITIVE_OPT_GRADE=0` could not reach.
            // And the near picture's lookups, so its before reaches a block
            // model as well as a figure (`opt::near_shadow`).
            source: wgpu::ShaderSource::Wgsl(crate::engine::opt::graded(crate::engine::opt::near_shadow(atlas.specialise(lighting.specialise(&text))))),
        });

        let caster_primitive = |cull_mode: Option<wgpu::Face>| wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode,
            polygon_mode: wgpu::PolygonMode::Fill,
            unclipped_depth: false,
            conservative: false,
        };
        let caster_depth = wgpu::DepthStencilState {
            format: FORMAT,
            depth_write_enabled: true,
            depth_compare: wgpu::CompareFunction::Less,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        };
        let solid_caster_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("shadow solid caster layout"),
            bind_group_layouts: &[globals_layout],
            push_constant_ranges: &[],
        });
        let solid_caster_culling = |label: &str, cull_mode: Option<wgpu::Face>| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&solid_caster_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: "vs_shadow",
                    buffers: &[Vertex::layout(), Vertex::instance_layout()],
                },
                // Depth and nothing else: no fragment stage at all, so the
                // driver has nothing to run per texel.
                fragment: None,
                primitive: caster_primitive(cull_mode),
                depth_stencil: Some(caster_depth.clone()),
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
            })
        };
        let solid_caster = solid_caster_culling("shadow solid caster", SOLID_CASTER_CULL);
        let near_solid_caster = solid_caster_culling(
            "shadow near solid caster",
            if hollow_rock() { SOLID_CASTER_CULL } else { NEAR_SOLID_CASTER_CULL },
        );
        let textured_caster_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("shadow cutout caster layout"),
                bind_group_layouts: &[globals_layout, texture_layout],
                push_constant_ranges: &[],
            });
        let cutout_caster = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shadow cutout caster"),
            layout: Some(&textured_caster_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: "vs_shadow_cutout",
                buffers: &[Vertex::layout(), Vertex::instance_layout()],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: "fs_shadow_cutout",
                targets: &[],
            }),
            primitive: caster_primitive(LEAF_CASTER_CULL),
            depth_stencil: Some(caster_depth.clone()),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
        });
        // The same vertex work -- a crown still needs the push behind
        // itself -- and no fragment stage at all, so a leaf fills its cell
        // in the picture. See `leaf_caster_is_cut_out`.
        let whole_leaf_caster = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shadow whole-leaf caster"),
            layout: Some(&textured_caster_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: "vs_shadow_cutout",
                buffers: &[Vertex::layout(), Vertex::instance_layout()],
            },
            fragment: None,
            primitive: caster_primitive(LEAF_CASTER_CULL),
            depth_stencil: Some(caster_depth.clone()),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
        });
        // In a module of its own, not in `shader.wgsl`: it reads nothing the
        // terrain declares, and the terrain's text is long enough already to
        // have once been longer than a SPIR-V instruction (CLAUDE.md).
        let clear_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("shadow patch clear"),
            source: wgpu::ShaderSource::Wgsl(PATCH_CLEAR_WGSL.into()),
        });
        let clear_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("shadow patch clear layout"),
            bind_group_layouts: &[],
            push_constant_ranges: &[],
        });
        let patch_clear = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shadow patch clear"),
            layout: Some(&clear_layout),
            vertex: wgpu::VertexState { module: &clear_shader, entry_point: "vs_patch_clear", buffers: &[] },
            fragment: None,
            primitive: caster_primitive(None),
            depth_stencil: Some(wgpu::DepthStencilState {
                depth_compare: wgpu::CompareFunction::Always,
                ..caster_depth.clone()
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
        });
        // The animals, from both sides: see `ENTITY_CASTER_CULL`.
        let entity_caster = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shadow entity caster"),
            layout: Some(&textured_caster_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: "vs_shadow_cutout",
                buffers: &[Vertex::layout(), Vertex::instance_layout()],
            },
            fragment: Some(wgpu::FragmentState { module: &shader, entry_point: "fs_shadow_cutout", targets: &[] }),
            primitive: caster_primitive(ENTITY_CASTER_CULL),
            depth_stencil: Some(caster_depth.clone()),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
        });

        // The players, from both sides for the animals' reason; depth only,
        // since a figure is whole boxes with no holes to cut.
        let actor_caster = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shadow actor caster"),
            layout: Some(&solid_caster_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: "vs_shadow_actor",
                buffers: &[crate::net::remote_players::ActorVertex::layout()],
            },
            fragment: None,
            primitive: caster_primitive(ENTITY_CASTER_CULL),
            depth_stencil: Some(caster_depth.clone()),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
        });

        // The sprites, from both sides -- a tuft's two planes each have one --
        // and through a vertex stage of their own. See `vs_shadow_plant`.
        let plant_caster = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shadow plant caster"),
            layout: Some(&textured_caster_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: "vs_shadow_plant",
                buffers: &[Vertex::layout(), Vertex::instance_layout()],
            },
            fragment: Some(wgpu::FragmentState { module: &shader, entry_point: "fs_shadow_plant", targets: &[] }),
            primitive: caster_primitive(None),
            depth_stencil: Some(caster_depth),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
        });

        // The receivers: the game's `chunk_pipeline` and
        // `cutout_pipeline` state for state, with the shadowed entry
        // points and a third bind group. See `GraphicsState::new` for
        // why each of those states is what it is.
        let receiver_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("shadowed terrain layout"),
            bind_group_layouts: &[globals_layout, texture_layout, &layout],
            push_constant_ranges: &[],
        });
        let receiver = |label: &str, entry: &str, cull_mode: Option<wgpu::Face>, write: bool, compare: wgpu::CompareFunction| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&receiver_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: "vs_main_shadowed",
                    buffers: &[Vertex::layout(), Vertex::instance_layout()],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: entry,
                    targets: &[Some(wgpu::ColorTargetState {
                        format: colour_format,
                        blend: Some(wgpu::BlendState::REPLACE),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    strip_index_format: None,
                    front_face: wgpu::FrontFace::Ccw,
                    cull_mode,
                    polygon_mode: wgpu::PolygonMode::Fill,
                    unclipped_depth: false,
                    conservative: false,
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: depth_format,
                    depth_write_enabled: write,
                    depth_compare: compare,
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: sample_count,
                    mask: !0,
                    alpha_to_coverage_enabled: false,
                },
                multiview: None,
            })
        };
        let less = wgpu::CompareFunction::Less;
        let solid = receiver("shadowed chunk pipeline", "fs_solid_shadowed", Some(wgpu::Face::Back), true, less);
        let cutout = receiver("shadowed cutout pipeline", "fs_cutout_shadowed", None, true, less);
        let cutout_shade = receiver(
            "shadowed cutout over its depth",
            "fs_cutout_shadowed",
            None,
            false,
            wgpu::CompareFunction::LessEqual,
        );
        // The prints in the ground, reading the map for how much of the sun's
        // beam reaches each one: the same state as the plain one, so the two
        // are one function (`engine::tracks::pipeline`).
        let track = crate::engine::tracks::pipeline(
            device,
            "shadowed track pipeline",
            &receiver_layout,
            &shader,
            "vs_track",
            "fs_track_shadowed",
            colour_format,
            depth_format,
            wgpu::MultisampleState { count: sample_count, mask: !0, alpha_to_coverage_enabled: false },
        );

        let offsets = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shadow caster offsets"),
            size: offsets_bytes,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let indirect = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shadow caster sub-draws"),
            size: indirect_bytes,
            usage: wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let near_offsets = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("near shadow caster offsets"),
            size: offsets_bytes,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let near_indirect = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("near shadow caster sub-draws"),
            size: indirect_bytes,
            usage: wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        Self {
            _texture: texture,
            view,
            resolution,
            _near_texture: near_texture,
            near_view,
            near_offsets,
            near_indirect,
            bind_group,
            solid_caster,
            near_solid_caster,
            cutout_caster,
            whole_leaf_caster,
            patch_clear,
            entity_caster,
            actor_caster,
            plant_caster,
            solid,
            cutout,
            cutout_shade,
            track,
            offsets,
            indirect,
            lamp_cells,
            lamp_heights,
            lamp_buffer,
            spare,
        }
    }

    /// The picture's texture and the spare's, for a test to read back.
    #[cfg(test)]
    pub fn pictures(&self) -> (&wgpu::Texture, Option<&wgpu::Texture>) {
        (&self._texture, self.spare.as_ref().map(|spare| &spare._texture))
    }

    /// **The spare becomes the picture** (`shadow::Plan::swapped`): the two
    /// textures, their views and their bind groups change places, so every
    /// receiver bound after this reads the step taken ahead, and the old
    /// picture is the one the next step is taken into. Nothing is copied.
    pub fn swap_spare(&mut self) {
        if let Some(spare) = &mut self.spare {
            std::mem::swap(&mut self._texture, &mut spare._texture);
            std::mem::swap(&mut self.view, &mut spare.view);
            std::mem::swap(&mut self.bind_group, &mut spare.bind_group);
            // The near spare's two pairings follow the main pictures.
            if let Some(near) = &mut spare.near {
                std::mem::swap(&mut near.with_picture, &mut near.with_spare);
            }
        }
    }

    /// **The near spare becomes the near picture** (`Plan::near_swap`),
    /// after [`swap_spare`](Self::swap_spare) on the same frame: the two
    /// near textures change places, and every bind group that held the old
    /// near picture changes places with its twin holding the new one.
    pub fn swap_near_spare(&mut self) {
        if let Some(spare) = &mut self.spare {
            if let Some(near) = &mut spare.near {
                std::mem::swap(&mut self._near_texture, &mut near._texture);
                std::mem::swap(&mut self.near_view, &mut near.view);
                std::mem::swap(&mut self.bind_group, &mut near.with_picture);
                std::mem::swap(&mut spare.bind_group, &mut near.with_spare);
            }
        }
    }

    /// The near picture's texture and its spare's, for a test to read back.
    #[cfg(test)]
    pub fn near_pictures(&self) -> (&wgpu::Texture, Option<&wgpu::Texture>) {
        (&self._near_texture, self.spare.as_ref().and_then(|spare| spare.near.as_ref()).map(|near| &near._texture))
    }

    /// Puts a volume's cells into the texture the rays walk, and its columns'
    /// heights into the one the sun's walk skips columns by. See
    /// `lamp_shadow::Volume::cells` and `heights` for the order.
    pub fn write_lamp_cells(&self, queue: &wgpu::Queue, cells: &[u8], heights: &[u8], lows: &[u8]) {
        let side = crate::engine::lamp_shadow::SIDE as u32;
        // The two columns' bytes woven together, which is what an Rg8 texture
        // is: built here rather than kept woven, because the walk's own copy
        // on the CPU reads them as two plain grids and a woven pair would put
        // a stride into every one of its tests.
        let woven: Vec<u8> = heights.iter().zip(lows).flat_map(|(&high, &low)| [high, low]).collect();
        queue.write_texture(
            wgpu::ImageCopyTexture {
                texture: &self.lamp_heights,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &woven,
            wgpu::ImageDataLayout { offset: 0, bytes_per_row: Some(side * 2), rows_per_image: None },
            wgpu::Extent3d { width: side, height: side, depth_or_array_layers: 1 },
        );
        queue.write_texture(
            wgpu::ImageCopyTexture {
                texture: &self.lamp_cells,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            cells,
            wgpu::ImageDataLayout { offset: 0, bytes_per_row: Some(side), rows_per_image: Some(side) },
            wgpu::Extent3d { width: side, height: side, depth_or_array_layers: side },
        );
    }

    /// Opens the depth-only pass into one of the map's pictures (`target`)
    /// -- cleared to nothing when it is taken whole, and kept when only
    /// parts of it are (`whole` false), which
    /// [`patch_clear`](Self::patch_clear) clears a part at a time.
    ///
    /// A spare the map does not have is the main picture: never asked for,
    /// since the cache plans no strips without one (`ShadowCache::set_spare`).
    pub fn begin_pass<'a>(
        &'a self,
        encoder: &'a mut wgpu::CommandEncoder,
        timestamp_writes: Option<wgpu::RenderPassTimestampWrites<'a>>,
        target: Target,
        whole: bool,
    ) -> wgpu::RenderPass<'a> {
        let near_spare = self.spare.as_ref().and_then(|spare| spare.near.as_ref());
        let (label, view) = match (target, &self.spare, near_spare) {
            (Target::Near, _, _) => ("near shadow pass", &self.near_view),
            (Target::Spare, Some(spare), _) => ("spare shadow pass", &spare.view),
            (Target::NearSpare, _, Some(near)) => ("near spare shadow pass", &near.view),
            // Never asked for: the cache plans no near strips without one
            // (`ShadowCache::set_near_spare`), and `draw_near_spare` draws
            // nothing without one. A target of the near picture's size, so
            // a scissor laid out for it is never outside the attachment.
            (Target::NearSpare, _, None) => ("near shadow pass", &self.near_view),
            _ => ("shadow pass", &self.view),
        };
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(label),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view,
                depth_ops: Some(wgpu::Operations {
                    load: if whole { wgpu::LoadOp::Clear(1.0) } else { wgpu::LoadOp::Load },
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes,
            occlusion_query_set: None,
        })
    }

    /// Where a direction-group test should put its eye so that it keeps
    /// exactly the faces turned away from the sun -- the ones the main
    /// picture draws -- for a chunk whose corner is at `chunk_min` (world).
    ///
    /// `renderer::solid_ranges_facing` decides which groups an eye can
    /// see; an eye far out along the beam sees precisely the faces whose
    /// normal points along it. Ten thousand blocks is far enough that a
    /// beam component of a sixth of a percent already puts the eye past
    /// a chunk's sixteen blocks, and when a component is smaller than
    /// that both groups on its axis are kept, which is the safe answer.
    pub fn group_eye(direction: Vec3, chunk_min: [f32; 3]) -> [f32; 3] {
        let centre = Vec3::from(chunk_min) + Vec3::new(8.0, 0.0, 8.0);
        (centre + direction * 10_000.0).into()
    }
}

#[cfg(test)]
#[path = "shadow_tests.rs"]
mod tests;
