//! How the local player's body is arranged, and what that does to the eye.
//!
//! **The server decides and this is the client's copy of the answer.**
//! Sitting and lying used to be server state and nothing else: a player who
//! sat on a stool was told "you sit down" in the chat and went on standing
//! a stride away from it with their eye at standing height, and a sleeper's
//! camera stayed wherever they had clicked the bed from. The server now
//! puts the body on the seat or across the bed and says so
//! (`protocol::ServerMessage::Posture`); this is where the eye goes while
//! it is there.

use glam::Vec3;
use primitive_shared::geometry::EYE_HEIGHT;
use primitive_shared::protocol::Posture;

/// How high the eye is above the seat, sitting.
///
/// A seated person's eye is a little under half their height above what
/// they sit on. The collider's feet rest on the seat -- that is where the
/// server puts them -- so this takes the place of `EYE_HEIGHT` rather than
/// being taken off it: at a table the eye is just above the top, which is
/// what sitting at a table looks like.
pub const SEATED_EYE: f32 = 0.82;

// **Where a lying eye is, and how high, now live in
// `primitive_shared::geometry`** (`LYING_EYE`, `LYING_HEAD_REACH`,
// `lying_eye`). They were `pub const`s here, and then the server had to ask
// the world whether a sleeper's face was under water and had nothing to ask
// it with -- so it asked at standing height, and a bedroom the river had got
// into cost a sleeper no breath at all while this file drew them the water.
// One definition, read from both sides.

/// How far a sleeper looks up when they lie down, in radians.
///
/// Along the bed and a little above it -- at the foot of the bed and the
/// room beyond -- rather than straight at the ceiling, which in a hut is a
/// screen of boards and says nothing about where you are.
pub const LYING_PITCH: f32 = 0.3;

/// The local player's posture, and the one number lying needs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Resting {
    Standing,
    /// `facing` is the way a chair faces, in the `Camera::forward`
    /// convention, and `None` on a stool, which has no front.
    Sitting { facing: Option<f32> },
    /// `head_yaw` points from the middle of the body toward the head, in
    /// the `Camera::forward` convention.
    Lying { head_yaw: f32 },
    /// **In the saddle.** A seat like a stool's -- no front of its own, the
    /// horse turns under the rider and the view goes with the reins
    /// (`horseback`) -- but not one the feet stand on: see `eye`.
    Astride,
}

impl Resting {
    /// What the server said, and what the seat under the body is.
    ///
    /// **The seat comes from the client's own copy of the world**, because
    /// the message cannot say it: its yaw is the chair's facing for a chair
    /// and the player's own last-sent yaw for a stool, and turning the
    /// camera to the second is a jolt back to where the mouse was fifty
    /// milliseconds ago. `seat` is the block the body was put on; only a
    /// seat with a front (`types::seat_yaw`) turns the view.
    pub fn from_wire(posture: Posture, yaw: f32, seat: Option<primitive_shared::types::BlockId>) -> Self {
        match posture {
            Posture::Standing => Resting::Standing,
            Posture::Sitting => Resting::Sitting {
                facing: seat.and_then(primitive_shared::types::seat_yaw).map(|_| yaw),
            },
            Posture::Lying => Resting::Lying { head_yaw: yaw },
            // Never sent for the player's own body (`Posture::Fallen`); the
            // death screen is how a client learns it died, and reading it
            // as standing is the one answer that cannot trap the camera.
            Posture::Fallen => Resting::Standing,
            // Never sent for the player's own body either (`Posture::Swimming`):
            // the client's own physics knows when it swims.
            Posture::Swimming => Resting::Standing,
            // ...nor `Posture::Crawling`: a client learns it is on the ground
            // from `ServerMessage::Downed`, and the eye goes low off that.
            Posture::Crawling => Resting::Standing,
            // ...nor `Posture::Crouching`: the crouch is this client's own
            // (`Player::crouched`), and the eye goes down off that.
            Posture::Crouching => Resting::Standing,
            // A rider sits, and with no front of their own to be turned to:
            // the horse turns under them and the view goes with the reins
            // (`horseback`), not with a chair.
            Posture::Mounted => Resting::Astride,
        }
    }

    /// Whether the body is on a seat of any kind.
    pub fn is_sitting(self) -> bool {
        matches!(self, Resting::Sitting { .. } | Resting::Astride)
    }

    /// The camera's yaw on sitting down in a chair: the way it faces, so a
    /// chair put down facing the fire is sat in looking at the fire. `None`
    /// on a stool and for anything but sitting; the pitch is left alone,
    /// because nobody sits down staring at the ceiling.
    pub fn face_on_sitting_down(self) -> Option<f32> {
        match self {
            Resting::Sitting { facing } => facing,
            _ => None,
        }
    }

    /// Where the eye is, from where the feet are.
    pub fn eye(self, feet: glam::DVec3) -> glam::DVec3 {
        let offset = match self {
            Resting::Standing => Vec3::Y * EYE_HEIGHT,
            Resting::Sitting { .. } => Vec3::Y * SEATED_EYE,
            // **Over the saddle, not over the feet.** A rider was read as a
            // sitter, whose eye is `SEATED_EYE` over where the server puts
            // the feet because on a stool the feet *are* on the seat. In the
            // saddle they are not: the server puts them `horse::RIDER_LIFT`
            // over the horse's, and the seat is a good half block above that
            // (`animal_model::saddle_top`). So the eye stood a quarter of a
            // block over the horse's back, level with its crest and under its
            // ears -- "я проваливаюсь в лошадь". Now it is a seated eye over
            // the seat, where the rider the others see has theirs.
            Resting::Astride => {
                let seat = crate::logic::animal_model::saddle_top() - primitive_shared::horse::RIDER_LIFT;
                Vec3::Y * (seat + SEATED_EYE)
            }
            Resting::Lying { head_yaw } => {
                let at = primitive_shared::geometry::lying_eye((0.0, 0.0, 0.0), head_yaw);
                Vec3::new(at.0, at.1, at.2)
            }
        };
        feet + offset.as_dvec3()
    }

    /// **A rider under a lintel ducks**: an eye in the saddle that is in a
    /// block, or nearer the underside of one than the view's near plane, is
    /// put under it -- as far as a rider bent along the neck, `DUCK` and no
    /// further. Every other body leaves the eye where `eye` put it.
    ///
    /// A ridden horse does not carry its rider into a wall
    /// (`horse::rider_clear`), but it is not frozen under a roof it was
    /// mounted beneath, and there the eye was in the stone: the walls drawn
    /// from inside, and through them the caves. The view only, like the
    /// posture's own eye -- what the server measures reach from is
    /// `eye_position`.
    pub fn ducked<F>(self, eye: glam::DVec3, block: F) -> glam::DVec3
    where
        F: Fn(i32, i32, i32) -> Option<primitive_shared::types::BlockId>,
    {
        /// How far a rider bends: flat along the neck.
        const DUCK: f64 = 0.9;
        /// Kept between the eye and the underside it ducked under: more than
        /// the near plane, or the block is cut open from below.
        const CLEAR: f64 = 0.12;
        if !matches!(self, Resting::Astride) {
            return eye;
        }
        // The underside of what is in a cell, if it reaches over the eye: a
        // slab lying in the lower half of the eye's cell is under it.
        let over = |y: f64| {
            let (x, cy, z) = (eye.x.floor() as i32, y.floor() as i32, eye.z.floor() as i32);
            block(x, cy, z)
                .and_then(|id| primitive_shared::geometry::block_box(id, x, cy, z))
                .filter(|&(_, hi)| f64::from(hi[1]) > eye.y)
                .map(|(lo, _)| f64::from(lo[1]))
        };
        // The cell the eye is in, and the one over it within reach of the
        // near plane: an underside a hair over the eye still cuts the view.
        let underside = [over(eye.y), over(eye.y + CLEAR)].into_iter().flatten().fold(f64::MAX, f64::min);
        if underside == f64::MAX || underside - CLEAR >= eye.y {
            return eye;
        }
        let y = (underside - CLEAR).max(eye.y - DUCK);
        glam::DVec3::new(eye.x, y, eye.z)
    }

    /// The camera's yaw and pitch on lying down: from the pillow, along the
    /// bed toward its foot. `None` for anything but lying.
    pub fn look_on_lying_down(self) -> Option<(f32, f32)> {
        match self {
            Resting::Lying { head_yaw } => Some((head_yaw + std::f32::consts::PI, LYING_PITCH)),
            _ => None,
        }
    }

    /// **Whether the head is under water**, which is what the frame draws
    /// the murk and the underwater fog for: `submerged`, the depth physics
    /// measures to a standing eye -- except lying down, where the head is not
    /// over the feet at all and a bedroom the water is standing in over the
    /// pillow measures dry. The same rule the server bills the breath from
    /// (`body::sleeper_head_under_water`), so the tint and the drowning
    /// arrive together.
    pub fn head_under_water<F>(self, feet: glam::DVec3, submerged: bool, block: F) -> bool
    where
        F: Fn(i32, i32, i32) -> Option<primitive_shared::types::BlockId>,
    {
        match self {
            Resting::Lying { head_yaw } => {
                primitive_shared::body::sleeper_head_under_water(feet.as_vec3().into(), head_yaw, block)
            }
            _ => submerged,
        }
    }
}

/// How much further than the near plane's reach the eye is kept off the
/// water's lid: a hair, so the lid is never drawn in the plane itself, where
/// the depth test decides pixel by pixel whether it is there.
const LID_SKIN: f64 = 0.005;

/// **The top of the water the eye is at**: the lid of the column of water
/// the eye is in, however far over it, or of the one under the eye if it is
/// no further down than `reach` -- as a height in the world, where the mesher draws it
/// (`fluid::surface_height_with_above`, so a lid under ice is the ice's
/// underside).
///
/// Water that only starts *over* the eye is not looked for: that is the
/// underside of a body of water hanging over air, not a lid to be above or
/// under.
pub fn lid_near<F>(eye: glam::DVec3, reach: f64, block: F) -> Option<f64>
where
    F: Fn(i32, i32, i32) -> Option<primitive_shared::types::BlockId>,
{
    use primitive_shared::types::is_liquid;
    let (x, z) = (eye.x.floor() as i32, eye.z.floor() as i32);
    let wet = |y: i32| block(x, y, z).is_some_and(is_liquid);
    let first = ((eye.y - reach).floor() as i32..=eye.y.floor() as i32).find(|&y| wet(y))?;
    // Up the column to its top: a diver deep in a lake is in a column whose
    // lid is far over the eye, and is answered with it.
    let mut top = first;
    while top < first + 256 && wet(top + 1) {
        top += 1;
    }
    let here = block(x, top, z)?;
    let above = block(x, top + 1, z).unwrap_or(primitive_shared::types::BLOCK_AIR);
    let lid = f64::from(top) + f64::from(primitive_shared::fluid::surface_height_with_above(here, above));
    (lid >= eye.y - reach).then_some(lid)
}

/// **The eye kept clear of the water's lid by more than the near plane
/// reaches** (`Camera::near_reach`), on the side the frame draws it:
/// under the lid when the head is under water (`Resting::head_under_water`,
/// which is what turns the underwater fog on), over it when it is not.
///
/// "через воду видно что под землей, особенно при всплытии". A swimmer
/// afloat rides with the eye a few hundredths over the water -- the owner's
/// was four (66.3 + 1.62 over a lid at 67.88) -- and the near plane of the
/// view reaches eight below it at a field of view of 100°. The lid, nearer
/// than that under the eye, was clipped off along a straight line across
/// the lower half of the screen, and through the cut the pool's bed and
/// banks were drawn dry: sharp, unfogged, lit as if in the air, the earth
/// of the bank and whatever was under it from inside the water. Coming up
/// from a dive the eye crosses the same band from below, and the frames
/// spent in it showed the world over the water cut off the same way.
/// Measured on the owner's own pool by `surfacing_repro`.
///
/// Rejected:
///
/// * **A nearer near plane.** The band is narrower and still there, and the
///   depth buffer's precision is spent on the first centimetres in front of
///   the eye -- the far terrain fights itself for it.
/// * **Drawing the water's underside, or a screen-wide tint under the
///   line.** A second pass of the lid and a screen-space line to find, for a
///   band a swimmer can simply not be drawn in: the eye is moved a few
///   hundredths, which nobody sees, and the frame the eye crosses the
///   surface it goes across the band in one step, as it crosses from the
///   air's colour into the water's.
///
/// The view only, like `Resting::ducked`: the reach and the server's eye are
/// `eye_position`'s.
pub fn clear_of_the_lid<F>(eye: glam::DVec3, under: bool, reach: f64, block: F) -> glam::DVec3
where
    F: Fn(i32, i32, i32) -> Option<primitive_shared::types::BlockId>,
{
    let clear = reach + LID_SKIN;
    let Some(lid) = lid_near(eye, clear, block) else {
        return eye;
    };
    let y = if under { eye.y.min(lid - clear) } else { eye.y.max(lid + clear) };
    glam::DVec3::new(eye.x, y, eye.z)
}

/// How long the dark is held after a sleeper is told they are awake,
/// before it starts to lift, in seconds.
///
/// **The morning arrives as two messages** -- the new hour, then the
/// waking (see `sleep_through_to_dawn` on the server) -- and the frame the
/// second lands on is the frame the sky has only just been handed the
/// first. Lifting then would open the player's eyes on whatever the last
/// frame drew. Half a second more of black costs nothing after a whole
/// night; a glimpse of the sun jumping is the bug this dark exists to hide.
pub const DAWN_HOLD_SECONDS: f32 = 0.5;

/// How long the dark takes to lift, in seconds: a little quicker than it
/// fell (`body::FALLING_ASLEEP_SECONDS`), because waking is, and because
/// the player is waiting to see the morning.
pub const WAKING_SECONDS: f32 = 1.2;

/// How long a sleeper lies in the dark before the screen says why the
/// night is not passing, in seconds.
///
/// Past the moment the night would have passed for a sleeper alone, and a
/// round trip over that, so in singleplayer the morning always comes first
/// and the line is never seen. On a server where somebody is still up it is
/// the difference between a black screen that has frozen and a black
/// screen that is waiting for somebody.
pub const LONELY_AFTER_SECONDS: f32 = primitive_shared::body::NIGHT_PASSES_AFTER_SECONDS + 1.5;

/// How dark a sleeper's screen is, and whether that dark is lifting.
///
/// **The night passes behind this and nowhere else.** The server winds the
/// clock to dawn only once everybody has been asleep for longer than this
/// takes to go black (`body::NIGHT_PASSES_AFTER_SECONDS`), so the jump
/// lands on a screen that is already dark; the dark is held a moment after
/// the waking and then lifts on a morning, with the body still lying in the
/// bed, because morning no longer stands anybody up.
///
/// What it replaced was nothing at all: a notice saying "asleep" and a
/// notice saying "awake", fifty milliseconds apart, over a sky that jumped.
///
/// Rejected: tying the lift to the sky -- lifting when the hour is seen to
/// have jumped. A player who lies down at a quarter to six sleeps a quarter
/// of an hour and the sky barely moves, so there is no jump to see and the
/// screen would stay black; and a `/time` typed by somebody else would wake
/// every sleeper on the server. The server says when a sleeper is awake,
/// and that is what this listens to.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Sleep {
    /// What the server last said (`ServerMessage::Asleep`).
    asleep: bool,
    /// Nought clear to one black, moving at a constant rate; drawn eased.
    dark: f32,
    /// Seconds since the server said asleep.
    asleep_for: f32,
    /// Seconds the dark has been held since the server said awake.
    held: f32,
    /// Whether the dark now lifting was whole when the waking came: a
    /// morning, or a blow in the night, as opposed to getting up before the
    /// eyes had closed. Only it is held, and only it is announced.
    from_black: bool,
}

impl Sleep {
    /// What the server said. Only a change does anything: the message is
    /// sent on change, and a repeat must not restart the dark.
    pub fn set_asleep(&mut self, asleep: bool) {
        if asleep == self.asleep {
            return;
        }
        self.asleep = asleep;
        self.asleep_for = 0.0;
        self.held = 0.0;
        self.from_black = !asleep && self.dark >= 1.0;
    }

    /// Whether the server has this player asleep: the keys walk nobody.
    pub fn is_asleep(&self) -> bool {
        self.asleep
    }

    /// One frame. True on the frame the screen finishes clearing after a
    /// waking that began in the whole dark -- the moment to say it is
    /// morning, which said any earlier would be printed on black.
    pub fn tick(&mut self, dt: f32) -> bool {
        let dt = if dt.is_finite() { dt.max(0.0) } else { 0.0 };
        if self.asleep {
            self.asleep_for += dt;
            self.dark = (self.dark + dt / primitive_shared::body::FALLING_ASLEEP_SECONDS).min(1.0);
            return false;
        }
        if self.dark <= 0.0 {
            return false;
        }
        if self.from_black && self.held < DAWN_HOLD_SECONDS {
            self.held += dt;
            return false;
        }
        self.dark = (self.dark - dt / WAKING_SECONDS).max(0.0);
        self.dark <= 0.0 && std::mem::take(&mut self.from_black)
    }

    /// How opaque the black is, eased at both ends so the fade neither
    /// starts nor stops with a step.
    pub fn darkness(&self) -> f32 {
        let d = self.dark.clamp(0.0, 1.0);
        d * d * (3.0 - 2.0 * d)
    }

    /// Whether the sleeper has lain in the dark long enough that the night
    /// would have passed if everybody were asleep. See `LONELY_AFTER_SECONDS`.
    pub fn waiting(&self) -> bool {
        self.asleep && self.asleep_for >= LONELY_AFTER_SECONDS
    }

    /// What of this the interface draws, for `UiKey`: nothing while the
    /// screen is clear, and otherwise how dark, whether the lines on the
    /// black are up, and which lines.
    pub fn ui_key(&self) -> Option<(u8, bool, bool)> {
        (self.dark > 0.0).then(|| {
            (
                (self.darkness() * 255.0).round() as u8,
                self.asleep && self.dark >= 1.0,
                self.waiting(),
            )
        })
    }
}

/// Whether a movement key or the jump should ask the server to get the
/// player up.
///
/// **Only a key pressed while resting.** A player walks to a bed holding
/// the key that walks, and clicks it; the posture arrives with that key
/// still down, and the step they were already taking asked to get up on the
/// first frame they lay there. Half of "the player stands straight up": the
/// server stood them up at dawn, and the client did not even need a dawn. A
/// key has to be let go of, once, after the body is resting, before it
/// counts.
///
/// Once asked, not again until the posture changes -- a held key would
/// otherwise send "get up" every frame while the server's answer is on its
/// way.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Rising {
    /// The keys have been let go of since the body last came to rest.
    armed: bool,
    /// "Get up" has been sent for this rest.
    sent: bool,
}

impl Rising {
    /// One frame: whether to send `ClientMessage::StandUp` now. `asked` is
    /// whether a movement key or the jump is down and the controls are the
    /// player's (no screen open, not typing).
    pub fn ask(&mut self, resting: Resting, asked: bool) -> bool {
        if resting == Resting::Standing {
            *self = Rising::default();
            return false;
        }
        if !asked {
            self.armed = true;
            return false;
        }
        if !self.armed || self.sent {
            return false;
        }
        self.sent = true;
        true
    }
}

#[cfg(test)]
#[path = "posture_tests.rs"]
mod tests;
