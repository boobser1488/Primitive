//! **Tracks**: what a foot leaves in soft ground, and how long the ground
//! keeps it.
//!
//! A print is a fact about the world, not a picture the client makes up:
//! a deer that crossed a snowfield crossed it on the server, and the line
//! of cloven prints it left is there for everybody who comes after, going
//! the way it went. That is what makes a track a *mechanic* -- a player who
//! finds fresh prints and follows them finds the animal at the end of
//! them, because the server laid them where the animal actually walked.
//! So the server stamps them (`primitive_server::logic::tracks`), the wire
//! carries them in batches (`ServerMessage::Tracks`), and this module is
//! the rules both sides read: which ground holds a print, what each foot
//! looks like, how far apart they fall, and how long they last.
//!
//! **Three ways a print could have reached the client were weighed:**
//!
//! * *Made up by each client from the animals it sees.* Free on the wire,
//!   and a lie: a client only sees animals within its snapshot radius, so
//!   a track would begin where the animal came into view and stop where
//!   it left -- and a player arriving after the deer had gone would see
//!   nothing at all, which is the one case a track exists for.
//! * *Written into the chunk as blocks.* Saved, streamed and edited by the
//!   machinery that already exists -- and a print would then be a block,
//!   with a block's cost: a mesh rebuild per footfall, a save that grows
//!   with every walk, and a print that cannot lie at an angle.
//! * **Stamped by the server, held in memory, sent in batches to whoever
//!   holds the chunk** -- chosen. A print is twenty bytes once, to the
//!   players near it; it is never saved (a restart is a clean snowfield,
//!   which is what five minutes of weather would have made of it anyway);
//!   and a player who walks into a chunk later is sent the prints in it
//!   with the chunk.

use serde::{Deserialize, Serialize};

use crate::animals::Species;
use crate::types::BlockId;

/// **How long a print lasts in still air, in seconds of wear.** Five
/// minutes, on every ground: what the owner asked for, and long enough that
/// a deer seen leaving the far side of a meadow can still be followed from
/// where it was first seen, short enough that a camp's snow does not become
/// a grey trampled square for the rest of the evening.
///
/// Measured in *wear*, not in seconds, because weather wears faster (see
/// [`wear_rate`]): a print is gone when it has taken this much.
pub const LIFETIME: f32 = 300.0;

/// **The last stretch of a print's life, over which it melts away.** A
/// print does not blink out at five minutes: it fades from the moment it is
/// made (see [`strength`]), and over this last minute it goes from faint to
/// nothing, so a trail ends in a run of ever paler prints rather than at a
/// line where they stop.
pub const MELT: f32 = 60.0;

/// How much faster than still air a print wears under this sky.
///
/// **Rain, snow and a dust storm all fill a print in**, and the sky's three
/// states are what decide it rather than what lands on one column
/// (`weather::Precipitation`): rain beats the edges of a print in sand down,
/// new snow fills one in snow, and a dust storm drifts grit into both. So a
/// print in a shower lasts a hundred seconds (three times as fast) and one
/// in a storm sixty (five times). The two numbers were picked so that a
/// shower is a reason to hurry after a track and a storm is a reason to give
/// up on one -- a decision, which is the test a mechanic here has to pass.
///
/// Rejected: the column's own precipitation and whether the print is under
/// open sky. Both sides would then have to agree on the climate and the
/// shelter of every print's column, the server per tick and the client per
/// frame, to save a print in a cave mouth from a storm nobody tracks in.
pub fn wear_rate(weather: crate::weather::Weather) -> f32 {
    match weather {
        crate::weather::Weather::Clear => 1.0,
        crate::weather::Weather::Rain => 3.0,
        crate::weather::Weather::Storm => 5.0,
    }
}

/// **How plain a print of this age still is**, 1 when it is new and 0 when
/// it is gone.
///
/// Two parts. It falls off steadily over its whole life -- to about half at
/// two minutes and a third at four -- so that freshness can be *read*: a
/// dark, sharp print and a pale soft one beside it say which animal went by
/// first. And over the last [`MELT`] seconds it is taken the rest of the way
/// to nothing on a smooth curve, so the end of a trail is a fade and not a
/// cut. The client draws by it and the scenario that follows a trail reads
/// it, which is the same thing a player does with their eyes.
pub fn strength(age: f32) -> f32 {
    if age.is_nan() || age >= LIFETIME {
        return 0.0;
    }
    let age = age.max(0.0);
    // The steady fall: half-life of two minutes.
    let fading = (-age / 173.0).exp();
    // The melt: one until the last minute, then a smoothstep down to nought.
    let left = ((LIFETIME - age) / MELT).clamp(0.0, 1.0);
    let melt = left * left * (3.0 - 2.0 * left);
    fading * melt
}

/// What a foot is shaped like, as far as soft ground can tell.
///
/// **Six, and each is a picture a tracker names on sight.** A person bare
/// and a person shod are different people -- the shoe says who has made
/// boots, and a bare foot in snow says somebody is in trouble. The rest are
/// the families of foot that leave different shapes: the horse's single
/// hoof, the split hoof of the deer, the boar and the sheep, the pads and
/// claws of the hunters, and the three-toed foot of a bird. Which animal of
/// a family made a print is told by its size and its stride, which is also
/// how a person tells a deer from a sheep in the snow.
///
/// Carried on the wire as its index (`Print::shape`), and **appended, never
/// inserted**, for the reason every list on the wire is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Shape {
    /// A person's bare foot: heel, arch, five toes.
    Bare,
    /// A person's foot in something: a sole with a heel and a tread.
    Shod,
    /// A horse's or a zebra's hoof: one round print with the frog in it.
    Hoof,
    /// A split hoof: deer, elk, antelope, boar, sheep. Two pointed halves.
    Cloven,
    /// A pad and four toes, with claws in front: the dogs, the cats, the
    /// bear and every small thing that walks on its fingers.
    Paw,
    /// A bird's foot: three toes forward and one behind.
    Claw,
}

impl Shape {
    pub const ALL: [Shape; 6] = [Shape::Bare, Shape::Shod, Shape::Hoof, Shape::Cloven, Shape::Paw, Shape::Claw];

    #[inline]
    pub fn index(self) -> u8 {
        match self {
            Shape::Bare => 0,
            Shape::Shod => 1,
            Shape::Hoof => 2,
            Shape::Cloven => 3,
            Shape::Paw => 4,
            Shape::Claw => 5,
        }
    }

    /// The shape a wire index names, or `None` for one this build has never
    /// heard of -- which a client draws as nothing rather than as a hoof.
    #[inline]
    pub fn from_index(index: u8) -> Option<Shape> {
        Shape::ALL.get(usize::from(index)).copied()
    }

    /// What the file the picture is drawn in is called, without the
    /// directory: `tracks/<name>.png` and `tracks/<name>_normal.png`.
    pub fn name(self) -> &'static str {
        match self {
            Shape::Bare => "bare",
            Shape::Shod => "shod",
            Shape::Hoof => "hoof",
            Shape::Cloven => "cloven",
            Shape::Paw => "paw",
            Shape::Claw => "claw",
        }
    }
}

/// **Does this ground keep a print?**
///
/// Read off what the block *is* rather than off a list of ids: loose
/// matter (`blocks::Matter::Loose` -- what a shovel moves: soil, sand,
/// snow, mud, ash) and the snow on a field (`types::is_snow`). Stone, turf,
/// timber and water are not loose, so the grass and the rock keep nothing,
/// which is what the owner asked for and what a tracker expects: a trail
/// that crosses a meadow is lost on it and picked up again on the far bank.
///
/// Two kinds of loose ground are taken back out, and why is the shape of
/// what lies there rather than a name:
///
/// * **A rock's coarse rubble** -- its gravel, its pebbles, its cobbles
///   (`ground::rock_of`). Stones on stones: a foot moves them, it does not
///   press into them. A rock's *sand* is fine and keeps a print.
/// * **Anything lying on the ground rather than being it**: a nest, a
///   cache, a pat of dung -- none of them a whole cube of ground or a
///   coating flat on one (`types::is_covering_flat`: snow and ash on a
///   field) -- and whatever is loose because it was *grown*
///   (`blocks::Work::Plant`): a haystack and the fallen leaves, which
///   spring back or crackle under a foot and keep nothing.
pub fn takes_prints(block: BlockId) -> bool {
    use crate::blocks::{Matter, Shape as BlockShape, Work};
    use crate::types::{block_kind, is_covering_flat, is_snow, LAYERS_PER_BLOCK};
    let kind = block_kind(block);
    // A square decal cannot straddle a face that was dug away sideways.
    if crate::dig::bite_box(block).is_some_and(|(lo, hi)| lo[0] > 0.0 || lo[2] > 0.0 || hi[0] < 1.0 || hi[2] < 1.0) {
        return false;
    }
    if is_snow(kind) {
        return true;
    }
    let def = crate::blocks::definition(kind);
    if def.matter != Matter::Loose || def.work == Work::Plant {
        return false;
    }
    let ground = (def.shape == BlockShape::Cube && def.thickness == LAYERS_PER_BLOCK) || is_covering_flat(kind);
    if !ground {
        return false;
    }
    match crate::ground::rock_of(kind) {
        Some((_, Some(crate::ground::Form::Sand))) | None => true,
        Some(_) => false,
    }
}

/// **Where a print lies under feet standing at `feet`**: the cell of the
/// surface, the height of its top, and what it is -- or `None` if there is
/// no ground there that keeps one.
///
/// Two places it can be. A coating (snow or ash on a field) lies on the
/// floor of the cell the feet are in, and is the surface, hiding the turf
/// it covers. Otherwise it is the block under the feet, whose top is its
/// own height -- a whole block, or a drift a few layers deep.
///
/// The feet have to be *on* it, within a hand's breadth of its top: a bird
/// in the air over a snowfield and a person falling past a sandbank leave
/// nothing. And not in water, where the ground is a river bed that keeps
/// nothing a current does not take straight off it.
pub fn surface_under(feet: (f64, f64, f64), block_at: impl Fn(i32, i32, i32) -> Option<BlockId>) -> Option<(i32, f32, BlockId)> {
    use crate::types::{is_covering_flat, is_liquid};
    let x = feet.0.floor() as i32;
    let z = feet.2.floor() as i32;
    let in_feet = (feet.1 + 0.02).floor() as i32;
    let here = block_at(x, in_feet, z)?;
    if is_liquid(here) || crate::types::stands_in_water(here) {
        return None;
    }
    let (cell, block) = if is_covering_flat(here) {
        (in_feet, here)
    } else {
        let below = (feet.1 - 0.02).floor() as i32;
        (below, block_at(x, below, z)?)
    };
    if !takes_prints(block) {
        return None;
    }
    let top = print_height(cell, block);
    // A hand's breadth. Enough for a hoof that is a few hundredths into its
    // stride's bob and for the hundredths a body settles by; not enough for
    // anything that is actually in the air.
    if (feet.1 - f64::from(top)).abs() > 0.15 {
        return None;
    }
    Some((cell, top, block))
}

/// The height the print on `block`, in the cell `cell`, lies at: a coating's
/// floor, or a block's top. Asked by the server when it stamps a print and
/// by the client when it draws one, from each side's own copy of the block.
#[inline]
pub fn print_height(cell: i32, block: BlockId) -> f32 {
    if crate::types::is_covering_flat(block) {
        cell as f32 + crate::types::flat_lift(block)
    } else if let Some(top) = crate::dig::snow_eighths(block).map(|_| crate::dig::left(block)).or_else(|| crate::dig::bite_box(block).map(|(_, hi)| hi[1])) {
        // **A drift's top is its depth**, not its row's: a layer of snow is
        // a lowered block of snow (`dig::snow_eighths`), whose row says a
        // whole cube. Read off the row, a print on a drift a quarter deep
        // lay three quarters of a block over it -- and since the feet were
        // not within a hand of that, no print was ever stamped in a drift
        // at all, whatever its depth.
        cell as f32 + top
    } else {
        cell as f32 + crate::types::block_height(block)
    }
}

/// **How deep a print in this ground is drawn**, as a multiple of the
/// relief its picture was drawn with: one on sand, mud, ash, the cover on a
/// field and a peak's snow, more in a drift.
///
/// "Следы в глубоком снегу глубже." A print was the same hollow in a hand of
/// snow as in a metre of it, and the eight layers a field now builds would
/// have been eight depths of snow wearing one depth of print. A foot goes
/// down through what gives under it, so the print follows the layer: one
/// eighth deeper for every eighth of the drift, to twice the drawn relief at
/// a whole block, where a stride goes in to the knee. The cover keeps the
/// print it was tuned with (it is the snowfield every trail in the game was
/// first drawn on), and so does a peak's whole block of snow: wind-packed,
/// the generator's, and a print there is the shallow one it always was.
///
/// The client's to draw (`engine::tracks`) and nothing the server stamps:
/// the depth is read off the block each side has, as the height is
/// ([`print_height`]), so a print laid in a dusting deepens as the snow
/// deepens round it.
#[inline]
pub fn print_depth(block: BlockId) -> f32 {
    match crate::dig::snow_eighths(block) {
        Some(eighths) => 1.0 + f32::from(eighths) / f32::from(crate::dig::SNOW_LAYERS),
        None => 1.0,
    }
}

/// The deepest [`print_depth`] gives, which is what the client packs it
/// against.
pub const DEEPEST_PRINT: f32 = 2.0;

/// **One print, as the wire carries it.**
///
/// Twenty bytes. The column is two `i32`s and the place in it two bytes of
/// 256ths, rather than one `f32` an axis: a planet can be forty million
/// blocks round, and an `f32` there holds whole blocks at best -- a print
/// would land on the corner of its cell. `y` is the cell of the surface it
/// lies on (see [`surface_under`]); the height in it is worked out by the
/// client from the block it has, so a print stays on the ground's top when
/// the snow under it is a layer deeper than the server's was.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Print {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    /// Where in the column, in 256ths of a block from its west and north.
    pub fx: u8,
    pub fz: u8,
    /// Which way the foot points, in 256ths of a turn: see [`heading_byte`].
    pub yaw: u8,
    /// [`Shape::index`]. A byte rather than the enum, because the wire writes
    /// an enum as four.
    pub shape: u8,
    /// How long the print is, in 128ths of a block: the side of the square
    /// its picture is drawn on.
    pub size: u8,
    /// **Which foot**: 0 front left, 1 front right, 2 hind left, 3 hind
    /// right; a biped's are 0 and 1. Even is a left foot, and a right foot's
    /// picture is the left's mirrored. What a test counts to say a deer has
    /// four legs and a grouse two.
    pub foot: u8,
    /// **How much wear it had taken when it was sent**, in tenths of a
    /// second. The client carries on wearing it from there by the same
    /// [`wear_rate`], so a print sent with a chunk to a player who arrives
    /// four minutes after the deer is a four-minute print.
    pub age: u16,
}

impl Print {
    /// Where its centre is, in blocks.
    #[inline]
    pub fn centre(&self) -> (f64, f64) {
        (
            f64::from(self.x) + (f64::from(self.fx) + 0.5) / 256.0,
            f64::from(self.z) + (f64::from(self.fz) + 0.5) / 256.0,
        )
    }

    /// The shape, or `None` from a newer build.
    #[inline]
    pub fn shape(&self) -> Option<Shape> {
        Shape::from_index(self.shape)
    }

    /// The length of a side of its picture, in blocks.
    #[inline]
    pub fn side(&self) -> f32 {
        f32::from(self.size) / 128.0
    }

    /// Is it a left foot? A right one is the left's picture mirrored.
    #[inline]
    pub fn is_left(&self) -> bool {
        self.foot.is_multiple_of(2)
    }

    /// The direction the toe points, flat, unit length: (x, z).
    #[inline]
    pub fn forward(&self) -> (f32, f32) {
        let turn = f32::from(self.yaw) / 256.0 * std::f32::consts::TAU;
        (turn.cos(), turn.sin())
    }

    /// The wear it was sent with, in seconds.
    #[inline]
    pub fn age_seconds(&self) -> f32 {
        f32::from(self.age) / 10.0
    }

    /// A print at a world point, with every byte packed.
    pub fn at(point: (f64, f64), cell_y: i32, forward: (f32, f32), shape: Shape, side: f32, foot: u8, age: f32) -> Print {
        let (x, z) = (point.0.floor(), point.1.floor());
        let fraction = |v: f64, whole: f64| (((v - whole) * 256.0).floor() as i32).clamp(0, 255) as u8;
        Print {
            x: x as i32,
            y: cell_y,
            z: z as i32,
            fx: fraction(point.0, x),
            fz: fraction(point.1, z),
            yaw: heading_byte(forward),
            shape: shape.index(),
            size: ((side * 128.0).round() as i32).clamp(1, 255) as u8,
            foot,
            age: ((age.max(0.0) * 10.0).round() as i64).clamp(0, i64::from(u16::MAX)) as u16,
        }
    }
}

/// A flat direction as 256ths of a turn, counted from +x toward +z.
#[inline]
pub fn heading_byte(forward: (f32, f32)) -> u8 {
    let turns = forward.1.atan2(forward.0) / std::f32::consts::TAU;
    ((turns.rem_euclid(1.0) * 256.0).round() as i32 % 256) as u8
}

/// **How a body puts its feet down**: what shape they leave, how many there
/// are, how big, where they sit under the body and how far apart they fall.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gait {
    pub shape: Shape,
    /// Two or four.
    pub legs: u8,
    /// The side of a print's picture, in blocks.
    pub print: f32,
    /// How far ahead of the body's middle the front feet land, and behind it
    /// the hind ones. Nought for a biped.
    pub reach: f32,
    /// How far either side of the line of travel a foot lands.
    pub straddle: f32,
    /// How far the body goes between one footfall and the next, at a walk
    /// and flat out. A biped's footfall is one foot; a four-footed animal's
    /// is a diagonal pair (see [`Walker`]).
    pub step_walk: f32,
    pub step_run: f32,
    /// The speeds those two steps belong to, blocks a second.
    pub walk: f32,
    pub run: f32,
}

impl Gait {
    /// **A person**: two feet, bare or in something.
    ///
    /// A pace of three quarters of a block at a walk and over a block at a
    /// run, which is a person's and is what makes a running trail read as
    /// running -- the prints stretch apart. Snowshoes are the shod print
    /// drawn larger: a frame and a web are a sole a size up as far as the
    /// snow is concerned, and a third picture for them would be a layer
    /// spent on a picture seen at the edge of the world.
    pub fn person(shod: bool, snowshoes: bool) -> Gait {
        let print = if snowshoes {
            0.62
        } else if shod {
            0.38
        } else {
            0.36
        };
        Gait {
            shape: if shod || snowshoes { Shape::Shod } else { Shape::Bare },
            legs: 2,
            print,
            reach: 0.0,
            straddle: if snowshoes { 0.2 } else { 0.11 },
            step_walk: 0.75,
            step_run: 1.15,
            walk: 4.3,
            run: crate::animals::NOMINAL_SPRINT_SPEED,
        }
    }

    /// **An animal of `species`, grown `growth` of the way**, or `None` for
    /// one that leaves nothing a tracker could read.
    ///
    /// The print is the animal's *bulk* -- the cube root of its length, width
    /// and height, which is what a foot is in proportion to -- times a share
    /// for its family of foot, times how far grown it is (`youth::size`), so a
    /// fawn's prints are a fawn's. The shares are over life: a deer's print in
    /// this world is a fifth of a block across, twice what a real slot is,
    /// because a print smaller than a few of the ground's own texels is a
    /// print nobody can follow from a few strides off -- the first pictures,
    /// at a sixth, showed a running deer's trail as a line of specks -- and
    /// following is the point.
    ///
    /// Every species by name, and no `_` arm, so a new animal is a compile
    /// error here and not an animal that walks across snow and leaves nothing.
    pub fn of(species: Species, growth: f32) -> Option<Gait> {
        let (shape, legs) = match species {
            Species::Horse | Species::Zebra => (Shape::Hoof, 4),
            Species::Deer | Species::Elk | Species::Antelope | Species::Boar | Species::Sheep => (Shape::Cloven, 4),
            Species::Wolf
            | Species::Fox
            | Species::Lion
            | Species::Bear
            | Species::Hare
            | Species::Rat
            | Species::Squirrel
            | Species::Monkey
            | Species::Beaver
            | Species::Turtle => (Shape::Paw, 4),
            Species::Fowl | Species::Gull | Species::Duck | Species::Ostrich => (Shape::Claw, 2),
            // **Nothing that swims**: a fish's world has no ground.
            Species::Fish | Species::Cod | Species::Trout | Species::Pike | Species::Herring => return None,
            // **No snake leaves a track** -- the owner's word, and the
            // owner's reason is the one a tracker would give: a snake leaves
            // a smear, not prints, and a smear is not a thing anybody reads
            // as an animal's. Every one of them by name, the python too.
            Species::GrassSnake | Species::Adder | Species::SandViper | Species::Cobra | Species::RatSnake | Species::Python => {
                return None
            }
            // **A frog hops and a crab walks on eight points**: what either
            // leaves is a scatter of pinpricks smaller than one of the
            // ground's texels, which is no print at all at the scale the
            // world is drawn in.
            Species::Frog | Species::Crab => return None,
        };
        let share = match shape {
            Shape::Hoof => 0.17,
            Shape::Cloven => 0.15,
            Shape::Paw => 0.2,
            Shape::Claw => 0.28,
            Shape::Bare | Shape::Shod => 0.2,
        };
        let size = crate::youth::size(growth.clamp(0.0, 1.0));
        let bulk = (species.length() * species.width() * species.height()).cbrt();
        // Never under a sixteenth of a block: a rat's print drawn smaller is
        // a speck the sampler loses at the first mip.
        let print = (bulk * share * size).max(0.07);
        let length = species.length() * size;
        let width = species.width() * size;
        let walk = species.walk_speed().max(0.5);
        let run = species.run_speed().max(walk + 0.5);
        Some(if legs == 2 {
            Gait {
                shape,
                legs,
                print,
                reach: 0.0,
                straddle: (width * 0.18).max(print * 0.3),
                step_walk: (length * 0.45).max(print * 1.4),
                step_run: (length * 0.9).max(print * 2.2),
                walk,
                run,
            }
        } else {
            Gait {
                shape,
                legs,
                print,
                // Front feet under the shoulder and hind under the hip, a
                // little inside the body's own length.
                reach: length * 0.32,
                straddle: (width * 0.22).max(print * 0.5),
                // Half a stride a footfall, since a footfall is a pair: a
                // walking deer's prints come about a body-length apart
                // foot to foot, a running one's twice that.
                step_walk: length * 0.5,
                step_run: length * 1.0,
                walk,
                run,
            }
        })
    }

    /// How far the body goes between two footfalls at `speed`.
    pub fn step_at(&self, speed: f32) -> f32 {
        let t = ((speed - self.walk) / (self.run - self.walk).max(0.1)).clamp(0.0, 1.0);
        self.step_walk + (self.step_run - self.step_walk) * t
    }
}

/// One foot coming down: where, which way it points, and which foot.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FootFall {
    pub x: f64,
    pub z: f64,
    pub forward: (f32, f32),
    pub foot: u8,
}

/// **Counts a body's steps from where it has been**, and says where its
/// feet came down.
///
/// Fed one position a tick. It keeps the distance walked since the last
/// footfall; each time that passes a step ([`Gait::step_at`] for the speed
/// it is going at) a footfall is made, back along the path at the point the
/// step was completed, so a fast body that covers two steps in a tick
/// leaves both. The direction is the direction of travel and not the way
/// the body faces: a deer backing away from a wolf leaves prints pointing
/// at the wolf, and that is what a print says.
///
/// **Footfalls alternate.** A biped's go left, right, left. A four-footed
/// animal's go in diagonal pairs -- front left with hind right, then front
/// right with hind left -- which is how a walk and a trot both set them
/// down and what puts four distinct prints in every stride: a track that
/// counts four feet. The pair's two prints are the body's length apart
/// along the line, `reach` either side of its middle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Walker {
    last: (f64, f64),
    since: f32,
    forward: (f32, f32),
    /// The speed it has been going at, eased: a player's position arrives
    /// when the client sends it, which is not every tick, and a pace read off
    /// one tick's jump would put a runner's stride on a walker every other
    /// step.
    speed: f32,
    next: u8,
}

/// Further than this between two ticks is not a walk: a teleport, a respawn,
/// a body thrown by something. Nothing is stamped across it.
const JUMP: f64 = 4.0;

impl Walker {
    pub fn new(at: (f64, f64)) -> Walker {
        Walker { last: at, since: 0.0, forward: (1.0, 0.0), speed: 0.0, next: 0 }
    }

    /// Where it was last told it was.
    pub fn last(&self) -> (f64, f64) {
        self.last
    }

    /// Moves the body to `at` (already the near way round the planet from
    /// where it was) after `dt` seconds, and hands every footfall that lands
    /// to `out`. `grounded` false -- in the air, in water, in a saddle --
    /// moves it without a print and starts the count again when it lands.
    pub fn step(&mut self, at: (f64, f64), dt: f32, grounded: bool, gait: &Gait, mut out: impl FnMut(FootFall)) {
        let (dx, dz) = (at.0 - self.last.0, at.1 - self.last.1);
        let moved = (dx * dx + dz * dz).sqrt();
        self.last = at;
        if !grounded || moved > JUMP {
            self.since = 0.0;
            return;
        }
        if moved < 1e-5 {
            return;
        }
        let direction = ((dx / moved) as f32, (dz / moved) as f32);
        // Turned toward the way it is going, not snapped: a body that weaves
        // a little each tick leaves a line of prints, not a fan.
        let blend = 0.6;
        let (fx, fz) = (self.forward.0 * (1.0 - blend) + direction.0 * blend, self.forward.1 * (1.0 - blend) + direction.1 * blend);
        let length = (fx * fx + fz * fz).sqrt();
        self.forward = if length > 1e-4 { (fx / length, fz / length) } else { direction };
        let speed = moved as f32 / dt.max(1e-3);
        self.speed = if self.speed <= 0.0 { speed } else { self.speed * 0.7 + speed * 0.3 };
        let step = gait.step_at(self.speed).max(0.05);
        self.since += moved as f32;
        while self.since >= step {
            self.since -= step;
            // Where along this tick's path the step was completed.
            let back = f64::from(self.since);
            let centre = (at.0 - f64::from(direction.0) * back, at.1 - f64::from(direction.1) * back);
            self.footfall(centre, gait, &mut out);
        }
    }

    fn footfall(&mut self, centre: (f64, f64), gait: &Gait, out: &mut impl FnMut(FootFall)) {
        let f = self.forward;
        // Left of the way it points: x east, z south, y up.
        let left = (f.1, -f.0);
        let place = |along: f32, side: f32| {
            (
                centre.0 + f64::from(f.0 * along + left.0 * side),
                centre.1 + f64::from(f.1 * along + left.1 * side),
            )
        };
        let mut fall = |along: f32, side: f32, foot: u8| {
            let (x, z) = place(along, side);
            out(FootFall { x, z, forward: f, foot });
        };
        let s = gait.straddle;
        if gait.legs == 2 {
            if self.next.is_multiple_of(2) {
                fall(0.0, s, 0);
            } else {
                fall(0.0, -s, 1);
            }
        } else if self.next.is_multiple_of(2) {
            fall(gait.reach, s, 0);
            fall(-gait.reach, -s, 3);
        } else {
            fall(gait.reach, -s, 1);
            fall(-gait.reach, s, 2);
        }
        self.next = self.next.wrapping_add(1);
    }
}

#[cfg(test)]
#[path = "tracks_tests.rs"]
mod tests;
