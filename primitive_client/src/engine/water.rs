//! **What colour water is**, in one place, because two things have to
//! agree about it and they run on different processors.
//!
//! The *surface* is painted by the fragment shader, per face, out of a code
//! the mesher packed (`worldgen::water_climate_of`, `WaterTint::code`). The
//! *murk* -- the colour a swimmer's distance lands on, which is also what
//! the sky pass paints under water -- is one colour a frame, worked out
//! here on the CPU and handed over as the fog colour (`fog::Fog`).
//!
//! They were allowed to disagree once, and the note where `fog` used to
//! keep its one underwater colour says what that looked like: the far bed
//! and the underside of the surface standing out of the water as flat
//! bright bands. So the palette is written once, here, and
//! `the_shader_paints_the_water_this_file_mixes` holds the shader's copy of
//! it to these numbers.
//!
//! ## What the colour is made of
//!
//! Three things, in this order:
//!
//! * **The climate**, as two smooth fields and never as a biome -- see
//!   `worldgen::water_climate_of` for why a classification would draw a
//!   line across the water at every boundary. One axis is how cold the
//!   water is; the other is what is suspended in it, peat at one end and
//!   rock flour at the other.
//! * **How deep the column under the face is**, which is the one the eye
//!   reads first: a sea is dark because you are looking down twenty
//!   blocks of it, and the same water two cells deep over sand is bright.
//!   The mesher already counts this per face (`liquid_depth_below`).
//! * **The sky on it**, which is a highlight and not a wash. See
//!   `WATER_SHEEN` in shader.wgsl.
//!
//! ## The numbers are linear albedo, and the picture is divided out
//!
//! `assets/textures/terrain/water.png` is one blue with a ripple in it
//! (`WATER_MEDIAN` is its middle, in linear light). The shader multiplies
//! a texel by the tint the vertex carries, so the tint handed over is
//! `body / WATER_MEDIAN`: the picture's *deviation* from its own middle
//! survives as the ripple, and the colour is entirely this file's. The
//! alternative -- a tint near one over a picture that already decides the
//! hue -- is what the water had, and it is why a marsh could not be brown:
//! reaching brown from that blue wanted a red multiplier of fourteen, and
//! a multiplier of fourteen turns the ripple into stripes.

use glam::Vec3;

/// **What a water surface gives back of what is over it**: the row
/// ОТРАЖЕНИЯ В ВОДЕ, and the step `WATER_REFLECT` is compiled into the
/// terrain shader at (`engine::opt::water_reflections`).
///
/// Four steps in one row rather than an on/off row and a quality row
/// beside it, for the reason `lamp_shadow::FireShadows` is one row: "off"
/// is the bottom of the same scale, and a quality row that does nothing
/// while its switch is off is a row a player steps and sees nothing move.
///
/// What each step is -- the owner's four, after "отражения должны отражать
/// небо и мир, а не просто цвет" -- and what it adds over the one below
/// (`engine::reflection` has the passes, and what each was measured at):
///
/// * `Off` (ВЫКЛ) -- one colour by Fresnel: the horizon's, as the water
///   had at its plainest. Arithmetic on the fragment, nothing read.
/// * `Sky` (НЕБО) -- the real sky, clouds, sun and stars, in the mirrored
///   direction: one small picture of the sky's upper half taken each frame
///   by the sky's own shader (`reflection::DOME_SIZE`), one fetch a
///   fragment, and the sun's glitter on it.
/// * `Screen` (ЭКРАН) -- what is on the screen, mirrored: a ray marched
///   through the world as it was drawn before the water, falling back to
///   the sky where it leaves the frame. A break in the main pass and a
///   copy of its colour and depth.
/// * `Full` (ПОЛНОЕ) -- the world drawn again, mirrored in the water's
///   plane, into a picture of its own at half the size; the screen's ray
///   and then the sky wherever the water is not on that plane.
///
/// **A phone is offered the first two only** (`offered`): the two above
/// them break a tile renderer's pass and store and reload every tile of
/// colour and depth -- the cost `heat_haze` is refused there for -- and the
/// last draws the world twice. They would fit its texture units
/// (`a_phone_with_the_gles_minimum_can_bind_every_array` counts them): the
/// reason is the frame, not the binding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Reflections {
    Off,
    Sky,
    /// **`full` in a file is this step and not the one now called that**:
    /// a file written before there were four steps said `full` for "the
    /// sky with the sun on it", which was the desktop's default, and the
    /// desktop's default is now this. Read as the top step, every desktop
    /// that never touched the row would have started drawing the world
    /// twice on the day it updated.
    #[default]
    #[serde(alias = "full")]
    Screen,
    /// Written `world`, for the reason `Screen` reads `full`.
    #[serde(rename = "world")]
    Full,
}

impl Reflections {
    /// Every step, cheapest first, as the row walks them.
    pub const ALL: [Reflections; 4] = [Reflections::Off, Reflections::Sky, Reflections::Screen, Reflections::Full];

    /// The number the shader's `WATER_REFLECT` is compiled at.
    pub fn level(self) -> u32 {
        match self {
            Reflections::Off => 0,
            Reflections::Sky => 1,
            Reflections::Screen => 2,
            Reflections::Full => 3,
        }
    }

    /// The steps this build offers: all four on a desktop, and on a phone
    /// the two that leave its pass alone. See the type's note.
    pub fn offered() -> &'static [Reflections] {
        Self::offered_on(cfg!(target_os = "android"))
    }

    /// `offered`, for either kind of device, so a desktop test can hold
    /// the phone's answer.
    pub fn offered_on(phone: bool) -> &'static [Reflections] {
        if phone {
            &Self::ALL[..2]
        } else {
            &Self::ALL
        }
    }

    /// The default for either kind of device: the sky on a phone and the
    /// screen on a desktop, the owner's two.
    pub fn default_on(phone: bool) -> Reflections {
        if phone {
            Reflections::Sky
        } else {
            Reflections::Screen
        }
    }

    /// The nearest step at or under this one that a device offers: a phone
    /// handed a desktop's file draws the sky, not a pass it never offered.
    pub fn offered_or_below(self, phone: bool) -> Reflections {
        let offered = Self::offered_on(phone);
        *offered.iter().rev().find(|step| step.level() <= self.level()).unwrap_or(&offered[0])
    }

    /// Walked, not wrapped, for the reason `Setting::Lighting` gives, over
    /// what this build offers.
    pub fn step(self, delta: i32) -> Self {
        self.step_on(delta, cfg!(target_os = "android"))
    }

    /// `step`, for either kind of device.
    pub fn step_on(self, delta: i32, phone: bool) -> Self {
        let offered = Self::offered_on(phone);
        let here = self.offered_or_below(phone);
        let at = offered.iter().position(|step| *step == here).unwrap_or(0) as i32;
        offered[(at + delta).clamp(0, offered.len() as i32 - 1) as usize]
    }

    /// Whether the sky's upper half is taken into a picture each frame.
    pub fn takes_the_sky(self) -> bool {
        self.level() >= Reflections::Sky.level()
    }

    /// Whether the frame breaks its pass before the water and copies the
    /// world drawn so far, which is what the screen's ray reads.
    pub fn reads_the_screen(self) -> bool {
        self.level() >= Reflections::Screen.level()
    }

    /// Whether the world is drawn a second time, mirrored.
    pub fn draws_the_mirror(self) -> bool {
        self == Reflections::Full
    }
}

/// The middle of `terrain/water.png`, in linear light.
///
/// The picture is 16x16 of one blue, dithered by a few values either way;
/// this is the colour 36 of its 256 texels are exactly and all of them are
/// within a few per cent of. sRGB (57, 107, 190) through the transfer
/// curve the atlas is sampled with (`Rgba8UnormSrgb`).
///
/// **It is a divisor and not a colour anybody chose.** If the picture is
/// ever redrawn, this number moves with it, and nothing else in the file
/// does -- which is the whole reason it is written down separately rather
/// than folded into eight constants.
const WATER_MEDIAN: Vec3 = Vec3::new(0.041, 0.147, 0.509);

/// **Deep water, cold**: a northern sea. Dark, and grey rather than blue --
/// the channels sit closer together than anywhere else in the palette,
/// which is what "grey" is. A player who swims north should be able to see
/// that the water got colder without being told.
const WATER_DEEP_COLD: Vec3 = Vec3::new(0.014, 0.038, 0.115);
/// **Deep water, warm**: the open sea in the tropics. Darker than the old
/// water and far more saturated -- blue is three quarters of it against a
/// fifth for green, where the picture alone was a third.
///
/// **Both ends of this axis are blue, deliberately.** The turquoise a
/// player expects of the tropics is a *shallow* colour and lives in
/// `WATER_SHOAL_TROPIC`; putting it here instead made every temperate lake
/// half tropical, because a temperate climate sits around 0.55 on this
/// axis and not at its end.
const WATER_DEEP_WARM: Vec3 = Vec3::new(0.012, 0.070, 0.330);

/// **What two cells of water over a bed does to the colour**, as a
/// multiplier, anywhere in the world: brighter, and greener than the
/// column it came off.
///
/// Short path, so little is absorbed; and what little colour there is
/// comes back off the bed rather than out of the depth. This is the term
/// that makes a shore read as a shore.
const WATER_SHOAL: Vec3 = Vec3::new(1.60, 1.90, 1.35);
/// The same, in water warm enough to be a lagoon.
///
/// **This is the tropical turquoise, and it is the one colour in the
/// palette that is a place rather than a climate.** Green is lifted three
/// times against blue's one and a half, which is what turns the shallows
/// over white sand that particular colour. Reached through a curve on the
/// warmth (`WATER_TROPIC_FROM`..`WATER_TROPIC_FULL`) so that it is the
/// tropics and not merely "the warm half of the map".
const WATER_SHOAL_TROPIC: Vec3 = Vec3::new(2.40, 3.20, 1.55);
/// How many cells of column it takes for the shoal to be gone: one cell is
/// all of it, six is none.
///
/// Six and not twenty, because this is the bed showing through and the bed
/// stops showing long before the water stops getting darker -- the far
/// half of that is `liquid_depth_below` through the alpha, which already
/// closes the window with depth.
const WATER_SHOAL_CELLS: f32 = 5.0;

/// **Peat, warm**: a marsh. Tea over a bed of dead leaves.
///
/// Red above green above blue, which is what brown is and what no amount
/// of tinting the old blue picture could reach.
const WATER_PEAT_WARM: Vec3 = Vec3::new(0.045, 0.030, 0.012);
/// **Peat, cold**: a bog. The same water with less light and less life in
/// it -- darker, and nearer olive than tea.
const WATER_PEAT_COLD: Vec3 = Vec3::new(0.026, 0.020, 0.011);

/// **Rock flour, warm**: a tarn high enough for the melt to carry powder,
/// in country that is not itself frozen. Green and blue level with each
/// other, which is turquoise, and both well up -- the point of flour is
/// that it *scatters*, so this water is brighter than clear water and you
/// can see less through it.
const WATER_FLOUR_WARM: Vec3 = Vec3::new(0.045, 0.150, 0.185);
/// **Rock flour, cold**: straight glacier melt. The same turquoise with
/// the light taken out of it.
const WATER_FLOUR_COLD: Vec3 = Vec3::new(0.038, 0.130, 0.170);

/// Where the shoal starts turning tropical, on the warmth axis, and where
/// it has finished.
///
/// **A long ramp with a late start, and both halves of that were forced.**
/// Starting at the cold end put a third of the lagoon colour into every
/// temperate pond and the water came out teal, which is precisely the
/// "голубая" this palette was rewritten to get away from. Making the ramp
/// *short* instead -- 0.60 to 0.88, which is what it first was -- fixed
/// that and broke the other end: the chill axis has thirty-two steps, so a
/// short ramp crosses it in three, and three steps of a green lifted three
/// times is a band drawn along a warm shore. Long and late does both.
const WATER_TROPIC_FROM: f32 = 0.45;
/// See `WATER_TROPIC_FROM`.
const WATER_TROPIC_FULL: f32 = 1.00;

/// Where the peat has stopped mattering, in cells of column under the
/// face.
///
/// **A marsh is shallow and a bay is not**, and that is the whole of how
/// this palette tells them apart without asking the continent spline --
/// see `worldgen::water_climate_of`. Ten cells, so a wet coast is brown
/// in its creeks and its mudflats and blue off the beach, and the change
/// between them is the shelf rather than a line.
const WATER_PEAT_SHALLOW: f32 = 2.0;
/// See `WATER_PEAT_SHALLOW`.
const WATER_PEAT_DEEP: f32 = 10.0;

/// How bright the murk is, as luminance.
///
/// The colour a swimmer's distance lands on is the *medium's own light*
/// and not how dark its albedo happens to be, so the water's hue is
/// brought to one level here rather than used at strength. The level is
/// the luminance the old flat `UNDERWATER` teal had, so a temperate lake
/// is exactly as bright to swim in as it was and only its colour moved.
const MURK_LEVEL: f32 = 0.137;
/// How far the murk is pulled toward its own grey.
///
/// Scattering is not a filter: a long look through water mixes in light
/// that came off everything, which washes the hue out. Without this a
/// swimmer in a marsh sat inside a saturated orange, which reads as a
/// bug rather than as peat.
///
/// **Three tenths of the way, and it was a quarter** -- "под водой рендер
/// слишком синий, сделай реалистичнее". A quarter left open water a
/// saturated royal blue to swim in, a colour no lake is from inside: what
/// a diver sees is a pale, greyed teal, because the light in the water has
/// been scattered off silt and plankton and every other thing in it.
const MURK_GREY: f32 = 0.3;
/// **The green a clear water is from inside**, as a hue at the murk's own
/// level: what is left of daylight after a few metres of water has taken
/// the red out of it and plankton has added its own. Clear water's murk is
/// pulled toward it by `MURK_TEAL`; peat and rock flour keep their own
/// colour, which is the whole of what tells a bog from a glacier lake.
///
/// Rejected: changing the surface palette (`WATER_DEEP_*`). A lake seen
/// from the shore *is* blue -- it reflects the sky and the eye looks down a
/// long column -- and the shader's `water_body` is held to those numbers by
/// a test for a reason. Inside the water there is no sky to reflect.
const MURK_TEAL_HUE: Vec3 = Vec3::new(0.30, 1.0, 0.85);
/// How far clear water's murk is pulled toward [`MURK_TEAL_HUE`].
const MURK_TEAL: f32 = 0.65;
/// How far a swimmer sees in the clearest water, as a share of
/// `settings::underwater_fog_distance`, and in the murkiest (`clarity`).
const CLEAR_SIGHT: f32 = 1.2;
const MURKY_SIGHT: f32 = 0.5;
/// How much of the light one cell of water over the eye takes away, as an
/// e-fold rate, and the least that is left however deep. Twenty cells down
/// the water is half as bright as at the surface, and the floor keeps a
/// trench from becoming a cave: there is no lamp down there, but there is
/// still the light coming down through the water.
const DARKER_PER_CELL: f32 = 0.035;
const DEEPEST_LIGHT: f32 = 0.3;

/// Rec. 709 luminance, the same weights the shader's air perspective uses.
const LUMA: Vec3 = Vec3::new(0.2126, 0.7152, 0.0722);

/// Steps of the chill axis and of the silt axis in a packed climate. Must
/// match `WATER_CHILL_STEPS` and `WATER_SILT_STEPS` in shader.wgsl, and
/// their product must fit in `mesh::WATER_CLIMATE_MASK`. See
/// `WaterTint::code` for why they are not the same number.
const CHILL_STEPS: u32 = 32;
/// See [`CHILL_STEPS`].
const SILT_STEPS: u32 = 512;
const _: () = assert!(CHILL_STEPS * SILT_STEPS - 1 <= crate::engine::mesh::WATER_CLIMATE_MASK);

/// The water of one place: what the climate made of it, and how much of it
/// there is under the face -- or under the swimmer.
///
/// Two smooth axes and a count of cells; see the module note for what each
/// does. The pair is what the vertex carries as a byte and what the fog
/// carries as a colour, which is why it is a type rather than two floats
/// passed around.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaterTint {
    /// 0 tropical, 1 polar. `1 - temperature`, lapse rate included.
    pub chill: f32,
    /// 0 peat, 0.5 carrying nothing, 1 rock flour. See
    /// `worldgen::water_climate_of`.
    pub silt: f32,
    /// Cells of water under this face, as `mesh::liquid_depth_below`
    /// counts them: 1 is a face with nothing under it.
    pub depth: f32,
}

impl WaterTint {
    /// Plain water: temperate, carrying nothing, a few cells deep.
    ///
    /// **What a tool photographs in when it has no world to ask.**
    /// `renderer::draw_scene` is handed meshes and a camera and no
    /// generator, so it cannot know what water its camera is in; a tool
    /// that stands its eye in a marsh or a glacier lake says so with
    /// `draw_scene_in_water`, or it photographs the right surface over the
    /// wrong murk.
    pub const PLAIN: WaterTint = WaterTint { chill: 0.45, silt: 0.5, depth: 4.0 };

    /// The water of a column, from the generator both sides share.
    pub fn of_column(
        world: &primitive_shared::worldgen::WorldGen,
        gx: i32,
        gz: i32,
        surface_y: i32,
        depth: f32,
    ) -> Self {
        let (chill, silt) = world.water_climate(gx, gz, surface_y);
        WaterTint { chill, silt, depth }
    }

    /// **The water round a swimmer's head**, for the fog.
    ///
    /// The climate comes from the generator, because a climate is a
    /// property of a place; **how much water there is comes from the
    /// blocks the client actually holds**, because a player may have dug
    /// the pond themselves and the murk has to follow what is there rather
    /// than what the generator would have made. Counted downward from the
    /// eye and capped exactly as the mesher caps a lid's column
    /// (`mesh::MAX_WATER_DEPTH`) -- past two dozen cells nothing in the
    /// palette moves.
    pub fn around_the_eye(
        world: &primitive_shared::worldgen::WorldGen,
        block_at: impl Fn(i32, i32, i32) -> Option<primitive_shared::types::BlockId>,
        eye: glam::Vec3,
    ) -> Self {
        let (gx, gy, gz) = (eye.x.floor() as i32, eye.y.floor() as i32, eye.z.floor() as i32);
        let mut depth = 0u32;
        while depth < crate::engine::mesh::MAX_WATER_DEPTH
            && block_at(gx, gy - depth as i32, gz)
                .is_some_and(primitive_shared::types::is_liquid)
        {
            depth += 1;
        }
        Self::of_column(world, gx, gz, gy, depth.max(1) as f32)
    }

    /// The climate as a vertex carries it: fourteen bits in the
    /// coordinate word (`mesh::WATER_CLIMATE_SHIFT`), thirty-two steps of
    /// chill and five hundred and twelve of silt.
    ///
    /// **Not the byte the foliage tint uses, and not a square grid, and
    /// both of those are arithmetic rather than taste.**
    ///
    /// The byte first: fifteen steps an axis is invisible on grass
    /// because the grass palette is a hue shift over a picture that is
    /// already green. The water palette is the whole colour, and it runs
    /// from a marsh brown to an open blue -- one fifteenth of that moves
    /// the blue channel further than the channel is wide at the brown
    /// end, which is a band drawn across a marsh every dozen blocks.
    ///
    /// Then the shape: the two axes are not the same size *in colour*.
    /// Silt carries brown at one end and turquoise at the other with
    /// clear water in the middle, so it spends its steps over two
    /// half-ranges and needs four times what chill does -- chill only
    /// slides one blue along to another. 32 by 512 is the split that
    /// leaves both under four values out of 255 a step in sRGB, which is
    /// inside the dither already in the picture.
    ///
    /// The depth is not in here: it rides in the same word, counted in
    /// cells, because it is a fact about the *column* and not about the
    /// climate -- one body of water has one climate and a different depth
    /// at every face of it.
    pub fn code(&self) -> u32 {
        let quantise = |v: f32, steps: u32| {
            (v.clamp(0.0, 1.0) * (steps - 1) as f32).round() as u32
        };
        quantise(self.chill, CHILL_STEPS) * SILT_STEPS + quantise(self.silt, SILT_STEPS)
    }

    /// The pair back out of the byte, as the shader reads it.
    ///
    /// Quantised, so this is not the exact climate that went in -- which
    /// is the point: this is what the *picture* is painted from, and a
    /// test that compares the shader's colour with an unquantised one
    /// would be comparing two different waters.
    ///
    /// The decoder, mirroring what the shader does, as `mesh::Vertex`'s
    /// decoders do: nothing at run time reads it and the tests that walk
    /// the palette for seams do.
    #[allow(dead_code)]
    pub fn from_code(code: u32, depth: f32) -> Self {
        let index = code.min(CHILL_STEPS * SILT_STEPS - 1);
        WaterTint {
            chill: (index / SILT_STEPS) as f32 / (CHILL_STEPS - 1) as f32,
            silt: (index % SILT_STEPS) as f32 / (SILT_STEPS - 1) as f32,
            depth,
        }
    }

    /// **The colour of the water itself**, in linear light, before any
    /// light falls on it and before the sky is reflected in it.
    ///
    /// This is the function the shader's `water_body` is a copy of, and
    /// `the_shader_paints_the_water_this_file_mixes` is what holds the two
    /// together.
    pub fn body(&self) -> Vec3 {
        let warmth = 1.0 - self.chill.clamp(0.0, 1.0);
        let silt = self.silt.clamp(0.0, 1.0);
        // Peat below the middle of the axis, flour above it, and nothing
        // at all in the middle -- which is why this is two half-ranges and
        // not a mix across one square. A square would have put the average
        // of brown and turquoise in the middle, and the average of brown
        // and turquoise is mud.
        let flour = (silt * 2.0 - 1.0).clamp(0.0, 1.0);
        // ...and peat only in water shallow enough to be a marsh. See
        // `WATER_PEAT_SHALLOW`.
        let peat = (1.0 - silt * 2.0).clamp(0.0, 1.0)
            * (1.0 - ramp(WATER_PEAT_SHALLOW, WATER_PEAT_DEEP, self.depth));

        let clear = WATER_DEEP_COLD.lerp(WATER_DEEP_WARM, warmth);
        let mut body = clear.lerp(WATER_PEAT_COLD.lerp(WATER_PEAT_WARM, warmth), peat);
        body = body.lerp(WATER_FLOUR_COLD.lerp(WATER_FLOUR_WARM, warmth), flour);

        // The bed, showing through what little column there is.
        let shallow = (1.0 - (self.depth - 1.0) / WATER_SHOAL_CELLS).clamp(0.0, 1.0);
        let tropic = ramp(WATER_TROPIC_FROM, WATER_TROPIC_FULL, warmth);
        let shoal = Vec3::ONE.lerp(WATER_SHOAL.lerp(WATER_SHOAL_TROPIC, tropic), shallow);
        body * shoal
    }

    /// The tint a vertex hands the fragment shader: the body colour with
    /// the picture's own middle divided out. See the module note.
    ///
    /// The shader does this division itself, at the end of `water_body`,
    /// so nothing on the CPU needs the answer -- what needs it is the
    /// tools and the tests, which print and check the number the GPU is
    /// actually going to multiply by.
    #[allow(dead_code)]
    pub fn over_the_picture(&self) -> Vec3 {
        self.body() / WATER_MEDIAN
    }

    /// **What a long look through this water lands on**: the fog colour of
    /// a submerged frame, and the colour the sky pass paints there.
    ///
    /// Not the surface colour -- looking *through* water is a longer path
    /// than looking *at* it, and it is the medium's own scattered light
    /// rather than its albedo, so the hue is the water's and the
    /// brightness is fixed (`MURK_LEVEL`).
    ///
    /// **Clear water is teal from inside**, pulled toward
    /// [`MURK_TEAL_HUE`] by as much of it as is clear (neither peat nor
    /// flour): a bog stays brown and a glacier lake milky. Every colour
    /// mixed here is at `MURK_LEVEL`, so the brightness is exactly what it
    /// was and only the hue and its saturation moved.
    pub fn murk(&self) -> Vec3 {
        let level = |c: Vec3| c * (MURK_LEVEL / c.dot(LUMA).max(1e-5));
        if murk_as_before() {
            return level(self.body()).lerp(Vec3::splat(MURK_LEVEL), 0.25);
        }
        let hue = level(self.body());
        let teal = hue.lerp(level(MURK_TEAL_HUE), MURK_TEAL * self.clear_share());
        teal.lerp(Vec3::splat(MURK_LEVEL), MURK_GREY)
    }

    /// How much of this water carries nothing: one in open water, nought
    /// in a marsh's peat or a glacier's flour -- the same two half-ranges
    /// `body` mixes, and the same shallow-only rule for the peat.
    fn clear_share(&self) -> f32 {
        let silt = self.silt.clamp(0.0, 1.0);
        let flour = (silt * 2.0 - 1.0).clamp(0.0, 1.0);
        let peat = (1.0 - silt * 2.0).clamp(0.0, 1.0) * (1.0 - ramp(WATER_PEAT_SHALLOW, WATER_PEAT_DEEP, self.depth));
        (1.0 - flour) * (1.0 - peat)
    }

    /// **How far a swimmer sees in this water**, as a share of the setting
    /// (`settings::underwater_fog_distance`): further in a clear sea, a
    /// few paces in a bog or a river thick with flour. It was one distance
    /// for every water, so a peat pool was as clear as a reef.
    pub fn clarity(&self) -> f32 {
        if murk_as_before() {
            return 1.0;
        }
        MURKY_SIGHT + (CLEAR_SIGHT - MURKY_SIGHT) * self.clear_share()
    }

    /// **How much of the day reaches `overhead` cells under the surface**:
    /// the murk a swimmer is in darkens as they go down, which it did not
    /// -- the bottom of a lake was as bright to swim in as the top.
    pub fn light_at_depth(overhead: f32) -> f32 {
        if murk_as_before() {
            return 1.0;
        }
        (-DARKER_PER_CELL * overhead.max(0.0)).exp().max(DEEPEST_LIGHT)
    }

    /// Cells of water over the eye, counted up from it to the surface and
    /// capped as `around_the_eye` caps the column under it.
    pub fn over_the_eye(
        block_at: impl Fn(i32, i32, i32) -> Option<primitive_shared::types::BlockId>,
        eye: glam::Vec3,
    ) -> f32 {
        let (gx, gy, gz) = (eye.x.floor() as i32, eye.y.floor() as i32, eye.z.floor() as i32);
        let mut over = 0u32;
        while over < crate::engine::mesh::MAX_WATER_DEPTH
            && block_at(gx, gy + 1 + over as i32, gz).is_some_and(primitive_shared::types::is_liquid)
        {
            over += 1;
        }
        over as f32 + (1.0 - eye.y.fract())
    }
}

/// Water's reflectance at normal incidence. Must match `WATER_F0` in
/// shader.wgsl, as the three below match theirs: see `Lid`.
const LID_F0: f32 = 0.02;
/// The ceiling on Fresnel for a surface with waves (`WATER_MIRROR`).
const LID_MIRROR: f32 = 0.8;
/// Light lost per block of the path through the column (`WATER_EXTINCTION`).
const LID_EXTINCTION: f32 = 0.75;
/// The flattest a ray through the lid is taken to be (`WATER_GRAZE`).
const LID_GRAZE: f32 = 0.05;

/// **What a water lid seen from the air is made of**, as three shares of
/// what the eye gets back from one point of it: the sky it mirrors, the bed
/// it lets through, and the water's own colour in between. They sum to one.
///
/// The water lid in the shader's `shade_lit_sky` composes the pixel from these
/// shares -- `mirror` of the sky, `water` of the lit body colour, and the
/// rest (`bed`) left to the blend as the terrain under it -- and
/// `the_shader_composes_the_lid_from_the_numbers_this_file_reads` holds the
/// four constants to the shader's text. Written down here because "darker
/// the deeper" and "a mirror toward the horizon" are properties of these
/// shares, and a property can be tested where a picture cannot.
///
/// The CPU never draws water: nothing at run time reads this, the tests do.
#[derive(Clone, Copy, Debug, PartialEq)]
#[allow(dead_code)]
pub struct Lid {
    pub mirror: f32,
    pub bed: f32,
    pub water: f32,
}

impl Lid {
    /// The lid seen at `steep` -- the sine of the angle the eye's ray makes
    /// with the surface, one straight down -- over `depth` cells of water.
    #[allow(dead_code)]
    pub fn seen(steep: f32, depth: f32) -> Lid {
        let steep = steep.clamp(0.0, 1.0);
        let grazing = 1.0 - steep;
        let schlick = LID_F0 + (1.0 - LID_F0) * grazing.powi(5);
        let mirror = LID_MIRROR * schlick;
        let through = (-LID_EXTINCTION * depth.max(1.0) / steep.max(LID_GRAZE)).exp();
        Lid { mirror, bed: (1.0 - mirror) * through, water: (1.0 - mirror) * (1.0 - through) }
    }

    /// The colour of the lid over a bed of `bed` under a sky of `sky`, in
    /// linear light: what the blend leaves on the screen.
    #[allow(dead_code)]
    pub fn over(&self, sky: Vec3, body: Vec3, bed: Vec3) -> Vec3 {
        sky * self.mirror + body * self.water + bed * self.bed
    }
}

#[cfg(test)]
thread_local! {
    /// Set by a tool to draw the murk as it was before it was greyed, turned
    /// teal, made to darken with depth and to close in in murky water -- the
    /// "before" of `part_block_repro`, in the same binary.
    pub(crate) static MURK_AS_BEFORE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[inline]
fn murk_as_before() -> bool {
    #[cfg(test)]
    let before = MURK_AS_BEFORE.with(std::cell::Cell::get);
    #[cfg(not(test))]
    let before = false;
    before
}

/// The same Hermite ramp `worldgen::water_climate_of` and WGSL's
/// `smoothstep` are, so all three mean one curve.
fn ramp(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
#[path = "water_tests.rs"]
mod tests;
