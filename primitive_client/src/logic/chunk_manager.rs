//! Этап 2: the client keeps only the chunks near the player, requests the
//! missing ones and drops the distant ones.
//!
//! Additions this pass:
//! - **Request retry.** The server now has bounded queues and *will* drop
//!   a chunk request under load. The old client asked for each chunk
//!   exactly once when it entered range, so a dropped request meant a
//!   permanent hole in the world you could fall through. Outstanding
//!   requests are now tracked with a timestamp and re-sent if the chunk
//!   hasn't arrived.
//! - **Neighbour access**, so the mesher can see across chunk boundaries
//!   for face culling and lighting.
//! - **A disc rather than a square.** See [`ChunkManager::inside`].
//!
//! Still purely local bookkeeping -- it doesn't talk to the network
//! itself; `main.rs` sends whatever `update()` hands back.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use crate::engine::mesh::{LID_OPEN, LID_SWING_SECONDS};
use primitive_shared::lighting::BlockSource;
use primitive_shared::packed::PackedChunk;
use primitive_shared::types::{is_collidable, BlockId, ChunkPos, BLOCK_AIR, CHUNK_SIZE_X, CHUNK_SIZE_Y, CHUNK_SIZE_Z};

/// Whether a cell holds a body that is drawn as a figure. Bones are not:
/// they stay in the chunk mesh (`player_model::build_fallen`).
fn is_body(id: BlockId) -> bool {
    primitive_shared::types::block_kind(id) == primitive_shared::types::BLOCK_CORPSE
}

/// **The hash of a chunk's position, for the map every block lookup goes
/// through.**
///
/// `block_at` is a hash of a `ChunkPos` and a read out of the chunk, and
/// the read is the cheap half: the standard map hashes with SipHash, a
/// keyed hash built to stand up to an adversary choosing the keys, which
/// on two `i32`s is most of the lookup. And the lookups are not few: the
/// sun's rays alone (`sun_fx::seen_through`) walk two thousand cells a
/// frame, the body's collision and the sound's ear walk more, all of it
/// on the main thread, all of it now in the frame the player waits for
/// (`GraphicsState::acquire` waits for the card before the frame starts,
/// so the CPU's part of a frame is no longer hidden behind the GPU's).
///
/// This is FxHash's step -- rotate, xor, multiply by a large odd number --
/// which is what rustc keys its own tables with. **Safe here because of
/// who chooses the keys**: the client's own chunk map holds what the
/// server sent, and a server that wanted to slow its own player down
/// would not need colliding keys to do it. The server's tables, keyed by
/// what strangers on a socket ask for, keep SipHash.
///
/// **And for the one walk long enough to want it, a cursor too**
/// (`BlockCursor`): a hasher makes every lookup cheaper, a cursor makes most
/// of a ray's lookups not happen. Measured on the sun's rays in the bench
/// world (`[cpu]`'s `sun`): 0.073-0.080 ms a frame on SipHash, 0.047 on
/// this, 0.031-0.042 through the cursor. A cursor alone was the other way
/// to write it, and wins nothing on a scattered read, of which the frame
/// makes thousands.
#[derive(Clone)]
pub struct ChunkHasher(u64, Option<std::collections::hash_map::DefaultHasher>);

impl Default for ChunkHasher {
    fn default() -> Self {
        static SIP: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        let sip = *SIP.get_or_init(|| std::env::var("PRIMITIVE_OPT_SIPHASH").is_ok_and(|v| v.trim() == "1"));
        ChunkHasher(0, sip.then(std::collections::hash_map::DefaultHasher::new))
    }
}

impl std::hash::Hasher for ChunkHasher {
    fn finish(&self) -> u64 {
        match &self.1 {
            Some(sip) => sip.finish(),
            None => self.0,
        }
    }

    fn write(&mut self, bytes: &[u8]) {
        if let Some(sip) = &mut self.1 {
            sip.write(bytes);
            return;
        }
        for &byte in bytes {
            self.add(u64::from(byte));
        }
    }

    // `#[derive(Hash)]` on `ChunkPos` writes its two coordinates as two
    // `i32`s: this is the whole of the work a lookup does.
    fn write_i32(&mut self, value: i32) {
        if let Some(sip) = &mut self.1 {
            sip.write_i32(value);
            return;
        }
        self.add(u64::from(value as u32));
    }
}

impl ChunkHasher {
    #[inline]
    fn add(&mut self, word: u64) {
        self.0 = (self.0.rotate_left(5) ^ word).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
    }
}

/// The map's hasher, built fresh (and empty) for every map.
pub type ChunkHash = std::hash::BuildHasherDefault<ChunkHasher>;

pub struct ChunkManager {
    /// Behind an `Arc` so a chunk can be handed to a worker thread
    /// without copying it.
    ///
    /// Lighting a chunk -- the expensive half of bringing it into the
    /// world -- runs off the main thread on its blocks. At the rate
    /// terrain streams, copying them for that was megabytes a second of
    /// pure memcpy. Sharing costs a reference count instead, and the one
    /// case where sharing is not free (an edit arriving while a worker
    /// still holds the chunk) is handled by `Arc::make_mut`, which copies
    /// exactly then and only then.
    ///
    /// **Packed, not flat.** A flat chunk became 131 KB when the world
    /// grew to 256 blocks, and two thirds of every one is sky: at render
    /// distance 24 that was 225 MB of block ids on the client alone. See
    /// `primitive_shared::packed` for the measurement and the form. The
    /// network thread packs a chunk before it ever reaches the frame (see
    /// `network::Incoming`), so nothing here pays for it.
    ///
    /// **Hashed by [`ChunkHasher`], not by the standard map's SipHash.**
    /// See there for what that is worth and why it is safe here.
    loaded: HashMap<ChunkPos, std::sync::Arc<PackedChunk>, ChunkHash>,
    /// Where the trees of each loaded chunk stand: the world column of every
    /// trunk's foot (`trunks_in`). What the mesher tells one tree's crown
    /// from its neighbour's by, so a wood turns tree by tree
    /// (`engine::year`). Found as a chunk arrives and again when a log in
    /// it changes, by a palette scan that dismisses a section without wood
    /// in a comparison.
    trunks: HashMap<ChunkPos, Vec<(i32, i32)>, ChunkHash>,
    /// Chunks that have arrived from the server but haven't been
    /// integrated yet (integration is budgeted -- see `integrate_chunks`
    /// in main.rs).
    ///
    /// They must count as satisfied here, otherwise the retry logic
    /// keeps asking for them while they sit in the queue, the server
    /// dutifully sends them again, and the backlog feeds itself. That
    /// bug turned a 169-chunk area into 800+ queued arrivals.
    arrived: HashSet<ChunkPos>,
    /// Chunks we've asked for and haven't received yet, with the time of
    /// the last request.
    pending: HashMap<ChunkPos, Instant>,
    render_distance: i32,
    /// What [`ChunkManager::loaded_radius_blocks`] answers, worked out
    /// whenever the radius changes rather than once a frame.
    loaded_radius: f32,
    retry_after: Duration,
    last_scan: Option<Instant>,
    last_player_chunk: Option<ChunkPos>,
    pub requests_sent: u64,
    pub retries_sent: u64,
    /// Every dead player's body lying in a loaded chunk, by cell.
    ///
    /// **Kept here because a body is drawn outside the chunk mesh**, with the
    /// figure's own skin and clothes on the actor pipeline
    /// (`player_model::append_lying`), and the frame needs to know where they
    /// are without walking the world for them. Found as a chunk comes in
    /// (`PackedChunk::cells_where`, a palette lookup per section) and kept
    /// true by every edit that lands here, so it is never a second opinion
    /// about what is in the world.
    bodies: std::collections::BTreeSet<(i32, i32, i32)>,
    /// **Where every carcass is**, kept as `bodies` is and for the aim's half of
    /// its reason: a carcass lies along its cell and out of it at the ends
    /// (`carcass::lie_box`), and the ray walks cells, so a click at a deer's
    /// head meets the cell the head lies over -- air -- and goes on into the
    /// grass. `carcass_figures` hands the aim the box of each.
    carcasses: std::collections::BTreeSet<(i32, i32, i32)>,
    /// What each body is wearing, as the server last said
    /// (`ServerMessage::BodyWorn`). **Its own map, not part of `bodies`**,
    /// because the two arrive in either order: chunk integration is budgeted
    /// and the message is not, so the clothes can be here a frame before the
    /// chunk they lie in.
    body_worn: HashMap<(i32, i32, i32), [BlockId; primitive_shared::equipment::POSITIONS]>,
    /// **Where each body's figure is drawn**, as a box round its vertices
    /// measured from the cell's corner, by cell -- what the right click and the swing aim at
    /// (`aimed_block_for`), set once a frame from the actor mesh's own
    /// arithmetic (`remote_players::body_figures`).
    ///
    /// A body is a figure two blocks long lying out of its cell at both
    /// ends (`corpse::lie_box`), and the ray walks cells: a click at the head
    /// meets the cell the head lies over, which holds air, and went past into
    /// the grass -- the body "could not be opened" ("мёртвого игрока нельзя
    /// открыть"). Kept
    /// here rather than handed to every aim as a second argument because
    /// the aim already reads the world from here, and a body's figure is
    /// as much a part of what is in front of the player as its cell is.
    body_figures: BodyFigures,
    /// What is in each pit kiln, as the server last said
    /// (`ServerMessage::PitPottery`): `body_worn`'s arrangement, for its
    /// reason -- the message and the chunk arrive in either order. Read by
    /// the mesher through `pit_pottery_in`.
    pit_pottery: HashMap<(i32, i32, i32), Vec<BlockId>>,
    /// **The water each chunk's cells hold beside their blocks**
    /// (`primitive_shared::held`), as the server last said
    /// (`ServerMessage::HeldWater`), by chunk. Forgotten when the chunk is
    /// sent again (`note_arrival`), since its own comes right behind it, and
    /// when it is let go. Read by the mesher through `held_in`.
    held: HashMap<ChunkPos, primitive_shared::held::HeldCells>,
    /// What lies in each cell a hand set something down in, as the server
    /// last said (`ServerMessage::SetDownItem`): `pit_pottery`'s arrangement,
    /// for its reason. Read by the frame, which draws each lying down
    /// (`entities::build_set_down_into`) -- not by the mesher, because the
    /// thing is an item model and the terrain pass cannot draw one.
    set_down: HashMap<(i32, i32, i32), BlockId>,
    /// Every chest whose lid is not lying shut: the ones somebody has open,
    /// and the ones still falling. Put here by `ServerMessage::ChestLid`,
    /// which is told to everybody who can see the chest and not only to
    /// whoever opened it, and read twice a frame -- by the frame, which
    /// swings the lid (`mesh::chest_lid_block`), and by the mesher, which
    /// leaves it out of the chunk while the frame has it (`lids_in`).
    lids: HashMap<(i32, i32, i32), Lid>,
    /// A lid changed hands between the mesh and the frame since the frame
    /// last asked. See `take_lid_handover`.
    lid_handover: bool,
    /// The version of each chunk whose mesh is on screen: what a felled
    /// tree's picture waits for before it lets go (`tree_fall::TreeFalls::step`).
    meshed: HashMap<ChunkPos, u64>,
    /// **Every mortar, and the pounding at each** (`logic::mortar`): found as
    /// a chunk comes in and kept true by every edit, as `bodies` is, because
    /// what is in a bowl and its pestle are drawn by the frame
    /// (`mesh::mortar_moving`) and the frame does not walk the world for
    /// them.
    pub mortars: crate::logic::mortar::Mortars,
    /// **Every spit, and the roast on each** (`logic::spit`), for the
    /// mortars' reason: the pole and the piece are the frame's to draw.
    pub spits: crate::logic::spit::Spits,
}

/// A chest lid on its way up, standing open, or on its way down.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lid {
    /// Where it is heading: open while anybody has the chest open.
    pub open: bool,
    /// How far it has turned, in radians, 0 shut.
    pub swing: f32,
    /// Whether the chunk mesh *on screen* leaves this lid out -- which is the
    /// one thing that decides whether the frame draws it. See
    /// [`ChunkManager::note_meshed_lids`].
    pub meshed_out: bool,
}

impl Lid {
    /// Whether the mesh being built now should leave the lid out: while it
    /// is open or still moving. A lid at rest shut belongs to the mesh.
    fn wants_out(&self) -> bool {
        self.open || self.swing > 0.0
    }
}

/// One dead player's body, as the frame draws it: where it lies and what it
/// has on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Body {
    pub cell: (i32, i32, i32),
    pub worn: [BlockId; primitive_shared::equipment::POSITIONS],
}

/// The box a body's figure is drawn in, measured from its cell's corner:
/// the least and the greatest corner. See `ChunkManager::body_figures`.
pub type FigureBox = ([f32; 3], [f32; 3]);

/// Every body's [`FigureBox`], by the body's cell.
pub type BodyFigures = HashMap<(i32, i32, i32), FigureBox>;

/// A column of cells at one (x, z), already resolved to its chunk.
///
/// Borrowed rather than copied: it is a pointer and two indices, and it
/// exists only so a caller reading several cells of one column pays for
/// finding the chunk once. See `ChunkManager::column`.
pub struct Column<'a> {
    chunk: &'a PackedChunk,
    lx: usize,
    lz: usize,
}

impl Column<'_> {
    /// The block at this height. Outside the world is air, which is what
    /// the single-cell lookup answers too -- there is nothing to stand
    /// on above the sky or below the bedrock.
    #[inline]
    pub fn block(&self, gy: i32) -> BlockId {
        if gy < 0 || gy >= CHUNK_SIZE_Y as i32 {
            return BLOCK_AIR;
        }
        self.chunk.get(self.lx, gy as usize, self.lz)
    }
}

/// **`block_at` for a walk**: the same answer, with the chunk the last
/// cell was in kept so the next cell in it is not looked up again.
///
/// `Column`'s move for a line that is not vertical. A ray toward the sun
/// (`sun_fx::seen_through`) crosses two hundred cells and a dozen chunks,
/// and asking the map for the chunk at every cell is asking it the same
/// question sixteen times running. A `Cell` rather than `&mut self` so it
/// can stand behind the `Fn` the walks are written against.
pub struct BlockCursor<'a> {
    chunks: &'a ChunkManager,
    last: std::cell::Cell<Option<(ChunkPos, Option<&'a PackedChunk>)>>,
}

impl<'a> BlockCursor<'a> {
    /// Exactly `ChunkManager::block_at`: air above and below the world,
    /// `None` in a chunk that is not loaded.
    #[inline]
    pub fn block_at(&self, gx: i32, gy: i32, gz: i32) -> Option<BlockId> {
        if gy < 0 || gy as usize >= CHUNK_SIZE_Y {
            return Some(BLOCK_AIR);
        }
        let (pos, lx, lz) = ChunkPos::from_global(gx, gz);
        let chunk = match self.last.get() {
            Some((at, kept)) if at == pos => kept,
            _ => {
                let found = self.chunks.loaded.get(&pos).map(|c| &**c);
                self.last.set(Some((pos, found)));
                found
            }
        };
        chunk.map(|c| c.get(lx, gy as usize, lz))
    }
}

/// The eight neighbours, in a fixed order.
pub const NEIGHBOUR_OFFSETS: [(i32, i32); 8] = [
    (-1, -1),
    (0, -1),
    (1, -1),
    (-1, 0),
    (1, 0),
    (-1, 1),
    (0, 1),
    (1, 1),
];

impl ChunkManager {
    pub fn new(render_distance: i32) -> Self {
        Self {
            loaded: HashMap::default(),
            trunks: HashMap::default(),
            arrived: HashSet::new(),
            pending: HashMap::new(),
            render_distance: render_distance.max(1),
            loaded_radius: Self::reach_of(render_distance.max(1)),
            retry_after: Duration::from_secs(3),
            last_scan: None,
            last_player_chunk: None,
            requests_sent: 0,
            retries_sent: 0,
            bodies: std::collections::BTreeSet::new(),
            carcasses: std::collections::BTreeSet::new(),
            body_worn: HashMap::new(),
            body_figures: HashMap::new(),
            pit_pottery: HashMap::new(),
            held: HashMap::new(),
            set_down: HashMap::new(),
            lids: HashMap::new(),
            lid_handover: false,
            meshed: HashMap::new(),
            mortars: crate::logic::mortar::Mortars::default(),
            spits: crate::logic::spit::Spits::default(),
        }
    }

    /// The mesh of `pos` built at `version` is the one on screen now.
    pub fn note_mesh_on_screen(&mut self, pos: ChunkPos, version: u64) {
        self.meshed.insert(pos, version);
    }

    /// The version of the chunk whose mesh is on screen, if one is.
    pub fn mesh_on_screen(&self, pos: ChunkPos) -> Option<u64> {
        self.meshed.get(&pos).copied()
    }

    /// What the server says about the chest at this cell: somebody has it
    /// open, or nobody has any more.
    ///
    /// **Returns whether the chunk has to be meshed again**, which is exactly
    /// when the lid changes hands. It leaves the chunk mesh the moment this
    /// hears of it and comes back when it has finished falling
    /// (`advance_lids`) -- never in between, however many players open and
    /// shut the same chest while it is up.
    pub fn note_chest_lid(&mut self, cell: (i32, i32, i32), open: bool) -> bool {
        match self.lids.get_mut(&cell) {
            Some(lid) => {
                // A lid at rest shut and on its way back into the mesh that
                // is opened again has to be taken out of the next one.
                let was = lid.wants_out();
                lid.open = open;
                lid.wants_out() != was
            }
            // A chest that is told it is shut and has no lid up is the
            // ordinary case of hearing twice: nothing to swing, nothing to
            // mesh.
            None if !open => false,
            None => {
                self.lids.insert(cell, Lid { open, swing: 0.0, meshed_out: false });
                true
            }
        }
    }

    /// **A chunk mesh has just gone on screen**, built leaving out the lids in
    /// `left_out` (`Neighbourhood::set_swung_lids`, carried back with the
    /// result). This is the moment the lid changes hands, and not the moment
    /// the mesh was asked for.
    ///
    /// **Why: "сундук мерцает при анимации".** The frame took the lid the
    /// moment the server said open, and handed it back the moment it came to
    /// rest -- and a chunk mesh lands frames after it is asked for. So on
    /// the way up the chunk still drew the lid shut *and* the frame drew it
    /// rising out of the same place, two lids fighting through each other for
    /// the first degrees of the swing; and on the way down there were frames
    /// with no lid at all, between the frame letting go and the mesh taking
    /// it. Now the frame draws a lid exactly while the mesh on screen does
    /// not: the swing waits at shut until the lidless mesh lands, and a lid
    /// come to rest is drawn by the frame, shut, until the mesh with it does.
    ///
    /// Whether anything changed hands is kept for the frame, which has to
    /// rebuild its moving geometry on that frame -- see `take_lid_handover`.
    pub fn note_meshed_lids(&mut self, pos: ChunkPos, left_out: &[(i32, i32, i32)]) {
        let (x0, z0) = (pos.x * CHUNK_SIZE_X as i32, pos.z * CHUNK_SIZE_Z as i32);
        let inside =
            |&(x, _, z): &(i32, i32, i32)| x >= x0 && x < x0 + CHUNK_SIZE_X as i32 && z >= z0 && z < z0 + CHUNK_SIZE_Z as i32;
        let mut changed = false;
        self.lids.retain(|cell, lid| {
            if !inside(cell) {
                return true;
            }
            let out = left_out.contains(cell);
            changed |= out != lid.meshed_out;
            lid.meshed_out = out;
            // Back in the mesh and nothing left to swing: the frame is done.
            out || lid.wants_out()
        });
        self.lid_handover |= changed;
    }

    /// Whether a lid changed hands since this was last asked, so the frame
    /// draws its side of the handover on the frame the mesh does -- the
    /// moving geometry otherwise waits for its own clock
    /// (`dynamic_rebuild_due`), and a lid left out of a mesh a frame before
    /// the frame drew it was the other half of the flicker.
    pub fn take_lid_handover(&mut self) -> bool {
        std::mem::take(&mut self.lid_handover)
    }

    /// Moves every lid `seconds` further along, and gives back the cells of
    /// the chests whose lids have just come to rest shut -- the chunks that
    /// have to be meshed again to take the lid back (`note_chest_lid`).
    ///
    /// **A rate and not a curve.** A lid that eased in and out would want the
    /// swing to know when it started, and the swing is told "open" and "shut"
    /// by a server that may say both within one frame; a constant rate has no
    /// state beyond the angle itself and cannot be caught halfway by a
    /// message. What it costs is the ease, on a piece of wood on an iron
    /// hinge, which is not a thing that eases.
    pub fn advance_lids(&mut self, seconds: f32) -> Vec<(i32, i32, i32)> {
        let step = seconds * LID_OPEN / LID_SWING_SECONDS;
        let mut rested = Vec::new();
        for (&cell, lid) in self.lids.iter_mut() {
            // Held shut until the mesh on screen has let go of it: a lid the
            // frame is not drawing does not move. See `note_meshed_lids`.
            if !lid.meshed_out {
                continue;
            }
            let was = lid.wants_out();
            lid.swing = if lid.open {
                (lid.swing + step).min(LID_OPEN)
            } else {
                (lid.swing - step).max(0.0)
            };
            if was && !lid.wants_out() {
                rested.push(cell);
            }
        }
        rested
    }

    /// Every chest lid the frame is drawing: its cell, the block there (which
    /// way the chest was put down, and what it is made of) and how far it has
    /// swung.
    ///
    /// **Only where the cell is still a chest**, for `set_down_items`' reason:
    /// the message and the chunk arrive in either order, and a lid swinging
    /// over the hole where somebody broke the chest is a lid in the air.
    pub fn open_lids(&self) -> impl Iterator<Item = ((i32, i32, i32), BlockId, f32)> + '_ {
        self.lids.iter().filter(|(_, lid)| lid.meshed_out).filter_map(|(&cell, lid)| {
            let block = self.block_at(cell.0, cell.1, cell.2)?;
            (primitive_shared::types::block_kind(block) == primitive_shared::types::BLOCK_CHEST)
                .then_some((cell, block, lid.swing))
        })
    }

    /// The cells in a chunk whose lid the frame is drawing, for the mesher
    /// (`Neighbourhood::set_swung_lids`). Nearly always empty, and then it
    /// allocates nothing.
    pub fn lids_in(&self, pos: ChunkPos) -> Vec<(i32, i32, i32)> {
        if self.lids.is_empty() {
            return Vec::new();
        }
        let (x0, z0) = (pos.x * CHUNK_SIZE_X as i32, pos.z * CHUNK_SIZE_Z as i32);
        self.lids
            .iter()
            .filter(|(_, lid)| lid.wants_out())
            .map(|(&cell, _)| cell)
            .filter(|&(x, _, z)| x >= x0 && x < x0 + CHUNK_SIZE_X as i32 && z >= z0 && z < z0 + CHUNK_SIZE_Z as i32)
            .collect()
    }

    /// What the server says lies in the set-down cell at `cell`; air for
    /// nothing.
    pub fn note_set_down(&mut self, cell: (i32, i32, i32), item: BlockId) {
        if item == BLOCK_AIR {
            self.set_down.remove(&cell);
        } else {
            self.set_down.insert(cell, item);
        }
    }

    /// Every thing set down in the loaded world, with its cell and the id of
    /// the cell (which way it was turned).
    ///
    /// **Only where the cell still says so.** The message and the chunk
    /// arrive in either order, and a thing heard about in a chunk not yet
    /// integrated -- or in a cell a prediction has just emptied -- is not
    /// drawn floating over whatever the grid holds there.
    pub fn set_down_items(&self) -> impl Iterator<Item = ((i32, i32, i32), BlockId, BlockId)> + '_ {
        self.set_down.iter().filter_map(|(&cell, &item)| {
            let block = self.block_at(cell.0, cell.1, cell.2)?;
            primitive_shared::types::is_set_down(block).then_some((cell, block, item))
        })
    }

    /// [`Self::set_down_items`] with where each one lies in its cell
    /// (`geometry::set_down_rest`): lowered onto a lip or a slab, moved onto
    /// a step's tread. What the frame draws them at, and the same answer the
    /// ray is given (`geometry::block_box_for_aim_near`), so a knife is aimed
    /// at where it is seen.
    pub fn set_down_laid(&self) -> impl Iterator<Item = ((i32, i32, i32), BlockId, BlockId, [f32; 3])> + '_ {
        self.set_down_items().map(|(cell, block, item)| {
            let near = |dx: i32, dy: i32, dz: i32| {
                self.block_at(cell.0 + dx, cell.1 - 1 + dy, cell.2 + dz).unwrap_or(primitive_shared::types::BLOCK_AIR)
            };
            let rest = primitive_shared::geometry::set_down_rest(near(0, 0, 0), near).unwrap_or([0.0; 3]);
            (cell, block, item, rest)
        })
    }

    /// What the server says the cells of a chunk hold beside their blocks:
    /// every one of them (`whole`), or the ones that changed, a level of
    /// nought taking a cell out.
    pub fn apply_held(&mut self, chunk: ChunkPos, cells: &[(u32, u8)], whole: bool) {
        let held = self.held.entry(chunk).or_default();
        if whole {
            held.clear();
        }
        for &(index, depth) in cells {
            primitive_shared::held::set_level(held, index, depth);
        }
        if held.is_empty() {
            self.held.remove(&chunk);
        }
    }

    /// The cells of a chunk that hold water beside their blocks, for the
    /// mesher (`Neighbourhood::set_held`). Nearly always empty.
    pub fn held_in(&self, pos: ChunkPos) -> primitive_shared::held::HeldCells {
        self.held.get(&pos).cloned().unwrap_or_default()
    }

    /// How much water a cell holds beside its block, as the server last said.
    /// **The cell as a body in it meets it** (`held::as_water`): the block,
    /// or the water a holder in it holds. What the view under water and the
    /// sleeper's breath ask, as physics does through `Solids::as_water` and
    /// the server through `World::wet_block`.
    pub fn wet_block_at(&self, gx: i32, gy: i32, gz: i32) -> Option<primitive_shared::types::BlockId> {
        let block = self.block_at(gx, gy, gz)?;
        if !primitive_shared::held::holds(block) {
            return Some(block);
        }
        Some(primitive_shared::held::as_water(block, self.held_water(gx, gy, gz)))
    }

    pub fn held_water(&self, gx: i32, gy: i32, gz: i32) -> u8 {
        if gy < 0 || gy as usize >= CHUNK_SIZE_Y {
            return 0;
        }
        let (pos, lx, lz) = ChunkPos::from_global(gx, gz);
        self.held
            .get(&pos)
            .map_or(0, |cells| primitive_shared::held::level_at(cells, primitive_shared::types::Chunk::index(lx, gy as usize, lz) as u32))
    }

    /// What the server says is in the pit kiln at this cell.
    pub fn note_pit_pottery(&mut self, cell: (i32, i32, i32), pieces: Vec<BlockId>) {
        if pieces.is_empty() {
            self.pit_pottery.remove(&cell);
        } else {
            self.pit_pottery.insert(cell, pieces);
        }
    }

    /// Every pit kiln in a chunk the server has said the contents of, for
    /// the mesher (`Neighbourhood::set_pottery`). Nearly always empty, and
    /// then it allocates nothing.
    pub fn pit_pottery_in(&self, pos: ChunkPos) -> Vec<((i32, i32, i32), Vec<BlockId>)> {
        if self.pit_pottery.is_empty() {
            return Vec::new();
        }
        let (x0, z0) = (pos.x * CHUNK_SIZE_X as i32, pos.z * CHUNK_SIZE_Z as i32);
        self.pit_pottery
            .iter()
            .filter(|(&(x, _, z), _)| {
                x >= x0 && x < x0 + CHUNK_SIZE_X as i32 && z >= z0 && z < z0 + CHUNK_SIZE_Z as i32
            })
            .map(|(&cell, pieces)| (cell, pieces.clone()))
            .collect()
    }

    /// Every body lying in the loaded world, with what it is wearing -- bare
    /// until the server has said otherwise.
    pub fn bodies(&self) -> impl Iterator<Item = Body> + '_ {
        self.bodies.iter().map(|&cell| Body {
            cell,
            worn: self.body_worn.get(&cell).copied().unwrap_or([BLOCK_AIR; primitive_shared::equipment::POSITIONS]),
        })
    }

    /// Whether a body lies in this column between these heights, inclusive.
    ///
    /// What decides whether a dead player is drawn at all: the body a death
    /// leaves *is* them, in their column a little above or below their feet
    /// (`primitive_server::corpse_cell`), and a figure drawn beside it would
    /// be the same person lying down twice.
    pub fn body_in_column(&self, x: i32, z: i32, low: i32, high: i32) -> bool {
        self.bodies.range((x, low, z)..=(x, high, z)).any(|&(bx, _, bz)| bx == x && bz == z)
    }

    /// Where the figures of the bodies are drawn this frame. See
    /// `body_figures`.
    pub fn set_body_figures(&mut self, figures: BodyFigures) {
        self.body_figures = figures;
    }

    /// Each carcass in the world and the box it lies in, from its cell's
    /// corner (`carcass::lie_box`). See `carcasses`.
    pub fn carcass_figures(&self) -> impl Iterator<Item = ((i32, i32, i32), FigureBox)> + '_ {
        self.carcasses.iter().filter_map(|&cell| {
            let block = self.block_at(cell.0, cell.1, cell.2)?;
            primitive_shared::carcass::lie_box(block).map(|figure| (cell, figure))
        })
    }

    /// Each body still in the world and the box its figure is drawn in.
    pub fn body_figures(&self) -> impl Iterator<Item = ((i32, i32, i32), FigureBox)> + '_ {
        self.body_figures.iter().filter(|(cell, _)| self.bodies.contains(cell)).map(|(&cell, &bounds)| (cell, bounds))
    }

    /// What the server says the body at this cell has on. See `body_worn`.
    pub fn note_body_worn(&mut self, cell: (i32, i32, i32), worn: [BlockId; primitive_shared::equipment::POSITIONS]) {
        self.body_worn.insert(cell, worn);
    }

    /// Forgets every body in a chunk, and what they wore when `worn` is set.
    fn forget_bodies(&mut self, pos: ChunkPos, worn: bool) {
        let (x0, z0) = (pos.x * CHUNK_SIZE_X as i32, pos.z * CHUNK_SIZE_Z as i32);
        let inside = |&(x, _, z): &(i32, i32, i32)| {
            !(x >= x0 && x < x0 + CHUNK_SIZE_X as i32 && z >= z0 && z < z0 + CHUNK_SIZE_Z as i32)
        };
        self.bodies.retain(inside);
        self.carcasses.retain(inside);
        if worn {
            self.body_worn.retain(|cell, _| inside(cell));
            // ...and what was in its pits, on the same terms.
            self.pit_pottery.retain(|cell, _| inside(cell));
            // ...and what was set down in it.
            self.set_down.retain(|cell, _| inside(cell));
            // ...and any lid it had up. The server says it again behind the
            // chunk when the chunk comes back (`ServerMessage::ChestLid`,
            // sent by `open_lids_in`), so a chest somebody is still standing
            // at comes back open rather than shut.
            self.lids.retain(|cell, _| inside(cell));
        }
    }

    pub fn loaded_count(&self) -> usize {
        self.loaded.len()
    }

    /// Bytes the loaded chunks' blocks keep on the heap -- the cells, not
    /// the map. For the F3 line: a walk of sixteen headers a chunk, once
    /// a second, so that what `packed` saves can be read off a running
    /// game rather than taken on trust.
    pub fn heap_bytes(&self) -> usize {
        self.loaded.values().map(|chunk| chunk.heap_bytes()).sum()
    }

    pub fn pending_count(&self) -> usize {
        self.pending.len()
    }

    pub fn render_distance(&self) -> i32 {
        self.render_distance
    }

    /// Is a chunk `dx`, `dz` chunks away one of the ones we keep?
    ///
    /// **A disc, not a square**, and the reason is what the player can
    /// actually see. The streamed area used to be the square
    /// `-r..=r` on both axes, which reaches `r` chunks along the axes
    /// and `r * sqrt(2)` into the corners -- forty per cent further in
    /// four directions, for no reason anybody chose.
    ///
    /// Those corners are the chunks the fog was already hiding. Fog is a
    /// *distance*, so it fades out in a circle round the player (see
    /// `engine::fog`), and everything outside that circle is generated,
    /// sent over the socket, lit, meshed and drawn in order to be
    /// invisible. Cutting the square down to the circle it contains is
    /// therefore free where it matters and cheap where it does not:
    ///
    /// | radius | square | disc | saved |
    /// |---|---|---|---|
    /// | 4 | 81 | 49 | 40% |
    /// | 8 | 289 | 197 | 32% |
    /// | 16 | 1089 | 797 | 27% |
    ///
    /// It also makes the world end at the same distance in every
    /// direction, which is what the fog is drawn against
    /// (`frame_params` hands the renderer `render_distance * 16` as a
    /// single number). A square horizon behind a circular fade is the
    /// one arrangement that can show the edge of the world: turn
    /// forty-five degrees and the terrain reaches further than the fade
    /// that was meant to cover it.
    ///
    /// Squared integers on both sides -- no square root, no float, and
    /// the same answer on every machine.
    ///
    /// **The nine chunks around the player are in whatever the radius
    /// says.** They are not a matter of distance: physics stands on
    /// them, `is_area_ready` waits for all nine before letting the
    /// player move, and at a render distance of 1 a strict disc leaves
    /// out the four diagonals -- so the loading gate would wait for
    /// chunks the streamer had decided never to ask for, forever. Above
    /// a radius of two the disc contains them anyway and this costs
    /// nothing.
    #[inline]
    pub fn inside(&self, dx: i32, dz: i32) -> bool {
        if dx.abs() <= 1 && dz.abs() <= 1 {
            return true;
        }
        dx * dx + dz * dz <= self.render_distance * self.render_distance
    }

    /// How far the streamed disc reaches, in blocks, in the worst
    /// direction from the worst place to be standing.
    ///
    /// **What the fog is clamped to** -- see `Fog::clamp_to`. A disc
    /// reaches `r` chunks along the axes and, because a chunk is a
    /// square and the test is on chunk *indices*, rather less than that
    /// off them: at a radius of eight the nearest cell nobody streams is
    /// 107 blocks away, against the 128 the axes reach. Fog that faded
    /// out at 128 would therefore have a sliver of open sky under it,
    /// which is the one thing a fade exists to prevent.
    ///
    /// Measured from the corner of the middle chunk *nearest the gap*,
    /// because that is where a player can actually stand, and to the
    /// near corner of the first chunk that is not streamed, because that
    /// is where the world ends. Scanned rather than reasoned out: the
    /// worst direction is **not** the forty-five degree one, which is
    /// the answer a person writes down first. At a radius of eight it is
    /// the chunk at (7, 4) -- outside the circle by one, and with only
    /// six chunks and three of clearance in front of it.
    pub fn loaded_radius_blocks(&self) -> f32 {
        self.loaded_radius
    }

    /// `loaded_radius_blocks` for a radius, without a manager to ask.
    ///
    /// For the fog, which is laid out against where the world ends
    /// (`ClientSettings::fog_range`) and is built in places that hold no
    /// manager: the frame before a world has streamed, the offscreen tools,
    /// the settings tests.
    pub fn reach_blocks(render_distance: i32) -> f32 {
        Self::reach_of(render_distance.max(1))
    }

    /// Works that out. Cheap -- a square of `r + 2` a side, once per
    /// change of radius -- and cached, because the fog asks every frame.
    fn reach_of(render_distance: i32) -> f32 {
        let mut nearest = f32::MAX;
        for dx in 0..=render_distance + 1 {
            for dz in 0..=render_distance + 1 {
                let streamed = (dx.abs() <= 1 && dz.abs() <= 1)
                    || dx * dx + dz * dz <= render_distance * render_distance;
                if streamed {
                    continue;
                }
                // The gap between the two chunks, in chunks: a cell one
                // step away shares an edge with the middle one, so
                // nothing separates them at all.
                let gap_x = (dx - 1).max(0) as f32;
                let gap_z = (dz - 1).max(0) as f32;
                nearest = nearest.min(gap_x.hypot(gap_z));
            }
        }
        if !nearest.is_finite() {
            // Nothing is excluded, which cannot happen for a finite
            // radius -- but a fog range of infinity would be a NaN
            // waiting to happen in the shader.
            nearest = render_distance as f32;
        }
        nearest * primitive_shared::types::CHUNK_SIZE_X as f32
    }

    /// Changes the radius without discarding what is already loaded.
    ///
    /// Rebuilding the manager instead would drop every chunk and every
    /// mesh and stream the world back in from nothing, which is a
    /// second of empty sky for a setting the player expects to take
    /// effect quietly. Growing it lets the next `update` ask for the new
    /// ring; shrinking it lets the same call unload the outer one.
    pub fn set_render_distance(&mut self, render_distance: i32) {
        let wanted = render_distance.max(1);
        if wanted == self.render_distance {
            return;
        }
        self.render_distance = wanted;
        self.loaded_radius = Self::reach_of(wanted);
        // Force the next `update` to rescan. It normally skips unless
        // the player crossed a chunk boundary, and standing still while
        // turning the setting up is exactly the case that matters.
        self.last_player_chunk = None;
    }

    /// How much of the immediate 3x3 neighbourhood around `centre` is
    /// loaded, as (loaded, needed).
    ///
    /// This is what the loading screen reports and what gates physics.
    /// Only the 3x3 matters, not the whole render distance: the player
    /// can only fall into or walk into a chunk they're touching, so
    /// waiting for the entire ring would keep them staring at a loading
    /// bar long after the world under their feet was solid.
    pub fn spawn_area_progress(&self, centre: ChunkPos) -> (usize, usize) {
        let mut loaded = 0;
        let mut needed = 0;
        for dx in -1..=1 {
            for dz in -1..=1 {
                needed += 1;
                if self.loaded.contains_key(&ChunkPos::new(centre.x + dx, centre.z + dz)) {
                    loaded += 1;
                }
            }
        }
        (loaded, needed)
    }

    /// Is this chunk's neighbourhood settled enough to mesh?
    ///
    /// A chunk's mesh depends on its eight neighbours (face culling and
    /// lighting across the seam), so meshing it before they arrive means
    /// meshing it again for each one that shows up. During a fresh
    /// stream of 169 chunks that turned ~169 mesh jobs into well over a
    /// thousand -- the reason the frame rate sagged while terrain
    /// loaded.
    ///
    /// A neighbour counts as settled if it's loaded *or* if it lies
    /// outside the streamed area and is therefore never coming. That
    /// second case matters: without it the outermost ring would wait
    /// forever and never render.
    ///
    /// **The same test [`ChunkManager::inside`] uses**, and it has to be:
    /// this decides "never coming" and `update` decides what is asked
    /// for, and a chunk that one of them thinks is outside while the
    /// other thinks is inside is either a permanently unmeshed ring or a
    /// mesh built against terrain that has not arrived. When the
    /// streamed area was a square and this was a chebyshev distance they
    /// agreed by accident; now they agree by construction.
    pub fn neighbourhood_settled(&self, pos: ChunkPos, centre: ChunkPos) -> bool {
        for (dx, dz) in NEIGHBOUR_OFFSETS {
            let neighbour = ChunkPos::new(pos.x + dx, pos.z + dz);
            if self.loaded.contains_key(&neighbour) {
                continue;
            }
            if !self.inside(neighbour.x - centre.x, neighbour.z - centre.z) {
                continue; // outside the streamed area; it will never arrive
            }
            return false;
        }
        true
    }

    /// True once the ground under and around the player exists.
    ///
    /// Asked on entering a world and again after every teleport: an
    /// unloaded chunk reads as air, so simulating a player standing in
    /// one drops them through the world. See `main::respawn_gate`.
    pub fn is_area_ready(&self, centre: ChunkPos) -> bool {
        let (loaded, needed) = self.spawn_area_progress(centre);
        loaded == needed
    }

    pub fn is_loaded(&self, pos: ChunkPos) -> bool {
        self.loaded.contains_key(&pos)
    }

    pub fn chunk_for_world_pos(world_x: impl Into<f64>, world_z: impl Into<f64>) -> ChunkPos {
        ChunkPos::from_world(world_x, world_z)
    }

    /// Called every frame. Returns (chunks to request, chunks to unload).
    ///
    /// The expensive part -- building the wanted set -- only runs when the
    /// player crosses a chunk boundary or when the retry timer is due,
    /// not 60 times a second.
    pub fn update(
        &mut self,
        player_chunk: ChunkPos,
        now: Instant,
    ) -> (Vec<ChunkPos>, Vec<ChunkPos>) {
        let moved = self.last_player_chunk != Some(player_chunk);
        let due = self
            .last_scan
            .map(|t| now.duration_since(t) >= Duration::from_millis(500))
            .unwrap_or(true);
        if !moved && !due {
            return (Vec::new(), Vec::new());
        }
        self.last_player_chunk = Some(player_chunk);
        self.last_scan = Some(now);

        // The square is the *loop*; the disc is what comes out of it.
        // Walking the bounding box and testing each cell is the cheap
        // way round: the alternative -- working out the run of `dx` for
        // each `dz` -- is the same set of chunks and one more thing to
        // get wrong at the edges.
        let mut wanted = HashSet::new();
        for dx in -self.render_distance..=self.render_distance {
            for dz in -self.render_distance..=self.render_distance {
                if !self.inside(dx, dz) {
                    continue;
                }
                wanted.insert(ChunkPos::new(player_chunk.x + dx, player_chunk.z + dz));
            }
        }

        let mut to_request = Vec::new();
        for pos in &wanted {
            if self.loaded.contains_key(pos) || self.arrived.contains(pos) {
                continue;
            }
            match self.pending.get(pos) {
                Some(&requested_at) if now.duration_since(requested_at) < self.retry_after => {}
                Some(_) => {
                    self.retries_sent += 1;
                    self.pending.insert(*pos, now);
                    to_request.push(*pos);
                }
                None => {
                    self.requests_sent += 1;
                    self.pending.insert(*pos, now);
                    to_request.push(*pos);
                }
            }
        }

        // **Nearest first, and this is the whole of why a world takes a
        // moment to open rather than a quarter of a minute.**
        //
        // `wanted` is a `HashSet`, so iterating it hands out the render
        // distance in hash order -- which is to say shuffled. The
        // server sends what it was asked for in the order it was asked
        // (see `connection`'s chunk pump) at a bounded rate, so the
        // ground under the player's feet was somewhere in the middle of
        // eighteen hundred requests. The client will not let anybody
        // move until the three-by-three around them has arrived, and
        // waiting for the last of nine uniformly scattered positions
        // took **12.8 seconds** measured, on a world that streams two
        // thousand chunks at a hundred and sixty a second.
        //
        // Sorted, those nine are the first nine sent. Everything else
        // is unchanged -- the same chunks, the same rate, the same
        // total time to fill the horizon -- but the player is standing
        // on solid ground a fifth of a second in and the world grows
        // outward around them, which is also what it should look like.
        //
        // Eighteen hundred keys once every half second, against a
        // saving of twelve seconds.
        to_request.sort_unstable_by_key(|pos| {
            let dx = (pos.x - player_chunk.x) as i64;
            let dz = (pos.z - player_chunk.z) as i64;
            dx * dx + dz * dz
        });

        let to_unload: Vec<ChunkPos> = self
            .loaded
            .keys()
            .filter(|pos| !wanted.contains(pos))
            .copied()
            .collect();

        // Stop chasing chunks that are no longer wanted.
        self.pending.retain(|pos, _| wanted.contains(pos));

        (to_request, to_unload)
    }

    /// Call the moment a chunk arrives, before it's integrated, so it
    /// stops being re-requested.
    ///
    /// (test note: see `the_ground_underfoot_is_asked_for_first`.)
    pub fn note_arrival(&mut self, pos: ChunkPos) {
        self.pending.remove(&pos);
        self.arrived.insert(pos);
        // The water its holders held is the old copy's: this one's comes
        // right behind it (`ServerMessage::HeldWater`), and none is none.
        self.held.remove(&pos);
    }

    /// Takes a chunk in, and hands back the shared copy.
    ///
    /// Returning it is what lets the caller pass the same blocks to a
    /// lighting worker without a second copy of them.
    ///
    /// Takes anything that packs, so a flat `Chunk` from a test fixture
    /// and an already packed one from the network both go in the same
    /// way -- and a packed one is moved, not packed again.
    pub fn insert(&mut self, chunk: impl Into<PackedChunk>) -> std::sync::Arc<PackedChunk> {
        let chunk = chunk.into();
        self.arrived.remove(&chunk.pos);
        self.pending.remove(&chunk.pos);
        let pos = chunk.pos;
        // The clothes are kept: they may have come first (see `body_worn`).
        self.forget_bodies(pos, false);
        let (x0, z0) = (pos.x * CHUNK_SIZE_X as i32, pos.z * CHUNK_SIZE_Z as i32);
        let mut found = Vec::new();
        chunk.cells_where(is_body, |x, y, z| found.push((x0 + x as i32, y as i32, z0 + z as i32)));
        self.bodies.extend(found);
        let mut found = Vec::new();
        chunk.cells_where(primitive_shared::types::is_carcass, |x, y, z| found.push((x0 + x as i32, y as i32, z0 + z as i32)));
        self.carcasses.extend(found);
        let mut found = Vec::new();
        chunk.cells_where(crate::logic::mortar::is_worked, |x, y, z| found.push((x0 + x as i32, y as i32, z0 + z as i32)));
        self.mortars.found_in(pos, found);
        let mut found = Vec::new();
        chunk.cells_where(primitive_shared::spit::is_spit, |x, y, z| found.push((x0 + x as i32, y as i32, z0 + z as i32)));
        self.spits.found_in(pos, found);
        self.trunks.insert(pos, trunks_in(&chunk));
        let shared = std::sync::Arc::new(chunk);
        self.loaded.insert(pos, std::sync::Arc::clone(&shared));
        shared
    }

    /// **The trunks of the trees round a chunk**: the feet of every trunk in
    /// it and the eight chunks about it, by world column. Everything a crown
    /// in the chunk can belong to -- a crown reaches `year::TRUNK_REACH`
    /// from its trunk, well inside one chunk's width -- and the same list
    /// for a column whichever of the two chunks either side of a seam asks.
    pub fn trunks_near(&self, pos: ChunkPos) -> Vec<(i32, i32)> {
        let mut near = Vec::new();
        for dz in -1..=1 {
            for dx in -1..=1 {
                if let Some(found) = self.trunks.get(&ChunkPos::new(pos.x + dx, pos.z + dz)) {
                    near.extend_from_slice(found);
                }
            }
        }
        near
    }

    pub fn unload(&mut self, pos: ChunkPos) {
        // ...and here they go with it: the server sends them again behind
        // the chunk when it is asked for again.
        self.forget_bodies(pos, true);
        self.mortars.forget(pos);
        self.spits.forget(pos);
        self.loaded.remove(&pos);
        self.trunks.remove(&pos);
        self.held.remove(&pos);
        self.pending.remove(&pos);
        self.arrived.remove(&pos);
    }

    pub fn get(&self, pos: ChunkPos) -> Option<&PackedChunk> {
        self.loaded.get(&pos).map(|chunk| &**chunk)
    }

    /// Neighbour chunk lookup for the mesher's padded volume.
    #[allow(dead_code)] // kept: the natural neighbour accessor, used by tests
    pub fn neighbour(&self, pos: ChunkPos, dx: i32, dz: i32) -> Option<&PackedChunk> {
        self.loaded
            .get(&ChunkPos::new(pos.x + dx, pos.z + dz))
            .map(|chunk| &**chunk)
    }

    #[allow(dead_code)] // used by tests; kept as the natural iteration API
    pub fn iter(&self) -> impl Iterator<Item = &PackedChunk> {
        self.loaded.values().map(|chunk| &**chunk)
    }

    /// Block at a global (block-space) coordinate. `None` means "we don't
    /// have that chunk loaded, so we don't actually know" -- physics
    /// treats that as non-solid, which means you *can* fall through the
    /// world at the edge of loaded chunks. Acceptable for a prototype;
    /// the request-retry above at least means the hole gets filled.
    pub fn block_at(&self, gx: i32, gy: i32, gz: i32) -> Option<BlockId> {
        if gy < 0 || gy as usize >= CHUNK_SIZE_Y {
            return Some(BLOCK_AIR);
        }
        let (pos, lx, lz) = ChunkPos::from_global(gx, gz);
        self.loaded.get(&pos).map(|c| c.get(lx, gy as usize, lz))
    }

    /// Solid for collision purposes. Note this asks `is_collidable`, not
    /// "is not air": water is a block you can be inside, and treating it
    /// as solid is what used to let players walk across lakes.
    #[allow(dead_code)] // the natural single-cell query; physics reads columns
    pub fn is_solid(&self, gx: i32, gy: i32, gz: i32) -> bool {
        matches!(self.block_at(gx, gy, gz), Some(id) if is_collidable(id))
    }

    /// A [`BlockCursor`] over the loaded world.
    pub fn cursor(&self) -> BlockCursor<'_> {
        BlockCursor { chunks: self, last: std::cell::Cell::new(None) }
    }

    /// One vertical column of the world, found once and then read
    /// without further lookups.
    ///
    /// Chunks live in a hash map, so every `block_at` costs a hash of
    /// the chunk position -- and everything that walks a *volume* of
    /// cells (collision, which spans four columns and three cells of
    /// height, several times a frame) pays that hash per cell for an
    /// answer that is the same chunk every time. The same
    /// once-per-column rather than once-per-cell move that took chunk
    /// integration from 456 ms/s to 2 (see the mesher's
    /// `Neighbourhood`), applied to the other side of the client.
    pub fn column(&self, gx: i32, gz: i32) -> Option<Column<'_>> {
        let (pos, lx, lz) = ChunkPos::from_global(gx, gz);
        Some(Column {
            chunk: self.loaded.get(&pos)?,
            lx,
            lz,
        })
    }

    /// What a build/break ray can hit -- see `types::is_targetable` for
    /// which blocks those are and why grass used to be missing from
    /// them.
    ///
    /// The raycast no longer asks: it needs the block itself, because
    /// whether the ray hits depends on how much of the cell the block
    /// fills. Kept as the plain question, which is still the right one
    /// for anything asking about a cell rather than about a ray.
    #[allow(dead_code)]
    pub fn is_targetable(&self, gx: i32, gy: i32, gz: i32) -> bool {
        matches!(self.block_at(gx, gy, gz), Some(id) if primitive_shared::types::is_targetable(id))
    }

    /// Applies a confirmed block edit from the server. Returns the chunk's
    /// position if something actually changed, so the caller knows which
    /// mesh to rebuild.
    pub fn apply_block_update(
        &mut self,
        gx: i32,
        gy: i32,
        gz: i32,
        block_id: BlockId,
    ) -> Option<ChunkPos> {
        if gy < 0 || gy as usize >= CHUNK_SIZE_Y {
            return None;
        }
        let (pos, lx, lz) = ChunkPos::from_global(gx, gz);
        let shared = self.loaded.get_mut(&pos)?;
        if shared.get(lx, gy as usize, lz) == block_id {
            return None; // nothing changed; don't force a re-mesh
        }
        let was = shared.get(lx, gy as usize, lz);
        // Copies only if a lighting worker is still holding this chunk,
        // which is a window of a few milliseconds after it arrives.
        std::sync::Arc::make_mut(shared).set(lx, gy as usize, lz, block_id);
        // A tree felled or grown: its chunk's trunks again. A log above a
        // trunk's foot changes nothing, but the scan is a palette walk and
        // a felling is a rare thing; the ground under a foot going is a
        // foot going too, so the cell under a log is asked as well.
        let near_wood = |id: BlockId| primitive_shared::wood::is_log(id);
        if near_wood(was) || near_wood(block_id) || (gy + 1 < CHUNK_SIZE_Y as i32 && near_wood(shared.get(lx, gy as usize + 1, lz))) {
            let found = trunks_in(shared);
            self.trunks.insert(pos, found);
        }
        if crate::logic::mortar::is_worked(block_id) || crate::logic::mortar::is_worked(was) {
            self.mortars.changed((gx, gy, gz), was, block_id);
        }
        if primitive_shared::spit::is_spit(block_id) || primitive_shared::spit::is_spit(was) {
            self.spits.changed((gx, gy, gz), was, block_id);
        }
        if primitive_shared::types::is_carcass(block_id) {
            self.carcasses.insert((gx, gy, gz));
        } else {
            self.carcasses.remove(&(gx, gy, gz));
        }
        if is_body(block_id) {
            self.bodies.insert((gx, gy, gz));
        } else if self.bodies.remove(&(gx, gy, gz)) {
            // Rotted to bones or broken open: whatever it wore is not lying
            // there any more.
            self.body_worn.remove(&(gx, gy, gz));
        }
        // A pit broken open or emptied is not holding pottery.
        if !primitive_shared::pit::is_pit_kiln(block_id) {
            self.pit_pottery.remove(&(gx, gy, gz));
        }
        // ...and a chest that has gone has no lid up. Nothing tells the
        // client otherwise: the lid is shut for everyone at the chest by the
        // break itself (`close_chest_for_everyone`), and by then there is no
        // chest there to send a message about. Left behind, the cell would
        // still be on the mesher's list of lids to leave out -- so the next
        // chest put down in it would be built without one.
        if primitive_shared::types::block_kind(block_id) != primitive_shared::types::BLOCK_CHEST {
            self.lids.remove(&(gx, gy, gz));
        }
        // ...and a thing taken back is not lying there.
        if !primitive_shared::types::is_set_down(block_id) {
            self.set_down.remove(&(gx, gy, gz));
        }
        Some(pos)
    }
}

/// **The feet of the trunks standing in a chunk**, by world column: an
/// upright log on ground that is neither wood nor leaf. A limb's upturned
/// end stands on a limb or on air and is not a trunk -- a second "trunk"
/// half way along a bough would split one crown between two trees, half of
/// it bare a day before the rest.
pub fn trunks_in(chunk: &PackedChunk) -> Vec<(i32, i32)> {
    use primitive_shared::types::{block_axis, is_collidable, is_leafy, Axis};
    let (x0, z0) = (chunk.pos.x * CHUNK_SIZE_X as i32, chunk.pos.z * CHUNK_SIZE_Z as i32);
    let mut found: Vec<(i32, i32)> = Vec::new();
    chunk.cells_where(primitive_shared::wood::is_log, |x, y, z| {
        if y == 0 || block_axis(chunk.get(x, y, z)) != Axis::Y {
            return;
        }
        let under = chunk.get(x, y - 1, z);
        if is_collidable(under) && !is_leafy(under) && !primitive_shared::wood::is_tree_wood(under) {
            found.push((x0 + x as i32, z0 + z as i32));
        }
    });
    found.sort_unstable();
    found.dedup();
    found
}

#[cfg(test)]
#[path = "chunk_manager_tests.rs"]
mod tests;

/// Lets the light engine and the mesher read the world in global
/// coordinates. `None` means the chunk isn't loaded, which lighting
/// treats as a wall rather than as air -- light doesn't leak out into
/// the unknown and then have to be taken back when the chunk arrives.
impl BlockSource for ChunkManager {
    #[inline]
    fn block_at(&self, gx: i32, gy: i32, gz: i32) -> Option<BlockId> {
        if gy < 0 || gy >= CHUNK_SIZE_Y as i32 {
            return Some(BLOCK_AIR);
        }
        let (pos, lx, lz) = ChunkPos::from_global(gx, gz);
        self.loaded.get(&pos).map(|c| c.get(lx, gy as usize, lz))
    }

    #[inline]
    fn packed_chunk(&self, pos: ChunkPos) -> Option<&PackedChunk> {
        self.loaded.get(&pos).map(|c| &**c)
    }
}

#[cfg(test)]
mod loading_tests {
    use super::*;
    use primitive_shared::types::{Chunk, CHUNK_VOLUME};

    fn chunk_at(pos: ChunkPos) -> Chunk {
        Chunk {
            pos,
            blocks: vec![BLOCK_AIR; CHUNK_VOLUME],
        }
    }

    #[test]
    fn the_area_is_not_ready_until_all_nine_chunks_are_there() {
        let mut cm = ChunkManager::new(2);
        let centre = ChunkPos::new(0, 0);
        assert!(!cm.is_area_ready(centre), "nothing loaded yet");
        assert_eq!(cm.spawn_area_progress(centre), (0, 9));

        for dx in -1..=1 {
            for dz in -1..=1 {
                cm.insert(chunk_at(ChunkPos::new(dx, dz)));
            }
        }
        assert_eq!(cm.spawn_area_progress(centre), (9, 9));
        assert!(cm.is_area_ready(centre));
    }

    #[test]
    fn a_hole_in_the_neighbourhood_keeps_the_player_waiting() {
        // The centre chunk alone isn't enough: stepping one block sideways
        // would drop the player into an unloaded chunk, which reads as air.
        let mut cm = ChunkManager::new(2);
        cm.insert(chunk_at(ChunkPos::new(0, 0)));
        assert!(!cm.is_area_ready(ChunkPos::new(0, 0)));
    }
}

#[cfg(test)]
mod arrival_tests {
    use super::*;
    use primitive_shared::types::{Chunk, CHUNK_VOLUME};

    #[test]
    fn an_arrived_but_unintegrated_chunk_is_not_requested_again() {
        // Regression: deferring integration made the retry logic think
        // these chunks were still missing, so it asked for them again
        // and again while they waited in the queue.
        let mut cm = ChunkManager::new(1);
        cm.retry_after = Duration::from_millis(1);
        let now = Instant::now();
        let (first, _) = cm.update(ChunkPos::new(0, 0), now);
        assert_eq!(first.len(), 9);

        for pos in &first {
            cm.note_arrival(*pos);
        }

        let (again, _) = cm.update(ChunkPos::new(0, 0), now + Duration::from_secs(5));
        assert!(
            again.is_empty(),
            "re-requested {} chunks that had already arrived",
            again.len()
        );
    }

    #[test]
    fn integration_clears_the_arrived_marker() {
        let mut cm = ChunkManager::new(1);
        let pos = ChunkPos::new(0, 0);
        cm.note_arrival(pos);
        assert!(cm.arrived.contains(&pos));
        cm.insert(Chunk {
            pos,
            blocks: vec![BLOCK_AIR; CHUNK_VOLUME],
        });
        assert!(cm.arrived.is_empty());
        assert!(cm.is_loaded(pos));
    }
}

#[cfg(test)]
mod settling_tests {
    use super::*;
    use primitive_shared::types::{Chunk, CHUNK_VOLUME};

    fn air_chunk(pos: ChunkPos) -> Chunk {
        Chunk {
            pos,
            blocks: vec![BLOCK_AIR; CHUNK_VOLUME],
        }
    }

    #[test]
    fn a_chunk_waits_for_its_neighbours_before_meshing() {
        let mut cm = ChunkManager::new(4);
        let centre = ChunkPos::new(0, 0);
        cm.insert(air_chunk(centre));
        assert!(
            !cm.neighbourhood_settled(centre, centre),
            "should wait while neighbours are still streaming in"
        );

        for (dx, dz) in NEIGHBOUR_OFFSETS {
            cm.insert(air_chunk(ChunkPos::new(dx, dz)));
        }
        assert!(cm.neighbourhood_settled(centre, centre));
    }

    #[test]
    fn the_outermost_ring_does_not_wait_forever() {
        // Its outward neighbours are outside the render distance and
        // will never arrive; without this the edge of the world would
        // never be drawn.
        let mut cm = ChunkManager::new(2);
        let centre = ChunkPos::new(0, 0);
        for dx in -2..=2 {
            for dz in -2..=2 {
                cm.insert(air_chunk(ChunkPos::new(dx, dz)));
            }
        }
        let edge = ChunkPos::new(2, 2);
        assert!(
            cm.neighbourhood_settled(edge, centre),
            "the outer ring must mesh once everything inside it has arrived"
        );
    }

    #[test]
    fn a_gap_inside_the_radius_still_blocks() {
        let mut cm = ChunkManager::new(3);
        let centre = ChunkPos::new(0, 0);
        for dx in -1..=1 {
            for dz in -1..=1 {
                if (dx, dz) == (1, 1) {
                    continue; // the one still in flight
                }
                cm.insert(air_chunk(ChunkPos::new(dx, dz)));
            }
        }
        assert!(!cm.neighbourhood_settled(centre, centre));
    }
}
