//! The land a player has actually seen, from above.
//!
//! ## Two halves, and only one of them is here
//!
//! A map (`types::BLOCK_MAP`) shows the land a player has **walked**,
//! and drawing that takes two things that live in different places:
//!
//! * **which ground the player is allowed to have looked at** -- the
//!   server's, kept in their profile and sent here as a set of cells
//!   (`primitive_shared::trail`). It grows only while a map is in the
//!   pack, it survives a new computer, and a client cannot hand itself
//!   the world by editing a file.
//! * **what that ground looks like** -- this file's, surveyed off the
//!   chunks the server streamed anyway. The alternative was to send the
//!   picture too: a second copy of the world on the wire, as colours, for
//!   a page nobody has open.
//!
//! What is drawn is the intersection. That is why a map fills in as a
//! circle around the path rather than as a square of view distance --
//! and why a better computer no longer draws a bigger map, which is what
//! this used to do and what made the whole thing a machine setting.
//!
//! ## What "seen" means, on this side of it
//!
//! A chunk the server streamed to this client. That is not the same as a
//! column the player looked at -- a chunk behind a hill arrives with the
//! ones in front of it -- and it is the right answer anyway: a survey
//! that waited for the camera to sweep every column would be a map with
//! a stripe of holes down every valley the player walked along without
//! turning their head. The trail is what stops that generosity reaching
//! the paper.
//!
//! ## What is kept
//!
//! Two bytes a column and nothing else: what the top of it is made of,
//! reduced to one of nine grounds (`Ground`), and how high that top is.
//! The height is what makes a hill read as a hill -- see
//! the slope hatching in `map_sketch` -- and the ground is what makes a lake read as a
//! lake. A whole chunk is 512 bytes, so ten thousand of them, which is a
//! long way walked in every direction, is five megabytes on disk.
//!
//! **Not the chunks.** Keeping the blocks would be a second copy of the
//! world, on the client, forever; and a map drawn from them would pay for
//! a column scan on every frame it was open.
//!
//! ## When it is built, and what that costs
//!
//! A chunk is surveyed after it is integrated, from a queue drained in
//! [`ExploredMap::catch_up`] under a time budget of its own -- the same
//! shape as every other streaming phase (see `streaming_budget` in
//! `lib.rs`), because an unbudgeted phase is a phase that surveys forty
//! chunks in the frame a world opens. Surveying one is a walk down each
//! of its 256 columns from the chunk's skyline to the first thing a bird
//! would land on; `a_survey_is_cheap_enough_to_run_during_streaming`
//! measures it.
//!
//! An edit re-queues its chunk rather than patching one column, because
//! the chunk is already in hand and a second code path for "this column
//! changed" is a second place for the answer to differ.
//!
//! ## Why the picture is still personal in multiplayer
//!
//! Each client keeps its survey filed under the server's address, the
//! world's seed and the player's name. The alternative -- the server
//! sending everyone the union of what anybody has explored -- was
//! rejected: it turns the question "where is my friend's base" into
//! something the game answers for you. What you know of the land is what
//! you walked; what somebody else walked, they can tell you about.
//!
//! ## Marks
//!
//! A cairn piled or a blaze cut goes on the map of the player who put it
//! there, **if they were carrying a map at the time** -- the server's
//! rule, written in `trail`, and the same rule the ground itself follows.
//! The marks arrive with the trail and are never invented here.
//!
//! What this side *does* notice is a mark that is no longer there: the
//! survey of a chunk checks the cells of any marks in it, and a cell that
//! is neither a cairn nor a blaze any more is reported to the server
//! (`ExploredMap::take_lost_marks`), which rubs it off the profile. The
//! client is the one that notices because the client is the one holding
//! the chunk; the worst a lying one can do with it is rub out its own
//! player's mark.
//!
//! **Found at the marks' own cells only**, rather than by a scan of the
//! whole chunk for heaps of stones. A scan of 65 thousand cells a chunk
//! would be the survey's cost thirty times over, for cairns built in
//! caves -- which are not landmarks anybody sees from a hill.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use primitive_shared::blocks::{definition, Matter, Shape};
use primitive_shared::packed::PackedChunk;
use primitive_shared::types::{
    block_kind, is_air, BlockId, ChunkPos, BLOCK_ASH, BLOCK_BASALT, BLOCK_BOUGH, BLOCK_CLAY,
    BLOCK_COBBLESTONE, BLOCK_DIRT, BLOCK_FARMLAND, BLOCK_GRANITE, BLOCK_GRASS, BLOCK_GRAVEL,
    BLOCK_BLAZE, BLOCK_CAIRN, BLOCK_ICE, BLOCK_LIMESTONE, BLOCK_PEAT, BLOCK_SAND, BLOCK_SANDSTONE,
    BLOCK_SANDY_SOIL, BLOCK_SNOW, BLOCK_STONE, BLOCK_TWIG, CHUNK_SIZE_X, CHUNK_SIZE_Y,
    CHUNK_SIZE_Z,
};

use primitive_shared::trail::{Mark, Trail};
use primitive_shared::wrap::Row;

use crate::logic::chunk_manager::ChunkManager;

/// Columns along one side of a chunk.
const SIDE: usize = CHUNK_SIZE_X;
const COLUMNS: usize = CHUNK_SIZE_X * CHUNK_SIZE_Z;

/// What the top of a column is, as far as a map cares.
///
/// Nine and no more, because a map is read at a glance: a legend with a
/// colour per block would be a legend, and nobody would read it. The
/// question a player brings to a map is "water, open ground, trees, or
/// rock" -- and "is that somebody's house".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Ground {
    /// Never streamed. Drawn as nothing at all.
    Unseen = 0,
    Water = 1,
    Sand = 2,
    Grass = 3,
    /// A canopy: leaves, or the trunk where there are none.
    Forest = 4,
    Snow = 5,
    /// Bare stone, scree, ore.
    Rock = 6,
    /// Earth with nothing on it: soil, a field, peat, clay.
    Soil = 7,
    /// Anything a person put there.
    Built = 8,
}

impl Ground {
    fn from_byte(byte: u8) -> Ground {
        match byte {
            1 => Ground::Water,
            2 => Ground::Sand,
            3 => Ground::Grass,
            4 => Ground::Forest,
            5 => Ground::Snow,
            6 => Ground::Rock,
            7 => Ground::Soil,
            8 => Ground::Built,
            // Including a byte from a file this build did not write:
            // nothing is a better guess than something.
            _ => Ground::Unseen,
        }
    }

    /// What a block looks like from above, or `None` for something a bird
    /// would see straight through: air, a tuft of grass, a pebble, a torch.
    ///
    /// **By shape and matter first, by name last.** The first two are the
    /// block table's own words for what a block is, so a block added next
    /// month is already classified correctly; the name is the fallback for
    /// telling a canopy from a wall, where the table has no word, and it
    /// is what keeps a new kind of leaf from being drawn as a house.
    pub fn of(block: BlockId) -> Option<Ground> {
        let kind = block_kind(block);
        // A cairn or a blaze is seen through to the ground it stands on:
        // both are marks on the map (see "Marks" above), not patches of
        // building. Without this a line of blazed trees would read as a
        // row of huts.
        if is_air(kind) || matches!(kind, BLOCK_CAIRN | BLOCK_BLAZE) {
            return None;
        }
        let def = definition(kind);
        // A plant standing in the sea is still the sea from above.
        if def.matter == Matter::Liquid {
            return Some(Ground::Water);
        }
        if def.shape != Shape::Cube {
            return None;
        }
        Some(match kind {
            BLOCK_SNOW | BLOCK_ICE | primitive_shared::types::BLOCK_ICE_SHEET => Ground::Snow,
            BLOCK_SAND | BLOCK_SANDSTONE | BLOCK_SANDY_SOIL => Ground::Sand,
            BLOCK_GRASS => Ground::Grass,
            BLOCK_DIRT | BLOCK_FARMLAND | BLOCK_PEAT | BLOCK_CLAY | BLOCK_ASH => Ground::Soil,
            BLOCK_STONE | BLOCK_GRANITE | BLOCK_BASALT | BLOCK_LIMESTONE | BLOCK_GRAVEL
            | BLOCK_COBBLESTONE => Ground::Rock,
            BLOCK_TWIG | BLOCK_BOUGH => Ground::Forest,
            // ...and every other bark's pieces, which are ids of their own.
            _ if primitive_shared::types::is_branch(block) => Ground::Forest,
            // ...and a fir's needles, which are a fir's leaves.
            _ if def.name.contains("leaves") || def.name.ends_with("needles") || def.name.ends_with("log") => {
                Ground::Forest
            }
            _ if def.name.ends_with("ore") => Ground::Rock,
            // ...and the ground's rocks, rubble and soils, as what they stand
            // in for (`ground::as_common`): granite gravel is rock on a map,
            // chernozem is soil, a new rock is stone.
            _ if kind >= 512 && primitive_shared::ground::as_common(kind) != kind => {
                return Self::of(primitive_shared::ground::as_common(kind));
            }
            _ if primitive_shared::ground::rock_of(kind).is_some() || primitive_shared::ground::is_soil(kind) => {
                Ground::Soil
            }
            _ => Ground::Built,
        })
    }

    // What a ground is washed with on the paper is `map_sketch::wash`'s
    // to say, beside the strokes it is drawn with.
}

/// **A column's height as the map keeps it: one byte for a world 384 tall.**
/// Every block up to [`BYTE_EXACT_BELOW`], and a step for every three above
/// it, so the top of the world is 255.
///
/// It was the height itself while the world was 256 tall, and the comment
/// beside it said a taller world would wrap its mountains into valleys --
/// clamped, it would have flattened every summit over 255 into a table. A
/// second byte a column was the other way, and it is a megabyte and a half
/// more in a map file a long walk makes five megabytes of, for the
/// difference between a slope read to a block and to three where nobody
/// lives. The shading reads the heights back through [`byte_height`], so a
/// slope up there is as bright as it is steep.
pub fn height_byte(y: i32) -> u8 {
    let y = y.clamp(0, CHUNK_SIZE_Y as i32 - 1);
    if y < BYTE_EXACT_BELOW {
        y as u8
    } else {
        (BYTE_EXACT_BELOW + (y - BYTE_EXACT_BELOW) / 3).min(255) as u8
    }
}

/// The height a map byte stands for: the inverse of [`height_byte`], to
/// the middle of the three blocks a byte above the line covers.
pub fn byte_height(byte: u8) -> f32 {
    let byte = i32::from(byte);
    if byte < BYTE_EXACT_BELOW {
        byte as f32
    } else {
        (BYTE_EXACT_BELOW + (byte - BYTE_EXACT_BELOW) * 3) as f32 + 1.0
    }
}

/// Where the map stops keeping a height to the block. See [`height_byte`].
const BYTE_EXACT_BELOW: i32 = 192;

const _: () = assert!(BYTE_EXACT_BELOW + (CHUNK_SIZE_Y as i32 - 1 - BYTE_EXACT_BELOW) / 3 <= 255);

/// One chunk, seen from above.
#[derive(Clone, PartialEq, Eq)]
pub struct Tile {
    ground: [u8; COLUMNS],
    height: [u8; COLUMNS],
}

impl Tile {
    fn blank() -> Self {
        Self {
            ground: [0; COLUMNS],
            height: [0; COLUMNS],
        }
    }

    /// A tile with one ground everywhere, at one height. For tests and for
    /// the pictures `ui::snapshot` draws.
    #[cfg(test)]
    pub fn uniform(ground: Ground, height: u8) -> Self {
        Self {
            ground: [ground as u8; COLUMNS],
            height: [height; COLUMNS],
        }
    }

    /// Sets one column. For tests and pictures.
    #[cfg(test)]
    pub fn set(&mut self, lx: usize, lz: usize, ground: Ground, height: u8) {
        self.ground[lz * SIDE + lx] = ground as u8;
        self.height[lz * SIDE + lx] = height;
    }

    fn at(&self, lx: usize, lz: usize) -> (Ground, u8) {
        let index = lz * SIDE + lx;
        (Ground::from_byte(self.ground[index]), self.height[index])
    }
}

/// Looks down on a chunk.
///
/// From the chunk's skyline downward, so the two thirds of every chunk
/// that is sky costs one call rather than a hundred and fifty reads a
/// column. A column with nothing a bird would land on -- a void, a
/// shaft to the floor of the world -- is left `Unseen`, which is what it
/// looks like from above.
pub fn survey(chunk: &PackedChunk) -> Tile {
    let mut tile = Tile::blank();
    let skyline = chunk.skyline();
    for lz in 0..SIDE {
        for lx in 0..SIDE {
            for y in (0..skyline).rev() {
                let block = chunk.get(lx, y as usize, lz);
                if let Some(ground) = Ground::of(block) {
                    let index = lz * SIDE + lx;
                    tile.ground[index] = ground as u8;
                    tile.height[index] = height_byte(y);
                    break;
                }
            }
        }
    }
    tile
}

/// Where a player can find their way back to, as the server last said.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Landmarks {
    pub spawn: Option<(i32, i32, i32)>,
    /// Oldest first. See `MAX_BAGS` on the server.
    pub bags: Vec<(i32, i32, i32)>,
}

/// Everything seen, and what is still waiting to be looked at.
#[derive(Default)]
pub struct ExploredMap {
    tiles: HashMap<ChunkPos, Box<Tile>>,
    queue: VecDeque<ChunkPos>,
    queued: HashSet<ChunkPos>,
    /// Bumped whenever a tile changes, which is what an open map screen
    /// rebuilds on -- see `Journal::ui_key`.
    revision: u64,
    unsaved: bool,
    path: Option<PathBuf>,
    /// Where the player has walked with a map on them, and what they
    /// marked, **as the server last said**. Nothing here ever adds to it;
    /// see the two halves at the top of this file.
    trail: Trail,
    /// Marks whose cells this client has since looked at and found empty,
    /// waiting to be told to the server. Drained by
    /// [`ExploredMap::take_lost_marks`].
    lost: Vec<(i32, i32, i32)>,
    /// How the world closes east to west (`primitive_shared::wrap`).
    ///
    /// **The map is kept in the server's range, not the player's**: a tile
    /// is filed under the chunk the server names, and a column is looked
    /// up by the column the server names, so the country a player walked
    /// round the planet to is the country they started from -- one sheet
    /// that closes, and not a second copy of the world drawn a lap east of
    /// the first. The trail and the marks come from the server in that
    /// range already; what the client sees arrives a lap on, and is taken
    /// back into it here. A plane until `set_wrap` says otherwise.
    wrap: primitive_shared::wrap::Wrap,
    /// What has changed since the drawing last asked, as rectangles of
    /// blocks in the server's range: a tile filed, the cells of a trail
    /// that arrived. Drained by [`ExploredMap::take_changes`]; see
    /// `ui::map_sketch` for what a tile does with one.
    changes: Vec<(i32, i32, i32, i32)>,
    /// The way this player went with a map on them, a point every few
    /// blocks, as their own client watched them go -- the dotted line on
    /// the paper. [`WALK_BREAK`] where the pen lifts.
    ///
    /// **The client's, not the server's**, and kept beside the map rather
    /// than in it. The server's trail is the cells within sight of the
    /// walk, which is what may be *drawn*; it is not the line walked, and
    /// asking the server to keep a position every few blocks for every
    /// player for ever would be asking it to keep something only one
    /// picture uses. A client that lies about it lies to its own paper.
    walk: Vec<(i32, i32)>,
    walk_unsaved: bool,
}

/// Where the walk is broken: a death, a bed far away, a teleport.
pub const WALK_BREAK: (i32, i32) = (i32::MIN, i32::MIN);
/// A change that touches everything: a whole trail arrived.
pub const EVERYWHERE: (i32, i32, i32, i32) = (i32::MIN, i32::MIN, i32::MAX, i32::MAX);
/// How far apart the walk's points are, in blocks.
const WALK_STEP: i32 = 4;
/// A step longer than this is not a step: the pen lifts.
const WALK_JUMP: i32 = 48;

/// How far east the kept block `to` is of the kept block `from`, the short
/// way: each is in its own row's range, and the answer is how far apart the
/// two are underfoot.
///
/// **On a globe, both copies of both**, because two rows are two rings: near
/// the range's edge, half a ring from home, a block kept at the east end of
/// one row and its neighbour kept at the east end of the next are both a
/// ring ahead of where the player stands -- but two different rings ahead,
/// so `Wrap::near_block` of the one beside the other was off by the
/// rings' difference, seventy blocks at forty-five degrees, and the walk's
/// pen lifted at every row a player crossed out there (the gap that showed
/// on the first globe map). Taking each a ring either way and keeping the
/// nearest pair is the frame the player walked in. On a cylinder every
/// row is one ring and `near_block` is that already, as it always was.
fn kept_east_of(wrap: primitive_shared::wrap::Wrap, from: (i32, i32), to: (i32, i32)) -> i32 {
    if !wrap.is_globe() {
        return wrap.near_block(to.0, Row::of_block(to.1), from.0) - from.0;
    }
    let ring = |z: i32| i64::from(wrap.ring(Row::of_block(z)).unwrap_or(0));
    let (ring_from, ring_to) = (ring(from.1), ring(to.1));
    let mut best = i64::from(to.0) - i64::from(from.0);
    for a in [-1, 0, 1] {
        for b in [-1, 0, 1] {
            let d = (i64::from(to.0) + a * ring_to) - (i64::from(from.0) + b * ring_from);
            if d.abs() < best.abs() {
                best = d;
            }
        }
    }
    best as i32
}
/// How many points the walk keeps before it forgets its oldest: a
/// hundred and sixty kilometres of walking, and a megabyte on disk.
const WALK_POINTS: usize = 200_000;
/// How many changes are kept before they are given up as "everything":
/// a map that stays shut while the player walks for an hour would
/// otherwise keep every chunk of it in a list.
const CHANGES_KEPT: usize = 4096;

/// The first four bytes of a map file.
const MAGIC: &[u8; 4] = b"PMAP";
/// Bumped on any change to what follows the magic.
///
/// **2 added marks after the tiles, and 3 took them away again**: the
/// marks are the server's now (`primitive_shared::trail`), and a second
/// copy of them beside the picture would be a copy that disagrees with
/// the profile the moment a player logs in from anywhere else. Formats 1
/// and 2 are still read -- 2's marks are skipped -- because a player's
/// survey is the one thing on the client that took hours to make, and a
/// new build that blanked it would be a new build that cost them the walk.
///
/// **4 is the same layout with the heights as [`height_byte`] writes them**,
/// for the world grown to 384. A 1..3 file's heights are the heights
/// themselves, all under 256, and are put through it as they are read.
const FORMAT: u32 = 4;
/// One tile on disk: its position, then the two arrays.
const RECORD: usize = 8 + COLUMNS * 2;

impl ExploredMap {
    #[cfg(test)]
    pub fn new() -> Self {
        Self::default()
    }

    /// The map kept at `path`, or a blank one filed there.
    ///
    /// **A file that will not read is a blank map, not an error.** The map
    /// is a convenience built from what the server sends, and a player
    /// who is told their world will not open because a picture of it is
    /// damaged has been handed the wrong priority. It is rebuilt as they
    /// walk.
    pub fn open(path: PathBuf) -> Self {
        let tiles = match std::fs::read(&path) {
            Ok(bytes) => Self::from_bytes(&bytes).unwrap_or_else(|| {
                eprintln!("[map] {} is not a map this build can read; starting a blank one", path.display());
                HashMap::new()
            }),
            Err(_) => HashMap::new(),
        };
        let walk = std::fs::read(walk_path(&path)).ok().and_then(|bytes| walk_from_bytes(&bytes)).unwrap_or_default();
        Self {
            revision: tiles.len() as u64,
            tiles,
            walk,
            path: Some(path),
            changes: vec![EVERYWHERE],
            ..Self::default()
        }
    }

    /// The marks this player has written down, and their names -- empty
    /// for one they did not name.
    pub fn marks(&self) -> &[Mark] {
        self.trail.marks()
    }

    /// The name of the mark at a cell, if there is a mark there.
    pub fn mark_name(&self, at: (i32, i32, i32)) -> Option<&str> {
        self.trail.marks().iter().find(|mark| mark.at == at).map(|mark| mark.name.as_str())
    }

    /// The server said where this player has been. `whole` replaces what
    /// is held; otherwise it is added to it. See `ServerMessage::Trail`.
    pub fn trail_arrived(&mut self, cells: Vec<(i32, i32)>, marks: Vec<Mark>, whole: bool) {
        if whole {
            self.trail = Trail::default();
            self.lost.clear();
            self.changed(EVERYWHERE);
        } else {
            let cell = primitive_shared::trail::CELL;
            for &(cx, cz) in &cells {
                self.changed((cx * cell, cz * cell, (cx + 1) * cell, (cz + 1) * cell));
            }
        }
        self.trail.absorb(cells);
        self.trail.absorb_marks(marks);
        // The picture does not change, but what of it may be drawn does --
        // and an open map is rebuilt off this number, so a trail that
        // arrived while the page was up has to bump it or the page stays
        // the size it was when it opened.
        self.revision = self.revision.wrapping_add(1);
    }

    /// Everything the server has said about where this player has walked,
    /// for the tests and for the screen's "you have been nowhere" line.
    pub fn trail(&self) -> &Trail {
        &self.trail
    }

    /// **For tests, for the pictures `ui::snapshot` draws, and for
    /// `PRIMITIVE_MAP_WALKED`**: says the server told this player they
    /// walked every column of every chunk surveyed so far, and wrote
    /// `marks` down. The hook is how a bench measures a map with land on
    /// it in a world nobody carried a map across -- the page costs what its
    /// tiles cost, and blank paper costs nothing.
    ///
    /// Its own call rather than a `Trail` built by hand at every call
    /// site, because "which cells does a chunk cover" is arithmetic that
    /// would then live in eight places and be wrong in one of them.
    pub fn pretend_walked(&mut self, marks: Vec<Mark>) {
        let per_chunk = CHUNK_SIZE_X as i32 / primitive_shared::trail::CELL;
        let cells: Vec<(i32, i32)> = self
            .tiles
            .keys()
            .flat_map(|pos| {
                (0..per_chunk).flat_map(move |dz| {
                    (0..per_chunk).map(move |dx| (pos.x * per_chunk + dx, pos.z * per_chunk + dz))
                })
            })
            .collect();
        self.trail_arrived(cells, marks, false);
    }

    /// Marks this client has found gone, for the caller to tell the
    /// server about. Drained, so one lost cairn is reported once.
    pub fn take_lost_marks(&mut self) -> Vec<(i32, i32, i32)> {
        std::mem::take(&mut self.lost)
    }

    /// Rubs out every mark in `pos` whose cell `standing` says is no
    /// longer a cairn or a blaze, and remembers to tell the server.
    ///
    /// **Both, and in that order.** The map stops drawing the mark on this
    /// frame, because the player is standing in front of the heap that is
    /// not there and a mark that waited for a round trip would read as a
    /// map that lies; the server is told so that the *next* session agrees,
    /// since the profile is where marks actually live.
    fn forget_fallen(&mut self, pos: ChunkPos, standing: impl Fn((i32, i32, i32)) -> bool) {
        let gone: Vec<(i32, i32, i32)> = self
            .trail
            .marks()
            .iter()
            .map(|mark| mark.at)
            .filter(|&at| ChunkPos::from_global(at.0, at.2).0 == pos && !standing(at))
            .collect();
        for at in gone {
            self.trail.forget_mark(at);
            self.lost.push(at);
            self.revision = self.revision.wrapping_add(1);
        }
    }

    /// How many chunks have been seen.
    pub fn surveyed(&self) -> usize {
        self.tiles.len()
    }

    /// How many are waiting to be looked at.
    #[cfg(test)]
    pub fn pending(&self) -> usize {
        self.queue.len()
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// How this world closes east to west. See the field.
    pub fn set_wrap(&mut self, wrap: primitive_shared::wrap::Wrap) {
        self.wrap = wrap;
    }

    pub fn wrap(&self) -> primitive_shared::wrap::Wrap {
        self.wrap
    }

    /// A chunk arrived and is worth looking at. In the player's own frame:
    /// it is looked up in the chunk manager by the key it arrived under, and
    /// taken into the server's range only when its tile is filed.
    pub fn note_chunk(&mut self, pos: ChunkPos) {
        if self.queued.insert(pos) {
            self.queue.push_back(pos);
        }
    }

    /// Something changed at a column.
    pub fn note_edit(&mut self, gx: i32, gz: i32) {
        self.note_chunk(ChunkPos::from_global(gx, gz).0);
    }

    /// Surveys what is waiting, until `budget` is spent. Answers how many
    /// chunks were surveyed.
    ///
    /// A chunk that is no longer loaded when its turn comes is dropped
    /// from the queue rather than kept: it was seen, and if it is seen
    /// again it will be queued again.
    pub fn catch_up(&mut self, chunks: &ChunkManager, budget: Duration) -> usize {
        let started = Instant::now();
        let mut surveyed = 0;
        while let Some(pos) = self.queue.pop_front() {
            self.queued.remove(&pos);
            if let Some(chunk) = chunks.get(pos) {
                // The marks already known here are asked about at their
                // own cells: a cairn that is no longer on top of its
                // column -- roofed over, buried in snow -- is still a
                // cairn, and its name is still the player's. One that is
                // not there at all is reported and rubbed off.
                let filed = ChunkPos::new(self.wrap.wrap_chunk(pos.x, Row::chunk(pos.z)), pos.z);
                self.forget_fallen(filed, |(x, y, z)| {
                    let (_, lx, lz) = ChunkPos::from_global(x, z);
                    (0..CHUNK_SIZE_Y as i32).contains(&y)
                        && matches!(block_kind(chunk.get(lx, y as usize, lz)), BLOCK_CAIRN | BLOCK_BLAZE)
                });
                self.insert(filed, survey(chunk));
                surveyed += 1;
            }
            if started.elapsed() >= budget {
                break;
            }
        }
        surveyed
    }

    /// Files a tile. A tile identical to the one already there changes
    /// nothing, so a chunk streamed again on the way back past it does not
    /// rebuild an open map or dirty the file.
    pub fn insert(&mut self, pos: ChunkPos, tile: Tile) {
        let pos = ChunkPos::new(self.wrap.wrap_chunk(pos.x, Row::chunk(pos.z)), pos.z);
        if self.tiles.get(&pos).is_some_and(|old| **old == tile) {
            return;
        }
        self.tiles.insert(pos, Box::new(tile));
        self.revision = self.revision.wrapping_add(1);
        self.unsaved = true;
        let (x, z) = (pos.x * SIDE as i32, pos.z * SIDE as i32);
        self.changed((x, z, x + SIDE as i32, z + SIDE as i32));
    }

    fn changed(&mut self, rect: (i32, i32, i32, i32)) {
        if self.changes.first() == Some(&EVERYWHERE) {
            return;
        }
        if rect == EVERYWHERE || self.changes.len() >= CHANGES_KEPT {
            self.changes = vec![EVERYWHERE];
        } else {
            self.changes.push(rect);
        }
    }

    /// Everything that changed since the last call: rectangles of blocks
    /// in the server's range, `[x0, x1)` by `[z0, z1)`, or [`EVERYWHERE`].
    pub fn take_changes(&mut self) -> Vec<(i32, i32, i32, i32)> {
        std::mem::take(&mut self.changes)
    }

    /// The ground on a grid: `w` by `h` columns, `stride` blocks apart,
    /// the first at `(x0, z0)` in the player's frame. Row by row, north
    /// first. Exactly what [`ExploredMap::at`] answers for each, asked
    /// the way a grid can be asked: the chunk and the trail's cell looked
    /// up once for the run of columns they cover rather than once a column.
    pub fn sample(&self, x0: i32, z0: i32, stride: i32, w: usize, h: usize) -> Vec<Option<(Ground, u8)>> {
        let mut out = Vec::with_capacity(w * h);
        let mut known_cells: HashMap<(i32, i32), bool> = HashMap::new();
        for j in 0..h {
            let gz = z0 + j as i32 * stride;
            let mut chunk: Option<(ChunkPos, Option<&Tile>)> = None;
            let mut cell: Option<((i32, i32), bool)> = None;
            for i in 0..w {
                let gx = self.wrap.wrap_block(x0 + i as i32 * stride, Row::of_block(gz));
                let here = primitive_shared::trail::cell_of(gx, gz);
                let known = match cell {
                    Some((c, k)) if c == here => k,
                    _ => {
                        let k = *known_cells.entry(here).or_insert_with(|| self.trail.knows(gx, gz));
                        cell = Some((here, k));
                        k
                    }
                };
                if !known {
                    out.push(None);
                    continue;
                }
                let (pos, lx, lz) = ChunkPos::from_global(gx, gz);
                let tile = match chunk {
                    Some((p, t)) if p == pos => t,
                    _ => {
                        let t = self.tiles.get(&pos).map(|b| &**b);
                        chunk = Some((pos, t));
                        t
                    }
                };
                out.push(tile.and_then(|t| {
                    let (ground, height) = t.at(lx, lz);
                    (ground != Ground::Unseen).then_some((ground, height))
                }));
            }
        }
        out
    }

    /// Has the player walked anywhere in the blocks `[x0, x1)` by
    /// `[z0, z1)`, in the player's frame? A column of the trail's cells a
    /// lookup, which is what lets the map pass over a square nobody walked
    /// without drawing it.
    pub fn walked_any(&self, x0: i32, z0: i32, x1: i32, z1: i32) -> bool {
        // **Every chunk row of the band in its own ring.** On a cylinder
        // every row is one ring, and the band is asked as one: a column of
        // trail cells a lookup, as it always was. On a globe each row closes
        // round its own parallel, so the same x of the player's frame is
        // another column of the server's range in each row; the band is
        // asked a chunk row at a time. A trail cell (eight blocks) never
        // straddles two rows (sixteen), so a row's cells are all of it.
        //
        // It used to wrap the whole band by the ring of its north edge,
        // which on a globe put every row under the first one's column: near
        // the range's edge, half a ring from home, a tile a player had
        // walked could be asked at a column a ring away and left blank --
        // or one nobody walked drawn as walked, which `draw_tile` then
        // samples to nothing.
        if !self.wrap.is_globe() {
            return self.walked_any_in_one_ring(x0, z0, x1, z1, Row::of_block(z0));
        }
        let rows = CHUNK_SIZE_Z as i32;
        let mut z = z0;
        while z < z1 {
            let row = Row::of_block(z);
            let end = ((row.0 + 1) * rows).min(z1);
            if self.walked_any_in_one_ring(x0, z, x1, end, row) {
                return true;
            }
            z = end;
        }
        false
    }

    /// `walked_any` for a band whose every block z lies in rows of one ring
    /// (`row`'s): one wrap a column of trail cells.
    fn walked_any_in_one_ring(&self, x0: i32, z0: i32, x1: i32, z1: i32, row: Row) -> bool {
        let cell = primitive_shared::trail::CELL;
        let (cz0, cz1) = (z0.div_euclid(cell), (z1 - 1).div_euclid(cell));
        let mut x = x0.div_euclid(cell) * cell;
        while x < x1 {
            let cx = self.wrap.wrap_block(x, row).div_euclid(cell);
            if self.trail.knows_any_in_column(cx, cz0, cz1) {
                return true;
            }
            x += cell;
        }
        false
    }

    /// The player is at `(x, z)`, in their own frame, with a map on them.
    /// A point is added once they are [`WALK_STEP`] blocks from the last
    /// one, and only where the server has said they have been -- the line
    /// is drawn inside the trail like everything else on the paper. A
    /// step longer than [`WALK_JUMP`] lifts the pen first.
    pub fn walked_to(&mut self, x: i32, z: i32) {
        let x = self.wrap.wrap_block(x, Row::of_block(z));
        if !self.trail.knows(x, z) {
            return;
        }
        if let Some(&last) = self.walk.last().filter(|&&p| p != WALK_BREAK) {
            let dx = kept_east_of(self.wrap, last, (x, z));
            let d = dx.abs().max((z - last.1).abs());
            if d < WALK_STEP {
                return;
            }
            if d > WALK_JUMP {
                self.walk.push(WALK_BREAK);
            }
        }
        self.walk.push((x, z));
        if self.walk.len() > WALK_POINTS {
            self.walk.drain(..self.walk.len() - WALK_POINTS);
        }
        self.walk_unsaved = true;
        self.revision = self.revision.wrapping_add(1);
    }

    /// The walk, oldest first, in the server's range. See the field.
    pub fn walk(&self) -> &[(i32, i32)] {
        &self.walk
    }

    /// What the top of a column is and how high, if this player has been
    /// to it **and** this client has surveyed it.
    ///
    /// The trail comes first and it is the one that decides: a column
    /// nobody walked to is off the paper however many times its chunk was
    /// streamed. See the two halves at the top of this file.
    ///
    /// The drawing asks [`ExploredMap::sample`], which answers this for a
    /// whole grid at once; this is the one column, for the tests that hold
    /// the two to each other.
    #[cfg(test)]
    pub fn at(&self, gx: i32, gz: i32) -> Option<(Ground, u8)> {
        let gx = self.wrap.wrap_block(gx, Row::of_block(gz));
        if !self.trail.knows(gx, gz) {
            return None;
        }
        let (pos, lx, lz) = ChunkPos::from_global(gx, gz);
        let (ground, height) = self.tiles.get(&pos)?.at(lx, lz);
        (ground != Ground::Unseen).then_some((ground, height))
    }

    /// Writes the map where it was opened from, if anything changed.
    ///
    /// A temporary and a rename, like every other save in this game, so a
    /// crash half way through cannot leave half a file where the map was.
    pub fn save(&mut self) -> std::io::Result<bool> {
        let Some(path) = self.path.clone() else {
            return Ok(false);
        };
        if !self.unsaved && !self.walk_unsaved {
            return Ok(false);
        }
        if let Some(dir) = path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir)?;
        }
        if self.unsaved {
            let tmp = path.with_extension("map.tmp");
            std::fs::write(&tmp, self.to_bytes())?;
            std::fs::rename(&tmp, &path)?;
            self.unsaved = false;
        }
        if self.walk_unsaved {
            let walk = walk_path(&path);
            let tmp = walk.with_extension("walk.tmp");
            std::fs::write(&tmp, walk_to_bytes(&self.walk))?;
            std::fs::rename(&tmp, &walk)?;
            self.walk_unsaved = false;
        }
        Ok(true)
    }

    /// The file's bytes.
    ///
    /// Written by hand rather than through bincode, and little-endian by
    /// hand: it is five megabytes of two fixed-size arrays, the layout is
    /// the whole format, and a serialiser that one day writes lengths
    /// differently would turn every player's map into noise.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut positions: Vec<&ChunkPos> = self.tiles.keys().collect();
        // Stable bytes for the same map, so two saves of one walk compare
        // equal.
        positions.sort_by_key(|pos| (pos.x, pos.z));
        let mut bytes = Vec::with_capacity(12 + positions.len() * RECORD);
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(&FORMAT.to_le_bytes());
        bytes.extend_from_slice(&(positions.len() as u32).to_le_bytes());
        for pos in positions {
            let tile = &self.tiles[pos];
            bytes.extend_from_slice(&pos.x.to_le_bytes());
            bytes.extend_from_slice(&pos.z.to_le_bytes());
            bytes.extend_from_slice(&tile.ground);
            bytes.extend_from_slice(&tile.height);
        }
        // ...and nothing after the tiles: what this file is for is the
        // picture. See `FORMAT` for where the marks went.
        bytes
    }

    /// Reads a file's bytes back, or `None` if they are not a map.
    ///
    /// A count that disagrees with the length is refused outright rather
    /// than read as far as it goes: a truncated file is a file whose last
    /// tile would be half somebody's lake and half zeros.
    fn from_bytes(bytes: &[u8]) -> Option<HashMap<ChunkPos, Box<Tile>>> {
        if bytes.len() < 12 || &bytes[..4] != MAGIC {
            return None;
        }
        let word = |at: usize| -> Option<[u8; 4]> { bytes.get(at..at + 4)?.try_into().ok() };
        let format = u32::from_le_bytes(word(4)?);
        if !(1..=FORMAT).contains(&format) {
            return None;
        }
        let count = u32::from_le_bytes(word(8)?) as usize;
        let tiles_end = 12 + count.checked_mul(RECORD)?;
        // Formats 1 and 3 are the tiles and nothing else, to the byte; a
        // 2 has its marks after them, and they are read past rather than
        // read: they are the server's now, and it will say.
        if (format != 2 && bytes.len() != tiles_end) || bytes.len() < tiles_end {
            return None;
        }
        let mut tiles = HashMap::with_capacity(count);
        for record in bytes[12..tiles_end].chunks_exact(RECORD) {
            let x = i32::from_le_bytes(record[0..4].try_into().ok()?);
            let z = i32::from_le_bytes(record[4..8].try_into().ok()?);
            let mut tile = Tile::blank();
            tile.ground.copy_from_slice(&record[8..8 + COLUMNS]);
            tile.height.copy_from_slice(&record[8 + COLUMNS..]);
            if format < 4 {
                for height in tile.height.iter_mut() {
                    *height = height_byte(i32::from(*height));
                }
            }
            tiles.insert(ChunkPos::new(x, z), Box::new(tile));
        }
        Some(tiles)
    }
}

/// Where the walk is kept: beside the map, in a file of its own.
///
/// **Not a fifth format of the map file.** A build from before the walk
/// reads a map with something after its tiles as no map at all, and
/// would start a blank one over a player's whole survey the first time
/// they went back to it; a file it has never heard of, it leaves alone.
fn walk_path(map: &Path) -> PathBuf {
    map.with_extension("walk")
}

const WALK_MAGIC: &[u8; 4] = b"PWLK";

/// The walk's bytes: the magic, a count, and the points, little-endian.
fn walk_to_bytes(walk: &[(i32, i32)]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(8 + walk.len() * 8);
    bytes.extend_from_slice(WALK_MAGIC);
    bytes.extend_from_slice(&(walk.len() as u32).to_le_bytes());
    for &(x, z) in walk {
        bytes.extend_from_slice(&x.to_le_bytes());
        bytes.extend_from_slice(&z.to_le_bytes());
    }
    bytes
}

/// A walk file read back, or `None` if it is not one -- refused whole if
/// its length and its count disagree, as the map file is.
fn walk_from_bytes(bytes: &[u8]) -> Option<Vec<(i32, i32)>> {
    if bytes.len() < 8 || &bytes[..4] != WALK_MAGIC {
        return None;
    }
    let count = u32::from_le_bytes(bytes[4..8].try_into().ok()?) as usize;
    if bytes.len() != 8 + count.checked_mul(8)? {
        return None;
    }
    bytes[8..]
        .chunks_exact(8)
        .map(|p| Some((i32::from_le_bytes(p[0..4].try_into().ok()?), i32::from_le_bytes(p[4..8].try_into().ok()?))))
        .collect()
}

/// Where a singleplayer world keeps its map: beside the world, so
/// deleting the world deletes the map and copying it copies the map.
pub fn cache_for_world(directory: &Path) -> PathBuf {
    directory.join("explored.map")
}

/// Where the map of a world on somebody else's server is kept.
///
/// Filed by address, seed **and** name: a server that is reset with a new
/// seed is a new world with an old address, and two people sharing one
/// computer have walked two different maps. Everything that is not a
/// letter, a digit or a dash becomes an underscore, because an address is
/// `host:port` and a colon is not a thing a Windows file name may hold.
pub fn cache_for_server(address: &str, seed: u32, username: &str) -> PathBuf {
    let tidy = |text: &str| -> String {
        text.chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' { c.to_ascii_lowercase() } else { '_' })
            .collect()
    };
    PathBuf::from("maps").join(format!("{}-{seed}-{}.map", tidy(address), tidy(username)))
}

#[cfg(test)]
#[path = "map_tests.rs"]
mod tests;
