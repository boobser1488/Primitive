//! What an animal looks like: a table of boxes.
//!
//! ## Why the model is data and not code
//!
//! The first boar was two cubes written out longhand inside the mesher,
//! and changing it meant editing arithmetic. That is fine for two cubes
//! and hopeless for nine: every proportion is a number buried in an
//! expression, nothing can be moved without moving something else by
//! hand, and adding a second animal means copying the whole function.
//!
//! So a model is a **list of `Part`s** and nothing else, and the mesher
//! is one loop over it. Editing a boar is editing numbers in a table.
//!
//! ## The units are Blockbench's
//!
//! Sixteenths of a block, because that is what anybody sitting in a
//! model editor is already thinking in: a block is 16, a boar stands 16
//! at the shoulder, its body is 13 wide. Every number below is the
//! number you would type into Blockbench, and `SCALE` is the only place
//! that stops being true.
//!
//! The origin is the **centre of the animal**, which is the point the
//! server sends (see `logic::animals::Animal::state`), with -Z forward
//! and +Y up. A part at `at: [0, 0, -12]` is twelve sixteenths in front
//! of the middle -- the head.
//!
//! ## What a part wears
//!
//! One `Skin` per part, and optionally a different one on the face that
//! looks forward. That is the whole texture model, and it is deliberately
//! this coarse: a terrain vertex carries its texture coordinates in two
//! bits (0 or 1, see `mesh::Vertex`), so a face wears a *whole picture*
//! and cannot wear a corner of one. What that costs is that a detailed
//! animal is several small textures rather than one atlas; what it buys
//! is that animals ride the terrain pipeline and get its lighting, its
//! fog and its texture array for nothing.
//!
//! ## What moves
//!
//! `Gait` says how a part answers to walking. The client knows how fast
//! an animal is going -- it has two position samples and the interval
//! between them -- so legs swing without the server sending a single
//! extra byte.

use glam::Vec3;

use primitive_shared::animals::Species;
use primitive_shared::horse::{TACK_BAGS, TACK_CARRYING, TACK_HALTER, TACK_RIDDEN, TACK_SADDLE, TACK_SHORN, TACK_STALLION};
use primitive_shared::protocol::Attitude;

use crate::engine::texture::FaceLayers;

/// One sixteenth of a block: the unit every number in this file is in.
pub const SCALE: f32 = 1.0 / 16.0;

/// Which picture a part wears.
///
/// An enum rather than a texture name, so a model row cannot name a file
/// that is not loaded -- and so the whole set of pictures an animal
/// needs is visible in one place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Skin {
    /// The species' own hide, which is what nearly everything wears.
    Hide,
    /// The sides of the head: where an eye goes.
    Head,
    /// The front of the head. Hide, going dark toward the muzzle -- not
    /// bare skin: the bare part is the snout, and it is a separate box
    /// in front of this one.
    Face,
    /// The snout itself: bare skin, all round.
    Snout,
    /// ...and the end of it, which is the bit with the nostrils.
    Nose,
    /// Pale, for tusks.
    Tusk,
    /// An ear: fur round the rim, bare skin inside.
    ///
    /// Its own picture rather than `Fur`, because what makes an ear read
    /// as an ear at three pixels is that you can see *into* it. Every
    /// ear in the game was a lump of coarse hide before this.
    Ear,
    /// Bone, for the one animal that carries any on its head.
    Antler,
    /// Dark, for the feet.
    Hoof,
    /// The head again, mirrored.
    ///
    /// **The two sides of a box are mirror images of each other**, and
    /// that is not a choice this file makes -- it is what `face_uv`
    /// does, because the +X face maps `u = 1 - z` and the -X face maps
    /// `u = z`. One picture on both therefore puts the eye at the nose
    /// on one side of the animal and **at the back of its skull on the
    /// other**, which is exactly what it looks like.
    ///
    /// A face wears a whole picture and cannot wear a flipped one, so
    /// the flip has to exist as a second picture. See `Part::sides`.
    HeadMirror,
    /// A horn: a ringed sheath over a core of bone, for the one animal that
    /// carries horns rather than antlers.
    ///
    /// **Its own picture rather than `Antler`, in the slot the sheet had
    /// spare (eleven).** A horn is not an antler in both of the ways this
    /// game can see: it is dark and ringed where an antler is pale bone, and
    /// a skeleton keeps only its core -- the sheath rots -- where it keeps
    /// the whole antler. Dressing the antelope in `Antler` would have given
    /// it the deer's bone and made `only_the_deer_and_the_elk_carry_bone_on_their_heads`
    /// a sentence that was no longer true of the picture.
    Horn,
    /// The hide again, drawn coarse, for the parts that are two or three
    /// pixels across.
    ///
    /// A face wears a whole picture, so a full-detail hide on an ear is
    /// eight times the texel density of the same hide on the body beside
    /// it -- which reads as noise glued to a clean animal rather than as
    /// detail.
    Fur,
}

impl Skin {
    /// Every picture, in `slot` order: `Skin::ALL[skin.slot()] == skin`, so
    /// the square of the sheet a model file's face points at names its skin
    /// (see `logic::models`).
    pub const ALL: [Skin; 12] = [
        Skin::Hide,
        Skin::Head,
        Skin::HeadMirror,
        Skin::Face,
        Skin::Snout,
        Skin::Nose,
        Skin::Ear,
        Skin::Hoof,
        Skin::Fur,
        Skin::Tusk,
        Skin::Antler,
        Skin::Horn,
    ];

    /// Which layer of the texture array this is, for a given species.
    ///
    /// **Anything a species has no picture for falls back to its own
    /// hide**, which is what makes the table above usable: a deer row
    /// can ask for a hoof whether or not anybody has drawn one, and a
    /// hare asking for a tusk gets fur rather than a boar's ivory.
    ///
    /// The alternative -- a full set of pictures per species before any
    /// of them can be drawn -- is what turns "add an animal" into a
    /// morning of pixel art before you can see whether the proportions
    /// are right.
    fn layer(self, species: Species, layers: &FaceLayers) -> u32 {
        layers.animal(species, self.slot())
    }

    /// Where on an animal's sheet this picture sits.
    ///
    /// **Species-independent, and that is the whole change.** There used
    /// to be a match here with one arm per species per picture -- forty
    /// lines that had to be extended by nine every time an animal was
    /// added, and whose failure mode was a wolf wearing a boar's tusks.
    /// A sheet has a fixed grid, this says which square, and whether a
    /// given animal *has* that part is decided by whether the square was
    /// drawn in (see `texture::ANIMAL_SHEETS`).
    ///
    /// The order is the order a person would lay them out: the hide
    /// first because everything falls back to it, then the head and what
    /// is on it, then the feet, then the odd ones out.
    pub fn slot(self) -> usize {
        match self {
            Skin::Hide => 0,
            Skin::Head => 1,
            Skin::HeadMirror => 2,
            Skin::Face => 3,
            Skin::Snout => 4,
            Skin::Nose => 5,
            Skin::Ear => 6,
            Skin::Hoof => 7,
            Skin::Fur => 8,
            Skin::Tusk => 9,
            Skin::Antler => 10,
            Skin::Horn => 11,
        }
    }

    // (`tiles`, which split the pictures into materials that were cut to a
    // face and features that were squeezed whole onto one, is gone: every
    // face is cut now, a feature at the place its part names -- see
    // `Part::cuts` for the eye a fifth of a texel across that ended it.)
}

/// How a part answers to the animal walking.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gait {
    /// Rides with the body. Most of an animal.
    Still,
    /// Swings back and forth about its top, in phase.
    ///
    /// The two pairs are in *opposite* phase -- see `phase_of` -- which
    /// is what makes four legs read as a walk rather than as a hop.
    LegFront,
    LegBack,
    /// Nods, a little, in time with the legs. A head that is perfectly
    /// still on a moving body is the thing that makes a model read as a
    /// prop being slid along the ground.
    Head,
    /// **A wing, spread**, drawn only while the bird is in the air, and
    /// rolled about the bird's length through its shoulder -- the hinge, at
    /// `x` **half**-sixteenths -- by the wingbeat (`wingbeat`). A roll rather
    /// than a swing, and hinged at the inner edge rather than the top, because
    /// a wing beats up and down about the body and a leg swings fore and aft
    /// about its hip.
    ///
    /// Half-sixteenths because a bird three texels wide is laid on a grid
    /// half a texel off its own middle (every x in it is a half, so a beak a
    /// texel wide is centred on its head), and its wing's inner edge -- where
    /// the hinge has to be, or the wing leaves its shoulder as it beats -- is
    /// at a half too.
    Wing(i8),
    /// **A wing, folded**, drawn only while the bird is on its feet. See
    /// `GULL` for why a gull has two pairs of wings rather than one that
    /// folds.
    Folded,
    /// **One length of a snake**, the `n`th back from the head: slid across
    /// by a wave that runs down the body as it goes (`SLITHER`), each length
    /// a little behind the one in front -- which is how a snake moves, and
    /// the only way a body with no legs can look as if it is going anywhere.
    /// The head is length nought, so it leads the wave rather than nodding.
    ///
    /// Rejected: *legs that are not drawn*, swinging nothing. A snake walked
    /// by the four-legged gait slid along the grass like a dropped rope.
    Coil(i8),
    /// **A length of snake that leaves the line in the species' pose**: the
    /// cobra's front lengths, which are the reared neck instead while it
    /// warns, and every length of a python, which is round what it holds
    /// instead. Slid by the wave as `Coil` is; drawn only out of the pose,
    /// as `Unposed` is. Written `coil 3 unposed`.
    CoilUnposed(i8),
    /// **Drawn only in the species' own pose** (`Motion::pose`): a cobra's
    /// reared neck and spread hood, a python's coils round what it holds.
    Posed,
    /// ...and **drawn only out of it**: the cobra's head lying on the ground,
    /// the python's length stretched out behind it, a turtle's head, legs
    /// and tail -- which is what going into a shell is, seen from outside.
    Unposed,
}

impl Gait {
    /// Is a part with this gait drawn, with the bird in the air or not?
    ///
    /// Everything but a wing is drawn either way. Asked by `build` and by
    /// every measure of the animal's size (`half_extents`), which is taken
    /// standing -- a blow lands on a bird on the ground, and a gull's spread
    /// wings are two blocks across. Standing is also *out of its pose*: a
    /// blow lands on a snake lying on the ground, and a cobra's hood is a
    /// warning, not a target.
    pub fn shown(self, aloft: bool) -> bool {
        self.shown_posed(aloft, false)
    }

    /// `shown`, in or out of the species' pose (`Motion::pose`).
    pub fn shown_posed(self, aloft: bool, posed: bool) -> bool {
        match self {
            Gait::Wing(_) => aloft,
            Gait::Folded => !aloft,
            Gait::Posed => posed,
            Gait::Unposed | Gait::CoilUnposed(_) => !posed,
            _ => true,
        }
    }
}

/// One box of an animal.
///
/// Copy and small, so the whole model of a species is a `const` slice
/// and costs nothing at run time.
#[derive(Debug, Clone, Copy)]
pub struct Part {
    /// What it is.
    ///
    /// Read by a person and by the tests, and by nothing that draws --
    /// which is the point. A model whose parts are unnamed is a list of
    /// numbers, and the whole argument for putting the model in a table
    /// was that somebody can sit down and change it.
    #[allow(dead_code)]
    pub name: &'static str,
    /// Centre of the box, in sixteenths, from the animal's own centre.
    pub at: [f32; 3],
    /// How big, in sixteenths.
    pub size: [f32; 3],
    pub skin: Skin,
    /// What the forward-looking face wears instead, if anything.
    pub front: Option<Skin>,
    /// What the two side faces wear instead, as `(right, left)`.
    ///
    /// Two entries rather than one because the sides of a box are mirror
    /// images -- see `Skin::HeadMirror`. Anything with something *on* it
    /// rather than a repeating hide has to say which side is which, or
    /// it wears the picture backwards on one of them.
    pub sides: Option<(Skin, Skin)>,
    pub gait: Gait,
    /// A turn about the vertical axis through the box's own centre, in
    /// radians, before anything else happens to it: positive turns the
    /// box's +X toward -Z.
    ///
    /// **Zero on every living part; it is there for the skeleton's legs.**
    /// A leg lying on the ground angled forward is a box that is not
    /// square to the body, and the only other ways to draw one were a
    /// staircase of boxes -- which reads as a staircase -- or a corner
    /// routine for bones beside `posed_local`, which is two copies of the
    /// arithmetic that places a corner and lights a face, and the day they
    /// disagree is a leg lit as though it pointed somewhere else. One
    /// field every living part leaves at zero keeps one path;
    /// `world_face_of` turns the normal by it as well.
    pub turn: f32,
    /// Where the part swings from, as `(y, z)` in sixteenths in the
    /// animal's frame, when that is not the middle of its own top. The x
    /// is always the part's own: a swing turns about the across axis, and
    /// that axis does not move.
    ///
    /// **`None` on nearly everything, because a leg that is one box is
    /// right to swing about its own top.** Anything hung off another
    /// moving part is not. A bear's paw is a box of its own -- broader than
    /// the leg and reaching forward of it -- and swung about its *own* top
    /// it turns at the ankle while the leg turns at the shoulder, ten
    /// sixteenths higher: at a full stride that is seven sixteenths of
    /// daylight between the foot and the paw that was on it. So the paw
    /// names the leg's joint and the two turn as one piece. The same for a
    /// head: a muzzle nodding about its own top rather than the neck slides
    /// against the skull by nearly as much as it is sunk into it.
    ///
    /// Held to the geometry by
    /// `every_paw_stays_on_the_foot_of_its_leg_through_the_stride`.
    pub pivot: Option<[f32; 2]>,
    /// **Where on its picture each face's piece starts**, in texels, as
    /// `[u, v]` per face in the mesher's order (+Y, -Y, +X, -X, +Z, -Z).
    ///
    /// Every face wears a piece of its picture exactly its own size -- one
    /// texel to a sixteenth, never stretched, never squeezed -- and this says
    /// *which* piece. It is what a Blockbench face's `uv` says: the square
    /// of the sheet the rectangle starts in is the picture (`Skin`), and
    /// where in that square it starts is this.
    ///
    /// **This replaced the whole picture a feature used to wear.** An eye, a
    /// muzzle, an ear were drawn as a full sixteen-texel picture and squeezed
    /// onto whatever face wore them: the side of a hare's head, three
    /// sixteenths tall, showed sixteen rows of picture in three sixteenths --
    /// an eye a fifth of a texel across, on an animal whose every other face
    /// was one texel to a sixteenth. That is "есть элементы меньше одного
    /// пикселя", and it was true of every head in the game. Now a head's side
    /// is a piece of the head picture the size of the side, placed so the eye
    /// in the picture lands where the eye goes -- one texel, like every other
    /// texel on the animal.
    ///
    /// Rejected: **cropping each feature from a fixed anchor** (the eye's
    /// picture from its front top corner, the nose's from its middle). One
    /// rule for every head is a rule that is wrong for every head whose eye
    /// is not where the rule put it, and the fix is always one more anchor.
    /// A piece named per face is what the model editor already records.
    pub cuts: [[u8; 2]; 6],
}

/// The default row, so a model line only says what is unusual about it.
pub(crate) const PART: Part = Part {
    name: "",
    at: [0.0, 0.0, 0.0],
    size: [1.0, 1.0, 1.0],
    skin: Skin::Hide,
    front: None,
    sides: None,
    gait: Gait::Still,
    turn: 0.0,
    pivot: None,
    cuts: [[0; 2]; 6],
};

/// Half the size of the box the model actually fills, in blocks.
///
/// **Measured, and used to check the declared box rather than to aim
/// with.** What a swing is tested against is `Species::half_extents` --
/// the shared box, which the server validates blows with -- and this is
/// how the game knows that box really does hold the animal that is
/// drawn: the test below compares them. Aiming at the measured model
/// instead was aiming at something the server had never heard of.
///
/// Derived from the part table rather than written down beside it, so it
/// cannot go stale: move a snout forward and this moves with it.
#[cfg_attr(not(test), allow(dead_code))]
pub fn half_extents(species: Species) -> Vec3 {
    let mut half = Vec3::ZERO;
    for part in parts(species).iter().filter(|part| part.gait.shown(false)) {
        for axis in 0..3 {
            let reach = part.at[axis].abs() + part.size[axis] * 0.5;
            half[axis] = half[axis].max(reach * SCALE);
        }
    }
    half
}

/// The model for a species: `assets/models/animals/<species>.bbmodel`,
/// read once (see `logic::models`, and `logic::model_notes` for why each
/// animal is shaped the way it is).
///
/// **The tables that were here are those files now.** Where a comment in
/// this module names `BOAR` or `GULL`, it means that animal's file.
#[inline]
pub fn parts(species: Species) -> &'static [Part] {
    crate::logic::models::animal(species)
}

/// How fast, in blocks a second, a bird has to be going to be drawn in the
/// air.
///
/// **Speed is the one thing the client knows about a flight**: the server
/// sends a position and a facing, and "it is flying" does not cross the
/// wire. A walk tops out at a gull's 1.3 and a grouse's 1.8 (their paces
/// with the seven per cent spread on top); everything a bird does in the air
/// but the last half-block of a landing is several blocks a second. Two and
/// a half sits between with room either side -- and a gull that slows below
/// it in the last moment before touching down folds its wings as it lands,
/// which is what one does. The soundscape hears take-offs off the same line
/// (`soundscape::in_the_air`).
pub const AIRBORNE_SPEED: f32 = 2.6;

/// Wingbeats per block of *air flown through*: about three a second at a
/// gull's cruise. Tied to distance, like the legs' `STRIDE`, so a bird that
/// is going nowhere is not beating its wings on the spot -- and to the whole
/// path rather than to the ground covered, so a bird going up steeply is
/// beating for the height as well as for the way.
pub(crate) const WINGBEATS_PER_BLOCK: f32 = 0.6;

/// ...and how much harder it works to climb: at a full climb the beat is
/// this much faster again.
///
/// **A climb is the one thing a wing plainly strains at**, and it is half of
/// what "птицы летают как деревяшки" was: a bird rising off the sand beat at
/// exactly the rate of one gliding down onto it.
///
/// **Counted into a phase this client keeps** (`Entity::beat`) rather than
/// multiplied into the argument of the sine. Rejected, and it is worth
/// stating because it is the obvious way: `sin(distance * rate)` with a
/// `rate` that answers to the climb is a sine whose argument jumps the
/// instant the bird stops climbing -- the wing snaps to a new part of the
/// beat, which is the single worst artefact a cycle can have. A phase that
/// is integrated can change rate and stay continuous.
const CLIMB_BEATS: f32 = 1.4;

/// How far a beating wing goes either side of the glide, in radians.
const FLAP: f32 = 0.75;

/// **How far over the back a wing is raised while it opens or folds**, in
/// radians: most of the way to upright. A wing drawn from nothing to spread in
/// a fifth of a second is a plate appearing; one that rises off the back and
/// comes down to the stroke is a bird taking off -- and at the end of a
/// landing the same wings go up and fold.
const WINGS_RAISED: f32 = 1.35;

/// The glide: wings held a little over level. A gull gliding on flat wings
/// is a paper plane.
const GLIDE: f32 = 0.1;

/// **Beats in bouts, glides between them**: `BEAT_BOUT` beats of beating in
/// every `GLIDE_BOUT`, faded in and out so a bout does not begin with a wing
/// snapping up. A bird that beat without stopping would read as a clockwork
/// toy, and one that never beat would be a kite.
const BEAT_BOUT: f32 = 3.0;
const GLIDE_BOUT: f32 = 9.6;

/// How many beats the kept phase (`Entity::beat`) runs before it wraps.
///
/// **A whole number of beats *and* a whole number of bouts**, or the wrap is
/// a jump: forty-eight is five bouts of `GLIDE_BOUT` and forty-eight whole
/// sines. It is wrapped at all for the reason the server wraps an
/// accumulated yaw -- a float that only ever grows stops being able to tell
/// one beat from the next, and a gull that has been circling a beach for an
/// hour is exactly the case that reaches it. Held by
/// `the_wingbeat_phase_wraps_without_moving_the_wing`.
pub(crate) const BEAT_WRAP: f32 = 48.0;

/// Faster than this a bird beats the whole way: it has been frightened, and
/// a frightened bird is not gliding.
const HARD_FLIGHT: f32 = 6.5;

/// The flight path angle, as a fraction of the way it is going, at which a
/// bird is plainly climbing -- beating the whole time, whatever the bout
/// says -- and at which it is plainly gliding, wings held out and still.
///
/// **A glide is wings that do not move, and that is the whole point of it.**
/// Between the two the bout decides, which is the ordinary cruise.
const CLIMBING: f32 = 0.18;
const GLIDING: f32 = -0.12;

/// How far a spread wing is raised, `beat` cycles into a flight whose path
/// climbs at `climb` (rise over speed: positive is up).
fn wingbeat(beat: f32, speed: f32, climb: f32) -> f32 {
    let strength = if speed > HARD_FLIGHT || climb > CLIMBING {
        1.0
    } else if climb < GLIDING {
        // Held out, and still: see `GLIDING`.
        0.0
    } else {
        let into = beat.rem_euclid(GLIDE_BOUT);
        if into < BEAT_BOUT {
            (1.3 * (std::f32::consts::PI * into / BEAT_BOUT).sin()).min(1.0)
        } else {
            0.0
        }
    };
    GLIDE + strength * FLAP * (beat * std::f32::consts::TAU).sin()
}

/// How fast a bird's wing phase turns, in beats a second, at `speed` blocks
/// a second across and `rise` up.
///
/// **Here rather than in the client's entity bookkeeping** because it is a
/// fact about a wing, and the same arithmetic has to answer for a bird drawn
/// from a snapshot and for one posed by a test.
pub fn beat_rate(speed: f32, rise: f32) -> f32 {
    let along = speed.hypot(rise);
    let climb = flight_path(speed, rise);
    along * WINGBEATS_PER_BLOCK * (1.0 + CLIMB_BEATS * climb.max(0.0))
}

/// How steeply a bird is going, as rise over the way it is making: nought is
/// level, one is straight up, minus one straight down.
///
/// **Divided by the speed and not by the path**, so a bird hanging almost
/// still and sinking reads as a full dive rather than as a gentle one, and
/// clamped, because a bird that is not going anywhere across has no flight
/// path at all and the arithmetic must not say it has an infinite one.
pub fn flight_path(speed: f32, rise: f32) -> f32 {
    (rise / speed.max(1.0)).clamp(-1.0, 1.0)
}

/// How far a leg swings, in radians, at a full run.
const SWING: f32 = 0.8;

/// What an animal is doing, as far as the model needs to know.
///
/// **One struct rather than five arguments**, for the reason
/// `player_model::Pose` is one: `walked` and `speed` are both floats, the
/// difference between them is invisible at a call site, and getting them the
/// wrong way round is an animal that skates.
#[derive(Debug, Clone, Copy)]
pub struct Motion {
    /// How far this animal has gone in total, in blocks: the gait's clock,
    /// measured by the client from the snapshots it is already interpolating
    /// between, so a walk cycle costs the server nothing at all. See
    /// `Entity::gait`.
    pub walked: f32,
    /// How fast it is going now, in blocks a second. Across the ground: see
    /// `rise` for the other half of a bird's going.
    pub speed: f32,
    /// How fast it is rising, in blocks a second: negative is coming down.
    ///
    /// **Measured on this client from the two heights it is already easing
    /// between** (`Entity::rising`), for the reason `turning` is measured
    /// and not sent -- a number two numbers on the wire already say has no
    /// business being a third. It is the whole of what the client knows
    /// about the *effort* of a flight: a bird going up is working, a bird
    /// coming down is resting, and everything the wings, the body, the tail
    /// and the legs do about that follows from this one figure.
    pub rise: f32,
    /// Where this bird is in its wingbeat, in whole beats.
    ///
    /// **A phase kept between frames** (`Entity::beat`), not a distance, and
    /// `CLIMB_BEATS` is where that is argued: the rate answers to the climb,
    /// and a rate that changes may only move a phase that is integrated.
    /// Nought for everything that does not fly.
    pub beat: f32,
    /// How recently it was struck, 0..1, or `None`. Both the red flash and
    /// the flinch -- see `STAGGER_ROLL`.
    pub hurt: Option<f32>,
    /// How far the head is carried off level, in radians: negative is down.
    ///
    /// **An angle, not the [`Attitude`] it came from.** The attitude arrives
    /// on a snapshot and changes in one step; a head that crossed the whole
    /// way from level to the grass in one frame is the snap that reads as the
    /// model breaking. So the wire's attitude is turned into an angle by
    /// [`head_carried`] and eased toward by `Entity::head`, which is the one
    /// place on the client that keeps anything between two frames -- this
    /// function is handed the result.
    pub head: f32,
    /// How fast it is turning, in radians a second, **positive to its
    /// right** -- the way a growing yaw turns everything else in this game
    /// (`Camera::right_horizontal`).
    ///
    /// **Measured on this client from the two facings it is easing between**
    /// (`Entity::turning`) and eased there (`Entity::banked`), not sent: the
    /// server already turns the animal at a rate the client can see, and a
    /// number that can be derived from two that are already on the wire has
    /// no business being a third.
    pub turning: f32,
    /// Which way a blow throws the body: `+1` to the animal's right, `-1` to
    /// its left. See `STAGGER_ROLL`, and `Entity::flinch_side` for where the
    /// side comes from when the wire does not carry one.
    ///
    /// One by default, which is what every caller that does not care builds
    /// -- and what the flinch did for every animal, every time, before there
    /// was a side at all.
    pub flinch_side: f32,
    /// Seconds this animal has been on screen.
    ///
    /// **The only thing here driven by a clock, and it has to be**, for the
    /// reason `player_model::Pose::age` gives about a person's breath: what a
    /// tail and an ear do is what an animal does when it is *not* moving, so
    /// distance covered -- which is nought -- cannot drive it. Everything a
    /// walk does still runs on `walked`, which is what keeps the legs honest
    /// and what `standing_still_stands_still` holds.
    pub age: f32,
    /// How far from grown it is: nought for an adult, one for a newborn --
    /// `1 - growth`, so that `Motion::default()`, which every caller that
    /// predates the young builds with, is a full-grown animal. Drawn at
    /// `youth::size` of the model, about its middle.
    ///
    /// **Scaled as a whole, not re-proportioned.** A real fawn is mostly leg
    /// and head, and a model for that would be a second model per species
    /// for the few days it lasts. The whole model at a little over half size
    /// reads as young at any distance a player sees one from, and it is the
    /// same box the server collides and the client aims at.
    pub youth: f32,
    /// How far through its death fall it is, nought standing to one lying:
    /// see `FALL_SECONDS`. The body rolls onto its side with its legs gone
    /// stiff and ends in the carcass's own pose (`fallen_pose`), so the block
    /// that replaces it takes over without a jump.
    pub fallen: f32,
    /// What a horse is wearing: `horse::TACK_*` bits, straight off the
    /// snapshot (`EntityKind::Animal::tack`). Nought on every other animal and
    /// on a wild horse, which is what `Motion::default()` draws. See `tack`.
    pub tack: u8,
    /// Which gait the legs are in: nought a walk, one a trot, two a gallop,
    /// and everything between is a blend. See [`gait_of`].
    ///
    /// **Eased on the client** (`Entity::gait`) and handed in, because the
    /// speed it comes from is a step function -- one value a snapshot -- and
    /// a leg's place in the cycle read straight off it would jump between two
    /// gaits every time a packet landed. `None` is "work it out from the
    /// speed now", which is what every test and tool that builds one pose
    /// wants.
    pub gait: Option<f32>,
    /// How far down it is lying, 0..1: see `Attitude::Resting`. Eased on the
    /// client for the reason the head is (`Entity::lie`).
    pub lie: f32,
    /// Where the head is turned off the body, in radians, positive to its
    /// right: see `EntityKind::Animal::glance`. Eased on the client.
    pub glance: f32,
    /// How far it is swimming, 0..1: see `Attitude::Swimming`. Eased on the
    /// client.
    pub swim: f32,
    /// How settled it is on its feet, 0..1: nought moving, one when it has
    /// been standing a moment. What a fidget is weighed by (`fidget`).
    ///
    /// **Eased, because the speed is not**: a gate on the speed switched a
    /// scratch on at full reach in the frame an animal pulled up, if its
    /// clock happened to be in the middle of one -- a leg thrown up out of
    /// nowhere. One by default, which is a standing animal.
    pub settled: f32,
    /// Which hip it lies on: `+1` its right, `-1` its left. The animal's own,
    /// from its id (`Entity::hip`), so a herd bedded down does not all lean
    /// one way and one deer does not roll over between two frames.
    pub hip: f32,
    /// How far the legs reach, 0..1, eased on the client: see [`reach_of`].
    /// `None` is "work it out from the speed now".
    pub reach: Option<f32>,
    /// **How far a bird's wings are open, 0..1**, eased on the client from
    /// `Attitude::Flying` (`Entity::spread`): nought folded on the ground,
    /// one spread. Between the two a spread wing is raised over the back --
    /// up at the start of a take-off, up again at the end of a landing
    /// before it folds -- which is what a bird does with them.
    ///
    /// `None` is the old reading, from the speed (`AIRBORNE_SPEED`), for a
    /// test or a tool that poses one frame of a flight.
    pub wings: Option<f32>,
    /// **How far into its own pose it is**, 0..1, eased on the client
    /// (`Entity::pose`) from the three attitudes that are one species' each:
    /// a turtle in its shell and a sand viper under the sand
    /// (`Attitude::Hiding`), a cobra reared with its hood out
    /// (`Attitude::Warning`), a python round what it has hold of
    /// (`Attitude::Gripping`). The parts that change are the model's own
    /// (`Gait::Posed`, `Gait::Unposed`), swapped at the half; what sinks into
    /// a shell or the sand sinks with the number.
    pub pose: f32,
    /// **How far the body is leaning into its turn**, in radians, eased on
    /// the client (`Entity::leaning`) from `ground_lean`. `None` is "work it
    /// out from the speed and the turn now", for a test or a tool that poses
    /// one frame.
    pub lean: Option<f32>,
}

impl Default for Motion {
    /// A full-grown animal standing still, unhurt and square to the world.
    ///
    /// Written out rather than derived for one field: a `flinch_side` of
    /// nought would be a blow that threw the body nowhere, and every test
    /// and tool that builds a struck animal from `..Default::default()`
    /// would quietly stop testing the flinch.
    fn default() -> Self {
        Motion {
            walked: 0.0,
            speed: 0.0,
            // Level flight and wings at rest: a bird standing still.
            rise: 0.0,
            beat: 0.0,
            hurt: None,
            head: 0.0,
            turning: 0.0,
            flinch_side: 1.0,
            age: 0.0,
            youth: 0.0,
            fallen: 0.0,
            tack: 0,
            // Worked out from the speed; on its feet, head straight, dry.
            gait: None,
            lie: 0.0,
            glance: 0.0,
            swim: 0.0,
            settled: 1.0,
            hip: 1.0,
            reach: None,
            wings: None,
            pose: 0.0,
            lean: None,
        }
    }
}

/// How far a snake's lengths slide across as the wave runs down it, in
/// texels, at a full pace: one and a half, which on a body two texels wide is
/// the S a snake draws in the dust.
const SLITHER: f32 = 1.5;

/// How fast the wave goes down the body, in radians a block gone: about one
/// wave in two blocks, which is a snake's own length or so -- the body is
/// always one S.
const SLITHER_RATE: f32 = 3.2;

/// ...and how far behind the length in front each length is, in radians: a
/// quarter of a wave over two lengths, so a snake of eight lengths carries a
/// whole wave down its back.
const SLITHER_STEP: f32 = 0.8;

/// How far a turtle's shell settles when it goes into it, in sixteenths: the
/// legs are in, and it sits on the ground.
const SHELL_SETTLE: f32 = 1.0;

/// How much of a sand viper is left above the sand when it is buried
/// (`Attitude::Hiding`), in sixteenths: the horns and the top of the eyes, a
/// texel and a half of the three it stands. Everything else goes under.
const BURIED: f32 = 1.5;

/// **The ostrich's run sways**: the body rolls from foot to foot, nine degrees
/// each way at a full run, because a two-legged animal that big
/// puts its weight over the leg it is on -- the one gait in the world that is
/// a bird's, at a horse's speed. Nought at a walk.
const OSTRICH_SWAY: f32 = 0.16;

/// ...and the neck is thrown forward as it runs, in radians: the head out
/// over the stride, low and level, where a walking ostrich carries it high.
const OSTRICH_REACH: f32 = 0.55;

/// How long the client takes to roll a dying animal over, in seconds: a
/// little under `protocol::DEATH_FALL_SECONDS`, which is how long the server
/// keeps the body before the carcass is laid -- so the body is lying still for
/// the last tick or two before the carcass appears, rather than still turning
/// over when it does.
pub const FALL_SECONDS: f32 = primitive_shared::protocol::DEATH_FALL_SECONDS * 0.85;

/// How far a dying animal's legs kick out as it goes over, in radians, at the
/// middle of the fall: the front forward and the back behind.
const STIFF_LEGS: f32 = 0.35;

/// How far the head is carried off level in each attitude, in radians:
/// negative puts the muzzle down.
///
/// **Down is where the food is, and nothing else about an animal says so.**
/// A deer at a river with its head level is a deer standing beside a river.
/// See `protocol::Attitude` for what crosses the wire and why.
///
/// Drinking is lower than feeding because the water is lower than the grass:
/// a drinking animal has reached over the bank. Alert is a little *up*, which
/// is the pose a herd takes between mouthfuls and the one warning a stalking
/// wolf gives. Dozing is halfway down and still. Stalking is a hunter's head
/// carried low and level with its shoulders.
pub fn head_carried(attitude: Attitude) -> f32 {
    match attitude {
        Attitude::Easy => 0.0,
        Attitude::Alert => 0.22,
        Attitude::Feeding => -0.85,
        Attitude::Drinking => -1.05,
        Attitude::Stalking => -0.3,
        Attitude::Dozing => -0.5,
        // Dropped, and let go: the neck gives with the rest of it.
        Attitude::Dying => -0.35,
        // **Lying, head still up**: a bedded deer watches over the grass. The
        // body's going down is `Motion::lie`, not the neck.
        Attitude::Resting => -0.1,
        // **Flung up**, higher than alert: the frozen half second before a
        // bolt, and the one pose a player reads as "it has seen me".
        Attitude::Startled => 0.45,
        // Held up out of the water, the chin on the surface.
        Attitude::Swimming => 0.3,
        // Level: in the air the head is held against the body's pitch
        // anyway (`build_parts`).
        Attitude::Flying => 0.0,
        // Drawn in and down: a turtle's head is inside the shell.
        Attitude::Hiding => -0.4,
        // Raised to strike: a snake's head up off the ground.
        Attitude::Warning => 0.5,
        // Down on what it holds.
        Attitude::Gripping => -0.3,
    }
}

/// How fast the head moves between two attitudes, in radians a second.
///
/// **A head that arrived at the grass in one frame was a glitch, not a bite.**
/// The attitude changes on a snapshot, which lands five times a second, and
/// the whole distance from level to the ground in one of those is the
/// twenty-millisecond snap that reads as the model breaking. Two and a half
/// radians a second puts a deer's nose in the grass in about a third of a
/// second, which is roughly how long a deer takes.
pub const HEAD_RATE: f32 = 2.5;

/// How far, at most, a body on the ground leans into a turn, in radians:
/// four degrees.
///
/// **"Звери слишком сильно наклоняются при повороте."** This was a fifth of a
/// radian -- eleven and a half degrees -- reached at 0.16 radians per radian
/// a second of turn times the stride's reach, and the server turns every
/// animal at three and a half radians a second (`animals::TURN_RATE`). So a
/// sheep *walking* round a corner leant 11.2 degrees, which on a body rolled
/// about its middle lifted the outside hoof clean off the grass, and anything
/// running sat on the ceiling of eleven and a half through every corner it
/// took. Measured on the drawn body by
/// `an_animal_leans_into_a_turn_no_further_than_its_gait_could_tip_it`.
///
/// What a body really does is `ground_lean`: the lean that puts the weight
/// over the feet in a turn is `atan(v * omega / g)`, and only a body moving
/// faster than a walk has to take it -- at a walk the four feet are a base
/// wide enough to carry the turn without the body tipping at all. Four
/// degrees is what a horse cantering a circle shows in a photograph taken
/// from in front of it; past that what reads is not a lean but a fall.
const LEAN_MOST: f32 = 0.07;

/// Gravity, in blocks a second squared: a block is a metre, and the lean is
/// an animal's, not the game's jump arc.
const GRAVITY: f32 = 9.81;

/// How far a body on the ground leans into a turn, in radians, from how fast
/// it is going and how fast it is turning (radians a second, positive to its
/// right).
///
/// **Physics, gated by the gait.** `atan(v * omega / g)` is the bank that
/// puts the weight over the feet; it is taken in full only from a canter
/// (half way between the species' walk and its run) and not at all at a walk,
/// eased between with a smoothstep -- a sheep ambling round to a new patch of
/// grass pivots, it does not bank. Capped at `LEAN_MOST`.
///
/// **Negative for a turn to the right, and that is the sign and not a
/// slip.** A roll takes the top of the model toward local `-x` (see
/// `posed_local`), which is the animal's *left*; `Motion::turning` is positive
/// when the yaw grows, which is a turn to its *right*. The two used to be
/// multiplied with the wrong sign, and every animal banked out of every corner
/// ("наклоняются в одну сторону").
///
/// Public because the client eases it per animal (`Entity::leaning`), for the
/// reason the head is eased: the turn rate is a step a snapshot, and a lean
/// that is full at a tenth of a radian a second of turn would otherwise flick
/// all the way over and back on every small correction of a heading.
pub fn ground_lean(species: Species, speed: f32, turning: f32) -> f32 {
    let walk = species.walk_speed();
    let canter = (walk + species.run_speed()) * 0.5;
    let into = ((speed - walk) / (canter - walk).max(0.1)).clamp(0.0, 1.0);
    let share = into * into * (3.0 - 2.0 * into);
    let tilt = (speed * turning / GRAVITY).atan().clamp(-LEAN_MOST, LEAN_MOST);
    -tilt * share
}

// ---- what a bird does with its body, which is everything ----
//
// **"Птицы летают как деревяшки."** The wings beat and the box they were
// bolted to flew dead level through every turn, every climb and every
// landing -- so what a player watched was a plank with two flaps on it. A
// body that does not answer to what it is doing is the whole complaint, and
// four things answer to it here: the bank, the pitch, the tail and the legs.
// All four come off one number, `Motion::rise`, which the client already had
// in its hands and was throwing away.

/// How far a bird banks into a turn, in radians per radian a second, and how
/// far it is allowed to go.
///
/// **Three times a four-legged animal's lean, and it is not the same thing.**
/// A deer leans because the ground shoves it round; a bird banks because
/// tilting the wing *is* how it turns -- the lean is the mechanism and not a
/// side effect of it, so it is large, and at a hard turn it is most of a
/// right angle. Anything less and a circling gull reads as a disc sliding
/// round a track.
const AIR_LEAN_PER_TURN: f32 = 0.55;
const AIR_LEAN_MOST: f32 = 0.95;

/// How far a bird pitches with its flight path, in radians per unit of rise
/// over speed, and the most it goes to.
///
/// A bird climbing steeply is nose-up and a bird diving is nose-down, and it
/// is the difference between a thing flying and a thing being carried.
const PITCH_PER_PATH: f32 = 0.7;
const PITCH_MOST: f32 = 0.55;

/// How far the nose comes up in a full flare, in radians -- over and above
/// whatever the path says.
///
/// **A landing is the one time a bird points somewhere it is not going.** It
/// rears, spills the speed off the wing and drops the last foot; a bird that
/// came in nose-down onto a branch would be a bird crashing into it.
const FLARE_PITCH: f32 = 0.5;

/// What counts as a flare: slowed to somewhere between `FLARE_SPEED` and
/// `AIRBORNE_SPEED`, and sinking at `FLARE_PATH` of the way it is making.
///
/// Both, and not either -- a gull diving on a fish is sinking hard and going
/// fast, and it is not landing on anything.
const FLARE_SPEED: f32 = 4.2;
const FLARE_PATH: f32 = 0.14;

/// How far a bird's legs are drawn up in flight, and how far they reach
/// forward in a full flare, in radians.
///
/// **Negative is back and up, under the tail**, which is where a flying
/// bird's feet are; the old drawing left them hanging straight down all the
/// way across the bay. The reach is forward and down: feet first, for the
/// branch. They meet at the touch-down, where the wings fold
/// (`AIRBORNE_SPEED`) and the legs are simply standing.
const LEG_TUCK: f32 = -1.45;
const LEG_REACH: f32 = 0.7;

/// How much wider and longer a bird's tail is drawn in a full flare, and how
/// far it is dropped, in radians.
///
/// **Fanned, because that is what a tail is for**, and it is the clearest
/// signal in the whole approach that a bird is about to stop: the one part
/// of a bird that changes *shape*. The box is grown for the frame rather
/// than a second tail being put in the model file -- twelve feathers is
/// twelve boxes, and a tail that only exists while a bird is landing is a
/// part every measure of the model (`half_extents`, the carcass, the
/// skeleton) would have to learn to ignore.
const TAIL_FAN: f32 = 0.9;
const TAIL_DROP: f32 = 0.55;

/// How far a blow throws the body, in radians of roll and blocks of shove.
///
/// **A struck animal flashed red and went on walking.** The flash has been on
/// the wire since anything could be hit (`EntityKind::Animal::hurt`) and it is
/// the whole of what a landed blow looked like: a tint, on a body that did not
/// move. A quarter of a radian away from the blow and a few sixteenths back
/// off it, decaying with the same number the tint decays with, is a flinch --
/// and it costs nothing, because the number was already being sent.
///
/// Away from the blow would need to know which side it came from, which is not
/// on the wire. Sideways is what is left, and it is enough: what an eye reads
/// is that the animal was moved by something, not which way.
///
/// **Which sideways is `Motion::flinch_side`.** It used to be the same side
/// every time, on every animal, for every blow -- so a herd being driven all
/// tipped one way together, and a player hitting the same deer twice watched
/// it lean the same way twice. The side is now drawn per blow on the client
/// that sees it (`Entity::flinch_side`); nothing new crosses the wire.
const STAGGER_ROLL: f32 = 0.26;
const STAGGER_SHOVE: f32 = 0.09;

/// How fast a tail swings when the animal is standing, in swishes a second,
/// and how far, in radians. On the clock rather than on the ground covered --
/// see `Motion::age`, which is what it is for.
///
/// **The tails were welded on.** Every part that is not a leg or a head rides
/// with the body (`Gait::Still`), which is right for a flank and wrong for the
/// one part of an animal that moves when nothing else does. A slow swing at
/// rest and a bounce in time with the stride is most of the difference between
/// a grazing deer and a garden ornament.
const TAIL_SWISHES: f32 = 0.55;
const TAIL_SWING: f32 = 0.22;

/// ...and an ear, which flicks rather than swings: mostly still, with a short
/// turn every few seconds. `EAR_FLICKS` is per second and `EAR_SHARE` is how
/// much of that time the ear is actually moving.
const EAR_FLICKS: f32 = 0.31;
const EAR_SHARE: f32 = 0.18;
const EAR_TURN: f32 = 0.33;

/// Below this, in blocks per second, an animal is standing still.
///
/// **A dead zone, and it is most of the fix for the fidgeting.** An
/// animal that has decided to stop does not stop dead: it has momentum
/// and bleeds it off, so for a second afterwards it is drifting at a
/// tenth of a block a second. With no floor under the swing that second
/// is a full-amplitude walk cycle performed on the spot, which is
/// exactly what "it squirms" describes.
pub(crate) const STANDING: f32 = 0.6;

/// How fast the legs go over, per block travelled.
///
/// Tied to distance rather than to time, which is what stops an animal
/// from moon-walking: something that has stopped has legs that have
/// stopped, and something running has them going twice as fast as
/// something walking without anybody choosing a second number.
const STRIDE: f32 = 2.0;

/// How much faster than `STANDING` an animal has to be going before its legs
/// swing their full amount, in blocks a second: the shoulder on the dead
/// zone. See the `pace` it is used in.
const STANDING_BAND: f32 = 0.5;

// ---- the gaits ----
//
// **"Разные аллюры (шаг, рысь, бег)".** Four legs used to swing in two
// diagonal pairs at every speed -- a trot, whether the animal was ambling to
// the water or running for its life -- and a deer walking and a deer bolting
// differed only in how fast the same two pairs went over. A walk is four
// beats, each foot on its own quarter of the cycle; a trot is the two
// diagonals; a gallop is the two hind feet together and then the two fore,
// with the body rocking over them. Which one is a fact about how fast the
// animal is going *for its kind* (`gait_of`), and the change between them is
// a blend of where in the cycle each foot is (`leg_offset`), so a deer
// breaking from a walk into a run passes through a trot on the way the way
// one does.

/// Where each foot is in the cycle, in whole cycles, for a walk, a trot and
/// a gallop: left fore, right fore, left hind, right hind.
///
/// **The trot is the pairs the models were built in** -- a group `leg_front`
/// is the left fore and the right hind, `leg_back` the other diagonal -- so a
/// trot here is exactly what every animal did before there were gaits, and
/// what the older tests of the legs measure. The walk is the lateral four-
/// beat (hind, fore on the same side, then the other side); the gallop the
/// transverse one (the hinds a tenth apart, then the fores half a cycle
/// later). Written unwrapped rather than modulo one, so that the blend from
/// one table to the next is a straight line with no foot jumping a cycle.
const WALK_FEET: [f32; 4] = [0.25, 0.75, 1.0, 0.5];
const TROT_FEET: [f32; 4] = [0.0, 0.5, 0.5, 0.0];
const GALLOP_FEET: [f32; 4] = [0.45, 0.55, 0.0, 0.1];

/// How many strides a gallop takes over a block, against a walk's: a
/// gallop's stride is long, so its legs go over less often for the ground
/// covered. Applied to the stride clock the client keeps (`Entity::strode`),
/// never multiplied into the sine here, for `CLIMB_BEATS`'s reason.
const GALLOP_STRIDE: f32 = 0.6;

/// How far the body rocks over a gallop, in radians, and how high it bobs
/// over a trot and a gallop, as a fraction of its height.
const GALLOP_ROCK: f32 = 0.07;
const TROT_BOB: f32 = 0.025;
const GALLOP_BOB: f32 = 0.05;

/// How far a leg folds under a lying body, in radians. The fore legs fold
/// back under the chest and the hind forward under the belly.
const LIE_FOLD: f32 = 1.5;

/// How much of its belly's height off the ground a lying body comes down,
/// so the folded legs under it stay above the ground they are folded on.
const LIE_DROP: f32 = 0.85;

/// How far a lying body leans over onto one hip, in radians: an animal
/// lying square on its belly is a table with its legs sawn off.
const LIE_ROLL: f32 = 0.12;

/// How far a lying animal's tail is laid back, in radians.
const TAIL_LIE: f32 = 1.3;
const TAIL_DROOP: f32 = 0.2;

/// How fast a swimming animal's legs paddle, in radians a second, and how far.
const PADDLE_RATE: f32 = 7.0;
const PADDLE: f32 = 0.5;

/// How far a swimming four-legged animal holds its nose up, in radians, and
/// how far a dabbling duck tips over, tail up.
const SWIM_TRIM: f32 = 0.12;
const DABBLE: f32 = 1.05;

/// How far the fore end drops as the knees go, in radians, at the middle of
/// the death fall: the front goes down first and then the body goes over.
const FALL_BUCKLE: f32 = 0.25;

/// How long between two idle fidgets, in seconds of an animal's own clock,
/// and how long each one lasts. See `fidget`.
const FIDGET_EVERY: f32 = 9.0;
const FIDGET_SECONDS: f32 = 1.4;

/// Does this species walk on four legs in the way the gaits are about?
///
/// Not a bird (two legs), a fish (fins), a crab (eight legs going the way it
/// is wide) or a frog (which does not walk at all -- it hops; see `hop`).
pub fn four_legged(species: Species) -> bool {
    // ...and not a snake, which has none, nor the ostrich, which has two: a
    // bird on the ground walks as the fowl does, a leg each side in turn.
    !species.flies()
        && !species.swims()
        && !species.sidles()
        && species != Species::Frog
        && species != Species::Ostrich
        && !species.is_snake()
}

/// Which gait an animal is in at this speed: nought a walk, one a trot, two
/// a gallop, and a blend between.
///
/// **By its own paces, not by a number of blocks a second**: a sheep at
/// three is running and a horse at three is barely walking. A walk up to a
/// little over its walking speed, a trot by halfway to its running speed, a
/// full gallop by nine tenths of it.
pub fn gait_of(species: Species, speed: f32) -> f32 {
    let (walk, run) = (species.walk_speed() * 1.1, species.run_speed());
    let trot = (walk + run) * 0.5;
    if speed <= walk {
        0.0
    } else if speed <= trot {
        (speed - walk) / (trot - walk).max(1e-3)
    } else {
        1.0 + ((speed - trot) / (run * 0.9 - trot).max(1e-3)).clamp(0.0, 1.0)
    }
}

/// How much further the stride clock goes per block in this gait: one at a
/// walk, less at a trot, `GALLOP_STRIDE` at a gallop.
pub fn stride_factor(gait: f32) -> f32 {
    1.0 - (1.0 - GALLOP_STRIDE) * (gait.clamp(0.0, 2.0) * 0.5)
}

/// Where a foot is in the cycle at this gait, in whole cycles. See
/// `WALK_FEET`.
fn leg_offset(fore: bool, left: bool, gait: f32) -> f32 {
    let foot = match (fore, left) {
        (true, true) => 0,
        (true, false) => 1,
        (false, true) => 2,
        (false, false) => 3,
    };
    let gait = gait.clamp(0.0, 2.0);
    if gait <= 1.0 {
        WALK_FEET[foot] + (TROT_FEET[foot] - WALK_FEET[foot]) * gait
    } else {
        TROT_FEET[foot] + (GALLOP_FEET[foot] - TROT_FEET[foot]) * (gait - 1.0)
    }
}

/// How far a body can drop before it is lying on the ground, in blocks: the
/// height of the belly off the ground. Measured off the model's still parts
/// that are not tails, so a lying animal lies on the bottom of its own body
/// and not on a number.
fn belly_clearance(model: &[Part], species: Species) -> f32 {
    let ground = -species.height() * 0.5 / SCALE;
    model
        .iter()
        .filter(|part| part.gait == Gait::Still && !part.name.contains("tail"))
        .map(|part| part.at[1] - part.size[1] * 0.5 - ground)
        .fold(f32::MAX, f32::min)
        .max(0.0)
        * SCALE
}

/// **An animal standing about does something with itself**: scratches a
/// flank with a hind foot, shakes its head, looks round -- one of the three,
/// for `FIDGET_SECONDS` in every `FIDGET_EVERY`, off its own clock.
///
/// Returned as what it does to the head (a turn and a nod) and to the one
/// hind foot that scratches. **Off the animal's own clock (`Motion::age`),
/// which starts at a different place for every animal** (`Entity::age`), so
/// a herd standing together does not scratch in unison -- the thing that
/// would make three deer read as one deer drawn three times. The window
/// sits at the *end* of the cycle, so an animal that has just come into
/// view, and every pose built with a small age, is simply standing.
///
/// Only four-legged animals standing at their ease on dry ground: nothing
/// grazing (its head is busy), lying, swimming, flying or dying. `idle` is how
/// much of that is true, 0..1 (see `build`), and the fidget is that much of
/// itself.
fn fidget(age: f32, idle: f32) -> (f32, f32, f32) {
    if idle <= 0.0 {
        return (0.0, 0.0, 0.0);
    }
    let cycle = age.div_euclid(FIDGET_EVERY);
    let into = age.rem_euclid(FIDGET_EVERY) - (FIDGET_EVERY - FIDGET_SECONDS);
    if into <= 0.0 {
        return (0.0, 0.0, 0.0);
    }
    let u = into / FIDGET_SECONDS;
    // In and out on a sine, so the fidget starts and stops at rest -- and
    // only as much of it as there is room for (`idle`).
    let envelope = (std::f32::consts::PI * u).sin() * idle;
    match (cycle as i64).rem_euclid(3) {
        // The scratch: head round to the left flank and down, the left hind
        // foot up and working.
        0 => (-envelope, -0.35 * envelope, (0.5 + 0.35 * (into * 18.0).sin()) * envelope),
        // The head shake: quick, and small.
        1 => (0.3 * (into * 22.0).sin() * envelope, 0.0, 0.0),
        // A look round, to one side and back.
        _ => (0.7 * envelope * if (cycle as i64).rem_euclid(2) == 0 { 1.0 } else { -1.0 }, 0.1 * envelope, 0.0),
    }
}

/// How far the legs reach at this speed, 0..1: nought standing, faded in
/// over `STANDING_BAND` above `STANDING`, and growing with the speed to a
/// full stride at four blocks a second.
///
/// **A function of its own so the client can ease it** (`Entity::reach`).
/// The speed is one number a snapshot, and a reach read straight off it
/// fades a stride out across the standing band in the three frames an
/// animal pulling up takes to cross it -- the legs snapping still under a
/// body that is still gliding to a halt.
pub fn reach_of(speed: f32) -> f32 {
    if speed < STANDING {
        return 0.0;
    }
    let eased = ((speed - STANDING) / STANDING_BAND).clamp(0.0, 1.0);
    let eased = eased * eased * (3.0 - 2.0 * eased);
    (speed / 4.0).clamp(0.35, 1.0) * eased
}

/// The whole model, appended to a terrain mesh.
///
/// `walked` is how far this animal has gone in total and `speed` is how
/// fast it is going now -- both measured by the client from the
/// snapshots it is already interpolating between, so a walk cycle costs
/// the server nothing at all. See `Entity::gait`.
#[allow(clippy::too_many_arguments)]
pub fn build(
    species: Species,
    centre: Vec3,
    yaw: f32,
    motion: Motion,
    layers: &FaceLayers,
    light: (u8, u8),
    vertices: &mut Vec<crate::engine::mesh::Vertex>,
    indices: &mut Vec<u32>,
) {
    build_parts(parts(species), species, centre, yaw, motion, layers, light, vertices, indices);
}

/// `build`, for a model that is not necessarily the one loaded for the
/// species: a test holding a model read from an edited file beside the
/// shipped one draws both through here, so what it compares is what the
/// game would draw.
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_parts(
    model: &[Part],
    species: Species,
    centre: Vec3,
    yaw: f32,
    motion: Motion,
    layers: &FaceLayers,
    light: (u8, u8),
    vertices: &mut Vec<crate::engine::mesh::Vertex>,
    indices: &mut Vec<u32>,
) {
    let Motion {
        walked,
        speed,
        rise,
        beat,
        hurt,
        head,
        turning,
        flinch_side,
        age,
        youth,
        fallen,
        tack,
        gait,
        lie,
        glance,
        swim,
        settled,
        hip,
        reach,
        wings,
        pose: posing,
        lean: motion_lean,
    } = motion;
    let posing = posing.clamp(0.0, 1.0);
    let posed = posing > 0.5;
    // **A young animal is the model laid out again at its size, in whole
    // texels** (`young`), not the model scaled: a fawn at six tenths of a deer
    // drawn by scaling is a deer whose every texel is six tenths of a pixel,
    // which is the thing this game's models were rebuilt to stop being.
    let grown;
    let (model, scale) = if youth > 0.0 {
        grown = young(model, species, primitive_shared::youth::size(1.0 - youth));
        (&grown[..], 1.0)
    } else {
        (model, 1.0)
    };
    // A sheep's coat off (`horse::TACK_SHORN`), read before the byte is
    // narrowed to the horse's: it is the one bit that means something on a
    // sheep.
    let shorn = species == Species::Sheep && tack & TACK_SHORN != 0;
    // ...and a fox's jaws full (`horse::TACK_CARRYING`), on the same terms.
    let carrying = species == Species::Fox && tack & TACK_CARRYING != 0;
    // Only a horse wears anything; a stray bit on another animal draws nothing.
    let tack = if species == Species::Horse { tack } else { 0 };
    // The death fall, eased so it goes slowly at first and hits the ground.
    // See `Motion::fallen`.
    let falling = fallen.clamp(0.0, 1.0);
    let falling = falling * falling;
    // ...and a dead animal walks nowhere, whatever speed the snapshots say it
    // is sliding at.
    let speed = if falling > 0.0 { 0.0 } else { speed };
    // **Two things keep the legs honest**, and each one was a way the
    // animals looked wrong.
    //
    // The dead zone: an animal bleeding off its momentum is not walking,
    // and without a floor it performs a full stride while drifting to a
    // halt. The amplitude: legs at a crawl swing as far as legs at a
    // gallop unless the swing is scaled by how fast the animal is
    // actually going. And the third is not here at all -- it is the
    // server refusing to let a stopped animal keep creeping, which is
    // what put it in the dead zone in the first place.
    //
    // **The dead zone has a shoulder on it**, and that was the second half
    // of the twitch. A hard edge at `STANDING` meant the legs went from a
    // third of a stride to nothing between two frames every time an animal
    // set off or pulled up -- a snap, on the one part of the model a player
    // is watching. Over the sixteenth of a block a second above the floor,
    // the swing is faded in instead. Nothing creeps through: the server
    // stops a standing animal dead (`walk`'s "an animal that has decided to
    // stand still stands still"), so the band is crossed by something that
    // really is setting off.
    //
    // ...and the reach itself can be handed in eased (`Motion::reach`), which
    // is how a living animal on screen gets it: see `reach_of`.
    let pace = if falling > 0.0 { 0.0 } else { reach.unwrap_or_else(|| reach_of(speed)).clamp(0.0, 1.0) };
    let swing = SWING * pace;
    let phase = walked * STRIDE;
    // **A bird in the air is a different drawing**: wings spread and
    // beating, legs tucked. See `GULL` and `AIRBORNE_SPEED`.
    //
    // **The wings answer to whether it is flying, the body to how fast.**
    // The wings are out while the server says so (`Motion::wings`, from
    // `Attitude::Flying`): open before the feet leave the ground, shut when
    // they touch it. The tucked legs, the bank and the pitch still wait for
    // the speed of flight, so a bird standing with its wings going out has
    // its feet under it, and one flaring in over the branch has them down.
    let fast = species.flies() && speed > AIRBORNE_SPEED;
    let spread = match wings {
        Some(open) if species.flies() => open.clamp(0.0, 1.0),
        _ => {
            if fast {
                1.0
            } else {
                0.0
            }
        }
    };
    let wings_out = spread > 0.0;
    let aloft = fast && wings_out;
    // How steeply it is going, and therefore how hard it is working: see
    // `flight_path`. Nought for everything that walks, so nothing below has
    // to ask twice whether this is a bird.
    let climb = if aloft { flight_path(speed, rise) } else { 0.0 };
    let flap = if aloft { wingbeat(beat, speed, climb) } else { 0.0 };
    // **The flare**, 0..1: slowed *and* sinking, which is a landing and not a
    // dive. See `FLARE_SPEED`.
    let flare = if aloft {
        let slowed = ((FLARE_SPEED - speed) / (FLARE_SPEED - AIRBORNE_SPEED)).clamp(0.0, 1.0);
        let sinking = (-climb / FLARE_PATH).clamp(0.0, 1.0);
        slowed * sinking
    } else {
        0.0
    };
    // **The lean.** A turn is a bank, and only while there is speed to bank
    // with: see `ground_lean` -- eased by the client where it has one
    // (`Motion::lean`) -- and in the air the bank *is* the turn, which is why
    // it is several times as far over (`AIR_LEAN_PER_TURN`).
    let lean = if aloft {
        (turning * AIR_LEAN_PER_TURN).clamp(-AIR_LEAN_MOST, AIR_LEAN_MOST)
    } else {
        let lean = motion_lean.unwrap_or_else(|| ground_lean(species, speed, turning));
        lean.clamp(-LEAN_MOST, LEAN_MOST) * (1.0 - falling)
    };
    // **...about the feet, not the middle.** A roll about the animal's centre
    // swings its hooves out from under it by half its height times the lean,
    // and lifts the outside ones off the ground: the eleven degrees this
    // replaced stood a walking sheep on two legs. A body leaning into a turn
    // pivots on what it stands on, so the shift below puts the feet back.
    let feet = if aloft { 0.0 } else { species.height() * 0.5 * primitive_shared::youth::size(1.0 - youth) * lean.sin() };
    // **The pitch**: nose up on a climb, down on a glide, and up again in
    // the flare. See `PITCH_PER_PATH`.
    let pitch = if aloft {
        (climb * PITCH_PER_PATH).clamp(-PITCH_MOST, PITCH_MOST) + FLARE_PITCH * flare
    } else {
        0.0
    };
    // **The flinch.** See `STAGGER_ROLL`: the number was already on the wire
    // for the red tint, and this is the body moving with the blow.
    let flash = hurt.unwrap_or(0.0);
    // Which way this blow threw it -- see `Motion::flinch_side`. Taken as a
    // sign rather than trusted as a number, so nothing off the wire can roll
    // an animal further than a blow is allowed to.
    let side = if flinch_side < 0.0 { -1.0 } else { 1.0 };
    // **The gait, the rest and the water**, for everything with four legs.
    // See `gait_of` for the gaits, `Motion::lie` and `Motion::swim` for the
    // other two, and `fidget` for what a standing animal does with itself.
    let four = four_legged(species);
    // **The ostrich lies down too**: on its nest, legs folded under it
    // (`Attitude::Resting`), which is the one thing a bird on two legs here
    // does that the four-legged do. Everything else about lying is theirs.
    let lies = four || species == Species::Ostrich;
    let gait = gait.unwrap_or_else(|| gait_of(species, speed)).clamp(0.0, 2.0);
    let lie = if lies { lie.clamp(0.0, 1.0) * (1.0 - falling) } else { 0.0 };
    let swim = swim.clamp(0.0, 1.0) * (1.0 - falling);
    let gallop = (gait - 1.0).clamp(0.0, 1.0);
    let trot = 1.0 - (gait - 1.0).abs().min(1.0);
    let moving = swing / SWING;
    let (bob, rock) = if four && !aloft {
        let dry = (1.0 - swim) * moving;
        (
            phase.sin().abs() * (TROT_BOB * trot + GALLOP_BOB * gallop) * species.height() * dry,
            GALLOP_ROCK * gallop * (phase + std::f32::consts::FRAC_PI_2).sin() * dry,
        )
    } else {
        (0.0, 0.0)
    };
    // **A frog hops**: half the stride in the air, hind legs thrown back.
    let hop = if species == Species::Frog { (phase * 0.5).sin().max(0.0) * moving } else { 0.0 };
    let drop = if lies { lie * LIE_DROP * belly_clearance(model, species) } else { 0.0 };
    // **Into the shell, under the sand**: what sinks when a turtle hides is
    // the shell onto the ground (`SHELL_SETTLE`), and what sinks when a sand
    // viper does is all of it but its eyes and horns (`BURIED`). Eased with
    // the pose, so the going down is seen.
    let sunk = match species {
        Species::Turtle => SHELL_SETTLE * SCALE * posing,
        Species::SandViper => (species.height() - BURIED * SCALE).max(0.0) * posing,
        _ => 0.0,
    };
    // **The ostrich's sway and its reach**, at a run: see `OSTRICH_SWAY`.
    let (sway, reach_out) = if species == Species::Ostrich && !aloft {
        // From a little over its walk to its full run, by the speed: a bird
        // has no trot to read it off.
        let walk = species.walk_speed() * 1.2;
        let running = ((speed - walk) / (species.run_speed() * 0.8 - walk)).clamp(0.0, 1.0) * moving;
        (OSTRICH_SWAY * running * phase.sin(), OSTRICH_REACH * running)
    } else {
        (0.0, 0.0)
    };
    // **The knees go first**: the fore end drops before the body rolls. Ends
    // at nought, which is the carcass's pitch (`fallen_pose`).
    let buckle = if four { -FALL_BUCKLE * (std::f32::consts::PI * falling).sin() } else { 0.0 };
    let trim = if four { SWIM_TRIM * swim } else { 0.0 };
    // A duck with its head down on the water is upended, tail to the sky.
    let dabble = if species == Species::Duck { swim * ((-head - 0.5) / 0.3).clamp(0.0, 1.0) } else { 0.0 };
    // **How much of a fidget there is room for**, as a weight rather than a
    // gate: settled on its feet, head up, not lying, not swimming -- each a
    // number that moves smoothly, so the fidget fades in and out with them.
    let idle = if four && !aloft && falling == 0.0 {
        settled.clamp(0.0, 1.0) * (1.0 - lie) * (1.0 - swim)
    } else {
        0.0
    };
    let (fidget_turn, fidget_nod, scratch) = fidget(age, idle);
    // Which hip a lying animal leans onto: its own (`Motion::hip`).
    let hip = if hip < 0.0 { -1.0 } else { 1.0 };
    let standing = Pose {
        pitch: pitch + rock + trim + buckle - DABBLE * dabble,
        roll: lean + STAGGER_ROLL * flash * side + LIE_ROLL * lie * hip + sway,
        // Sideways along the flinch, so the body is shoved rather than
        // pivoted on the spot. Negative because `Pose::shift` is taken *off*
        // every local point -- see its own note. Down by the lying, up by
        // the bob and the hop, on the same terms -- and down into a shell or
        // the sand (`sunk`).
        shift: Vec3::new(-STAGGER_SHOVE * flash * side + feet, drop + sunk - bob - hop * species.height() * 0.8, 0.0),
        scale,
        glance: (glance + fidget_turn).clamp(-1.3, 1.3),
        neck: neck_of(model),
    };
    // **Going down: from the standing pose to the carcass's**, roll and shift
    // together. The carcass is placed by its underside on the ground and the
    // living by their middle, so the lying pose is lifted by half the height
    // to be placed from the same centre -- which is what makes the last frame
    // of the fall the carcass the mesher will draw in its place.
    let pose = if falling > 0.0 {
        let rest = fallen_pose(species);
        let lying = rest.shift + Vec3::Y * (species.height() * 0.5);
        Pose {
            roll: standing.roll + (rest.roll - standing.roll) * falling,
            shift: standing.shift + (lying - standing.shift) * falling,
            // A dead bird is not flying, so there is no pitch to ease out of.
            pitch: standing.pitch * (1.0 - falling),
            scale: standing.scale,
            // ...and the head comes round to the body as it goes over.
            glance: standing.glance * (1.0 - falling),
            neck: standing.neck,
        }
    } else {
        standing
    };

    // A nod, at the *same* rate as the legs and a fraction of the amplitude.
    // It used to run at twice the rate, which is not a nod, it is a tic: a
    // head bobs once per stride, because it is the stride that bobs it.
    //
    // ...over wherever the attitude is carrying the head. The two add because
    // they are two different things happening to one neck: a grazing animal
    // that takes a step still bobs, and a head that has reached the grass has
    // stopped bobbing already, because it has stopped walking and `swing` is
    // zero. Named once because a halter nods with the head it is on (`tack`).
    let nod = head + phase.sin() * swing * 0.10 + fidget_nod - reach_out;
    // **The wave down a snake**, in texels across: see `SLITHER`. Its phase
    // is the distance gone, as a leg's is, so a snake lying still is a
    // snake lying in the S it was drawn in -- and on the grid.
    let wave = |n: i8| SLITHER * pace * (walked * SLITHER_RATE - f32::from(n) * SLITHER_STEP).sin();

    for part in model {
        if !part.gait.shown_posed(wings_out, posed) {
            continue;
        }
        // The coat that grew out, gone with the shears: see `FLEECE`.
        if shorn && part.name.starts_with(FLEECE) {
            continue;
        }
        // The herd's stallion: the same boxes, a heavier neck and mane. See
        // `stallion`.
        let heavier;
        let part = if tack & TACK_STALLION != 0 {
            heavier = stallion(part);
            &heavier
        } else if shorn && part.name == FLEECE_PART {
            heavier = cropped(part);
            &heavier
        } else if flare > 0.0 && part.name.contains("tail") {
            // The fan. See `TAIL_FAN`: the box itself is grown, because a
            // spread tail is a different shape and not a different angle.
            heavier = fanned(part, flare);
            &heavier
        } else if let Gait::Coil(n) | Gait::CoilUnposed(n) = part.gait {
            // A length of snake, slid across by the wave: a different place,
            // not a different angle, so the box is moved rather than turned.
            // ...and the tail's tip twitches on its own while the rest lies
            // still, the snake's one fidget: `secondary`'s swish, as a slide.
            let twitch = if part.name.contains("tail") {
                SLITHER * 0.5 * (age * TAIL_SWISHES * std::f32::consts::TAU).sin()
            } else {
                0.0
            };
            heavier = Part { at: [part.at[0] + wave(n) + twitch, part.at[1], part.at[2]], ..*part };
            &heavier
        } else {
            part
        };
        // The cropped fleece wears the hide under the wool, as the carcass's
        // second stage does (`Dressing::Hide`): one look for "the wool is off"
        // alive and dead.
        let dressing = if shorn && part.name == FLEECE_PART { Dressing::Hide } else { Dressing::Coat };
        let angle = match part.gait {
            Gait::Folded | Gait::Coil(_) | Gait::CoilUnposed(_) | Gait::Posed | Gait::Unposed => 0.0,
            // **An ostrich's two legs**: the fowl's walk, folded under it on
            // the nest (`Motion::lie`) the way a hind leg folds.
            Gait::LegFront | Gait::LegBack if species == Species::Ostrich => {
                let stride = if part.gait == Gait::LegFront { phase.sin() } else { -phase.sin() } * swing;
                stride * (1.0 - lie) * (1.0 - falling) + LIE_FOLD * lie
            }
            // **Up under the tail across the bay, forward for the branch.**
            // See `LEG_TUCK`: legs left hanging are an undercarriage nobody
            // retracted. They pass through the standing pose on the way, so
            // the moment the wings fold the feet are already down.
            Gait::LegFront | Gait::LegBack if aloft => LEG_TUCK + (LEG_REACH - LEG_TUCK) * flare,
            // **The head is the steadiest part of a bird**, and that is not
            // a figure of speech: it holds level while the body pitches
            // under it, which is why it is given the pitch back. Not nodding
            // either -- there is no stride to nod to.
            Gait::Head if aloft => -pitch,
            // Raised over the back while they open or close, the beat once
            // they are out (`Motion::wings`).
            Gait::Wing(_) => WINGS_RAISED * (1.0 - spread) + (if aloft { flap } else { GLIDE }) * spread,
            // Stiff, when it is dead: the stride goes, the legs kick out as it
            // goes over and lock straight as it lands -- straight, because
            // that is how the carcass lies (`fallen_pose`, every swing
            // nought), and a body that landed splayed would snap its legs in
            // when the block took over.
            // **Four legs, each on its own place in the gait** -- see
            // `leg_offset` -- paddling in the water, folded under a lying
            // body, and one hind foot at a scratch. The death kick is the
            // pair's, as it always was.
            Gait::LegFront | Gait::LegBack if four => {
                let (fore, left) = (part.at[2] < 0.0, part.at[0] < 0.0);
                let offset = std::f32::consts::TAU * leg_offset(fore, left, gait);
                let stride = (phase + offset).sin() * swing * (1.0 + 0.15 * gallop) * (1.0 - falling);
                let paddle = (age * PADDLE_RATE + offset).sin() * PADDLE;
                let fold = if fore { -LIE_FOLD } else { LIE_FOLD };
                let kick = STIFF_LEGS * (std::f32::consts::PI * falling).sin();
                let kick = if part.gait == Gait::LegFront { kick } else { -kick };
                let scratching = if !fore && left { scratch } else { 0.0 };
                (stride * (1.0 - swim) + paddle * swim) * (1.0 - lie) + fold * lie + kick + scratching
            }
            // **A frog's legs hop**: the hind pair thrown back while it is
            // in the air, the fore pair reaching; kicking together in the
            // water.
            Gait::LegFront | Gait::LegBack if species == Species::Frog => {
                let kick = (age * PADDLE_RATE).sin().max(0.0) * swim;
                if part.at[2] < 0.0 {
                    0.5 * hop
                } else {
                    -1.2 * (hop + kick).min(1.0)
                }
            }
            // A bird's feet paddle under it on the water, one after the other.
            Gait::LegFront | Gait::LegBack if swim > 0.0 && !aloft => {
                let paddle = (age * PADDLE_RATE).sin() * PADDLE * swim;
                if part.gait == Gait::LegFront { paddle } else { -paddle }
            }
            Gait::LegFront => phase.sin() * swing * (1.0 - falling) + STIFF_LEGS * (std::f32::consts::PI * falling).sin(),
            Gait::LegBack => -phase.sin() * swing * (1.0 - falling) - STIFF_LEGS * (std::f32::consts::PI * falling).sin(),
            // See `nod`.
            Gait::Head => nod,
            // A fanned tail is dropped as well as spread: it is a brake, and
            // a brake edge-on to the air brakes nothing. See `TAIL_DROP`.
            Gait::Still if flare > 0.0 && part.name.contains("tail") => -TAIL_DROP * flare,
            // A flying bird's tail does not swish, and nothing else it has
            // is a part that moves on its own.
            Gait::Still if aloft => 0.0,
            // **A lying animal's tail lies out behind it**, rather than
            // hanging down through the ground it is lying on: a horse's tail
            // reaches two thirds of the way to its hocks.
            //
            // Laid back if it hangs, and let droop a little if it is carried
            // out behind: the same turn that lays a horse's tail along the
            // ground lifts a fox's brush into the air.
            Gait::Still if lie > 0.0 && part.name.contains("tail") => {
                // Which way it hangs is where its middle is from its joint:
                // below it is hanging, behind it is carried out.
                let joint = part.pivot.unwrap_or([part.at[1] + part.size[1] * 0.5, part.at[2]]);
                let hanging = joint[0] - part.at[1] > (part.at[2] - joint[1]).abs();
                let laid = if hanging { -TAIL_LIE } else { TAIL_DROOP };
                secondary(part.name, age, phase, swing) * (1.0 - lie) + laid * lie
            }
            // **Still, unless the model named it something that is not.** See
            // `secondary`: a tail and an ear are the two parts that move when
            // nothing else does, and the files already say which is which.
            Gait::Still => secondary(part.name, age, phase, swing),
        };
        append_part_posed(
            part, species, centre, yaw, angle, pose, dressing, hurt, layers, light,
            vertices, indices,
        );
    }

    if tack & (TACK_SADDLE | TACK_BAGS | TACK_HALTER) != 0 {
        append_tack(model, tack, centre, yaw, nod, pose, hurt, layers, light, vertices, indices);
    }

    // **What a fox has in its jaws** (`horse::TACK_CARRYING`): a bundle of
    // feathers slung across the muzzle, hung from the head so it nods and
    // turns with it. The grouse's own plumage, because the grouse is what a
    // fox is seen carrying and a player has to know it for their bird.
    if carrying {
        if let Some(muzzle) = model.iter().find(|part| part.name == "muzzle") {
            // Six texels across the jaws, two deep and as long as the muzzle,
            // hung under it: on the grid, as the fox is.
            let kill = Part {
                name: "kill",
                at: [muzzle.at[0], muzzle.at[1] - muzzle.size[1] * 0.5 - 1.0, muzzle.at[2]],
                size: [6.0, 2.0, muzzle.size[2]],
                skin: Skin::Hide,
                gait: Gait::Head,
                pivot: muzzle.pivot,
                ..PART
            };
            append_part_posed(
                &kill, Species::Fowl, centre, yaw, nod, pose, Dressing::Coat, hurt, layers, light,
                vertices, indices,
            );
        }
    }
}

/// A model at `size` of itself, every face on the texel grid.
///
/// **Laid out again, not scaled**: every plane of every box is taken to
/// `size` of where it was, measured from the animal's feet and its middle --
/// so it stands on the ground its smaller collider stands on -- and rounded
/// to the nearest texel of the model's own grid, planes and not boxes, so
/// two boxes that met still meet. A box the rounding closes up is a texel
/// thick. What it costs is that a fawn grows in steps of a texel rather than
/// smoothly -- over days, where nobody sees a step -- and what it buys is a
/// fawn made of the same pixels its mother is (`logic::voxel_grid`).
///
/// The joints are scaled and not rounded: a joint is a point the box turns
/// about, not a face.
pub(crate) fn young(model: &[Part], species: Species, size: f32) -> Vec<Part> {
    // The file's frame: feet at nought, which is the centre less half the
    // collider's height (`models::animal_parts`).
    let lift = species.height() * 8.0;
    // Where the model's own grid sits across it: a half for an animal an odd
    // number of texels wide, nought otherwise (see `Gait::Wing`). Up and
    // along, the file's planes are whole sixteenths.
    let across = model.first().map_or(0.0, |part| (part.at[0] - part.size[0] * 0.5).rem_euclid(1.0));
    let offsets = [across, 0.0, 0.0];
    let snap = |x: f32, axis: usize| {
        let o = offsets[axis];
        ((x - o) * size).round() + o
    };
    model
        .iter()
        .map(|part| {
            let mut at = part.at;
            let mut extent = part.size;
            for axis in 0..3 {
                let shift = if axis == 1 { lift } else { 0.0 };
                let lo = part.at[axis] - part.size[axis] * 0.5 + shift;
                let hi = part.at[axis] + part.size[axis] * 0.5 + shift;
                let (a, mut b) = (snap(lo, axis), snap(hi, axis));
                if b - a < 1.0 {
                    b = a + 1.0;
                }
                at[axis] = (a + b) * 0.5 - shift * size;
                extent[axis] = b - a;
            }
            Part {
                at,
                size: extent,
                pivot: part.pivot.map(|[y, z]| [y * size, z * size]),
                ..*part
            }
        })
        .collect()
}

/// How far the top of a saddle's seat is over the horse's back, in
/// sixteenths: the leather over the pad.
const SADDLE_SEAT: f32 = 1.4;

/// How high the top of a saddle's seat is, in blocks over a grown horse's
/// feet: what a rider sits on.
///
/// **Measured off the loaded model, not written down beside it**, for the
/// reason `half_extents` is: the saddle is laid on the top of the horse's
/// `body` box (`append_tack`), so a horse made taller in Blockbench carries
/// its saddle up with it -- and the rider, whose seat this is
/// (`player_model::mount_drop`), goes up with the saddle rather than being
/// left sitting in the horse's back.
pub fn saddle_top() -> f32 {
    let body = parts(Species::Horse).iter().find(|part| part.name == "body");
    let back = body.map_or(0.0, |body| body.at[1] + body.size[1] * 0.5);
    (back + SADDLE_SEAT) * SCALE + Species::Horse.height() * 0.5
}

/// The herd stallion's version of a part: the same box, heavier where a
/// stallion is heavier.
///
/// **Scaled in code rather than a second model file**, because what makes
/// a stallion is two proportions and not a shape: a crest of neck a
/// sixteenth wider and a mane half again as thick and standing higher. A
/// `horse_stallion.bbmodel` would be twenty-three boxes copied to change
/// seven of them, and the day the mare's legs are moved the stallion's
/// would stay where they were. Rejected too: **a darker picture**, which is
/// a second sheet and a layer for a difference the bay's mane already
/// makes black -- at forty blocks what a player picks out is the outline.
fn stallion(part: &Part) -> Part {
    let mut heavier = *part;
    // In whole texels, a texel a side: a stallion is a mare's model on the
    // same grid (`logic::voxel_grid`), not one grown by six tenths.
    if part.name.starts_with("mane fall") {
        // **The falls hang a texel further out, the same size.** Grown like
        // the crest they stood inside the heavier neck with its planes --
        // the top and both ends of the middle fall were the neck's own, and
        // a wild stallion's neck flickered where the mane hangs.
        heavier.at[0] += part.at[0].signum();
    } else if part.name.starts_with("mane") || part.name == "forelock" {
        heavier.size[0] += 2.0;
        // Grown upward only -- its foot stays in the crest -- and by a whole
        // sixteenth.
        heavier.size[1] += 1.0;
        heavier.at[1] += 0.5;
    } else if part.name == "neck" || part.name == "neck middle" {
        // The neck, where a stallion's crest is: a texel wider each side,
        // which puts it a texel outside the head's sides rather than in their
        // plane.
        heavier.size[0] += 2.0;
        // ...and so as wide as the barrel: its last texel, which ran into the
        // body, put its sides in the flanks' planes. It stops where the
        // barrel begins.
        if part.name == "neck" {
            heavier.size[2] -= 1.0;
            heavier.at[2] -= 0.5;
        }
    } else if part.name == "chest" {
        // The chest is inside a stallion's neck whole, and its back would be
        // in the shortened neck's: a texel shorter, and still unseen.
        heavier.size[2] -= 1.0;
        heavier.at[2] -= 0.5;
    }
    heavier
}

/// The sheep's part that is its fleece (`assets/models/animals/sheep.bbmodel`):
/// the body box, which the legs and the head hang off.
const FLEECE_PART: &str = "body";

/// **What the shears take**: every part of a model whose name starts with
/// this -- the clumps and ridges of a coat grown out over the body, the
/// collar round the neck, the top-knot on the poll.
///
/// The fleece used to be the body box alone, cropped when shorn, and a body
/// that is one box with a picture of wool on it is the "primitive cube" the
/// rework was asked to replace: a fleece is a bumpy outline, and it is the
/// outline that changes when it comes off. So the bumps are boxes of their
/// own and go with the wool -- alive (`TACK_SHORN`) and on a carcass once its
/// first cut is made (`fallen_parts`) -- and the body is still cropped under
/// them, so a shorn sheep is slimmer as well as smoother.
pub(crate) const FLEECE: &str = "fleece";

/// A shorn sheep's body: the fleece's box close-cropped -- a sixteenth off
/// each flank and off the back and the belly, and nothing off its length.
///
/// **Not off its length**, because the head is hung at the body's front and
/// the tail at its back: a shorter box opened a gap at the neck. And from the
/// belly as well as the back, so more of the legs shows under it -- which is
/// what a sheep just sheared looks like, and what tells one from a ewe in full
/// fleece across a pen before the colour does.
fn cropped(part: &Part) -> Part {
    let mut bare = *part;
    bare.size[0] -= 2.0;
    bare.size[1] -= 2.0;
    bare
}

/// A landing bird's tail: fanned, `flare` of the way to `TAIL_FAN`.
///
/// Wider and longer, and grown *backward* -- its front edge stays where the
/// body ends. Grown about the middle it would slide a third of its length
/// into the rump, and what shows of a box inside another box is nothing at
/// all, which would have read as a tail that got shorter as it spread.
fn fanned(part: &Part, flare: f32) -> Part {
    let mut spread = *part;
    // **In whole texels**: a texel each side at a time across, and a texel at
    // a time back, so the fan opens in steps of the grid everything else is
    // on (`logic::voxel_grid`) -- a fan grown smoothly is a tail whose edges
    // are fractions of a texel for the whole of a landing.
    let wider = (part.size[0] * TAIL_FAN * flare * 0.5).round() * 2.0;
    let longer = (part.size[2] * TAIL_FAN * flare).round();
    spread.size[0] += wider;
    spread.size[2] += longer;
    // What it gained in length, away from the body: the model faces -Z, so a
    // tail is at +Z and its front edge is the smaller one.
    spread.at[2] += longer * 0.5;
    spread
}

/// What a piece of tack is made of.
#[derive(Clone, Copy)]
enum Tack {
    /// The cured skin of the hide frame (`Material::Leather`), cut from
    /// inside its laced margin -- see `append_tack`.
    Leather,
    /// A saddle pad: the wool block's own picture.
    Fleece,
    /// Stirrups, bit rings and buckles.
    Iron,
}

/// One box of tack, in sixteenths, as `[x0, y0, z0]..[x1, y1, z1]` in the
/// horse's own frame (its centre, -Z forward), and what it is made of.
struct Strap {
    name: &'static str,
    from: [f32; 3],
    to: [f32; 3],
    of: Tack,
    /// Rides the head -- nods with it, about the same joint -- rather than
    /// the body.
    on_head: bool,
}

/// A strap, and the same strap on the horse's other side.
fn both_sides(out: &mut Vec<Strap>, strap: Strap) {
    let mirrored = Strap { from: [-strap.to[0], strap.from[1], strap.from[2]], to: [-strap.from[0], strap.to[1], strap.to[2]], ..strap };
    out.push(strap);
    out.push(mirrored);
}

/// The tack on a horse, from the bits of `horse::TACK_*` it is wearing.
///
/// **Laid on the model's own boxes, not on numbers of its own.** The
/// saddle's height is the top of `body`, its skirts are the width of it,
/// the halter goes round whatever `muzzle` and `head` are -- so a horse
/// reshaped in Blockbench keeps its saddle on its back and its halter on
/// its face. Along the body the saddle is fixed at the middle, because the
/// middle is where the server puts the rider (`horse::RIDER_LIFT`, at the
/// horse's own x and z) whatever shape the horse is.
///
/// **Drawn in code rather than as more boxes in the model file**, toggled by
/// group name the way `loaded` and `bare` toggle a rack's skin. Rejected,
/// because the file's pictures are the *animal's* sheet: a saddle in it would
/// have to be painted into the horse's squares -- a leather tile in the slot
/// the sheet calls `Tusk` -- which is the confusion `Skin` exists to stop,
/// and what the tack is made of is already in the atlas as the hide frame's
/// leather, the wool block and the furniture's iron. Rejected too: **tack
/// as a second entity** riding the horse, which is a snapshot and an
/// interpolation for boxes that never leave it.
///
/// Every face kept clear of every other it could lie flush with by a fifth
/// of a sixteenth or more, for `model_overlap`'s reason: a skirt flush with
/// the pad under it is two pictures the depth buffer picks between.
#[allow(clippy::too_many_arguments)]
fn append_tack(
    model: &[Part],
    tack: u8,
    centre: Vec3,
    yaw: f32,
    nod: f32,
    pose: Pose,
    hurt: Option<f32>,
    layers: &FaceLayers,
    light: (u8, u8),
    vertices: &mut Vec<crate::engine::mesh::Vertex>,
    indices: &mut Vec<u32>,
) {
    use crate::engine::mesh::Material;
    let named = |name: &str| model.iter().find(|part| part.name == name);
    let (Some(body), Some(head), Some(muzzle)) = (named("body"), named("head"), named("muzzle")) else {
        return;
    };
    let top = |part: &Part| part.at[1] + part.size[1] * 0.5;
    let bottom = |part: &Part| part.at[1] - part.size[1] * 0.5;
    let back = top(body);
    let belly = bottom(body);
    let flank = body.size[0] * 0.5;
    // **Where the model's own boxes stand proud of the barrel**, which the
    // tack has to keep out of the planes of: the croup a texel over the back
    // behind the saddle, and the belly a texel under it. Laid against the
    // body's box alone, the pad's top lay in the croup's top, the bag strap
    // lay inside the croup and the girth's underside in the belly's -- two
    // pictures on one plane, which the depth buffer settles differently every
    // frame: the flicker a rider saw on the saddle's back edge
    // (`model_overlap`).
    let croup_front = named("croup").map_or(5.0, |croup| croup.at[2] - croup.size[2] * 0.5).min(5.0);
    let under = named("belly").map_or(belly, bottom).min(belly);
    let mut straps = Vec::new();
    let strap = |name, from, to, of| Strap { name, from, to, of, on_head: false };

    // **Every strap a whole number of texels, a texel proud of what it lies
    // on** (`logic::voxel_grid`). The tack was laid in fifths and quarters of
    // a sixteenth -- a skirt a fifth off the pad, a girth a fifth round the
    // barrel -- which kept faces out of each other's planes and drew a sliver
    // of a texel along every edge. On the grid a strap either stands a texel
    // off what it covers or meets it face to face, the two faces pointing
    // opposite ways.
    if tack & TACK_SADDLE != 0 {
        // The pale fleece under it, showing at the edges: without it a
        // leather saddle on a bay horse is brown on brown. Over the back and a
        // texel down each side.
        straps.push(strap("pad", [-flank - 1.0, back - 2.0, -5.0], [flank + 1.0, back + 1.0, croup_front], Tack::Fleece));
        // The seat on the pad, with a pommel before it and a higher cantle
        // behind: the three boxes that make a saddle rather than a blanket.
        straps.push(strap("seat", [-3.0, back + 1.0, -4.0], [3.0, back + 2.0, 4.0], Tack::Leather));
        straps.push(strap("pommel", [-2.0, back + 2.0, -4.0], [2.0, back + 3.0, -2.0], Tack::Leather));
        straps.push(strap("cantle", [-2.0, back + 2.0, 2.0], [2.0, back + 4.0, 4.0], Tack::Leather));
        // The girth, round the barrel behind the forelegs.
        straps.push(strap("girth", [-flank - 1.0, under - 1.0, -3.0], [flank + 1.0, back - 2.0, -1.0], Tack::Leather));
        both_sides(&mut straps, strap("skirt", [-flank - 2.0, back - 6.0, -4.0], [-flank - 1.0, back, 3.0], Tack::Leather));
        // The stirrups hang whether anybody is in them: an empty saddle
        // with its irons down is a horse waiting for somebody. With a rider
        // on, each iron is under a boot -- where the rider's own model says
        // the sole is (`player_model::rider_foot`), to the nearest texel --
        // and not down against the horse's side.
        both_sides(&mut straps, strap("stirrup leather", [-flank - 3.0, back - 8.0, 0.0], [-flank - 2.0, back - 1.0, 1.0], Tack::Leather));
        if tack & TACK_RIDDEN != 0 {
            let sole = crate::logic::player_model::rider_foot() / SCALE;
            let lift = (primitive_shared::horse::RIDER_LIFT - Species::Horse.height() * 0.5) / SCALE;
            let (x, y, z) = (sole.x.round(), (sole.y + lift - back).round() + back, sole.z.round());
            both_sides(&mut straps, strap("stirrup", [-x - 1.0, y - 1.0, z - 1.0], [-x + 1.0, y, z + 1.0], Tack::Iron));
        } else {
            both_sides(&mut straps, strap("stirrup", [-flank - 4.0, back - 9.0, -1.0], [-flank - 2.0, back - 8.0, 2.0], Tack::Iron));
        }
    }
    if tack & TACK_BAGS != 0 {
        // Behind the saddle, over the loins, where a pack animal carries
        // its load -- and where a rider's legs are not.
        // Hung against the hip, and not through it: the bag's box used to take
        // in the hip's and share its front, its top and its underside, so the
        // hip and the leather fought over all three. Outside the hip now, with
        // the lid reaching over the hip's top to the barrel, and the strap
        // over the croup a texel proud of it rather than inside it.
        both_sides(&mut straps, strap("bag", [-flank - 3.0, back - 8.0, 6.0], [-flank - 1.0, back - 1.0, 10.0], Tack::Leather));
        both_sides(&mut straps, strap("bag lid", [-flank - 3.0, back - 1.0, 6.0], [-flank, back, 10.0], Tack::Leather));
        both_sides(&mut straps, strap("bag buckle", [-flank - 4.0, back - 3.0, 7.0], [-flank - 3.0, back - 2.0, 8.0], Tack::Iron));
        straps.push(strap("bag strap", [-flank, back + 1.0, 6.0], [flank, back + 2.0, 8.0], Tack::Leather));
    }
    if tack & TACK_HALTER != 0 {
        let head_strap = |name, from, to, of| Strap { name, from, to, of, on_head: true };
        let (mw, hw) = (muzzle.size[0] * 0.5, head.size[0] * 0.5);
        let muzzle_front = muzzle.at[2] - muzzle.size[2] * 0.5;
        let head_front = head.at[2] - head.size[2] * 0.5;
        let head_back = head.at[2] + head.size[2] * 0.5;
        // Across the upper third of the long face.
        let cheek = top(muzzle) - 2.0;
        // A band round the nose, a strap up each cheek, and one over the
        // poll behind the ears: what reads as "somebody's horse" across a
        // field, which is the halter's whole job (`horse::TACK_HALTER`). A
        // texel proud of the face everywhere.
        //
        // **None of them in a plane of the head's own boxes**, which they
        // were: the band sat on the joint of the muzzle and the face with its
        // back in the face's front and its underside in the lip's, and the
        // headpiece's back lay in the back of the head and the jaw. Each is
        // now a texel either side of such a joint -- the band across it, over
        // the nose and down its sides; the headpiece across the poll -- so
        // the faces it shares a place with point the other way or are inside.
        straps.push(head_strap(
            "noseband",
            [-mw - 1.0, bottom(muzzle) + 1.0, muzzle_front + 1.0],
            [mw + 1.0, top(muzzle) + 1.0, muzzle_front + 3.0],
            Tack::Leather,
        ));
        both_sides(&mut straps, head_strap("nose cheek", [-mw - 1.0, cheek, muzzle_front + 3.0], [-mw, cheek + 1.0, head_front], Tack::Leather));
        both_sides(&mut straps, head_strap("cheek", [-hw - 1.0, cheek, head_front], [-hw, cheek + 1.0, head_back - 1.0], Tack::Leather));
        straps.push(head_strap(
            "headpiece",
            [-hw - 1.0, bottom(head) - 1.0, head_back - 1.0],
            [hw + 1.0, top(head) + 1.0, head_back + 1.0],
            Tack::Leather,
        ));
        if tack & TACK_RIDDEN != 0 {
            // Reins from the rings of the noseband back along the neck to
            // where a rider's hands are, over the withers.
            //
            // **Two texels over the cheek strap, and stopped at the chest.**
            // A rein laid at the cheek strap's height was the cheek strap
            // for two texels of its length, the same box twice, and ran a
            // texel into the barrel's flank and along the mane's fall on the
            // right -- the reins flickered for their whole length.
            both_sides(&mut straps, head_strap("bit ring", [-mw - 2.0, cheek - 1.0, muzzle_front + 2.0], [-mw - 1.0, cheek + 3.0, muzzle_front + 3.0], Tack::Iron));
            both_sides(&mut straps, head_strap("rein", [-mw - 2.0, cheek + 2.0, muzzle_front + 3.0], [-mw - 1.0, cheek + 3.0, body.at[2] - body.size[2] * 0.5], Tack::Leather));
        }
    }

    // The head's own joint, so the halter nods exactly as the head does.
    let head_joint = head.pivot.unwrap_or([top(head), head.at[2]]);
    let (sky, block_light) = light;
    let block_light = match hurt {
        Some(flash) => block_light.max((primitive_shared::types::MAX_LIGHT as f32 * flash) as u8),
        None => block_light,
    };
    let leather = Material::Leather.layer(layers);
    let fleece = Material::Wool.layer(layers);
    let iron = Material::Iron.layer(layers);
    for strap in &straps {
        let size = std::array::from_fn(|a| strap.to[a] - strap.from[a]);
        let part = Part {
            name: strap.name,
            at: std::array::from_fn(|a| (strap.from[a] + strap.to[a]) * 0.5),
            size,
            gait: if strap.on_head { Gait::Head } else { Gait::Still },
            pivot: strap.on_head.then_some(head_joint),
            ..PART
        };
        let swing = if strap.on_head { nod } else { 0.0 };
        push_posed_box(
            &part,
            centre,
            yaw,
            swing,
            pose,
            |face| {
                let [_, _, du, dv] = material_cut(size, face);
                match strap.of {
                    // **From inside the laced margin**: the cured skin's
                    // picture is drawn for a whole slab, cords and all, and
                    // `material_cut`'s piece from the corner is the cord --
                    // a girth one sixteenth wide was a dark line of lacing.
                    // Two texels in. It used to be held to the twelve the
                    // margin leaves by squeezing anything longer into them,
                    // and a squeezed face is what nothing here may be; a
                    // strap longer than twelve runs into the lacing at its
                    // far end instead, which is leather's own picture.
                    Tack::Leather => (leather, Some([2.0 / 16.0, 2.0 / 16.0, du, dv])),
                    Tack::Fleece => (fleece, Some([0.0, 0.0, du, dv])),
                    Tack::Iron => (iron, Some([0.0, 0.0, du, dv])),
                }
            },
            (sky, block_light),
            vertices,
            indices,
        );
    }
}

/// What a part that rides with the body does anyway, in radians.
///
/// **Read off the part's own name, and that is deliberate.** A tail and an ear
/// are one box each in twenty-odd model files, and giving them a gait of their
/// own would mean re-exporting every one of those files to record a fact the
/// name in them already records -- a twenty-file diff nobody can review, for
/// two numbers. `Part::name` was carried for people and for the tests and read
/// by nothing that draws; now one thing reads it, and what that costs is a
/// couple of byte compares per box, beside the twenty-four vertices each box
/// is about to push.
///
/// Rejected: **a second pair of gaits in the file format**, above. Rejected
/// too: **moving everything that is not a leg**, which is a flank that wobbles.
fn secondary(name: &str, age: f32, phase: f32, swing: f32) -> f32 {
    if name.contains("tail") {
        // A bounce in time with the stride while it walks, and a slow swish
        // underneath that carries on when it stops -- which is the half of it
        // that needed a clock. See `Motion::age`.
        return phase.sin() * swing * 0.35
            + (age * TAIL_SWISHES * std::f32::consts::TAU).sin() * TAIL_SWING;
    }
    if name.contains("ear") {
        // **A flick, not a swing.** An ear that waved continuously is a fly on
        // the animal's head; what one does is stand still and then turn once,
        // quickly. So: for `EAR_SHARE` of each cycle the ear moves through
        // half a sine, and for the rest of it there is nothing at all.
        let into = (age * EAR_FLICKS).rem_euclid(1.0);
        if into < EAR_SHARE {
            return (std::f32::consts::PI * into / EAR_SHARE).sin() * EAR_TURN;
        }
        return 0.0;
    }
    0.0
}

/// One box, swung about its own top, turned to face the animal's yaw,
/// and put where the animal is.
///
/// The order matters and is the usual one: **swing, then turn, then
/// place**. Turning before swinging would swing a leg sideways.
/// Which of the six world directions a model face points once the part
/// has been swung and the animal turned.
///
/// The same two rotations `append_part` applies to a corner, applied to
/// the face's own normal, and then snapped to the nearest axis --
/// because the light word has room for six directions and a yaw is
/// continuous. See the note at the call site.
/// The animal lying on its side where it fell: the carcass.
///
/// **The same model, rolled over, not a box with a fur texture.** A
/// carcass was first drawn as a low cube, and it read as a crate; what
/// a player recognises on the ground is the animal, so the animal is
/// what is drawn -- the very parts `build` walks around on, rolled a
/// quarter turn about their own length so the flank faces the sky and
/// the legs stick out sideways. Baked into the chunk mesh by the mesher
/// (`mesh::build_mesh`), so it is lit by the chunk's light, culled with
/// the chunk, and costs nothing per frame -- which is right for a thing
/// that never moves again.
///
/// Placed by its underside: the rolled model's lowest point sits a hair
/// above `ground` (so it does not fight the ground's top face for the
/// same pixels) and the middle of its footprint on the cell's centre.
/// The yaw is the caller's -- the mesher hashes it from the cell, so a
/// field of kills does not line up like a parade.
///
/// `stage` is how many cuts have been made (`animals::butchering_stage`):
/// once the skin is off the parts wear flesh, and a fleeced sheep wears
/// its hide for the one cut between. What is drawn is what is left.
#[allow(clippy::too_many_arguments)]
pub fn build_fallen(
    species: Species,
    ground: Vec3,
    yaw: f32,
    stage: usize,
    layers: &FaceLayers,
    light: (u8, u8),
    vertices: &mut Vec<crate::engine::mesh::Vertex>,
    indices: &mut Vec<u32>,
) {
    let dressing = match (species, stage) {
        (_, 0) => Dressing::Coat,
        (Species::Sheep, 1) => Dressing::Hide,
        _ => Dressing::Flesh,
    };
    let pose = fallen_pose(species);
    for part in fallen_parts(species, stage) {
        append_part_posed(part, species, ground, yaw, 0.0, pose, dressing, None, layers, light, vertices, indices);
    }
}

/// The parts a carcass with `stage` cuts made is drawn with.
///
/// **A bird lies with its wings folded**: the pair it has on the ground,
/// not both. Every part used to be drawn, so a dead gull or grouse wore
/// its spread wings through its folded ones -- four wings, the two pairs
/// pressed into each other face to face (`model_overlap` found them).
///
/// **...and a carcass that has been cut has no fleece** (`FLEECE`): the first
/// cut of a sheep is the wool, and what lies there after it is the animal in
/// its hide, not the hide with the clumps of a coat still standing on it.
fn fallen_parts(species: Species, stage: usize) -> impl Iterator<Item = &'static Part> {
    parts(species)
        .iter()
        .filter(move |part| part.gait.shown(false) && !(stage > 0 && part.name.starts_with(FLEECE)))
}

/// The skeleton a carcass nobody came back for turns into, lying where the
/// animal fell.
///
/// Split from `build_fallen` rather than folded into it as a fourth
/// stage, because it is not a stage: butchering walks a carcass through
/// `stage`, and a skeleton is what happens to one nobody butchered at
/// all. Same cell, same yaw hash, so it lies along the line the carcass
/// lay along with its skull at the same end.
///
/// **On its side, the way the carcass lay -- built lying, not rolled.**
/// The bones are laid out in the carcass's own rolled frame: legs out to
/// +X, the right flank to the sky, the skull toward -Z. So a carcass that
/// rots into a skeleton does not turn over as it goes; the legs stay out
/// on the side they lay on. They are built in that frame
/// (`skeleton_parts`) and placed with no roll of their own, because a
/// quarter roll of bones built standing lays the ribcage's edge to the
/// sky and stacks the legs one on another -- which is why the skeleton
/// before this lay on its belly instead, splayed like a frog.
#[allow(clippy::too_many_arguments)]
pub fn build_bones(
    species: Species,
    ground: Vec3,
    yaw: f32,
    layers: &FaceLayers,
    light: (u8, u8),
    vertices: &mut Vec<crate::engine::mesh::Vertex>,
    indices: &mut Vec<u32>,
) {
    let bones = skeleton_parts(species);
    let pose = resting_pose(&bones, 0.0, |_| 0.0);
    for part in &bones {
        append_part_posed(part, species, ground, yaw, 0.0, pose, Dressing::Bones, None, layers, light, vertices, indices);
    }
}

/// The least distance, in sixteenths, between two faces of a skeleton
/// that point the same way and cover one another.
///
/// **A skeleton is nothing but joints, and every joint is a place for two
/// surfaces to fight.** Where a rib meets the spine, where a rib's side
/// meets its arch, where an antler roots in the skull, one bone runs
/// *into* another -- and if a face of each lands in the same plane, the
/// depth buffer picks a winner by rounding and changes its mind as the
/// camera moves. `SEAM_BITE` settles it for the living model, whose boxes
/// only *touch*; it cannot settle it here, because it grows both boxes by
/// the same amount and two coplanar faces stay coplanar.
///
/// So the bones are built so that it never arises. They used to be nested
/// -- a bone that ran into another was thinner than it and set inside it,
/// this far clear of every face of the thick one -- which on the texel grid
/// is a sliver of a texel along every joint. Now every bone is whole texels
/// and meets the next end to end or across a texel's gap
/// (`skeleton_parts`), and two faces are either a texel apart or meet
/// facing opposite ways; this is still the distance the fight test counts
/// as one plane. Measured
/// against the depth buffer rather than chosen by eye: `Depth32Float`,
/// a near plane of 0.05 and ordinary z resolve two surfaces
/// `d² × 2⁻²⁴ / 0.05` blocks apart at `d` blocks, which is 0.005 at
/// sixty-four -- and this is 0.0094, so the thin bone stays buried at
/// every distance a skeleton is more than a few pixels at.
#[cfg(test)]
pub(crate) const CLEARANCE: f32 = 0.15;

/// The gap between two bones that are *not* grown into each other --
/// neighbouring vertebrae, the two halves of a limb, the segments of a
/// tail.
///
/// **A gap rather than a joint, on purpose.** The ligaments are the first
/// thing to go, and a skeleton whose long bones run unbroken from
/// shoulder to toe is a stick figure; a hair of daylight between them is
/// what makes a limb read as *bones*. It is also the cheapest joint there
/// is: two boxes that do not touch cannot share a plane.
///
/// **A texel**, the least daylight a voxel skeleton can show.
const JOINT: f32 = 1.0;

/// One bone. Always the same material -- `Dressing::Bones` dresses every
/// face in it -- so the skin named here is only for a person reading the
/// list: bone is ivory.
fn bone(name: &'static str, at: [f32; 3], size: [f32; 3]) -> Part {
    Part {
        name,
        at,
        size,
        skin: Skin::Tusk,
        ..PART
    }
}

/// How a skeleton's legs lie on the ground: the turn of the upper bone and
/// of the lower one, in radians, positive toward the skull (see
/// `Part::turn`). The lower bone turns a quarter-radian further than the
/// upper, which is the bend at the knee or the hock -- enough to read as a
/// joint, not so much that the leg folds.
///
/// **Forward for a foreleg and back for a hind one, by about a sixth of a
/// right angle.** That is how an animal that died lying down lies: legs
/// stretched out from the belly, the front pair toward the head and the
/// back pair toward the tail. Square to the body is a table's legs, and a
/// leg turned most of the way along the spine is the splay this replaced,
/// seen from the other side.
const FORELEG_TURNS: (f32, f32) = (0.3, 0.55);
const HIND_LEG_TURNS: (f32, f32) = (-0.3, -0.55);

/// The bird's lower wing, pinned under the body and lying half open on the
/// ground behind its back: pointing away from the belly and swept back
/// toward the tail, the hand further back than the arm.
const OPEN_WING_TURNS: (f32, f32) = (-(std::f32::consts::PI - 0.35), -(std::f32::consts::PI - 0.75));

/// A bone lying on the ground, from `from` (x, z) and `length` long along
/// `turn`.
fn stick(name: &'static str, from: [f32; 2], turn: f32, length: f32, thick: f32) -> Part {
    let (sin, cos) = turn.sin_cos();
    Part {
        turn,
        ..bone(
            name,
            [from[0] + cos * length * 0.5, thick * 0.5, from[1] - sin * length * 0.5],
            [length, thick, thick],
        )
    }
}

/// One limb of a skeleton lying on the ground: an upper bone from `from`
/// (x, z) along the first turn, and a thinner lower bone from the knee
/// along the second.
///
/// **The knee is a gap, and the gap grows with the bend.** Two boxes at
/// different turns with only a `JOINT` between their ends cross at the
/// corner on the inside of the bend -- it swings back toward the upper bone
/// by half a width times the sine of the bend -- and where they cross,
/// their tops are a fifth of a thickness apart, which is inside
/// `CLEARANCE`. A thickness times that sine more keeps the corner out.
fn lay_limb(
    bones: &mut Vec<Part>,
    names: (&'static str, &'static str),
    from: [f32; 2],
    reach: f32,
    thick: f32,
    turns: (f32, f32),
) {
    // In whole texels, and never shorter than three bones' thickness: a leg
    // bone two and a half times as long as thick is the least that reads as
    // one (`a_skeleton_has_a_skull_a_pelvis_and_four_limbs_of_two_bones`).
    let (upper, lower) = ((reach * 0.45).round().max(3.0 * thick), (reach * 0.55).round().max(3.0 * thick));
    let thin = (thick * 0.8).round().max(1.0);
    let knee = upper + JOINT + thick * (turns.1 - turns.0).sin().abs();
    let (sin, cos) = turns.0.sin_cos();
    bones.push(stick(names.0, from, turns.0, upper, thick));
    bones.push(stick(names.1, [from[0] + cos * knee, from[1] - sin * knee], turns.1, lower, thin));
}

/// The bones of an animal, as boxes, lying on its side the way its carcass
/// lay: y is up from the ground the skeleton lies on, -Z is toward the
/// skull as in the living model, and **+X is the belly side** -- the side
/// the legs lie out on. That is the frame `fallen_pose` rolls the living
/// model into (its legs go to +X, its back to -X and its right flank to
/// the sky), so the bones lie the way the carcass lay.
///
/// **What the player reported, and why it was true.** The skeleton used
/// to be cut out of the living model's own boxes: the head shrunk by a
/// fifth and called a skull, the muzzle narrowed and called a jaw, every
/// leg kept its length and lost two thirds of its thickness, and four
/// planks hung down each flank for ribs -- all of it in the rolled
/// carcass's pose, wearing the bone *item's* picture. What lay in the
/// grass was the animal's body parts with a bone texture on each one,
/// which is exactly how it was described. Shrinking a head does not make
/// a skull; it makes a smaller head.
///
/// So nothing here is a living part made smaller. The living model is
/// **measured** -- how wide and deep and long the body is, how long the
/// head and the muzzle, how long and thick the legs, whether there are
/// tusks or antlers or a tail -- and a skeleton is **built** from those
/// numbers out of bone-sized pieces.
///
/// **...and then that it lay like a frog.** The first skeleton built from
/// bones lay on its belly with a limb splayed out to either side at the
/// shoulder and at the hip, forelegs bent forward and hind legs back.
/// Every bone in it was right and the pose was not, and the pose is what
/// the eye reads first: nothing four-legged dies spread-eagled, but a frog
/// sits that way. It also turned the carcass over as it rotted -- a
/// carcass on its side with its legs out one way became bones on their
/// belly with legs out both. It had been laid on its belly for a reason
/// that was real: a skeleton built standing and *rolled* onto its side
/// shows the edge of its ribcage and its legs stacked one on another. The
/// answer to that is to build the bones lying on their side, not to roll
/// a standing frame, and that is what this does:
///
/// * a **spine** of separate vertebrae lying along the ground on the back
///   side, each with its spinous process pointing away from the belly;
/// * a **ribcage** on its side: each rib a post up from the spine, an arch
///   over the upper flank and a post down to the ground at the breastbone,
///   the middle ribs the tallest so the cage is a barrel and not a crate,
///   with daylight between one rib and the next;
/// * a **pelvis** on its side: the upper hip bone a plate over the loins,
///   on a post beside the spine and a seat bone at the hip socket;
/// * a **neck** along the ground to a **skull** on its side -- built
///   upright and turned a quarter the way the body is, so its eye socket
///   looks at the sky: a cranium, a brow and a cheekbone with the socket
///   open between them, a narrower snout, a lower jaw of two bars with the
///   mouth open -- and whatever that species carries on its head in bone,
///   tusks and antlers, where they grew;
/// * **legs in parallel pairs, flat on the ground and all out from the
///   belly**, two bones each with a gentle bend: forelegs angled forward,
///   hind legs back (`FORELEG_TURNS`). The bird has its two legs the same
///   way, one wing folded along its upper flank and the other half open on
///   the ground behind its back.
///
/// **Derived rather than drawn per species**, for the reason the models
/// are a table at all: ten hand-made skeletons are ten more things to
/// keep in step with the living shape, and a deer whose skeleton is a
/// boar's size is a skeleton of the wrong animal. Measured from the same
/// table, a bear's skeleton is a bear's size and a hare's is a hare's.
///
/// Thirty-two boxes for the bird to fifty for the deer, where the living
/// models are six to fifteen -- baked once into a chunk and never touched
/// again, and a skeleton is a landmark a meadow has one of, not a flock.
pub fn skeleton_parts(species: Species) -> Vec<Part> {
    // **Built in whole texels, not measured in fractions and rounded.** The
    // skeleton before this was arithmetic on the living boxes -- a rib six
    // tenths of a stoutness, an arch a nest thicker than its posts, a joint a
    // quarter of a sixteenth -- and every one of those numbers was a sliver
    // of a texel once the rest of the game was laid on the grid. Rounded at
    // the end, a hare's ribs merged into one slab (a rib a texel thick and a
    // gap a quarter of one rounds to no gap), so the skeleton is built in
    // texels from the start: every bone `t` thick -- one texel, two on an
    // animal ten wide -- and every gap `t` wide, the least daylight a voxel
    // skeleton can show. What is still measured off the living model is the
    // shape: how deep and wide and long the body is, how long the legs and
    // the head, what the head carries.
    let living = parts(species);
    let named = |name: &str| living.iter().find(|part| part.name == name);
    let body = &trunk_of(species, living);
    let head = named("head").expect("every animal has a head");
    let muzzle = living
        .iter()
        .find(|part| matches!(part.name, "muzzle" | "snout" | "beak"))
        .expect("every animal has a muzzle");
    let [width, height, length] = body.size;
    let front = body.at[2] - length * 0.5;
    let back = body.at[2] + length * 0.5;
    let mut bones = Vec::new();
    let slab = |name: &'static str, lo: [f32; 3], hi: [f32; 3]| {
        bone(name, std::array::from_fn(|a| (lo[a] + hi[a]) * 0.5), std::array::from_fn(|a| hi[a] - lo[a]))
    };

    // How thick every bone is, and every gap.
    // ...and one on the ostrich, ten wide as it is: a bird's bones are hollow
    // and thin for its size, and a frame of two-texel bones under a body that
    // big filled half of it.
    let t = if width.min(height) >= 10.0 && species != Species::Ostrich { 2.0 } else { 1.0 };
    // **The chest on its side**: its depth, back to breastbone, lies along
    // the ground (x, from the spine at 0 toward the belly), and a little over
    // half the living body's depth is left once it has fallen in. Its width
    // stands up: a little over half of that is what rises off the ground.
    // Never less than a rib three bones long can span.
    let depth = (0.55 * height).round().max(3.0 * t);
    let rise = (0.55 * width).round().max(5.0 * t);

    // **The spine: a column of vertebrae along the ground on the back side**,
    // a bone and a gap at a time from the back of the body forward. Separate
    // rather than one bar: a column of knuckles is what a spine looks like.
    let pelvis_length = (0.22 * length).round().max(t);
    let pelvis_front = back - pelvis_length;
    let mut vertebrae = Vec::new();
    let mut z = back - t;
    while z >= front - 1e-3 {
        vertebrae.push(z);
        z -= 2.0 * t;
    }
    // **The ribs: a post up out of a vertebra, an arch over the upper flank
    // and a post down to the breastbone** -- one on each vertebra in front of
    // the pelvis, a gap before it. A chest too short for three is lengthened
    // forward: two is a pair of hoops, not a ribcage.
    let mut ribbed: Vec<f32> = vertebrae.iter().copied().filter(|&z| z + t <= pelvis_front - t + 1e-3).collect();
    // **A snake's ribs on every other vertebra**: it has a rib on every one,
    // and three blocks of snake ribbed at a texel's pitch is seventy boxes of
    // skeleton -- a sculpture, where a skeleton is a prop
    // (`a_skeleton_is_a_few_dozen_boxes_rather_than_a_sculpture`). At twice
    // the pitch it is still a ribcage the whole way down, and reads as one.
    if species.is_snake() {
        ribbed = ribbed.into_iter().step_by(2).collect();
    }
    while ribbed.len() < 3 {
        let next = vertebrae.last().copied().unwrap_or(back) - 2.0 * t;
        vertebrae.push(next);
        ribbed.push(next);
    }
    for &z in &vertebrae {
        bones.push(slab("vertebra", [0.0, 0.0, z], [t, t, z + t]));
    }
    // **The middle ribs are the tallest** -- a texel lower at either end of
    // the cage where there is room -- because a row of equal hoops seen from
    // the side is a crate, and a chest is a barrel.
    let first = ribbed.iter().copied().fold(f32::MAX, f32::min);
    let last = ribbed.iter().copied().fold(f32::MIN, f32::max);
    let mut tallest = 0.0f32;
    for &z in &ribbed {
        let end = (z - first).abs() < 1e-3 || (z - last).abs() < 1e-3;
        let r = if end && rise - t >= 5.0 * t { rise - t } else { rise };
        tallest = tallest.max(r);
        bones.push(slab("rib", [0.0, t, z], [t, r - t, z + t]));
        bones.push(slab("rib arch", [0.0, r - t, z], [depth, r, z + t]));
        bones.push(slab("rib", [depth - t, 0.0, z], [depth, r - t, z + t]));
    }
    let spine_front = vertebrae.iter().copied().fold(f32::MAX, f32::min);

    // **The pelvis on its side**: a blade standing a gap clear of the spine
    // and a plate lying beside it on the ground, over the loins. Lower than
    // the ribcage and not as deep -- the silhouette that tells the hind end
    // from the front at a glance.
    let pelvis_rise = (0.75 * rise).round().max(3.0 * t);
    let pelvis_depth = (0.7 * depth).round().max(4.0 * t);
    let hip = pelvis_front + pelvis_length * 0.5;
    bones.push(slab("pelvis", [2.0 * t, 0.0, pelvis_front], [3.0 * t, pelvis_rise, back]));
    bones.push(slab("pelvis", [3.0 * t, 0.0, pelvis_front], [pelvis_depth, t, back]));

    // **The legs: parallel pairs, out from the belly, flat on the ground**,
    // forelegs leaning toward the skull and hind legs toward the tail. As
    // long as the leg that shows plus the part of it inside the living body,
    // and never shorter than three bones' thickness a bone.
    let reach = |leg: &Part| leg.size[1].max(leg.size[2]) + 0.35 * height;
    let pair = |bones: &mut Vec<Part>, names: (&'static str, &'static str), belly: f32, z: f32, leg: &Part, turns: (f32, f32)| {
        let spacing = t * 1.5 + JOINT;
        let (sin, cos) = turns.0.sin_cos();
        let x = belly + JOINT + sin.abs() * (spacing + t) * 0.5;
        for side in [-0.5f32, 0.5] {
            lay_limb(bones, names, [x + sin * side * spacing, z + cos * side * spacing], reach(leg), t, turns);
        }
    };
    let foreleg = living.iter().find(|part| part.name.starts_with("foreleg"));
    let hind_leg = living
        .iter()
        .find(|part| part.name.starts_with("hind leg") || part.name.starts_with("haunch") || part.name.starts_with("leg "));
    match foreleg {
        Some(leg) => pair(&mut bones, ("upper foreleg", "lower foreleg"), depth, leg.at[2], leg, FORELEG_TURNS),
        // **The bird's forelimbs are its wings.** On its side, the upper wing
        // lies folded along the flank it is on, on the tops of the ribs, and
        // the lower one -- pinned under the body -- lies half open on the
        // ground behind its back. (A snake has neither: see `trunk_of`.)
        None if !species.is_snake() => {
            let arm = (length * 0.35).round().max(3.0 * t);
            let hand = (length * 0.4).round().max(3.0 * t);
            bones.push(slab("upper wing", [t, tallest, first], [2.0 * t, tallest + t, first + arm]));
            bones.push(slab("lower wing", [t, tallest, first + arm + t], [2.0 * t, tallest + t, first + arm + t + hand]));
            let behind = 2.0 * t + OPEN_WING_TURNS.0.sin().abs() * t * 0.5;
            lay_limb(&mut bones, ("upper wing", "lower wing"), [-behind, first], length * 0.8, t, OPEN_WING_TURNS);
        }
        None => {}
    }
    if let Some(leg) = hind_leg {
        pair(&mut bones, ("upper hind leg", "lower hind leg"), pelvis_depth.max(depth), hip, leg, HIND_LEG_TURNS);
    }

    // **The tail**, if the animal has one: vertebrae on along the line of
    // the spine, as many as the living tail is long.
    if let Some(tail) = named("tail") {
        let count = ((tail.size[2] * 1.2 / (2.0 * t)).round() as usize).clamp(1, 4);
        for i in 0..count {
            let z = back + t + 2.0 * t * i as f32;
            bones.push(slab("tail", [0.0, 0.0, z], [t, t, z + t]));
        }
    }

    // **The neck**: vertebrae on forward along the line of the spine to the
    // back of the skull -- as long as the living neck where there is one.
    let neck_length = named("neck").map_or(t, |neck| neck.size[1].max(neck.size[2]) * 0.6);
    let necks = ((neck_length / (2.0 * t)).round() as usize).clamp(1, 4);
    for i in 1..=necks {
        let z = spine_front - 2.0 * t * i as f32;
        bones.push(slab("neck", [0.0, 0.0, z], [t, t, z + t]));
    }
    let skull_back = spine_front - 2.0 * t * necks as f32 - t;

    // **The skull on its side**, crown toward the back and jaw toward the
    // belly, as the head lay: a cranium, the eye socket -- a brow and a
    // cheekbone with daylight between, which is what makes it a skull and
    // not a head -- a narrower snout in front, and the lower jaw a gap off
    // it, the mouth open.
    let [head_width, head_height, head_length] = head.size;
    let cx = (head_height - 2.0).round().max(3.0 * t);
    let cy = (head_width * 0.5).floor().max(t);
    let cl = (0.45 * head_length).round().max(2.0 * t);
    let snout_length = muzzle.size[2].round().max(t);
    let c0 = (-(cx - t) * 0.5).floor();
    let socket_front = skull_back - cl - t;
    let snout_front = socket_front - snout_length;
    bones.push(slab("skull", [c0, 0.0, skull_back - cl], [c0 + cx, cy, skull_back]));
    bones.push(slab("skull", [c0, 0.0, socket_front], [c0 + t, cy, skull_back - cl]));
    bones.push(slab("skull", [c0 + cx - t, 0.0, socket_front], [c0 + cx, cy, skull_back - cl]));
    let snout_top = (cy - t).max(t);
    bones.push(slab("snout", [c0 + t, 0.0, snout_front], [c0 + cx - t, snout_top, socket_front]));
    // Under the snout and no further back: a jaw run under the socket on a
    // grouse's skull three texels long is a skull as solid as the head.
    let jaw_back = socket_front;
    bones.push(slab("jaw", [c0 + cx + t, 0.0, snout_front], [c0 + cx + 2.0 * t, t, jaw_back]));
    if muzzle.name == "beak" {
        // A beak comes to a point: a thinner bone out of the end of the snout.
        let tip = (0.3 * (skull_back - snout_front)).round().max(t);
        bones.push(slab("beak", [c0 + t, 0.0, snout_front - tip], [c0 + 2.0 * t, t, snout_front]));
    }

    // **What a species is known by, where it was bone already**: antlers and
    // horn cores out of the crown, tusks up off the snout -- the living sizes,
    // turned the way the head lay, one side stacked over the other with a
    // gap, since on its side one of the pair is under the other.
    let cranium_mid = (skull_back - cl * 0.5).round();
    for (k, beam) in living.iter().filter(|part| part.skin == Skin::Antler && part.name.ends_with("beam")).enumerate() {
        let [bw, bh, bd] = beam.size;
        let y0 = k as f32 * (bw + t);
        bones.push(slab("antler", [c0 - bh, y0, cranium_mid - bd], [c0, y0 + bw, cranium_mid]));
        let side = beam.at[0].signum();
        if let Some(tine) = living
            .iter()
            .find(|part| part.skin == Skin::Antler && part.name.ends_with("tine") && part.at[0].signum() == side)
        {
            let [tw, th, tl] = tine.size;
            bones.push(slab("antler", [c0 - bh - th, y0, cranium_mid - tl], [c0 - bh, y0 + tw.min(bw), cranium_mid]));
        }
    }
    for (k, horn) in living.iter().filter(|part| part.skin == Skin::Horn && !part.name.ends_with("tip")).enumerate() {
        let [hw, hh, hd] = horn.size;
        let core = (hh * 0.8).round().max(t);
        let y0 = k as f32 * (hw + t);
        bones.push(slab("horn", [c0 - core, y0, cranium_mid - hd], [c0, y0 + hw, cranium_mid]));
    }
    for (k, tusk) in living.iter().filter(|part| part.skin == Skin::Tusk).enumerate() {
        let rise = tusk.size[1].round().max(t);
        let z = snout_front + 2.0 * t * k as f32;
        bones.push(slab("tusk", [c0 + t, snout_top, z], [c0 + t + t, snout_top + rise, z + t]));
    }

    bones.into_iter().map(on_the_texel_grid).collect()
}

/// The trunk a skeleton is measured from: the part called the body -- and,
/// for a snake, which has no one part that is its body, the whole run of its
/// lengths from the back of the head to the root of the tail, as one box.
///
/// **A snake's skeleton is a spine and its ribs the whole way down**, which
/// is what the general skeleton is once it has no legs to lay out: the
/// vertebrae run the trunk's length, a hoop of rib on every one in front of
/// the pelvis -- a python has one, two spurs beside its vent, and it lies
/// where every animal's does -- and the skull at the front. So the snake is
/// not a second builder; it is the one builder, given the trunk a snake has.
pub(crate) fn trunk_of(species: Species, living: &[Part]) -> Part {
    if species.is_snake() {
        let lengths: Vec<&Part> = living.iter().filter(|part| part.name.starts_with("length ")).collect();
        let front = lengths.iter().map(|p| p.at[2] - p.size[2] * 0.5).fold(f32::MAX, f32::min);
        let back = lengths.iter().map(|p| p.at[2] + p.size[2] * 0.5).fold(f32::MIN, f32::max);
        let first = lengths.first().expect("a snake has lengths");
        return Part {
            name: "body",
            at: [0.0, first.at[1], (front + back) * 0.5],
            size: [first.size[0], first.size[1], back - front],
            ..**first
        };
    }
    *living.iter().find(|part| part.name == "body").expect("every animal has a body")
}

/// A bone laid on the texel grid: its faces on whole sixteenths and none of
/// it thinner than one (`logic::voxel_grid`).
///
/// **The skeleton is measured from the living animal and then made of
/// voxels**, not measured in voxels: its proportions -- a rib a tenth of the
/// chest, a pelvis a fifth of the body -- are fractions of the living boxes,
/// and those are the numbers worth keeping. Rounding each bone's faces to
/// the nearest texel at the end keeps them, and gives every bone the size and
/// place a voxel can have: a hare's ribs, three tenths of a sixteenth thick
/// as they were measured, are one texel, the thinnest thing on the screen.
///
/// A bone turned off the body's axes (a leg lying angled out from the belly)
/// keeps its place and has its sizes rounded: it is a box turned whole, and
/// its sixteenths run along its own edges (`voxel_grid`'s turned faces).
fn on_the_texel_grid(part: Part) -> Part {
    if part.turn != 0.0 {
        return Part { size: part.size.map(|s| s.round().max(1.0)), ..part };
    }
    let mut at = part.at;
    let mut size = part.size;
    for axis in 0..3 {
        let mut lo = (part.at[axis] - part.size[axis] * 0.5).round();
        let mut hi = (part.at[axis] + part.size[axis] * 0.5).round();
        if hi - lo < 1.0 {
            lo = part.at[axis].floor();
            hi = lo + 1.0;
        }
        at[axis] = (lo + hi) * 0.5;
        size[axis] = hi - lo;
    }
    Part { at, size, ..part }
}

/// Which way a carcass lies, from the cell it lies in.
///
/// Hashed from the world cell so that two kills in one meadow do not
/// lie parallel, and so the same carcass faces the same way after every
/// remesh -- and, because the mining cracks are drawn on the same model
/// (`mesh::build_mesh` and `mining::build_break_mesh_into` both ask
/// this), so that the cracks lie on the animal and not beside it.
pub fn carcass_yaw(wx: i32, wy: i32, wz: i32) -> f32 {
    let hash = (wx as u32).wrapping_mul(0x9E37_79B9)
        ^ (wz as u32).wrapping_mul(0x85EB_CA6B)
        ^ (wy as u32).wrapping_mul(0xC2B2_AE35);
    (hash >> 8) as f32 / (1u32 << 24) as f32 * std::f32::consts::TAU
}

/// The pose of a fallen animal: rolled a quarter turn about its own
/// length, and shifted so that the rolled model's lowest point sits a
/// hair above the ground and the middle of its footprint on the point
/// it is placed by.
fn fallen_pose(species: Species) -> Pose {
    resting_pose(parts(species), std::f32::consts::FRAC_PI_2, |_| 0.0)
}

/// A hair above the ground, so the underside of whatever lies there
/// does not z-fight the block it lies on. One sixty-fourth of a block is
/// well over a texel of depth at any distance a carcass is legible from.
pub(crate) const LIFT: f32 = 1.0 / 64.0;

/// Any model lying on the ground: rolled by `roll` about its own length,
/// then shifted so its lowest point is `LIFT` above the ground and the
/// middle of its footprint is on the point it is placed by.
///
/// **Measured from the model that is drawn**, which is why the model is
/// an argument. A skeleton placed by the living animal's measurements
/// is placed by a body that is not there: its bones are narrower than
/// the flank they came out of, and it would hang in the air by the
/// difference.
///
/// **Measured with the swings it is drawn with**, which is why `swing_of`
/// is an argument rather than a zero written inside. Every animal lies
/// with its parts square to the body and hands in `|_| 0.0`; a person
/// does not (`player_model::LIMP`), and a figure measured square and then
/// drawn with an arm thrown out is a figure placed by a limb that is
/// somewhere else -- which buries whatever swung by however far it swung.
pub(crate) fn resting_pose(model: &[Part], roll: f32, swing_of: impl Fn(usize) -> f32) -> Pose {
    use crate::engine::mesh::faces;

    // Measure the rolled model to know where its underside and its
    // middle are; the shift then puts that underside on the ground.
    let (mut low, mut high) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for (index, part) in model.iter().enumerate() {
        for face in faces().iter() {
            for corner in face.corners.iter() {
                let point = posed_local(part, *corner, swing_of(index), roll, 0.0);
                low = low.min(point);
                high = high.max(point);
            }
        }
    }
    Pose {
        roll,
        // A body on the ground is level with it: nothing that has come to
        // rest is still pointing anywhere.
        pitch: 0.0,
        shift: Vec3::new((low.x + high.x) * 0.5, low.y - LIFT, (low.z + high.z) * 0.5),
        scale: 1.0,
        glance: 0.0,
        neck: 0.0,
    }
}

/// The quads of a fallen animal, corners in the face order
/// `append_part_posed` emits them in, and nothing else: no skins, no
/// light. What the mining cracks are drawn on. The corner arithmetic is
/// the same as `append_part_posed`'s -- posed, shifted, turned by the
/// yaw and put at `ground` -- and a test holds the two together, because
/// cracks a texel off the flank are cracks floating in the air.
pub fn fallen_quads(species: Species, stage: usize, ground: Vec3, yaw: f32, out: &mut Vec<[[f32; 3]; 4]>) {
    let pose = fallen_pose(species);
    // The parts `build_fallen` draws, and no others: its folded wings and
    // not the spread ones, and no fleece once it has been cut.
    let drawn: Vec<Part> = fallen_parts(species, stage).copied().collect();
    posed_quads(&drawn, pose, ground, yaw, |_| 0.0, out);
}

/// The quads of a posed model, in the face order `push_posed_box` emits
/// them in and with the same corner arithmetic -- posed, shifted, turned
/// by the yaw and put at `ground` -- and nothing else: no skins, no light.
///
/// **What the mining cracks are drawn on**, for everything the mesher
/// bakes into a chunk as a model lying on the ground: a carcass, a
/// skeleton, a dead player. Its own function so there is one copy of the
/// arithmetic rather than one per family -- cracks a texel off the flank
/// are cracks floating in the air, and that is the fault a second copy
/// produces the first time either is edited.
pub(crate) fn posed_quads(
    model: &[Part],
    pose: Pose,
    ground: Vec3,
    yaw: f32,
    swing_of: impl Fn(usize) -> f32,
    out: &mut Vec<[[f32; 3]; 4]>,
) {
    use crate::engine::mesh::faces;
    let (yaw_sin, yaw_cos) = yaw.sin_cos();
    for (index, part) in model.iter().enumerate() {
        for face in faces().iter() {
            let mut quad = [[0.0f32; 3]; 4];
            for (slot, corner) in face.corners.iter().enumerate() {
                let swung = posed_local(part, *corner, swing_of(index), pose.roll, pose.pitch) - pose.shift;
                let (fx, fz) = (-swung.z, swung.x);
                quad[slot] = [
                    ground.x + fx * yaw_cos - fz * yaw_sin,
                    ground.y + swung.y,
                    ground.z + fx * yaw_sin + fz * yaw_cos,
                ];
            }
            out.push(quad);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn world_face_of(
    face_index: usize,
    turn_sin: f32,
    turn_cos: f32,
    swing_sin: f32,
    swing_cos: f32,
    roll_sin: f32,
    roll_cos: f32,
    yaw_sin: f32,
    yaw_cos: f32,
) -> u8 {
    // The mesher's face order: 0 +Y, 1 -Y, 2 +X, 3 -X, 4 +Z, 5 -Z.
    let normal = match face_index {
        0 => Vec3::Y,
        1 => Vec3::NEG_Y,
        2 => Vec3::X,
        3 => Vec3::NEG_X,
        4 => Vec3::Z,
        _ => Vec3::NEG_Z,
    };
    // Turned about the vertical by the part's own turn, as `posed_local`
    // turns its corners -- or a skeleton's angled leg lights its sides as
    // though it still lay square to the body...
    let normal = Vec3::new(
        normal.x * turn_cos + normal.z * turn_sin,
        normal.y,
        normal.z * turn_cos - normal.x * turn_sin,
    );
    // ...swung in the plane the animal walks in...
    let swung = Vec3::new(
        normal.x,
        normal.y * swing_cos - normal.z * swing_sin,
        normal.y * swing_sin + normal.z * swing_cos,
    );
    // ...rolled about the animal's own length -- a fallen animal's back
    // faces sideways and its flank faces the sky, and the light has to
    // agree with the geometry below...
    let swung = Vec3::new(
        swung.x * roll_cos - swung.y * roll_sin,
        swung.x * roll_sin + swung.y * roll_cos,
        swung.z,
    );
    // ...then the quarter turn that maps the model's -Z to +X, then the
    // yaw. Exactly what happens to a corner, minus the translation.
    let (fx, fz) = (-swung.z, swung.x);
    let world = Vec3::new(
        fx * yaw_cos - fz * yaw_sin,
        swung.y,
        fx * yaw_sin + fz * yaw_cos,
    );
    // The dominant axis, with its sign.
    let (mut best, mut face) = (world.x.abs(), if world.x >= 0.0 { 2 } else { 3 });
    if world.y.abs() > best {
        best = world.y.abs();
        face = if world.y >= 0.0 { 0 } else { 1 };
    }
    if world.z.abs() > best {
        face = if world.z >= 0.0 { 4 } else { 5 };
    }
    face
}

/// How a carcass is dressed: what its parts are wearing at this stage
/// of butchering. See `build_fallen`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dressing {
    /// Whole: every part in its own skin.
    Coat,
    /// The fleece is off and the skin under it shows -- the sheep's
    /// second stage, and nobody else's.
    Hide,
    /// Skinned: flesh everywhere.
    Flesh,
    /// **Nothing left but the frame.** What a carcass nobody came back
    /// for turns into -- drawn with `skeleton_parts`, not with the living
    /// parts, and in bone as a *material*, cut to each face's size the
    /// way `Flesh` wears raw meat.
    ///
    /// **The picture is the ivory of the boar's tusks, not
    /// `hide/bone.png`.** That file is the bone *item*: a bone drawn on a
    /// transparent square, for an inventory slot. A material on a small
    /// face shows a corner of its picture (`mesh::FINE_UV_BIT`), and the
    /// corners of that icon are empty -- so every thin
    /// bone wore a crop of transparent texels and outline, and every big
    /// one had the whole icon stamped on it, which is half of what made
    /// the old skeleton read as "a bone texture on each body part". The
    /// tusk tile is solid ivory, drawn as a material already, and costs
    /// no layer. See `a_skeleton_wears_solid_ivory_rather_than_the_bone_icon`.
    Bones,
}

/// The pose of a model: the roll about its own length, and where its
/// local origin is put before the yaw. A standing animal has neither.
///
/// **Where the boxes are, and nothing about what they wear.** It carried
/// the `Dressing` too, which was convenient while the only thing drawn
/// this way was an animal and wrong as soon as something else was: a
/// dead player's parts each name their own piece of a picture
/// (`player_model::Swatch`), and there is no one dressing to put in the
/// field. `push_posed_box` reads this and asks the caller what each face
/// wears, which is the split the two things actually have.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Pose {
    pub(crate) roll: f32,
    /// A turn about the across axis through its own middle, in radians:
    /// positive is nose up. Applied *before* the roll -- see `posed_local`
    /// for why that order is not a preference.
    ///
    /// **Nought on everything that walks.** It is here for the one animal
    /// whose body points where it is going rather than where the ground is:
    /// a bird climbing is nose-up and a bird gliding is nose-down, and
    /// without it the body is a plank with wings on it, which is exactly
    /// what the player said it was.
    pub(crate) pitch: f32,
    /// Subtracted from every local point after the roll, so that the
    /// point handed in lands on `centre`: a fallen animal is placed by
    /// the middle of its underside, not by the body centre it walks
    /// around.
    pub(crate) shift: Vec3,
    /// How big the model is drawn, about the point it is placed by: one for
    /// everything but the young (`Motion::youth`). Applied last, after the
    /// shift, so a young animal lying down is placed exactly as an adult is,
    /// only smaller.
    pub(crate) scale: f32,
    /// **Where the head is turned**, in radians, positive to the animal's
    /// right: a turn about the upright through the neck's joint, applied to
    /// the head's parts (`Gait::Head`) after their nod and before the body's
    /// pitch and roll -- a neck turns on the shoulders it is carried by.
    /// Nought on everything but a living animal. See `Motion::glance`.
    pub(crate) glance: f32,
    /// Where the head turns from, along the body, in sixteenths: the back of
    /// the rearmost part that moves with the head (`neck_of`).
    pub(crate) neck: f32,
}

/// A model with nothing done to it: what a standing, unhurt, straight-running
/// animal is drawn with.
///
/// **Only the tests name it now.** It used to be baked into `append_part`,
/// because a walking animal had no pose at all; now every part goes through
/// `append_part_posed` with a pose the frame computed, and this is what the
/// geometry tests measure against.
#[cfg(test)]
const STANDING_POSE: Pose = Pose { roll: 0.0, pitch: 0.0, shift: Vec3::ZERO, scale: 1.0, glance: 0.0, neck: 0.0 };

// (`append_part`, which was this pair of lines with `STANDING_POSE` baked in,
// is gone: a walking animal has a pose of its own now -- it leans into its
// turns and flinches when it is hit -- so every part goes through
// `append_part_posed` and there is no longer a caller for whom the pose is a
// constant.)

/// One local corner of a part after its swing and the pose's roll, in
/// the animal's own frame (x sideways, y up, z forward) -- the same
/// arithmetic `append_part_posed` uses, kept in one place so
/// `build_fallen` can measure a model with it before placing it.
/// How much every box is grown, in sixteenths.
///
/// **Two boxes that touch exactly share a plane, and a shared plane
/// flickers.** A leg's top face and the belly's bottom face at the same
/// height are two surfaces the depth buffer cannot separate: which one
/// wins is decided by rounding, it changes as the camera moves, and what
/// a player sees is an animal with a shimmering seam across it -- which
/// is exactly what was reported ("textures overlapping each other").
///
/// Growing every box by a fiftieth of a sixteenth pushes the buried face
/// *inside* its neighbour, where the depth test throws it away cleanly
/// and for ever. It is one eight-hundredth of a block: nothing to see,
/// and it costs no geometry, no pass and no sorting.
///
/// The alternative -- culling faces that are inside another box -- means
/// every model knowing about every other box in it, which is a solver
/// where this is a constant.
const SEAM_BITE: f32 = 0.02;

fn posed_local(part: &Part, corner: [f32; 3], swing: f32, roll: f32, pitch: f32) -> Vec3 {
    posed_local_glancing(part, corner, swing, roll, pitch, (0.0, 0.0))
}

/// Where a model's head turns from, in sixteenths along the body: the back
/// of the rearmost part that moves with the head -- the base of the neck on a
/// deer, the back of the skull on a hare, which has no neck to speak of.
///
/// **One point for the whole head**, because the head's parts each nod about
/// a joint of their own (`Part::pivot`) and a turn about each part's own
/// middle is every box of a face spinning in place while the head stays
/// where it was.
fn neck_of(model: &[Part]) -> f32 {
    model
        .iter()
        .filter(|part| part.gait == Gait::Head)
        .map(|part| part.at[2] + part.size[2] * 0.5)
        .fold(f32::MIN, f32::max)
        .max(f32::MIN / 2.0)
}

/// `posed_local`, with the head turned by `glance` (see `Pose::glance`).
///
/// **The turn is about the upright through the neck's joint at the middle of
/// the animal** -- its across is nought, its along is the joint's -- so a
/// head turns on its neck and not about its own middle, and an ear on the
/// left of the skull comes round with the skull. Only a `Gait::Head` part
/// turns; everything else ignores it.
fn posed_local_glancing(part: &Part, corner: [f32; 3], swing: f32, roll: f32, pitch: f32, (glance, neck): (f32, f32)) -> Vec3 {
    let half = Vec3::from(part.size) * (0.5 * SCALE);
    let at = Vec3::from(part.at) * SCALE;
    // Its own top, unless the table names the joint it hangs from (see
    // `Part::pivot`).
    let pivot = match part.pivot {
        Some([y, z]) => Vec3::new(at.x, y * SCALE, z * SCALE),
        None => Vec3::new(at.x, at.y + half.y, at.z),
    };
    let (swing_sin, swing_cos) = swing.sin_cos();
    let (roll_sin, roll_cos) = roll.sin_cos();
    let offset = Vec3::new(
        (corner[0] - 0.5) * (part.size[0] + SEAM_BITE) * SCALE,
        (corner[1] - 0.5) * (part.size[1] + SEAM_BITE) * SCALE,
        (corner[2] - 0.5) * (part.size[2] + SEAM_BITE) * SCALE,
    );
    // The part's own turn about its centre comes first, so a turned bone
    // is still a box of its own size, only not square to the body. A turn
    // of zero is exactly the corner this was before there were turns:
    // the cosine is one and the sine is zero.
    let (turn_sin, turn_cos) = part.turn.sin_cos();
    let local = at
        + Vec3::new(
            offset.x * turn_cos + offset.z * turn_sin,
            offset.y,
            offset.z * turn_cos - offset.x * turn_sin,
        );
    let swung = match part.gait {
        // **A spread wing rolls about the bird's length, through its
        // shoulder** (`Gait::Wing`): the hinge is the wing's inner edge, and
        // which side of it the wing is on says which way is up, so one
        // number raises both wings together.
        Gait::Wing(hinge) => {
            let hinge = Vec3::new(f32::from(hinge) * 0.5 * SCALE, at.y, 0.0);
            let side = if at.x >= hinge.x { 1.0 } else { -1.0 };
            let (sin, cos) = (swing * side).sin_cos();
            let from = local - hinge;
            Vec3::new(hinge.x + from.x * cos - from.y * sin, hinge.y + from.x * sin + from.y * cos, local.z)
        }
        _ => {
            let from_pivot = local - pivot;
            Vec3::new(
                local.x,
                pivot.y + from_pivot.y * swing_cos - from_pivot.z * swing_sin,
                pivot.z + from_pivot.y * swing_sin + from_pivot.z * swing_cos,
            )
        }
    };
    // The head's turn on its neck, after its nod and before the body's pitch
    // and roll: see `posed_local_glancing`. Positive turns the front (-Z)
    // toward the right (+X).
    let swung = if glance != 0.0 && part.gait == Gait::Head {
        let (sin, cos) = glance.sin_cos();
        let neck = neck * SCALE;
        let (x, z) = (swung.x, swung.z - neck);
        Vec3::new(x * cos - z * sin, swung.y, neck + x * sin + z * cos)
    } else {
        swung
    };
    // **Pitch before roll, about the animal's own middle.**
    //
    // The order is the aircraft's and it is not a preference: a bank is a
    // roll *about the nose*, so the nose has to be pointed first. Rolled and
    // then pitched, a gull banked hard into a turn and climbing would have
    // its nose swing out sideways instead of up, which reads as a bird
    // sliding off the edge of its own circle.
    //
    // A rotation about the across axis, exactly like the swing above -- and
    // it is the same axis, which is what lets `push_posed_box` light a
    // pitched part by adding the two angles rather than by carrying a third
    // pair of sines through `world_face_of`.
    let (pitch_sin, pitch_cos) = pitch.sin_cos();
    let pitched = Vec3::new(
        swung.x,
        swung.y * pitch_cos - swung.z * pitch_sin,
        swung.y * pitch_sin + swung.z * pitch_cos,
    );
    Vec3::new(
        pitched.x * roll_cos - pitched.y * roll_sin,
        pitched.x * roll_sin + pitched.y * roll_cos,
        pitched.z,
    )
}

#[allow(clippy::too_many_arguments)]
fn append_part_posed(
    part: &Part,
    species: Species,
    centre: Vec3,
    yaw: f32,
    swing: f32,
    pose: Pose,
    dressing: Dressing,
    hurt: Option<f32>,
    layers: &FaceLayers,
    light: (u8, u8),
    vertices: &mut Vec<crate::engine::mesh::Vertex>,
    indices: &mut Vec<u32>,
) {
    let (sky, block_light) = light;
    let block_light = match hurt {
        Some(flash) => block_light.max((primitive_shared::types::MAX_LIGHT as f32 * flash) as u8),
        None => block_light,
    };

    // Which of the box's own faces looks forward. The mesher's face
    // order is 0 +Y, 1 -Y, 2 +X, 3 -X, 4 +Z, 5 -Z, and an animal faces
    // -Z in its own space.
    const FRONT_FACE: usize = 5;
    /// ...and the two sides, in the same order.
    const RIGHT_FACE: usize = 2;
    const LEFT_FACE: usize = 3;

    push_posed_box(
        part,
        centre,
        yaw,
        swing,
        pose,
        |face_index| {
            let skin = match (face_index, part.front, part.sides) {
                (FRONT_FACE, Some(front), _) => front,
                (RIGHT_FACE, _, Some((right, _))) => right,
                (LEFT_FACE, _, Some((_, left))) => left,
                _ => part.skin,
            };
            // What the part wears: its own skin, or -- on a carcass that
            // has been skinned -- flesh, and on a fleeced sheep the hide
            // under the wool. A whole picture per face rather than the
            // skin's crop, because meat and hide are plain tiles.
            // **Every face is a piece of its picture its own size**, placed
            // where the model says (`Part::cuts`) -- a feature as much as a
            // hide. On a carcass's flesh, a shorn fleece's skin and a
            // skeleton's ivory the piece starts at the picture's corner: those
            // are the dressing's materials, and a place chosen on the animal's
            // sheet means nothing on them.
            let (layer, at) = match dressing {
                Dressing::Coat => (skin.layer(species, layers), part.cuts[face_index]),
                Dressing::Hide => (layers.layer_for_face(primitive_shared::types::BLOCK_HIDE, 0), [0, 0]),
                Dressing::Flesh => (layers.layer_for_face(primitive_shared::types::BLOCK_RAW_MEAT, 0), [0, 0]),
                Dressing::Bones => (ivory(layers), [0, 0]),
            };
            // The piece is the face's own size (`material_cut`), measured
            // along the axes `face_uv` runs u and v along, so a leg does not
            // wear its width up its length.
            let [_, _, du, dv] = material_cut(part.size, face_index);
            (layer, Some([f32::from(at[0]) / 16.0, f32::from(at[1]) / 16.0, du, dv]))
        },
        (sky, block_light),
        vertices,
        indices,
    );
}

/// The piece of a *material* a face of a box this size wears.
///
/// A material on a small part shows a piece of itself cut to the face, so
/// a tusk shows three texels of ivory rather than the whole picture
/// squeezed into three sixteenths -- and exactly its size, where the crop
/// code this replaced snapped to a power of two and a five-sixteenth leg
/// wore four (see `mesh::FINE_UV_BIT`). The face's two axes follow
/// `face_uv`: u and v run along different world axes per face, and the
/// size has to be measured along the same ones or a leg wears its width
/// up its length. Part sizes are sixteenths already (`SCALE`).
///
/// Its own function because a skeleton that is not an animal's wants the
/// same cut of the same ivory (`player_model::Wear::Bone`).
pub(crate) fn material_cut(size: [f32; 3], face_index: usize) -> [f32; 4] {
    let [sx, sy, sz] = size;
    let (u, v) = match face_index {
        0 | 1 => (sx, sz),
        2 | 3 => (sz, sy),
        _ => (sx, sy),
    };
    [0.0, 0.0, u / 16.0, v / 16.0]
}

/// The one bone material in the game: the ivory of the boar's tusks.
///
/// Every skeleton wears it -- an animal's (`Dressing::Bones`) and a
/// player's (`player_model::build_fallen_bones`) -- from one tile, which
/// is why a second bone picture has never been needed. See
/// `Dressing::Bones` for why it is the tusk and not `hide/bone.png`.
pub(crate) fn ivory(layers: &FaceLayers) -> u32 {
    layers.animal(Species::Boar, Skin::Tusk.slot())
}

/// One box of a model: swung about its joint, rolled and shifted by the
/// pose, turned by the yaw and put at `centre`.
///
/// **Split out of `append_part_posed` so that something which is not an
/// animal can be drawn by the same arithmetic.** A dead player lies in
/// the world the way a carcass does -- the figure's own boxes rolled onto
/// their side and baked into the chunk mesh (`player_model::build_fallen`)
/// -- and the only thing it does differently is what each face wears.
/// Everything here is the part that must not be written twice: the swing
/// about the pivot, the roll, the shift onto the ground, the quarter turn
/// that maps the model's -Z to +X, the yaw, the normal taken from the
/// emitted geometry, and above all `world_face_of` -- a second copy of
/// which is a body lit as though it were facing north for ever.
///
/// `face` answers, per face index, which layer that face wears and which
/// piece of that picture, as `[u, v, du, dv]` in pictures. `None` is the
/// whole picture over the whole face, which is what a *feature* -- an eye,
/// a muzzle -- wants; a rectangle is what a material wants, either a cut
/// of itself the size of the face (`append_part_posed`) or a named patch
/// of a larger drawing (`player_model::Swatch`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn push_posed_box(
    part: &Part,
    centre: Vec3,
    yaw: f32,
    swing: f32,
    pose: Pose,
    face_wears: impl Fn(usize) -> (u32, Option<[f32; 4]>),
    light: (u8, u8),
    vertices: &mut Vec<crate::engine::mesh::Vertex>,
    indices: &mut Vec<u32>,
) {
    use crate::engine::mesh::{face_uv, faces, pack_light, Vertex};

    let (sky, block_light) = light;

    // A head turned on its neck (`Pose::glance`) is lit as turned: the part's
    // own turn with the glance taken off it, because `world_face_of` turns the
    // other way round (+X toward -Z) from the glance (-Z toward +X).
    let turn = if part.gait == Gait::Head { part.turn - pose.glance } else { part.turn };
    let (turn_sin, turn_cos) = turn.sin_cos();
    // A spread wing's beat is a roll about the length (`posed_local`), so
    // its faces are turned by the roll and not by the swing. The two are
    // turns about the same axis as the pose's roll, so they simply add --
    // and a wing lit by the swing would be lit as a leg kicked forward.
    // ...and the pitch is a turn about that same across axis (`posed_local`),
    // so it simply adds to the swing -- for a wing too, whose own beat is a
    // roll and whose faces still have to know the body is nose-up.
    let (face_swing, face_roll) = match part.gait {
        Gait::Wing(hinge) => (pose.pitch, pose.roll + if part.at[0] >= f32::from(hinge) * 0.5 { swing } else { -swing }),
        _ => (swing + pose.pitch, pose.roll),
    };
    let (swing_sin, swing_cos) = face_swing.sin_cos();
    let (roll_sin, roll_cos) = face_roll.sin_cos();
    let (yaw_sin, yaw_cos) = yaw.sin_cos();

    // Every point a vertex of this part goes at, placed once for all six
    // faces: see `placed_corners`.
    let placed = placed_corners(part, swing, pose);

    for (face_index, face) in faces().iter().enumerate() {
        let (layer, cut) = face_wears(face_index);
        // **Which way this face ends up pointing in the world.**
        //
        // The light word carries a face index and the shader turns it
        // into a normal (`face_normal` in shader.wgsl), so it has to
        // describe the face *after* the part has been swung and the
        // animal turned -- not before. Writing the model-space index,
        // which is what this did, lit every animal as though it were
        // facing north: a boar walking east had its sunlit flank shaded
        // as its shadowed one, and -- worse -- the shading never
        // changed as the animal turned, because the indices could not.
        // A creature whose light is welded to itself rather than to the
        // world is the plastic look this renderer works hard to avoid
        // everywhere else.
        //
        // Yaw is continuous and the light word holds one of six
        // directions, so the answer is the nearest axis. That is exact
        // at the quarter turns and never more than a little off between
        // them, which is all a lambert term needs.
        let world_face = world_face_of(face_index, turn_sin, turn_cos, swing_sin, swing_cos, roll_sin, roll_cos, yaw_sin, yaw_cos);
        let base = vertices.len() as u32;
        for corner in face.corners.iter() {
            // The corner in the part's own space, swung about the pivot
            // and rolled by the pose (`posed_local`), less the pose's
            // shift -- placed before the faces were walked...
            let swung = placed[corner_bits(*corner)];
            // ...turned to face the way the animal is looking, and put
            // where the animal is.
            //
            // **The model faces -Z and a yaw of zero points along +X**,
            // so the model's own axes have to be turned a quarter before
            // the yaw is applied: front (-Z) becomes +X, and the
            // animal's right (+X) becomes +Z.
            //
            // This had the sign the other way round and the result was
            // exactly what it sounds like -- every animal in the world
            // walked backwards, facing where it had come from. Worth
            // stating rather than fixing quietly: the mapping is a
            // rotation and not a reflection, so `(x, z) -> (-z, x)` and
            // never `(z, -x)`, which mirrors the animal as well as
            // turning it.
            let (fx, fz) = (-swung.z, swung.x);
            let uv = face_uv(face_index, *corner);
            let vertex = Vertex::tinted(
                [
                    centre.x + fx * yaw_cos - fz * yaw_sin,
                    centre.y + swung.y,
                    centre.z + fx * yaw_sin + fz * yaw_cos,
                ],
                uv,
                layer,
                // Unoccluded: a thing standing in the open air is not in
                // anybody's corner.
                pack_light(sky, block_light, 3, world_face),
                0,
            );
            vertices.push(match cut {
                Some([u, v, du, dv]) => vertex.with_fine_uv([u + uv[0] * du, v + uv[1] * dv]),
                None => vertex,
            });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

/// Which of a box's eight corners a unit-cube corner is, as three bits.
///
/// Exact, because `mesh::faces` names its corners with nought and one and
/// nothing else; `placing_the_corners_once_changes_no_vertex` holds it to
/// that.
#[inline]
fn corner_bits(corner: [f32; 3]) -> usize {
    (corner[0] as usize) | ((corner[1] as usize) << 1) | ((corner[2] as usize) << 2)
}

/// The eight corners of a part, swung, rolled and shifted by the pose:
/// every point `append_part_posed` puts a vertex at, indexed by
/// [`corner_bits`].
///
/// **Eight calls to `posed_local`, not twenty-four.** Six faces of four
/// corners each ask for the same eight points three times over, and every
/// ask is three `sin_cos` and a dozen multiplies -- for every part of every
/// animal on screen, each time the moving geometry is rebuilt
/// (`DYNAMIC_REBUILD_HZ`). Placing each corner once and looking it up gives
/// the same bits, because it is the same call with the same arguments.
///
/// Rejected: taking the sines out of `posed_local` into a struct built once
/// per part. Fewer calls still, but a second copy of the arithmetic that
/// places a corner -- the seam bite, the pivot, the wing's hinge -- beside
/// the one `build_fallen` and the skeleton tests measure with, and the day
/// the two disagree is an animal that is not drawn where it is measured.
fn placed_corners(part: &Part, swing: f32, pose: Pose) -> [Vec3; 8] {
    std::array::from_fn(|bits| {
        let corner = [(bits & 1) as f32, ((bits >> 1) & 1) as f32, ((bits >> 2) & 1) as f32];
        (posed_local_glancing(part, corner, swing, pose.roll, pose.pitch, (pose.glance, pose.neck)) - pose.shift) * pose.scale
    })
}

#[cfg(test)]
#[path = "animal_model_tests.rs"]
mod tests;
