//! Particles: a few hundred small things with a position, a velocity
//! and a lifetime.
//!
//! ## Why the game has one now
//!
//! Because everything it draws that is *small and moving* was faked
//! separately, and each fake was only ever right for the one thing it
//! was written for. The rain was eight sliding sheets, then four hundred
//! quads placed by a hash -- a pattern that moves rather than water that
//! falls, so it went through roofs, ignored the wind, and stopped dead
//! at the ground with nothing to show it had landed. A block coming
//! apart had nothing at all. Sparks over a fire had nothing at all.
//!
//! One pool answers all of it: **state, integrated**. A particle knows
//! where it is and where it is going; the world tells it when it has hit
//! something; the pool draws whatever is still alive as camera-facing
//! quads in the terrain vertex format, so it gets the same texture
//! array, the same fog and the same cutout pass as everything else.
//!
//! ## What it costs
//!
//! One `Vec` of plain data, an integration step per particle per frame,
//! and one block lookup for the ones that collide. Rain at full
//! intensity is about six hundred of them: a few hundred microseconds,
//! against a frame that spends milliseconds meshing chunks. There is a
//! hard cap (`MAX`) rather than a promise, because the one failure mode
//! a particle system has is being asked for a million of them.
//!
//! ## What it is not
//!
//! It is not on the GPU, and it does not need to be. A compute-shader
//! pool is the answer at a hundred thousand particles; at six hundred
//! the upload is smaller than one tree and the CPU step disappears into
//! the noise -- and the version that runs on the CPU is the version
//! whose collisions can ask the world a question.

use glam::Vec3;

use primitive_shared::lighting::LightMap;
use primitive_shared::types::BlockId;

use crate::engine::mesh::pack_light;
use crate::engine::texture::{FaceLayers, EXTRA_RAIN, EXTRA_SNOW};
use crate::logic::chunk_manager::ChunkManager;

/// One corner of a particle.
///
/// **Its own vertex, and the UV is why.** A terrain vertex packs its
/// texture coordinate into two bits -- corner to corner is all a block
/// face has ever needed -- and a chip of a broken block needs a
/// *sixteenth*: one texel of the block it came off, rather than the
/// whole picture of it shrunk to a speck. See `particles.wgsl`.
///
/// The same shape the hand and the dropped items use, so the shader
/// unpacks the light word the same way.
#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ParticleVertex {
    pub position: [f32; 3],
    pub uv: [f32; 2],
    /// Texture layer in the top half, the terrain's light word in the
    /// bottom.
    pub packed: u32,
    pub tint: [f32; 4],
}

impl ParticleVertex {
    pub const ATTRS: [wgpu::VertexAttribute; 4] = wgpu::vertex_attr_array![
        0 => Float32x3,
        1 => Float32x2,
        2 => Uint32,
        3 => Float32x4,
    ];

    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &Self::ATTRS,
        }
    }
}

/// The most particles alive at once.
///
/// A ceiling rather than a target: rain at full intensity asks for about
/// six hundred, and everything else in the game together asks for a few
/// dozen. What this stops is the pathological case -- a player breaking
/// a hundred blocks a second with a burst on each -- turning into a
/// frame-time cliff.
pub const MAX: usize = 1_200;

/// What a particle is a picture of.
///
/// A small enum rather than a texture layer, because the layer is not
/// the whole answer: a chip of stone is drawn from the block's own face,
/// and a raindrop is stretched along the way it is going while a spark
/// is square. The look decides both.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    /// A streak of rain, drawn long in the direction of travel.
    Rain,
    /// A flake, drawn square and small.
    Snow,
    /// What a drop leaves when it lands.
    Splash,
    /// A chip of a block, wearing **one texel** of that block's own
    /// texture.
    ///
    /// The texel is carried with it (`Particle::texel`) rather than
    /// picked at draw time, because a chip that resampled every frame
    /// would shimmer through the whole palette of the block as it fell.
    Chip(BlockId),
    /// A spark over a fire.
    Ember,
    /// A drop of blood off something that has just been hit.
    ///
    /// **Its own colour, not its own picture.** The atlas is 218 of 256
    /// block layers full and a new drawing costs one of them for ever;
    /// what a drop of blood needs from a texture is a round edge, and
    /// the snowflake already is one. So it wears the flake and a dark
    /// red tint, and the *shade* of red is carried per particle in
    /// `Particle::texel` -- see `BLOOD`. A single flat red reads as a
    /// swarm of identical dots, which is the same fault the chips of a
    /// broken block were written to avoid.
    Blood,
    /// What a drop of blood leaves where it lands: a mark on the
    /// ground that stays for the best part of a minute.
    ///
    /// **Not a block, and it never touches the world.** Blood is the
    /// client's own drawing of something the server told it happened,
    /// and writing a stain into the world would be the client inventing
    /// terrain -- it would have to be sent, saved, lit, meshed and
    /// broken, and it would still be gone the moment somebody rejoined.
    /// A particle is the whole of what a stain needs: a position, a
    /// lifetime and a quad.
    ///
    /// **The flake again, and no new layer.** The same trade blood and
    /// smoke already make (the atlas has a ceiling of 256 pictures):
    /// what a stain needs from a texture is a round blob with a soft
    /// edge, and the snowflake is one. What makes it a stain rather
    /// than a drop is the pose -- it lies flat on the ground instead of
    /// turning to face the camera -- and the palette, which is `BLOOD`
    /// darkened.
    Stain,
    /// A puff of smoke off a fire that is alight.
    ///
    /// **The snowflake again, under a different palette** -- the same
    /// trade blood makes and for the same reason: the atlas has a
    /// ceiling of 256 layers and what smoke needs from a picture is a
    /// round blob with a soft edge, which the flake already is. A dark
    /// grey over a nearly-white flake comes out the colour of woodsmoke,
    /// and the alpha is where the whole effect lives.
    ///
    /// Unlike everything else here it fades over the *whole* of its
    /// life rather than in the last fifth (see `Look::tint`), because a
    /// plume that held its opacity and then blinked would read as a
    /// string of grey beads rather than as smoke thinning out.
    Smoke,
    /// What a drop of blood becomes in water: a thin red cloud that spreads
    /// and is gone in about a second.
    ///
    /// **Reported as "кровь должно растворятся под водой".** A drop is a
    /// thing that falls through air, and in water it was the same drop
    /// falling at the same speed through the lake and laying its mark on the
    /// bed -- specks sinking like shot and a stain on the sand under two metres
    /// of water. Blood in water neither falls nor stays: it clouds. So a drop
    /// that is in water, born there or fallen in, stops being a drop
    /// (`Particles::update`), and so does a mark the water has come over.
    ///
    /// The flake again under the blood's own reds, and for the smoke's reason
    /// it swells and thins over the whole of its life rather than holding its
    /// colour and blinking out.
    Cloud,
    /// Broken white water over a rapid: a fleck thrown up off the surface
    /// and carried downstream on the current (`Particles::rapids`).
    ///
    /// **The flake once more, white and thin**, for the smoke's reason: what
    /// foam needs from a picture is a soft round blob, and the atlas has no
    /// layer to spare for one. What makes it foam is where it is born -- on
    /// the surface of water running faster than a swimmer -- and that it
    /// travels with the river, so a rapid reads from the bank as a white
    /// streak moving one way, which is the thing a player has to see before
    /// they decide not to swim there.
    Foam,
    /// **What a storm brings to hot dry country**: grit, blown nearly
    /// sideways (`weather::Precipitation::Dust`).
    ///
    /// The flake again, under the sand's own colour -- the same trade
    /// blood, smoke and foam make, and the atlas has not got cheaper. A
    /// pale brown blob with a soft edge, many of them, moving across
    /// rather than down, is a dust storm; nothing about it wants a
    /// picture of its own.
    Dust,
}

impl Look {
    /// Which layer of the texture array it wears.
    fn layer(self, layers: &FaceLayers) -> u32 {
        match self {
            Look::Rain | Look::Splash => layers.extra(EXTRA_RAIN),
            // The flake is a round blob with a soft edge, which is what
            // a drop of anything wants and what the rain's picture --
            // a straight streak seven texels tall -- is not.
            Look::Snow | Look::Blood | Look::Smoke | Look::Stain | Look::Cloud | Look::Foam | Look::Dust => {
                layers.extra(EXTRA_SNOW)
            }
            // **A spark is a dot of light, not a flame in miniature.** It
            // wore the flame's own picture, squeezed to a few hundredths of
            // a block -- and at that size the picture is still a picture:
            // a player saw the fire's texture flying up off the fire in
            // little squares. The soft round blob, tinted by `colour`
            // from yellow to a dying red, is what a spark is.
            Look::Ember => layers.extra(EXTRA_SNOW),
            // The top face, which is the one a player has been looking
            // at while they mined it.
            // ...except off a carcass, which has no picture of its own in
            // the block table: the chips are the animal's hide while it
            // wears one, and flesh once it has been skinned. The table's
            // picture for the row is a stand-in that costs no layer, and
            // it flew off a struck boar as pale flakes.
            Look::Chip(block) => match primitive_shared::animals::Species::of_carcass(block) {
                Some(species) if primitive_shared::animals::butchering_stage(block) == 0 => {
                    layers.animal(species, 0)
                }
                Some(_) => layers.layer_for_face(
                    primitive_shared::types::BLOCK_RAW_MEAT,
                    crate::engine::texture::FACE_TOP,
                ),
                None => layers.layer_for_face(block, crate::engine::texture::FACE_TOP),
            },
        }
    }

    /// The light word it is drawn with, or `None` for one taken from the
    /// cells it is in (`Particles::build_into`).
    ///
    /// **It was the open sky for everything but an ember**, on the reasoning
    /// that rain in a cave is rain that is not there. True of the rain, and
    /// wrong of everything that is not weather: a boar struck in a cave, a
    /// block broken down a mine and a blow inside a hut at noon were all drawn
    /// as bright as a field, red and grey specks glowing in the dark
    /// (`particle_repro`, the hut). So the weather keeps the sky -- it only
    /// falls where the sky is, and sampled it would go dark in the eaves it
    /// falls past -- an ember keeps its own light, and everything else is lit
    /// where it is, the way an animal or a dropped stack is.
    fn light(self) -> Option<u32> {
        match self {
            Look::Ember => Some(pack_light(15, 15, 3, 0)),
            Look::Rain | Look::Snow | Look::Splash | Look::Dust => Some(pack_light(15, 0, 3, 0)),
            _ => None,
        }
    }

    /// What its own colour does to the texture it wears, and how it
    /// fades. `fade` is one for most of a life and runs to zero at the
    /// end of it.
    ///
    /// `left` is the *whole* remaining fraction of the life, one at
    /// birth and zero at death, and only smoke reads it. Two ramps
    /// rather than one because they answer opposite complaints: a chip
    /// of stone that thinned out from the moment it was struck would
    /// never be seen at all, and a puff of smoke that held its opacity
    /// until the last fifth is a grey bead that vanishes.
    ///
    /// `shade` is `Particle::texel.0`, which only `Look::Blood` reads:
    /// see `BLOOD` for why a burst is four reds rather than one.
    fn tint(self, fade: f32, left: f32, shade: u8) -> [f32; 4] {
        match self {
            // **Dark, and never more than a third opaque.** Smoke has
            // to be legible against a bright sky and it must not become
            // a grey wall over the fire a player is crouched at
            // feeding: the plume works by many thin puffs overlapping,
            // and a single one you can see through is what makes the
            // stack of them read as volume rather than as a sticker.
            // Squared, so the puff spends most of its life on its way
            // out instead of being solid and then gone.
            Look::Smoke => {
                let [r, g, b] = SMOKE_GREYS[shade as usize % SMOKE_GREYS.len()];
                [r, g, b, SMOKE_ALPHA * left * left]
            }
            // **Opaque until it is gone**, rather than fading from the
            // first frame the way the water does. Blood that is
            // translucent for the whole of its half second reads as a
            // pink haze; what it should read as is specks, and then
            // nothing.
            Look::Blood => {
                let [r, g, b] = BLOOD[shade as usize % BLOOD.len()];
                [r, g, b, fade.min(1.0)]
            }
            // **Darker than the drop that made it, and it holds its
            // colour until it goes.** Blood on the ground is blood that
            // has soaked in: a stain drawn in the spray's own red reads
            // as wet paint, and one that thinned from the moment it
            // landed would never be seen at all -- these live the best
            // part of a minute and the player is usually looking
            // somewhere else for the first ten seconds of it. `fade` is
            // one for four fifths of a life and runs to zero over the
            // last fifth, which is a mark drying out rather than
            // blinking off.
            Look::Stain => {
                let [r, g, b] = BLOOD[shade as usize % BLOOD.len()];
                [
                    r * STAIN_DARKEN,
                    g * STAIN_DARKEN,
                    b * STAIN_DARKEN,
                    STAIN_ALPHA * fade.min(1.0),
                ]
            }
            // **Thin, and thinner as it spreads**: the blood's own reds,
            // lifted a little because most of a cloud has water between it
            // and the eye, never more than half opaque and squared like
            // smoke, so it spends its second on the way out.
            Look::Cloud => {
                let [r, g, b] = BLOOD[shade as usize % BLOOD.len()];
                [r * 1.3, g * 1.3 + 0.02, b * 1.3 + 0.02, CLOUD_ALPHA * left * left]
            }
            // **White, and thinning over its whole life** like a cloud:
            // a fleck of spray that held its opacity and blinked out
            // would read as confetti.
            Look::Foam => [0.93, 0.96, 1.0, FOAM_ALPHA * left],
            // A spark is hotter than the picture of a flame it is cut
            // from, and it dims to red as it dies rather than shrinking
            // to nothing while still yellow.
            Look::Ember => [1.0, 0.55 + 0.45 * fade, 0.25 * fade, fade],
            // Water takes a little of the sky rather than being grey.
            Look::Rain | Look::Splash => [0.72, 0.82, 1.0, 0.55 + 0.45 * fade],
            // Sand, and never solid: a grain you can see through is what
            // makes a thousand of them read as a haze blowing past
            // rather than as brown confetti.
            Look::Dust => [0.78, 0.68, 0.48, DUST_ALPHA * fade.min(1.0)],
            _ => [1.0, 1.0, 1.0, fade.min(1.0)],
        }
    }
}

/// One particle.
///
/// Plain data on purpose: the pool is a `Vec` of these and the step is a
/// loop over it, which is the layout that makes a few hundred of them
/// cost nothing.
#[derive(Debug, Clone, Copy)]
pub struct Particle {
    pub position: glam::DVec3,
    pub velocity: Vec3,
    /// Seconds left. A particle is dead at zero.
    pub life: f32,
    /// How long it started with, so the drawing can fade or shrink it.
    pub total: f32,
    /// Half-width, in blocks.
    pub size: f32,
    pub look: Look,
    /// Blocks per second per second, downward. Zero for smoke, full for
    /// a chip of stone.
    pub gravity: f32,
    /// How much speed is left after a second of flight, as a fraction.
    /// One for a stone chip, well under one for anything drifting.
    pub drag: f32,
    /// Which texel of its texture it wears, as a column and a row.
    ///
    /// Only a `Chip` reads it; everything else wears its whole picture,
    /// which for a raindrop or a spark *is* one small thing rather than
    /// a tiled surface.
    pub texel: (u8, u8),
    /// Does the world stop it?
    ///
    /// Off for most of them and on for the ones where it is the whole
    /// point: rain that fell through a roof was the thing that made the
    /// old sheet-of-rain read as a texture rather than as weather.
    pub collides: bool,
}

/// A lit fire the search has found, and when it next does something.
///
/// **Countdowns rather than a coin flipped every frame**, and that is
/// not a refinement -- it is the difference between the rate in the
/// constant and the rate on the screen. A per-frame trial against
/// `rate * dt` asks a three-shift generator for a rare event at a fixed
/// stride, and this one obliged by never producing one: a campfire
/// measured over four seconds at sixty frames threw *no* sparks where
/// twelve were due, and smoked at half the rate it was asked for. A
/// countdown emits exactly what it is given, at any frame rate, and
/// needs no generator at all.
struct Hearth {
    cell: (i32, i32, i32),
    /// Seconds until the next spark, and until the next puff of smoke.
    spark_in: f32,
    smoke_in: f32,
}

/// The two axes a camera-facing particle is laid out along, for this
/// camera: its right, and its up.
///
/// **The camera's own up, tilted with its pitch -- not the world's.** It was
/// `(camera.right_horizontal(), Vec3::Y)`: a quad standing upright in the
/// world and turning round the vertical to follow the player. Level with the
/// eye that faces the camera. Looked down on it does not: its height on the
/// screen goes with the cosine of the pitch, so at the pitch a player breaks
/// the block at their feet (about seventy degrees down) a chip was a third
/// of its height, and straight down a chip, a drop off the player's own chest
/// and a raindrop were hairlines or nothing -- the particles "drawn wrong" in
/// exactly the place a player looks at them hardest. `particle_repro`'s
/// `looking_at_the_feet` is the picture. Built from the aim rather than the
/// shaken view, because the shake is a fraction of a degree and a particle
/// that trembled with it would be a particle nobody could look at.
///
/// **One function, called by the frame and by every test and tool that
/// asks what the frame draws**, so that "what `lib.rs` passes" is a
/// thing a test can hold rather than a pair of arguments copied into
/// it and left behind when the call site changes.
pub fn billboard_axes(camera: &crate::engine::camera::Camera) -> (Vec3, Vec3) {
    let right = camera.right_horizontal();
    let up = right.cross(camera.forward()).normalize_or(Vec3::Y);
    (right, up)
}

/// The pool.
#[derive(Default)]
pub struct Particles {
    live: Vec<Particle>,
    /// The state of the cheap generator below. Not `rng::Rng` -- that
    /// lives in the server crate, and a scatter that is only ever looked
    /// at does not need a good one.
    seed: u32,
    /// Lit hearths near the player. See `find_hearths` for why a fire
    /// has to be remembered rather than rediscovered.
    hearths: Vec<Hearth>,
    /// How many columns of river surface `rapids` owes a look at: the
    /// fraction of a sample the last frame's rate left over, so the rate in
    /// `FOAM_SAMPLES_PER_SECOND` is the rate at any frame rate.
    foam_owed: f32,
    /// The player's own body at the water (`watch_the_body`): whether it
    /// was in the water last frame, and how fast it was going in the air
    /// before it.
    body_was_in_water: bool,
    body_falling: f32,
    /// Where and how hard the body last went into the water: what the
    /// plunge's sound is sized by and what a scenario asks. No particle is
    /// thrown for it -- see `watch_the_body`.
    pub last_body_splash: Option<(Vec3, f32)>,
}

/// How hard a body has to hit the water, in blocks a second, to count as a
/// plunge rather than a step in: about a two-block drop (`physics::GRAVITY`'s
/// 22, `v = sqrt(2 g h)`).
pub const PLUNGE_SPEED: f32 = 9.0;

impl Particles {
    pub fn new() -> Self {
        Self {
            live: Vec::with_capacity(256),
            seed: 0x1234_5678,
            hearths: Vec::new(),
            foam_owed: 0.0,
            body_was_in_water: true,
            body_falling: 0.0,
            last_body_splash: None,
        }
    }

    /// **The player's own body going into the water**, once a frame: where
    /// and how hard, on the frame the water is first touched
    /// (`last_body_splash`). The speed is the one it had in the air the
    /// frame before -- on the frame it touches, the water's drag has
    /// already taken some of it (`physics`'s quadratic drag), and a cliff
    /// would sound like a step.
    ///
    /// **No splash is thrown.** There was one, sized by the speed -- a ring
    /// of beads off the bank, a crown of sixty from a cliff -- and in the
    /// river's foam drawn as specks it read as a heap of ice cubes on the
    /// water; the owner looked at it and said "убери всплески". The plunge
    /// is heard (`soundscape`'s splash, sized by this speed) and felt (the
    /// body goes under as deep as the fall says), not drawn.
    pub fn watch_the_body(&mut self, player: &crate::logic::physics::Player) {
        if player.in_water && !self.body_was_in_water && !player.flying {
            let horizontal = player.velocity.with_y(0.0).length();
            let speed = self.body_falling.max(horizontal * 0.5);
            let surface = player.position.as_vec3() + Vec3::Y * player.submersion;
            self.last_body_splash = Some((surface, speed));
        }
        if !player.in_water {
            self.body_falling = (-player.velocity.y).max(0.0);
        }
        self.body_was_in_water = player.in_water;
    }

    /// How many are alive. Shown in the F3 panel, which is where a
    /// number like this earns its keep: "the frame rate fell and there
    /// are nine hundred particles" is a sentence somebody can act on.
    pub fn len(&self) -> usize {
        self.live.len()
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn is_empty(&self) -> bool {
        self.live.is_empty()
    }

    /// Drops one in, if there is room.
    ///
    /// Silently refused at the cap rather than making room: the
    /// alternative is evicting somebody else's particle, and a burst
    /// that deletes the rain is a burst that makes the weather flicker.
    pub fn emit(&mut self, particle: Particle) {
        if self.live.len() >= MAX {
            return;
        }
        self.live.push(particle);
    }

    /// A number in 0..1. Cheap, and repeatable only in the sense that it
    /// does not matter.
    fn random(&mut self) -> f32 {
        // xorshift32, which is three shifts and enough for a scatter.
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        (self.seed >> 8) as f32 / (1 << 24) as f32
    }

    fn between(&mut self, low: f32, high: f32) -> f32 {
        low + self.random() * (high - low)
    }

    /// One step: move everything, collide what collides, bury the dead.
    pub fn update(&mut self, chunks: &ChunkManager, dt: f32) {
        let dt = dt.clamp(0.0, 0.1);
        // Splashes are collected and added after the loop: a particle
        // cannot push into the list it is being iterated out of.
        let mut splashes: Vec<Particle> = Vec::new();
        // ...and so are the marks blood leaves, for the same reason and
        // one more: a stain is given a size, a shade and a turn out of
        // the generator, which lives in the pool being iterated.
        let mut stains: Vec<Vec3> = Vec::new();

        for particle in &mut self.live {
            particle.life -= dt;
            if particle.life <= 0.0 {
                continue;
            }
            // **Blood in water clouds** -- see `Look::Cloud`. Asked of the
            // cell the drop is in before it moves, so one born under the
            // surface is a cloud from its first frame and one that falls in
            // stops where it crossed; a mark the water has come over goes the
            // same way. One lookup a drop and a mark: a drop already asks the
            // world where it is going, and there are `STAIN_MAX` marks at most.
            if matches!(particle.look, Look::Blood | Look::Stain) && liquid_at(chunks, particle.position.as_vec3()) {
                dissolve(particle);
            }
            // **A mark goes with the floor it lies on.** A stain is laid on a
            // face and then never asked about it again, so the body it fell
            // on being taken up, or the block under it broken, left a red
            // disc hanging in the air for the rest of its forty seconds. One
            // lookup a mark, and there are `STAIN_MAX` of them at most.
            if particle.look == Look::Stain
                && !blood_lands_in(chunks, particle.position.as_vec3() - Vec3::Y * (STAIN_LIFT + 0.01))
            {
                particle.life = 0.0;
                continue;
            }
            particle.velocity.y -= particle.gravity * dt;
            if particle.drag < 1.0 {
                particle.velocity *= particle.drag.powf(dt);
            }
            let mut step = particle.velocity * dt;
            // **A flake flutters; a drop does not.** Snow fell as rain does,
            // in straight lines at a slower speed, and a slow straight line
            // is a streak of rain seen through a slow camera -- not a
            // snowfall. Each flake turns a small circle of its own on the
            // way down, at its own rate and from its own start (the two
            // bytes `texel` carries for a flake, which nothing draws), so a
            // field of them tumbles rather than marching. In the step and
            // not in the velocity: the wind and the drag stay what they
            // were, and the circle never adds up to a drift.
            if particle.look == Look::Snow {
                let age = particle.total - particle.life;
                let rate = FLUTTER_RATE.0 + (FLUTTER_RATE.1 - FLUTTER_RATE.0) * f32::from(particle.texel.1) / 255.0;
                let turn = age * rate * std::f32::consts::TAU + f32::from(particle.texel.0) / 255.0 * std::f32::consts::TAU;
                step += Vec3::new(turn.cos(), 0.0, turn.sin()) * (FLUTTER * dt);
            }
            let next = particle.position + step.as_dvec3();

            // **Water stops a raindrop and nothing else.** The
            // collision test asks `is_collidable`, and water is not --
            // a player swims through it -- so every drop of a shower
            // fell *through* the lake it was falling into and burst on
            // the bed, two metres down, where the splash is a pale
            // fleck under the surface. A lake in the rain is the one
            // place a shower is most obviously a shower, and it was the
            // one place nothing happened.
            //
            // Only the rain, and only the rain: a chip of stone
            // thrown into a pond should sink, which is what the
            // collidable test already says.
            let landed = particle.collides
                && match particle.look {
                    Look::Rain => surface_at(chunks, next.as_vec3()),
                    Look::Blood => blood_lands_in(chunks, next.as_vec3()),
                    _ => solid_at(chunks, next.as_vec3()),
                };
            if landed {
                match particle.look {
                    // A drop that lands *is* a splash: it stops being a
                    // drop and leaves two small ones where it hit. That
                    // is what makes rain read as falling on something
                    // rather than as passing in front of it.
                    Look::Rain => {
                        particle.life = 0.0;
                        for _ in 0..2 {
                            splashes.push(Particle {
                                position: particle.position,
                                velocity: Vec3::ZERO,
                                life: 0.22,
                                total: 0.22,
                                size: 0.05,
                                look: Look::Splash,
                                texel: (0, 0),
                                gravity: 6.0,
                                drag: 1.0,
                                collides: false,
                            });
                        }
                    }
                    // **A drop of blood that lands leaves a mark.**
                    // The same shape as the rain above -- the drop
                    // stops being a drop -- and it is where the whole
                    // effect comes from: nothing here has to know who
                    // was hurt or where the ground is, because the
                    // drops were already falling and the ground is
                    // whatever they hit. A stain emitted at the animal
                    // instead would need a downward search per blow and
                    // would still land inside the hillside the animal
                    // was standing against.
                    //
                    // Only if it came down on the *top* of something:
                    // see `landing_face`. A drop that hit a wall slides
                    // to a stop the way a chip of stone does.
                    Look::Blood => match landing_face(chunks, particle.position.as_vec3(), next.as_vec3()) {
                        Some(on) => {
                            particle.life = 0.0;
                            stains.push(on);
                        }
                        None => {
                            particle.velocity *= 0.25;
                            particle.velocity.y = 0.0;
                        }
                    },
                    // Everything else settles: it loses most of its
                    // speed against the surface and slides to a stop,
                    // which is what a chip of stone does.
                    _ => {
                        particle.velocity *= 0.25;
                        particle.velocity.y = 0.0;
                        continue;
                    }
                }
                continue;
            }
            particle.position = next;
        }

        self.live.retain(|particle| particle.life > 0.0);
        for at in stains {
            self.stain(at);
        }
        for splash in splashes {
            // Sideways, so two splashes from one drop are not one
            // splash drawn twice.
            let (x, z) = (self.between(-1.0, 1.0), self.between(-1.0, 1.0));
            let mut splash = splash;
            splash.velocity = Vec3::new(x * 1.2, self.between(1.0, 2.2), z * 1.2);
            self.emit(splash);
        }
    }

    /// Keeps the weather stocked around the player.
    ///
    /// **Emission is a rate, not a pattern.** The old rain was four
    /// hundred quads whose positions were a hash of their index -- the
    /// same drops every frame, moved. These are spawned above the player
    /// at a rate, fall on their own, and die where they land, so a roof
    /// keeps them off, wind blows them sideways, and what is under a
    /// tree is dry.
    /// What is falling, drawn.
    ///
    /// **Three of them now, and which one is the column's own business**
    /// (`weather::Precipitation`): the same storm is rain over the
    /// valley, snow over the peak and a wall of grit over the sand
    /// fifteen hundred blocks south, and a player who walks from one to
    /// the other watches it change. It used to be a `bool` for snow,
    /// which was two of the three.
    pub fn weather(
        &mut self,
        intensity: f32,
        falling: primitive_shared::weather::Precipitation,
        at: Vec3,
        wind: Vec3,
        dt: f32,
    ) {
        use primitive_shared::weather::Precipitation;
        if intensity <= 0.0 || falling == Precipitation::None {
            return;
        }
        let wanted = (RAIN_PER_SECOND * intensity * dt) as usize + 1;
        for _ in 0..wanted.min(64) {
            if self.live.len() >= MAX {
                return;
            }
            let (rx, rz) = (self.between(-1.0, 1.0), self.between(-1.0, 1.0));
            let (look, velocity, size, life) = match falling {
                Precipitation::Snow => (
                    Look::Snow,
                    Vec3::new(wind.x * 0.6, -SNOW_SPEED, wind.z * 0.6),
                    0.055,
                    CEILING / SNOW_SPEED,
                ),
                // Driven across rather than falling down: see `DUST_SPEED`.
                Precipitation::Dust => (
                    Look::Dust,
                    Vec3::new(wind.x * DUST_DRIVE, -DUST_SPEED, wind.z * DUST_DRIVE),
                    0.07,
                    CEILING / DUST_SPEED * 0.5,
                ),
                Precipitation::Rain | Precipitation::None => (
                    Look::Rain,
                    Vec3::new(wind.x, -RAIN_SPEED, wind.z),
                    0.035,
                    CEILING / RAIN_SPEED * 1.4,
                ),
            };
            let snowing = falling == Precipitation::Snow;
            let flutter = if snowing { ((self.random() * 255.0) as u8, (self.random() * 255.0) as u8) } else { (0, 0) };
            // Spawned in a ring above the player, high enough to be seen
            // falling and low enough that most of them land in sight -- and
            // **the ring is put upwind by half of what the wind will carry
            // the drop**, so that what the player is standing in is the
            // middle of the fall rather than its downwind edge.
            //
            // It used to be a ring straight overhead, which was right while
            // the wind was a two-and-a-half-block drift. Under the world's
            // real wind a drop crosses several blocks before it lands, and a
            // ring overhead meant the upwind half of the view was clear sky
            // in a downpour: the rain looked like it was starting a few
            // paces away, which is the one thing weather must not look like.
            let position = Vec3::new(
                at.x + rx * SCATTER - velocity.x * life * 0.5,
                at.y + CEILING,
                at.z + rz * SCATTER - velocity.z * life * 0.5,
            );
            self.emit(Particle {
                position: position.as_dvec3(),
                velocity,
                life,
                total: life,
                size,
                look,
                // A flake's own phase and rate of flutter (see `update`).
                texel: flutter,
                gravity: if snowing { 0.0 } else { 6.0 },
                drag: if snowing { 0.85 } else { 1.0 },
                collides: true,
            });
        }
    }

    /// A block coming apart: a handful of chips of it, thrown outward.
    pub fn block_broken(&mut self, at: (i32, i32, i32), block: BlockId) {
        let centre = Vec3::new(at.0 as f32 + 0.5, at.1 as f32 + 0.5, at.2 as f32 + 0.5);
        // **A tuft is not a block** ("при ломании маленького пучка травы
        // слишком много частиц"): a plant or a thing lying flat throws a
        // few, and smaller -- and the turf under a tuft is mown by the same
        // swing (`grass_cut`), which throws its own on top of these.
        let small = primitive_shared::types::is_cross(block) || primitive_shared::types::is_flat(block);
        let (count, scale) = if small { (CHIPS_SMALL, 0.7) } else { (CHIPS, 1.0) };
        for _ in 0..count {
            // Every number first, then the particle: the emitter borrows
            // the pool and the generator is part of it.
            let spread = Vec3::new(
                self.between(-0.5, 0.5),
                self.between(-0.5, 0.5),
                self.between(-0.5, 0.5),
            );
            let velocity = Vec3::new(
                self.between(-2.2, 2.2),
                self.between(1.5, 4.5),
                self.between(-2.2, 2.2),
            );
            let life = self.between(0.5, 1.1);
            let size = self.between(CHIP_SIZE.0, CHIP_SIZE.1) * scale;
            // **One texel of the block, picked per chip.** Whole-texture
            // chips read as a wall shrunk to a speck -- mortar lines and
            // all -- where what a broken block throws is *grit the
            // colour of the block*.
            let texel = (
                (self.random() * TEXTURE_GRID as f32) as u8,
                (self.random() * TEXTURE_GRID as f32) as u8,
            );
            self.emit(Particle {
                position: (centre + spread * 0.8).as_dvec3(),
                velocity,
                life,
                total: life,
                size,
                look: Look::Chip(block),
                texel,
                gravity: 16.0,
                drag: 1.0,
                collides: true,
            });
        }
    }

    /// **The grass cut off a turf** (`garden::MOWN`): a spray of green
    /// specks thrown up off its top, light enough to drift.
    ///
    /// The mow is a block change from turf to the same turf with one bit
    /// set, so `block_broken` -- which is for a cell that emptied -- never
    /// saw it, and the one thing a player's swing at a meadow did was swap
    /// the picture on one face. On a phone, which draws no blades by default
    /// (`settings::grass_reach`), that was the whole of it: "трава не
    /// ломается". So the cut throws what was cut, from where it stood.
    ///
    /// **Chips of the grass top's own picture**, not of the stubble left
    /// behind and not of a tuft's sprite (whose texels are mostly empty, so
    /// most chips would be holes): the green the eye had been looking at. Out
    /// of the top of the cell, low and short, slowed by the air -- a blade of
    /// grass flutters and a chip of stone does not.
    ///
    /// **Straw off the dry grounds** (`garden::carries_blades`): what flies
    /// off a mown savanna is the colour of its blades, the dry turf's top, and
    /// not the meadow's green -- the sandy soils' few blades are the same straw.
    pub fn grass_cut(&mut self, at: (i32, i32, i32), top: f32, turf: primitive_shared::types::BlockId) {
        let chip = if primitive_shared::types::block_kind(turf) == primitive_shared::types::BLOCK_GRASS {
            primitive_shared::types::BLOCK_GRASS
        } else {
            primitive_shared::types::BLOCK_DRY_TURF
        };
        let middle = Vec3::new(at.0 as f32 + 0.5, at.1 as f32 + top + 0.15, at.2 as f32 + 0.5);
        for _ in 0..GRASS_CUT {
            let spread = Vec3::new(self.between(-0.45, 0.45), self.between(0.0, 0.3), self.between(-0.45, 0.45));
            let velocity = Vec3::new(self.between(-1.4, 1.4), self.between(1.2, 2.8), self.between(-1.4, 1.4));
            let life = self.between(0.6, 1.2);
            let size = self.between(GRASS_CUT_SIZE.0, GRASS_CUT_SIZE.1);
            let texel = (
                (self.random() * TEXTURE_GRID as f32) as u8,
                (self.random() * TEXTURE_GRID as f32) as u8,
            );
            self.emit(Particle {
                position: (middle + spread).as_dvec3(),
                velocity,
                life,
                total: life,
                size,
                look: Look::Chip(chip),
                texel,
                gravity: 7.0,
                drag: 0.3,
                collides: true,
            });
        }
    }

    /// **Pebbles off a slope that is about to go** (`upheaval::Stage::Warning`
    /// for a landslide): a few grains of the slope's own earth trickling off
    /// the crown at `at`, the middle of the edge cell, and rolling down the
    /// face. The block's own texels, for `block_broken`'s reason -- a grain
    /// of turf is green and a grain of sand is sand -- and fewer and smaller
    /// than a broken block's, because a warning is a trickle and not a fall.
    /// The server says it again every few seconds while the warning stands,
    /// so a slope about to go is a slope that keeps shedding.
    pub fn pebbles(&mut self, at: glam::DVec3, block: BlockId) {
        for _ in 0..PEBBLES {
            let spread = Vec3::new(self.between(-1.2, 1.2), self.between(0.3, 0.5), self.between(-1.2, 1.2));
            let velocity = Vec3::new(self.between(-0.8, 0.8), self.between(0.0, 0.6), self.between(-0.8, 0.8));
            let life = self.between(0.9, 1.6);
            let size = self.between(0.03, 0.05);
            let texel = ((self.random() * TEXTURE_GRID as f32) as u8, (self.random() * TEXTURE_GRID as f32) as u8);
            self.emit(Particle {
                position: at + spread.as_dvec3(),
                velocity,
                life,
                total: life,
                size,
                look: Look::Chip(block),
                texel,
                gravity: 16.0,
                drag: 1.0,
                collides: true,
            });
        }
    }

    /// **Crumbs out of a mortar** (`logic::mortar`): the pestle pressing
    /// down throws a few bits of what is in the bowl up over the rim, in its
    /// own picture -- a fleck of leaf, a grain of ochre, a smear of paste --
    /// which fall back into the bowl or just past it. `at` is the middle of
    /// the bowl's hollow.
    ///
    /// Few and small, and short-lived: a stroke is most of a second and a
    /// bowl is pounded for half a minute, so what one stroke throws has to be
    /// gone before the next, or the bowl stands in a cloud of its own crumbs.
    pub fn crumbs(&mut self, at: glam::DVec3, block: BlockId) {
        for _ in 0..CRUMBS {
            let spread = Vec3::new(self.between(-0.15, 0.15), 0.0, self.between(-0.15, 0.15));
            let out = spread.normalize_or_zero();
            let velocity = Vec3::new(out.x * self.between(0.4, 0.9), self.between(1.0, 1.7), out.z * self.between(0.4, 0.9));
            let life = self.between(0.35, 0.6);
            let size = self.between(0.018, 0.03);
            let texel = ((self.random() * TEXTURE_GRID as f32) as u8, (self.random() * TEXTURE_GRID as f32) as u8);
            self.emit(Particle {
                position: at + spread.as_dvec3(),
                velocity,
                life,
                total: life,
                size,
                look: Look::Chip(block),
                texel,
                gravity: 9.0,
                drag: 0.6,
                collides: true,
            });
        }
    }

    /// **Dust off a sagging roof** (`upheaval::Stage::Warning` for a
    /// cave-in): a sift of the rock's own grit from the underside of the roof
    /// cell at `at`, drifting down through the gallery.
    ///
    /// **Chips and not `Look::Dust`**, though dust is what it is: the dust
    /// storm's look is lit by the sky (`Look::light`), and a sift of grit in
    /// a mine lit like a field at noon would be the one bright thing in the
    /// gallery -- the fault `particle_repro` was written to catch. A chip is
    /// lit where it is. What makes it dust rather than a broken block is that
    /// it is tiny, many, and falls slowly against the air.
    pub fn ceiling_dust(&mut self, at: glam::DVec3, block: BlockId) {
        for _ in 0..CEILING_DUST {
            let spread = Vec3::new(self.between(-1.5, 1.5), -0.52, self.between(-1.5, 1.5));
            let velocity = Vec3::new(self.between(-0.1, 0.1), self.between(-0.3, 0.0), self.between(-0.1, 0.1));
            let life = self.between(1.5, 2.6);
            let size = self.between(0.012, 0.024);
            let texel = ((self.random() * TEXTURE_GRID as f32) as u8, (self.random() * TEXTURE_GRID as f32) as u8);
            self.emit(Particle {
                position: at + spread.as_dvec3(),
                velocity,
                life,
                total: life,
                size,
                look: Look::Chip(block),
                texel,
                gravity: 1.6,
                drag: 0.35,
                collides: true,
            });
        }
    }

    /// **A fishing float on the water**: one chip of the rod's own picture,
    /// the texel its float is painted in ([`FLOAT_TEXEL`]), held where it is
    /// for a little over a frame and asked for again the next.
    ///
    /// A particle rather than a model, because a float is a speck at the
    /// distance a line is cast and everything a speck needs -- a position, a
    /// colour and the light where it is -- a chip already has. A model would
    /// be a new entry in the entity pass for a thing the server never sends.
    /// `dt` sets how long it lives, so a slow frame does not leave a gap in
    /// which the float blinks out.
    pub fn float(&mut self, at: Vec3, dt: f32) {
        let life = (dt * 2.0).clamp(0.03, 0.25);
        self.emit(Particle {
            position: at.as_dvec3(),
            velocity: Vec3::ZERO,
            life,
            total: life,
            size: 0.11,
            look: Look::Chip(primitive_shared::types::BLOCK_FISHING_ROD),
            texel: FLOAT_TEXEL,
            gravity: 0.0,
            drag: 1.0,
            collides: false,
        });
    }

    /// **The ring a fish makes taking the bait**: a few beads of water
    /// pushed out sideways off the float, thrown flat and low.
    ///
    /// Deliberately the catch's splash with the height taken out of it and
    /// a quarter of the beads: a dip has to be *seen* at forty paces and
    /// must not be mistaken for the fish coming out, which is the one loud
    /// thing fishing does.
    pub fn float_ring(&mut self, at: Vec3) {
        for _ in 0..5 {
            let angle = self.between(0.0, std::f32::consts::TAU);
            let speed = self.between(0.5, 1.1);
            let velocity = Vec3::new(angle.cos() * speed, self.between(0.15, 0.5), angle.sin() * speed);
            let life = self.between(0.25, 0.45);
            let size = self.between(0.04, 0.07);
            self.emit(Particle {
                position: at.as_dvec3(),
                velocity,
                life,
                total: life,
                size,
                look: Look::Foam,
                texel: (0, 0),
                gravity: 9.0,
                drag: 1.0,
                collides: false,
            });
        }
    }

    /// **A fish rising**: a ring of beads spreading flat over the water from
    /// where it broke the surface (`ServerMessage::FishRise`).
    ///
    /// Flat and slow, and wider than the float's own ring, because what a
    /// rise has to be is *seen from the bank* -- at twenty paces a ring
    /// that only ever reached a hand's width is a speck of light, and a
    /// speck of light on water is the sun. Beads on a circle rather than
    /// thrown at random: the circle is what the eye reads as a rise.
    pub fn rise_ring(&mut self, at: Vec3) {
        let beads = 14;
        let turn = self.between(0.0, std::f32::consts::TAU);
        for i in 0..beads {
            let angle = turn + i as f32 / beads as f32 * std::f32::consts::TAU;
            let speed = self.between(0.55, 0.7);
            let life = self.between(0.9, 1.3);
            let size = self.between(0.03, 0.05);
            self.emit(Particle {
                position: (at + Vec3::Y * 0.02).as_dvec3(),
                velocity: Vec3::new(angle.cos() * speed, 0.0, angle.sin() * speed),
                life,
                total: life,
                size,
                look: Look::Foam,
                texel: (0, 0),
                gravity: 0.0,
                drag: 1.0,
                collides: false,
            });
        }
    }

    /// **A fish clean out of the water**: a silver chip of a fish thrown up
    /// in an arc, and the splash it goes back into.
    ///
    /// A chip of the raw fish's own picture, for the float's reason
    /// ([`Particles::float`]): at the distance a leap is seen from, a fish
    /// is a bright speck with a fish's colour, and a model would be a new
    /// entity the server never sends for a quarter of a second of flight.
    pub fn leap(&mut self, at: Vec3) {
        let bearing = self.between(0.0, std::f32::consts::TAU);
        let life = 0.55;
        self.emit(Particle {
            position: at.as_dvec3(),
            velocity: Vec3::new(bearing.cos() * 1.2, 4.2, bearing.sin() * 1.2),
            life,
            total: life,
            size: 0.22,
            look: Look::Chip(primitive_shared::types::BLOCK_RAW_FISH),
            texel: (7, 7),
            gravity: 16.0,
            drag: 1.0,
            collides: false,
        });
        self.catch_splash(at);
        self.rise_ring(at);
    }

    /// The water breaking where a fish came up: a ring of foam thrown up off
    /// the float. The river's own spray (`Look::Foam`), so a catch is white
    /// water the way a rapid is.
    pub fn catch_splash(&mut self, at: Vec3) {
        for _ in 0..14 {
            let angle = self.between(0.0, std::f32::consts::TAU);
            let speed = self.between(0.6, 1.6);
            let velocity = Vec3::new(angle.cos() * speed, self.between(1.2, 2.6), angle.sin() * speed);
            let life = self.between(0.35, 0.7);
            let size = self.between(0.05, 0.1);
            self.emit(Particle {
                position: at.as_dvec3(),
                velocity,
                life,
                total: life,
                size,
                look: Look::Foam,
                texel: (0, 0),
                gravity: 9.0,
                drag: 1.0,
                collides: false,
            });
        }
    }

    /// A blow landing: a short spray of blood at the point of it.
    ///
    /// **Thrown in every direction rather than away from the attacker**,
    /// and that is not laziness -- it is what the client actually
    /// knows. An animal bleeds because the server said its hurt flash
    /// went up, and that message says who was hurt and not by whom or
    /// from where; the player bleeds off a `Health` message, which says
    /// even less. A spray with a direction in it would be a spray
    /// pointing somewhere invented, and a wrong direction reads worse
    /// than none: it says the blow came from over there, and it did
    /// not.
    ///
    /// Short and cheap on purpose. `BLOOD_DROPS` of them, gone in
    /// something under a second, because this is a thing that happens
    /// once a second while a wolf is on you and it must not be able to
    /// crowd the rain out of `MAX`.
    pub fn blood(&mut self, at: Vec3) {
        self.spray(at, BLOOD_DROPS);
    }

    /// `drops` drops of blood at `at`: the burst of a blow, or the one or
    /// two a cut drips. What `ServerMessage::Blood` becomes.
    ///
    /// **A drip is not a small burst.** A drop off a cut runs down and falls;
    /// thrown up and outward like a blow's it reads as a tiny spray every
    /// second, which is the fountain again at a lower rate. So anything short
    /// of half a blow's worth leaves at a fifth of the speed.
    ///
    /// Capped at a blow's worth: this comes off a socket, and a count there is
    /// a claim.
    pub fn spray(&mut self, at: Vec3, drops: usize) {
        let thrown = if drops * 2 >= BLOOD_DROPS { 1.0 } else { DRIP_THROW };
        for _ in 0..drops.min(BLOOD_DROPS) {
            let velocity = Vec3::new(
                self.between(-1.8, 1.8),
                self.between(0.6, 2.6),
                self.between(-1.8, 1.8),
            ) * thrown;
            // **Long enough to reach the ground, and no longer.**
            // It was 0.28..0.6, which was chosen when a drop's whole
            // job was to be a spray at the edge of vision -- and under
            // it two thirds of a burst died in mid-air, a metre up.
            // That is invisible while blood is only a spray and it is
            // the entire effect now that a drop leaves a mark where it
            // lands: half of the marks were simply never made. From a
            // chest a metre and a bit up, thrown upward first, the fall
            // takes about two thirds of a second at the gravity below.
            let life = self.between(0.5, 0.95);
            let size = self.between(0.028, 0.055);
            // The palette index rides in the texel, which is a field
            // only a chip reads. A second field on `Particle` for it
            // would be four bytes on every raindrop in a storm.
            let shade = (self.random() * BLOOD.len() as f32) as u8;
            self.emit(Particle {
                position: at.as_dvec3(),
                velocity,
                life,
                total: life,
                size,
                look: Look::Blood,
                texel: (shade, 0),
                // Heavier than a spark and lighter than a stone chip:
                // it should arc and land inside its own half second,
                // not hang in the air like smoke.
                gravity: 14.0,
                drag: 1.0,
                // It stops where it lands. A drop that fell through the
                // floor of the cave you were bitten in is the same
                // fault the rain was rebuilt to fix.
                collides: true,
            });
        }
    }

    /// One mark on the ground, where a drop of blood landed.
    ///
    /// **The budget is here and not in `MAX`.** Everything else in this
    /// pool lives for a moment; a stain lives for the best part of a
    /// minute, so it is the one look that accumulates, and a fight
    /// against a pack of wolves would otherwise spend the whole pool on
    /// the floor and stop the rain. At the ceiling the *faintest* stain
    /// is the one recycled -- the one nearest the end of its own fade,
    /// which is the only one that can disappear without anybody seeing
    /// it go. Refusing the new one instead would mean a blow that leaves
    /// no mark, which is the fault this whole thing exists to fix.
    fn stain(&mut self, at: Vec3) {
        let life = self.between(STAIN_LIFE.0, STAIN_LIFE.1);
        let size = self.between(STAIN_SIZE.0, STAIN_SIZE.1);
        let shade = (self.random() * BLOOD.len() as f32) as u8;
        // Which way round the blob is stamped. A flake is round and
        // eight of them stamped at the same angle still read as a
        // pattern -- the same reason a chip takes a random texel of its
        // block. It rides in the field only a chip reads, beside the
        // shade, so a stain costs no more bytes than a raindrop.
        let turn = (self.random() * 256.0) as u8;
        // **The whole mark has to fit on the face it landed on.**
        // Photographed on the plaza of the test world: a drop that
        // landed a few centimetres from the edge of the block the
        // player was standing on left a disc with a third of itself
        // hanging past the edge, over the drop to the grass below --
        // a decal in mid-air, which is exactly what `landing_face` is
        // careful not to make and what a quad wider than its own
        // clearance makes anyway. The pass has no way to clip one
        // surface to another, so the mark is nudged in instead: at most
        // a sixth of a block, only ever near an edge, and nobody can
        // tell a spatter from a spatter shifted by two texels.
        //
        // The reach of a *turned* square is its half-width by root two,
        // and the floor stops the clamp inverting if the sizes above
        // are ever opened up.
        let reach = (size * std::f32::consts::SQRT_2).min(0.49);
        let inside = |v: f32| {
            let cell = v.floor();
            v.clamp(cell + reach, cell + 1.0 - reach)
        };
        let at = Vec3::new(inside(at.x), at.y, inside(at.z));
        let mark = Particle {
            position: at.as_dvec3(),
            velocity: Vec3::ZERO,
            life,
            total: life,
            size,
            look: Look::Stain,
            texel: (shade, turn),
            // It has landed. Nothing moves it, nothing stops it again.
            gravity: 0.0,
            drag: 1.0,
            collides: false,
        };
        let mut standing = 0;
        let mut faintest = (usize::MAX, f32::MAX);
        for (index, particle) in self.live.iter().enumerate() {
            if particle.look != Look::Stain {
                continue;
            }
            standing += 1;
            if particle.life < faintest.1 {
                faintest = (index, particle.life);
            }
        }
        if standing >= STAIN_MAX {
            if faintest.0 != usize::MAX {
                self.live[faintest.0] = mark;
            }
            return;
        }
        self.emit(mark);
    }

    /// A spark off a fire. One at a time, called on a timer by whoever
    /// owns the fire.
    pub fn ember(&mut self, at: Vec3) {
        let life = self.between(0.6, 1.4);
        let offset = Vec3::new(self.between(-0.2, 0.2), 0.1, self.between(-0.2, 0.2));
        let velocity = Vec3::new(
            self.between(-0.3, 0.3),
            self.between(0.8, 1.8),
            self.between(-0.3, 0.3),
        );
        let size = self.between(0.03, 0.06);
        self.emit(Particle {
            position: (at + offset).as_dvec3(),
            velocity,
            life,
            total: life,
            size,
            look: Look::Ember,
            texel: (0, 0),
            // Rising, so gravity is *negative*: hot air is the whole
            // reason a spark goes up rather than down.
            gravity: -1.2,
            drag: 0.6,
            collides: false,
        });
    }

    /// A puff of smoke off a fire. One at a time, on a timer, like the
    /// sparks.
    ///
    /// **It starts above the flame, not in it.** A puff born inside the
    /// cell of the fire is a grey blob over the one thing in the scene
    /// a player is looking at when they are close enough to see the
    /// puff at all -- and the fire is a screen you open by looking at
    /// it. `mesh::FLAME_TOP` puts the tip of the flame at 0.98 of the
    /// cell, so birth just above that is smoke coming off the fire with
    /// nothing of the fire behind it.
    ///
    /// ...with `room` blocks of open air over the floor of its cell, and
    /// whether one was made.
    ///
    /// **The report: "if a block stands above a campfire it turns black".**
    /// A puff does not collide (see `collides` below), and it is lit by the
    /// light *in the cell it is in* (`entities::sampled_light`). Born at
    /// `SMOKE_BIRTH_HEIGHT` under a block, it was born inside that block --
    /// where the light is nought -- and rose through it for a second: a
    /// cloud of quads the size of a hand, a third opaque each and every one
    /// of them black, poking out of every face of the block over the fire.
    /// From standing height that is a block gone black, and it was.
    ///
    /// So the room is measured once a puff, which is one column read and
    /// not a lookup per particle per frame, and the puff is given no more
    /// life than it takes to reach the ceiling at its fastest. The rejected
    /// fix was collision for smoke, which is the budget the note on
    /// `collides` already refused; the other rejected fix was lighting smoke
    /// by the fire's own cell, which would have made the cloud bright
    /// instead of black and left it standing inside the block.
    ///
    /// `open` is whether the sky is over the fire (`headroom` found no
    /// ceiling at all): out of doors a puff lives longer and is born bigger,
    /// so the plume is a column somebody on a hill can see rather than a
    /// wisp somebody standing over it can. See `SMOKE_LIFE_OPEN`.
    fn smoke_under(&mut self, at: Vec3, room: f32, open: bool) -> bool {
        let (spans, sizes) = if open {
            (SMOKE_LIFE_OPEN, SMOKE_SIZE_OPEN)
        } else {
            (SMOKE_LIFE, SMOKE_SIZE)
        };
        // Where the tallest puff's top would be at the moment it is born.
        let swollen = sizes.1 * (1.0 + SMOKE_GROWTH);
        let clear = room - SMOKE_BIRTH_HEIGHT - swollen;
        if clear <= 0.0 {
            return false;
        }
        let life = self.between(spans.0, spans.1).min(seconds_to_rise(clear));
        let offset = Vec3::new(
            self.between(-0.16, 0.16),
            SMOKE_BIRTH_HEIGHT,
            self.between(-0.16, 0.16),
        );
        // Sideways speed is what makes a plume spread as it goes rather
        // than rise as a column: every puff leaves on its own slightly
        // different heading, and `drag` bleeds that off, so the cone
        // opens quickly near the fire and slowly above it.
        let velocity = Vec3::new(
            self.between(-0.45, 0.45),
            self.between(0.7, 1.2),
            self.between(-0.45, 0.45),
        );
        let size = self.between(sizes.0, sizes.1);
        // Which of `SMOKE_GREYS` this puff wears, carried in the field
        // only a chip reads -- the same seat blood's shade rides in,
        // and for the same reason: a fifth field on `Particle` would be
        // four bytes on every raindrop in a storm.
        let shade = (self.random() * SMOKE_GREYS.len() as f32) as u8;
        self.emit(Particle {
            position: (at + offset).as_dvec3(),
            velocity,
            life,
            total: life,
            size,
            look: Look::Smoke,
            texel: (shade, 0),
            // Negative, like a spark's, and gentler: smoke is buoyant
            // for as long as it is warm, and with the drag below this
            // settles at about a block a second -- a rise a player can
            // watch rather than a jet.
            gravity: -0.45,
            drag: 0.75,
            // **It does not collide, and that is a budget decision.**
            // Collision is a block lookup per particle per frame, and
            // this is the one particle in the game that lives for
            // seconds rather than for a moment. Smoke under a roof
            // going through it is a fault nobody has photographed; a
            // phone paying for a hundred lookups a frame is one that
            // shows up in every frame.
            collides: false,
        });
        true
    }

    /// The lit hearths this keeps a plume over: what the heat haze rises
    /// from too (`engine::haze`), so every fire with smoke over it has
    /// shimmer under the smoke and none has one without.
    pub fn hearth_cells(&self) -> impl Iterator<Item = (i32, i32, i32)> + '_ {
        self.hearths.iter().map(|hearth| hearth.cell)
    }

    /// Sparks and smoke over whatever is burning nearby.
    ///
    /// **Found by sampling, and then remembered.** The client has no
    /// list of fires -- they are blocks like any other -- and walking
    /// every cell around the player once a frame to look for one would
    /// cost more than the particles do. So a few columns are read each
    /// frame and every lit hearth in them is *kept*, in `hearths`,
    /// until it goes out or the player walks away from it.
    ///
    /// The memory is not an optimisation, it is the mechanism. Sampling
    /// alone made emission a coincidence: a fire occupies one cell out
    /// of the thousands in range, so the chance of any given frame
    /// picking it is under a percent, and the spark rate that reads as
    /// `EMBERS_PER_SECOND` in the source came out at about one spark
    /// every twenty seconds in the world -- which is why a lit campfire
    /// looked inert. With the cell held, the rate in the constant is
    /// the rate on the screen, and the smoke can be a steady plume
    /// instead of a stutter.
    pub fn fires(&mut self, chunks: &ChunkManager, at: Vec3, dt: f32) {
        self.find_hearths(chunks, at, dt);

        // Smoke lives for seconds, so a hamlet of fires could hold a
        // few hundred puffs at once. Counted once here rather than
        // capped per fire: what matters is the total on the screen and
        // the total in the vertex buffer.
        let mut smoking = self
            .live
            .iter()
            .filter(|particle| particle.look == Look::Smoke)
            .count();

        for index in 0..self.hearths.len() {
            let (x, y, z) = self.hearths[index].cell;
            let centre = Vec3::new(x as f32 + 0.5, y as f32, z as f32 + 0.5);
            let distance = (centre - at).length();

            self.hearths[index].spark_in -= dt;
            if self.hearths[index].spark_in <= 0.0 {
                self.ember(centre + Vec3::new(0.0, 0.35, 0.0));
                // Reset from now rather than by adding the interval on:
                // a fire that has been off screen for a minute owes no
                // minute of sparks, and paying them all in one frame is
                // a firework.
                let wait = self.wait_for(EMBERS_PER_SECOND);
                self.hearths[index].spark_in = wait;
            }

            // **Fewer puffs the further off the fire is.** A plume
            // forty metres away is a smudge a few pixels wide, and
            // paying full rate for it buys nothing an eye can see while
            // costing exactly as much as the fire at your feet. This is
            // the whole of the distance budget: emission, not culling,
            // so nothing ever pops -- a plume simply thins as you walk
            // away from it, which is what a plume does.
            self.hearths[index].smoke_in -= dt;
            if self.hearths[index].smoke_in > 0.0 {
                continue;
            }
            // **Is the sky over it?** Asked here rather than in
            // `smoke_under`, because the answer also sets the *rate*: an
            // open plume is taller and thinner (`SMOKE_LIFE_OPEN`), and a
            // tall plume emitted at the roofed rate is the same column of
            // smoke costing two and a half times the particles.
            let room = headroom(chunks, (x, y, z));
            let open = room >= SMOKE_HEADROOM_MAX as f32;
            let nearness = 1.0 - (distance / SMOKE_RANGE).clamp(0.0, 1.0);
            // **Green or wet fuel smokes harder** (`wildfire::SMOULDERING`,
            // set on the block by the server, which knows the fuel): the
            // plume a player sees is the room the server is filling.
            let smouldering = chunks.block_at(x, y, z).is_some_and(primitive_shared::wildfire::smoulders);
            let thick = if smouldering { primitive_shared::wildfire::SMOULDER_SMOKE } else { 1.0 };
            let outdoors = if open { SMOKE_OPEN_SHARE } else { 1.0 };
            let rate =
                SMOKE_PER_SECOND * thick * outdoors * (SMOKE_FAR_SHARE + (1.0 - SMOKE_FAR_SHARE) * nearness);
            let wait = self.wait_for(rate);
            self.hearths[index].smoke_in = wait;
            if distance <= SMOKE_RANGE && smoking < SMOKE_MAX {
                // **Only as far as the air goes.** See `headroom`: a
                // puff that would rise into a block is not born, or dies
                // under it, rather than being drawn black inside it.
                if self.smoke_under(centre, room, open) {
                    smoking += 1;
                }
            }
        }
    }

    /// White water on the rapids near the player: columns of river surface
    /// round `at` looked at a few dozen a second, and where the water there
    /// runs faster than `worldgen::RAPID_SPEED` a few flecks of foam thrown
    /// up off it and carried away on the current. `current` is
    /// `WorldGen::river_current`, which this module has no generator to ask.
    ///
    /// **Sampled, not searched.** The rapids are not remembered anywhere
    /// and need not be: a column picked at random that is a rapid throws
    /// foam, and over a second the columns picked cover the water in view,
    /// so a rapid is white and a lazy reach beside it is not -- for a couple
    /// of block reads a sample, and the generator only where there is
    /// water at the river's level with air over it.
    ///
    /// Rejected: whitening the water's own faces in the mesher. It is the
    /// better picture and a mesh that depends on the generator's current is
    /// a remesh of every river chunk whenever the rule is tuned, for a
    /// texture the atlas has no room for; this is forty lines and costs
    /// nothing where there is no river.
    pub fn rapids(&mut self, chunks: &ChunkManager, at: Vec3, current: impl Fn(f32, f32, f32) -> (f32, f32), dt: f32) {
        use primitive_shared::worldgen::{RAPID_SPEED, SEA_LEVEL};
        self.foam_owed = (self.foam_owed + dt.clamp(0.0, 0.1) * FOAM_SAMPLES_PER_SECOND).min(FOAM_SAMPLES_PER_SECOND);
        let surface = SEA_LEVEL - 1;
        while self.foam_owed >= 1.0 {
            self.foam_owed -= 1.0;
            let x = (at.x + self.between(-FOAM_RANGE, FOAM_RANGE)).floor() as i32;
            let z = (at.z + self.between(-FOAM_RANGE, FOAM_RANGE)).floor() as i32;
            let wet = chunks.block_at(x, surface, z).is_some_and(primitive_shared::types::is_liquid);
            let open = chunks.block_at(x, surface + 1, z).is_some_and(|b| !primitive_shared::types::is_liquid(b) && !primitive_shared::types::is_collidable(b));
            if !wet || !open {
                continue;
            }
            let (fx, fz) = (x as f32 + self.random(), z as f32 + self.random());
            let (cx, cz) = current(fx, surface as f32 + 0.5, fz);
            let speed = cx.hypot(cz);
            if speed < RAPID_SPEED || !speed.is_finite() {
                continue;
            }
            // Wilder the faster it runs: more flecks, thrown higher.
            let wild = (speed / RAPID_SPEED).min(2.5);
            for _ in 0..(FOAM_BURST as f32 * wild) as usize {
                let life = self.between(0.5, 1.1);
                let velocity = Vec3::new(
                    cx + self.between(-0.4, 0.4),
                    self.between(0.3, 0.9) * wild,
                    cz + self.between(-0.4, 0.4),
                );
                let position = Vec3::new(fx + self.between(-0.4, 0.4), surface as f32 + 0.9, fz + self.between(-0.4, 0.4));
                let size = self.between(0.06, 0.12) * wild.sqrt();
                self.emit(Particle {
                    position: position.as_dvec3(),
                    velocity,
                    life,
                    total: life,
                    size,
                    look: Look::Foam,
                    texel: (0, 0),
                    gravity: 4.0,
                    drag: 0.6,
                    collides: false,
                });
            }
        }
    }

    /// How long to wait before doing something that happens `rate`
    /// times a second.
    ///
    /// Jittered by a third either way, because two fires side by side
    /// on exact intervals spark in lockstep -- which reads as one fire
    /// with a stutter rather than as two.
    fn wait_for(&mut self, rate: f32) -> f32 {
        let jitter = self.between(0.66, 1.34);
        jitter / rate.max(0.01)
    }

    /// Keeps `hearths` up to date: forgets the ones that have gone out
    /// or been left behind, and reads a few columns looking for new
    /// ones.
    ///
    /// Columns rather than loose cells, and that is `ChunkManager`'s
    /// arithmetic rather than a preference: a single-cell lookup hashes
    /// the chunk position, while a column hashes once and then indexes.
    /// Reading thirteen cells of one column therefore costs about what
    /// one scattered cell costs, and a fire is a thing that stands on
    /// the ground -- so a column through the player's own band of
    /// heights is exactly the shape of the search.
    ///
    /// **A budget per second, not per frame**, for the reason every
    /// other emitter here is: a search that reads four columns a frame
    /// sweeps its circle three times faster at 60 fps than at 20, so a
    /// phone would find the fire ten seconds after a desktop did. The
    /// per-frame ceiling is there so a hitch asks for a burst rather
    /// than for a thousand columns at once.
    ///
    /// **Biased toward the player.** The offset is a uniform direction
    /// scaled by a *second* random number, which piles the samples up
    /// near the middle -- so the fire at your feet is found within a
    /// few frames and the one across the clearing takes a second or
    /// two, which is the order anybody notices them in.
    fn find_hearths(&mut self, chunks: &ChunkManager, at: Vec3, dt: f32) {
        let eye = at.y.floor() as i32;
        self.hearths.retain(|hearth| {
            let (x, y, z) = hearth.cell;
            // A burning pit kiln or log pile smokes as a hearth does
            // (`pit::smokes`), and without it a kiln alight for an hour
            // was a heap of glowing logs with no plume over it.
            let still_here = chunks.block_at(x, y, z).is_some_and(smokes);
            let dx = x as f32 + 0.5 - at.x;
            let dz = z as f32 + 0.5 - at.z;
            // A little further than the search, so a fire found at the
            // edge of it is not dropped and refound as the player
            // shifts their weight.
            still_here && dx * dx + dz * dz < FIRE_KEEP * FIRE_KEEP
        });

        let columns = ((COLUMNS_PER_SECOND * dt).ceil() as usize).min(COLUMN_BURST);
        for _ in 0..columns {
            if self.hearths.len() >= MAX_HEARTHS {
                return;
            }
            let reach = self.random();
            let x = (at.x + self.between(-FIRE_RANGE, FIRE_RANGE) * reach).floor() as i32;
            let z = (at.z + self.between(-FIRE_RANGE, FIRE_RANGE) * reach).floor() as i32;
            let Some(column) = chunks.column(x, z) else {
                continue;
            };
            for y in eye - FIRE_BELOW..=eye + FIRE_ABOVE {
                let here = column.block(y);
                if !smokes(here) {
                    continue;
                }
                let cell = (x, y, z);
                if self.hearths.iter().any(|known| known.cell == cell) {
                    continue;
                }
                // A fresh fire smokes at once rather than after a full
                // interval: a plume that took a second to start would
                // make walking into view of a camp look like the camp
                // lighting up as you arrived.
                let (spark_in, smoke_in) = (self.wait_for(EMBERS_PER_SECOND), 0.0);
                self.hearths.push(Hearth {
                    cell,
                    spark_in,
                    smoke_in,
                });
            }
        }
    }

    /// Appends every live particle to a terrain mesh, as quads facing
    /// the camera.
    ///
    /// `right` and `up` are the camera's own axes: a particle is a flat
    /// picture and the only orientation that never shows it edge-on is
    /// the one that faces the viewer. The rain is the exception and
    /// makes the case for the rest -- a drop is stretched along the way
    /// it is *going*, because that is what a falling drop looks like to
    /// an eye that cannot resolve it.
    ///
    /// **Measured from `origin`, the frame's render origin, like every
    /// other thing that reaches the card.** The particles live in world
    /// coordinates -- the collisions ask the world about them -- and the
    /// pass used to upload them that way, on the reasoning that its
    /// shader "uses `view_proj` directly". It does, and `view_proj` has
    /// since been built around the origin (`Camera::view_proj_about`),
    /// so a world position fed to it was drawn *the origin further on*.
    /// The origin is the player's own floored position from the first
    /// frame of a world, so every drop of blood, spark and raindrop was
    /// drawn the player's altitude straight up and the player's x and z
    /// across: seventy blocks overhead at a spawn near the middle of the
    /// map, and fogged out of sight anywhere else -- which is why the
    /// player saw blood in the sky "a couple of times" and not always.
    /// The shader's fog distance is measured against the origin-relative
    /// `camera_pos` too, so it was wrong in the same way and is right in
    /// the same way now.
    ///
    /// `right` and `up` are `billboard_axes` for the camera, which says why
    /// they are the camera's own tilted up and not the world's; `light` is the
    /// world's light map, which everything that is not weather or a spark is
    /// lit from (see `Look::light`).
    #[allow(clippy::too_many_arguments)]
    pub fn build_into(
        &self,
        origin: Vec3,
        right: Vec3,
        up: Vec3,
        layers: &FaceLayers,
        light: &LightMap,
        vertices: &mut Vec<ParticleVertex>,
        indices: &mut Vec<u32>,
    ) {
        for particle in &self.live {
            let layer = particle.look.layer(layers);
            let word = particle.look.light().unwrap_or_else(|| {
                let (sky, block) = crate::logic::entities::sampled_light(particle.position, light);
                pack_light(sky, block, 3, 0)
            });
            let centre = (particle.position - origin.as_dvec3()).as_vec3();

            // **Smaller as it goes**, rather than blinking off at full
            // size: the last fifth of a life is where a chip settles
            // into the grass and a splash soaks in.
            let fade = (particle.life / (particle.total * 0.2).max(1e-3)).clamp(0.0, 1.0);
            let left = (particle.life / particle.total.max(1e-3)).clamp(0.0, 1.0);
            // **Smoke goes the other way: it swells as it cools.** A
            // puff that shrank as it rose would read as a spark going
            // out, and the widening is most of what says a plume is
            // rising rather than sliding upward -- so the tail-end
            // shrink everything else uses is skipped for it, and the
            // fading is done entirely in the alpha.
            let size = match particle.look {
                Look::Smoke => particle.size * (1.0 + SMOKE_GROWTH * (1.0 - left)),
                // ...and blood in water spreads the same way, faster.
                Look::Cloud => particle.size * (1.0 + CLOUD_GROWTH * (1.0 - left)),
                // **A stain does not shrink as it goes.** The
                // tail-end shrink is a chip settling into the grass or
                // a splash soaking in, and both are things that are
                // *leaving*; a mark on the ground stays the size it
                // was made and dries out instead, which is done
                // entirely in the alpha. Shrinking one reads as the
                // ground healing over.
                Look::Stain => particle.size,
                _ => particle.size * fade,
            };
            let tint = particle.look.tint(fade, left, particle.texel.0);

            let (across, along) = match particle.look {
                Look::Rain => {
                    // Along its own path, and long: the streak is the
                    // drop's travel over the time an eye integrates.
                    let direction = particle.velocity.normalize_or_zero();
                    // **Across it in the picture**: square to the way it
                    // falls and to the way the camera looks. It was square to
                    // the world's up, which for straight rain is the fall
                    // itself, so the streak stood in the world like a fence
                    // post and was seen edge-on from above.
                    let toward = up.cross(right);
                    let across = direction.cross(toward);
                    if across.length_squared() > 1e-4 {
                        (across.normalize() * size, direction * -(size * 14.0))
                    } else {
                        // Falling straight down the line of sight: a streak
                        // seen end-on is a dot.
                        (right * size, up * size)
                    }
                }
                // **Flat on the ground, and it does not turn to face
                // anybody.** Every other particle here is a speck seen
                // from wherever the player happens to be, so facing the
                // camera is the one orientation that never shows it
                // edge-on. A stain is a mark *on a surface*: laid in
                // the camera's plane it stands up out of the ground and
                // spins as the player walks round it, which is the one
                // thing a stain must never do. So it is built in world
                // axes, turned about the vertical by its own angle --
                // see `Particles::stain`.
                Look::Stain => {
                    let turn = particle.texel.1 as f32 / 256.0 * std::f32::consts::TAU;
                    let (sin, cos) = turn.sin_cos();
                    (
                        Vec3::new(cos, 0.0, sin) * size,
                        Vec3::new(-sin, 0.0, cos) * size,
                    )
                }
                _ => (right * size, up * size),
            };

            // Which corner of the picture this particle wears. A chip
            // takes one texel of its block; everything else takes the
            // whole of its own small picture.
            //
            // **A chip is its texel's middle at all four corners**, not the
            // texel's square ("некоторые частицы видны только тонкой полоской
            // с краю"). Spread over the square, the corners sat on the
            // texel's edges: the frame is multisampled and this pass's
            // coordinate is not `centroid`, so a pixel on the quad's rim
            // read a little past the edge, in the next texel -- and the
            // trilinear minification of a speck a few pixels wide mixed the
            // neighbours in as well. A chip of a tuft's mostly empty picture
            // was cut away whole except that rim: a thin bright slice down
            // one side of nothing. One point is one colour, the one the chip
            // is, and with no change across the quad the sampler stays on
            // the full-size picture. A chip of an empty texel is now simply
            // not there.
            let (u0, v0, u1, v1) = match particle.look {
                Look::Chip(_) => {
                    let step = 1.0 / TEXTURE_GRID as f32;
                    let u = (particle.texel.0 as f32 + 0.5) * step;
                    let v = (particle.texel.1 as f32 + 0.5) * step;
                    (u, v, u, v)
                }
                _ => (0.0, 0.0, 1.0, 1.0),
            };

            let base = vertices.len() as u32;
            for &(dx, dy, u, v) in &[
                (-1.0f32, 1.0f32, u0, v0),
                (1.0, 1.0, u1, v0),
                (1.0, -1.0, u1, v1),
                (-1.0, -1.0, u0, v1),
            ] {
                let corner = centre + across * dx + along * dy;
                vertices.push(ParticleVertex {
                    position: [corner.x, corner.y, corner.z],
                    uv: [u, v],
                    packed: (layer << 16) | word,
                    tint,
                });
            }
            // Both windings, so a particle is there whichever side of it
            // the camera ends up on -- which for something this small
            // happens constantly as it tumbles past.
            indices.extend_from_slice(&[
                base,
                base + 1,
                base + 2,
                base,
                base + 2,
                base + 3,
                base,
                base + 2,
                base + 1,
                base,
                base + 3,
                base + 2,
            ]);
        }
    }
}

impl Particles {
    /// Puts every particle that has a water surface between it and the eye
    /// at the front of `indices`, and says how many indices that is.
    ///
    /// `indices` is what `build_into` wrote, from its start: twelve a
    /// particle, in the order of the pool. Anything written after them --
    /// the small life rides the same buffer -- is left where it is.
    ///
    /// **Why the particle pass is split round the water.** Water is blended
    /// and writes no depth, so a particle drawn after it is depth-tested
    /// against the ground alone -- and a speck on the far side of a surface
    /// passes that test and lands *on top of* the water, at full strength,
    /// as if nothing stood between. Under a lake in the rain that is every
    /// streak of the shower falling on the surface over the swimmer's head,
    /// drawn crisp and white across the underside of the water: the stripes
    /// a player reported under water ("под водой полосы какие то"). From the
    /// bank it is the blood clouding in the pond drawn over the pond.
    ///
    /// Three ways to put the water between them were weighed:
    ///
    /// * *Let the water write depth.* Then nothing behind a surface is drawn
    ///   at all, which is the bed of every lake, and the underside of the
    ///   sea seen by a swimmer is a lid over nothing.
    /// * *Draw every particle before the water.* Right for these, wrong for
    ///   all the rest: rain over a lake seen from the shore would have the
    ///   lake blended over it, the drops drowned in blue in mid-air.
    /// * **Split by side (chosen).** The eye and the particle each answer
    ///   one question -- under the drawn surface or not -- and the ones that
    ///   answer differently from the eye go before the water, so the water
    ///   is composited over them exactly as it is over the bed. One lookup a
    ///   particle, on a pool of a few hundred, and one more draw.
    ///
    /// Side rather than ray: a speck in an air pocket under a sea is on the
    /// eye's side by this test and behind water on the ray. That is a cave
    /// under a lake with a fire in it, seen from the lake, and it is drawn as
    /// it always was.
    pub fn behind_water_first(&self, chunks: &ChunkManager, eye: Vec3, indices: &mut [u32]) -> u32 {
        let eye_under = under_water_at(chunks, eye);
        let count = (self.live.len() * INDICES_PER_PARTICLE).min(indices.len());
        let (mut behind, mut rest) = (Vec::new(), Vec::new());
        for (particle, quad) in self.live.iter().zip(indices[..count].chunks(INDICES_PER_PARTICLE)) {
            if under_water_at(chunks, particle.position.as_vec3()) != eye_under {
                behind.extend_from_slice(quad);
            } else {
                rest.extend_from_slice(quad);
            }
        }
        let split = behind.len() as u32;
        behind.extend_from_slice(&rest);
        indices[..count].copy_from_slice(&behind);
        split
    }
}

/// The indices `build_into` writes for one particle: a quad, both windings.
const INDICES_PER_PARTICLE: usize = 12;

/// Is this point below the drawn surface of water?
///
/// Asked of the surface the mesher draws (`fluid::covers_with_above`)
/// rather than of the cell (`liquid_at`), because the question is which
/// side of that surface a thing is seen from: a raindrop stops at the top
/// of the cell it lands in, a hair above the water, and belongs on the
/// air's side of it.
pub fn under_water_at(chunks: &ChunkManager, at: Vec3) -> bool {
    let (x, y, z) = (at.x.floor() as i32, at.y.floor() as i32, at.z.floor() as i32);
    // Through the water a cell holds (`ChunkManager::wet_block_at`), which
    // the mesher draws in a flooded campfire's ring and a torch's cell.
    let Some(block) = chunks.wet_block_at(x, y, z) else {
        return false;
    };
    let above = chunks.wet_block_at(x, y + 1, z).unwrap_or(primitive_shared::types::BLOCK_AIR);
    primitive_shared::fluid::covers_with_above(block, above, at.y - y as f32)
}

/// Anything a raindrop bursts on: ground, or the top of water.
///
/// Its own function beside `solid_at` rather than a flag on it, because
/// the two questions are different and only one of them is about
/// standing on something.
fn surface_at(chunks: &ChunkManager, at: Vec3) -> bool {
    let (x, y, z) = (
        at.x.floor() as i32,
        at.y.floor() as i32,
        at.z.floor() as i32,
    );
    chunks.block_at(x, y, z).is_some_and(|block| {
        primitive_shared::types::is_collidable(block) || primitive_shared::types::is_liquid(block)
    })
}

/// Is there something solid at this point?
///
/// Unloaded chunks read as *empty* rather than as solid, which is the
/// opposite of what the animals do and right for the opposite reason: an
/// animal must not walk off the edge of the world, and a raindrop that
/// bursts on terrain that has not arrived is a splash in mid-air.
fn solid_at(chunks: &ChunkManager, at: Vec3) -> bool {
    let (x, y, z) = (
        at.x.floor() as i32,
        at.y.floor() as i32,
        at.z.floor() as i32,
    );
    chunks
        .block_at(x, y, z)
        .is_some_and(primitive_shared::types::is_collidable)
}

/// Is this a block a drop of blood stops on at all, at whatever its boxes are?
///
/// **Not on a body.** A dead player and a carcass are a part-height cube
/// to every rule that asks (half a cell for a body, three eighths for a
/// carcass) and a figure on its side to the eye (`mesh::drawn_as_model`).
/// A drop that met the cube left its mark on the cube's roof: a flat red
/// disc floating at the height of the figure's hip, through its arm and
/// its leg -- the owner, after a fight: "остается горизонтальной каплей
/// застревая в руках и ногах". The last blows of a fight are the ones that
/// fall on the body they made, so every death in a fight did it. Through
/// the cell, then, to the ground under it, where a mark shows round the
/// figure as blood under a body does, and is hidden by it where it is under
/// it. The same for anything else drawn as something other than its cube,
/// for the same reason: what the eye sees there is not the cube's roof.
fn blood_stops_on(block: BlockId) -> bool {
    primitive_shared::types::is_collidable(block) && !crate::engine::mesh::drawn_as_model(block)
}

/// The boxes of the block in the cell `at` is in that a drop stops on, in
/// world space: what a body would stand on there (`geometry::for_each_block_box`),
/// not the cell.
fn blood_boxes(chunks: &ChunkManager, cell: (i32, i32, i32), mut visit: impl FnMut([f32; 3], [f32; 3], BlockId)) {
    let Some(block) = chunks.block_at(cell.0, cell.1, cell.2) else {
        return;
    };
    if !blood_stops_on(block) {
        return;
    }
    let near = |dx: i32, dy: i32, dz: i32| {
        chunks.block_at(cell.0 + dx, cell.1 + dy, cell.2 + dz).unwrap_or(primitive_shared::types::BLOCK_AIR)
    };
    primitive_shared::geometry::for_each_block_box(block, cell.0, cell.1, cell.2, near, |min, max| visit(min, max, block));
}

/// Does a drop of blood stop at this point: is it inside the box of
/// something it stops on?
///
/// **The boxes, not the cell.** It asked whether the *cell* was collidable,
/// which is the cell's roof for every block -- and every generated slope is
/// lipped (`dig::lowered`, `worldgen::lips`): turf with a quarter or more
/// bitten off its top, the meadow drawn on what is left and its grass and
/// flowers let down onto it (`types::rest_drop`). A drop stopped at the
/// lip's roof, a quarter of a block over the grass, and laid its mark there:
/// "кровь летает в воздухе, если под ней трава". A frame of poles is the
/// same question asked of its poles, and a drop now falls between them.
fn blood_lands_in(chunks: &ChunkManager, at: Vec3) -> bool {
    let mut inside = false;
    blood_boxes(chunks, (at.x.floor() as i32, at.y.floor() as i32, at.z.floor() as i32), |min, max, _| {
        inside |= (0..3).all(|axis| at[axis] >= min[axis] && at[axis] <= max[axis]);
    });
    inside
}

/// The top of whatever a falling drop has just landed on, or `None` if
/// it did not land on a top at all.
///
/// **Where a mark on the ground is allowed to be.** `blood_lands_in`
/// answers "is this point inside something", which is all a drop needs to
/// stop and nowhere near enough to lay a decal: a drop that hit the *side*
/// of a boulder would put its stain on the boulder's roof, a metre above
/// where anything touched it, and one that hit a ceiling would put it
/// there too. So two things are asked. It has to have been going *down*
/// and to have crossed the top of a box during this step -- which is the
/// same as saying it came from the free air above -- and the mark is then
/// laid on that top rather than at the point of contact.
///
/// The box's top, not the cell's roof: a block that fills half its cell (a
/// path, a layer of ash, a slab), a turf lip bitten down a quarter, a step's
/// tread -- each is stood on at its own height, and that is the height a
/// body's collider is given (`geometry::for_each_block_box`), so a mark lies
/// where a boot would.
fn landing_face(chunks: &ChunkManager, from: Vec3, to: Vec3) -> Option<Vec3> {
    if to.y >= from.y {
        return None;
    }
    let cell = (to.x.floor() as i32, to.y.floor() as i32, to.z.floor() as i32);
    let mut top: Option<(f32, BlockId)> = None;
    blood_boxes(chunks, cell, |min, max, block| {
        let over = to.x >= min[0] && to.x <= max[0] && to.z >= min[2] && to.z <= max[2];
        if over && max[1] <= from.y && max[1] >= to.y && top.is_none_or(|(t, _)| max[1] > t) {
            top = Some((max[1], block));
        }
    });
    let (top, block) = top?;
    // **A frame is not a floor.** A drying rack is a full cell to
    // everything that asks "is this solid" -- the drop stops on it, the
    // player walks round it -- and it is four poles with daylight
    // between them (`mesh::rack_block`). Photographed on the plaza of
    // the test world: a mark laid on the top of a rack's cell is a red
    // disc bridging the gap between two poles with grass showing a
    // metre below it. `collision_depth` is the table's own answer to
    // "does this stand narrower than its cell", so it is what is asked.
    if primitive_shared::types::collision_depth(block).is_some() {
        return None;
    }
    // **Not under water.** A mark on a lake bed is the other half of what
    // `Look::Cloud` cures, and a drop that crossed the surface and the floor
    // in one step would otherwise still leave one.
    if chunks
        .block_at(cell.0, (top + STAIN_LIFT).floor() as i32, cell.2)
        .is_some_and(primitive_shared::types::is_liquid)
    {
        return None;
    }
    Some(Vec3::new(to.x, top + STAIN_LIFT, to.z))
}

/// Is this point in water, or anything else that flows? What a drop of blood
/// asks to know whether it is still a drop. See `Look::Cloud`.
fn liquid_at(chunks: &ChunkManager, at: Vec3) -> bool {
    chunks
        .block_at(at.x.floor() as i32, at.y.floor() as i32, at.z.floor() as i32)
        .is_some_and(primitive_shared::types::is_liquid)
}

/// A drop of blood, or a mark, in water: it stops being a drop and clouds.
///
/// Most of its speed goes into the water at once and what is left bleeds off
/// within a fraction of a second, so it spreads where it went in rather than
/// sinking. It keeps its shade, which rides in `texel.0` for a drop and a mark
/// alike.
fn dissolve(particle: &mut Particle) {
    particle.look = Look::Cloud;
    particle.velocity *= CLOUD_KEEPS;
    particle.gravity = 0.0;
    particle.drag = CLOUD_DRAG;
    particle.collides = false;
    particle.size = particle.size.max(CLOUD_SIZE);
    particle.life = CLOUD_LIFE;
    particle.total = CLOUD_LIFE;
}

/// What a drop of blood becomes in water. See `Look::Cloud`.
///
/// **About a second, and gone**: long enough that a blow landed on a fish or a
/// swimmer is seen, short enough that a fight in the shallows does not become a
/// red fog. It keeps a tenth of the speed it went in with, and `CLOUD_DRAG` is
/// what a whole second leaves of that; it grows to three and a half times its
/// size, starting no smaller than a small stain, and is never more than half
/// opaque -- a cloud, not a drop.
const CLOUD_LIFE: f32 = 1.0;
const CLOUD_KEEPS: f32 = 0.1;
const CLOUD_DRAG: f32 = 0.02;
const CLOUD_SIZE: f32 = 0.07;
const CLOUD_GROWTH: f32 = 2.5;
const CLOUD_ALPHA: f32 = 0.5;

/// How many columns of water round the player `Particles::rapids` looks at
/// a second, and how far out: two hundred and forty over a square
/// forty-eight blocks a side is every column in view looked at about once in
/// ten seconds -- and a rapid thirty blocks long and five wide is looked at
/// fifteen times a second and throws foam forty-odd times, which is a white
/// streak rather than a flicker, for five hundred block reads a second.
const FOAM_SAMPLES_PER_SECOND: f32 = 240.0;
const FOAM_RANGE: f32 = 24.0;
/// Flecks a rapid column throws at the rapid speed, more when faster.
const FOAM_BURST: usize = 3;
/// The most opaque a fleck of foam is: a speck of spray, not a snowball.
const FOAM_ALPHA: f32 = 0.75;

/// How many drops a second fall at full intensity.
///
/// Six hundred alive at a time, near enough: they live about a second
/// each. Enough to read as rain in the middle distance, which is the
/// only place rain is ever read.
const RAIN_PER_SECOND: f32 = 600.0;

/// How far out from the player they are scattered, and how far above.
const SCATTER: f32 = 9.0;
const CEILING: f32 = 11.0;

const RAIN_SPEED: f32 = 22.0;
const SNOW_SPEED: f32 = 1.8;
/// How fast a flake swings round its little circle, blocks a second, and
/// the range of turns a second one flake takes (`Particles::update`): a
/// third of the fall, so the path is a lazy corkscrew rather than a spring.
const FLUTTER: f32 = 0.6;
const FLUTTER_RATE: (f32, f32) = (0.35, 0.9);

/// How fast grit falls, and how hard the wind drives it.
///
/// **Slower down than snow and far faster across**: what makes a dust
/// storm read as one is that it goes past a player rather than down onto
/// them, and the wind it goes past in is the world's own
/// (`raft::wind`) -- the same wind that leans the smoke and fills the
/// sail, multiplied, because sand is carried and rain merely leans.
const DUST_SPEED: f32 = 1.2;
/// See `DUST_SPEED`.
const DUST_DRIVE: f32 = 3.5;
/// The most opaque a grain is. Thin: a haze is a thousand grains you can
/// see through, and one you cannot is brown confetti.
const DUST_ALPHA: f32 = 0.5;

/// How many chips a broken block throws. Twelve until the owner said
/// "частицы: меньше и мельче" -- a block coming apart read as a fountain.
const CHIPS: usize = 8;

/// ...and a plant or a thing that lies flat: a tuft is a pinch of blades,
/// and twelve chips of it, with the mown turf's own specks over them, was
/// thirty specks for a pinch.
const CHIPS_SMALL: usize = 3;

/// How big a chip is, half its width in blocks: two thirds of what it was
/// (0.045 to 0.085), grit rather than gravel.
const CHIP_SIZE: (f32, f32) = (0.03, 0.055);

/// How many specks a mown turf throws. Eighteen until "меньше и мельче":
/// a cut under every tuft broken made each swing at a meadow a burst.
const GRASS_CUT: usize = 8;

/// How big a speck of mown grass is: smaller than a chip, for its lightness.
const GRASS_CUT_SIZE: (f32, f32) = (0.025, 0.045);

/// How many grains a slope about to go sheds each time the server says so
/// (every few seconds while the warning stands): a trickle, a third of a
/// broken block's chips.
const PEBBLES: usize = 4;

impl Particles {
    /// **A drop of fat off a roast** (`logic::spit`): one chip of `block`'s
    /// picture -- the fat's cream -- let go under the piece and falling
    /// straight into the fire, where the spark it makes is the caller's.
    pub fn drip(&mut self, at: glam::DVec3, block: BlockId) {
        let life = self.between(0.3, 0.45);
        let texel = ((self.random() * TEXTURE_GRID as f32) as u8, (self.random() * TEXTURE_GRID as f32) as u8);
        let velocity = Vec3::new(self.between(-0.05, 0.05), -0.2, self.between(-0.05, 0.05));
        let size = self.between(0.02, 0.03);
        self.emit(Particle {
            position: at,
            velocity,
            life,
            total: life,
            size,
            look: Look::Chip(block),
            texel,
            gravity: 9.0,
            drag: 0.2,
            collides: true,
        });
    }

    /// **Sparks off a grindstone** (`logic::mortar`, a turn of the crank):
    /// a spray of embers thrown off the wheel where the edge is held to it,
    /// out along the way the rim is going -- toward the grinder and down --
    /// and falling, as hot steel dust does, rather than rising as a fire's
    /// sparks do. A wet stone throws fewer: the water quenches most of them
    /// before they are seen. `out` is the way the rim runs at that point.
    pub fn sparks(&mut self, at: glam::DVec3, out: Vec3, wet: bool) {
        let count = if wet { SPARKS / 3 } else { SPARKS };
        for _ in 0..count {
            let spread = Vec3::new(self.between(-0.6, 0.6), self.between(-0.3, 0.5), self.between(-0.6, 0.6));
            let velocity = (out * self.between(1.6, 3.0)) + spread;
            let life = self.between(0.2, 0.45);
            let size = self.between(0.012, 0.022);
            self.emit(Particle {
                position: at,
                velocity,
                life,
                total: life,
                size,
                look: Look::Ember,
                texel: (0, 0),
                gravity: 7.0,
                drag: 0.4,
                collides: true,
            });
        }
    }
}

/// How many sparks a dry turn of the grindstone throws: a sheaf, a
/// dozen-odd, which is what steel on sandstone looks like at a stride.
const SPARKS: usize = 14;

/// How many crumbs a pestle's press throws out of the bowl: a few, which
/// is what pounding looks like from a stride away. See `Particles::crumbs`.
const CRUMBS: usize = 5;

/// How many grains of grit a sagging roof sifts each time: many and tiny,
/// which is what reads as dust rather than as a block coming apart.
const CEILING_DUST: usize = 14;

/// How many drops one blow throws.
///
/// **Fewer than a broken block, and deliberately.** A block comes apart
/// once; a blow lands every time a wolf closes, and the burst has to be
/// something the eye reads at the edge of vision without becoming the
/// thing it is looking at. Eight is enough to be a spray and few enough
/// that a fight of a dozen blows is a hundred particles against a cap
/// of twelve hundred.
const BLOOD_DROPS: usize = 8;

/// How much of a blow's throw a drip off a cut leaves with. See
/// `Particles::spray`.
const DRIP_THROW: f32 = 0.2;

/// What blood is, as multipliers on the flake it wears.
///
/// **Four reds and not one.** A burst of identical dots reads as a
/// texture rather than as blood -- the same reason a chip of a broken
/// block takes one texel of it at random. Dark, because the flake is
/// very nearly white and a bright red over white is a cherry; the
/// darkest of these against the flake's 246,250,254 comes out about
/// 79,5,8, which is a colour blood is and a colour nothing else in this
/// game is.
///
/// Red first by a long way in every one of them, and there is a test
/// that says so: these are multiplied by a picture drawn in a colour
/// that was chosen for snow, and a palette that let the blue through
/// would be a spray of mauve.
const BLOOD: [[f32; 3]; 4] = [
    [0.32, 0.02, 0.03],
    [0.44, 0.04, 0.04],
    [0.58, 0.07, 0.06],
    [0.24, 0.01, 0.02],
];

/// How long a mark on the ground lasts, in seconds.
///
/// **Half a minute to three quarters of one**, which is the answer to
/// "seconds or minutes": long enough that a player who was bitten,
/// backed off and came back still finds the ground where it happened,
/// short enough that a week-old meadow is not a slaughterhouse. Nothing
/// remembers it -- walk away and come back and the marks are gone,
/// because they were never in the world (see `Look::Stain`).
///
/// Scattered rather than fixed, so the marks of one blow do not all
/// vanish in the same frame: eight dots blinking out together is a
/// thing the eye catches, eight fading over ten seconds is not.
const STAIN_LIFE: (f32, f32) = (28.0, 46.0);

/// How wide a mark is, as a half-width in blocks.
///
/// A hand's breadth to a foot across. Big enough to read from standing
/// height, small enough that the eight of one blow are a spatter rather
/// than a pool -- which is the difference between "something bled here"
/// and "a bucket of paint was dropped here".
const STAIN_SIZE: (f32, f32) = (0.055, 0.115);

/// How far a mark floats above the face it lies on.
///
/// **A fiftieth of a block, and the number is a depth-buffer decision.**
/// The particle pass tests depth with `Less` against the terrain that is
/// already drawn (it writes none of its own -- see `particle_pipeline`),
/// so a quad exactly in the ground's plane is a quad whose depth is
/// whatever the last bit of the arithmetic says, differently for every
/// pixel: it flickers, in patches, and moves as the player does. Lifted
/// it always wins. A fiftieth is a third of a texel -- far enough to
/// clear the noise at the far edge of a lit room, near enough that a
/// mark seen from a standing player's eye is on the floor and not
/// hovering over it.
const STAIN_LIFT: f32 = 0.02;

/// The most marks on the ground at once.
///
/// Sixty-four quads: a twentieth of `MAX` and about six blows' worth of
/// spatter. A cap on the *look* rather than on the pool, because this is
/// the one look here that outlives the moment it was made -- see
/// `Particles::stain` for what happens at the ceiling.
const STAIN_MAX: usize = 64;

/// How much darker a mark is than the spray that made it, and how
/// opaque it is at its strongest.
///
/// **Measured off the screen, not off the arithmetic.** At 0.55 the
/// marks photographed on the meadow at 130,48,43 -- a brick red, which
/// is what fresh paint looks like rather than what blood in grass looks
/// like. Two fifths brings them to 100-115 red: dark enough to read
/// as soaked in, light enough not to be a hole in the ground. (The
/// number that comes out of multiplying the palette by the flake is
/// half of that; whatever the pass does with the rest of it does the
/// same thing to every particle in the game, so the photograph is the
/// measurement that counts.)
///
/// Not fully opaque, so the grass and the grain of the ground read
/// through the mark and it lies *on* the floor instead of being a hole
/// cut in it.
const STAIN_DARKEN: f32 = 0.42;
const STAIN_ALPHA: f32 = 0.85;

/// How many texels across a block texture is, for the purpose of
/// picking one.
///
/// Sixteen, which is what the stock pack is. A pack drawn at 32 would
/// have its chips take one *quarter* of a texel each -- still a flat
/// colour off the right block, which is all a chip has to be, so this is
/// a constant rather than something threaded through from the texture
/// manager.
const TEXTURE_GRID: u32 = 16;

/// The texel of `tools/fishing_rod.png` the float is painted in: red, near
/// the hook end of the line. [`Particles::float`] wears it, so the float on
/// the water is the float in the pack.
pub const FLOAT_TEXEL: (u8, u8) = (14, 11);

/// How many columns are read a second when hunting for a fire, the most
/// one frame may ask for, how far out they reach, and how much of the
/// height around the player they cover.
///
/// Two hundred and forty columns of thirteen cells is about three
/// thousand block reads a second through two hundred and forty hash
/// lookups -- of the order the twelve scattered cells a frame this
/// replaced cost, and it sweeps a thirty-metre circle in under twenty
/// seconds while finding anything close in a fraction of one. See
/// `find_hearths` for the bias that buys the second half of that.
///
/// **The numbers were a clearing's and are now a hillside's.** Thirty
/// blocks out and five down was exactly enough to find the fire you are
/// standing beside, and it made "somebody is camped over there" a thing a
/// player could only learn by walking into the camp. Smoke is the one thing
/// in this game that says *there are other people* across a distance, and
/// from the top of a down -- which is thirty blocks over its folds
/// (`landforms::DOWNS_HEIGHT`) -- neither the range nor the band reached a
/// hearth in the valley at all.
///
/// Sixty-four out, forty down and eighteen up. The down is the deeper one on
/// purpose: a fire is nearly always *below* a player who can see far, because
/// seeing far is standing high. The circle is four and a half times the area,
/// so the sweep is paid for with the rate -- seven hundred columns a second
/// through seven hundred hash lookups, and the cells within a column are an
/// array walk, not a lookup each.
const COLUMNS_PER_SECOND: f32 = 700.0;
const COLUMN_BURST: usize = 48;
const FIRE_RANGE: f32 = 64.0;
const FIRE_BELOW: i32 = 40;
const FIRE_ABOVE: i32 = 18;

/// Does a fire in this block throw sparks and smoke? A lit hearth, a pit
/// kiln or a log pile burning (`pit::smokes`) -- and **anything alight**
/// (`wildfire::is_blazing`): a burning wall, a crown, the grass. Those had
/// no plume at all, so a wood on fire a hundred blocks off was invisible
/// by day, and the plume is the thing a fire is seen by across a valley.
///
/// The cost is the hearths' own and bounded the same way: `MAX_HEARTHS`
/// cells kept at once and `SMOKE_MAX` puffs alive. A wood on fire fills
/// the slots with whatever the sampling finds first, and as a tuft burns
/// out its slot goes to the next one, so the plume wanders over the fire
/// the way the fire does -- for no more puffs than the cap allows a camp.
fn smokes(block: BlockId) -> bool {
    primitive_shared::hearth::is_lit(block)
        || primitive_shared::pit::smokes(block)
        || primitive_shared::wildfire::is_blazing(block)
}

/// How far a fire found earlier is kept.
///
/// Wider than the search, and the gap is hysteresis: a fire sitting
/// exactly on the rim would otherwise be dropped and refound as the
/// player shifted their weight, and its plume would come and go.
const FIRE_KEEP: f32 = FIRE_RANGE + 4.0;

/// How many fires are kept at once.
///
/// A cap on the work, not on the world: eight is more than any camp has
/// and it bounds both the per-frame upkeep (one block read each) and
/// the particles, since every remembered fire is emitting.
///
/// **Sixteen since a wood can burn** (`smokes`): eight slots over a fire
/// of three hundred cells drew eight thin wisps, and from across a valley
/// that read as a camp, not a forest fire. The puffs are still capped by
/// `SMOKE_MAX` whatever this says, so a phone pays sixteen block reads a
/// frame for it and not one particle more than the cap.
const MAX_HEARTHS: usize = 16;

/// How often a fire throws a spark, and a puff of smoke.
///
/// **Both are now what they say.** Under the old sampler the effective
/// rate was the constant times the chance of the sample landing on the
/// fire's own cell, which was under a percent -- so six a second was
/// one every twenty seconds and a campfire threw no sparks at all. With
/// the cell remembered these are real rates, and they were turned down
/// to match: three sparks a second is a fire, six was a forge bellows.
const EMBERS_PER_SECOND: f32 = 3.0;
const SMOKE_PER_SECOND: f32 = 7.0;

/// How far a fire smokes, and how much of the rate is left at that
/// edge.
///
/// The plume has to be visible from across a clearing -- that is where
/// smoke earns its keep, as the thing that says somebody is camped over
/// there -- so the range is well beyond the sparks. What falls off with
/// distance is the *rate*: at the rim a fire emits a third as often,
/// which is a plume that still reads at the size it is drawn and costs
/// a third as many particles.
///
/// **`FIRE_KEEP` and not `FIRE_RANGE`**, because the search is a circle on
/// the ground and this is a distance through the air: a hearth found sixty
/// blocks out and thirty below is sixty-seven away, and measured against the
/// search's own radius it would be a fire the client remembers, draws sparks
/// on, and never smokes.
const SMOKE_RANGE: f32 = FIRE_KEEP;
const SMOKE_FAR_SHARE: f32 = 0.33;

/// The most puffs alive at once, over every fire together.
///
/// Smoke lives for seconds where everything else here lives for a
/// moment, so it is the one look that can accumulate. Ninety-six quads
/// is under a tenth of `MAX` and about a thousandth of what one chunk
/// of terrain draws, and it is the number a phone is being protected
/// from: a hamlet of eight fires cannot cost more than one.
const SMOKE_MAX: usize = 240;

/// How long a puff lasts, where it is born relative to the fire's cell,
/// how grey it is, how opaque at its strongest, and how much it swells
/// over its life.
///
/// The greys are multipliers on a picture drawn for snow -- 246,250,254
/// -- so 0.17 of it is about 42,42,44: woodsmoke against a bright sky,
/// dark enough to read against cloud and light enough not to be a hole.
/// Faintly blue rather than neutral, because a flat grey over a blue
/// sky reads as brown.
///
/// **Four of them and not one**, the same trade blood makes: a plume is
/// the same small round picture stamped twenty times, and twenty stamps
/// of one colour read as a pattern where twenty of four read as smoke.
/// The lightest is nearly twice the darkest, which is the difference
/// between the edge of a plume and its middle.
const SMOKE_LIFE: (f32, f32) = (2.2, 3.6);
/// How big a puff is born, smallest and largest, before `SMOKE_GROWTH`.
const SMOKE_SIZE: (f32, f32) = (0.13, 0.2);

/// The same three for a fire with the open sky over it, and the share of the
/// rate such a fire emits at.
///
/// **A plume under a roof and a plume in the open are different things, and
/// only one of them is a signal.** Indoors the smoke hits a ceiling in a
/// couple of blocks and the numbers above are the whole of it. Outdoors it
/// goes up until the wind takes it, and that column is what tells somebody on
/// a hill that there is a camp in the valley -- which was the ask, and which
/// a three-block wisp of hand-sized quads could not do at forty blocks.
///
/// Longer-lived, larger, and emitted at **less than half the rate**, so the
/// plume is twice the height for the same number of particles: a tall plume
/// and a dense one are two different budgets, and only the first is worth
/// paying for. Fewer, bigger, longer puffs is also what smoke actually looks
/// like from a distance -- the eye resolves the column, not the puffs.
const SMOKE_LIFE_OPEN: (f32, f32) = (5.0, 8.0);
const SMOKE_SIZE_OPEN: (f32, f32) = (0.22, 0.34);
const SMOKE_OPEN_SHARE: f32 = 0.45;

/// How far over a fire's floor smoke is looked for a ceiling, in blocks, and
/// therefore also what counts as "the sky is over this fire": a fire with
/// nothing within this of it is out of doors as far as its plume is
/// concerned.
///
/// **Eight became sixteen with `SMOKE_LIFE_OPEN`.** The life of a puff is cut
/// to the time it would take to reach the ceiling (`seconds_to_rise`), so the
/// headroom is a ceiling on the plume as well as on the puff: at eight, a
/// puff that was given eight seconds of life was handed back three, and the
/// tall plume was tall in the constants and three blocks high in the world.
const SMOKE_HEADROOM_MAX: i32 = 16;

/// How much open air there is over the floor of `cell`, in blocks, up to
/// `SMOKE_HEADROOM_MAX`: the height of the first block above it that the
/// sky cannot pass (`types::blocks_the_sky`, the fog's and the rain's own
/// ceiling), counted from the bottom of the fire's cell.
///
/// A cell nobody has loaded is taken as open. A puff that fades early over
/// the edge of the world costs nothing; one refused there would be a plume
/// that switches on when a chunk arrives.
fn headroom(chunks: &ChunkManager, (x, y, z): (i32, i32, i32)) -> f32 {
    let Some(column) = chunks.column(x, z) else {
        return SMOKE_HEADROOM_MAX as f32;
    };
    for above in 1..=SMOKE_HEADROOM_MAX {
        if primitive_shared::types::blocks_the_sky(column.block(y + above)) {
            return above as f32;
        }
    }
    SMOKE_HEADROOM_MAX as f32
}

/// The shortest time a puff can take to rise `distance` blocks: its
/// fastest launch (1.2 a second) with its lift (`gravity` -0.45) and no
/// drag at all, which is faster than any puff ever goes -- so a life cut to
/// this is a puff that is gone before it reaches the ceiling, never one
/// that arrives.
fn seconds_to_rise(distance: f32) -> f32 {
    const V: f32 = 1.2;
    const A: f32 = 0.45;
    ((V * V + 2.0 * A * distance.max(0.0)).sqrt() - V) / A
}
const SMOKE_BIRTH_HEIGHT: f32 = 1.06;
const SMOKE_GREYS: [[f32; 3]; 4] = [
    [0.13, 0.135, 0.15],
    [0.17, 0.175, 0.19],
    [0.21, 0.215, 0.23],
    [0.25, 0.255, 0.275],
];
const SMOKE_ALPHA: f32 = 0.34;
const SMOKE_GROWTH: f32 = 2.2;

#[cfg(test)]
#[path = "particles_tests.rs"]
mod tests;
