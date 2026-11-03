//! The world closed east to west, as the server and the client see it.
//!
//! A planet's world (`worldgen::Scale::Planet`) is a lap: block x and block
//! x plus the circumference are the same block. The generator closes its own
//! fields round the lap (`worldgen::planet`); this is what everyone else needs
//! to know about it -- one number and the range positions are kept in.
//!
//! ## Who keeps which x
//!
//! **The server keeps every x in one range** (`Wrap::wrap`): a player, an
//! animal, an item, a chest, a fire, a mark. Anything that arrives from a
//! client is taken into it at the door (`protocol::ClientMessage::wrap_into`),
//! and anything that moves is taken back into it after it moves. That is what
//! makes a chest one chest: every table the server keeps by block position --
//! and there are dozens -- is keyed by the one x a block has.
//!
//! **The client keeps its own player's x as it walked it**, a lap east of the
//! range if that is where its feet took it, and lives in an unbroken plane
//! round itself: every position the server sends is moved to the copy nearest
//! the player before anything reads it (`protocol::ServerMessage::unwrap_near`).
//! The mesher, the physics, the camera, the particles, the sounds and the
//! interpolation of every entity then never see a jump of a lap, because there
//! is none in the numbers they are handed.
//!
//! Rejected: **the client keeping its x in the range too, and stepping it back
//! a lap at the seam.** Every client-side buffer that holds a position -- the
//! chunks by their key, the meshes by their origin, the interpolation of every
//! other player and animal, the particles, the sound sources, the last
//! transform sent -- would have to be stepped back with it in the same frame,
//! and any one forgotten is a jump of forty million blocks drawn for a frame.
//! Moving the numbers at the one door they come in by is a function; moving
//! every buffer is a hunt.
//!
//! Rejected too: **the server relabelling what it sends for each client.**
//! Broadcasts are serialised once for every recipient (`PlayerRegistry::
//! broadcast`), and a message that has to be rewritten per client is a message
//! that has to be serialised per client.
//!
//! ## What does not need it
//!
//! A plane: every world but a planet's is `Wrap::PLANE`, whose every method
//! is the identity, so no older world moves a block.
//!
//! ## Rings: a lap for every chunk row
//!
//! A planet is a cylinder (`Wrap::round`): every row is the equator's
//! length, so there is as much ground round the seventieth parallel as round
//! the equator. A globe (`Wrap::rings`, `docs/world/sphere_plan.md`, option
//! (a)) closes **each chunk row round its own parallel**: `ring(row)` blocks,
//! the equator's length times the cosine of the row's latitude, rounded to a
//! chunk and never under `P_MIN`. Up stays up, a block stays a block and
//! grid north stays grid north; what changes is that a block x and the same
//! x plus a lap are one block only if the lap is *that row's*. So every
//! question this type answers names the row it is asked in (`Row`), and on a
//! plane or a cylinder the row is read by nothing.
//!
//! **Why a `Row` and not a bare z.** Every method here already takes an x,
//! and most of them a second x to be near; a third plain number is a slot a
//! z, a y or the other x could be passed into without the compiler noticing
//! -- and on a cylinder, where the row is never read, without a test
//! noticing either, until the first globe drew a chest in the wrong ring.
//! `Row::of` (a position's z), `Row::of_block` (a block's) and `Row::chunk`
//! (a chunk's) say at the call which z it was.
//!
//! **The lengths are arithmetic, not `cos`** (`ring_blocks`): a Windows
//! server and an Android client must agree on a ring to the block, or a
//! chunk the server keeps in one place is asked for by the client in
//! another. The platform's `cos` is the C library's and is allowed to differ
//! in the last bit between them; a sum of products in IEEE doubles is not,
//! and Rust never fuses a multiply and an add on its own.

/// The east-west closure of a world: its circumference and where its x range
/// begins, or nothing for a plane -- and for a globe, which rings its rows
/// are.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wrap {
    /// The circumference in blocks, as a float for positions. The
    /// equator's on a globe; every row's on a cylinder.
    lap: Option<f64>,
    /// The circumference in blocks.
    blocks: i32,
    /// The west end of the range every x is kept in: the date line in the
    /// world's own coordinates (`WorldGen::wrap_world_x`).
    west: i32,
    /// On a globe, the block z of the equator: each row is then a ring of
    /// its own parallel's length (`ring`). `None` on a plane and a cylinder,
    /// whose every row is `blocks` round.
    equator: Option<i32>,
    /// On a globe laid by `rings_about_home`, the world x of the landing
    /// meridian: every row's range is then centred on it (`west`), and
    /// `west` above is not read.
    home: Option<i32>,
    /// On a globe laid by `rings_from_cuts`, where every row's range
    /// begins: the generator's cut of that row (`Cuts`). Read before `home`.
    cuts: Option<Cuts>,
}

/// **Where each row of a globe is cut, as the range it is kept in**: the
/// west end of every chunk row's range from `first`, pole to pole, in the
/// world's own x. Made once a world by its generator (`WorldGen::wrap`),
/// from the seam, and kept for the process, so a `Wrap` stays `Copy`.
#[derive(Clone, Copy)]
pub struct Cuts {
    /// The chunk row of `west[0]`; rows past either end read the end's.
    pub first: i32,
    /// Each row's west end, on a chunk edge.
    pub west: &'static [i32],
}

impl PartialEq for Cuts {
    fn eq(&self, other: &Self) -> bool {
        self.first == other.first && (std::ptr::eq(self.west, other.west) || self.west == other.west)
    }
}

impl std::fmt::Debug for Cuts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Cuts {{ first: {}, rows: {} }}", self.first, self.west.len())
    }
}

/// The chunk row a question is asked in: which ring the x lies on. See the
/// module note for why it is a type and not a bare z.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Row(pub i32);

impl Row {
    /// The row a position's z lies in. Either float: a position is an `f64`
    /// where it is kept and an `f32` where it has been measured.
    pub fn of(z: impl Into<f64>) -> Row {
        Row::of_block(z.into().floor() as i32)
    }

    /// The row a block's z lies in.
    pub fn of_block(z: i32) -> Row {
        Row(z.div_euclid(crate::CHUNK_SIZE_Z as i32))
    }

    /// A chunk's row: its z.
    pub fn chunk(cz: i32) -> Row {
        Row(cz)
    }
}

/// The least ring a globe draws, in blocks: no row is shorter, however near
/// a pole it lies.
///
/// **Why there is a floor at all.** A parallel's true length goes to nothing
/// at the pole, and a ring shorter than the view is a ring a player sees
/// round: the same column twice in one picture, and their own back across
/// the ice. Four thousand and ninety-six is more than twice the widest view
/// the server allows, side to side (a test beside the server's clamp says
/// so), and on a Small planet it is reached 652 blocks short of the pole,
/// which leaves a tube of ice there rather than a point.
///
/// Rejected: **letting the rings run down to a chunk at the pole.** A row a
/// few chunks round holds a chunk the client draws on both sides of the
/// player while the server keeps one copy of it: an edit seen twice, a
/// light that disagrees with itself, an animal standing next to itself.
pub const P_MIN: i32 = 4_096;

/// The Taylor series of the cosine, `(-1)^k / (2k)!` for k from nought to
/// eleven, each the double nearest the true value: what `ring_blocks`
/// evaluates by Horner's rule in the square of the angle. Twelve terms put
/// the series' own error at the pole, the worst place, near 1e-19 -- a
/// thousand times under the last bit of the answer -- so it is the cosine
/// for every purpose here, and the same number on every machine.
///
/// Rejected: **a shorter minimax polynomial.** Faster by a few multiplies in
/// a function called once a row, and its coefficients would be numbers
/// nobody can check by eye; these are one over a factorial.
const COS_SERIES: [f64; 12] = [
    1.0,
    -0.5,
    0.041666666666666664,
    -0.001388888888888889,
    2.48015873015873e-05,
    -2.755731922398589e-07,
    2.08767569878681e-09,
    -1.1470745597729725e-11,
    4.779477332387385e-14,
    -1.5619206968586225e-16,
    4.110317623312165e-19,
    -8.896791392450574e-22,
];

/// The cosine of a quarter turn times `t`, for `t` in nought to one, in
/// nothing but IEEE multiplies and adds (see `COS_SERIES`).
fn cos_quarter(t: f64) -> f64 {
    let angle = t * std::f64::consts::FRAC_PI_2;
    let square = angle * angle;
    COS_SERIES.iter().rev().fold(0.0, |sum, term| sum * square + term)
}

/// How many blocks round a globe whose equator is `circumference` the ring
/// of a chunk row is, its middle `from_equator` blocks north or south of
/// the equator: the parallel's length, rounded to a whole chunk, never
/// under `P_MIN` and never over the equator.
///
/// **The parallel through the row's middle**, so a row is as long as the
/// ground it covers is on average, and the rows north and south of the
/// equator pair up exactly.
pub fn ring_blocks(circumference: i32, from_equator: f64) -> i32 {
    let size = crate::CHUNK_SIZE_X as i32;
    let least = P_MIN.min(circumference);
    // A meridian is half the lap, so the pole is a quarter of it away.
    let t = from_equator.abs() / (f64::from(circumference) / 4.0);
    if t >= 1.0 {
        return least;
    }
    let parallel = f64::from(circumference) * cos_quarter(t);
    let chunks = (parallel / f64::from(size)).round() as i32;
    (chunks * size).clamp(least, circumference)
}

/// The parallel `from_equator` blocks north or south of the equator **as it
/// is, not rounded to a chunk**: `ring_blocks` before its rounding, in the
/// same arithmetic, between the same floor and ceiling. What a globe's
/// generator measures longitude by (`WorldGen::parallel_of`).
///
/// **Why a second length beside the ring.** The ring is where a row closes,
/// and it has to be whole chunks; but it is one number for sixteen rows of
/// blocks and then jumps by a chunk or more (77 blocks at 50 degrees on
/// Small). A column read at `x / ring` was so many laps round, and at `x`
/// blocks from home the row beside it read its whole country
/// `x · Δring / ring` further over: a coast 16.7 km east of home stepped 32
/// blocks sideways at every chunk row, and half a ring out it would step
/// seventy. Read at `x / parallel`, the shift between two rows of blocks is
/// half a lap times the parallel's change over one block -- three blocks at
/// most, everywhere -- a lean, which is what the projection is. The two
/// lengths differ by at most half a chunk plus half a chunk row's change
/// of the parallel, and that difference is met at the generator's cut,
/// under the sea.
///
/// Rejected: **rounding the ring to a block instead of a chunk.** Then the
/// rows would be smooth and every chunk on the cut would be split, which is
/// what `Wrap::round`'s note says a cut through a chunk does to the server.
pub fn parallel_blocks(circumference: i32, from_equator: f64) -> f64 {
    let least = f64::from(P_MIN.min(circumference));
    let t = from_equator.abs() / (f64::from(circumference) / 4.0);
    if t >= 1.0 {
        return least;
    }
    (f64::from(circumference) * cos_quarter(t)).clamp(least, f64::from(circumference))
}

impl Default for Wrap {
    fn default() -> Self {
        Wrap::PLANE
    }
}

impl Wrap {
    /// A world that does not close: every method answers its input.
    pub const PLANE: Wrap = Wrap { lap: None, blocks: 0, west: 0, equator: None, home: None, cuts: None };

    /// A world closed round `circumference` blocks, whose range runs from
    /// `west` -- moved west to the nearest chunk edge -- to one short of a lap
    /// east of it.
    ///
    /// **The range begins on a chunk edge**, whatever `west` was asked for.
    /// The date line is bookkeeping and can sit anywhere, but a line through
    /// the middle of a chunk makes that chunk two: the server keeps the
    /// blocks east of the line a lap west, in another chunk, while the chunk
    /// it sends whole still names them where they were. A block set a stride
    /// over the line then went to a chunk the client was never sent, and the
    /// walk-over scenario waited for it in vain. Fifteen blocks either way
    /// moves nothing on the ground; the generator's own origin is untouched.
    pub fn round(circumference: i32, west: i32) -> Wrap {
        let size = crate::CHUNK_SIZE_X as i32;
        debug_assert!(circumference > 0 && circumference % size == 0);
        Wrap { lap: Some(f64::from(circumference)), blocks: circumference, west: west.div_euclid(size) * size, equator: None, home: None, cuts: None }
    }

    /// A globe: `round`, with every chunk row closed round its own parallel
    /// (`ring`) rather than the equator's `circumference`. `equator` is the
    /// block z where the latitude is nought.
    ///
    /// Nothing builds one yet (`docs/world/sphere_plan.md`: step 1 ships the
    /// rings unused). The generator has to read its fields on the sphere and
    /// lay its seam under the sea before a world can stand on one: on land,
    /// the rows either side of the date line meet a different number of
    /// blocks round, and the ground there does not line up.
    pub fn rings(circumference: i32, west: i32, equator: i32) -> Wrap {
        Wrap { equator: Some(equator), ..Wrap::round(circumference, west) }
    }

    /// A globe whose every row keeps its x in the ring **centred on
    /// `home`**, the landing meridian in the world's own coordinates: from
    /// half the row's ring west of it, on a chunk edge, to one short of half
    /// a ring east. What a world's generator builds (`WorldGen::wrap`).
    ///
    /// **Why not one meridian for every row** (`rings`): a row's ring is
    /// its parallel, so a range that begins at one x for every row ends at
    /// that x plus the row's own ring -- at sixty degrees half the
    /// equator's lap -- and a landing half a lap from the line, where every
    /// cylinder put it, then fell *outside* its own row's range. The server
    /// kept home a ring west of where the generator laid it, and the copy
    /// of the chunk the generator drew there was the far side of the ring's
    /// local fields. Centred, home is in the middle of every row's range.
    ///
    /// **This is bookkeeping, not the cut.** Where the generator's local
    /// fields meet themselves round a ring is the seam, under the sea
    /// (`WorldGen::seam`), and it is a path rather than a meridian. The
    /// range here only says which copy of a block the server keys it by;
    /// a block is the same block at either end of it. Keeping the two apart
    /// is what lets the seam move with the sea without moving a single
    /// chest in anybody's save.
    pub fn rings_about_home(circumference: i32, home: i32, equator: i32) -> Wrap {
        Wrap { home: Some(home), ..Wrap::rings(circumference, home, equator) }
    }

    /// **A globe whose every row is kept from its own cut**: the range of a
    /// row begins at the generator's cut of it (`cuts`) and runs its ring
    /// east. What a world's generator builds once it knows its seam
    /// (`WorldGen::wrap`).
    ///
    /// **Why the range is the cut, and not centred on home**
    /// (`rings_about_home`, which this replaces for a world): a column
    /// between the cut and the end of a centred range was drawn from the
    /// copy a ring away from where the server kept it, and the ring is a
    /// different number in every chunk row -- a coast there stepped 77
    /// blocks at every chunk row (`docs/world/sphere_plan.md`, step 5b).
    /// Kept from the cut, the column the server names is the column the
    /// generator draws, in every row. The cut is under open sea, so home
    /// and every coast are inside every row's range, and the line where a
    /// position's number jumps by a ring is the seam a player rows over.
    pub fn rings_from_cuts(circumference: i32, home: i32, equator: i32, cuts: Cuts) -> Wrap {
        Wrap { cuts: Some(cuts), ..Wrap::rings_about_home(circumference, home, equator) }
    }

    /// The same globe with its rows centred on home: what `rings_from_cuts`
    /// is before it knows its cuts. For the ring of a row, which does not
    /// depend on where the row's range begins.
    pub fn without_cuts(self) -> Wrap {
        Wrap { cuts: None, ..self }
    }

    /// The west end of the range every x in `row` is kept in: the date
    /// line, in the world's own coordinates. Nought on a plane, which has
    /// none.
    ///
    /// **One meridian for every row** on a cylinder and a globe laid by
    /// `rings`; on a globe laid by `rings_about_home`, half the row's ring
    /// west of home, so it moves from row to row.
    pub fn west(self, row: Row) -> i32 {
        if let Some(cuts) = self.cuts {
            if let Some(last) = cuts.west.len().checked_sub(1) {
                let at = (i64::from(row.0) - i64::from(cuts.first)).clamp(0, last as i64) as usize;
                return cuts.west[at];
            }
        }
        match self.home {
            Some(home) => {
                let size = crate::CHUNK_SIZE_X as i32;
                (home - self.row_lap(row).1 / 2).div_euclid(size) * size
            }
            None => self.west,
        }
    }

    /// Whether the world closes at all.
    pub fn is_planet(self) -> bool {
        self.lap.is_some()
    }

    /// **The block z of a globe's two poles**, north (the lesser) then
    /// south: a quarter of the equator's lap either side of it, where the
    /// polar tube ends. `None` off a globe, whose z runs on to the border
    /// it always had. What the anticheat stops a body at.
    pub fn poles(self) -> Option<(f64, f64)> {
        let equator = f64::from(self.equator?);
        let quarter = f64::from(self.blocks) / 4.0;
        Some((equator - quarter, equator + quarter))
    }

    /// Whether the rows are rings of their own parallels (`rings`).
    pub fn is_globe(self) -> bool {
        self.equator.is_some()
    }

    /// The equator's length in blocks, or `None` for a plane; every row's on
    /// a cylinder. What the planet *is* -- a size to show, a radius for the
    /// horizon's curve. How far round a row closes is `ring`.
    pub fn circumference(self) -> Option<i32> {
        self.lap.map(|_| self.blocks)
    }

    /// How many blocks round `row` closes, or `None` for a plane: the
    /// circumference on a cylinder, the row's parallel on a globe.
    pub fn ring(self, row: Row) -> Option<i32> {
        self.lap.map(|_| self.row_lap(row).1)
    }

    /// The lap of `row`, as a float and in blocks. **On a cylinder exactly
    /// the two numbers it always kept**, not worked out again: every method
    /// below goes through here, and a cylinder's world must wrap to the bit
    /// as it did before rows had rings
    /// (`a_plane_and_a_cylinder_wrap_exactly_as_they_did`).
    fn row_lap(self, row: Row) -> (f64, i32) {
        let lap = self.lap.unwrap_or(0.0);
        match self.equator {
            None => (lap, self.blocks),
            Some(equator) => {
                let size = crate::CHUNK_SIZE_Z as i64;
                let middle = i64::from(row.0) * size + size / 2 - i64::from(equator);
                let blocks = ring_blocks(self.blocks, middle as f64);
                (f64::from(blocks), blocks)
            }
        }
    }

    /// A position's x taken into the range of its row.
    pub fn wrap(self, x: f64, row: Row) -> f64 {
        match self.lap {
            Some(_) => {
                let (lap, _) = self.row_lap(row);
                let west = f64::from(self.west(row));
                (x - west).rem_euclid(lap) + west
            }
            None => x,
        }
    }

    /// A block column's x taken into the range of its row. In `i64` on the
    /// way, so a column a few laps out is not an overflow.
    pub fn wrap_block(self, x: i32, row: Row) -> i32 {
        match self.lap {
            Some(_) => {
                let (_, blocks) = self.row_lap(row);
                let west = i64::from(self.west(row));
                ((i64::from(x) - west).rem_euclid(i64::from(blocks)) + west) as i32
            }
            None => x,
        }
    }

    /// A chunk's x taken into the range of its row.
    pub fn wrap_chunk(self, cx: i32, row: Row) -> i32 {
        match self.lap {
            Some(_) => {
                let size = crate::CHUNK_SIZE_X as i32;
                let (_, blocks) = self.row_lap(row);
                let (west, round) = (i64::from(self.west(row).div_euclid(size)), i64::from(blocks / size));
                ((i64::from(cx) - west).rem_euclid(round) + west) as i32
            }
            None => cx,
        }
    }

    /// The copy of `x` nearest `to`: `x` plus whole laps of its own row.
    /// What the client does to every x the server sends it, with its own
    /// player's x for `to`.
    ///
    /// **The row is the position's, not the player's.** On a globe a thing
    /// a ring further north moves by *its* ring: the copies of a chest stand
    /// a ring of the chest's row apart, and moving it by the player's ring
    /// would put it where it has no copy at all.
    pub fn near(self, x: f64, row: Row, to: f64) -> f64 {
        match self.lap {
            Some(_) => {
                let (lap, _) = self.row_lap(row);
                x + ((to - x) / lap).round() * lap
            }
            None => x,
        }
    }

    /// `near` for a block column.
    pub fn near_block(self, x: i32, row: Row, to: i32) -> i32 {
        match self.lap {
            Some(_) => {
                let lap = i64::from(self.row_lap(row).1);
                let (x, to) = (i64::from(x), i64::from(to));
                let laps = (to - x + lap / 2).div_euclid(lap);
                (x + laps * lap) as i32
            }
            None => x,
        }
    }

    /// `near` for a chunk's x.
    pub fn near_chunk(self, cx: i32, row: Row, to: i32) -> i32 {
        match self.lap {
            Some(_) => {
                let round = i64::from(self.row_lap(row).1 / crate::CHUNK_SIZE_X as i32);
                let (cx, to) = (i64::from(cx), i64::from(to));
                let laps = (to - cx + round / 2).div_euclid(round);
                (cx + laps * round) as i32
            }
            None => cx,
        }
    }

    /// How far east `to` is of `from`, the short way round `row` -- `to`'s
    /// row: what a distance between two kept positions is measured with.
    /// Between minus and plus half a lap on a planet.
    pub fn east_of(self, from: f64, to: f64, row: Row) -> f64 {
        self.near(to, row, from) - from
    }

    /// **How far east `to` is of `from`, each kept in its own row**: the
    /// distance between two positions the server keeps, from a mover's last
    /// place to its next, or from a player to what they reach for.
    ///
    /// `east_of` moves `to` by `to`'s ring and leaves `from` as it is kept.
    /// On a globe that is wrong by the difference of the two rings when they
    /// sit at opposite ends of their ranges: a body walked east past the end
    /// of a short ring is kept a ring west, and a step north from there into
    /// a longer ring is still inside *that* range and kept where it was
    /// walked -- `east_of` measured the step as the two rings' difference,
    /// forty-eight blocks at a chunk row in the temperate latitudes, and the
    /// anticheat billed it as a teleport. So each end is also tried a ring
    /// of its own row either way, and the nearest pair is the distance, as
    /// the client measures its own (`kept_east_of` on the client's side).
    /// Exactly `east_of` on a plane and a cylinder, where every ring is one.
    pub fn kept_east_of(self, from: f64, from_row: Row, to: f64, row: Row) -> f64 {
        let direct = self.east_of(from, to, row);
        if self.equator.is_none() {
            return direct;
        }
        let (ring, _) = self.row_lap(from_row);
        [from - ring, from + ring].into_iter().map(|from| self.east_of(from, to, row)).fold(direct, |best, d| if d.abs() < best.abs() { d } else { best })
    }

    /// A whole position moved to the copy nearest another: x through `near`
    /// in the position's own row, y and z as they are.
    ///
    /// **On a globe, the nearest of the pairs** (`kept_east_of`'s reason):
    /// `to` is tried a ring of its own row either way too, and `p` is put
    /// as far from `to` as the nearest pair is apart. Exactly `near` on a
    /// plane and a cylinder.
    pub fn beside(self, p: (f64, f64, f64), to: (f64, f64, f64)) -> (f64, f64, f64) {
        let east = self.kept_east_of(to.0, Row::of(to.2), p.0, Row::of(p.2));
        if self.equator.is_none() {
            return (self.near(p.0, Row::of(p.2), to.0), p.1, p.2);
        }
        (to.0 + east, p.1, p.2)
    }

    /// `list`, and beside it a copy a lap over of everything in it within
    /// `reach` of either end of its row's range: what a system that
    /// measures every one of its things against every player is handed
    /// instead of the players. `at` reads a thing's x and its row.
    ///
    /// **Why copies and not a short-way-round distance at every site.** The
    /// animals alone measure a player from fifty places -- to flee, to
    /// follow, to smell, to forget -- each a plain subtraction of two kept
    /// positions. A horse that trotted over the date line under its rider was
    /// a lap from him by every one of them, and was forgotten as a wild
    /// animal nobody was near, rider and all. With a copy of every player
    /// near the line a lap over, the nearest copy is beside the animal
    /// whichever end it is at, and the fifty subtractions are right as
    /// written -- and so is the fifty-first, which nobody will remember to
    /// write the short way. Borrowed, with no copy made, on a plane and
    /// whenever nobody is near the line.
    pub fn with_copies_over_the_line<'a, T: Clone>(
        self,
        list: &'a [T],
        reach: f64,
        at: impl Fn(&T) -> (f64, Row),
        moved: impl Fn(&T, f64) -> T,
    ) -> std::borrow::Cow<'a, [T]> {
        if self.lap.is_none() {
            return std::borrow::Cow::Borrowed(list);
        }
        // A thing's x, and the two ends and the lap of the range of its row.
        let ends = |item: &T| {
            let (x, row) = at(item);
            let (lap, _) = self.row_lap(row);
            let west = f64::from(self.west(row));
            (x, west, west + lap, lap)
        };
        let near_line = |item: &T| {
            let (x, west, east, _) = ends(item);
            x < west + reach || x > east - reach
        };
        if !list.iter().any(near_line) {
            return std::borrow::Cow::Borrowed(list);
        }
        let mut all = list.to_vec();
        for item in list.iter().filter(|item| near_line(item)) {
            let (x, west, _, lap) = ends(item);
            all.push(moved(item, if x < west + reach { x + lap } else { x - lap }));
        }
        std::borrow::Cow::Owned(all)
    }

    /// **How many chunks east `b` is of `a`, each kept in its own row**:
    /// `kept_east_of` for chunks, and for its reason. A player kept at the
    /// east end of a short ring asks for the chunks round where they stand,
    /// numbered as the client walked them -- past that end, in the longer
    /// rows south. Moved only by `b`'s ring, the chunk a row south came out
    /// the two rings' difference away, which at eighty degrees on Small is
    /// six chunks a row: three rows off, the chunks a teleport landed among
    /// were out of view to the anticheat, refused, and the world round the
    /// player never arrived. `a` is tried a ring of its own row either way.
    pub fn kept_chunk_east_of(self, a: crate::ChunkPos, b: crate::ChunkPos) -> i32 {
        // In i64 and saturated: `b` may be a forged request at the end of
        // the numbers, and this is what the anticheat measures it with.
        let east = |from: i32| (i64::from(self.near_chunk(b.x, Row::chunk(b.z), from)) - i64::from(from)).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
        let direct = east(a.x);
        if self.equator.is_none() {
            return direct;
        }
        let round = self.row_lap(Row::chunk(a.z)).1 / crate::CHUNK_SIZE_X as i32;
        [a.x.saturating_sub(round), a.x.saturating_add(round)]
            .into_iter()
            .map(east)
            .fold(direct, |best, d| if d.unsigned_abs() < best.unsigned_abs() { d } else { best })
    }

    /// The Chebyshev distance between two chunks, the short way round:
    /// `kept_chunk_east_of` east-west.
    pub fn chunk_distance(self, a: crate::ChunkPos, b: crate::ChunkPos) -> i32 {
        let dz = (i64::from(b.z) - i64::from(a.z)).unsigned_abs();
        u64::from(self.kept_chunk_east_of(a, b).unsigned_abs()).max(dz).min(i32::MAX as u64) as i32
    }
}

#[cfg(test)]
#[path = "wrap_tests.rs"]
mod tests;
