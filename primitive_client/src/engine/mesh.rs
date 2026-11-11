//! Chunk meshing: face culling, ambient occlusion, and baked light.
//!
//! Faces are culled one block at a time and then the coplanar ones that
//! happen to be lit identically are covered with rectangles -- see
//! `MERGE_COPLANAR_FACES`, which is also the line that turns that half
//! off. Anything a rectangle cannot describe is still emitted a face at
//! a time, and the two paths are kept byte-identical for a run of one.
//!
//! Two things changed with the lighting rewrite:
//!
//! 1. **Meshing no longer computes light.** It reads from the persistent
//!    world-space `LightMap`. Previously every remesh rebuilt an
//!    18x64x18 padded volume and flood-filled it twice -- and since a
//!    remesh cascades to 8 neighbours, one block edit cost nine of those.
//!    Now a remesh is a pure read.
//! 2. **Blocks are read straight from the world** through a
//!    `BlockSource`, so face culling across chunk seams keeps working
//!    without copying anything.
//!
//! Vertices carry a packed light word: sky level, block level, ambient
//! occlusion, and which face they belong to. Sky and block light stay
//! separate so the shader can apply the day/night cycle to sky only --
//! a glowstone stays lit at midnight, and the sun moving costs zero
//! re-meshing.
//!
//! Ambient occlusion is the standard voxel trick: for each vertex, look
//! at the three cells touching that corner from outside; the more are
//! solid, the darker the vertex. It's what makes the base of a wall read
//! as a corner rather than as flat shading.

use bytemuck::{Pod, Zeroable};

use primitive_shared::lighting::{BlockSource, LightMap};
use primitive_shared::types::ChunkPos;
use primitive_shared::types::{
    block_height, is_cross, is_cutout, is_flat, is_foliage, is_liquid, is_opaque, is_partial, rest_drop,
    is_translucent, BlockId, BLOCK_AIR, CHUNK_SIZE_X, CHUNK_SIZE_Y, CHUNK_SIZE_Z,
};
/// Only the tests build chunks a cell at a time now. `fill` addresses
/// whole rows of the array instead, so the mesher itself no longer needs
/// `Chunk::index` -- see `Neighbourhood::fill`.
#[cfg(test)]
use primitive_shared::types::Chunk;
use primitive_shared::worldgen::cooled_by_altitude;

use crate::engine::texture::FaceLayers;

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    /// Everything that is not the position, in one word.
    ///
    /// ```text
    /// bits 0..3    sky light   0..15
    /// bits 4..7    block light 0..15
    /// bits 8..9    ambient occlusion 0..3
    /// bits 10..12  face index 0..5
    /// bit  13      translucent (drawn blended, see `TRANSLUCENT_BIT`)
    /// bit  14      this face is a block face (see `MOTTLED_BIT`)
    /// bit  15      the layer's ninth bit (see `LAYER_HIGH_SHIFT`)
    /// bits 16..23  texture layer, low eight bits; the tenth and eleventh
    ///              are in `uv` (see `LAYER_TOP_SHIFT`)
    /// bits 24..31  foliage tint, 0 = none (see `pack_tint`); 226 and up
    ///              once meant a texture crop and mean nothing now (see
    ///              `FINE_UV_BIT`, which took its place in `uv`). On a
    ///              translucent face the same packing is the *water's*
    ///              climate, which is the byte's other reading and cannot
    ///              meet the first: water is not foliage
    /// ```
    ///
    /// **Why not three separate attributes.** A chunk of real terrain is
    /// around five thousand vertices, and a loaded world is a couple of
    /// hundred chunks: the vertex size is multiplied by something like
    /// a million. Carrying the UV as two f32s and the layer as its own
    /// u32 made the vertex 28 bytes for information that fits in four.
    /// At 16 bytes the same world costs 43% less GPU memory and 43% less
    /// upload bandwidth, which is the part that shows up on a weaker
    /// card or at a longer render distance.
    ///
    /// **Why the UV is no longer in here.** It was two bits, because a
    /// block face was always one cell and `face_uv` returned nothing but
    /// zeroes and ones. Merging coplanar faces (see
    /// `MERGE_COPLANAR_FACES`) breaks that: a rectangle sixteen cells
    /// wide has to tile its texture sixteen times, so the coordinate
    /// needs to count cells rather than name a corner. There was nowhere
    /// in this word to put the other eight bits -- every one of the
    /// thirty-two is spoken for -- so the coordinate moved out to
    /// `uv` and the vertex grew by four bytes.
    ///
    /// The two bits it left are deliberately not reclaimed. Repacking
    /// would move `layer` and `tint`, and every shift in this word is
    /// also written down in `shader.wgsl`; two spare bits are cheaper
    /// than two files that have to agree about five new constants.
    pub packed: u32,
    /// The texture coordinate, counted in **cells rather than corners**.
    ///
    /// ```text
    /// bits 0..4    u, 0..=31
    /// bits 5..9    v, 0..=31
    /// bits 10..14  cells of water under a water lid, 0 elsewhere (see
    ///              `WATER_DEPTH_SHIFT`)
    /// bits 15..19  how far a plant's corner stands over its root, and
    ///              whether it is one of the turf's blades (`engine::sway`)
    /// bit  20      the top of open ground (`GROUND_UV_BIT`)
    /// bit  21      a plant rooted in it (`ROOTED_UV_BIT`)
    /// bit  22      the cut of a turf (`CUT_UV_BIT`)
    /// bit  23      sampled where it lies in the world (`WORLD_UV_BIT`)
    /// bit  24      a place inside one picture, which can sway
    ///              (`PART_UV_BIT`); then `u` and `v` are bits 0..13
    /// bits 25..28  a plant corner's root cell, for the wind
    ///              (`sway::ANCHOR_SHIFT`); a fine coordinate uses 0..27
    ///              (see `FINE_UV_BIT`) and never sways
    /// bits 29..30  the layer's tenth and eleventh bits (`LAYER_TOP_SHIFT`)
    /// bit  31      `FINE_UV_BIT`
    /// ```
    ///
    /// A single face still spans 0..1 and reads exactly as it always
    /// did; a merged rectangle spans 0..w, and the sampler tiles it --
    /// which is the whole of why `texture::BLOCK_ADDRESS_MODE` is
    /// `Repeat` and not the clamp it used to be.
    ///
    /// **Five bits is a ceiling and not a description**, which is what
    /// `MAX_RUN` exists to keep honest. A chunk is sixteen cells across
    /// but *sixty-four tall*, and the two vertical face directions grow
    /// their rectangles along y: a shaft cut through bedrock offers a
    /// run of sixty cells, whose far edge is the number 60 and does not
    /// fit. What that looked like was the texture on a deep wall tiling
    /// thirty-one times over sixty blocks -- stretched, and out of step
    /// with the unmerged faces beside it.
    ///
    /// **This is what cost four bytes a vertex**, and the trade was made
    /// on a measurement: the solid pass is bound by chunks and triangles,
    /// not by bandwidth. Doubling the resolution from 1600x900 to
    /// 1920x1080 moved it by 0.16 ms while going from 245 to 521 drawn
    /// chunks moved it by a full millisecond -- so paying 25% more
    /// vertex bandwidth to remove a third of the triangles is a trade in
    /// the direction the hardware cares about. The alternative, packing
    /// the position into one word to stay at sixteen bytes, would have
    /// put the plant jitter and the model boxes' fractional coordinates
    /// into a fixed-point cage to buy back four bytes that nothing is
    /// short of.
    pub uv: u32,
}

/// Set on vertices the fragment shader should give a see-through alpha.
/// Must match `TRANSLUCENT_BIT` in shader.wgsl.
pub const TRANSLUCENT_BIT: u32 = 1 << 13;

/// **Set on the faces of blocks, and on nothing else.**
///
/// The shader gives every block its own faint shade so that a wall of
/// one texture is not a hundred identical copies of it (see
/// `BLOCK_VARIATION` in shader.wgsl). That is a fact about a *cell of
/// the world*, and this bit is how the fragment shader is told that
/// asking which cell it is standing on will get a sensible answer.
///
/// A boar's flank, a dropped axe and a sheet of rain are one object
/// each; hashing the cell they happen to be crossing paints a hard
/// edge across them that slides as they move. They are emitted without
/// this bit and come out unmottled, which is the same reasoning
/// `vs_item` already carried in prose.
///
/// Must match `MOTTLED_BIT` in shader.wgsl.
pub const MOTTLED_BIT: u32 = 1 << 14;

/// Everything the `light` argument of `Vertex::tinted` is allowed to
/// carry: the light word and the flag bits that ride above it.
///
/// It used to be `LIGHT_MASK` alone, and that is exactly the sort of
/// mistake this file is written to prevent -- a bit set at every call
/// site and then quietly masked off in the constructor. Nothing reports
/// it; the world simply stops being mottled and the picture looks
/// almost right.
const PACKED_LIGHT_MASK: u32 = LIGHT_MASK | MOTTLED_BIT;

/// Stands for "this cell belongs to a chunk we have not loaded".
///
/// Distinct from air, and that distinction is the point: the mesher pads
/// each chunk by one cell so it can cull faces across the seam, and the
/// padding for a neighbour that has not arrived has to answer *something*.
/// Answering air makes the frontier grow a full skin of faces; answering
/// this makes it grow none, and the real faces appear when the neighbour
/// lands and the chunk is remeshed.
///
/// `u16::MAX` is not a real block id, so `is_opaque` reports it opaque --
/// which is also what ambient occlusion and light sampling want, since
/// neither should reach into territory we cannot see.
pub const UNKNOWN_BLOCK: BlockId = BlockId::MAX;

/// Where the texture layer starts in `Vertex::packed`.
const LAYER_SHIFT: u32 = 16;
/// Where the ninth bit of the layer sits, on its own below the other
/// eight.
///
/// **Eight bits was the smaller half of a ceiling with two halves**, and
/// this is the half that was ours. The other was `Limits::default()`
/// capping a texture array at 256 layers on every machine -- a
/// portability floor, not a card's refusal, and lifted the same way the
/// buffer size already is (see `renderer::terrain_limits`). With that
/// gone the vertex was the only thing left saying 256, and the atlas was
/// full to the layer: 241 pictures a block face can name plus fifteen of
/// font, in an array of exactly 256.
///
/// A ninth bit doubles what a face can name and costs nothing: bit 15
/// was empty -- the texture coordinate used to live there and moved out
/// to a word of its own -- so the vertex neither grew nor moved a field
/// anything else reads.
///
/// Why not sixteen bits, which is what the *item* vertex carries: the
/// tint byte sits at 24 and the light word runs to 14, so bits 16..23
/// are all the room there is between them. Nine is what fits without
/// making the vertex bigger, and a vertex is multiplied by a million in
/// a loaded world.
const LAYER_HIGH_SHIFT: u32 = 15;
/// Where the layer's tenth and eleventh bits sit -- in `Vertex::uv`, not
/// in `packed`.
///
/// **Nine bits was 512, and the atlas reached 522.** `packed` has no bit
/// left at all, so the room came from the coordinate word, which had one
/// bit neither of its two readings used (30) and one a fine coordinate
/// could give up: fifteen bits an axis counted to 127 pictures, and no
/// model face or part-height side is wider than `MAX_RUN`, thirty-one.
/// Fourteen bits count to 63, and bit 28 is left spare beside these two.
///
/// Eleven bits is 2048, which is what Vulkan and D3D12 put in one array
/// and what eight arrays of GLES's 256 hold (`texture::AtlasSplit`) -- so
/// the vertex, the desktop array and the phone's split all end at the
/// same number instead of three that happen to be near each other.
///
/// Rejected: a byte more a vertex. It is multiplied by a million in a
/// loaded world (see `Vertex::packed`) to carry two bits the word already
/// had spare.
pub(crate) const LAYER_TOP_SHIFT: u32 = 29;
/// The two bits at `LAYER_TOP_SHIFT`, as a mask of the `uv` word.
const LAYER_TOP_MASK: u32 = 0b11 << LAYER_TOP_SHIFT;
/// How many layers the vertex can address: eleven bits' worth.
///
/// It was 256, and it was the number two different ceilings happened to
/// share -- the eight bits here and `Limits::default()`'s cap on a
/// texture array. Sharing a number made them look like one ceiling, and
/// the atlas hit it in 1.5 with no room left at all: 241 pictures a
/// block face can name plus fifteen of packed font, in an array of
/// exactly 256. Both were lifted at once, because lifting either alone
/// buys nothing -- see `LAYER_HIGH_SHIFT` for the vertex and
/// `renderer::terrain_limits` for the array.
///
/// It was then 512, nine bits, and the atlas reached that too; it is
/// eleven bits now (see `LAYER_TOP_SHIFT`), and what a device cannot put
/// in one array it puts in several (`texture::AtlasSplit`).
///
/// This is what a *vertex* can say, and it stays a number in this file so
/// that the mesher, the shader and the atlas loader all read the same one.
///
/// `TextureManager::load` refuses to start with more layers than this,
/// so the truncation cannot happen silently.
pub const MAX_TEXTURE_LAYERS: u32 = 2048;
/// Where the foliage tint sits. See `pack_tint`.
const TINT_SHIFT: u32 = 24;
/// Everything below this is the light word. The bit above it is the
/// block-face flag, and the one above that is the layer's ninth --
/// see `Vertex::packed`.
const LIGHT_MASK: u32 = (1 << 14) - 1;

/// How far a model's box is grown past its stated size, in sixteenths.
/// See the note in `push_box`.
pub(crate) const BITE: f32 = 0.02;

/// Where `v` sits in `Vertex::uv`; `u` is below it.
const V_SHIFT: u32 = 5;
/// How much of one coordinate fits: 0..=31. Must match `UV_MASK` in
/// shader.wgsl.
const UV_MASK: u32 = 31;

/// Set in `Vertex::uv` when the coordinate is a place in the picture
/// rather than a count of cells. Must match `FINE_UV_BIT` in shader.wgsl.
///
/// **This replaced the crop codes, and the reason was a bed.** A model's
/// small faces used to say how big they were in the tint byte -- one of
/// five sizes a side, 1, 2, 4, 8 or 16 sixteenths -- and the shader showed
/// that corner of the picture. Five sizes was what fitted in the byte, so
/// it was a snap: a bed three eighths tall has sides six sixteenths high,
/// nearer eight than four, so every bed wore eight rows of board squeezed
/// into six, and a table's twelve-sixteenth sides wore all sixteen. The
/// player asked for textures that are never stretched or squeezed, only
/// cut, and a snap cannot say that.
///
/// The `uv` word had twenty-two bits nobody used. A vertex with this bit
/// set carries `u` in the fourteen bits below `FINE_V_SHIFT` and `v` in the
/// fourteen above them, in 256ths of a picture -- a sixteenth of a texel on the sixteen
/// texel grid everything is drawn on -- so a face of any size wears
/// exactly the piece of the picture under it, starting wherever it
/// starts. That is the other thing a crop could not do: every crop was the
/// picture's top-left corner, which is why two plank textures and the
/// stripped log were once ruled out for the drying rack.
///
/// Rejected: a bigger crop table in the tint byte. Eight sizes a side is
/// sixty-four codes where thirty were free, and it would still have been a
/// snap and still always the corner.
pub const FINE_UV_BIT: u32 = 1 << 31;

/// "This face is fresh-cut stone": the one face of a part-dug block that the
/// pick has opened (`dig::cut_face`). Must match `CHIPPED_BIT` in
/// shader.wgsl, which darkens the grooves and lifts the chipped edges of
/// [`CHIP_MARKS`] over whatever picture the face already wears.
///
/// **Bit 28 of the `uv` word, the one the fine coordinate left spare**, and
/// only ever set beside `FINE_UV_BIT`: a bite's faces are always cropped, so
/// the two readings of the word cannot meet on a chipped face.
///
/// **Why a mark laid over the rock's own picture, and not the two other
/// ways a cut face could look different:**
///
/// * **A second picture per material** -- a "worked" granite, a "worked"
///   loam. Sixty-odd kinds dig in quarters, and a darker copy of each is
///   sixty layers in an atlas the phones already split across arrays
///   (`texture::AtlasSplit`), for a face that exists for the eight seconds
///   a block takes to dig. Rejected on the budget.
/// * **An overlay quad** with a cut-out chip picture, like the cracks. The
///   cut-out bucket is the one the far leaves are drawn *solid* in
///   (`MeshBuffers::leaves_solid`), so past the see-through line every
///   chipped face would have turned into a square of the overlay's hole
///   colour; and it is a second quad a hair in front of the first, which is
///   the z-fight the whole mesh is written to avoid.
///
/// Chosen: **one bit and a sixteen-by-sixteen mask in the shader**, which
/// keeps each rock's colour (a cut in granite is granite) and costs a branch
/// on fragments that nearly never take it.
pub const CHIPPED_BIT: u32 = 1 << 28;
/// "This face is the top of open ground" -- a meadow, a beach, bare earth
/// (`FaceLayers::is_ground`). Must match `GROUND_UV_BIT` in shader.wgsl,
/// which lays the ground's own large-scale variation over such a face:
/// lusher and drier patches tens of blocks across, clover, thin turf, so
/// that a meadow seen from a hill is a meadow and not a board of identical
/// tiles (`ground_variation`).
///
/// **Bit 20 of the `uv` word, on a plain cell coordinate only.** A fine
/// coordinate has no bit to spare and water reads the word its own way, so
/// neither is marked: a part-dug block's faces and the sides of a lip are
/// not the open meadow, and the top of a lip is written as a plain
/// coordinate for exactly this reason (see the face loop).
///
/// **Marked after the faces are made, by layer** (`mark_ground`), not where
/// each face is made: the merge makes rectangles of many cells, a lone face
/// is made at three other places, and one pass over the upward bucket at
/// the end sees every one of them.
pub const GROUND_UV_BIT: u32 = 1 << 20;
/// "This is a plant growing out of the ground" -- a tuft, a flower, the
/// turf's own blades: everything in the sprite bucket that wears the
/// climate's tint. Must match `ROOTED_UV_BIT` in shader.wgsl. The meadow's
/// lush and dry patches move the climate of the turf, and a tuft standing
/// in a patch has to move with it, or a lush patch is drawn with the tufts
/// of a dry one -- the tuft and the turf are held to one green on purpose
/// (`a_tuft_of_tall_grass_is_the_same_green_as_the_turf_it_grows_out_of`).
pub const ROOTED_UV_BIT: u32 = 1 << 21;
/// "This face is the cut of a turf" -- an open side wearing the turf's side
/// picture (`ground::turf_riser` says which). Must match `CUT_UV_BIT` in
/// shader.wgsl, which hangs the mat's roots, moss and blades from the band
/// of humus under its top edge (`cut_fringe`): one strand a texel wide, each
/// as long as a hash of the world column it hangs in says, so two cuts side
/// by side are never one picture stamped twice. Marked by layer, after the
/// faces are made, as the ground is (`mark_ground`).
pub const CUT_UV_BIT: u32 = 1 << 22;
/// "This upward face wears its picture where it lies in the world": the
/// vertex shader takes the coordinate from the corner's own x and z instead
/// of from the cells in this word. Must match `WORLD_UV_BIT` in shader.wgsl.
///
/// **For the top of a lip (`TurfLip`), which is a sixteenth wide and has to
/// be the meadow.** It needs two things at once that the word had never
/// given one face: the ground's variation, which only a plain coordinate
/// can carry (`GROUND_UV_BIT`), and a place in the picture a sixteenth of a
/// cell from the next whole cell, which only a fine one can. Written as a
/// plain coordinate, the top of every lip wore the whole sixteen rows of
/// the meadow's picture squeezed into its one sixteenth -- and turned a
/// quarter on a lip along x -- which a sampler minifies sixteen to one
/// across the brow and not at all along it: a streaked, smeared line
/// laid along the top of every bank, step and pit, a hair above the grass
/// it was meant to continue ("на ребре земляного блока есть бортик -- у
/// него проблема с текстурой сверху"). With this bit the strip wears the
/// sixteenth of the picture that lies under it, as though the meadow's own
/// top went on a texel past its block, which is what the lip is.
///
/// **Rejected: a fine coordinate and no variation** -- the strip in the
/// picture's own green beside a meadow tinted lush or dry, a line drawn
/// along every bank the other way. **Rejected: the world coordinate for
/// every top of open ground** -- the same picture on a plain top, since no
/// ground turns its picture (`blocks::Definition::turns`), but every merged
/// rectangle of the world would then trust that, and a ground that one day
/// does turn would lose it without a word.
pub const WORLD_UV_BIT: u32 = 1 << 23;

#[cfg(test)]
thread_local! {
    /// Set by a tool to mesh on this thread without the lips, for the
    /// "before" of a picture taken in this binary
    /// (`ground_repro::what_a_cut_of_turf_looks_like`).
    pub(crate) static NO_TURF_LIPS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Set by a test about the lips themselves to mesh on this thread with
    /// them, as `PRIMITIVE_OPT_TURF_LIPS=1` draws them in the game: they are
    /// off unless asked for (`opt::turf_lips`).
    pub(crate) static TURF_LIPS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Set by a tool to mesh on this thread as the meadow was before its
    /// blades crossed the seams and before a lip's top wore the meadow's own
    /// texels -- the "before" of `seams_repro`, taken in the same binary.
    pub(crate) static SEAMS_AS_BEFORE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Set by a tool to mesh on this thread with the top of a lowered block
    /// of loose ground cut and chipped, as it was -- the "before" of
    /// `sand_lip_repro`, taken in the same binary.
    pub(crate) static GROUND_LIPS_AS_BEFORE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Set by a tool to mesh a part block's faces that stand inside its own
    /// cell as every other face is, culled by whatever is beside the cell --
    /// the "before" of `part_block_repro`, taken in the same binary.
    pub(crate) static PARTS_CULLED_AS_BEFORE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Set by a tool to mesh a fern's and a bracken's shapes standing still,
    /// as they did before their fronds could sway (`PART_UV_BIT`) -- the
    /// "before" of `break_repro`, taken in the same binary.
    pub(crate) static FERNS_STIFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// **The lip of a cut of turf**: the sod mat standing a sixteenth proud of
/// the face under it, with a few strands hanging from it.
///
/// **Drawn only with `PRIMITIVE_OPT_TURF_LIPS=1`** (`opt::turf_lips`). The
/// owner asked for voxels here, and then, seeing them along every bank from
/// a player's eye, for "the pixel 3D rims on blocks" to go: a mat a sixteenth
/// thick and its strands a texel square are a row of tiny cubes on the edge
/// of the block and teeth under it, and they read as a fault of the block
/// rather than as sod. The cut keeps its painted band and the strands the
/// shader hangs (`cut_fringe`), which is what a coarse chunk always drew.
/// The lips are still found and kept here, so the switch is the picture
/// before, from the same binary.
///
/// "The owner wants voxels, not just paint": the top sixteenth of the turf
/// overhangs the cut by a sixteenth, so the brow of every bank, pit and
/// whole step is a mat of grass over a darker face rather than a green
/// square on a brown one, and from its underside hang one to three strands a
/// sixteenth thick -- moss where the climate is wet, blades of grass on a
/// meadow, straw in the dry country (`push_turf_lip`).
///
/// **Inside the voxel grid, and outside the rules.** Every box is whole
/// sixteenths, as everything drawn is (`logic::voxel_grid`); the lip stands in
/// the open cell in front of the face, which the collider and the aim never
/// look at for drawing -- both ask `geometry::block_box`, and the block is the
/// whole cube it always was. A player pressed against the bank stands a third
/// of a block off it, so a sixteenth of mat is never inside the eye.
///
/// **No crack where it meets the meadow.** The lip is a model's box, grown by
/// `BITE` like every box, so its top overlaps the meadow's own top by a hair
/// instead of meeting it edge to edge: there is no T-junction between the
/// lip and a merged rectangle of turf to open a hole along the brow (the
/// "white dots" `direct_marks` exists for), because the two never share an
/// edge.
///
/// **Only in a fine chunk.** A sixteenth is half a pixel at thirty blocks and
/// nothing past it, and a coarse chunk is ground a long way off; there the
/// painted band is the whole of the cut (`cut_fringe`). Measured: a chunk of
/// the downs has a dozen cells of cut against five hundred risers, so the
/// lips are a few hundred triangles where the chunk is nine thousand.
#[derive(Clone, Copy, Debug)]
struct TurfLip {
    /// The cell, as the chunk counts it.
    at: [i32; 3],
    /// ...and as the world does, for the strands' hash.
    world: [i32; 3],
    /// Which face of the cell is the cut.
    face: usize,
    /// The turf whose mat it is.
    id: BlockId,
    /// The light of the open cell in front of the face.
    light: u8,
    /// The climate's tint of the turf.
    tint: u32,
    /// For a lip along an x face: whether the turf is open to the air along
    /// z at each end, -z and +z. See `push_turf_lip` for what that closes.
    open_ends: [bool; 2],
    /// What the year has made of its column (`engine::year`): a lip of an
    /// autumn meadow is straw like the meadow.
    year: crate::engine::year::Pick,
    /// Whether snow lies on the turf (`Turn::Snowed`): the mat proud of the
    /// cut is under it too, its top white and its front capped.
    snowed: bool,
}

// ---- what a *water* vertex puts in the coordinate word ----
//
// **A translucent face reads `uv` its own way, and it has to.** The tint
// byte used to carry the depth of the column under a water lid, which left
// nowhere to say what *kind* of water it is -- so every sea, marsh and
// glacier lake in the world was the one blue its picture happens to be.
//
// The byte cannot hold a climate either, and the arithmetic says why
// rather than the taste. The water palette runs from a marsh brown to an
// open blue: a fifteen-step axis, which is what the foliage tint uses and
// is invisible *there*, moves the blue channel by a seventh of that range
// per step -- linear 0.02 on a colour whose blue is 0.02, which is a
// visible band drawn across a marsh every dozen blocks. The grass gets
// away with fifteen because its palette is a hue shift over a green
// picture; the water's palette is the whole colour. It wants some
// thirteen bits, and the coordinate word has them spare.
//
// It has them spare because **water is the one thing the mesher never
// merges** (see `MERGE_COPLANAR_FACES` and the note on `water_depth` in
// shader.wgsl), so its texture coordinate is nought or one cell and needs
// a bit, not five -- and the one fraction it ever wants is where a
// shallow or sloped surface cuts its own side (`liquid_crop`), which is
// eight bits of a cell rather than the fourteen a model's box takes.
//
// ```text
// bit  0        u: 0 or 1 cell
// bits 1..8     v, in 255ths of a cell (0 or 255 unless the side is cut)
// bits 9..13    cells of water under this face, and only under a lid
// bits 14..27   the water's climate (`water::WaterTint::code`)
// bit  28       spare
// bits 29..30   the layer's tenth and eleventh bits, as everywhere
// bit  31       always nought: a water face is never a fine coordinate
// ```
//
// Must match the `translucent` arm of `terrain_vertex` in shader.wgsl.
const WATER_V_SHIFT: u32 = 1;
/// v in 255ths, which is a sixteenth of a texel on the sixteen-texel grid
/// every picture in this game is drawn on -- the same resolution
/// `FINE_UNITS` gives a model's face, in a third of the bits.
const WATER_V_UNITS: f32 = 255.0;
const WATER_V_MASK: u32 = 255;
const WATER_DEPTH_SHIFT: u32 = 9;
const WATER_DEPTH_MASK: u32 = 31;
const _: () = assert!(MAX_WATER_DEPTH <= WATER_DEPTH_MASK);
/// Where the water's climate sits, and how wide it is.
///
/// Fourteen bits, spent as sixty-four steps of how cold the water is and
/// two hundred and fifty-six of what is suspended in it -- see
/// `water::WaterTint::code` for why the grid is not square. At that
/// spacing one step moves the picture by a thousandth of a channel, which
/// is well under the dither already in `terrain/water.png`.
pub(crate) const WATER_CLIMATE_SHIFT: u32 = 14;
pub(crate) const WATER_CLIMATE_MASK: u32 = (1 << 14) - 1;

/// **The chip picture**, drawn on the texel grid every picture in the game is
/// drawn on: the strokes of a pick down the face, each a dark groove with a
/// pale fresh edge on its lit side, and a few pits where a point went in.
/// `#` is a groove, `+` a fresh edge, `o` a pit and `.` the stone as it was.
///
/// The shader carries the same picture as sixteen numbers (`CHIP_ROWS`, two
/// bits a texel); `the_chip_picture_in_the_shader_is_the_one_drawn_here`
/// holds the two together, so this drawing is the one to edit -- and then
/// the numbers in the shader, which the test prints the right ones for.
/// Compiled for the tests only: nothing at run time reads it, the shader
/// does.
#[cfg(test)]
pub const CHIP_MARKS: [&str; 16] = [
    "...+.........+..",
    "..+#....o...+#..",
    "...#+.......#+..",
    "....#........#..",
    "....+#.......+#.",
    ".o...#...+....#.",
    ".....#+.+#....+.",
    "......#.#.......",
    "..+...+#+...o...",
    ".+#....#........",
    "..#+.........+..",
    "...#.....o..+#..",
    "...+#.......#+..",
    "....#...+...#...",
    "....#+.+#...+...",
    ".....#.#........",
];

/// [`CHIP_MARKS`] as the shader reads it: one number a row, two bits a texel
/// from the left, 0 for untouched, 1 for a groove, 2 for a fresh edge and 3
/// for a pit.
#[cfg(test)]
pub fn chip_rows() -> [u32; 16] {
    std::array::from_fn(|row| {
        CHIP_MARKS[row].bytes().enumerate().fold(0u32, |word, (column, texel)| {
            let code = match texel {
                b'#' => 1,
                b'+' => 2,
                b'o' => 3,
                _ => 0,
            };
            word | (code << (column * 2))
        })
    })
}
/// Where `v` starts in a fine coordinate; `u` is the fourteen bits below.
/// Must match `FINE_V_SHIFT` in shader.wgsl.
///
/// It was fifteen, and gave a bit to the texture layer (`LAYER_TOP_SHIFT`).
const FINE_V_SHIFT: u32 = 14;
/// One fine coordinate: 0..=16383 256ths, which is 63 pictures -- more
/// than any model face will ever be wide, and twice `MAX_RUN`, the widest
/// a part-height side merges to.
const FINE_MASK: u32 = (1 << FINE_V_SHIFT) - 1;
/// Steps of a fine coordinate per picture. Must match `FINE_UNITS` in
/// shader.wgsl.
pub(crate) const FINE_UNITS: f32 = 256.0;

/// Set in a plain (not fine) `Vertex::uv` when the coordinate is **a place
/// inside one picture that the wind may still move**: `u` in the seven bits
/// from nought and `v` in the seven above them, in [`PART_UNITS`]ths of a
/// picture, and the reach where a plain coordinate keeps it
/// (`sway::SWAY_SHIFT`). Must match `PART_UV_BIT` in shader.wgsl.
///
/// **Written for the fern** ("у папоротника не анимируется верхняя часть").
/// A frond wears exactly the piece of its picture under it, which only a
/// fine coordinate could say, and a fine coordinate fills the word to bit 27
/// -- so the reach had nowhere to go, `Vertex::swaying` left it off, and a
/// bracken's stalk bent in the wind under fronds that stood still. A frond
/// never needs more than its one picture, so seven bits an axis is room
/// enough, and the reach keeps its own five.
///
/// Rejected: **the reach in the fine word's top bits**, flagged by
/// `CHIPPED_BIT` -- one bit with two meanings that only the pass could tell
/// apart; and **a coarser fine coordinate for everything** -- every model
/// in the game would lose the precision it was made for, for one plant.
pub const PART_UV_BIT: u32 = 1 << 24;
/// Steps of a part coordinate per picture: a quarter of a texel, which is
/// as fine as a frond's outline is drawn (`plant_model::FROND_OUTLINE`, in
/// half texels at the rachis and thirds down it). Must match `PART_UNITS`
/// in shader.wgsl.
pub(crate) const PART_UNITS: f32 = 64.0;
/// Where `v` starts in a part coordinate. Must match shader.wgsl.
const PART_V_SHIFT: u32 = 7;
const PART_MASK: u32 = (1 << PART_V_SHIFT) - 1;

/// The longest run a merged rectangle may cover, in cells.
///
/// The far corner of a rectangle carries its own length as a texture
/// coordinate, and `UV_MASK` is the largest number that fits -- so this
/// is not a tuning knob, it is the field's size said out loud. A longer
/// run does not fail: it is silently clamped by `Vertex::tinted` and the
/// picture on it stops lining up with the blocks it covers, which is
/// exactly the sort of fault nothing reports.
///
/// Sixteen cells is the most a horizontal plane can offer anyway; only
/// the four sideways face directions, which grow along the chunk's
/// sixty-four blocks of height, ever meet this.
const MAX_RUN: usize = UV_MASK as usize;

// **Merged rectangles are not grown past their edges, and the attempt
// to grow them is written down here because it very nearly worked.**
//
// Greedy merging makes T-junctions by construction: a rectangle four
// cells wide meets, along one edge, two rectangles two cells wide, and
// the point where those two meet lies in the middle of the long one's
// edge without being a corner of it. The two edges are one line in exact
// arithmetic and two lines in `f32`, and where they differ the
// rasteriser's fill rule can award the pixel to neither triangle. What
// comes through the hole is the sky -- the face under a lawn is culled,
// so there is nothing else behind it. Single white dots at block joins,
// coming and going as the camera turns.
//
// The cure was to let neighbours overlap instead of meeting: three bits
// here saying which corner of the rectangle a vertex is, and a
// three-quarter-pixel growth applied after the projection in
// `shader.wgsl`, with the texture coordinate growing to match. It closed
// the holes -- 12 leaked pixels to 0 in `the_meadow_that_leaks_sky`.
//
// **And it drew a dark line along every rectangle boundary.** A grown
// quad carries its coordinate past the edge of its own tile, and the
// sampler's `AddressMode::Repeat` -- which is what tiles a picture
// across a merged rectangle in the first place -- wraps that to the
// *opposite* edge of the picture. The sliver of overlap is therefore
// painted with the wrong part of the texture. On ice, a smooth bright
// material, that is a grid of dark lines across a frozen lake; it went
// unnoticed at first only because the per-block shade variation was
// laying a chequerboard over the same surface and hiding it (see
// `types::is_one_sheet`, which is the other half of that report).
//
// There is no cheap version of the cure that does not do this. Clamping
// the coordinate inside the tile stretches the picture instead, which is
// the fault `a_block_wears_its_own_shade_however_many_blocks_the_quad_
// covers` catches; growing the position without the coordinate stretches
// it too. The textbook cure -- splitting the long rectangle at every
// point a neighbour's corner touches it -- undoes most of what merging
// is for, and merging is worth 10% to 61% of the quads in a chunk.
//
// So the dots stay, and they are rare: eleven in thirty frames of a
// sweep, every one of them within ten pixels of the horizon. A line
// across every sheet of ice is worse than that.

/// **Whether coplanar faces are merged into rectangles.**
///
/// The one line to turn off. Set it to `false` and every face is emitted
/// on its own again, exactly as before merging existed: the emit path
/// for a single face was kept rather than expressed as a merge of one,
/// so "off" is genuinely the old behaviour and not a degenerate case of
/// the new one. A merged mesh is a large change to the thing every frame
/// draws, and the way to answer "is the merge doing this?" a fortnight
/// from now should be a rebuild, not a revert.
///
/// Off costs nothing at the other end: an unmerged face spans one cell,
/// so its coordinate is a zero or a one and the shader's five-bit read
/// returns what the two-bit read used to.
// **On, and it cracks the terrain. Both halves of that are measured,
// and the second half is why the first one cannot simply be flipped.**
//
// The player's report is white specks on the edges of blocks, appearing
// and vanishing as the camera turns. Three attempts to photograph it
// failed and every one failed the same way: they asked "what is not
// terrain", and most of what is not terrain is *supposed* not to be.
// An offscreen repro counted the sky. A camera sweep counted gaps in a
// leaf canopy, and the text of the debug panel. A magenta backdrop on
// stepped ground counted the background around the staircase.
//
// What worked is `FrameParams::speck_hunt`: the game itself, every
// terrain fragment forced to flat black, the alpha cut-out switched off
// so a canopy is a solid silhouette, water opaque, and no sky, hand,
// particles or interface drawn at all, on a white clear. A white pixel
// is then a hole and there is nothing else it can be. Sixty frames a
// fifth of a degree apart, looking down at plain ground:
//
// * merged, uncut:  **15 white pixels**, in 13 of the 60 frames;
// * cut:            **0**.
//
// That was looking down, where the fault is rare. Looking *along* the
// ground -- which is how a player looks -- is where the count lives.
// Painted by face direction, one seat, thirty frames, the near field,
// counted against the same sweep with the merge switched off so that a
// ledge seen edge-on is not blamed on the merge: cracks that exist
// *only* with the merge on --
//
// * no cutting:                                     34
// * cut against the rectangles of one plane:        26
// * cut against the rectangles of the whole chunk:  27
// * ...and a grid of every fourth cell on the seam: 27
// * ...and the neighbour's block and light changes: 27
// * cut against the unevenly lit faces as well:     **0**
//
// The last line is `direct_marks` in `build_mesh`. Every crease, step
// and wall-foot is a face lit unevenly at its corners, drawn as itself
// and never in the rectangle list; its corners were the ones landing on
// the long rectangles beside it. Everything about the chunk seam was
// measured, changed nothing, and is written up at `mark_corners`.
//
// What is left -- eighteen pixels in those thirty frames -- is there
// with the merge off too, at the same pixels: geometry a pixel wide
// seen edge-on, the floor of any voxel picture drawn without
// anti-aliasing. Not a crack.
//
// **The cost, from one binary in one sitting**, at a render distance of
// twenty-four. Closing the junctions by *cutting* rectangles into
// smaller ones cost about a fifth of the frame: 306 fps against
// 336-390, the GPU at 2.38 ms against 1.90-1.98, because every cut was
// two more triangles and put a new corner on the far edge for the next
// rectangle to be cut by. Closing them by *inserting the vertex into
// the edge* (`triangulate_edged_rect`) costs a third of that: on the
// same seat, 637 000 triangles against 538 000 with the junctions left
// open and 750 000 with the cutting, the solid pass at 0.84 ms against
// 0.76 and 0.98, and the same eighteen near-field pixels as the
// no-merge control -- none of them the merge's. The terrain arena is
// 167 MB either way. On the three benchmark seeds the merge keeps 3%,
// 38% and 0% of what it could save: natural terrain is mostly crease,
// and a crease cannot be one rectangle without a crack. A flat roof is
// still one quad, and `every_face_the_world_shows_is_drawn_exactly_once`
// says no face is lost on the way.
//
// **Why the switch cannot simply be turned off instead:** it was tried,
// and the terrain arena asked the driver for 335544320 bytes against a
// maximum buffer size of 268435456 --
//
// ```text
// In Device::create_buffer, label = `terrain vertex arena`
// Buffer size 335544320 is greater than the maximum buffer size (268435456)
// ```
//
// -- and the game did not start. The merge is what keeps a chunk's
// geometry inside one buffer at all.
//
// The cure that was tried and backed out -- growing quads by a hair in
// screen space -- is written up at `Vertex::tinted`: it stretched the
// texture, and past a tile edge `AddressMode::Repeat` wrapped and drew
// a dark line along every merged rectangle.
pub const MERGE_COPLANAR_FACES: bool = true;

/// Steps per climate axis in a packed tint. See `pack_tint`.
const TINT_LEVELS: u32 = 15;

/// Where the tint byte stops meaning a climate and starts meaning what is
/// *on* a surface: soot, three stages of it, at `SURFACE_TINT_BASE + 1..=3`,
/// ash dug into a furrow at `SURFACE_TINT_BASE + 4`, and a board's four
/// stages of weather at `SURFACE_TINT_BASE + 5..=8`.
///
/// **The byte and not a new vertex field**, because the byte had room: a
/// climate takes codes 1..=225, and 226 and up have meant nothing since the
/// texture crops moved to `FINE_UV_BIT`. And **not a picture per stage**:
/// three stages of soot on six materials is eighteen layers of an atlas that
/// counts every one (`texture::terrain_limits`), for what is one colour laid
/// over the picture the block already has. The shader applies a surface
/// tint to the whole texel, where a climate tint is weighed by how green the
/// texel is -- soot is on the stone as much as on the moss.
pub const SURFACE_TINT_BASE: u32 = 226;

/// The surface tint of moss on a stone or a trunk: `SURFACE_TINT_BASE + 9`,
/// the next code after a board's weather. **A tint, not a picture per mossy
/// block**, for soot's reason: moss is a green laid over the stone the block
/// already is, and the stone showing through is what says which rock it is.
pub const MOSS_TINT: u32 = SURFACE_TINT_BASE + 9;

/// The surface tint a block wears, or `None`: soot on a ceiling over a
/// hearth (`wildfire::soot`), ash dug into tilled earth
/// (`wildfire::is_dressed`), or a board's years in the rain
/// (`weathering::weathering`) at `SURFACE_TINT_BASE + 5..=8`.
///
/// **Weather is a tint for soot's reason**: four stages on eight boards is
/// thirty-two layers of an atlas for what is one colour laid over the
/// board's own grain -- and the grain showing through the grey is what
/// says it is still the same board.
#[inline]
pub fn surface_tint(id: BlockId) -> Option<u32> {
    let soot = primitive_shared::wildfire::soot(id);
    if soot > 0 {
        return Some(SURFACE_TINT_BASE + u32::from(soot));
    }
    let weather = primitive_shared::weathering::weathering(id);
    if weather > 0 {
        return Some(SURFACE_TINT_BASE + 4 + u32::from(weather));
    }
    // A tired furrow (`wildfire::is_tired`) is pale and dry: the colour a
    // cropped-out field goes, and the only way a player can tell which
    // furrows want a rest without hoeing them to find out.
    if primitive_shared::wildfire::is_tired(id) {
        return Some(TIRED_FURROW_TINT);
    }
    primitive_shared::wildfire::is_dressed(id).then_some(SURFACE_TINT_BASE + 4)
}

/// The surface tint of a cropped-out furrow: `SURFACE_TINT_BASE + 10`, the
/// next code after moss. The shader's arm for it comes before the weather's,
/// which would otherwise take every code from five up.
pub const TIRED_FURROW_TINT: u32 = SURFACE_TINT_BASE + 10;
// The code travels in a byte of the vertex; one past it would draw as a
// climate tint on some other block.
const _: () = assert!(TIRED_FURROW_TINT <= 255);

/// **A quad that lies flush on a face that is drawn under it**: untinted, and
/// pulled toward the eye in depth by the vertex shader (`DECAL_DEPTH` in
/// `shader.wgsl`) so it wins the depth test against the face it lies on
/// without being lifted off it. Leaf litter, whose holes show the turf under
/// it ("опавшую листву сделай прозрачной").
///
/// **Three ways to keep two coplanar surfaces from fighting were weighed:**
///
/// * *A lift* -- the fiftieth of a block the litter had once, and the
///   pebble has. It is a height, and a height is seen: the litter read as a
///   sheet hovering over the ground, which is why its holes were painted
///   over and the face under it dropped. Smaller does not help, because the
///   depth buffer's grain grows with the square of the distance: what is
///   invisible up close is not enough at forty blocks.
/// * *A depth bias on the pipeline* (`DepthBiasState`), as the cracks have.
///   The litter is drawn by the same draw as the leaves and the tufts -- one
///   range of the chunk's indices, one indirect draw -- and a bias there
///   would pull every leaf and blade toward the eye too, or split every
///   chunk's cut-out draw in two to spare them.
/// * **A nudge in the vertex shader, chosen**: the clip-space depth of these
///   vertices only, by a fixed share of the depth range -- the unit a
///   polygon offset works in, so it is the same number of the buffer's steps
///   at every distance -- asked for by a code in the tint byte, which had
///   room (`SURFACE_TINT_BASE`) and which litter never needed: its wood is
///   in its picture (`texture::wood_icon`), not in a tint.
pub const DECAL_TINT: u32 = 255;
const _: () = assert!(DECAL_TINT > TIRED_FURROW_TINT);

/// Packs a climate into the byte the shader turns into a colour.
///
/// Zero means "not foliage, do not tint", which is why the two axes get
/// fifteen steps each rather than sixteen: `1 + t*15 + h` runs 1..=225,
/// leaving the code that means *untinted* outside the range instead of
/// spending a whole bit on a flag the vertex had no room for.
///
/// Fifteen steps is coarser than the eye can resolve here. Neighbouring
/// columns nearly always land in the same bucket, and one step is under
/// 7% of a palette that spans straw to swamp-green -- so the terrain
/// shades continuously and a boundary between two buckets is a change no
/// larger than the dithering already in the textures.
#[inline]
pub fn pack_tint(temperature: f32, humidity: f32) -> u32 {
    let quantise = |v: f32| (v.clamp(0.0, 1.0) * (TINT_LEVELS - 1) as f32).round() as u32;
    1 + quantise(temperature) * TINT_LEVELS + quantise(humidity)
}

// **The tint byte used to carry texture crops above 225**, a five-by-five
// grid of power-of-two sizes that a small face showed the top-left corner
// of its picture by. It could not say six sixteenths, so a bed's sides
// wore eight rows squeezed into six, and it could only ever take a
// picture's corner. A small face carries a real place in the picture now
// (`FINE_UV_BIT`), and the byte is a foliage tint and nothing else. What
// that crop taught still stands in `with_fine_uv`'s callers: a material is
// cut and a picture with a feature in it is not (`animal_model::Skin::tiles`).

impl Vertex {
    /// Location 2 is the per-draw chunk offset and belongs to the
    /// instance buffer, which is why the coordinate is location 3 rather
    /// than filling the gap. Renumbering would have meant editing every
    /// shader that reads the instance attribute for no gain.
    pub const ATTRS: [wgpu::VertexAttribute; 3] = wgpu::vertex_attr_array![
        0 => Float32x3,
        1 => Uint32,
        3 => Uint32,
    ];

    /// Builds a vertex from the four things the mesher actually knows.
    ///
    /// `uv` components are whole numbers of cells: 0.0 or 1.0 for a
    /// single face, up to `MAX_RUN` for a merged rectangle. Anything
    /// between is rounded, because a coordinate that is not a cell
    /// boundary cannot be expressed -- and nothing produces one, since
    /// every quad this format carries is mapped corner to corner.
    pub fn new(position: [f32; 3], uv: [f32; 2], tex_layer: u32, light: u32) -> Self {
        Self::tinted(position, uv, tex_layer, light, 0)
    }

    /// The same, with a foliage tint from `pack_tint`.
    pub fn tinted(
        position: [f32; 3],
        uv: [f32; 2],
        tex_layer: u32,
        light: u32,
        tint: u32,
    ) -> Self {
        // The clamp is the last line of defence and is meant never to
        // fire: silently shortening a coordinate leaves a quad whose
        // picture no longer covers the blocks it is drawn over, and
        // nothing downstream can tell. `MAX_RUN` keeps the mesher on the
        // right side of it; the assertion is what says so in a test run.
        debug_assert!(
            uv[0] <= UV_MASK as f32 && uv[1] <= UV_MASK as f32,
            "a quad asked for {uv:?} cells of texture, which does not fit in five bits"
        );
        debug_assert!(
            tex_layer < MAX_TEXTURE_LAYERS,
            "layer {tex_layer} does not fit in the vertex's eleven bits"
        );
        let u = (uv[0].round().max(0.0) as u32).min(UV_MASK);
        let v = (uv[1].round().max(0.0) as u32).min(UV_MASK);
        Self {
            position,
            packed: (light & PACKED_LIGHT_MASK)
                | ((tex_layer & 0xFF) << LAYER_SHIFT)
                | (((tex_layer >> 8) & 1) << LAYER_HIGH_SHIFT)
                | ((tint & 0xFF) << TINT_SHIFT),
            uv: u | (v << V_SHIFT) | (((tex_layer >> 9) & 0b11) << LAYER_TOP_SHIFT),
        }
    }

    /// The same vertex, wearing a place inside one picture that the wind may
    /// still bend (`PART_UV_BIT`): `uv` in pictures, nought to one. Call
    /// `swaying` after it, as on a plain coordinate.
    pub fn with_part_uv(mut self, uv: [f32; 2]) -> Self {
        let part = |c: f32| ((c * PART_UNITS).round().max(0.0) as u32).min(PART_MASK);
        self.uv = (self.uv & LAYER_TOP_MASK) | PART_UV_BIT | part(uv[0]) | (part(uv[1]) << PART_V_SHIFT);
        self
    }

    /// The same vertex, wearing a place in the picture instead of a count
    /// of cells: `uv` in pictures, so 0.5 is half way across.
    ///
    /// For every face that is not a whole cell -- a model's box, the side of
    /// a part-height block -- so that it shows the piece of the picture
    /// under it at one texel to a sixteenth. See `FINE_UV_BIT`. Below zero
    /// is clamped: nothing asks for it but a box grown past its cell by
    /// `BITE`, a three-hundredth of a texel.
    pub fn with_fine_uv(mut self, uv: [f32; 2]) -> Self {
        let fine = |c: f32| ((c * FINE_UNITS).round().max(0.0) as u32).min(FINE_MASK);
        // The layer's top bits share this word and are kept: overwriting it
        // whole would draw layer 1500 as layer 476 on every model face.
        self.uv = (self.uv & LAYER_TOP_MASK) | FINE_UV_BIT | fine(uv[0]) | (fine(uv[1]) << FINE_V_SHIFT);
        self
    }

    /// **The coordinate word a face of water carries**, which is not the
    /// one anything else carries: its place in the picture, what colour
    /// the water is, and how much of it stands under this face.
    ///
    /// `cells` is nought on everything but a lid -- see
    /// `liquid_depth_below` for why a wall of a waterfall must not be
    /// handed the depth of the pool it falls into. See the bit table at
    /// [`WATER_CLIMATE_SHIFT`] for the rest.
    pub fn liquid(mut self, uv: [f32; 2], climate: u32, cells: u32) -> Self {
        debug_assert!(
            (0.0..=1.0).contains(&uv[0]) && (0.0..=1.0).contains(&uv[1]),
            "a face of water covering {uv:?} cells -- liquids are never merged"
        );
        debug_assert!(climate <= WATER_CLIMATE_MASK, "a water climate of {climate}");
        debug_assert!(cells <= WATER_DEPTH_MASK, "{cells} cells of water do not fit in five bits");
        // The layer's top bits share this word and are kept, exactly as
        // `with_fine_uv` keeps them: overwriting the word whole would draw
        // layer 1500 as layer 476.
        self.uv = (self.uv & LAYER_TOP_MASK)
            | u32::from(uv[0] >= 0.5)
            | (((uv[1] * WATER_V_UNITS).round().clamp(0.0, WATER_V_UNITS) as u32) << WATER_V_SHIFT)
            | (cells << WATER_DEPTH_SHIFT)
            | (climate << WATER_CLIMATE_SHIFT);
        self
    }

    /// Marks a cropped face as the cut face of a part-dug block. See
    /// [`CHIPPED_BIT`]; after `with_fine_uv`, which writes the whole word.
    pub fn chipped(mut self) -> Self {
        debug_assert!(self.uv & FINE_UV_BIT != 0, "a chip mark on a face with no fine coordinate");
        self.uv |= CHIPPED_BIT;
        self
    }

    /// Marks how far this corner stands above its root, for the wind
    /// (`engine::sway`), and whether it is one of the turf's blades
    /// (`sway::COVER_BIT`). `bits` is what `sway::reach_bits` gave.
    ///
    /// **Only on a plain cell coordinate.** The fine coordinate and water
    /// both use the bits the reach sits in, and neither is anything a wind
    /// should move -- a model's box, a pool's face -- so the mark is not
    /// written on them rather than written and misread.
    pub fn swaying(mut self, bits: u32) -> Self {
        if self.uv & FINE_UV_BIT == 0 && self.packed & TRANSLUCENT_BIT == 0 {
            self.uv |= bits;
        }
        self
    }

    /// Names the cell this corner's plant is rooted in, whose corner is
    /// `root` (x and z, local), so the wind reads one phase for the whole
    /// plant (`sway::ANCHOR_SHIFT`). On the same coordinates `swaying` is.
    pub fn anchored(mut self, root: [f32; 2]) -> Self {
        if self.uv & FINE_UV_BIT == 0 && self.packed & TRANSLUCENT_BIT == 0 {
            self.uv |= crate::engine::sway::anchor_bits(root, [self.position[0], self.position[2]]);
        }
        self
    }

    /// The decoders, mirroring what the shader does. Used by the tests
    /// that check the packing round-trips -- a silent mismatch here
    /// shows up as the whole world wearing the wrong textures.
    #[allow(dead_code)]
    pub fn uv(&self) -> [f32; 2] {
        if self.packed & TRANSLUCENT_BIT != 0 {
            return [
                (self.uv & 1) as f32,
                ((self.uv >> WATER_V_SHIFT) & WATER_V_MASK) as f32 / WATER_V_UNITS,
            ];
        }
        if self.uv & FINE_UV_BIT != 0 {
            return [
                (self.uv & FINE_MASK) as f32 / FINE_UNITS,
                ((self.uv >> FINE_V_SHIFT) & FINE_MASK) as f32 / FINE_UNITS,
            ];
        }
        if self.uv & PART_UV_BIT != 0 {
            return [
                (self.uv & PART_MASK) as f32 / PART_UNITS,
                ((self.uv >> PART_V_SHIFT) & PART_MASK) as f32 / PART_UNITS,
            ];
        }
        [
            (self.uv & UV_MASK) as f32,
            ((self.uv >> V_SHIFT) & UV_MASK) as f32,
        ]
    }

    #[allow(dead_code)]
    pub fn tex_layer(&self) -> u32 {
        ((self.packed >> LAYER_SHIFT) & 0xFF)
            | (((self.packed >> LAYER_HIGH_SHIFT) & 1) << 8)
            | (((self.uv >> LAYER_TOP_SHIFT) & 0b11) << 9)
    }

    #[allow(dead_code)]
    pub fn tint(&self) -> u32 {
        self.packed >> TINT_SHIFT
    }

    /// The water's climate and the cells of it under this face. See
    /// [`WATER_CLIMATE_SHIFT`]; meaningless on anything not translucent.
    #[allow(dead_code)]
    pub fn water(&self) -> (u32, u32) {
        (
            (self.uv >> WATER_CLIMATE_SHIFT) & WATER_CLIMATE_MASK,
            (self.uv >> WATER_DEPTH_SHIFT) & WATER_DEPTH_MASK,
        )
    }

    #[allow(dead_code)]
    pub fn light(&self) -> u32 {
        self.packed & LIGHT_MASK
    }

    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Vertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &Self::ATTRS,
        }
    }

    /// Where the chunk this vertex belongs to actually is, as one value
    /// per draw rather than one per vertex.
    ///
    /// **This is what makes a vertex position a small number.** A vertex
    /// used to carry its absolute place in the world, and an `f32` a
    /// million blocks from the origin has about six centimetres between
    /// one representable value and the next -- so out where players
    /// actually go the mesh itself was quantised, block faces no longer
    /// met, and the whole world shimmered as the camera moved. Now a
    /// vertex says where it is *inside its chunk*, which is a number
    /// between -1 and 17, and this says where the chunk is relative to
    /// the camera. Both stay small, and small is exact.
    ///
    /// An instance attribute rather than a uniform because the terrain
    /// is already one `draw_indexed` per chunk out of shared buffers:
    /// the draw call selects the instance, so the offset costs one
    /// buffer bind for the whole world and no extra state per chunk.
    pub const INSTANCE_ATTRS: [wgpu::VertexAttribute; 1] =
        wgpu::vertex_attr_array![2 => Float32x4];

    pub fn instance_layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<[f32; 4]>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &Self::INSTANCE_ATTRS,
        }
    }
}

#[inline]
pub fn pack_light(sky: u8, block: u8, ao: u8, face: u8) -> u32 {
    (sky.min(15) as u32)
        | ((block.min(15) as u32) << 4)
        | ((ao.min(3) as u32) << 8)
        | ((face.min(5) as u32) << 10)
}

/// Which way each of the six faces of `faces()` looks: the axis and the
/// sign of its outward normal, in the same order. A face is a back face
/// from any eye on the other side of its plane along that axis, which is
/// all the renderer needs to leave a whole group of them out -- see
/// `renderer::solid_ranges_facing`. Kept as a table rather than read
/// out of `faces()` because it is consulted for every chunk of every
/// frame, and a test holds the two together.
pub const FACE_OUTWARD: [(usize, i32); 6] = [(1, 1), (1, -1), (0, 1), (0, -1), (2, 1), (2, -1)];

pub struct Face {
    pub corners: [[f32; 3]; 4],
    /// Offset to the cell this face looks into.
    neighbor: [i32; 3],
    /// Index of the axis the normal runs along (0 = x, 1 = y, 2 = z).
    normal_axis: usize,
}

/// Texture coordinates for one corner of one face.
///
/// **This used to be a single shared `FACE_UVS` array applied to every
/// face.** Because each face lists its corners in its own winding order,
/// the same four UVs landed on different corners per face -- so side
/// textures came out rotated 90 degrees and some were mirrored. With a
/// uniform stone texture nobody notices; with a grass side texture the
/// green strip ends up running vertically.
///
/// The rule: `v = 0` is the top of the image, so on any vertical face
/// `v` must follow `1 - y`. `u` must increase to the right *as seen from
/// outside the block*, which is a different world axis for each face:
///
/// | face | outside observer looks along | their right | u    | v     |
/// |------|------------------------------|-------------|------|-------|
/// | +Y   | -Y (down)                    | +X          | x    | z     |
/// | -Y   | +Y (up)                      | +X          | x    | 1 - z |
/// | +X   | -X                           | -Z          | 1 - z| 1 - y |
/// | -X   | +X                           | +Z          | z    | 1 - y |
/// | +Z   | -Z                           | +X          | x    | 1 - y |
/// | -Z   | +Z                           | -X          | 1 - x| 1 - y |
#[inline]
pub fn face_uv(face_index: usize, corner: [f32; 3]) -> [f32; 2] {
    let [x, y, z] = corner;
    match face_index {
        0 => [x, z],             // +Y top
        1 => [x, 1.0 - z],       // -Y bottom
        2 => [1.0 - z, 1.0 - y], // +X east
        3 => [z, 1.0 - y],       // -X west
        4 => [x, 1.0 - y],       // +Z south
        _ => [1.0 - x, 1.0 - y], // -Z north
    }
}

/// Which axis of the cube each half of `face_uv`'s answer reads, and
/// whether it reads it backwards.
///
/// `face_uv` is written as six literal expressions because that is the
/// clearest way to say what a block face's texture does. A *merged*
/// rectangle needs the same six answers scaled -- tile `w` times along
/// one axis and `h` along the other -- and scaling a literal is not
/// something a literal supports. This is the same table said in a form
/// arithmetic can use, and `face_uv_agrees_with_its_own_axis_table`
/// holds the two to each other.
const UV_SOURCE: [[(usize, bool); 2]; 6] = [
    [(0, false), (2, false)], // 0 +Y: [x, z]
    [(0, false), (2, true)],  // 1 -Y: [x, 1 - z]
    [(2, true), (1, true)],   // 2 +X: [1 - z, 1 - y]
    [(2, false), (1, true)],  // 3 -X: [z, 1 - y]
    [(0, false), (1, true)],  // 4 +Z: [x, 1 - y]
    [(0, true), (1, true)],   // 5 -Z: [1 - x, 1 - y]
];

/// `face_uv` for a quad that spans more than one cell.
///
/// `extent` is how many cells the quad covers along each axis; the one
/// along the face normal is never read, because a face's texture never
/// depends on the direction it faces. With every extent at one this
/// returns exactly what `face_uv` returns, which is the property the
/// tests pin.
#[inline]
fn spanning_uv(face_index: usize, corner: [f32; 3], extent: [f32; 3]) -> [f32; 2] {
    UV_SOURCE[face_index].map(|(axis, flipped)| {
        let along = if flipped { 1.0 - corner[axis] } else { corner[axis] };
        along * extent[axis]
    })
}

/// Turns a face's texture a quarter turn at a time.
///
/// **Why this is free.** A block face is mapped corner to corner, so the
/// four texture coordinates on it are the four corners of the unit
/// square -- and a quarter turn maps that set of four to itself. The
/// rotated coordinate is therefore still nothing but zeroes and ones,
/// which is exactly what the two bits in the vertex can hold. Nothing
/// grows, no second texture is needed, and the mesher was already
/// writing the corners out one at a time: *which* corner gets which
/// coordinate is a choice rather than a computation.
///
/// **Why bother.** A 16x16 texture stamped across a hillside is a grid,
/// and the eye picks a grid out from much further away than it picks out
/// any single texture -- so a cliff face reads as wallpaper long before
/// you can see what the wallpaper is of. Turning each face by a hash of
/// where it is breaks the repeat without touching the art.
///
/// Only for faces whose texture has no up: see `types::texture_turns`,
/// which is where that decision lives, because it is a property of the
/// block rather than of the mesher.
#[inline]
pub fn turned_uv(uv: [f32; 2], turn: u32) -> [f32; 2] {
    let [u, v] = uv;
    match turn & 3 {
        1 => [v, 1.0 - u],
        2 => [1.0 - u, 1.0 - v],
        3 => [1.0 - v, u],
        _ => uv,
    }
}

/// Face order must match `FACE_NORMALS` in shader.wgsl.
pub fn faces() -> [Face; 6] {
    [
        // 0: +Y top
        Face {
            corners: [
                [0.0, 1.0, 0.0],
                [0.0, 1.0, 1.0],
                [1.0, 1.0, 1.0],
                [1.0, 1.0, 0.0],
            ],
            neighbor: [0, 1, 0],
            normal_axis: 1,
        },
        // 1: -Y bottom
        Face {
            corners: [
                [0.0, 0.0, 1.0],
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 0.0, 1.0],
            ],
            neighbor: [0, -1, 0],
            normal_axis: 1,
        },
        // 2: +X east
        Face {
            corners: [
                [1.0, 0.0, 0.0],
                [1.0, 1.0, 0.0],
                [1.0, 1.0, 1.0],
                [1.0, 0.0, 1.0],
            ],
            neighbor: [1, 0, 0],
            normal_axis: 0,
        },
        // 3: -X west
        Face {
            corners: [
                [0.0, 0.0, 1.0],
                [0.0, 1.0, 1.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0],
            ],
            neighbor: [-1, 0, 0],
            normal_axis: 0,
        },
        // 4: +Z south
        Face {
            corners: [
                [1.0, 0.0, 1.0],
                [1.0, 1.0, 1.0],
                [0.0, 1.0, 1.0],
                [0.0, 0.0, 1.0],
            ],
            neighbor: [0, 0, 1],
            normal_axis: 2,
        },
        // 5: -Z north
        Face {
            corners: [
                [0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [1.0, 1.0, 0.0],
                [1.0, 0.0, 0.0],
            ],
            neighbor: [0, 0, -1],
            normal_axis: 2,
        },
    ]
}

/// How much of the wall between two cells the neighbour covers, as a
/// fraction of a full block face.
///
/// A whole opaque block covers all of it. A layer covers as much of a
/// side as it is deep, all of the face it stands *on*, and none of the
/// face above it -- it rests on its own cell floor, so there is nothing
/// of it against the ceiling. Everything see-through covers nothing,
/// which is the answer that keeps water, leaves and plants behaving
/// exactly as they did.
///
/// Takes the neighbour's *cover* rather than its id: everything this
/// needs to know is in that one cached byte, and the whole point of
/// caching it is that this runs nine times per face. See `cover_of`.
#[inline]
fn hidden_by(neighbor_cover: u8, face_index: usize) -> u8 {
    if neighbor_cover == FULL_COVER || neighbor_cover == 0 {
        return neighbor_cover;
    }
    match face_index {
        0 => FULL_COVER, // a layer stands on us: our top is under it
        1 => 0,          // it is above its own floor, not against ours
        _ => neighbor_cover,
    }
}

/// Should we draw `current`'s face that looks into `neighbor`?
///
/// `face_index` matters only for cutout blocks -- see the leaf case
/// below, where it decides *which* of two neighbours emits the face they
/// share.
#[inline]
fn face_visible(
    current: BlockId,
    current_cover: u8,
    neighbor: BlockId,
    neighbor_cover: u8,
    face_index: usize,
    // Whether this chunk's crowns are shells: a chunk `lod::coarsen`
    // rewrote, or one past the see-through canopy line
    // (`lod::leaves_see_through_at`). See the canopy rule below, which is
    // the one answer that differs at range.
    shell_crowns: bool,
) -> bool {
    // A neighbour we have not loaded is *unknown*, not air, and the two
    // want opposite answers depending on what is asking.
    //
    // An opaque block may as well draw: the face is hidden the moment
    // the neighbour arrives, and until then a solid wall is how the edge
    // of the loaded world is supposed to read.
    //
    // A see-through block must not. Water is blended and writes no
    // depth, so a face invented along the frontier shows *through* the
    // terrain in front of it as a bright sheet, and it survives until
    // that chunk is remeshed. Since the frontier moves with the player
    // -- and a chunk can also be remeshed by an edit while a neighbour
    // is evicted -- the sheets come and go, which is exactly the
    // "water chunks sometimes render wrong" symptom.
    if neighbor == UNKNOWN_BLOCK {
        return is_opaque(current);
    }


    // A coating lying on us *is* our top surface now.
    //
    // Ash covers its cell corner to corner and its texture has no holes
    // in it, so the face under it cannot be seen -- and drawing it
    // anyway is what forced the coating to be lifted a fiftieth of a
    // block clear of the ground to stop the two z-fighting. That lift
    // is the gap you could see under the ash along the edge of a bank,
    // and, since the quad is drawn from both sides, the grey sheet
    // floating over the ground when you looked up at one.
    //
    // Skipping the face costs nothing and removes the reason for the
    // lift: with one quad instead of two there is nothing left to
    // fight, so the coating sits on the floor of its cell exactly where
    // the surface it replaces used to be. See `types::flat_lift`.
    //
    // This is the same rule `hidden_by` already applies to a *layer*
    // standing on a block -- a drift of snow hides the top of what it
    // is banked against. A coating is that with a depth of zero, and it
    // was falling through the gap between "a layer" and "something you
    // can see through".
    if face_index == 0 && primitive_shared::types::hides_the_floor(neighbor) {
        return false;
    }

    // How much of the shared wall the neighbour actually hides, against
    // how much of it this block has to show.
    //
    // Both numbers used to be one, because every solid block filled its
    // cell, so the whole question was "is the neighbour opaque". Loose
    // material fills its cell in eighths, and that turns one question
    // into three:
    //
    // * the **top** of a layer is inside its own cell, so nothing in
    //   the cell above can cover it -- a block placed over a drift of
    //   snow leaves the gap you would expect to see, and culling that
    //   face opens a hole into the drift;
    // * the **sides** of a layer are only as tall as the layer, so a
    //   neighbour that is at least as deep hides them completely;
    // * a layer hides the **top face of whatever it stands on**
    //   entirely, because its footprint is the whole cell however
    //   shallow it is.
    //
    // Getting the second one wrong is what would put two exactly
    // coplanar quads between two equal drifts -- the z-fighting that
    // leaves a flickering seam across a snowfield.
    if face_index == 0 && current_cover != FULL_COVER && current_cover != 0 {
        return true; // a layer's top is inside its own cell
    }
    // **And so is a liquid's**, for exactly the same reason and by a
    // different route: water stops `fluid::SURFACE_DROP` short of the
    // top of its cell, but its *cover* is zero -- it is something you
    // see through -- so the rule above never reaches it and the cover
    // test below asked for a full block's worth of hiding.
    //
    // A full neighbour above gives that, and the answer was wrong: the
    // neighbour's underside is at 1.0 and the water's surface is at
    // 0.88, so culling the water's top face left a twelfth of a block
    // with nothing drawn in it at all. Both faces that could have
    // closed it were culled, each correctly on its own terms. What a
    // player saw was a bright slot round every block they set into a
    // lake -- water is something you build through, so this is a
    // placement the game invites -- and through the slot, the world
    // behind the water.
    //
    // Costs nothing anywhere else: air and water above are already
    // "does not hide", so this only ever fires under a solid lid,
    // which is a cell a natural world barely has.
    //
    // **Except under ice, and against ice on every side.** Ice is cutout
    // and writes depth; water is blended and does not. A water face
    // against ice lies in the very plane the ice's own face does, so the
    // pair z-fought -- the water's pane shimmering on and off the ice at
    // every edge of a frozen bay -- and the top face under the lid sat a
    // `SURFACE_DROP` below the ice, a false surface hiding its underside
    // with a slot of nothing round the edge. So water draws no face into
    // ice at all: the ice draws the boundary, once, from both sides (the
    // cutout pass does not cull backs), and the water under it is drawn
    // up to the ice rather than short of it (`fluid::is_lid`).
    //
    // Rejected: keeping the water's faces and nudging them off the ice's
    // plane. The shimmer goes, the doubled pane stays -- blue glass laid
    // over the ice from below, which is the thing the player saw.
    if is_liquid(current) && primitive_shared::fluid::is_lid(neighbor) {
        return false;
    }
    if face_index == 0 && is_liquid(current) && !is_liquid(neighbor) {
        return true;
    }
    let needed = if face_index <= 1 || current_cover == 0 {
        FULL_COVER
    } else {
        current_cover
    };
    if hidden_by(neighbor_cover, face_index) >= needed {
        return false;
    }

    // Water against water. A lake is a volume, and an internal wall
    // inside it shows as a bright sheet the moment you swim under the
    // surface -- so the faces two cells of water share are culled.
    //
    // **Two cells of one lake need not carry the same id** now that
    // water flows: the level rides in the variant field. So this asks
    // whether both are liquid rather than whether they are equal, and
    // it has to come before the "different blocks always draw" rule
    // below.
    //
    // **No exceptions, and that is the point.** There was one: a deep
    // cell beside a shallow one stood above it, so the band between the
    // two surfaces was a real wall and the deeper of the pair drew it.
    // Then every cell that filled after a player broke a block put a
    // wall across the sea until it finished filling, and any cell that
    // finished short of full kept one for ever.
    //
    // Water is drawn at one height everywhere now -- see
    // `fluid::surface_height` -- so between two cells of it there is
    // nothing to draw, on any face, ever.
    if is_liquid(current) && is_liquid(neighbor) {
        return false;
    }

    // **Two different leaves are still leaves against leaves.** An apple
    // tree is plain apple leaves with five to seven fruiting cells in it,
    // and a picked cell carries a variant: each is a different id from the
    // leaf beside it, so "different blocks always draw" took them, and both
    // cells drew the face between them -- the coplanar pair the note below
    // describes, shimmering round every apple on the tree. An oak's crown
    // grown into a maple's had the same seam. Leafy against leafy of any
    // kind goes the leaves' way now: drawn once, by the lower of the two.
    let leaves_against_leaves = primitive_shared::types::is_leafy(current)
        && primitive_shared::types::is_leafy(neighbor);

    // **At range a crown is a shell, and inside it there is nothing.**
    //
    // Leaves are the one pass `lod::coarsen` leaves at full resolution on
    // purpose (see its note: cubed leaves emit *more* faces than they
    // save), and the bill for that is a canopy that does not get cheaper
    // however far away it is -- measured over the whole arena at 932k leaf
    // triangles at full detail and 897k at *both* coarse levels, while the
    // ground it stands on came down from 1.2M to 637k. A quarter of the
    // world's triangles, none of them touched by the setting whose whole
    // job is triangles at range.
    //
    // Three ways to make a distant wood cheaper were weighed:
    //
    // * *Coarsen the leaves like everything else.* The blob's insides are
    //   drawn, which is the measurement `lod` already recorded.
    // * *Drop crowns past some distance.* A wood is its canopy; what is
    //   left is a field of poles, and the horizon changes shape as you
    //   walk toward it.
    // * **Keep the outside and drop the inside (chosen).** The faces
    //   between two leaf cells are the *interior* of the crown. Near, they
    //   matter -- a player stands under a tree and looks up through it,
    //   and a hollow crown shows daylight through the holes in the leaf
    //   texture. At the range these chunks are drawn at, a whole tree is a
    //   few dozen pixels and no line of sight reaches inside one: what is
    //   left after this is exactly the surface the silhouette is cut from.
    //
    // Only in a coarse chunk or past the see-through canopy line -- the
    // two places the canopy is drawn solid, where there is no hole in a
    // leaf to look into a crown through -- and, third, past
    // `lod::CROWN_INSIDES_CHUNKS` in a see-through chunk, where the holes
    // are still cut but are under a pixel and averaged shut by the mips, so
    // no line of sight reaches the inside either. That third place is what
    // ULTRA's "see-through everywhere" paid most of its cut-out pass for.
    if shell_crowns && leaves_against_leaves {
        return false;
    }

    if neighbor != current && !leaves_against_leaves {
        return true;
    }

    if is_translucent(current) {
        return false;
    }

    // Leaves against leaves is the awkward one, and it has been got
    // wrong in both directions.
    //
    // Drawing it from both sides -- the original -- puts two exactly
    // coplanar depth-writing quads in the same place. They z-fight, and
    // because each carries its own face index (and so its own lambert
    // term) the canopy shimmers between two brightnesses as the camera
    // moves. That is the reported distortion.
    //
    // Culling it from both sides fixes the shimmer and empties the
    // canopy out: a tree becomes a hollow shell, and through the gaps in
    // the leaf texture you see daylight where the inside of the tree
    // should be.
    //
    // So: draw it exactly once. Each block emits only its three
    // positive-facing sides against an identical neighbour, so of any
    // adjacent pair the lower one draws the shared face and the upper
    // one skips it. One quad, no duplicate to fight with, and the
    // interior of the canopy keeps its geometry. The cutout pass runs
    // with `cull_mode: None`, so that single quad is visible from both
    // sides.
    if is_cutout(current) {
        return face_index.is_multiple_of(2); // +Y, +X, +Z -- see `faces()`
    }

    true
}

/// Average light over the four cells meeting at one vertex of a face.
///
/// **Why not just use the face's own cell.** That's what this did
/// before, and it gives every corner of a quad the same value -- so a
/// glowstone lights a hard square of blocks with visible steps between
/// them, and a cave wall lit from one side changes brightness in whole
/// block units. Averaging the corner's four cells is the standard voxel
/// smooth-lighting trick: the value now varies across each quad, and
/// the GPU interpolates it into a gradient for free.
///
/// Opaque cells are skipped rather than counted as dark. Counting them
/// would bleed shadow around every corner -- the block behind a wall has
/// no business dimming the lit face in front of it. The AO term already
/// handles corner darkening, and it's computed from exactly these same
/// three neighbours, so the two agree by construction.
/// Reads out of the 3x3 ring the face loop gathers, rather than sampling
/// the world: `ia`/`ib` say which corner of the ring this vertex is, and
/// the centre `[1][1]` is the face's own neighbour cell.
#[inline]
fn corner_light(
    ring: &[[u8; 3]; 3],
    ia: usize,
    ib: usize,
    side1_opaque: bool,
    side2_opaque: bool,
    diagonal_opaque: bool,
) -> (u8, u8) {
    let mut sky_total = 0u32;
    let mut block_total = 0u32;
    let mut samples = 0u32;

    let mut take = |packed: u8| {
        sky_total += (packed & 0x0F) as u32;
        block_total += ((packed >> 4) & 0x0F) as u32;
        samples += 1;
    };

    // The face's own cell always counts -- it's the one we know is open.
    take(ring[1][1]);
    if !side1_opaque {
        take(ring[ia][1]);
    }
    if !side2_opaque {
        take(ring[1][ib]);
    }
    // The diagonal is only visible from this corner if at least one of
    // the two edges beside it is open; otherwise it's tucked behind a
    // wall and sampling it would leak light around the corner.
    if !diagonal_opaque && !(side1_opaque && side2_opaque) {
        take(ring[ia][ib]);
    }

    (
        (sky_total / samples) as u8,
        (block_total / samples) as u8,
    )
}

/// How bright one corner of a face will come out, for choosing which
/// diagonal the face's two triangles meet along.
///
/// **The light is in it as well as the occlusion.** A quad is two
/// triangles, and whatever its corners carry is interpolated inside each
/// on its own, so a face whose corners disagree shows a crease along the
/// shared diagonal. The flip chose that diagonal by occlusion alone, which
/// is right while the light is the same at all four corners -- noon on open
/// ground -- and blind wherever smooth lighting makes them differ: a stone
/// at the edge of a fire's reach, a wall beside a darker cell, anything at
/// night that one corner sees less of. With the occlusion equal it never
/// fired, and a player photographed a stone face at night in two triangles
/// of different brightness.
///
/// Weighted the way the shader weighs them: the brighter of sky and block
/// light, darkened by occlusion at about the strength it ships with --
/// `1 - 0.45 * (1 - ao / 3)^2`, squared since the seams stopped drawing the
/// grid on the ground (`shade_lit`), in twentieths so it stays whole. One is
/// added to the light so a corner in the dark still orders by its
/// occlusion. A face whose four corners agree compares equal and keeps the
/// diagonal it always had.
#[inline]
fn corner_brightness(ao: u8, (sky, block): (u8, u8)) -> u32 {
    const OCCLUDED: [u32; 4] = [11, 16, 19, 20];
    (sky.max(block) as u32 + 1) * OCCLUDED[ao.min(3) as usize]
}

/// Classic voxel ambient occlusion: 0 = fully occluded corner (darkest),
/// 3 = open (brightest).
#[inline]
fn vertex_ao(side1: bool, side2: bool, corner: bool) -> u8 {
    if side1 && side2 {
        // Both edges blocked: the corner cell can't be seen at all, so
        // there's no point sampling it.
        return 0;
    }
    3 - (side1 as u8 + side2 as u8 + corner as u8)
}

/// Builds a mesh for one chunk, in world-space coordinates already offset
/// by the chunk's position (so the renderer can upload these vertices
/// as-is, no per-draw transform needed).
///
/// `blocks` supplies the world (including the neighbouring chunks, for
/// culling and AO across seams) and `light` the precomputed light.
/// Reusable scratch buffers. Meshing runs on a budget every frame, and
/// growing two fresh `Vec`s to tens of thousands of elements each time
/// is pure allocator churn -- the caller keeps one of these and clears
/// it instead.
/// One chunk's geometry, in two passes.
///
/// `indices` holds the opaque triangles first and the translucent ones
/// after, with `opaque_index_count` marking the boundary. One vertex
/// buffer and one index buffer per chunk, two draw calls into different
/// ranges of them -- rather than two buffers, which would double the
/// per-chunk allocations for the sake of a handful of water faces.
///
/// The split exists because blended geometry cannot be drawn in the
/// middle of the opaque pass: it has to come after everything behind it,
/// and it must not write depth, or the terrain under a lake stops being
/// drawn at all.
/// `Default` is written out rather than derived, because two of these
/// fields have a meaning at zero and it is the wrong one: an extent of
/// zero says "this chunk's floor faces are all at y = 0", which is a
/// claim rather than an absence. See `up_faces_from`.
pub struct MeshBuffers {
    pub vertices: Vec<Vertex>,
    /// Four ranges, back to back: solid, leaves, sprites, translucent.
    /// One buffer rather than four, because a chunk is one allocation
    /// and the boundaries are three numbers.
    pub indices: Vec<u32>,
    /// Collected while meshing and appended at the end. Separate buffers
    /// only during the build.
    leaves: Vec<u32>,
    /// The planes of the crowns in their bare months (`bare_crown`), kept
    /// apart from the cubes until the end so they can close the leaf range:
    /// see `twig_from`.
    twigs: Vec<u32>,
    sprites: Vec<u32>,
    translucent: Vec<u32>,
    /// `indices[..solid_index_count]` is the solid pass,
    /// `[solid_index_count..leaf_end]` the leaves, `[leaf_end..
    /// sprite_end]` the sprites, and the rest the blended one.
    pub solid_index_count: u32,
    pub leaf_end: u32,
    pub sprite_end: u32,
    /// **Where the bare crowns' planes start**, inside the leaf range and
    /// running to its end (`bare_crown`).
    ///
    /// A chunk whose crowns are shells sends its leaf range to the solid
    /// pass (`leaves_solid`), where nothing is cut out: a plane of twigs
    /// there is a square of the twigs' colour with nothing round it, and a
    /// far winter wood would be a wood of grey-brown boards. So the planes go
    /// last in the range, the solid pass stops here, and the cut-out pass
    /// starts here instead of at `leaf_end` (`renderer::cutout_range`). In a
    /// see-through chunk the whole range is cut out anyway, and this is only
    /// where the cubes stop.
    ///
    /// Rejected: *the planes among the sprites*, which the cut-out pass
    /// already draws past a solid chunk's leaves -- but only inside the
    /// player's detail distance, so past it every far crown would be gone, a
    /// field of poles; and *a chunk with planes in it cut out whole*, which
    /// cuts its conifers' shells too and shows the sky through them.
    pub twig_from: u32,
    /// Where each of the seven groups inside the solid range ends:
    /// first the faces that belong to no one direction -- racks, models,
    /// anything that is not a cube face -- then the cube faces looking
    /// +Y, -Y, +X, -X, +Z, -Z in the order of `faces()`, so that the
    /// last entry equals `solid_index_count`.
    ///
    /// **Grouped so the renderer can leave out what looks away.** A
    /// chunk east of the camera cannot show a single east-facing quad,
    /// and the GPU knew that too -- after it had run the vertex shader
    /// on all four corners of every one of them. The split lets `render`
    /// skip the group instead, before any vertex is fetched. See
    /// `renderer::solid_ranges_facing` for the measurement.
    pub solid_groups: [u32; 7],
    /// The lowest plane any upward-looking face of this chunk sits on,
    /// and the highest plane any downward-looking one does.
    ///
    /// **Because a chunk is sixty-four blocks tall and its terrain is
    /// not.** `renderer::solid_ranges_facing` drops a direction group
    /// when the eye is on the blind side of the slab the group lives
    /// in, and for x and z that slab is the chunk's real sixteen
    /// blocks. For y it was the whole column of the world, so the two
    /// vertical groups were sent from everywhere -- and every
    /// downward-looking face in the world, eleven per cent of the
    /// terrain by index count, was fetched, transformed and thrown away
    /// by the rasteriser on every frame of a game played on the
    /// surface. These two numbers are that slab, measured.
    ///
    /// Empty groups get an extent that fails both tests, so a chunk
    /// with no floor faces at all costs nothing to skip.
    pub up_faces_from: f32,
    pub down_faces_to: f32,
    /// The highest point of any vertex in the chunk, or `f32::MIN` for
    /// an empty mesh.
    ///
    /// For the shadow pass (`engine::shadow`), which has to decide which
    /// chunks can throw a shadow into the ground around the player. A
    /// chunk is a column the whole height of the world and mostly air,
    /// and asked as that full column every chunk along the sun's line
    /// for two hundred blocks "might" cast -- a streak of drawing that
    /// the GPU then clips away. Worked out here, on the worker, where every
    /// vertex has just been written, rather than on the main thread
    /// during the upload, which is the part of the frame the streaming
    /// budget rations.
    pub top: f32,
    /// Whether this chunk's leaves are to be drawn in the opaque pass: its
    /// crowns were built as shells (`Neighbourhood::draw_leaves_solid`, or a
    /// coarse chunk), and **a shell must never be cut out** -- through the
    /// holes in its leaves is the hollow inside of a tree and the sky beyond
    /// it. The mesh says so rather than the renderer measuring a distance,
    /// so what is drawn can never disagree with what was built while a
    /// rebuilt chunk is still on its way.
    pub leaves_solid: bool,
    /// **Whether any face of the solid or cut-out range wears a picture that
    /// shines**
    /// (`FaceLayers::shines`, `engine::shine`): the chunks the renderer draws
    /// a second time for the shine, and the only ones. Found here, where
    /// every solid vertex has just been written, on the worker -- not on the
    /// main thread as the mesh is uploaded, which is the part of the frame
    /// the streaming budget rations. Read by nothing while the row is off.
    pub shines: bool,
    by_face: [Vec<u32>; 6],
    /// Faces held back for merging, and the scratch the greedy pass
    /// covers them with. Both live here rather than in `build_mesh` so
    /// that a chunk costs no allocation: the buffers travel to a worker
    /// and back and are reused, which is the whole arrangement `mesher`
    /// exists to keep. See `MERGE_COPLANAR_FACES`.
    mergeable: Vec<Mergeable>,
    covered: Vec<u64>,
    /// Where the six direction groups' triangles sit by section, and
    /// which faces of each section sight crosses between: what the
    /// renderer needs to draw this column from one height to another and
    /// to walk past it (`engine::sections`). Filled by `build_mesh`; an
    /// untouched mesh files nothing and stops no sight.
    pub sections: crate::engine::sections::SectionIndex,
    /// Scratch for sorting a group by section, kept for the reason the
    /// merge's is: a chunk costs no allocation.
    sort_scratch: Vec<u32>,
}

impl Default for MeshBuffers {
    fn default() -> Self {
        let mut fresh = Self {
            vertices: Vec::new(),
            indices: Vec::new(),
            leaves: Vec::new(),
            twigs: Vec::new(),
            sprites: Vec::new(),
            translucent: Vec::new(),
            solid_index_count: 0,
            leaf_end: 0,
            sprite_end: 0,
            twig_from: 0,
            solid_groups: [0; 7],
            up_faces_from: 0.0,
            down_faces_to: 0.0,
            top: 0.0,
            leaves_solid: false,
            shines: false,
            by_face: Default::default(),
            mergeable: Vec::new(),
            covered: Vec::new(),
            sections: Default::default(),
            sort_scratch: Vec::new(),
        };
        // One statement of what empty means, rather than two that can
        // drift apart.
        fresh.clear();
        fresh
    }
}

impl MeshBuffers {
    pub fn clear(&mut self) {
        self.vertices.clear();
        self.indices.clear();
        self.leaves.clear();
        self.twigs.clear();
        self.sprites.clear();
        self.translucent.clear();
        self.solid_index_count = 0;
        self.leaf_end = 0;
        self.sprite_end = 0;
        self.twig_from = 0;
        self.solid_groups = [0; 7];
        // Extents that no eye can be inside, so an untouched mesh sends
        // neither vertical group rather than both.
        self.up_faces_from = f32::MAX;
        self.down_faces_to = f32::MIN;
        // Nothing, so nothing casts.
        self.top = f32::MIN;
        self.leaves_solid = false;
        self.shines = false;
        for bucket in &mut self.by_face {
            bucket.clear();
        }
        self.mergeable.clear();
        self.covered.clear();
        self.sections = Default::default();
    }
}

/// One face that is a candidate for being swallowed by a rectangle.
///
/// **What has to match before two faces can become one quad**, and this
/// is the whole of the merge rule:
///
/// * the same one of the six directions, and the same plane along it --
///   otherwise they are not coplanar and there is no rectangle;
/// * the same texture layer and the same tint byte;
/// * the same *single* light word, which means the face was lit flat:
///   all four of its corners agreed about sky, block light and ambient
///   occlusion. This is the constraint that decides the whole feature's
///   value, and it is why a third of the chunk merges rather than all of
///   it -- a face at the foot of a wall, under an overhang or at a cave
///   mouth has a gradient across it, and a rectangle has no way to carry
///   four different corners.
/// * the same target list, so a leaf never merges into the solid pass.
///
/// **Nothing is interpolated and nothing is averaged.** The merge only
/// ever replaces faces that were already pixel-for-pixel identical apart
/// from where they sat, so a merged chunk and an unmerged one are the
/// same picture -- which is what makes `MERGE_COPLANAR_FACES` a switch
/// rather than a setting. The other rule that could have been written
/// here -- merge anything close enough and interpolate across it --
/// would change how the world looks, and is deliberately not what this
/// does.
///
/// Four things are excluded before lighting is even looked at, because
/// none of them is a unit square in the plane: part-height blocks and
/// anything wearing a cropped side texture, liquids (whose top follows
/// the cell above), anything with a UV turn (a quarter turn swaps the
/// axes a run would tile along), and the blended pass, which is a
/// handful of faces and not worth the risk.
#[derive(Clone, Copy)]
struct Mergeable {
    /// Which of the six face directions.
    face: u8,
    /// The cell coordinate along the face normal.
    plane: u8,
    /// ...and along the two axes the rectangle grows in. See
    /// `other_axes`: `u` runs along the first, `v` along the second.
    u: u8,
    v: u8,
    /// Everything the four corners have to agree on, in one word so the
    /// grouping is a sort rather than a comparison of five fields.
    ///
    /// ```text
    /// bits 0..13   the light word: sky, block, ambient occlusion, face
    /// bits 14..24  texture layer -- eleven bits, as in the vertex
    /// bits 25..32  tint
    /// bit  33      goes in the cutout pass rather than the solid one
    /// bit  34      one sheet, so no per-face shade (see `KEY_UNMOTTLED`)
    /// ```
    ///
    /// **Sixty-four bits because the layer grew to nine and this word
    /// was full to the bit.** Every field in it decides whether two
    /// faces may become one rectangle, so dropping one to make room
    /// would let two faces that differ merge -- and the cheapest one to
    /// drop, the one-sheet flag, is exactly the case where the mistake
    /// is invisible in a test and obvious in a wall. Widening the word
    /// instead costs eight bytes on a few hundred faces per chunk, which
    /// is the sort and nothing else.
    key: u64,
}

/// Where the light word ends and the layer begins in `Mergeable::key`.
const KEY_LAYER_SHIFT: u32 = 14;
/// The layer's width in the key: all of it, eleven bits. A key that kept
/// nine would let a face of layer 1500 merge into one of layer 476 -- and
/// draw the whole rectangle in whichever came first.
const KEY_LAYER_MASK: u64 = MAX_TEXTURE_LAYERS as u64 - 1;
/// ...and where the tint begins, above the layer's eleven bits. See
/// `MAX_TEXTURE_LAYERS`.
const KEY_TINT_SHIFT: u32 = 25;
/// Set when the face belongs to the cutout pass.
const KEY_CUTOUT: u64 = 1 << 33;
/// ...and the top bit says the material is one sheet, so the faces of
/// this rectangle must **not** be given a shade of their own. See
/// `types::is_one_sheet` and `MOTTLED_BIT`. It rides in the key rather
/// than being looked up again in `emit_merged`, which has the light and
/// the layer but no longer has the block.
const KEY_UNMOTTLED: u64 = 1 << 34;
/// ...and this one that the rectangle is a crown's, which shivers in a wind
/// (`shivers`) -- for the reason the one-sheet bit is here: `emit_merged`
/// no longer has the block to ask.
const KEY_SHIVERS: u64 = 1 << 35;

/// A chunk plus one block of horizontal padding, with blocks and both
/// light channels copied in up front.
///
/// This exists purely for speed. Sampling the world through a
/// `BlockSource` means a chunk-position hash lookup per cell, and the
/// mesher samples roughly 500,000 cells per chunk (6 faces x 4 corners x
/// 3 AO neighbours, plus culling). Measured at ~20 ms per chunk, which
/// blew straight through the frame's meshing budget.
///
/// Filling this cache costs 18x18 = 324 lookups -- one per column, not
/// one per cell -- after which every sample is an array index.
pub struct Neighbourhood {
    blocks: Vec<BlockId>,
    /// Nibble-packed, same layout as `LightMap`: sky low, block high.
    light: Vec<u8>,
    /// One past the highest non-air cell of the chunk itself. See
    /// `ceiling`.
    ceiling: i32,
    /// Whether these cells are the world or a simplification of it.
    ///
    /// Set by `lod::coarsen` and cleared by `fill`, and read in exactly
    /// one place: the choice between smooth lighting and flat. It rides
    /// on the snapshot rather than being a parameter of `build_mesh`
    /// because it is a fact about *these blocks* -- they are not the
    /// world, they are a stand-in for a piece of it three hundred
    /// blocks away -- and every caller that has one of these already
    /// knows which it is holding.
    coarse: bool,
    /// What is in each pit kiln of the chunk, as the server last said
    /// (`ServerMessage::PitPottery`), by global cell. Empty for a chunk
    /// with no pit, which is nearly all of them -- a list rather than a map
    /// for that reason. Set after `fill` by the one caller that has it
    /// (`set_pottery`); a snapshot nobody told draws plain pots.
    pottery: Vec<((i32, i32, i32), Vec<BlockId>)>,
    /// The chests of this chunk whose lid the frame is swinging rather than
    /// the mesh holding still (`ChunkManager::lids_in`, `chest_lid_block`).
    /// A list for `pottery`'s reason, and usually an empty one: a chest
    /// somebody has open is one cell in a world of them.
    swung_lids: Vec<(i32, i32, i32)>,
    /// The water the cells of this chunk hold beside their blocks
    /// (`primitive_shared::held`), as the server last said. Set after `fill`
    /// by the callers that have it (`set_held`), cleared by `fill`, like the
    /// pottery: a snapshot nobody told draws every hollow log dry.
    held: primitive_shared::held::HeldCells,
    /// Whether anybody told this snapshot what its cells hold (`set_held`),
    /// even that they hold nothing. **A floor part way up its cell -- a lip,
    /// a half-dug floor, a slab -- is drawn holding exactly the water the
    /// layer says when it was told** (`part_in_water`), and holding the
    /// water round it, as it always was drawn, when it was not: a picture
    /// made from blocks alone (every offscreen repro, the golden frames) has
    /// no simulation behind it to agree with, and drawn by the layer there
    /// every lip at every lake's brim would go dry.
    held_told: bool,
    /// The held water of the ring of padding round the chunk, by padded
    /// index, sorted (`set_held_around`), and whether anybody gave it.
    held_ring: Vec<(usize, u8)>,
    held_ring_told: bool,
    /// How much thickness the stones and sticks of this chunk are given
    /// (`relief`). Set after `fill` by the dispatch, which knows how far the
    /// chunk is from the player (`lod::stones_at`); reset by `fill` to the
    /// two-tier surface, so a snapshot nobody told -- every test and every
    /// photograph -- draws them whole.
    stone_detail: crate::engine::lod::StoneDetail,
    /// Whether this chunk's crowns are built as solid shells rather than
    /// see-through with their insides (`lod::leaves_see_through_at`). Set
    /// after `fill` by the dispatch, cleared by `fill` -- so, like the
    /// stones, a snapshot nobody told draws the canopy see-through.
    leaves_solid: bool,
    /// Whether this chunk's see-through crowns are built without their
    /// insides: cut out like any see-through crown, with only the faces
    /// toward something that is not a leaf (`lod::crowns_keep_insides_at`).
    /// Set after `fill` by the dispatch, cleared by `fill`, like
    /// `leaves_solid` -- a snapshot nobody told keeps the insides.
    hollow_crowns: bool,
    /// How thick the turf's own blades are drawn in this chunk
    /// (`engine::meadow`), or `Off` past the player's blade line. Set after
    /// `fill` by the dispatch, which knows the distance
    /// (`meadow::meshes_blades_at`); reset to `Off` by `fill`, so a snapshot
    /// nobody told -- every test and photograph that counts a mesh -- draws
    /// the grass as it always was.
    meadow: crate::engine::meadow::Density,
    /// The season, for the flowers that bloom in only some of them
    /// (`types::is_in_bloom`). `None` -- every snapshot nobody told -- is
    /// every flower in flower, the picture the game always had.
    season: Option<primitive_shared::season::Season>,
    /// The day of the year the turf and the crowns are drawn on
    /// (`engine::year`), and the trunks of the trees round this chunk, by
    /// world column, to tell whose crown a leaf is. `None` -- every snapshot
    /// nobody told -- is the summer picture of everything.
    year: Option<crate::engine::year::YearKey>,
    trunks: Vec<(i32, i32)>,
}

/// A whole cell's worth of cover: this block hides anything behind it.
const FULL_COVER: u8 = 8;

/// **How tall a drift standing on the floor of its cell is**: a layer of
/// snow, which spans the whole of its cell across. `None` for everything
/// else, a whole block of snow included (that is opaque, and culls by its
/// cover like any wall).
///
/// **Only snow** for now: a lip of turf beside a lip is the same coplanar
/// pair, but a hillside's lips carry the turf's cut mats and risers
/// (`TurfLip`, `ground::turf_riser`), whose faces are decided per side and
/// photographed one by one, and a change to which of their sides are drawn
/// is a change to the downs that wants its own photographs.
#[inline]
fn floor_standing(id: BlockId) -> Option<f32> {
    primitive_shared::dig::snow_eighths(id).map(|_| primitive_shared::dig::left(id))
}

/// **Is this face buried in the drift beside it?** A side no taller than a
/// floor-standing neighbour ([`floor_standing`]) whose own floor is the
/// cell's floor, or the whole top of a block with one standing on it.
///
/// Only faces that stand from the floor: a side of a block bitten from below
/// or from a side is not where the drift is, and a top inside its own cell
/// (a lip's) has the drift's underside a slot above it. The drift keeps its
/// own underside (`part_height`), so a top culled under it is never a hole.
///
/// Rejected: **giving the part blocks a cover by height in `cover_table`.**
/// A lip's cover is nought on purpose -- a face beside a lip is taller than
/// the lip unless the face is a part block's too, and the table is asked
/// about the wall between two cells, not about how tall the face asking is.
/// The coplanar pair is the same between two lips of a hillside; see
/// [`floor_standing`] for why those are left as they were.
#[inline]
fn snow_hides(face_index: usize, top: f32, bite: Option<([f32; 3], [f32; 3])>, neighbor: BlockId) -> bool {
    let Some(reach) = floor_standing(neighbor) else {
        return false;
    };
    let (floor, height) = match bite {
        Some((min, max)) if min == [0.0, 0.0, 0.0] && max[0] == 1.0 && max[2] == 1.0 => (0.0, max[1]),
        Some(_) => return false,
        None => (0.0, top),
    };
    match face_index {
        0 => height >= 1.0,
        1 => false,
        _ => floor == 0.0 && height > 0.0 && reach >= height,
    }
}

/// **Does the top under `above` read as snow?** When a thing stands on it
/// that the snow cannot lie in -- a post, a stool, a torch, a crop, a fence
/// -- and the snow lies round it: three or more of the eight cells beside
/// that thing hold snow.
///
/// "Под мебелью, столбом, факелом зелёная трава, а вокруг всё белое." One
/// cell holds one id, so a cell with a stool in it can hold no snow, and the
/// turf under the stool showed through as a green square in a white yard --
/// every post of a fence, every torch, every row of a winter garden. Three
/// ways out were weighed:
///
/// * **A snowy top on the block under it** -- chosen. The mesher already
///   reads the cells round every face it draws; this is the snow's top
///   picture on that one face, asked only of a top with something in the
///   cell over it that is neither air nor a wall. Nothing is stored, so it
///   comes and goes with the snow round it, in the same remesh.
/// * *A thin skirt of snow drawn in the model's cell*: a second sheet over
///   the turf at the model's feet, which would z-fight with every model that
///   stands flush on its floor (a stool's legs, a chest's base) and stand
///   through a crop's stems as a white plate.
/// * *A "snowy" mark on the ground under it, in the server's world*: a bit
///   in the turf's id for a picture -- a second truth beside the snow round
///   it, sent to every player on every change of the weather, and the turf's
///   sixteen bits are already spent (`dig`'s lip, `garden::MOWN`).
///
/// Three of eight and not one: a single drift at the corner of a porch does
/// not whiten the floor under the bench inside it, and a lone post in a
/// field has eight.
///
/// **This is the cover's answer now, and only the cover's.** Under snow
/// with any depth to it the thing stands in a drift of its own
/// ([`drift_box`]) and the top under it is buried: the pits this picture
/// left in a field four eighths deep -- a stool in a square hole with a
/// white floor -- were the owner's "никаких ям". The skirt rejected above
/// came back for depth because the snow *is* that deep there: the z-fight
/// with a seat flush with the snow is [`DRIFT_SINK`]'s, and a crop's stems
/// going into the snow is what a buried crop looks like.
#[inline]
fn snowed_under(cache: &Neighbourhood, cell: usize, [x, y, z]: [i32; 3], above: BlockId, cover_table: &[u8; 1 << 16]) -> bool {
    use primitive_shared::types::{is_snow, hides_the_floor};
    if is_liquid(above) || is_snow(above) || cover_table[above as usize] == FULL_COVER || hides_the_floor(above) {
        return false;
    }
    if primitive_shared::dig::part_box(above).is_some() {
        return false;
    }
    let mut snowy = 0;
    for (dx, dz) in [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
        snowy += usize::from(is_snow(cache.block_near(cell, y, dx, 1, dz)));
        if snowy >= 3 {
            return true;
        }
    }
    // **Past the first ring, for a plant in a patch of them**
    // (`drift::lies_under_cover`): the middle of a dense meadow has only
    // plants round it, and its turf stayed dark under the first snow. By
    // the cell's place and not by stride, as `drift_box` asks: the rings
    // past the first reach outside the padding, which answers air there.
    primitive_shared::drift::lies_under_cover(above, |dx, dy, dz| cache.block(x + dx, y + 1 + dy, z + dz))
}


/// **Is this side of a snowed turf a step between two levels of one
/// snowfield** -- snow, or a thing standing in it, on the ground across the
/// face as well as on this one's top -- rather than a bank over bare ground?
///
/// A hill meadow is lips a quarter to three quarters apart, and under four
/// eighths of snow every riser between two of them showed between the two
/// white levels as a slot of the turf's dark cut, a black gap at the edge
/// of every patch of grass. Snow on a slope that gentle lies over the step,
/// so such a riser is drawn as snow. A bank over a cleared path, a river or
/// green ground keeps the cap over its brow (`Turn::Snowed`), which is the
/// picture of snow lying on an edge.
fn step_in_the_snow(cache: &Neighbourhood, [x, y, z]: [i32; 3], face_index: usize) -> bool {
    use primitive_shared::dig::fallen_snow;
    use primitive_shared::drift::{holds_drift, lies_under_cover};
    let (axis, sign) = FACE_OUTWARD[face_index];
    let (dx, dz) = if axis == 0 { (sign, 0) } else { (0, sign) };
    let snowy = |cy: i32| {
        let here = cache.block(x + dx, cy, z + dz);
        fallen_snow(here).is_some()
            || (holds_drift(here) && lies_under_cover(here, |ox, oy, oz| cache.block(x + dx + ox, cy + oy, z + dz + oz)))
    };
    // The ground across the face is lower: its snow is in the cell beside
    // this block, or one under that.
    snowy(y) || (cache.block(x + dx, y, z + dz) == BLOCK_AIR && snowy(y - 1))
}

/// How far under the snow round it the top of a drift in a thing's cell is
/// drawn, in sixteenths: a fiftieth of a texel.
///
/// **A table's top at six eighths stands flush with a field six eighths
/// deep**, and so does a stool's seat at four: the two faces in one plane
/// shimmered through each other at every distance. Sunk this little, the
/// thing's face is the one drawn, and nobody can see a step of a
/// hundred-and-twenty-eighth of a block between the drift and the field.
const DRIFT_SINK: f32 = 0.125;

/// **The snow a cell holds without its id saying so** (`drift`), drawn as
/// one box of snow before whatever stands in the cell: from the floor to
/// the snow round a thing ([`drift::drift_in`]), or from a lowered top to
/// the floor of the layer over it ([`drift::fill_from`]).
///
/// One box across the cell and through the thing's legs, and nothing cut
/// round them: the depth test hides what is under the snow, and a box is
/// six quads where a cut round a stool's four legs is forty.
///
/// **Lit as a layer in its place would be** ([`lit_as_a_block_face`]):
/// every corner the light of the cells before it, darkened by every wall
/// at its edge. It was lit flat from the cell's own light with no corner
/// occluded, which in the open middle of a field is the same thing -- and
/// beside a rise, a bank or a wall is not: the layer's corners there went
/// down a shade and the drift's stayed at full, and every plant on a
/// hillside meadow stood on a pale square ("снег светлеет у кустов и
/// травы"). Rejected: occluding nothing on the layers either. The shade
/// in a crease is what tells a step in a white field from no step at all.
///
/// ...and **a bush's cap** (`drift::cap_on`): the snow on a crown's top,
/// drawn on it in the cell over it -- see [`cap_box`].
///
/// [`drift::drift_in`]: primitive_shared::drift::drift_in
/// [`drift::fill_from`]: primitive_shared::drift::fill_from
#[allow(clippy::too_many_arguments)]
fn drift_box(
    cache: &Neighbourhood,
    cell: usize,
    [x, y, z]: [i32; 3],
    id: BlockId,
    textures: &FaceLayers,
    cover_table: &[u8; 1 << 16],
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    use primitive_shared::drift;
    let near = |dx: i32, dy: i32, dz: i32| cache.block(x + dx, y + dy, z + dz);
    cap_box(cache, cell, [x, y, z], id, textures, cover_table, vertices, indices);
    let (from, to, lit_from) = match drift::drift_in(id, near) {
        0 => match drift::fill_from(id, near) {
            Some((rest, top)) => (rest * 16.0, top * 16.0, 1),
            None => return,
        },
        eighths => (0.0, f32::from(eighths) * 2.0 - DRIFT_SINK, 0),
    };
    // The floor is never seen, and neither is the top of a hollow's snow
    // filled to the cell's top, which the layer or the drift over it stands
    // on. A hollow filled part way -- a plant on a lip, in snow shallower
    // than the lip is low -- shows its top. A side against a wall is buried,
    // and so is one against a layer at least as deep standing on the same
    // floor (`snow_hides`' rule for two layers): the snow under a bush is
    // shallower than the field round it, and its four sides stood inside
    // the field's snow, where nobody sees them.
    let mut open = 0b10u8;
    if (lit_from == 1 && to >= 16.0) || cover_table[near(0, 1, 0) as usize] == FULL_COVER {
        open |= 0b1;
    }
    for (bit, (dx, dz)) in [(2u8, (1, 0)), (3, (-1, 0)), (4, (0, 1)), (5, (0, -1))] {
        let beside = near(dx, 0, dz);
        let buried = from == 0.0 && floor_standing(beside).is_some_and(|reach| reach * 16.0 >= to);
        if cover_table[beside as usize] == FULL_COVER || buried {
            open |= 1 << bit;
        }
    }
    let snow = primitive_shared::types::BLOCK_SNOW;
    let (top, side) = (textures.layer_for_face(snow, 0), textures.layer_for_face(snow, 2));
    let first = vertices.len();
    push_box_as_written(
        [x as f32, y as f32, z as f32],
        [0.0, from, 0.0],
        [16.0, to, 16.0],
        0,
        None,
        [top, top, side, side, side, side],
        true,
        0,
        0,
        0,
        open,
        vertices,
        indices,
    );
    lit_as_a_block_face(cache, cell, y, cache.light_near(cell, y, 0, lit_from, 0), &mut vertices[first..]);
}

/// **The cap of snow on a bush** (`drift::cap_on`), drawn over its top cell
/// as a box of snow as deep as the cap, across the whole cell, lit as a
/// layer standing there would be ([`lit_as_a_block_face`]).
///
/// **On the crown and not in it.** In the top of the crown's own cell the
/// box's sides would stand in the planes of the leaves' own faces, which
/// shiver in the wind (`sway::LEAF_REACH`) and would come through the white
/// in flecks. Over it, the leaves' top is under the cap's floor and the
/// cap is a lid the shiver stays beneath. Its floor is not drawn -- it lies
/// on the leaves -- nor a side against a wall or against the cap of the
/// bush beside it, which is the same snow.
#[allow(clippy::too_many_arguments)]
fn cap_box(
    cache: &Neighbourhood,
    cell: usize,
    [x, y, z]: [i32; 3],
    id: BlockId,
    textures: &FaceLayers,
    cover_table: &[u8; 1 << 16],
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    use primitive_shared::drift::cap_on;
    if !primitive_shared::types::is_leafy(id) || y + 1 >= CHUNK_SIZE_Y as i32 {
        return;
    }
    let near = |dx: i32, dy: i32, dz: i32| cache.block(x + dx, y + dy, z + dz);
    let Some(eighths) = cap_on(id, near) else {
        return;
    };
    let mut open = 0b10u8;
    for (bit, (dx, dz)) in [(2u8, (1, 0)), (3, (-1, 0)), (4, (0, 1)), (5, (0, -1))] {
        let over = near(dx, 1, dz);
        let beside = near(dx, 0, dz);
        let capped = || cap_on(beside, |ox, oy, oz| near(dx + ox, oy, dz + oz)).is_some_and(|other| other >= eighths);
        if cover_table[over as usize] == FULL_COVER || capped() {
            open |= 1 << bit;
        }
    }
    let snow = primitive_shared::types::BLOCK_SNOW;
    let (top, side) = (textures.layer_for_face(snow, 0), textures.layer_for_face(snow, 2));
    let first = vertices.len();
    push_box_as_written(
        [x as f32, (y + 1) as f32, z as f32],
        [0.0, 0.0, 0.0],
        [16.0, f32::from(eighths) * 2.0, 16.0],
        0,
        None,
        [top, top, side, side, side, side],
        true,
        0,
        0,
        0,
        open,
        vertices,
        indices,
    );
    let over = (cell as isize + STRIDE_Y) as usize;
    lit_as_a_block_face(cache, over, y + 1, cache.light_near(over, y + 1, 0, 0, 0), &mut vertices[first..]);
}

/// **Lights the faces of a box of snow standing in `cell` as the face loop
/// lights a layer's** -- each corner the mean light of the cells before the
/// face that touch it, and occluded by the walls among them
/// (`corner_light`, `vertex_ao`) -- or flat from the cell before the face
/// in a coarse chunk, as every face of one is. The face each quad is comes
/// from its light word (`push_box_as_written` writes it), and which corner
/// of the face a vertex is, from which side of the quad's middle it lies.
///
/// A copy of the face loop's sampling and not a call into it: that loop is
/// the hottest code in the client and is measured as it stands, and this
/// runs for the snow in a plant's cell only. `the_snow_in_a_plants_cell_is_
/// lit_like_a_layer_of_it_would_be` holds the two to one answer.
fn lit_as_a_block_face(cache: &Neighbourhood, cell: usize, y: i32, flat_light: u8, vertices: &mut [Vertex]) {
    // The "before", from the same binary (`opt::drift_lit`): one light --
    // `flat_light`, the one the box was lit by before -- and no corner
    // occluded.
    if !crate::engine::opt::drift_lit() {
        let light = flat_light;
        for vertex in vertices.iter_mut() {
            vertex.packed = (vertex.packed & !0x3FF) | (pack_light(light & 0x0F, (light >> 4) & 0x0F, 3, 0) & 0x3FF);
        }
        return;
    }
    let cover_table = cover_table();
    let face_defs = faces();
    let flat = cache.is_coarse();
    for quad in vertices.chunks_exact_mut(4) {
        let face = &face_defs[((quad[0].packed >> 10) & 7) as usize];
        let n = face.neighbor;
        let (axis_a, axis_b) = other_axes(face.normal_axis);
        // **Over the chunk's skyline is open sky**, and is not read: `fill`
        // copies one plane over the ceiling and no more, and the planes
        // above keep what the last chunk meshed in this pooled snapshot
        // left there. The face loop never looks higher than that plane; a
        // bush's cap stands one cell over the bush, and its top looks one
        // further -- where it found nought, and every cap on the tallest
        // thing in its chunk came out black.
        let sky = |dy: i32| y + dy > cache.ceiling;
        let mut ring_light = [[if sky(n[1]) { 0x0F } else { cache.light_near(cell, y, n[0], n[1], n[2]) }; 3]; 3];
        let mut ring_opaque = [[false; 3]; 3];
        if !flat {
            for (ia, da) in [-1i32, 0, 1].into_iter().enumerate() {
                for (ib, db) in [-1i32, 0, 1].into_iter().enumerate() {
                    let mut off = n;
                    off[axis_a] += da;
                    off[axis_b] += db;
                    if sky(off[1]) {
                        (ring_light[ia][ib], ring_opaque[ia][ib]) = (0x0F, false);
                        continue;
                    }
                    ring_light[ia][ib] = cache.light_near(cell, y, off[0], off[1], off[2]);
                    ring_opaque[ia][ib] =
                        cover_table[cache.block_near(cell, y, off[0], off[1], off[2]) as usize] == FULL_COVER;
                }
            }
        }
        let middle = |axis: usize| quad.iter().map(|v| v.position[axis]).sum::<f32>() / 4.0;
        let (mid_a, mid_b) = (middle(axis_a), middle(axis_b));
        for vertex in quad.iter_mut() {
            let ia = if vertex.position[axis_a] > mid_a { 2 } else { 0 };
            let ib = if vertex.position[axis_b] > mid_b { 2 } else { 0 };
            let (side1, side2, diagonal) = (ring_opaque[ia][1], ring_opaque[1][ib], ring_opaque[ia][ib]);
            let ao = vertex_ao(side1, side2, diagonal);
            let (sky, block_light) = corner_light(&ring_light, ia, ib, side1, side2, diagonal);
            vertex.packed = (vertex.packed & !0x3FF) | (pack_light(sky, block_light, ao, 0) & 0x3FF);
        }
    }
}

/// **The snow on a step** (`drift::on_the_tread`): a sheet on the riser's
/// top, a texel's quarter over it, and on the tread either the same sheet
/// (the cover) or a box of snow from the tread up as deep as the layer over
/// the step says, to the riser's top at the most -- sunk by [`DRIFT_SINK`]
/// there, so the riser's top and the snow beside it do not shimmer.
///
/// The tread's box runs across the whole cell, under the riser too, where
/// the riser hides it; cutting it to the tread would be one more case for
/// every corner shape a stair takes, for faces nobody can see.
#[allow(clippy::too_many_arguments)]
fn step_cover(
    cache: &Neighbourhood,
    cell: usize,
    [x, y, z]: [i32; 3],
    lying: BlockId,
    step: BlockId,
    textures: &FaceLayers,
    cover_table: &[u8; 1 << 16],
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    let near = |dx: i32, dy: i32, dz: i32| cache.block(x + dx, y - 1 + dy, z + dz);
    let snow = primitive_shared::types::BLOCK_SNOW;
    let (sheet, top, side) = (
        textures.layer_for_face(primitive_shared::types::BLOCK_SNOW_COVER, 0),
        textures.layer_for_face(snow, 0),
        textures.layer_for_face(snow, 2),
    );
    let light = cache.light_near(cell, y, 0, 0, 0);
    let (sky, block_light) = (light & 0x0F, (light >> 4) & 0x0F);
    let at = [x as f32, y as f32, z as f32];
    let deep = primitive_shared::drift::on_the_tread(step, lying);
    for (min, max) in primitive_shared::geometry::step_boxes(step, near).iter() {
        if deep.is_some() && max[1] < 0.99 {
            continue;
        }
        let level = (max[1] - 1.0) * 16.0;
        push_box_as_written(
            at,
            [min[0] * 16.0, level, min[2] * 16.0],
            [max[0] * 16.0, level + 0.25, max[2] * 16.0],
            0,
            None,
            [sheet; 6],
            true,
            sky,
            block_light,
            0,
            0b11_1110,
            vertices,
            indices,
        );
    }
    let Some(eighths) = deep else {
        return;
    };
    let mut open = 0b10u8;
    for (bit, (dx, dz)) in [(2u8, (1, 0)), (3, (-1, 0)), (4, (0, 1)), (5, (0, -1))] {
        if cover_table[near(dx, 0, dz) as usize] == FULL_COVER {
            open |= 1 << bit;
        }
    }
    push_box_as_written(
        at,
        [0.0, -8.0, 0.0],
        [16.0, -8.0 + f32::from(eighths) * 2.0 - DRIFT_SINK, 16.0],
        0,
        None,
        [top, top, side, side, side, side],
        true,
        sky,
        block_light,
        0,
        open,
        vertices,
        indices,
    );
}

/// How much of its cell a block hides, in eighths, from a table built
/// once for every id there is.
///
/// **Why this is a cached byte rather than a question asked in the
/// loop.** Face culling and ambient occlusion ask about the *nine* cells
/// around each face, six faces per block, and each of those asks used to
/// run `is_opaque` -- which strips the variant field and tests five
/// predicates. That is around fifty predicate evaluations per visible
/// block, on the hottest loop in the client, for an answer that depends
/// on nothing but the block id. Computing it once per cell while `fill`
/// is already walking every cell turns all of them into an array read.
///
/// The encoding does double duty, which is why it is a depth rather than
/// a flag: `FULL_COVER` is exactly the old "opaque", anything between is
/// a layer and says how deep it is, and zero is everything you can see
/// through. That is the whole of what `face_visible` needs to know about
/// a neighbour.
///
/// **A table rather than a third array in the neighbourhood.** It was an
/// array for one version, filled beside the blocks and the light -- and
/// filling it cost 16,384 more writes per chunk *on the main thread*,
/// which measured as the fill stage doubling from 0.042 to 0.091 ms.
/// That is the one stage a player feels directly: it happens in the
/// frame loop while terrain streams in. A block id is sixteen bits, so
/// every answer this function can ever give fits in 64 KB -- computed
/// once, read as an index, and nothing per cell at all.
///
/// The single-block form. The mesher's own loops take the table once and
/// index it directly -- see `cover_table` -- so this is for everything
/// that asks about one block: `face_visible`'s tests, mostly.
#[inline]
#[cfg_attr(not(test), allow(dead_code))]
fn cover_of(id: BlockId) -> u8 {
    cover_table()[id as usize]
}

/// The table itself, so a loop that reads it half a million times can
/// take the reference **once**.
///
/// `OnceLock` costs an atomic load per access -- nothing on its own, and
/// 0.08 ms per chunk when the access is nine per face on every face of
/// every block. Hoisting it out of the loop is free and gives that back.
/// Whether the mesher draws this block as something other than the cube
/// its table row describes -- a model of boxes, a pair of crossed quads, a
/// flat quad -- and so covers nothing of the cell under it, whatever that
/// row says about its height.
///
/// **A list that was grown one sky hole at a time, and is one question
/// now.** A block whose row is a part-height cube hides the top face of
/// the block it stands on (`face_visible`: a layer's footprint is the whole
/// cell), which is right for a drift of snow and wrong for anything drawn
/// narrower than its cell. It was found for the carcass, then the barrel
/// and the jug, then the nest, each from a photograph of a pale square of
/// sky round the thing -- and the straw bed, the bed, the stool and the
/// table had it all along, because they were drawn as the cube and the
/// cube did cover its floor until they became models. The rest of the
/// table rows that describe one shape and are drawn as another are here
/// too, so the next model added to `build_mesh` is one line in this list
/// and not the next photograph; `no_block_leaves_a_hole_in_the_floor_under_it`
/// meshes every block there is on a floor and holds this to it.
pub(crate) fn drawn_as_model(id: BlockId) -> bool {
    use primitive_shared::types as t;
    mod_model(id).is_some()
        || is_cross(id)
        || is_flat(id)
        || t::is_carcass(id)
        || t::is_bones(id)
        // A body and the bones it becomes are the player's own figure
        // lying down (`player_model::build_fallen`), and a figure on its
        // side covers no more of the floor than an animal on its side
        // does.
        || t::is_corpse(id)
        || t::is_barrel(id)
        || t::is_branch(id)
        || is_furniture(id)
        // A pit kiln is pots, fibre or logs in a hole (`pit_kiln_block`), and
        // the floor of the pit shows between the pots.
        || primitive_shared::pit::is_pit_kiln(id)
        // ...and a hollow log is its walls (`hollow_log_block`): its floor
        // is whole, but the faces beside it show through the core.
        || primitive_shared::hollow::is_hollow_log(id)
        // ...and an unlit pile of logs is its logs (`log_pile_block`): one
        // log lies in the middle of its cell with the grass round it.
        || primitive_shared::pit::pile_extent(id).is_some()
        // A standing torch is a pole a sixteenth and a half across in the
        // middle of its cell (`standing_torch_block`), and hides nothing.
        || primitive_shared::wildfire::is_standing_torch(id)
        // A wild hive is a comb against a trunk (`hive_block`), half a cell
        // deep: the cells beside it show past it, so it covers nothing.
        || primitive_shared::bees::is_hive(id)
        // A window lattice is a panel across the middle of its cell.
        || primitive_shared::types::is_lattice(id)
        // ...and a pit prop is a post in the middle of its cell.
        || primitive_shared::types::is_prop(id)
        // A door is a slab of boards along one side of its cell
        // (`door_block`), and the floor of the doorway shows past it.
        || t::is_door(id)
        // A step is a tread and a riser (`step_block`), and the back half of
        // its cell above the tread is air a face beside it shows into.
        || t::is_step(id)
        // A spike of dripstone is half a cell across at its widest
        // (`dripstone_block`), and a stalactite covers nothing under it at
        // all.
        || primitive_shared::dripstone::in_tiers(id)
        // ...and a prickly pear is its pads (`opuntia_block`), a clump in
        // the air of its cell with the sand showing round its foot.
        || t::block_kind(id) == t::BLOCK_CACTUS
        // A thing set down is drawn as nothing here and as an item lying on
        // the floor by the frame (`entities::build_set_down_into`): its
        // eighth of a cube hid the grass under every knife, a square of sky.
        || t::is_set_down(id)
        // ...and a cache's bundle or pot, a model narrower than its cell
        // (`cache_block`): the walls of its hole show round it.
        || primitive_shared::cache::is_holder(id)
        // ...and a mortar, a bowl narrower than its cell (`mortar_block`).
        || primitive_shared::mortar::is_mortar(id)
        // ...and a churn, a tub narrower than its cell (`churn_block`).
        || primitive_shared::churn::is_churn(id)
        // ...and a spit, two sticks and a pole in the air (`spit_block`).
        || primitive_shared::spit::is_spit(id)
        // ...and a campfire, a ring of stones with gaps between them
        // (`campfire_block`): a wall beside it shows between the stones,
        // and the slab it used to be hid the foot of that wall.
        || primitive_shared::campfire::has_ring(id)
        || matches!(
            t::block_kind(id),
            t::BLOCK_NEST
                | t::BLOCK_NEST_EGGS
                // ...and an ostrich's scrape, a rim and the eggs in it.
                | t::BLOCK_OSTRICH_NEST
                // A cairn is three stones and the air between them.
                | t::BLOCK_CAIRN
                // ...and a blaze is a shaving off one face of a trunk.
                | t::BLOCK_BLAZE
                // ...and a torch on a wall is a stick leaning out of it.
                | t::BLOCK_WALL_TORCH
                | t::BLOCK_WALL_TORCH_OUT
                | t::BLOCK_JUG
                | t::BLOCK_DRYING_RACK
                | t::BLOCK_HIDE_FRAME
                | t::BLOCK_BRACKET_FUNGUS
                // ...and a pot of earth, which is a pot (`plant_model::pot`).
                | t::BLOCK_PLANTER
        )
}

/// What a quarter turn about the vertical does to how a block is drawn.
/// See [`what_a_quarter_turn_does`].
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum QuarterTurn {
    /// The same drawing: a stone, a table, a barrel.
    Unchanged,
    /// A different one: a jug's handle moves, a chair's back.
    Changed,
    /// Drawn differently in two cells before anything is turned: a tuft
    /// jittered by where it grows, a carcass lying the way its cell
    /// hashes. The world has chosen its direction already.
    ChosenByTheCell,
}

/// A drawing reduced to what an eye can tell apart: the block seen
/// straight on from each of its six sides, as a picture of how near the
/// nearest surface is and what it is painted with.
///
/// **Depth pictures, and not the triangles or even the planes.** Two ways
/// of cutting one shape into boxes are one thing to look at and two things
/// to compare. A barrel's walls are two long boxes and two short ones
/// fitted between them, so a quarter turn swaps which pair is long and
/// moves every face buried in a corner; compared plane by plane, the
/// barrel -- the same from every side -- came out as a block that turns.
/// What is nearest along a line of sight does not care how it was cut.
///
/// Faces that are not square to an axis (the crossed quads of a tuft or a
/// flame) are left out: nothing that turns is built from them.
#[cfg(test)]
pub(crate) type Look = [Vec<Option<(i64, u32)>>; 6];

/// Cells across each depth picture: a sixty-fourth of a block, which is
/// the quarter sixteenth every model is written to.
#[cfg(test)]
const LOOK_GRID: usize = 64;

/// How `block` looks standing alone in the air at `at`, from each of its
/// six sides, turned `quarters` quarter turns about the cell's upright
/// middle. Depths are in 256ths of a block, in the cell's own frame.
#[cfg(test)]
pub(crate) fn look_of(block: BlockId, at: (i32, i32, i32), quarters: u32) -> Look {
    let cache = plant_tests::cache_of(|x, y, z| if (x, y, z) == at { block } else { BLOCK_AIR });
    let mesh = plant_tests::mesh_of(&cache);
    let mut look: Look = std::array::from_fn(|_| vec![None; LOOK_GRID * LOOK_GRID]);
    let cell = 256 / LOOK_GRID as i64;
    for tri in mesh.indices.chunks_exact(3) {
        let [a, b, c] = [tri[0], tri[1], tri[2]].map(|k| {
            let p = mesh.vertices[k as usize].position;
            let mut q = [
                ((p[0] - at.0 as f32) * 256.0).round() as i64,
                ((p[1] - at.1 as f32) * 256.0).round() as i64,
                ((p[2] - at.2 as f32) * 256.0).round() as i64,
            ];
            for _ in 0..quarters % 4 {
                q = [q[2], q[1], 256 - q[0]];
            }
            q
        });
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        // Square to one axis, and which way along it the face looks.
        let (axis, outward) = match (n[0] != 0, n[1] != 0, n[2] != 0) {
            (true, false, false) => (0, n[0] > 0),
            (false, true, false) => (1, n[1] > 0),
            (false, false, true) => (2, n[2] > 0),
            _ => continue,
        };
        let side = axis * 2 + usize::from(!outward);
        let (s, t) = match axis {
            0 => (1, 2),
            1 => (0, 2),
            _ => (0, 1),
        };
        let depth = a[axis];
        let layer = mesh.vertices[tri[0] as usize].tex_layer();
        let flat = [a, b, c].map(|p| (p[s], p[t]));
        let edge = |p: (i64, i64), q: (i64, i64), r: (i64, i64)| (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0);
        let range = |values: [i64; 3]| {
            let low = values.iter().min().copied().unwrap_or(0).div_euclid(cell).max(0);
            let high = values.iter().max().copied().unwrap_or(0).div_euclid(cell).min(LOOK_GRID as i64 - 1);
            low..=high
        };
        for i in range(flat.map(|p| p.0)) {
            for j in range(flat.map(|p| p.1)) {
                let centre = (i * cell + cell / 2, j * cell + cell / 2);
                let d = [
                    edge(flat[0], flat[1], centre),
                    edge(flat[1], flat[2], centre),
                    edge(flat[2], flat[0], centre),
                ];
                if !(d.iter().all(|&e| e >= 0) || d.iter().all(|&e| e <= 0)) {
                    continue;
                }
                let slot = &mut look[side][i as usize * LOOK_GRID + j as usize];
                let nearer = match *slot {
                    None => true,
                    Some((was, was_layer)) => {
                        if depth == was {
                            layer > was_layer
                        } else {
                            (depth > was) == outward
                        }
                    }
                };
                if nearer {
                    *slot = Some((depth, layer));
                }
            }
        }
    }
    look
}

/// Whether a quarter turn of `block`, as it would be put down with no
/// facing, would show.
///
/// Asked of the mesher's real output, so a new model is covered the day
/// it is drawn -- see the client's
/// `a_block_turns_when_it_is_placed_exactly_when_turning_it_would_show`,
/// which is what holds the table's `faces` to this.
#[cfg(test)]
pub(crate) fn what_a_quarter_turn_does(block: BlockId) -> QuarterTurn {
    // A lean-to is drawn whole by its middle cell and by no other
    // (`lean_to_block`), so the cell a player puts down -- its mouth, the
    // bare id -- draws nothing alone, and nothing turned is nothing. Its
    // middle, turned the same way, is the hut.
    let block = if primitive_shared::lean_to::is_lean_to(block) {
        primitive_shared::lean_to::cell(primitive_shared::types::block_facing(block), 8)
    } else {
        block
    };
    let here = look_of(block, (8, 4, 8), 0);
    // **Several other cells, not one.** A cell's turn is two bits of a hash,
    // so any one other cell has a quarter chance of being laid exactly the
    // same way -- which is what (3, 4, 11) is for a stone lying on the ground
    // (`relief::Relief::turn_of`), and a scattering the world turns read here
    // as a block a placer should turn.
    if [(3, 4, 11), (5, 4, 2), (12, 4, 6), (1, 4, 14)].into_iter().any(|cell| look_of(block, cell, 0) != here) {
        return QuarterTurn::ChosenByTheCell;
    }
    if look_of(block, (8, 4, 8), 1) == here {
        QuarterTurn::Unchanged
    } else {
        QuarterTurn::Changed
    }
}

/// **A block light passes through and sight does not: ice.**
///
/// `is_opaque` is a question about light, and ice answers it no -- two
/// levels taken out, so the sea under a frozen bay is not a cave (see its
/// row in `blocks`). Cover is a question about *sight*, and the picture is
/// solid in every texel, so ice hides its whole cell exactly as stone does.
/// Reading the light answer for both is what drew ice as a leaf:
///
/// * every face between two cells of a frozen lake was drawn, by the leaf
///   rule (`face_visible`: the lower of two draws the face they share) --
///   a wall of quads under every sheet of ice, buried where nothing can
///   see it, a whole lake's worth per chunk;
/// * a leaf, a tuft of turf or a stone beside ice drew its face into the
///   ice as well as the ice drawing its own -- two depth-writing quads in
///   one plane, which is the shimmer every other coplanar pair in this file
///   was written to stop.
///
/// Rejected: making ice opaque in its row. That is the lighting answer,
/// and a frozen bay with a roof that stops the sun is the thing the row
/// was written to prevent.
#[inline]
fn hides_its_cell_from_sight(id: BlockId) -> bool {
    primitive_shared::types::block_kind(id) == primitive_shared::types::BLOCK_ICE
}

/// Which faces of each of the chunk's sections sight crosses between,
/// from the cells of this snapshot (`sections::connectivity`). A cell
/// stops sight exactly when it hides its whole cell from the face loop --
/// `FULL_COVER` -- so the walk agrees with what the mesh actually closes.
///
/// **Nothing at or over the ceiling is read: it is air.** `fill` copies
/// one plane over the skyline and no more, and the planes above keep what
/// the last chunk meshed in this pooled snapshot left there -- while the
/// flood covers the whole of the section the skyline is in. A mountain
/// meshed a moment before on the same worker left a stone plane over a
/// forest's canopy, the canopy's section joined nothing to its top, and
/// the ground straight under a flying player -- whose line of sight down
/// never leaves its own column -- was not drawn: sky, with the grass
/// tufts standing in it (`the_joins_of_a_column_do_not_depend_on_what_the_snapshot_held_before`).
fn section_joins(cache: &Neighbourhood) -> [crate::engine::sections::Joins; primitive_shared::packed::SECTIONS] {
    let table = cover_table();
    let ceiling = cache.ceiling;
    crate::engine::sections::connectivity(
        |x, y, z| {
            (y as i32) < ceiling
                && table[cache.blocks[padded_index(x + PAD as usize, y, z + PAD as usize)] as usize] == FULL_COVER
        },
        ceiling,
    )
}

#[inline]
fn cover_table() -> &'static [u8; 1 << 16] {
    static TABLE: std::sync::OnceLock<Box<[u8; 1 << 16]>> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = Box::new([0u8; 1 << 16]);
        for (id, slot) in table.iter_mut().enumerate() {
            let id = id as BlockId;
            // **A furnace is opaque to the light and not to the eye.** Its row
            // is a whole cube of clay that stops all light (`types::is_opaque`,
            // which the server and the light engine ask too, and which this
            // leaves as it was), and it is drawn as a model that does not
            // reach the corners above its footing: covering the faces of a
            // wall beside it would leave holes into that wall round the dome.
            *slot = if (is_opaque(id) && !is_furnace(id)) || hides_its_cell_from_sight(id) {
                FULL_COVER
            } else if primitive_shared::types::is_step(id) {
                // **A step covers what its tread covers**: the whole top of
                // the block under it, and the lower half of every side --
                // the tread is the whole lower half of the cell in every
                // shape a step takes (`geometry::step_pose_boxes`), so a
                // slab beside a stair is hidden where the two meet and
                // nothing taller is. It was `FULL_COVER` by way of
                // `is_opaque`, which culled the upper half of every face
                // a stair stood against and left a hole there.
                //
                // Rejected: crediting the riser too, per facing. The back
                // of a straight step is whole, but an outside corner cuts
                // its riser to a post (`geometry::step_shape`), and the
                // cover is a question about the pair of cells alone; a
                // buried face behind a riser costs two triangles, a
                // missing one is a hole.
                FULL_COVER / 2
            } else if drawn_as_model(id) {
                // **A carcass covers nothing, whatever its table row
                // says.** Its row is a low cube -- that is what the
                // collider and the step height read -- but it is drawn
                // as the animal's model (`animal_model::build_fallen`),
                // which does not fill the cell's floor. Read as a layer
                // it hid the top face of the block under it, and a
                // player looking down at a dead boar saw the sky
                // through the ground around its belly.
                0
            } else if is_partial(id) {
                primitive_shared::types::block_layers(id)
            } else {
                0
            };
        }
        table
    })
}

#[cfg(test)]
#[path = "mesh_cover_claim_tests.rs"]
mod cover_claim_tests;

#[cfg(test)]
#[path = "mesh_model_cover_tests.rs"]
mod model_cover_tests;

const PAD: i32 = 1;
const PADDED_X: usize = CHUNK_SIZE_X + 2;
const PADDED_Z: usize = CHUNK_SIZE_Z + 2;

#[inline]
fn padded_index(px: usize, y: usize, pz: usize) -> usize {
    (y * PADDED_Z + pz) * PADDED_X + px
}

/// How far one step along each axis moves through the padded arrays.
///
/// The mesher samples the neighbourhood a few hundred thousand times per
/// chunk, and doing it by recomputing `padded_index` from three
/// coordinates means a multiply, an add and four range comparisons every
/// time. Stepping by a constant offset from the current cell's index is
/// an add.
const STRIDE_X: isize = 1;
const STRIDE_Z: isize = PADDED_X as isize;
const STRIDE_Y: isize = (PADDED_X * PADDED_Z) as isize;

impl Neighbourhood {
    /// One past the highest cell in the chunk that holds anything.
    ///
    /// The face loop has no business walking the sky. A chunk is the
    /// full 64-block height of the world but terrain tops out well below
    /// that, and every cell above it costs a read and a comparison for a
    /// `continue`.
    ///
    /// This replaces an "is the whole chunk empty" scan that could never
    /// succeed: chunks span the entire world height and every one of
    /// them has bedrock in it, so the scan walked 16,384 cells to return
    /// `false` every single time. Tracking the ceiling during `fill` --
    /// which is already touching every cell -- costs nothing and bounds
    /// the expensive loop instead of merely failing to skip it.
    pub fn ceiling(&self) -> i32 {
        self.ceiling
    }

    /// How much thickness this chunk's stones and sticks are given: the
    /// two-tier surface near, one tier past the default line, the flat quad
    /// past the player's. See `lod::stones_at`.
    pub fn lay_stones(&mut self, detail: crate::engine::lod::StoneDetail) {
        self.stone_detail = detail;
    }

    /// Builds this chunk's crowns as solid shells, for a chunk past the
    /// see-through canopy line. See `lod::leaves_see_through_at`.
    pub fn draw_leaves_solid(&mut self, solid: bool) {
        self.leaves_solid = solid;
    }

    /// Builds this chunk's see-through crowns without their insides, for a
    /// chunk past `lod::CROWN_INSIDES_CHUNKS`. The leaves are still cut out:
    /// this takes away geometry, not holes.
    pub fn hollow_crowns(&mut self, hollow: bool) {
        self.hollow_crowns = hollow;
    }

    /// Lays the turf's own blades over this chunk at `density`, or none. See
    /// `meadow::meshes_blades_at` for which chunks.
    pub fn grow_blades(&mut self, density: crate::engine::meadow::Density) {
        self.meadow = density;
    }

    /// Which season the flowers of this chunk are drawn in. See
    /// `types::is_in_bloom`.
    pub fn in_season(&mut self, season: primitive_shared::season::Season) {
        self.season = Some(season);
    }

    /// The block at a cell of the chunk, for a test that has to say the
    /// snapshot's cells did not move.
    #[cfg(test)]
    pub(crate) fn block_for_test(&self, lx: i32, y: i32, lz: i32) -> BlockId {
        self.block(lx, y, lz)
    }

    /// Draws this chunk's turf and crowns on the year's `key` day, with the
    /// trunks of the trees round it (`ChunkManager::trunks_near`), by world
    /// column. See `engine::year`.
    pub fn in_year(&mut self, key: crate::engine::year::YearKey, trunks: &[(i32, i32)]) {
        self.year = Some(key);
        self.trunks.clear();
        self.trunks.extend_from_slice(trunks);
    }

    /// What is in the pit kilns of this chunk. See `pottery`.
    pub fn set_pottery(&mut self, pottery: Vec<((i32, i32, i32), Vec<BlockId>)>) {
        self.pottery = pottery;
    }

    /// The pieces in the pit kiln at a global cell, if the server has said.
    fn pottery_at(&self, cell: (i32, i32, i32)) -> Option<&[BlockId]> {
        self.pottery.iter().find(|(at, _)| *at == cell).map(|(_, pieces)| pieces.as_slice())
    }

    /// The chests of this chunk the frame is drawing a lid for. See
    /// `swung_lids`.
    pub fn set_swung_lids(&mut self, lids: Vec<(i32, i32, i32)>) {
        self.swung_lids = lids;
    }

    /// The water this chunk's cells hold beside their blocks
    /// (`ChunkManager::held_in`, `primitive_shared::held`).
    pub fn set_held(&mut self, held: primitive_shared::held::HeldCells) {
        self.held = held;
        self.held_told = true;
    }

    /// [`Self::set_held`], and the held water of the ring of cells round the
    /// chunk out of the eight chunks round it (`held_of`, by chunk), so a
    /// floor in the padding is read as it is rather than not at all.
    ///
    /// **Why the ring is needed.** A surface's corner is the average of the
    /// water round it (`neighbour_surface`), and the two chunks either side of
    /// a seam each average the same four cells -- two of them in the other's
    /// padding. A floor's water counted where its layer is known and not
    /// where it is not would be counted by one chunk and not the other, and
    /// the surface over a terrace of lips straddling a seam would part along
    /// it in a slit.
    pub fn set_held_around(&mut self, pos: ChunkPos, held_of: impl Fn(ChunkPos) -> primitive_shared::held::HeldCells) {
        self.set_held(held_of(pos));
        self.held_ring.clear();
        for dcx in -1..=1i32 {
            for dcz in -1..=1i32 {
                if dcx == 0 && dcz == 0 {
                    continue;
                }
                for (index, depth) in held_of(ChunkPos::new(pos.x + dcx, pos.z + dcz)) {
                    let index = index as usize;
                    let (lx, lz, y) = (index % CHUNK_SIZE_X, index / CHUNK_SIZE_X % CHUNK_SIZE_Z, index / (CHUNK_SIZE_X * CHUNK_SIZE_Z));
                    let (x, z) = (lx as i32 + dcx * CHUNK_SIZE_X as i32, lz as i32 + dcz * CHUNK_SIZE_Z as i32);
                    if (-PAD..CHUNK_SIZE_X as i32 + PAD).contains(&x) && (-PAD..CHUNK_SIZE_Z as i32 + PAD).contains(&z) {
                        self.held_ring.push((padded_index((x + PAD) as usize, y, (z + PAD) as usize), depth));
                    }
                }
            }
        }
        self.held_ring.sort_unstable();
        self.held_ring_told = true;
    }

    /// **The water a floor part way up its cell holds** (`held::floor`), as
    /// the layer says, for the padded `cell` at height `y` -- or `None` where
    /// the layer cannot say: a snapshot nobody told (`held_told`), or a cell
    /// in the padding of one told only its own chunk (`set_held`, not
    /// `set_held_around`).
    ///
    /// **And a fire's or a torch's** (`held::stands_in`), whose water is the
    /// layer's alone -- but where the layer cannot say, nought rather than
    /// `None`: a fire is drawn dry unless the layer says the water is in it,
    /// as it always was, and never flooded on a guess from the pond beside it
    /// (`part_in_water`'s fallback), which would be a burning ring drawn
    /// under a lake the server has not let into it. Not a furnace, whose
    /// water is behind its clay and is not drawn (`stands_in_its_cell`): the
    /// water beside one meets its walls as it always did.
    fn floor_water(&self, cell: usize, y: i32, id: BlockId) -> Option<u8> {
        let fire = primitive_shared::held::stands_in(id) && !is_furnace(id);
        if primitive_shared::held::floor(id) == 0 && !fire {
            return None;
        }
        if !self.held_told || y < 0 || y >= CHUNK_SIZE_Y as i32 {
            return fire.then_some(0);
        }
        let plane = cell % (PADDED_X * PADDED_Z);
        let (x, z) = ((plane % PADDED_X) as i32 - PAD, (plane / PADDED_X) as i32 - PAD);
        let inside = (0..CHUNK_SIZE_X as i32).contains(&x) && (0..CHUNK_SIZE_Z as i32).contains(&z);
        if inside {
            return Some(primitive_shared::held::water_in(id, self.held_at(x, y, z)));
        }
        if !self.held_ring_told {
            return fire.then_some(0);
        }
        let at = padded_index((x + PAD) as usize, y as usize, (z + PAD) as usize);
        let held = self.held_ring.binary_search_by_key(&at, |&(i, _)| i).map_or(0, |i| self.held_ring[i].1);
        Some(primitive_shared::held::water_in(id, held))
    }

    /// How much water the cell at chunk-local `(x, y, z)` holds beside its
    /// block. Nought for a snapshot nobody told.
    fn held_at(&self, x: i32, y: i32, z: i32) -> u8 {
        if self.held.is_empty() || y < 0 || y >= CHUNK_SIZE_Y as i32 {
            return 0;
        }
        let index = primitive_shared::types::Chunk::index(x as usize, y as usize, z as usize) as u32;
        primitive_shared::held::level_at(&self.held, index)
    }

    /// The lids this neighbourhood's mesh leaves out, for the frame to take
    /// over when the mesh lands (`ChunkManager::note_meshed_lids`).
    pub fn swung_lids(&self) -> &[(i32, i32, i32)] {
        &self.swung_lids
    }

    /// Whether the chest at a global cell has its lid drawn by the frame.
    pub(crate) fn lid_swings_at(&self, cell: (i32, i32, i32)) -> bool {
        self.swung_lids.contains(&cell)
    }

    /// Whether `mark_coarse` was called on this snapshot.
    pub(crate) fn is_coarse(&self) -> bool {
        self.coarse
    }

    /// Says these cells are `lod::coarsen`'s work rather than the
    /// world's, which changes exactly one thing about how they are
    /// meshed: see `flat_lit` in `build_mesh`.
    pub(crate) fn mark_coarse(&mut self) {
        self.coarse = true;
    }

    /// One of the chunk's own cells: the block, and its packed light.
    ///
    /// The mesher itself never uses this -- it steps through the padded
    /// array by constant offsets, which is the whole reason that array
    /// is shaped the way it is. This is for `lod::coarsen`, which walks
    /// the chunk once by coordinate before the meshing starts and would
    /// otherwise need the padding layout made public.
    pub(crate) fn own_cell(&self, x: usize, y: usize, z: usize) -> (BlockId, u8) {
        let index = padded_index(x + PAD as usize, y, z + PAD as usize);
        (self.blocks[index], self.light[index])
    }

    /// ...and writing one back. Only the chunk's own cells: the ring of
    /// padding around them has to stay as the world really is, which is
    /// what makes a seam between two detail levels hole-free. See
    /// `lod`.
    pub(crate) fn set_own_cell(&mut self, x: usize, y: usize, z: usize, id: BlockId, light: u8) {
        let index = padded_index(x + PAD as usize, y, z + PAD as usize);
        self.blocks[index] = id;
        self.light[index] = light;
    }

    /// Recomputes the ceiling from the block array.
    ///
    /// `fill` maintains it as it goes, so the only caller is a test that
    /// writes the blocks directly. It exists so that "what the ceiling
    /// means" has one definition: a test that set the field by hand
    /// would silently disagree with `fill` the day the rule changes, and
    /// the symptom -- `build_mesh` returning nothing -- looks like a
    /// meshing bug rather than a stale fixture.
    #[cfg(test)]
    pub fn recompute_ceiling(&mut self) {
        self.ceiling = 0;
        for y in 0..CHUNK_SIZE_Y as i32 {
            for z in 0..CHUNK_SIZE_Z as i32 {
                for x in 0..CHUNK_SIZE_X as i32 {
                    if self.block(x, y, z) != BLOCK_AIR {
                        self.ceiling = y + 1;
                    }
                }
            }
        }
    }
}

impl Default for Neighbourhood {
    fn default() -> Self {
        Self {
            blocks: vec![BLOCK_AIR; PADDED_X * CHUNK_SIZE_Y * PADDED_Z],
            light: vec![0; PADDED_X * CHUNK_SIZE_Y * PADDED_Z],
            ceiling: 0,
            coarse: false,
            pottery: Vec::new(),
            swung_lids: Vec::new(),
            held: Vec::new(),
            held_told: false,
            held_ring: Vec::new(),
            held_ring_told: false,
            stone_detail: crate::engine::lod::StoneDetail::Full,
            leaves_solid: false,
            hollow_crowns: false,
            meadow: crate::engine::meadow::Density::Off,
            season: None,
            year: None,
            trunks: Vec::new(),
        }
    }
}

/// One source plane -- a chunk's cells at a single y.
const SOURCE_PLANE: usize = CHUNK_SIZE_X * CHUNK_SIZE_Z;
/// ...and one padded plane, which is what a step in y costs here.
const PADDED_PLANE: usize = PADDED_X * PADDED_Z;

/// Which padded columns one of the nine chunks owns, and where they sit
/// inside it, along one axis.
///
/// The padded box is one chunk with a single column of each neighbour
/// glued round it, so along either axis the three chunks contribute a
/// column, sixteen columns and a column. Returned as
/// (first padded index, first local index, how many) so the copy below
/// can address a whole run at once.
#[inline]
fn span(step: usize, size: usize) -> (usize, usize, usize) {
    match step {
        0 => (0, size - 1, 1),         // the neighbour's last column
        1 => (PAD as usize, 0, size),  // the chunk itself
        _ => (size + PAD as usize, 0, 1), // the neighbour's first column
    }
}

/// A chunk's blocks, but only if there are as many of them as there are
/// cells in a chunk.
///
/// A `Chunk` carries its block array in a `Vec` -- serde's derive stops
/// at arrays of thirty-two -- so a chunk that arrived over a socket
/// carries whatever length the sender put in it. The copy below moves
/// whole rows with `copy_from_slice`, which would panic on a short one;
/// treating it as absent instead lands on the per-cell fallback, which
/// is the same answer the old per-cell indexing would have given for a
/// chunk that was merely missing.
#[inline]
fn chunk_slice(data: Option<&[BlockId]>) -> Option<&[BlockId]> {
    data.filter(|d| d.len() >= CHUNK_SIZE_X * CHUNK_SIZE_Y * CHUNK_SIZE_Z)
}

impl Neighbourhood {
    pub fn fill<S: BlockSource>(&mut self, pos: primitive_shared::types::ChunkPos, blocks: &S, light: &LightMap) {
        let origin_x = pos.x * CHUNK_SIZE_X as i32;
        let origin_z = pos.z * CHUNK_SIZE_Z as i32;
        // These buffers go round a pool, so a snapshot that was coarse
        // last time has to stop being coarse the moment it holds real
        // blocks again -- otherwise a chunk the player walked *toward*
        // would be rebuilt at full detail and still lit flat.
        self.coarse = false;
        // ...and the pottery goes with the blocks it was told about: a
        // pooled snapshot must not draw last chunk's bricks in this one.
        self.pottery.clear();
        // ...nor last chunk's open chest, which would take the lid off a
        // shut one here and leave it off until something edited the chunk.
        self.swung_lids.clear();
        // ...nor last chunk's water in this chunk's logs.
        self.held.clear();
        self.held_told = false;
        self.held_ring.clear();
        self.held_ring_told = false;
        // ...and a far chunk's flat stones do not follow the snapshot to a
        // near one.
        self.stone_detail = crate::engine::lod::StoneDetail::Full;
        // ...nor its solid crowns, nor its hollow ones.
        self.leaves_solid = false;
        self.hollow_crowns = false;
        // ...nor a near chunk's blades, nor the season it was told.
        self.meadow = crate::engine::meadow::Density::Off;
        self.season = None;
        // ...nor the day of the year, nor another chunk's trees.
        self.year = None;
        self.trunks.clear();

        // **The skyline first, so the copy below can stop under it.**
        //
        // The ceiling is a function of the chunk's own cells alone (a
        // tall neighbour is sampled for culling and ambient occlusion but
        // cannot make us mesh sky we do not own), and the chunk's own
        // cells arrive as one contiguous array -- so finding it is a
        // scan of whole planes from the roof of the world down, stopping
        // at the first that holds anything. On ordinary terrain that is
        // a few kilobytes read in order and the answer is around y 45,
        // which then takes a third of the padded box out of the copy
        // entirely. It used to be tracked per cell *during* the fill,
        // which meant the fill had to walk the sky to discover there was
        // nothing in it.
        self.ceiling = match (blocks.packed_chunk(pos), chunk_slice(blocks.chunk_data(pos))) {
            // The client's own chunks. A section of sky is one comparison
            // here rather than 4,096, so two thirds of a chunk is
            // dismissed in a dozen branches. See `PackedChunk::skyline`.
            (Some(packed), _) => packed.skyline(),
            (None, Some(own)) => (0..CHUNK_SIZE_Y)
                .rev()
                .find(|y| own[y * SOURCE_PLANE..(y + 1) * SOURCE_PLANE]
                    .iter()
                    .any(|&id| id != BLOCK_AIR))
                .map_or(0, |y| y as i32 + 1),
            // A `BlockSource` with no bulk access cannot be asked for its
            // skyline cheaply -- finding it would be the 65,536 per-cell
            // queries this exists to avoid. Meshing the whole column
            // instead is slower and produces exactly the same mesh: the
            // face loop emits nothing for an air cell either way. Nothing
            // in the client takes this path; it is here so a test source
            // still gets a correct mesh.
            (None, None) => CHUNK_SIZE_Y as i32,
        };

        // One past the last plane the face loop can read. It walks
        // `0..ceiling` and samples one cell above, so the plane *at* the
        // ceiling has to be filled and nothing above it ever is. Planes
        // left untouched keep whatever the previous chunk to use this
        // pooled neighbourhood put there, which is exactly why the bound
        // has to be one *more* than the loop's own.
        let planes = (self.ceiling as usize + 1).min(CHUNK_SIZE_Y);

        // Nine chunks, one rectangle of columns each, copied a row at a
        // time.
        //
        // **A row is contiguous in both arrays**, and that is the whole
        // point. Addressing this per cell -- which is what walking a
        // column at a time forced -- steps through the source in strides
        // of a plane and the destination in strides of a padded plane,
        // so all sixty-four cells of a column land on sixty-four
        // different cache lines and every one of the 324 columns pays
        // that again. Sixteen adjacent cells of one row are thirty-two
        // adjacent bytes; the middle chunk, which is 256 of the 324
        // columns, therefore moves as one `copy_from_slice` per row
        // rather than as sixteen scattered loads and stores.
        for sz in 0..3usize {
            for sx in 0..3usize {
                let cpos = primitive_shared::types::ChunkPos::new(
                    pos.x + sx as i32 - PAD,
                    pos.z + sz as i32 - PAD,
                );
                // Nine lookups per fill, once each, rather than one per
                // column: that is what the memo this replaced was for.
                //
                // Packed first, because that is what the client keeps;
                // the flat slice is for sources that build their world
                // out of plain arrays. The light is always packed, and
                // packed to the right length by construction
                // (`PackedLight::pack` refuses any other), which is why
                // the length check this used to make on it is gone.
                let packed = blocks.packed_chunk(cpos);
                let block_data = match packed {
                    Some(_) => None,
                    None => chunk_slice(blocks.chunk_data(cpos)),
                };
                let light_data = light.chunk_light(cpos);

                let (dst_px, src_lx, width) = span(sx, CHUNK_SIZE_X);
                let (dst_pz, src_lz, depth) = span(sz, CHUNK_SIZE_Z);

                for y in 0..planes {
                    let dst_plane = y * PADDED_PLANE;
                    let src_plane = y * SOURCE_PLANE;
                    for row in 0..depth {
                        let dst = dst_plane + (dst_pz + row) * PADDED_X + dst_px;
                        let src = src_plane + (src_lz + row) * CHUNK_SIZE_X + src_lx;

                        match (packed, block_data) {
                            // A row is always inside one section, which
                            // is the contract `copy_run` asks for.
                            (Some(chunk), _) => {
                                chunk.copy_run(src, &mut self.blocks[dst..dst + width]);
                            }
                            (None, Some(data)) => {
                                self.blocks[dst..dst + width]
                                    .copy_from_slice(&data[src..src + width]);
                            }
                            // No bulk access: either the chunk isn't
                            // loaded, or this `BlockSource` doesn't
                            // implement the optional fast path. Fall back
                            // to the per-cell query rather than silently
                            // reading air -- getting that wrong makes
                            // whole chunks vanish. A cell nobody can
                            // answer for is *unknown*, not air: see
                            // `UNKNOWN_BLOCK`.
                            (None, None) => {
                                let gz = origin_z + (dst_pz + row) as i32 - PAD;
                                for step in 0..width {
                                    let gx = origin_x + (dst_px + step) as i32 - PAD;
                                    self.blocks[dst + step] = blocks
                                        .block_at(gx, y as i32, gz)
                                        .unwrap_or(UNKNOWN_BLOCK);
                                }
                            }
                        }

                        match light_data {
                            Some(data) => {
                                data.copy_run(src, &mut self.light[dst..dst + width]);
                            }
                            // Unlit (unloaded) neighbour: full sky, so the
                            // frontier reads slightly bright rather than a
                            // wall of shadow.
                            None => self.light[dst..dst + width].fill(0x0F),
                        }
                    }
                }
            }
        }
    }

    /// Local chunk coordinates, extended by one in X/Z. Outside the
    /// world vertically: below is solid, above is open air.
    ///
    /// The face loop uses `block_near`, which is the same lookup without
    /// the bounds checks (see its note on why it can skip them), so this
    /// general form is left for the callers that cannot make that
    /// argument: `recompute_ceiling`, and `liquid_depth_below`, which
    /// walks a whole column downward and so is the one sample in the
    /// mesher that is not one step from the cell being meshed.
    #[inline]
    fn block(&self, lx: i32, y: i32, lz: i32) -> BlockId {
        if y < 0 {
            return primitive_shared::types::BLOCK_STONE;
        }
        if y >= CHUNK_SIZE_Y as i32 || lx < -PAD || lz < -PAD
            || lx > CHUNK_SIZE_X as i32 || lz > CHUNK_SIZE_Z as i32
        {
            return BLOCK_AIR;
        }
        self.blocks[padded_index((lx + PAD) as usize, y as usize, (lz + PAD) as usize)]
    }

    /// Where the neighbouring chunks' meshers may have put a corner on
    /// our seam, as a bitset over the chunk's corner lattice: **every
    /// corner of every seam**, up to the skyline.
    ///
    /// A rectangle that runs along a seam is given a vertex at every whole
    /// block of it, so whatever the chunk next door ends its own rectangles
    /// at -- every corner of a face is a whole block -- the two sides share
    /// it. Nothing is predicted, so nothing can be predicted wrong.
    ///
    /// **This used to be a prediction, and the prediction stopped holding
    /// at the edge of sight.** It marked the corners of every ring cell
    /// whose signature (block, light) differed from the cell beside it or
    /// under it, which is where the neighbour's rectangles end *if the
    /// neighbour is meshed from the same cells*. A coarse chunk
    /// (`lod::coarsen`) is not: its rectangles end where its 2x2 cells
    /// change, lit flat, and a full chunk's end where its corner shade
    /// changes, which no ring signature says either. Every such corner sat
    /// inside a rectangle's edge across the seam -- "старые трещины
    /// Т-стыков вернулись, в пещерах перед самым туманом", where a
    /// mountain's chunks go coarse at twelve chunks with the bands set at
    /// twenty-four (`lod::band_start`). Over the places
    /// `coarsening_a_chunk_puts_no_t_junction_on_its_seams` walks, two coarse
    /// chunks side by side left up to 76 T-junctions on their seam and a
    /// fine one beside a coarse one up to 6 where full detail left none.
    ///
    /// **What it costs, measured** (`lod::what_a_coarse_chunk_costs`, the
    /// same chunks before and after): +123 solid triangles in 1 781 217 at
    /// full detail and +3 410 in 748 286 coarse -- under half a per cent,
    /// because only a rectangle with an edge on a seam takes a vertex, and
    /// one more vertex on an edge is one more triangle. Rejected on the way:
    /// *leaving a coarse chunk's edge ring at full detail*, so its seam
    /// would be read off real cells as the prediction wants -- 24% more
    /// triangles in every coarse chunk, and still short against the corner
    /// shade of a full neighbour.
    ///
    /// The history before that, kept because it explains the numbers in
    /// `mark_corners`: marking the seam was taken out once on natural
    /// terrain, where it changed nothing measurable, and put back for the
    /// test world, whose plots meet on the seams; with the closing done by
    /// inserting vertices rather than cutting, a mark adds a vertex and
    /// nothing cascades from it -- which is also why marking all of them is
    /// cheap now where marking all of them by cutting cost a flat roof
    /// forty-six quads.
    ///
    /// Indexed exactly as the lattice in `mark_corners` is:
    /// `lattice_index(x, y, z)`.
    pub fn seam_marks(&self) -> Vec<u64> {
        let mut marks = vec![0u64; (LATTICE_X * LATTICE_Y * LATTICE_Z).div_ceil(64)];
        let mut mark = |x: usize, y: usize, z: usize| {
            let i = lattice_index(x, y, z);
            marks[i / 64] |= 1 << (i % 64);
        };
        // One plane over the skyline: the top of the highest block there is.
        let top = (self.ceiling().clamp(0, CHUNK_SIZE_Y as i32) as usize).min(LATTICE_Y - 1);
        for y in 0..=top {
            for t in 0..LATTICE_Z {
                mark(0, y, t);
                mark(LATTICE_X - 1, y, t);
            }
            for t in 0..LATTICE_X {
                mark(t, y, 0);
                mark(t, y, LATTICE_Z - 1);
            }
        }
        marks
    }


    /// The block one step away from `base`, which is the padded index
    /// of the cell being meshed.
    ///
    /// **Why this can skip the horizontal bounds checks.** Every sample
    /// the mesher takes is at most one cell away from the cell it is
    /// meshing, on each axis. The face's neighbour moves one step along
    /// the face normal; the ambient-occlusion corners move one step
    /// along each of the two *perpendicular* axes, so the total on any
    /// one axis is never more than one. With x and z running 0..15 and
    /// the cache padded by one, `x + dx` lands in -1..16 -- exactly the
    /// padded range, always. Only y can leave the world, because the
    /// world has a top and a bottom and no padding for them.
    ///
    /// The general `block` remains for the places where that argument
    /// does not hold.
    #[inline(always)]
    fn block_near(&self, base: usize, y: i32, dx: i32, dy: i32, dz: i32) -> BlockId {
        let ny = y + dy;
        if ny < 0 {
            return primitive_shared::types::BLOCK_STONE;
        }
        if ny >= CHUNK_SIZE_Y as i32 {
            return BLOCK_AIR;
        }
        let index = base as isize
            + dx as isize * STRIDE_X
            + dy as isize * STRIDE_Y
            + dz as isize * STRIDE_Z;
        self.blocks[index as usize]
    }

    /// Same stepping, for the light array. See `block_near`.
    #[inline(always)]
    fn light_near(&self, base: usize, y: i32, dx: i32, dy: i32, dz: i32) -> u8 {
        let ny = y + dy;
        if ny >= CHUNK_SIZE_Y as i32 {
            return 0x0F; // open sky
        }
        if ny < 0 {
            return 0;
        }
        let index = base as isize
            + dx as isize * STRIDE_X
            + dy as isize * STRIDE_Y
            + dz as isize * STRIDE_Z;
        self.light[index as usize]
    }

}

/// Builds the mesh for one chunk from an already-filled neighbourhood.
///
/// Takes no world or GPU handles -- only plain data -- so it can run on
/// a worker thread. The main thread fills the `Neighbourhood` (cheap:
/// 324 column lookups) and this does the expensive part off-thread.
/// **Which ids go through every model in `build_mesh` to the cube**,
/// learned as the mesher meets them.
///
/// Between the water hand-overs and the cube loop, `build_mesh` asks each
/// cell some thirty questions -- loose item? hive? prop? stake? door? step?
/// dripstone? rack? set-down thing? kiln? pile? carcass? body? palm? branch?
/// barrel? bones? furniture? plant? -- and every one that says yes draws its
/// model and takes the next cell. Nearly every cell of a world is stone,
/// soil or sand, which says no to all thirty and goes on to be a cube, and
/// 1.5 made the list longer by a model at a time (racks, piles, stakes,
/// frames, set-down things, carcasses, bones). Measured on the benchmark's
/// own ground (`arena::what_the_benchmark_scene_is_made_of`, world `night`,
/// 441 fine chunks, release): skipping the list for stone, dirt, grass and
/// sand alone took 12.20 → 11.04 ms a chunk, and this table, for every id
/// the list turns down, **6.05 → 5.02 ms** (the shipped release profile,
/// the two alternated in one binary, best of three; the same A/B is the
/// last line of that tool). The synthetic chunk of `bench_meshing` barely
/// moves (5.15 → 5.10): its time is faces, not cells, and faces are what
/// this does not touch.
///
/// **The answer is a property of the id, so it is kept.** Every question
/// is about the id alone -- `is_door(id)`, `Species::of_carcass(id)`, the
/// kind in a `matches!` -- and every yes ends in `continue`. So a cell that
/// comes out of the bottom of the list has an id that says no to all of
/// it, and so will every other cell of that id, in any chunk, on any
/// thread. The two flames that draw *and* fall through (a lit campfire, a
/// burning block) sit outside the skipped part for that reason.
///
/// Considered:
///
/// * **A table written by hand** -- "stone, dirt, grass, sand are cubes".
///   The fastest and the one that rots: the next model added to the list
///   for an id in that table would be drawn as a cube, silently. Rejected.
/// * **A table computed from the same predicates at startup.** The list
///   written twice; the same rot, a line further away. Rejected.
/// * **Learned from the list itself (chosen).** The list stays the only
///   place the question is asked; the table can only ever hold what it
///   answered. A new model in the list is a new `continue`, and an id it
///   takes never reaches the line that learns. The one rule this puts on
///   the list: **a question in it must be about the id alone and end in
///   `continue`** -- a model that falls through, or asks the neighbours
///   whether to draw, belongs with the flames above it.
///
/// Sixty-five thousand ids a bit each, eight kilobytes, shared by every
/// mesher thread: a bit only ever goes from 0 to 1, and a thread that has
/// not seen another's write yet just asks the thirty questions once more.
pub(crate) mod plain_cube {
    use primitive_shared::types::BlockId;
    use std::sync::atomic::{AtomicU64, Ordering};

    static KNOWN: [AtomicU64; 1 << 10] = [const { AtomicU64::new(0) }; 1 << 10];

    #[inline]
    pub fn known(id: BlockId) -> bool {
        #[cfg(test)]
        if ASK_EVERYTHING.with(std::cell::Cell::get) {
            return false;
        }
        KNOWN[usize::from(id) >> 6].load(Ordering::Relaxed) & (1 << (id & 63)) != 0
    }

    #[inline]
    pub fn learn(id: BlockId) {
        let word = &KNOWN[usize::from(id) >> 6];
        let bit = 1 << (id & 63);
        // A load first: nearly every call is for a bit already set, and a
        // read-modify-write on a word every thread reads would bounce the
        // cache line between them.
        if word.load(Ordering::Relaxed) & bit == 0 {
            word.fetch_or(bit, Ordering::Relaxed);
        }
    }

    #[cfg(test)]
    thread_local! {
        /// Set by a test to mesh on this thread as if nothing were known,
        /// whatever the other tests have taught the table meanwhile.
        pub static ASK_EVERYTHING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
}

/// Sets `bit` -- [`GROUND_UV_BIT`] or [`ROOTED_UV_BIT`] -- on a vertex that
/// can carry it: a plain cell coordinate, not water. For the ground bit, only
/// on a layer that is the top of open ground (`FaceLayers::is_ground`); the
/// rooted bit is asked for by the caller, which knows the vertex is a plant.
#[inline]
fn mark_ground(vertex: &mut Vertex, textures: &FaceLayers, bit: u32) {
    if vertex.uv & FINE_UV_BIT != 0 || vertex.packed & TRANSLUCENT_BIT != 0 {
        return;
    }
    if bit == GROUND_UV_BIT && !textures.is_ground(vertex.tex_layer()) {
        return;
    }
    if bit == CUT_UV_BIT && !textures.is_turf_cut(vertex.tex_layer()) {
        return;
    }
    // **A cut the year has turned hangs no strands** (`FaceLayers::
    // is_turned_cut`): it wears its own picture's band and roots, which is
    // what the fringe falls back to far off.
    if bit == CUT_UV_BIT && textures.is_turned_cut(vertex.tex_layer()) && crate::engine::opt::snowed_turf() {
        return;
    }

    vertex.uv |= bit;
}

/// Draws one [`TurfLip`]: the mat a sixteenth proud of the cut along its top
/// sixteenth, and the strands hanging from it, into the solid range.
///
/// The mat wears the turf's own top on top -- written as a plain coordinate,
/// sampled where it lies (`WORLD_UV_BIT`) and marked as ground
/// (`GROUND_UV_BIT`), so the brow takes the meadow's
/// lush and dry patches with the meadow and is not a line of the picture's
/// own green along every bank -- the turf's blades (`FaceLayers::turf_edge`)
/// on its front and ends, whose top row is the blades' tips, and the cut
/// under it. The strands wear what hangs in that climate: moss where the
/// turf grew wet, the blades on a meadow, the dry turf's straw. How many and
/// where along the edge is a hash of the cell and the face, so no two lips
/// of a bank are the same lip.
fn push_turf_lip(lip: &TurfLip, textures: &FaceLayers, vertices: &mut Vec<Vertex>, indices: &mut Vec<u32>) {
    let (axis, sign) = FACE_OUTWARD[lip.face];
    let along = if axis == 0 { 2 } else { 0 };
    let (out_from, out_to) = if sign > 0 { (16.0, 17.0) } else { (-1.0, 0.0) };
    let shape = |from_along: f32, to_along: f32, bottom: f32, top: f32| {
        let (mut from, mut to) = ([0.0f32; 3], [0.0f32; 3]);
        (from[axis], to[axis]) = (out_from, out_to);
        (from[along], to[along]) = (from_along, to_along);
        (from[1], to[1]) = (bottom, top);
        (from, to)
    };
    // **Every face drawn, the one against the cut too**, though it is buried
    // in the turf and faces away from anything that could see it. Left open,
    // the box is open a hair past the turf at each end -- grown by `BITE` --
    // and a ray along a step's ragged edge found the hole: two pixels of sky
    // in `a_bank_above_the_eye_shows_no_background_at_any_height_a_jump_reaches`.
    // Two triangles a box buy that back.
    let inner: u8 = 0;
    let at = [lip.at[0] as f32, lip.at[1] as f32, lip.at[2] as f32];
    let (sky, block) = (lip.light & 0x0F, (lip.light >> 4) & 0x0F);
    // **Under snow the mat is under it too** (`Turn::Snowed`): its top is the
    // snow's, its front the riser's cap. Its strands are the winter's blades
    // and not the capped ones -- a strand wears the picture's top rows, and
    // those are snow now.
    let snowed = lip.snowed && textures.turned(textures.layer_for_face(lip.id, 2), crate::engine::year::Turn::Snowed).is_some();
    let top = if snowed {
        textures.layer_for_face(primitive_shared::types::BLOCK_SNOW, 0)
    } else {
        textures.in_year(textures.layer_for_face(lip.id, 0), lip.year, false)
    };
    let blades = textures.turf_edge(lip.id).map_or(top, |edge| textures.in_year(edge, lip.year, false));
    let front = textures.turf_edge(lip.id).map_or(blades, |edge| textures.in_year_snowed(edge, lip.year, snowed));
    let mut layers = [front; 6];
    layers[0] = top;
    layers[1] = textures.in_year(textures.layer_for_face(lip.id, lip.face), lip.year, false);
    let first = vertices.len();
    // **A corner is closed by the x lip.** Where the turf is cut on two sides
    // that meet at an outside corner, the two lips would leave the
    // sixteenth-square between their ends open, and from under a bank that
    // square is a hole in the brow with the sky in it -- two pixels of it in
    // `a_bank_above_the_eye_shows_no_background_at_any_height_a_jump_reaches`.
    // The lip along an x face reaches over it; the z face's lip does not, so
    // the square is covered once.
    let (low_end, high_end) = (
        if lip.open_ends[0] { -1.0 } else { 0.0 },
        if lip.open_ends[1] { 17.0 } else { 16.0 },
    );
    let (from, to) = shape(low_end, high_end, 15.0, 16.0);
    push_box_moved(at, from, to, 0, None, layers, true, sky, block, lip.tint, inner, vertices, indices);
    // The top: a plain coordinate, for the ground's mark, that the shader
    // replaces by where the corner lies (`WORLD_UV_BIT`). The cells written
    // are nought; nothing reads them.
    #[cfg(test)]
    let as_before = SEAMS_AS_BEFORE.with(std::cell::Cell::get);
    #[cfg(not(test))]
    let as_before = false;
    // Snow is not the meadow, and is not given the meadow's patches.
    let ground = if textures.is_ground(top) { GROUND_UV_BIT } else { 0 };
    for vertex in &mut vertices[first..] {
        if (vertex.light() >> 10) & 7 == 0 {
            vertex.uv = (vertex.uv & LAYER_TOP_MASK) | ground | WORLD_UV_BIT;
            if as_before {
                // The whole picture across the sixteenth, as it was.
                let u = (vertex.position[along] - at[along]).round().clamp(0.0, 1.0);
                let v = ((vertex.position[axis] - at[axis] - out_from / 16.0) * 16.0).round().clamp(0.0, 1.0);
                vertex.uv = (vertex.uv & LAYER_TOP_MASK) | (u as u32) | ((v as u32) << V_SHIFT) | GROUND_UV_BIT;
            }
        }
    }
    // What hangs: moss where the turf grew wet, blades on a meadow, straw on
    // the dry turf, which carries no climate.
    // ...and in autumn, in winter and under snow they are the dry country's
    // few short ones, never moss: the bank's own fringe goes over the same
    // way (`FaceLayers::is_turned_cut`).
    let dead = crate::engine::opt::snowed_turf() && (snowed || lip.year.ground.is_some() || lip.year.litter.is_some());
    let humidity =
        (lip.tint != 0 && !dead).then(|| ((lip.tint - 1) % TINT_LEVELS) as f32 / (TINT_LEVELS - 1) as f32);
    let (strand, most, longest) = match humidity {
        Some(wet) if wet > 0.62 => (textures.layer_for_face(primitive_shared::types::BLOCK_MOSS, 0), 3u32, 4u32),
        Some(_) => (blades, 2, 3),
        None => (blades, 1, 2),
    };
    let hash = cell_hash(lip.world[0], lip.world[1], lip.world[2]).wrapping_mul(lip.face as u32 + 1) ^ 0x5bd1_e995;
    let count = 1 + (hash >> 28) % most;
    let start = hash & 15;
    for k in 0..count {
        // Five texels apart at least, so no two strands are one box.
        let column = ((start + k * 5 + ((hash >> (4 + k * 3)) & 1)) % 16) as f32;
        let length = 1 + (hash >> (12 + k * 4)) % longest;
        let (from, to) = shape(column, column + 1.0, 15.0 - length as f32, 15.0);
        push_box_moved(at, from, to, 0, None, [strand; 6], true, sky, block, lip.tint, inner, vertices, indices);
    }
}

/// **What the year has made of each column of a chunk** (`engine::year`),
/// worked out the first time a face in the column has a picture that turns.
///
/// Lazily, for the climate's reason (see `climate` in `build_mesh`): the
/// facts of a column are a climate sample, a walk down it and a look at the
/// trees round it, and a chunk of bare stone or open sea has no face that
/// would read them.
///
/// **Over the padded box, the ring of columns round the chunk too**, because
/// a crown's cell asks it of the cell beside it: a leaf cube draws its face
/// toward a crown that is planes this month (`bare_crown`) and not toward
/// one that is a cube, and on a seam that cell is the next chunk's. The
/// ring's columns are worked out from the same blocks, the same climate and
/// the same trunks (`ChunkManager::trunks_near` lists the chunks round this
/// one) as the next chunk works out its own, so the two agree about every
/// crown on the seam. Clamped to the chunk, as it was, the cell beside
/// would take its neighbour's tree, and where two trees met on a seam in
/// autumn a face could be drawn twice or not at all.
struct YearColumns {
    key: Option<crate::engine::year::YearKey>,
    picks: [Option<crate::engine::year::Pick>; PADDED_X * PADDED_Z],
}

impl YearColumns {
    fn new(key: Option<crate::engine::year::YearKey>) -> Self {
        Self { key, picks: [None; PADDED_X * PADDED_Z] }
    }

    fn pick(
        &mut self,
        cache: &Neighbourhood,
        world: &primitive_shared::worldgen::WorldGen,
        (origin_x, origin_z): (i32, i32),
        x: i32,
        z: i32,
    ) -> crate::engine::year::Pick {
        use crate::engine::year;
        let Some(key) = self.key else {
            return year::Pick::SUMMER;
        };
        let (x, z) = (x.clamp(-PAD, CHUNK_SIZE_X as i32 - 1 + PAD), z.clamp(-PAD, CHUNK_SIZE_Z as i32 - 1 + PAD));
        let column = ((z + PAD) as usize) * PADDED_X + (x + PAD) as usize;
        if let Some(pick) = self.picks[column] {
            return pick;
        }
        let (gx, gz) = (origin_x + x, origin_z + z);
        // A column of the ring is walked from the sky: this chunk's ceiling
        // is its own, and the next chunk's column may stand over it.
        let inside = (0..CHUNK_SIZE_X as i32).contains(&x) && (0..CHUNK_SIZE_Z as i32).contains(&z);
        let from = if inside { cache.ceiling } else { CHUNK_SIZE_Y as i32 };
        let top = (0..from).rev().find(|&y| cache.block(x, y, z) != BLOCK_AIR).unwrap_or(0);

        // The ground: the first solid thing down the column that is not a
        // crown or a tree's wood -- the height the turf's climate is read at.
        let surface = (0..=top)
            .rev()
            .find(|&y| {
                let id = cache.block(x, y, z);
                primitive_shared::types::is_collidable(id)
                    && !primitive_shared::types::is_leafy(id)
                    && !primitive_shared::wood::is_tree_wood(id)
            })
            .unwrap_or(top);
        let (temperature, _) = world.climate_column(gx, gz);
        let stretch = world.lapse_stretch();
        let facts = year::ColumnFacts {
            surface_temperature: cooled_by_altitude(temperature, surface + 1, stretch),
            top_temperature: cooled_by_altitude(temperature, top + 1, stretch),
            swing: primitive_shared::season::seasonal_swing(world.latitude_degrees(gz)),
            phase: year::column_phase(gx, gz, &cache.trunks),
            patch: year::ground_patch(gx, gz),
            crown: year::crown_over(top + 1, |y| cache.block(x, y, z)),
        };
        let pick = year::pick(key, &facts);
        self.picks[column] = Some(pick);
        pick
    }
}

pub fn build_mesh(
    pos: ChunkPos,
    cache: &Neighbourhood,
    layers: &FaceLayers,
    world: &primitive_shared::worldgen::WorldGen,
    out: &mut MeshBuffers,
) {
    out.clear();
    // Before the empty-chunk return below: an empty chunk's flag is read
    // like any other's.
    out.leaves_solid = cache.is_coarse() || cache.leaves_solid;
    // From the cells this mesh is made of -- after `lod::coarsen`, so a
    // far chunk stops sight where its drawn blocks do. See
    // `engine::sections`.
    out.sections.joins = section_joins(cache);
    // **The corners of every face that does not go through the merge.**
    // A face lit unevenly at its corners -- a crease, a step, the foot
    // of a wall -- is drawn as itself, one quad, and never enters the
    // rectangle list. Its corners are corners all the same, and a merged
    // rectangle beside it has to take a vertex where they land on its
    // edge; the lattice `mark_corners` builds is made from the
    // rectangles alone, so these are collected here and handed in. See
    // the note there for the forty-five holes that were this.
    let mut direct_marks: Vec<u64> =
        vec![0u64; ((CHUNK_SIZE_X + 1) * (CHUNK_SIZE_Y + 1) * (CHUNK_SIZE_Z + 1)).div_ceil(64)];
    let ceiling = cache.ceiling();
    if ceiling == 0 {
        return; // sky chunk: nothing to emit
    }
    // Destructured rather than accessed through `out` so the vertex list
    // and both index lists can be borrowed at once inside the face loop.
    let MeshBuffers {
        vertices,
        indices,
        leaves,
        twigs,
        sprites,
        translucent,
        solid_index_count,
        leaf_end,
        sprite_end,
        twig_from,
        solid_groups,
        up_faces_from,
        down_faces_to,
        top,
        // Written before the destructure, above.
        leaves_solid: _,
        shines,
        by_face,
        mergeable,
        covered,
        sections,
        sort_scratch,
    } = out;
    let textures = layers;

    let origin_x = pos.x * CHUNK_SIZE_X as i32;
    let origin_z = pos.z * CHUNK_SIZE_Z as i32;
    let face_defs = faces();
    // Taken once for the whole chunk rather than per sample: see
    // `cover_table`.
    let cover_table = cover_table();
    // Asked once for the chunk rather than six times per cell: it is one
    // flag on the snapshot, and the face loop is the hottest code here.
    let coarse = cache.is_coarse();
    // A stone's thickness, or the flat quad: both tiers near, the
    // silhouette alone past the default line, and the quad far off or in
    // any chunk `lod::coarsen` rewrote. See `lod::stones_at` for where each
    // line falls and what the middle band was measured to be worth.
    let stone_detail = if coarse {
        crate::engine::lod::StoneDetail::Flat
    } else {
        cache.stone_detail
    };
    // A crown's inside, or only its outside: see `face_visible` and
    // `MeshBuffers::leaves_solid`. A hollow crown is the outside alone and
    // still cut out (`lod::crowns_keep_insides_at`), so it joins the rule
    // here and nowhere else -- `leaves_solid` above is what decides the pass.
    let shell_crowns = coarse || cache.leaves_solid || cache.hollow_crowns;
    // The turf's own blades, never in a coarse chunk: a coarse chunk is
    // a stand-in for ground a long way off, where a blade is not a pixel.
    let blades = !coarse && cache.meadow != crate::engine::meadow::Density::Off;
    // **A plant's own shape -- a fern's fronds, a shrub's cubes, a flower's
    // head -- inside the stones' full-detail line, and the cross past it**
    // (`plant_model`). The same line rather than a fourth one, because it
    // answers the same question -- is this near enough that a detail an eye
    // has to be close to see is worth its triangles -- and a player who
    // pulls the stones in on a weak machine has said what the answer is.
    let plant_shapes = stone_detail == crate::engine::lod::StoneDetail::Full;
    let blade_pictures = crate::engine::meadow::Blades {

        green: textures.extra(crate::engine::texture::EXTRA_TURF_BLADES),
        dry: textures.extra(crate::engine::texture::EXTRA_TURF_BLADES_DRY),
    };
    // The year's picture of each column, asked only of a face whose picture
    // turns (`FaceLayers::turns`). See `engine::year`.
    let mut year_columns = YearColumns::new(cache.year);
    let origin = (origin_x, origin_z);

    // Climate per column of the chunk, sampled on first use and reused
    // by every leaf and blade above it.
    //
    // Lazily rather than up front: four noise samples times 256 columns
    // is real time to spend on a chunk of bare stone, and most chunks
    // are bare stone. NaN is the "not yet" marker -- no real climate can
    // be one, and it costs no second array to say so.
    let mut climate = [[f32::NAN; 2]; CHUNK_SIZE_X * CHUNK_SIZE_Z];
    // ...and what colours the water in each column *of the padded box*:
    // the climate again, and what the ground adds to the rain, which only
    // the water reads (`worldgen::water_climate_of`) and which is a fifth
    // sample. Its own array, not a third slot in the one above: a chunk of
    // leaves would pay for a field nothing green looks at. Lazily, and NaN
    // means the same thing.
    //
    // **The padded box, because a corner of a surface is shared.** A water
    // surface's colour is blended at its corners (`water_pair` below), and a
    // corner on the chunk's edge averages a column the next chunk owns; both
    // chunks must give that column the same colour or the seam is a line
    // drawn on the sea. So the wetness is taken at the column's *lowest*
    // cell of water, which is what the climbing scan always met first and
    // which either chunk can find by looking down the column -- one value a
    // column, because two cells of one pond disagreeing about their colour
    // is the seam this whole palette is written to avoid.
    let mut water_columns = [[f32::NAN; 3]; PADDED_X * PADDED_Z];
    // The cuts of turf that get a lip (`TurfLip`), drawn once every face is.
    let mut lips: Vec<TurfLip> = Vec::new();

    for y in 0..ceiling {
        for z in 0..CHUNK_SIZE_Z as i32 {
            // The padded index of (0, y, z), stepped by one per x rather
            // than recomputed from three coordinates per cell.
            let row = padded_index(PAD as usize, y as usize, (z + PAD) as usize);
            // **A part block standing in water is visited twice**: once as
            // itself, and once as the water it holds (`part_in_water`), which
            // then goes through the cube path like any cell of water. Every
            // model's path ends its cell with a `continue`, so a second
            // visit is what lets the stool and the pond under its seat be
            // drawn by the code that draws each of them, rather than by a
            // copy of the water's thousand lines at the foot of every model.
            let visits = (0..CHUNK_SIZE_X as i32).flat_map(|x| {
                let cell = row + x as usize * STRIDE_X as usize;
                let flooded = part_in_water(cache, cell, y, cache.blocks[cell]);
                std::iter::once((x, false)).chain(flooded.then_some((x, true)))
            });
            for (x, as_water) in visits {
                let cell = row + x as usize * STRIDE_X as usize;

                // A floor's water is drawn at the level it stands at -- its
                // floor and the eighths over it (`held::level`) -- so the
                // surface over a half-dug cell is where the simulation holds
                // it. Water round any other part block is drawn full, and
                // takes its surface from the corners round it, as it was.
                let id = if as_water {
                    let block = cache.blocks[cell];
                    match cache.floor_water(cell, y, block) {
                        Some(held) => primitive_shared::fluid::with_depth(primitive_shared::held::level(block, held)),
                        None => primitive_shared::types::BLOCK_WATER,
                    }
                } else {
                    cache.blocks[cell]
                };
                if id == BLOCK_AIR {
                    continue;
                }
                // The first visit of a cell that also holds water: what is
                // drawn on top of the block (the meadow's blades) is under
                // the water there, and is not drawn.
                let holds_water = !as_water && part_in_water(cache, cell, y, id);
                let cover = cover_table[id as usize];
                let gx = origin_x + x;
                let gz = origin_z + z;

                // **The snow this cell holds without its id saying so**
                // (`drift`): round a thing standing in a field of it, and in
                // the hollow of a lip or a slab under a layer. Drawn before
                // whatever the cell is, which then draws as it always has.
                // Once, by the block: the water's visit is not the cell's.
                if cover != FULL_COVER && !as_water {
                    drift_box(cache, cell, [x, y, z], id, textures, cover_table, vertices, indices);
                }

                // What climate this block grew in, for anything alive.
                // Zero -- "no tint" -- for everything else, which is
                // most of the world.
                let mut sampled_climate = || {
                    let column = z as usize * CHUNK_SIZE_X + x as usize;
                    if climate[column][0].is_nan() {
                        let (temperature, humidity) = world.climate_column(gx, gz);
                        climate[column] = [temperature, humidity];
                    }
                    climate[column]
                };
                // **What colour the water in this cell is**, where the cell
                // is water: the climate a face of it carries in its
                // coordinate word (`WATER_CLIMATE_SHIFT`), not in the tint
                // byte -- the byte has fifteen steps an axis and the water
                // palette wants a colour, which is the whole argument at
                // that constant.
                //
                // Off the climate the leaves overhead already sampled, so
                // colouring an ocean costs no noise: `water_climate_of` is
                // handed the pair rather than taking it.
                //
                // Through the same type the fog reads the code back with,
                // so a vertex and the murk round a swimmer's head cannot
                // disagree about what a code means. `depth` is the face's
                // own cell here; the column under it rides in the same
                // word and the shader puts the two together.
                // The colour of the water a column holds at a height, as
                // (chill, silt). Pure arithmetic once the column's three
                // samples are in, so a corner may ask it of every column it
                // touches.
                let mut water_pair = |lx: i32, ly: i32, lz: i32| -> (f32, f32) {
                    let slot = (lz + PAD) as usize * PADDED_X + (lx + PAD) as usize;
                    if water_columns[slot][0].is_nan() {
                        let (wx, wz) = (origin_x + lx, origin_z + lz);
                        let (temperature, humidity) = world.climate_column(wx, wz);
                        let lowest = (0..CHUNK_SIZE_Y as i32).find(|&wy| is_liquid(cache.block(lx, wy, lz))).unwrap_or(ly);
                        water_columns[slot] = [temperature, humidity, world.ground_wetness(wx, wz, lowest)];
                    }
                    let [temperature, humidity, wetness] = water_columns[slot];
                    primitive_shared::worldgen::water_climate_of(temperature, humidity, wetness, ly, world.lapse_stretch())
                };
                let water_code = if is_liquid(id) {
                    let (chill, silt) = water_pair(x, y, z);
                    crate::engine::water::WaterTint { chill, silt, depth: 1.0 }.code()
                } else {
                    0
                };
                let tint = if is_foliage(id) {
                    let [temperature, humidity] = sampled_climate();
                    pack_tint(cooled_by_altitude(temperature, y, world.lapse_stretch()), humidity)
                } else {
                    // ...or what is on its surface, for the few blocks that
                    // carry that in their variant. See `surface_tint`.
                    surface_tint(id).unwrap_or(0)
                };

                // **The turf's own blades** (`engine::meadow`): on a turf
                // with nothing over it but air, in a chunk inside the
                // player's blade line. Asked of every block, answered by one
                // compare for all but turf -- and the cube is still drawn
                // below, the blades are as well as it, not instead.
                //
                // **Air, and not "air or a plant"**, which it was: the
                // blades grew *inside* every flower, bush and tuft, a green
                // fuzz through the stems of a berry bush and round the foot
                // of a pot's plant -- "трава растёт внутри других растений".
                // A cell with something standing in it has that thing and no
                // lawn. The cells beside a tall plant or a bush grow thinner
                // (`Turf::shaded`), for the shade and the roots it takes.
                if blades && !holds_water && crate::engine::meadow::may_grow_on(id) {
                    let over = cache.block_near(cell, y, 0, 1, 0);
                    if over == BLOCK_AIR {
                        let shaded = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                            .into_iter()
                            .any(|(dx, dz)| crate::engine::meadow::shades_the_turf(cache.block_near(cell, y, dx, 1, dz)));
                        let [temperature, humidity] = sampled_climate();
                        let under = cache.block_near(cell, y, 0, -1, 0);
                        let drop = primitive_shared::types::stand_drop(
                            primitive_shared::types::BLOCK_TALL_GRASS,
                            id,
                            under,
                        );
                        // Which cells round it are the same lawn, for the
                        // clumps that lean over a seam (`meadow::grow`):
                        // turf that grows blades, open to the air, its top
                        // where this one's is. The drop is asked with the
                        // air under it, which is all a turf's own top reads.
                        let mut reach = 0u8;
                        // ...and which sides are a tear in the sod, which the
                        // blades stand back from (`meadow::Turf::torn`).
                        let mut torn = 0u8;
                        #[cfg(test)]
                        let reach_seams = !SEAMS_AS_BEFORE.with(std::cell::Cell::get);
                        #[cfg(not(test))]
                        let reach_seams = true;
                        for (bit, &(dx, dz)) in crate::engine::meadow::REACH.iter().enumerate() {
                            let beside = cache.block_near(cell, y, dx, 0, dz);
                            if bit < 4 && primitive_shared::types::block_kind(beside) == primitive_shared::types::BLOCK_CRACKED_TURF {
                                torn |= 1 << bit;
                            }
                            if reach_seams
                                && crate::engine::meadow::may_grow_on(beside)
                                && cache.block_near(cell, y, dx, 1, dz) == BLOCK_AIR
                                && primitive_shared::types::stand_drop(
                                    primitive_shared::types::BLOCK_TALL_GRASS,
                                    beside,
                                    BLOCK_AIR,
                                ) == drop
                            {
                                reach |= 1 << bit;
                            }
                        }
                        crate::engine::meadow::grow(
                            &crate::engine::meadow::Turf {
                                cell: [gx, y, gz],
                                top: [x as f32, (y + 1) as f32 - drop, z as f32],
                                ground: id,
                                light: cache.light_near(cell, y, 0, 1, 0),
                                tint: pack_tint(cooled_by_altitude(temperature, y + 1, world.lapse_stretch()), humidity),
                                shaded,
                                reach,
                                torn,
                            },
                            cache.meadow,
                            if textures.turns(blade_pictures.green) {
                                let pick = year_columns.pick(cache, world, origin, x, z);
                                crate::engine::meadow::Blades {
                                    green: textures.in_year(blade_pictures.green, pick, false),
                                    dry: textures.in_year(blade_pictures.dry, pick, false),
                                }
                            } else {
                                blade_pictures
                            },
                            vertices,
                            sprites,
                        );
                    }
                }

                // Plants are not cubes. Two quads on the cell's
                // diagonals, no face culling to do (there are no faces
                // to hide) and no ambient occlusion (nothing to occlude
                // against) -- so they leave the cube loop entirely.
                // A stone lying on the ground: one quad, flat, and
                // that is the whole model. Cheapest thing the mesher
                // emits, which is what lets it appear in every biome.
                // **Something standing in the sea is drawn twice: the
                // thing, and then the sea.** Kelp, seagrass, a coral that
                // grows as a sprite, a shell -- all liquid by their rows
                // (`types::BLOCK_KELP`), so every neighbour of one already
                // treats the cell as water: the faces two cells of sea share
                // are culled against it, the surface averages its corners
                // with it, the depth under a face counts it. What the cell
                // itself still owes is the sprite, which goes in the cutout
                // pass as any tuft does, and its own share of the water,
                // which is the cube path below with the plant taken out of
                // the id. Drawing only the sprite left a hole in the sea the
                // shape of every stem; drawing only the water hid the forest.
                // **Drowned wood is the same bargain with a post for a
                // sprite** (`types::BLOCK_DROWNED_BOUGH`): the snag's bark,
                // joined to the dry piece over the surface, and the pool.
                // A hollow log is its four walls -- see `hollow_log_block` --
                // **and the water it holds** (`held`): the cell's own level,
                // drawn by the cube path below as a cell of that much water,
                // with the faces its walls shut left out (`held_open`). The
                // surface is the top face, inside the core where the level is
                // between the floor and the roof and buried in the roof where
                // it is full. The water round a log draws no wall into it
                // (`seen_by_water`), so a log in a pool is one body of water
                // with the pool, with no pane at its ends and no air in its
                // core. Dry, it is the walls and nothing else.
                let mut held_open = primitive_shared::held::ALL_FACES;
                let id = if primitive_shared::hollow::is_hollow_log(id) {
                    let near = [(0, 1, 0), (0, -1, 0), (1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1)]
                        .map(|(dx, dy, dz)| cache.block_near(cell, y, dx, dy, dz));
                    hollow_log_block(
                        [x as f32, y as f32, z as f32],
                        id,
                        near,
                        textures,
                        model_light(cache, cell, y, cover_table),
                        vertices,
                        indices,
                    );
                    let held = cache.held_at(x, y, z);
                    if held == 0 {
                        continue;
                    }
                    held_open = primitive_shared::held::open_faces(id);
                    primitive_shared::fluid::with_depth(held)
                } else if primitive_shared::types::stands_in_water(id) {
                    if primitive_shared::types::is_branch(id) {
                        branch_block(
                            [x as f32, y as f32, z as f32],
                            id,
                            branch_joins(cache, cell, y),
                            textures,
                            cache.light_near(cell, y, 0, 0, 0),
                            vertices,
                            indices,
                        );
                    } else if drawn_as_pebbles(id, stone_detail) {
                        // Pebbles on a stream bed, as on a path.
                        pebble_block(
                            [x as f32, y as f32 - rest_drop(id, cache.block_near(cell, y, 0, -1, 0)), z as f32],
                            cell_hash(gx, y, gz) & 3,
                            true,
                            id,
                            textures,
                            model_light(cache, cell, y, cover_table),
                            vertices,
                            indices,
                        );
                    } else if is_flat(id) {
                        flat_block(
                            [gx, y, gz],
                            [x as f32, y as f32 - rest_drop(id, cache.block_near(cell, y, 0, -1, 0)), z as f32],
                            id,
                            textures.layer_for_face(id, 0),
                            if stone_detail == crate::engine::lod::StoneDetail::Flat { None } else { textures.relief(id) },
                        stone_detail,
                            cache.light_near(cell, y, 0, 0, 0),
                            vertices,
                            sprites,
                        );
                    } else {
                        cross_block(
                            [gx, y, gz],
                            [x as f32, y as f32 - cross_drop(cache, cell, y, id), z as f32],
                            id,
                            textures.layer_for_face(id, 0),
                            cache.light_near(cell, y, 0, 0, 0),
                            tint,
                            vertices,
                            sprites,
                        );
                    }
                    primitive_shared::types::BLOCK_WATER
                } else if trap_in_water(cache, cell, y, id) {
                    // **A fish trap set in water is the same bargain from the
                    // other side**: solid to the rules on purpose (see
                    // `types::BLOCK_FISH_TRAP` -- the flow must not rewrite
                    // it), and wicker to the eye, so the eye has to find
                    // water in it. Drawn as the cube path drew it -- the
                    // cell's own picture on six faces, in the cutout pass,
                    // lit flat -- and then its water through the cube path.
                    // See `trap_in_water` for what the water round it does.
                    let open = (0..6u8).fold(0u8, |open, face| {
                        let n = face_defs[face as usize].neighbor;
                        let beside = cache.block_near(cell, y, n[0], n[1], n[2]);
                        // Buried in a full neighbour, or the second of two
                        // traps' shared face: drawn once, by the lower, as
                        // `face_visible` draws a cutout against its own kind.
                        let hidden = cover_table[beside as usize] == FULL_COVER
                            || (face % 2 == 1
                                && primitive_shared::types::block_kind(beside)
                                    == primitive_shared::types::BLOCK_FISH_TRAP);
                        open | (u8::from(hidden) << face)
                    });
                    let light = cache.light_near(cell, y, 0, 0, 0);
                    push_box_faces(
                        [x as f32, y as f32, z as f32],
                        [0.0; 3],
                        [16.0; 3],
                        0,
                        std::array::from_fn(|face| textures.layer_for_face(id, face)),
                        true,
                        light & 0x0F,
                        (light >> 4) & 0x0F,
                        open,
                        vertices,
                        leaves,
                    );
                    primitive_shared::types::BLOCK_WATER
                } else if crown_in_water(cache, cell, [x, y, z], id) {
                    // **A bush standing in a pond holds the pond**, and it is
                    // the trap's bargain again (`trap_in_water`): a crown is
                    // solid to the rules, so the flow stops at its faces, and
                    // what that drew was a cell of air in the water walled by
                    // the surface of every cell beside it -- a bubble round
                    // the bush, and from above a dry square hole in the pond
                    // with leaves in it. "сделай затопление листвы".
                    //
                    // So the cell draws both: the crown, here, exactly as the
                    // cube path would have drawn it, and then its own share of
                    // the water through the cube path below. The water round
                    // it draws no wall into it (`seen_by_water`) and counts it
                    // as depth (`liquid_depth_below`), so a submerged bush is
                    // inside one body of water rather than beside one.
                    //
                    // **The faces are `face_visible`'s answer and not a rule
                    // of their own.** The trap works out its own hidden mask
                    // because a trap meets a trap and nothing else; a crown
                    // meets the crown above it, the crown of another tree
                    // grown into it, and a picked apple cell -- all of which
                    // `face_visible` already has an answer for, and an answer
                    // written here beside it would be the coplanar pair that
                    // shimmers round every apple the moment the two drift
                    // apart.
                    //
                    // Lit flat, as the trap is: a submerged crown gives up
                    // the smooth corner light the cube path would have given
                    // it, which is a quarter of a shade under water that is
                    // itself tinted by depth.
                    let cover = cover_table[id as usize];
                    let hidden = (0..6u8).fold(0u8, |hidden, face| {
                        let n = face_defs[face as usize].neighbor;
                        let beside = cache.block_near(cell, y, n[0], n[1], n[2]);
                        let cover_there = cover_table[beside as usize];
                        let drawn = face_visible(id, cover, beside, cover_there, face as usize, shell_crowns);
                        hidden | (u8::from(!drawn) << face)
                    });
                    let light = cache.light_near(cell, y, 0, 0, 0);
                    push_box_moved(
                        [x as f32, y as f32, z as f32],
                        [0.0; 3],
                        [16.0; 3],
                        0,
                        None,
                        std::array::from_fn(|face| textures.layer_for_face(id, face)),
                        true,
                        light & 0x0F,
                        (light >> 4) & 0x0F,
                        tint,
                        hidden,
                        vertices,
                        leaves,
                    );
                    primitive_shared::types::BLOCK_WATER
                } else {
                    id
                };

                // **Every model this id could be, asked once per id rather
                // than once per cell.** A cell of stone went through thirty
                // questions below before reaching the cube it always is; see
                // `plain_cube` for what that cost and why the answer can be
                // kept. The two flames between the parts stay unasked-for
                // by it -- they draw *and* fall through to the cube.
                // **A crown in its bare months is two crossed planes of
                // twigs, not a cube** (`year::planes_of`): the bare winter,
                // the thinning end of autumn, the budding spring. Asked
                // before the models because a leaf is a plain cube to them
                // the rest of the year; one compare for everything that is
                // not a broadleaf crown, and a table read for one that is.
                if crate::engine::year::deciduous(id) {
                    if let Some(layer) = planed_crown(&mut year_columns, cache, world, origin, textures, id, x, z) {
                        bare_crown(
                            [gx, y, gz],
                            [x as f32, y as f32, z as f32],
                            layer,
                            cache.light_near(cell, y, 0, 0, 0),
                            tint,
                            vertices,
                            twigs,
                        );
                        continue;
                    }
                }

                let plain = plain_cube::known(id);
                // **Snow on a step lies on its tread and on its riser's top**
                // (`drift::on_the_tread`): one sheet at the floor of this
                // cell was the riser's level only, floating half a block over
                // the tread of every step of a thatched roof, and a layer
                // here stood a block over the tread.
                if primitive_shared::dig::fallen_snow(id).is_some() {
                    let under = cache.block_near(cell, y, 0, -1, 0);
                    if primitive_shared::drift::on_a_step(under) {
                        step_cover(cache, cell, [x, y, z], id, under, textures, cover_table, vertices, indices);
                        continue;
                    }
                }
                if !plain && is_flat(id) {
                    // **On the real top of what it lies on**: a lip on a
                    // slope, a floor dug down (`types::rest_drop`). From the
                    // floor of its own cell the snow on every lip of a
                    // winter hillside hung a quarter of a block over the
                    // grass, with the turf showing through the gap.
                    let rest = [x as f32, y as f32 - rest_drop(id, cache.block_near(cell, y, 0, -1, 0)), z as f32];
                    // A pebble is stones (`pebble_block`) wherever a stone has
                    // a thickness at all, and the flat quad past that line.
                    if drawn_as_pebbles(id, stone_detail) {
                        let turn = cell_hash(gx, y, gz) & 3;
                        pebble_block(rest, turn, true, id, textures, model_light(cache, cell, y, cover_table), vertices, indices);
                        continue;
                    }
                    flat_block(
                        [gx, y, gz],
                        rest,
                        id,
                        textures.layer_for_face(id, 0),
                        if stone_detail == crate::engine::lod::StoneDetail::Flat { None } else { textures.relief(id) },
                        stone_detail,
                        cache.light_near(cell, y, 0, 0, 0),
                        vertices,
                        sprites,
                    );
                    continue;
                }

                // **A fire burns upward, so it is drawn upward.**
                //
                // The stones and the charred wood are the cube this
                // block already was; the flame is two quads crossing on
                // the cell's diagonals, exactly the way a tuft of grass
                // is drawn -- and for the same reason, which is that a
                // flame is a shape with no thickness that has to look
                // like something from every side.
                //
                // It used to be a picture on the *top face* of the cube:
                // fire seen from directly above, on a block four pixels
                // tall, which from standing height is a bright smear on
                // the ground.
                //
                // Emitted before the cube rather than instead of it --
                // both happen, and the flame goes in the sprite pass
                // where the alpha is cut out.
                //
                // **As big as the fire is** (`campfire::Flame`): the server
                // writes how much is left in it onto the block, and a fire
                // just struck or on its last stick is a small flame, one
                // stacked with logs a tall one.
                if let Some(flame) = primitive_shared::campfire::flame_of(id) {
                    flame_block(
                        [gx, y, gz],
                        [x as f32, y as f32, z as f32],
                        flame,
                        textures,
                        cache.light_near(cell, y, 0, 0, 0),
                        vertices,
                        sprites,
                    );
                }

                // **Wood that has caught burns on its top**: the hearth's own
                // two sheets of flame, stood on the block rather than in it,
                // and only where the cell over it is open -- a burning wall
                // under a roof burns against the roof, and a flame drawn
                // into a solid block is a flame nobody could see anyway.
                // Emitted before the cube, which is drawn as ever with the
                // char picture its row names (`wildfire::is_blazing`).
                //
                // **A tuft alight burns in its own cell**
                // (`wildfire::flames_in_its_cell`): the flame stands where
                // the grass was, foot on the ground, and the burnt tuft's
                // cross is drawn through it. Stood on the cell over it like
                // a log's, a grass fire was a sheet of flame floating a
                // block over the meadow.
                //
                // **...each at its own size** (`wildfire::blaze_flame`): a
                // tuft or a twig burns small, a crown as a campfire does,
                // timber tall.
                if let Some(flame) = primitive_shared::wildfire::blaze_flame(id) {
                    if primitive_shared::wildfire::flames_in_its_cell(id) {
                        flame_block(
                            [gx, y, gz],
                            [x as f32, y as f32 - FLAME_FOOT, z as f32],
                            flame,
                            textures,
                            cache.light_near(cell, y, 0, 0, 0),
                            vertices,
                            sprites,
                        );
                    } else if cover_table[cache.block_near(cell, y, 0, 1, 0) as usize] != FULL_COVER {
                        flame_block(
                            [gx, y, gz],
                            [x as f32, y as f32 + 1.0 - FLAME_FOOT, z as f32],
                            flame,
                            textures,
                            cache.light_near(cell, y, 0, 1, 0),
                            vertices,
                            sprites,
                        );
                    }
                }

                if !plain {
                    // **A campfire is a ring of stones with a fire in it**, of
                    // the rock it was built of and holding what its state
                    // says. See `campfire_block`; the flame was stood on it
                    // above.
                    if primitive_shared::campfire::has_ring(id) {
                        campfire_block(
                            [x as f32, y as f32, z as f32],
                            id,
                            textures,
                            model_light(cache, cell, y, cover_table),
                            vertices,
                            indices,
                        );
                        continue;
                    }
                    // **A standing torch is a pole**, drawn as one and instead of
                    // the cube, with its flame on the top cell. See
                    // `standing_torch_block`.
                    if primitive_shared::wildfire::is_standing_torch(id) {
                        standing_torch_block(
                            [x as f32, y as f32, z as f32],
                            id,
                            textures,
                            model_light(cache, cell, y, cover_table),
                            vertices,
                            indices,
                            sprites,
                        );
                        continue;
                    }

                    // **A wild hive is a comb on a trunk**, drawn against the
                    // wall its bits name and not as a cube of its cell. See
                    // `types::hive_side`.
                    //
                    // **Written against the north wall (z 0..9), not the
                    // south one.** It was written at z 7..16, which is the
                    // half *away* from the side the bits name, and a hive
                    // hung on the near side of a trunk was drawn on the far
                    // side of its own cell: half a cell of sky between comb
                    // and bark, from every flank ("улей не прикреплён к
                    // дереву"). `geometry::block_box` collides the same half,
                    // and `a_wild_hive_is_drawn_against_the_bark_it_hangs_on`
                    // holds the two together.
                    //
                    // **...and against the bark, not the cell's wall.** A
                    // tree of the planet's woods is a bough that thins as it
                    // rises (`types::branch_width`: fourteen sixteenths at
                    // the foot, twelve, then ten), and a hive hangs five
                    // cells up, where the trunk is a post narrower than its
                    // cell. Stopped at the wall, the comb hung two or three
                    // sixteenths off the bark with daylight between, lined
                    // up with the thick foot of the tree and with nothing it
                    // touched ("улей как будто прикреплён к первому слою
                    // дерева, остальные игнорируются"). Its back now runs
                    // into the trunk's cell as far as the bark stands back
                    // from the wall. Only the drawing: the collider keeps
                    // the hive's own cell (`geometry::block_box`), and the
                    // sliver between is narrower than anything that moves.
                    if primitive_shared::bees::is_hive(id) {
                        let light = model_light(cache, cell, y, cover_table);
                        let side = primitive_shared::types::hive_side(id);
                        let quarters = turned_from_north(side);
                        let (dx, dz) = side.step();
                        let trunk = cache.block_near(cell, y, dx, 0, dz);
                        let bark = primitive_shared::types::branch_width(trunk)
                            .map_or(0.0, |width| f32::from(16 - width.min(16)) * 0.5);
                        let comb: [u32; 6] = std::array::from_fn(|face| textures.layer_for_face(id, face));
                        // The lip of a hollow and the stub a comb hangs from
                        // wear the tree's own bark, so they read as the tree
                        // and not as more comb. A felled trunk leaves air
                        // there, and air has no picture: the oak's bark then.
                        let wood = if primitive_shared::types::is_air(trunk) {
                            primitive_shared::types::BLOCK_LOG
                        } else {
                            trunk
                        };
                        let bark_layers: [u32; 6] = [textures.layer_for_face(wood, 2); 6];
                        let mut part = |from: [f32; 3], to: [f32; 3], layers: [u32; 6]| {
                            push_box_faces(
                                [x as f32, y as f32, z as f32],
                                from,
                                to,
                                quarters,
                                layers,
                                true,
                                light & 0x0F,
                                (light >> 4) & 0x0F,
                                0,
                                vertices,
                                indices,
                            );
                        };
                        // Every shape is written against the north wall
                        // (z = -bark is the bark) and inside x 2..14,
                        // z ..9, which is the collider's half cell -- and
                        // every shape has a part on the bark's plane, or
                        // it would hang in the air beside its tree. See
                        // `bees::HiveShape` for why there are four.
                        use primitive_shared::bees::HiveShape;
                        match primitive_shared::bees::hive_shape(gx, y, gz) {
                            HiveShape::Comb => {
                                // Wide in the middle, narrower where it
                                // was begun and where it is still growing.
                                part([3.0, 11.0, -bark], [13.0, 16.0, 8.0], comb);
                                part([2.0, 4.0, -bark], [14.0, 11.0, 9.0], comb);
                                part([4.0, 0.0, -bark], [12.0, 4.0, 7.0], comb);
                            }
                            HiveShape::Hanging => {
                                // A stub of bough out of the bark, and the
                                // comb under it clear of the trunk: a gap
                                // of daylight behind is the point of it.
                                part([7.0, 14.0, -bark], [9.0, 16.0, 7.0], bark_layers);
                                part([4.0, 9.0, 2.0], [12.0, 14.0, 8.0], comb);
                                part([5.0, 4.0, 2.5], [11.0, 9.0, 7.5], comb);
                                part([6.5, 1.0, 3.5], [9.5, 4.0, 6.5], comb);
                            }
                            HiveShape::Hollow => {
                                // A lip of bark round a mouth, and the comb
                                // set back in it: four boxes of bark and a
                                // shallow one of comb, rather than a hole,
                                // because the trunk's own cell is drawn by
                                // the trunk and cannot be cut into.
                                part([3.0, 3.0, -bark], [6.0, 13.0, 3.0], bark_layers);
                                part([10.0, 3.0, -bark], [13.0, 13.0, 3.0], bark_layers);
                                part([6.0, 10.0, -bark], [10.0, 13.0, 3.0], bark_layers);
                                part([6.0, 3.0, -bark], [10.0, 6.0, 3.0], bark_layers);
                                part([6.0, 6.0, -bark], [10.0, 10.0, 1.5], comb);
                            }
                            HiveShape::Young => {
                                part([5.0, 7.0, -bark], [11.0, 13.0, 6.0], comb);
                                part([6.0, 4.0, -bark], [10.0, 7.0, 4.5], comb);
                            }
                        }
                        continue;
                    }

                    // **A pit prop is a post**, drawn where it is collided
                    // (`geometry::block_box`, `types::BLOCK_PROP`).
                    // **A window lattice is a panel of slats** across the middle
                    // of its cell (`types::lattice_box`), into the sprites'
                    // range: its picture is mostly holes, and the solid pass
                    // fills a hole with shade rather than letting it through.
                    // **A pot of earth is a pot**: a voxel pot of clay with
                    // its earth inside the rim (`plant_model::pot`), where
                    // it was the cube of its row with the pot's picture on
                    // every face.
                    if primitive_shared::types::block_kind(id) == primitive_shared::types::BLOCK_PLANTER {
                        let light = model_light(cache, cell, y, cover_table);
                        crate::engine::plant_model::pot(
                            [x as f32, y as f32, z as f32],
                            textures.layer_for_face(id, crate::engine::texture::FACE_EAST),
                            textures.layer_for_face(id, crate::engine::texture::FACE_TOP),
                            light,
                            vertices,
                            indices,
                        );
                        continue;
                    }
                    if primitive_shared::types::is_lattice(id) {
                        let light = model_light(cache, cell, y, cover_table);
                        let (min, max) = primitive_shared::types::lattice_box(id);
                        push_box(
                            [x as f32, y as f32, z as f32],
                            min.map(|v| v * 16.0),
                            max.map(|v| v * 16.0),
                            0,
                            textures.layer_for_face(id, 2),
                            true,
                            light & 0x0F,
                            (light >> 4) & 0x0F,
                            vertices,
                            sprites,
                        );
                        continue;
                    }

                    if primitive_shared::types::is_prop(id) {
                        let light = model_light(cache, cell, y, cover_table);
                        // In the bark of the wood it was cut from (`types::carries_wood`):
                        // one picture for every prop was an oak post in a birch
                        // mine.
                        let layer = textures.layer_for_face(
                            primitive_shared::wood::WOODS[primitive_shared::types::furniture_wood(id)].log,
                            2,
                        );
                        // The post is where the collider has it, by the one
                        // function both ask (`types::prop_box`); unturned,
                        // because the box is already where it stands.
                        let (min, max) = primitive_shared::types::prop_box(id);
                        push_box(
                            [x as f32, y as f32, z as f32],
                            min.map(|v| v * 16.0),
                            max.map(|v| v * 16.0),
                            0,
                            layer,
                            true,
                            light & 0x0F,
                            (light >> 4) & 0x0F,
                            vertices,
                            indices,
                        );
                        // ...and the walls laid against it carried up to it,
                        // each in its own picture and its own pass -- a
                        // hurdle's rods are cut out, and drawn in the solid
                        // pass their holes would be the colour behind the
                        // alpha (`types::prop_walls`, where the pen's gaps
                        // are).
                        for (wall, min, max) in
                            primitive_shared::types::prop_walls(id, |dx, dy, dz| cache.block_near(cell, y, dx, dy, dz))
                        {
                            let pictured = primitive_shared::build::drawn_as(wall);
                            push_box_faces(
                                [x as f32, y as f32, z as f32],
                                min.map(|v| v * 16.0),
                                max.map(|v| v * 16.0),
                                0,
                                std::array::from_fn(|face| textures.layer_for_face(pictured, face)),
                                true,
                                light & 0x0F,
                                (light >> 4) & 0x0F,
                                0,
                                vertices,
                                if is_cutout(wall) { &mut *leaves } else { &mut *indices },
                            );
                        }
                        continue;
                    }

                    // **A stake is a pole**, stood up or driven into the wall it
                    // is turned toward. See `stake_block`.
                    if primitive_shared::types::is_stake(id) {
                        stake_block(
                            [x as f32, y as f32, z as f32],
                            id,
                            textures,
                            model_light(cache, cell, y, cover_table),
                            vertices,
                            indices,
                        );
                        continue;
                    }

                    // **A door is its slab of boards**, instead of the cube its
                    // row describes. See `door_block`.
                    if primitive_shared::types::is_door(id) {
                        // Each broad face lit from the room it faces: see
                        // `door_block`. A side that looks into a wall falls back
                        // to the brighter of the neighbours, as the edges do.
                        let edges = model_light(cache, cell, y, cover_table);
                        let facing_room = |toward_back: bool| {
                            let (dx, dz) = door_face_offset(id, toward_back);
                            if cover_table[cache.block_near(cell, y, dx, 0, dz) as usize] == FULL_COVER {
                                edges
                            } else {
                                cache.light_near(cell, y, dx, 0, dz)
                            }
                        };
                        door_block(
                            [x as f32, y as f32, z as f32],
                            id,
                            textures,
                            [edges, facing_room(false), facing_room(true)],
                            vertices,
                            indices,
                        );
                        continue;
                    }

                    // **A step is its two boxes**, instead of the cube its row
                    // describes. See `step_block`.
                    if primitive_shared::types::is_step(id) {
                        step_block(
                            [x as f32, y as f32, z as f32],
                            id,
                            |dx, dy, dz| cache.block_near(cell, y, dx, dy, dz),
                            textures,
                            model_light(cache, cell, y, cover_table),
                            vertices,
                            indices,
                        );
                        continue;
                    }

                    // **A prickly pear is its pads**, instead of the cube its
                    // row describes. See `opuntia_block`.
                    if primitive_shared::types::block_kind(id) == primitive_shared::types::BLOCK_CACTUS {
                        let cactus = |dy: i32| {
                            primitive_shared::types::block_kind(cache.block_near(cell, y, 0, dy, 0))
                                == primitive_shared::types::BLOCK_CACTUS
                        };
                        // A clump on the top of a prickly pear's trunk is
                        // its crown, as big as the trunk says.
                        let crown = primitive_shared::opuntia::crown_size(cache.block_near(cell, y, 0, -1, 0));
                        opuntia_block(
                            [x as f32, y as f32, z as f32],
                            id,
                            (gx, y, gz),
                            (!cactus(-1), cactus(1), crown),
                            textures,
                            model_light(cache, cell, y, cover_table),
                            vertices,
                            indices,
                        );
                        continue;
                    }

                    // **A spike of dripstone is its tiers**, instead of the cube
                    // its row describes. See `dripstone_block`.
                    if primitive_shared::dripstone::in_tiers(id) {
                        dripstone_block(
                            [x as f32, y as f32, z as f32],
                            id,
                            textures,
                            model_light(cache, cell, y, cover_table),
                            vertices,
                            indices,
                        );
                        continue;
                    }

                    // A rack is a frame of poles with a skin in it, which
                    // is not a cube however it is textured. Drawn here and
                    // *instead of* the cube, unlike the flame above it. The hide
                    // frame is never whole, so always `RackColumns::Lone`, and
                    // `rack_block` draws it as the laced frame it is.
                    if primitive_shared::rack::is_rack(id) {
                        let columns = rack_columns(cache, cell, y, id);
                        rack_block(
                            [x as f32, y as f32 - standing_drop_here(cache, cell, y, id), z as f32],
                            id,
                            columns,
                            textures,
                            // Not its own cell's: see `model_light`.
                            model_light(cache, cell, y, cover_table),
                            vertices,
                            indices,
                        );
                        continue;
                    }

                    // **A thing set down is not drawn here at all**: it is an
                    // item model, lying, and the frame draws it with the dropped
                    // stacks (`entities::build_set_down_into`). A cube an eighth
                    // tall under it would be a paving slab under every knife.
                    if primitive_shared::types::is_set_down(id) {
                        continue;
                    }

                    // A pit kiln is pots, fibre and logs stacked in a hole -- see
                    // `pit_kiln_block` -- and drawn instead of the cube, like the
                    // rack. Alight, it wears the hearth's flame, stood on the
                    // logs rather than buried in them.
                    if primitive_shared::pit::is_pit_kiln(id) {
                        pit_kiln_block(
                            [x as f32, y as f32, z as f32],
                            id,
                            cache.pottery_at((gx, y, gz)),
                            textures,
                            model_light(cache, cell, y, cover_table),
                            vertices,
                            indices,
                        );
                        if primitive_shared::types::block_kind(id) == primitive_shared::types::BLOCK_PIT_KILN_LIT {
                            flame_block(
                                [gx, y, gz],
                                [x as f32, y as f32 + PIT_FLAME_RISE, z as f32],
                                primitive_shared::campfire::Flame::Steady,
                                textures,
                                cache.light_near(cell, y, 0, 0, 0),
                                vertices,
                                sprites,
                            );
                        }
                        continue;
                    }


                    // An unlit pile of logs is the logs, lying -- see
                    // `log_pile_block`. Alight it stays the cube of fire its
                    // row describes, and goes down the path below.
                    if primitive_shared::pit::pile_extent(id).is_some() {
                        log_pile_block(
                            [x as f32, y as f32, z as f32],
                            id,
                            textures,
                            model_light(cache, cell, y, cover_table),
                            vertices,
                            indices,
                        );
                        continue;
                    }

                    // A carcass is the animal lying where it fell -- the
                    // animal's own model, rolled on its side and baked into
                    // the chunk -- and not the low cube its table row
                    // collides as. See `animal_model::build_fallen`. The yaw
                    // is hashed from the world cell so that two kills in one
                    // meadow do not lie parallel, and so the same carcass
                    // faces the same way after every remesh.
                    //
                    // **Along the way its block says it lies** (`carcass`), not
                    // at the hash any more: the box it is walked into is the
                    // figure lying along its cell, and the figure has to be
                    // drawn there. See `animal_model::lying_yaw`.
                    if let Some(species) = primitive_shared::animals::Species::of_carcass(id) {
                        let packed = model_light(cache, cell, y, cover_table);
                        let yaw = crate::logic::animal_model::lying_yaw(id, origin_x + x, y, origin_z + z);
                        crate::logic::animal_model::build_fallen(
                            species,
                            glam::Vec3::new(x as f32 + 0.5, y as f32, z as f32 + 0.5),
                            yaw,
                            primitive_shared::animals::butchering_stage(id),
                            textures,
                            (packed & 15, (packed >> 4) & 15),
                            vertices,
                            indices,
                        );
                        continue;
                    }

                    // A dead player is the player, lying down -- the figure
                    // everybody else walks around in, rolled onto its side
                    // and baked into the chunk exactly as a carcass is (see
                    // `player_model::build_fallen`, which argues the whole of
                    // it). Same yaw hash as a carcass, for the same three
                    // reasons: two bodies in one clearing do not lie
                    // parallel, a body faces the same way after every remesh,
                    // and the mining cracks land on it rather than beside it.
                    //
                    // **Only the bones are baked now.** A body wears the player's
                    // own skin and clothes, which the terrain vertex cannot reach,
                    // and is drawn with the other figures
                    // (`player_model::append_lying`); `build_fallen` emits nothing
                    // for one, and the cell keeps its floor (`drawn_as_model`).
                    if let Some(stage) = crate::logic::player_model::Dead::of(id) {
                        let packed = model_light(cache, cell, y, cover_table);
                        let yaw =
                            crate::logic::animal_model::carcass_yaw(origin_x + x, y, origin_z + z);
                        crate::logic::player_model::build_fallen(
                            stage,
                            // On the lip it lies on, where it is aimed at
                            // (`types::rests_on_its_ground`).
                            glam::Vec3::new(x as f32 + 0.5, y as f32 - standing_drop_here(cache, cell, y, id), z as f32 + 0.5),
                            yaw,
                            textures,
                            (packed & 15, (packed >> 4) & 15),
                            vertices,
                            indices,
                        );
                        continue;
                    }

                    // A jug is a vessel, not a cube of clay: see `jug_block`.
                    if primitive_shared::types::block_kind(id)
                        == primitive_shared::types::BLOCK_JUG
                    {
                        jug_block(
                            [x as f32, y as f32 - standing_drop_here(cache, cell, y, id), z as f32],
                            id,
                            textures,
                            model_light(cache, cell, y, cover_table),
                            vertices,
                            indices,
                        );
                        continue;
                    }

                    // **A palm's crown is fronds and fruit, not cubes of leaf.**
                    // What each cell is -- the heart, a length of a frond, a bunch
                    // of coconuts -- is read off the cells round it: see
                    // `CrownPart`.
                    if matches!(
                        primitive_shared::types::block_kind(id),
                        primitive_shared::types::BLOCK_PALM_FRONDS | primitive_shared::types::BLOCK_PALM_COCONUTS
                    ) {
                        let near = |dx: i32, dy: i32, dz: i32| cache.block_near(cell, y, dx, dy, dz);
                        palm_crown_block(
                            [gx, y, gz],
                            [x as f32, y as f32, z as f32],
                            id,
                            (crown_part(near), near),
                            textures,
                            (cache.light_near(cell, y, 0, 0, 0), model_light(cache, cell, y, cover_table)),
                            tint,
                            vertices,
                            indices,
                            sprites,
                        );
                        continue;
                    }
                    // A piece of an experimental tree is a post of bark joined
                    // to the pieces beside it: see `branch_block` and
                    // `branch_joins`. A palm is one leaning curve rather than
                    // posts with arms: see `palm::PalmCourse`. Asked before the
                    // branch path below, which would draw the palm's steps as
                    // right angles.
                    if primitive_shared::types::block_kind(id) == primitive_shared::types::BLOCK_PALM_TRUNK {
                        palm_trunk_block(
                            [x as f32, y as f32, z as f32],
                            id,
                            |dx, dy, dz| cache.block_near(cell, y, dx, dy, dz),
                            textures,
                            cache.light_near(cell, y, 0, 0, 0),
                            vertices,
                            indices,
                        );
                        continue;
                    }
                    if primitive_shared::types::is_branch(id) {
                        let joins = branch_joins(cache, cell, y);
                        branch_block(
                            [x as f32, y as f32, z as f32],
                            id,
                            joins,
                            textures,
                            cache.light_near(cell, y, 0, 0, 0),
                            vertices,
                            indices,
                        );
                        continue;
                    }

                    // A barrel is staves round water, not a cube of wood:
                    // see `barrel_block`.
                    if primitive_shared::types::is_barrel(id) {
                        barrel_block(
                            [x as f32, y as f32 - standing_drop_here(cache, cell, y, id), z as f32],
                            id,
                            textures,
                            model_light(cache, cell, y, cover_table),
                            vertices,
                            indices,
                        );
                        continue;
                    }

                    // **A torch on a wall leans out of it**, its fire on its
                    // head: see `wall_torch_block`.
                    if primitive_shared::types::is_wall_torch(id) {
                        wall_torch_block(
                            [x as f32, y as f32, z as f32],
                            id,
                            textures,
                            model_light(cache, cell, y, cover_table),
                            vertices,
                            indices,
                            sprites,
                        );
                        continue;
                    }

                    // A bracket fungus is a shelf on the side of the cell,
                    // ...and a blaze is a board against the bark, which
                    // hangs off a trunk exactly as a bracket does.
                    if primitive_shared::types::block_kind(id) == primitive_shared::types::BLOCK_BLAZE {
                        blaze_block(
                            [x as f32, y as f32, z as f32],
                            id,
                            textures,
                            model_light(cache, cell, y, cover_table),
                            vertices,
                            indices,
                        );
                        continue;
                    }

                    // not a cross standing in it: see `bracket_block`.
                    if primitive_shared::types::block_kind(id)
                        == primitive_shared::types::BLOCK_BRACKET_FUNGUS
                    {
                        bracket_block(
                            [x as f32, y as f32, z as f32],
                            id,
                            textures,
                            model_light(cache, cell, y, cover_table),
                            vertices,
                            indices,
                        );
                        continue;
                    }

                    // A cairn is three stones stacked: see `cairn_block`.

                    if primitive_shared::types::block_kind(id) == primitive_shared::types::BLOCK_CAIRN {

                        cairn_block(

                            [x as f32, y as f32, z as f32],

                            id,

                            textures,

                            model_light(cache, cell, y, cover_table),

                            vertices,

                            indices,

                        );

                        continue;

                    }


                    // ...and an ostrich's scrape, sand and eggs: see
                    // `ostrich_nest_block`.
                    if primitive_shared::types::block_kind(id) == primitive_shared::types::BLOCK_OSTRICH_NEST {
                        ostrich_nest_block(
                            [x as f32, y as f32, z as f32],
                            id,
                            textures,
                            model_light(cache, cell, y, cover_table),
                            vertices,
                            indices,
                        );
                        continue;
                    }
                    // ...and a mortar's bowl: see `mortar_block`. What is in
                    // it and its pestle are the frame's (`mortar_moving`).
                    if primitive_shared::mortar::is_mortar(id) {
                        mortar_block(
                            [x as f32, y as f32, z as f32],
                            id,
                            textures,
                            model_light(cache, cell, y, cover_table),
                            vertices,
                            indices,
                        );
                        continue;
                    }
                    // ...and a churn's tub: see `churn_block`. Its dasher and
                    // what is in it are the frame's (`churn_moving`).
                    if primitive_shared::churn::is_churn(id) {
                        churn_block(
                            [x as f32, y as f32, z as f32],
                            id,
                            textures,
                            model_light(cache, cell, y, cover_table),
                            vertices,
                            indices,
                        );
                        continue;
                    }
                    // ...and a spit's forked sticks (`spit_block`): the pole
                    // and its roast are the frame's (`spit_moving`).
                    if primitive_shared::spit::is_spit(id) {
                        spit_block([x as f32, y as f32, z as f32], textures, model_light(cache, cell, y, cover_table), vertices, indices);
                        continue;
                    }
                    // ...and a cache's bundle or pot standing in its hole:
                    // see `cache_block`.
                    if primitive_shared::cache::is_holder(id) {
                        cache_block(
                            [x as f32, y as f32, z as f32],
                            id,
                            textures,
                            model_light(cache, cell, y, cover_table),
                            vertices,
                            indices,
                        );
                        continue;
                    }
                    // A nest is a bowl of twigs with eggs in it, and both
                    // halves are model rather than tile: see `nest_block`.
                    if matches!(
                        primitive_shared::types::block_kind(id),
                        primitive_shared::types::BLOCK_NEST
                            | primitive_shared::types::BLOCK_NEST_EGGS
                    ) {
                        nest_block(
                            [x as f32, y as f32, z as f32],
                            id,
                            textures,
                            model_light(cache, cell, y, cover_table),
                            vertices,
                            indices,
                        );
                        continue;
                    }

                    // ...and a skeleton is what is left of a carcass nobody
                    // came back for: not the animal's model in bone but its
                    // bones, built from that model's proportions (see
                    // `animal_model::skeleton_parts`). The carcass's own yaw
                    // (`lying_yaw`: the lie it kept through the rot, or the
                    // old hash for a skeleton from before), so the skull lies
                    // at the end the head did rather than the whole thing
                    // turning as it rots.
                    if let Some(species) = primitive_shared::types::species_in_bones(id) {
                        let packed = model_light(cache, cell, y, cover_table);
                        let yaw = crate::logic::animal_model::lying_yaw(id, origin_x + x, y, origin_z + z);
                        crate::logic::animal_model::build_bones(
                            species,
                            glam::Vec3::new(x as f32 + 0.5, y as f32, z as f32 + 0.5),
                            yaw,
                            textures,
                            (packed & 15, (packed >> 4) & 15),
                            vertices,
                            indices,
                        );
                        continue;
                    }

                    // **A Rust mod's block with a model** (`rustmod::BlockLook`):
                    // its boxes, its one picture on every face. Asked by the id
                    // alone and ending in `continue`, as every model here must
                    // (`plain_cube`); a kind under the mods' range is one compare.
                    if let Some(boxes) = mod_model(id) {
                        let light = model_light(cache, cell, y, cover_table);
                        let (sky, block_light) = (light & 0x0F, (light >> 4) & 0x0F);
                        let layer = textures.layer_for_face(id, 0);
                        for (from, to) in boxes {
                            push_box([x as f32, y as f32, z as f32], *from, *to, 0, layer, true, sky, block_light, vertices, indices);
                        }
                        continue;
                    }

                    // Furniture is boxes -- boards, poles, straw, a blanket --
                    // and not the part-height cube its row collides as: see
                    // `furniture_block`. The other half of a bed is looked for
                    // here because only here are the neighbours in reach, and
                    // the seam between the two is only left open where it is.
                    if is_furniture(id) {
                        let partnered = primitive_shared::types::bed_partner((gx, y, gz), id)
                            .is_some_and(|(other, expected)| {
                                cache.block_near(cell, y, other.0 - gx, 0, other.2 - gz) == expected
                            });
                        // **A chest somebody has open leaves its lid out**: the
                        // frame is swinging that lid this very frame
                        // (`chest_lid_block`), and a lid drawn here as well would
                        // be a second one lying shut through it.
                        let hinged = if cache.lid_swings_at((gx, y, gz)) {
                            Hinged::Bodied
                        } else {
                            Hinged::Whole
                        };
                        furniture_block_hinged(
                            [x as f32, y as f32 - standing_drop_here(cache, cell, y, id), z as f32],
                            id,
                            partnered,
                            hinged,
                            textures,
                            model_light(cache, cell, y, cover_table),
                            vertices,
                            indices,
                        );
                        continue;
                    }

                    if is_cross(id) {
                        // **Under the snow, and not drawn** (`drift::buried`):
                        // a tuft no taller than the snow round it. Drawn, its
                        // tips came through the drift's top as dark specks
                        // in a white field; a taller one is drawn whole and
                        // sticks out of the drift by what is above it.
                        if primitive_shared::drift::buried(id, [gx, y, gz], |dx, dy, dz| cache.block(x + dx, y + dy, z + dz)) {
                            continue;
                        }
                        // **On the real top of what it grows on**
                        // (`types::stand_drop`): a flower on a turf lip was
                        // drawn from its own cell's floor, a quarter of a
                        // block over the grass. The light is still its own
                        // cell's, which is the air the plant stands in, and
                        // the shadow pass draws these same vertices.
                        let at = [x as f32, y as f32 - cross_drop(cache, cell, y, id), z as f32];
                        // The year's picture of the plant (`engine::year`):
                        // asked of the column only when one of its pictures
                        // turns, which a stake's or a fire's do not.
                        let summer = textures.layer_for_face(id, cross_face_in(id, cache.season));
                        let pick = if textures.turns(summer)
                            || textures.turns(textures.layer_for_face(id, crate::engine::texture::FACE_EAST))
                        {
                            year_columns.pick(cache, world, origin, x, z)
                        } else {
                            crate::engine::year::Pick::SUMMER
                        };
                        if plant_shapes
                            && shaped_plant(cache, cell, [gx, y, gz], at, id, textures, tint, pick, vertices, sprites)
                        {
                            continue;
                        }
                        cross_block(
                            [gx, y, gz],
                            at,
                            id,
                            textures.in_year(summer, pick, false),
                            cache.light_near(cell, y, 0, 0, 0),
                            tint,
                            vertices,
                            sprites,
                        );
                        continue;
                    }
                    // Through every model above without one taking the cell:
                    // nothing there will take this id either. See `plain_cube`.
                    plain_cube::learn(id);
                }

                // Everything about this block that does not depend on
                // which of its faces is being drawn, worked out once.
                //
                // All three used to be inside the face loop, which is to
                // say six times per block over the whole chunk, for
                // answers that are a function of the id alone. Cheap
                // each -- but the face loop is the hottest code in the
                // client and there is nothing else in it that is not
                // per-face.
                //
                // **How tall this block is drawn**, as a fraction of its
                // cell. Two reasons for it to be less than one, and they
                // never apply at once:
                //
                // *Liquids* render slightly below a full block, so the
                // surface reads as a surface. With a full-height cube, a
                // one-block-deep pool -- which is most of any shoreline
                // -- looks exactly like solid ground at foot level, and
                // standing in it looks like standing *on* it.
                //
                // *Loose material* is drawn at exactly the depth it is,
                // which is the whole point of layers: what you see is
                // what you walk on, because both come from
                // `block_height`.
                //
                // **And a liquid with a liquid under it hangs below its
                // own floor**, by exactly the drop, so that a column of
                // water is one unbroken box from the bed to the surface.
                // Something has to close that seam or a deep lake shows
                // one across every layer of it; the other way round --
                // the *lower* cell reaching up to the top of its cell --
                // is what this used to do, and it is the bug a player
                // photographed. See `fluid::underhang`, which carries
                // the whole argument.
                // What is left of a block a digger has been working at, or
                // `None` for the whole block every other cell is. Read once
                // per block: the face loop below is the hottest code in the
                // client and this is a bit test for all but a handful of
                // cells in a world.
                // ...or of a wall built part of the way up (`build`), which
                // is the same box the other way up and is drawn the same way.
                let bite = primitive_shared::dig::part_box(id);
                // **A stage wears the picture of what it looks like**: three
                // courses in mortar are brickwork, a wet lift of cob is mud
                // (`build::drawn_as`). The id itself for everything else.
                let pictured = primitive_shared::build::drawn_as(id);
                let above = cache.block_near(cell, y, 0, 1, 0);
                // A trap standing in the water is water to the water round
                // it (`seen_by_water`), so a column through one is still one
                // box.
                let above = if is_liquid(id) { seen_by_water(cache, cell, [x, y, z], [0, 1, 0], above) } else { above };
                // Only water asks, and this is the hottest loop there is:
                // a dry block does not pay a read for it.
                let below = if is_liquid(id) {
                    seen_by_water(cache, cell, [x, y, z], [0, -1, 0], cache.block_near(cell, y, 0, -1, 0))
                } else {
                    BLOCK_AIR
                };
                let (bottom, top) = if is_liquid(id) {
                    (
                        -primitive_shared::fluid::underhang(id, below),
                        // A slice of a column reaches the cell above's
                        // underhang whatever its own depth, and so does
                        // a cell with air under it, which is falling; a
                        // surface is drawn at its depth. See
                        // `fluid::drawn_top`.
                        primitive_shared::fluid::drawn_top(id, above, below),
                    )
                } else if let Some((min, max)) = bite {
                    // **A block being quarried is the box of what is left
                    // of it** (`dig::bite_box`), and the box is the one
                    // `geometry::block_box` hands the collider -- which is
                    // the whole of "a partial block is drawn where it is
                    // collided". A bite out of the underside is the one
                    // shape here whose floor is not the cell's floor.
                    (min[1], max[1])
                } else {
                    (0.0, block_height(id))
                };

                // **A spill is a slope, not a staircase.** Every cell of
                // water is drawn at its own depth (`fluid::surface_height`),
                // and two cells a few eighths apart would meet in a step
                // with a wall down it -- the picture that once made every
                // depth draw at one height. So a surface cell's four top
                // corners are each the average of the surface heights of
                // the liquid cells around that corner, at this level.
                // Both cells either side of a shared corner average the
                // same four cells, so they meet exactly and no wall is
                // needed: between two cells of water no face is drawn at
                // all (see `face_visible`), and the mesh is still
                // watertight. A corner with air on three sides is the
                // cell's own height, so a lone puddle keeps its edge.
                //
                // Only for a cell with no water above it. A cell inside
                // a column is full, its top is never drawn, and its sides
                // meet the cell above at the plain height -- averaging
                // them would open a sliver against that cell's underhang.
                // A neighbour that *does* have water above counts at its
                // own height rather than the top of its cell for the same
                // reason: the cell above it hangs down to exactly there.
                //
                // Nor for a cell with air under it. That is water falling,
                // drawn whole (`fluid::is_falling`), and sloping its top to
                // the lake it is dropping past would tilt the front of a
                // fall into a wedge -- a plate again, at an angle.
                //
                // **A surface a level up or down is met, not walled.** A
                // stream let into the sea, or a marsh drained into it,
                // arrives at the sea's surface with every cell under it
                // full, and lies one cell *over* the sea until it has
                // levelled out (`logic::water`, which lets a film on a
                // body join it). Each of the two surfaces used to slope
                // only to the water at its own level, so the higher one
                // stood a hand over the lower with a wall round its edge
                // and the lower ran flat in under it -- "лежит отдельным
                // слоем поверх, с искажениями". So a corner also counts a
                // column whose surface is one cell up (this level full, the
                // one over it the surface) or, for a cell that is itself
                // lying on water, one cell down, each at its own height in
                // this cell's frame: both cells at a corner then average
                // the same four surfaces, they meet, and the wall between
                // them is not drawn (`face_visible`'s caller, below).
                //
                // **And the colour is blended at the same corners.** A
                // cell's colour is its column's climate, and two columns of
                // different water -- a marsh's peat beside the sea's blue --
                // met in a line a block wide down the middle of a bay. Each
                // corner now carries the average of the colours of the
                // surfaces it averaged, so the boundary is a gradient across
                // the cells that touch it, and a cell surrounded by its own
                // kind is exactly the colour it was.
                //
                // What it costs, on the sea chunk of
                // `what_the_water_depth_scan_costs` (a debug build on a busy
                // machine, two runs each): 12.9 and 15.1 ms a mesh before,
                // 13.7 and 13.9 after -- inside the noise of the machine.
                let over_water = is_liquid(below);
                let liquid_corners: Option<([f32; 4], [u32; 4])> =
                    if is_liquid(id)
                        && !is_liquid(above)
                        && !primitive_shared::fluid::is_lid(above)
                        && !primitive_shared::fluid::is_falling(id, below)
                    {
                        let mut codes = [0u32; 4];
                        let tops = std::array::from_fn(|k| {
                            let (cx, cz) = ((k / 2) as i32, (k % 2) as i32);
                            let (mut sum, mut count) = (0.0f32, 0.0f32);
                            let (mut chill, mut silt) = (0.0f32, 0.0f32);
                            // The highest pinned column at this corner, if
                            // any: a fall or a column under more water, which
                            // the corner stands at rather than averages
                            // (`neighbour_surface`). Every cell round the
                            // corner sees the same four, so they all stand at
                            // the same pin and the surface stays one sheet.
                            let mut pinned: Option<f32> = None;
                            for dx in cx - 1..=cx {
                                for dz in cz - 1..=cz {
                                    // **Not across a joint of two walls**
                                    // (`walled_off_diagonally`): water the
                                    // other side of two blocks meeting at an
                                    // edge is another body, and averaged in
                                    // it pulled this corner up to a pool the
                                    // flow can never reach from here.
                                    if walled_off_diagonally(cache, cell, y, dx, dz) {
                                        continue;
                                    }
                                    let Some((height, dy, pin)) = neighbour_surface(cache, cell, y, dx, dz, over_water) else {
                                        continue;
                                    };
                                    if pin {
                                        pinned = Some(pinned.map_or(height, |p: f32| p.max(height)));
                                    }
                                    sum += height;
                                    count += 1.0;
                                    let (c, t) = water_pair(x + dx, y + dy, z + dz);
                                    chill += c;
                                    silt += t;
                                }
                            }
                            // **A part block's water counts no corner of its
                            // own** (`part_in_water`) -- unless it is a floor
                            // the layer was told about, which counts as the
                            // water it holds (`neighbour_surface`), in this
                            // chunk and in the ring round it alike
                            // (`set_held_around`): the cells of water round
                            // it decide its surface, so it meets each of them
                            // in the corners they average without it -- and a
                            // part block is never counted by them, since what
                            // it holds depends on cells past the edge of what
                            // the far one can read. Where no water touches the
                            // corner at all it stands at its own height: 0/0
                            // was NaN, and the GPU drops every triangle that
                            // touches one (the sunk bush's hole).
                            if count == 0.0 {
                                let (c, t) = water_pair(x, y, z);
                                (sum, count, chill, silt) = (primitive_shared::fluid::surface_height(id), 1.0, c, t);
                            }
                            codes[k] = crate::engine::water::WaterTint { chill: chill / count, silt: silt / count, depth: 1.0 }
                                .code();
                            // Never under the average: a stream lying on
                            // the sea counts a cell higher than any pin.
                            let mean = sum / count;
                            pinned.map_or(mean, |pin| pin.max(mean))
                        });
                        Some((tops, codes))
                    } else {
                        None
                    };
                let liquid_codes = liquid_corners.map(|(_, codes)| codes);
                let liquid_corners = liquid_corners.map(|(tops, _)| tops);

                let translucent_flag = if is_translucent(id) { TRANSLUCENT_BIT } else { 0 };
                // **How much water is under this face**, in cells.
                //
                // The byte a vertex carries is a foliage tint; on a
                // *translucent* face it is not, because water is not
                // foliage. So this is the byte's second reading, and
                // the two cannot meet: the translucent bit says which
                // one is in force.
                //
                // What it is for: the sea used to be a sheet of
                // constant transparency, so ten blocks of water hid its
                // bed exactly as poorly as a puddle. Skylight fell
                // three levels per block of water then (`light_opacity`
                // of water was 2, and a step costs one more; it is two a
                // block now -- see water's row), so a gently
                // shelving sea bed comes out in hard brightness
                // terraces -- and through a 28% window those terraces
                // read as light dots and short horizontal dashes
                // scattered over dark blue, thicker toward the horizon
                // where perspective packs more of them into a pixel,
                // and twinkling whenever the camera turns. A player
                // photographed exactly that and called it white noise.
                // See `WATER_DEPTH_FADE` in shader.wgsl for what the
                // number is used for.
                // Worked out at the first face that needs it rather
                // than up here for every liquid cell -- and, since the
                // fade belongs to the surface alone (see the emission
                // below), the only face that ever needs it is the top
                // one.
                //
                // **Measured**, on the worst chunk there is for it:
                // sixteen blocks of ocean in every column, four
                // thousand water cells of which two hundred and
                // fifty-six draw anything -- all the rest are enclosed
                // by more water and emit no face at all. Minimum of
                // four hundred meshes: 0.365 ms with no counting,
                // 0.555 ms counting for every liquid cell, 0.407 ms
                // counting only for the cells that draw. So the feature
                // costs a ninth of a chunk that is nothing but sea, and
                // nothing whatever for a chunk with no water in it. See
                // `what_the_water_depth_scan_costs`.
                let mut water_depth: Option<u32> = None;
                // **Leaves are lit flat, and only leaves.**
                //
                // Smooth lighting and ambient occlusion are what make a
                // *wall* read as a wall: they cost eighteen samples per
                // face, and they earn it on flat surfaces with corners
                // in them. A canopy has neither. It is the densest
                // geometry in the world -- a tree is a few hundred faces
                // where a cliff is a dozen -- and every one of those
                // faces was paying for corner darkening that lands on a
                // surface made of holes, where it reads as noise if it
                // reads at all.
                //
                // So a leaf face takes the light of the cell in front of
                // it and no occlusion, which is one sample instead of
                // eighteen. Foliage is the one place where the flat
                // version also looks *better*: a canopy shaded corner by
                // corner has a visible lattice in it.
                // **A coarse chunk is lit flat, and this is what makes
                // the whole detail level worth having.**
                //
                // Smooth lighting and ambient occlusion are computed per
                // *cell*, and the greedy merge will only join faces
                // whose four corners agree exactly (see `Mergeable`). On
                // natural terrain almost every top face has a step
                // somewhere along its edge, so almost every one of them
                // has a corner darker than the other three -- which is
                // why a chunk of meadow merges 256 top faces into about
                // 240 quads rather than into one.
                //
                // Coarsening the blocks alone therefore bought nothing:
                // measured at 7% off the solid pass, because the
                // simplified world was still shaded cell by cell and
                // still could not merge. Lit flat, the same coarse world
                // gives up a third of its triangles, and what is thrown
                // away is a corner gradient across a face four pixels
                // wide at a hundred and sixty blocks, behind the near
                // end of the fog.
                //
                // **A leaf, not anything in the cutout pass.** This asked
                // `is_cutout`, which was the same question while every cube
                // in that pass was a leaf. Ice is in it now -- light passes
                // it, so the table calls it see-through (`types::is_cutout`)
                // -- and it inherited all of the canopy's bargain: lit flat
                // from the cell in front, no corner shade, and two levels
                // taken off for the tree it is not part of. A frozen bay came
                // out a flat grey sheet darker than the snow on its shore, and
                // a torch on the ice lit it in hard squares a block wide. Ice
                // is ground, and is lit as ground.
                let canopy = primitive_shared::types::is_leafy(id);
                let flat_lit = canopy || coarse;
                // Which way this block lies, for the UV turn below. Per
                // block, not per face: it is a function of the id alone.
                let axis = primitive_shared::types::block_axis(id);
                // **Moss, on the north face** (`ground::MOSSY`), and on the top
                // of a stone, which the rain reaches as the north reaches a
                // trunk. Per block the question, per face the answer. Only
                // where the block wears no other surface tint -- a sooted
                // mossy stone is not a thing the world makes.
                let mossy = tint == 0 && primitive_shared::ground::is_mossy(id);
                let moss_on_top = mossy && !primitive_shared::wood::is_log(id);
                // **The short risers of a hillside are green**
                // (`ground::turf_riser`): a side face less than a block of
                // which is open between two treads of one meadow wears the
                // turf's blades instead of its cut. Asked per block
                // first, because `is_turf` is a two-way match and this is the
                // hottest loop in the client -- the four reads below are paid
                // only on turf whose top is showing, which is the surface of
                // a meadow and nothing else.
                let turf_sides = primitive_shared::ground::turf_may_wrap(id, above);
                // **Whether snow lies on this block** -- a drift, a coating,
                // a whole block of it -- for a turf's side to wear the cap
                // (`Turn::Snowed`). Not where the year is switched off: that
                // is the world before the year, for a before-and-after.
                // **A top under snow this cell does not hold in its id**
                // (`drift_box`): the floor under a thing standing in a drift,
                // and a lip's top under the snow in its hollow. Buried, and
                // not drawn -- under the drift's own box it is a face nobody
                // can see, and the turf under a stool was the face the
                // snow's picture was painted on before (`snowed_under`).
                let top_buried = (cover_table[above as usize] != FULL_COVER
                    && above != BLOCK_AIR
                    && primitive_shared::drift::drift_in(above, |dx, dy, dz| cache.block(x + dx, y + 1 + dy, z + dz)) > 0)
                    || ((bite.is_some() || top < 1.0)
                        && primitive_shared::drift::fill_from(id, |dx, dy, dz| cache.block(x + dx, y + dy, z + dz)).is_some());
                // ...and under the snow a cell over it holds without its id
                // saying so: a drift round a plant, the snow in a lip's
                // hollow, the white under a thing in a covered field. On a
                // hillside meadow the risers between its lips were the
                // turf's dark cut in a white slope -- a slot of soil at every
                // step where a plant stood on the brow.
                let snowed_over = year_columns.key.is_some()
                    && (primitive_shared::types::is_snow(above)
                        || top_buried
                        || (above != BLOCK_AIR && snowed_under(cache, cell, [x, y, z], above, cover_table)));

                #[cfg(test)]
                let faces_started = phase_clock::started();
                for (face_index, face) in face_defs.iter().enumerate() {
                    // **A holder's water keeps to its open faces** (`held`):
                    // a face of it its walls shut would be a pane of water in
                    // the plane of the bark. Never the top, which is the
                    // surface and lies inside the cell.
                    if face_index != 0 && held_open & (1 << face_index) == 0 {
                        continue;
                    }
                    // **Moss is a picture, not a wash.** The face wears the
                    // block's own side with moss grown over it
                    // (`texture::mossy`); the tint is what it used to be and
                    // is kept only for a pack whose atlas has no such picture.
                    let moss_here = mossy && (face_index == 5 || (face_index == 0 && moss_on_top));
                    let moss_layer = moss_here.then(|| textures.mossy(id)).flatten();
                    let tint = if moss_here && moss_layer.is_none() { MOSS_TINT } else { tint };
                    let n = face.neighbor;
                    // Once, not twice. The id and its cover come from
                    // the same cell, and looking it up again for the
                    // second of them is a redundant load on the hottest
                    // loop in the client -- six per block, every block.
                    let neighbor_id = cache.block_near(cell, y, n[0], n[1], n[2]);
                    let neighbor_id = if is_liquid(id) {
                        let seen = seen_by_water(cache, cell, [x, y, z], n, neighbor_id);
                        // The water a flooded crown holds, looking at the
                        // crown beside it: see `dry_beside_a_flooded_crown`.
                        if seen != neighbor_id
                            && cubed_crown(cache.blocks[cell])
                            && dry_beside_a_flooded_crown(cache, cell, [x, y, z], n, neighbor_id)
                        {
                            neighbor_id
                        } else {
                            seen
                        }
                    } else {
                        neighbor_id
                    };
                    let neighbor_cover = cover_table[neighbor_id as usize];
                    // **A crown that is planes this month is air to the cube
                    // beside it** (`bare_crown`): it draws no face of its
                    // own, so the face between them is the cube's to draw --
                    // by the leaves' rule it would be drawn once, by the
                    // lower of the two, or not at all in a shell, and the
                    // tree in leaf beside a bare one in autumn, or a fir
                    // grown into a bare oak, would show a hole into itself.
                    let (neighbor_id, neighbor_cover) = if canopy
                        && crate::engine::year::deciduous(neighbor_id)
                        && planed_crown(&mut year_columns, cache, world, origin, textures, neighbor_id, x + n[0], z + n[2]).is_some()
                    {
                        (BLOCK_AIR, cover_table[BLOCK_AIR as usize])
                    } else {
                        (neighbor_id, neighbor_cover)
                    };
                    // **A part-height cube keeps its underside**, and the
                    // reason is the hair it is grown by (see `reach`
                    // below). Grown, a side standing at the brink of a
                    // drop no longer meets the wall under it edge to edge:
                    // it stands a hair in front of it, and a ray from
                    // below, climbing more steeply than the hair is wide,
                    // passes between the two into a cell whose floor this
                    // block culled. The underside is what that ray meets
                    // instead. One quad per hearth and per pack, seen from
                    // nowhere else: from above it is a back face.
                    // ...and a block with a bite out of it is part-height
                    // in the sense this flag means -- a cube that does not
                    // fill its cell -- whichever axis the bite came out of.
                    // Its underside is kept for the same ray that reaches
                    // under a hearth, and its untouched sides are grown by
                    // the same hair.
                    let part_height = (top < 1.0 || bite.is_some()) && !is_liquid(id);
                    // **A face that stands inside its own cell is never
                    // hidden by the cell beside it.** The top of a block
                    // lowered from above, and the face a pick has opened in
                    // a side, are a quarter or more short of the wall the
                    // neighbour is on the other side of: whatever stands
                    // there, there is a slot of the part block's own cell in
                    // front of the face, and a player looks into it.
                    //
                    // `face_visible` cannot know that. It asks how much of
                    // the *wall between the two cells* the neighbour covers,
                    // which is the right question for every face that lies
                    // in that wall -- and a bitten block's cover is nought,
                    // so it took the whole-block answer, "a whole neighbour
                    // hides it". So a stone set over a dug floor culled the
                    // floor's top, and one set against a cut face culled the
                    // cut: "когда рядом с полным стоит срезанный по
                    // горизонтали ... он становится прозрачным с той стороны,
                    // где другой блок" -- the slot looked straight through
                    // the part block, whose far faces are back faces from
                    // there, into whatever lay behind it.
                    //
                    // A layer's top was already kept by its own rule (a
                    // drift's footprint is the whole cell, `face_visible`);
                    // this is the same fact for the shapes whose cover does
                    // not say how tall they are. The one thing that still
                    // hides such a top is a coating lying on it, drawn on
                    // that very top (`types::rest_drop`): the snow on a lip.
                    //
                    // Rejected: a cover per face in the table -- six bytes an
                    // id where the shape is already in hand here, and every
                    // reader of the table would have to learn which face it
                    // was asking about.
                    #[cfg(test)]
                    let parts_as_before = PARTS_CULLED_AS_BEFORE.with(std::cell::Cell::get);
                    #[cfg(not(test))]
                    let parts_as_before = false;
                    let inside_cell = !parts_as_before
                        && !is_liquid(id)
                        && match bite {
                            Some((min, max)) => {
                                let axis = face.normal_axis;
                                if face.neighbor[axis] > 0 { max[axis] < 1.0 } else { min[axis] > 0.0 }
                            }
                            None => face_index == 0 && top < 1.0,
                        }
                        && !(face_index == 0 && primitive_shared::types::hides_the_floor(neighbor_id));
                    // **A drift hides what it is banked against, as far up
                    // as it reaches** (`snow_hides`). A layer of snow stands
                    // from the floor of its cell across the whole of it, so a
                    // side of this block no
                    // taller than the neighbour's top is buried in it, and the
                    // top of a whole block under one is its floor. Their
                    // cover is nought -- a part block is not a wall -- so
                    // `face_visible` drew every one of them, and a field of
                    // snow a few eighths deep was a field of coplanar pairs
                    // between every two drifts, twice the triangles of the
                    // snow anyone could see.
                    if !is_liquid(id) && snow_hides(face_index, top, bite, neighbor_id) {
                        continue;
                    }
                    if face_index == 0 && top_buried {
                        continue;
                    }
                    if !(part_height && face_index == 1)
                        && !inside_cell
                        && !face_visible(id, cover, neighbor_id, neighbor_cover, face_index, shell_crowns)
                    {
                        continue;
                    }
                    // **No wall between a surface and the one a level below
                    // it** that its corners slope down to (`neighbour_surface`):
                    // the lower surface rises to meet this one's edge, so the
                    // side would stand inside that water, drawn through it as
                    // a second surface. Only where this cell lies on water
                    // and the water beside and below it is a surface itself.
                    if liquid_corners.is_some()
                        && over_water
                        && face_index >= 2
                        && !is_liquid(neighbor_id)
                        && neighbour_surface(cache, cell, y, n[0], n[2], true).is_some_and(|(_, dy, _)| dy == -1)
                    {
                        continue;
                    }

                    // A riser of a hillside wears the turf's blades
                    // (`FaceLayers::turf_edge`) and nothing else about the
                    // face changes: it keeps its normal, its light, its
                    // climate tint and its crop, because it is still the
                    // side of a block. The top's own grass on every riser
                    // ran the steps into one tone.
                    //
                    // **Only a riser shorter than a block** (`turf_riser`):
                    // every other open side of turf -- a whole step, a
                    // brow, a pit, a bank -- is the cut, which is the side
                    // picture. A whole step wore the blades too, and a steep
                    // green hill was a stack of block-tall green faces: the
                    // block of grass the game was being taken for.
                    let wrapped = turf_sides
                        && face_index >= 2
                        && primitive_shared::ground::turf_riser(
                            id,
                            above,
                            neighbor_id,
                            cache.block_near(cell, y, n[0], -1, n[2]),
                            top,
                        );
                    let layer = moss_layer.unwrap_or_else(|| {
                        if wrapped {
                            textures.turf_edge(pictured).unwrap_or_else(|| textures.layer_for_face(pictured, 0))
                        } else if face_index == 0 && flares_into(id, above) {
                            textures.layer_for_face(pictured, 2)
                        } else {
                            textures.layer_for_face(pictured, face_index)
                        }
                    });
                    // **The year's picture of the face** (`engine::year`): a
                    // straw meadow, a bare crown, a fir's top under snow --
                    // the snow only on a top with nothing over it.
                    // ...and a side of turf with snow lying on its top wears
                    // the cap of it over its brow (`Turn::Snowed`), whatever
                    // the day: snow on a bank is snow, not a season.
                    let layer = if textures.turns(layer) {
                        let pick = year_columns.pick(cache, world, origin, x, z);
                        if face_index >= 2 && snowed_over && step_in_the_snow(cache, [x, y, z], face_index) {
                            // **A step inside a snowfield is snow**
                            // (`step_in_the_snow`), not a cap over a cut.
                            textures.layer_for_face(primitive_shared::types::BLOCK_SNOW, 2)
                        } else if face_index >= 2 {
                            textures.in_year_snowed(layer, pick, snowed_over)
                        } else {
                            textures.in_year(layer, pick, face_index == 0 && above == BLOCK_AIR)
                        }
                    } else {
                        layer
                    };
                    // **No green square under a thing standing in the snow**
                    // (`snowed_under`): the top under a post, a stool, a
                    // torch or a crop in a white field wears the snow's top.
                    let layer = if face_index == 0 && above != BLOCK_AIR && snowed_under(cache, cell, [x, y, z], above, cover_table) {
                        textures.layer_for_face(primitive_shared::types::BLOCK_SNOW, 0)
                    } else {
                        layer
                    };
                    // A whole block of turf cut open to the air gets its lip
                    // (`TurfLip`), in a fine chunk only.
                    if turf_sides
                        && !wrapped
                        && !coarse
                        && face_index >= 2
                        && top == 1.0
                        && bite.is_none()
                        && moss_layer.is_none()
                        && neighbor_id == BLOCK_AIR
                    {
                        lips.push(TurfLip {
                            at: [x, y, z],
                            world: [gx, y, gz],
                            face: face_index,
                            id: pictured,
                            light: cache.light_near(cell, y, n[0], n[1], n[2]),
                            tint,
                            open_ends: [-1, 1].map(|dz| face_index < 4 && cache.block_near(cell, y, 0, 0, dz) == BLOCK_AIR),
                            year: year_columns.pick(cache, world, origin, x, z),
                            snowed: snowed_over,
                        });
                    }

                    // Light comes from the *air* cell in front of the
                    // face, never from the block itself (which is solid
                    // and therefore dark). It's averaged per vertex below
                    // rather than taken once per face -- see `corner_light`.

                    // The two axes perpendicular to this face; AO samples
                    // move along them from the neighbour cell.
                    let (axis_a, axis_b) = other_axes(face.normal_axis);

                    // The nine cells around the face's neighbour, in the
                    // plane of the face, gathered once.
                    //
                    // Between them the four corners touch exactly these
                    // nine: each corner wants the neighbour cell, the
                    // two beside it and the diagonal. Sampling per
                    // corner re-read the neighbour four times and each
                    // edge cell twice -- twenty-eight lookups where nine
                    // will do, on the hottest loop in the client.
                    //
                    // **The top of a part-height block under a solid one
                    // is lit from its own cell.** That top is *inside* its
                    // cell -- a campfire's stones stand a quarter of the
                    // way up it -- so the air in front of it is the rest
                    // of its own cell, not the cell above. Read from the
                    // cell above, which is what every other face does and
                    // right for them, a block laid over a campfire handed
                    // the fire's top the nought inside that block: "if a
                    // block stands above a campfire it turns black", and
                    // the ring of the hearth went black under it while the
                    // flame beside it burned at full light. Only when the
                    // cell above is solid, because under open air the cell
                    // above is the brighter of the two -- the own cell
                    // pays the block's opacity -- and a drift of snow in
                    // a field must not dim by a step for this.
                    // ...and so is any face inside its cell (`inside_cell`):
                    // the cut a pick opened with a block set against it took
                    // the nought inside that block and was drawn black.
                    let n = if (inside_cell || (part_height && face_index == 0)) && neighbor_cover == FULL_COVER {
                        [0, 0, 0]
                    } else {
                        n
                    };
                    let mut ring_light = [[0u8; 3]; 3];
                    let mut ring_opaque = [[false; 3]; 3];
                    if flat_lit {
                        let raw = cache.light_near(cell, y, n[0], n[1], n[2]);
                        // A canopy is taken down a step so that a tree
                        // reads as a mass rather than as a bright cloud
                        // (see `shaded_canopy`). Distant ground is not:
                        // it is the same ground as the chunk in front of
                        // it, and darkening it would draw the ring where
                        // the detail level changes.
                        let light = if canopy { shaded_canopy(raw) } else { raw };
                        ring_light = [[light; 3]; 3];
                    } else {
                        for (ia, da) in [-1i32, 0, 1].into_iter().enumerate() {
                            for (ib, db) in [-1i32, 0, 1].into_iter().enumerate() {
                                let mut off = n;
                                off[axis_a] += da;
                                off[axis_b] += db;
                                ring_light[ia][ib] =
                                    cache.light_near(cell, y, off[0], off[1], off[2]);
                                // From the cached cover rather than from
                                // `is_opaque` on the id: this is nine reads
                                // per face on the hottest loop there is.
                                ring_opaque[ia][ib] = cover_table[cache
                                    .block_near(cell, y, off[0], off[1], off[2])
                                    as usize]
                                    == FULL_COVER;
                            }
                        }
                    }

                    let mut ao_values = [0u8; 4];

                    // **A part-height block's side wears a strip of its
                    // picture cut to its height**, not the whole picture
                    // squeezed in. The squeeze made the side's texel
                    // density anisotropic -- a campfire's quarter-height
                    // side held all thirty-two rows -- and past a few
                    // paces the squeezed axis dropped into minification,
                    // pushing the whole face onto the filtered path
                    // while the other axis was still magnified. What
                    // that looks like is wide soft smears across the
                    // stones of every fire in the world. It wears the
                    // picture's top rows, as many as it is tall, through
                    // the same fine coordinate the model boxes use (see
                    // `FINE_UV_BIT`) -- exactly as many, where the old crop
                    // could only say a power of two and a bed's six
                    // sixteenths wore eight -- and `texture::resize_to` is
                    // how a strip-shaped picture meets it half way.
                    let side_crop = top < 1.0 && face_index >= 2 && tint == 0 && !is_liquid(id);

                    // A quarter turn per step, from a hash of the cell
                    // and which face of it this is -- so the six faces
                    // of one block disagree with each other as well as
                    // with their neighbours, and the same block comes
                    // out the same way round every time the chunk is
                    // remeshed. See `turned_uv`. Never on a cropped
                    // side: a quarter turn swaps the crop's axes.
                    let turn = if !side_crop
                        && primitive_shared::types::texture_turns(id, face_index)
                    {
                        cell_hash(gx, y, gz) >> (face_index as u32 * 2)
                    } else {
                        0
                    }
                    // ...plus the quarter turn a lying block imposes.
                    // `layer_for_face` already picks the right *image*
                    // for a turned block; this is the other half of the
                    // same rotation, without which a fallen log's bark
                    // ran across the trunk instead of along it. Quarter
                    // turns compose by addition, so the hash turn above
                    // (never set for wood, but the code should not care)
                    // stacks with it instead of being overwritten.
                    + axis_uv_turn(axis, face_index);

                    // **What each corner is lit by, before anything is
                    // emitted.** Whether this face can be merged into a
                    // rectangle at all is a question about all four
                    // corners at once -- they have to agree -- and that
                    // cannot be asked from inside a loop that has
                    // already pushed the first of them. See `Mergeable`.
                    let mut corner_lights = [(0u8, 0u8); 4];
                    for (corner_index, corner) in face.corners.iter().enumerate() {
                        // Which side of the ring this corner sits on:
                        // index 0 is the -1 offset, 2 is +1.
                        let ia = if corner[axis_a] > 0.5 { 2 } else { 0 };
                        let ib = if corner[axis_b] > 0.5 { 2 } else { 0 };

                        let side1 = ring_opaque[ia][1];
                        let side2 = ring_opaque[1][ib];
                        let diagonal = ring_opaque[ia][ib];
                        ao_values[corner_index] = vertex_ao(side1, side2, diagonal);

                        // Smooth lighting: average the four cells that
                        // touch this corner from the outside, skipping
                        // opaque ones (which are dark and would drag the
                        // average down through a wall).
                        corner_lights[corner_index] =
                            corner_light(&ring_light, ia, ib, side1, side2, diagonal);
                    }

                    // Lit flat, and therefore describable by one
                    // rectangle however many cells it covers.
                    let uniform = ao_values.iter().all(|a| *a == ao_values[0])
                        && corner_lights.iter().all(|c| *c == corner_lights[0]);
                    // **A block with a bite out of it is never merged.**
                    // The merge emits whole cells -- a rectangle spans
                    // 0..w of them (`emit_merged`) -- and a quarried block
                    // does not fill its cell on the axis the pick came in
                    // from. `top == 1.0` already keeps a part-height cube
                    // out for exactly this reason, and it is not enough on
                    // its own: a wall dug sideways is full height and
                    // three quarters wide, so it passed that test and came
                    // out drawn as the whole cell it no longer is.
                    if MERGE_COPLANAR_FACES
                        && uniform
                        && top == 1.0
                        && bite.is_none()
                        && !side_crop
                        && turn == 0
                        && translucent_flag == 0
                        && !is_liquid(id)
                    {
                        // Chunk coordinates, like every other number
                        // the mesher emits: `plane`, `u` and `v` are
                        // this cell's place along the face normal and
                        // the two axes a rectangle grows in.
                        let here = [x, y, z];
                        let (sky, block_light) = corner_lights[0];
                        mergeable.push(Mergeable {
                            face: face_index as u8,
                            plane: here[face.normal_axis] as u8,
                            u: here[axis_a] as u8,
                            v: here[axis_b] as u8,
                            key: pack_light(sky, block_light, ao_values[0], face_index as u8)
                                as u64
                                | ((layer as u64) << KEY_LAYER_SHIFT)
                                | ((tint as u64 & 0xFF) << KEY_TINT_SHIFT)
                                | if is_cutout(id) { KEY_CUTOUT } else { 0 }
                                | if is_cutout(id) && shivers(id) { KEY_SHIVERS } else { 0 }
                                | if primitive_shared::types::is_one_sheet(id) {
                                    KEY_UNMOTTLED
                                } else {
                                    0
                                },
                        });
                        continue;
                    }

                    // Drawn as itself: mark its four corners for the
                    // merge's cutting pass. See `direct_marks`. Not a
                    // part-height cube's: its corners are grown off the
                    // lattice (`reach`) and lie on no rectangle's edge.
                    for corner in face.corners.iter().filter(|_| !part_height) {
                        let (cx, cy, cz) = (
                            x as usize + corner[0] as usize,
                            y as usize + corner[1] as usize,
                            z as usize + corner[2] as usize,
                        );
                        let i = (cx * (CHUNK_SIZE_Y + 1) + cy) * (CHUNK_SIZE_Z + 1) + cz;
                        direct_marks[i / 64] |= 1 << (i % 64);
                    }

                    // **A part-height cube is grown past its cell by a
                    // hair, and that hair is the dots on the hearth.** A
                    // campfire is a quarter of a block tall, so the top
                    // corners of its sides sit at y + 0.25 on the line
                    // where it meets the wall beside it -- strictly inside
                    // that wall's vertical edge (a pack, half a block, at
                    // y + 0.5). That is the T-junction the greedy merge
                    // used to make, and the cure for those cannot reach
                    // it: `mark_corners` is a lattice of whole blocks, and
                    // it only ever puts vertices into merged rectangles,
                    // never into the single face of a wall beside a fire.
                    // Where rounding opens the crack, it looks into the
                    // fire's own cell, whose floor the fire culls -- so
                    // what shows is the sky.
                    // See `a_part_height_block_puts_no_corner_inside_
                    // another_faces_edge` for the corners and
                    // `renderer::where_part_height_blocks_let_the_
                    // background_through` for the pixels.
                    //
                    // So the cube stops *meeting* what is beside it and
                    // overlaps it, which is the rule every model box
                    // already lives by (`BITE` in `push_box`, the same
                    // eight-hundredth of a block): its sides stand a hair
                    // outside the cell, its corners leave the lattice
                    // lines, and wherever a crack could open, the cube's
                    // own face is in front of it. The picture stretches
                    // by the same hair, which nothing can see. Only
                    // across -- the top stays at its height and the foot
                    // on its floor; see the underside kept above for the
                    // one gap the growth itself would open.
                    //
                    // Rejected: a vertex at y + 0.25 in every edge the
                    // fire touches. The texture could say it now
                    // (`FINE_UV_BIT`); the light word cannot -- four bits
                    // of light and two of occlusion, so the new vertex
                    // would carry a rounded value and kink the shading of
                    // every wall a fire is built against -- and it would
                    // have to reach single faces and merged rectangles
                    // alike, on both sides of a chunk seam. Furniture needs
                    // none of this: it is drawn as a model now
                    // (`furniture_block`), and a model's boxes already
                    // overlap.
                    //
                    // **An axis a dig has cut into is the cut, exactly.**
                    // The hair is for a face that still stands in the wall
                    // of its cell and could crack against the block beside
                    // it; the face a pick has just opened stands in the
                    // middle of the cell with nothing to crack against,
                    // and growing it would put the rock a hair further out
                    // than the box the player walks into. So an axis the
                    // bite has moved takes the bite's own coordinate and
                    // the other two are grown as a hearth's are.
                    let reach = |axis: usize, c: f32| -> f32 {
                        if let Some((min, max)) = bite {
                            if min[axis] > 0.0 || max[axis] < 1.0 {
                                return if c > 0.5 { max[axis] } else { min[axis] };
                            }
                        }
                        if !part_height {
                            c
                        } else if c > 0.5 {
                            1.0 + BITE * T
                        } else {
                            -BITE * T
                        }
                    };
                    let base = vertices.len() as u32;
                    for (corner_index, corner) in face.corners.iter().enumerate() {
                        let uv = turned_uv(face_uv(face_index, *corner), turn);
                        let ao = ao_values[corner_index];
                        let (sky, block_light) = corner_lights[corner_index];

                        let vertex = Vertex::tinted(
                            [
                                // **Chunk-local, not world.** A vertex
                                // in absolute world coordinates is an
                                // f32 holding a number up to seven
                                // digits long, and its last bit is worth
                                // several centimetres out where players
                                // actually go -- so the mesh itself
                                // quantises and the world visibly
                                // trembles. What crosses to the GPU now
                                // is a number between -1 and 17, and
                                // where the chunk *is* rides along as a
                                // per-draw offset. See
                                // `renderer::ChunkOffset`.
                                x as f32 + reach(0, corner[0]),
                                // Interpolating between the box's
                                // floor and its top keeps the corners
                                // *on* them, so a side face shortens to
                                // meet a lowered top -- or lengthens to
                                // meet a floor hung below the cell --
                                // instead of shearing. `bottom` is
                                // zero for everything but submerged
                                // water.
                                // ...and a water surface's top is the
                                // sloped one for this corner; see
                                // `liquid_corners`.
                                y as f32
                                    + bottom
                                    + corner[1]
                                        * (liquid_corners.map_or(top, |tops| {
                                            tops[(corner[0] as usize) * 2 + corner[2] as usize]
                                        }) - bottom),
                                z as f32 + reach(2, corner[2]),
                            ],
                            uv,
                            layer,
                            pack_light(sky, block_light, ao, face_index as u8)
                                | translucent_flag
                                // A sheet is not mottled -- see
                                // `types::is_one_sheet`.
                                | if primitive_shared::types::is_one_sheet(id) {
                                    0
                                } else {
                                    MOTTLED_BIT
                                },
                            // The byte is a foliage tint or what lies on a
                            // surface. A face of water has neither and
                            // carries its climate in the coordinate word,
                            // where there is room for a colour rather than
                            // for fifteen steps of one (see
                            // `WATER_CLIMATE_SHIFT`).
                            tint,
                        );
                        // **What a face of water carries instead**: where
                        // it is in its picture, what colour the water is,
                        // and how much of it stands under this face.
                        //
                        // **Only the surface carries one**, and the
                        // reason is what the number means:
                        // `liquid_depth_below` counts the water *under*
                        // this cell, which is what a ray crosses when it
                        // goes down through the top of a lake and has
                        // nothing to do with what it crosses through a
                        // *wall*. A waterfall is one cell thick and
                        // stands over a pool, so its sides were handed
                        // the pool's depth -- four and five -- and drawn
                        // at an alpha of 0.95 and 0.97 where a sheet of
                        // falling water is 0.72. Two things came of
                        // that, and a player photographed the second:
                        // the fall stopped being water and became a slab
                        // of blue paint, and the far wall of the column
                        // -- which the blended pass composites over the
                        // near one, because it draws with no back-face
                        // culling and in emission order inside a chunk
                        // -- stopped blending into it and became a
                        // hard-edged patch of somebody else's
                        // transparency hanging in mid-fall.
                        //
                        // A side is one cell of water by definition, and
                        // the shader reads a face with no depth on it as
                        // exactly that: `WATER_ALPHA` and nothing faded,
                        // which is how every vertical face of water was
                        // drawn before the fade existed. See
                        // `WATER_DEPTH_FADE` in shader.wgsl.
                        let cells_under = if translucent_flag != 0 && face_index == 0 {
                            *water_depth
                                .get_or_insert_with(|| liquid_depth_below(cache, x, y, z))
                        } else {
                            0
                        };
                        // `face_uv` puts v 0 at a side's top edge and 1 at
                        // its foot, so scaling v by the height keeps the
                        // top rows and cuts the rest.
                        // **A bite wears a piece of the picture its own size.**
                        // The face of a quarried block is smaller than its
                        // cell along whichever axes the pick has eaten, and
                        // the whole picture squeezed onto it is stone at
                        // four times the density of the wall it is cut into
                        // -- the same fault a leg of hide had (see
                        // `animal_model::material_cut`). The two axes are
                        // the face's own (`UV_SOURCE`), so a side bitten
                        // from the left crops across and a floor bitten
                        // downward crops down.
                        let bite_crop = bite.map(|(min, max)| {
                            let size = [max[0] - min[0], max[1] - min[1], max[2] - min[2]];
                            let [(ua, _), (va, _)] = UV_SOURCE[face_index];
                            [size[ua], size[va]]
                        });
                        // ...and the face the pick opened wears the chip
                        // marks as well (`CHIPPED_BIT`): the others round a
                        // bite were rock a moment ago too, but this is the
                        // one the digger is looking into.
                        // Not on a turf lip (`dig::is_turf_lip`): its top is
                        // the meadow the generator laid on a slope, not a
                        // face anybody opened, and chip marks on it would
                        // draw every rise of every meadow as a quarry. Its
                        // sides take the crop above like any bite, which
                        // keeps the turf side's fringe and the soil under it.
                        //
                        // **Nor on the top of a lowered block of open
                        // ground** -- sand, gravel, bare earth, every rock's
                        // sand and gravel (`FaceLayers::is_ground`): the
                        // generator lays those as lips down every dune and
                        // bank (`worldgen::lips`), and their tops were drawn
                        // as a face a pick had opened. That was "у слоёв
                        // песка отличается текстура от обычного": the chip
                        // marks over the picture, and -- because a chipped
                        // face carries a fine coordinate, which has no room
                        // for `GROUND_UV_BIT` -- none of the ground's own
                        // variation, so every lip of a beach was a tile of
                        // the bare picture in a field of mottled sand. The
                        // top of a bite as wide as its cell is the same
                        // picture either way, so it takes the plain
                        // coordinate and the ground's mark like the block
                        // beside it. A spade's floor dug into sand is the
                        // same id as a lip and is drawn the same, and that
                        // is right too: loose ground shows no chip marks,
                        // which are the pick's in rock.
                        #[cfg(test)]
                        let ground_as_before = GROUND_LIPS_AS_BEFORE.with(std::cell::Cell::get);
                        #[cfg(not(test))]
                        let ground_as_before = false;
                        let open_ground = !ground_as_before
                            && face_index == 0
                            && bite_crop == Some([1.0, 1.0])
                            && textures.is_ground(layer);
                        let cut = bite_crop.is_some()
                            && primitive_shared::dig::cut_face(id) == Some(FACE_OUTWARD[face_index])
                            && !primitive_shared::dig::is_turf_lip(id)
                            // ...nor on a layer of fallen snow
                            // (`dig::is_snow_layer`), which nobody cut.
                            && !primitive_shared::dig::is_snow_layer(id)
                            // **...nor on anything a spade takes**: earth,
                            // sand, gravel, clay, peat (`cache::soft_fill`).
                            // The marks are a pick's in rock, which is what
                            // `CHIPPED_BIT` says and what this skipped only
                            // for the top of open ground -- so the side of
                            // a block of earth dug into wore grooves and
                            // pits: "на блоке земли появились трещины", in
                            // the test world, by the torch hut. Loose ground
                            // shows the spade's cut as its own picture.
                            && (soft_chips_as_before() || !primitive_shared::cache::soft_fill(id))
                            && !open_ground;
                        // **The side of shallow water is cut, not squeezed.**
                        // Water was left out of `side_crop`, so a side two
                        // eighths deep wore the whole picture pressed into
                        // two eighths -- ripples at four times their density
                        // down every shore and spill. Its corners are not
                        // one height (`liquid_corners` slopes a spill), so
                        // the picture is pinned to the world instead: v is
                        // how far below the cell's top this corner is, and a
                        // slope shows the ripples a level surface would, cut
                        // along the slope.
                        let liquid_crop = is_liquid(id) && face_index >= 2 && (top < 1.0 || liquid_corners.is_some());
                        let liquid_v = || {
                            let corner_top = liquid_corners.map_or(top, |tops| tops[(corner[0] as usize) * 2 + corner[2] as usize]);
                            (1.0 - (bottom + corner[1] * (corner_top - bottom))).clamp(0.0, 1.0)
                        };
                        vertices.push(match (bite_crop, side_crop) {
                            // **Water first**, because a face of water
                            // reads the coordinate word its own way
                            // (`WATER_CLIMATE_SHIFT`) and none of the arms
                            // below apply to it: it is never bitten and
                            // `side_crop` leaves it out on purpose. The
                            // cut a shallow or sloped surface makes in its
                            // own side rides in the same word.
                            // The colour of this corner, where the surface
                            // blends it (`liquid_codes`): the top, and the
                            // top edge of a side, so a shore's wall meets
                            // its surface in one colour.
                            _ if translucent_flag != 0 => vertex.liquid(
                                [uv[0], if liquid_crop { liquid_v() } else { uv[1] }],
                                match liquid_codes {
                                    Some(codes) if face_index == 0 || corner[1] > 0.5 => {
                                        codes[(corner[0] as usize) * 2 + corner[2] as usize]
                                    }
                                    _ => water_code,
                                },
                                cells_under,
                            ),
                            (None, false) if liquid_crop => vertex.with_fine_uv([uv[0], liquid_v()]),
                            (Some([du, dv]), _) if cut => vertex.with_fine_uv([uv[0] * du, uv[1] * dv]).chipped(),
                            // **A bite whose face is still the whole cell
                            // wears a plain coordinate** -- the top of a turf
                            // lip, the meadow on every slope -- because it is
                            // the same picture either way and only a plain
                            // one has room for `GROUND_UV_BIT`. Fine, the
                            // tops of half the meadow were not ground.
                            (Some([du, dv]), _) if du == 1.0 && dv == 1.0 => vertex,
                            (Some([du, dv]), _) => vertex.with_fine_uv([uv[0] * du, uv[1] * dv]),
                            (None, true) => vertex.with_fine_uv([uv[0], uv[1] * top]),
                            (None, false) => vertex,
                        });
                    }

                    // **A crown shivers in a wind, and only a crown**
                    // (`shivers`): marked here, where the block is still
                    // known, and not on the whole cut-out range afterwards.
                    if translucent_flag == 0 && is_cutout(id) && shivers(id) {
                        for vertex in &mut vertices[base as usize..] {
                            *vertex = shiver(*vertex);
                        }
                    }

                    // Flip the quad's diagonal when the AO values are
                    // anisotropic. Without this the interpolation across
                    // the two triangles produces the classic diagonal
                    // seam artefact on shaded corners.
                    // Leaves and sprites are both alpha cutouts, and
                    // they are kept apart anyway: a leaf is mostly
                    // solid and a tuft of grass is mostly empty, and
                    // the renderer can afford them different treatment
                    // at distance only if it can tell them apart. See
                    // `renderer::render`.
                    let target = if translucent_flag != 0 {
                        &mut *translucent
                    } else if is_cutout(id) {
                        &mut *leaves
                    } else {
                        // Into its direction's bucket, not the shared
                        // list: see `MeshBuffers::solid_groups`.
                        &mut by_face[face_index]
                    };
                    // ...and when the *light* is: see `corner_brightness`.
                    let bright = |k: usize| corner_brightness(ao_values[k], corner_lights[k]);
                    // **A sloped lid of water folds along its contour.** Its
                    // four corners stand at four heights (`liquid_corners`),
                    // so the diagonal is a crease in the surface, and chosen
                    // by light it was a ridge on one cell and a valley on the
                    // next down the same stream: the running water came out
                    // dented. Along the diagonal whose two ends stand nearer
                    // level, the crease runs across the slope and every cell
                    // of a stream bends the same way, down the flow. A flat
                    // lid has no crease and keeps the light's choice.
                    let lid_fold = liquid_corners.filter(|_| face_index == 0).and_then(|tops| {
                        let h = |k: usize| tops[(face.corners[k][0] as usize) * 2 + face.corners[k][2] as usize];
                        let (along_02, along_13) = ((h(0) - h(2)).abs(), (h(1) - h(3)).abs());
                        ((along_02 - along_13).abs() > 1e-4).then_some(along_02 < along_13)
                    });
                    if lid_fold.unwrap_or_else(|| bright(0) + bright(2) > bright(1) + bright(3)) {
                        target.extend_from_slice(&[
                            base,
                            base + 1,
                            base + 2,
                            base,
                            base + 2,
                            base + 3,
                        ]);
                    } else {
                        // The other diagonal, written so that the
                        // *first* triangle names the base vertex -- a
                        // rotation of a triangle is the same triangle
                        // to the rasteriser, and the flat outputs are
                        // equal on all four corners, so the provoking
                        // vertex does not matter. What it buys is that
                        // every polygon in the index stream announces
                        // where it starts: see `polygon_runs` in the
                        // tests, which take a mesh apart again.
                        target.extend_from_slice(&[
                            base + 3,
                            base,
                            base + 1,
                            base + 1,
                            base + 2,
                            base + 3,
                        ]);
                    }
                }
                #[cfg(test)]
                phase_clock::add(3, faces_started);
            }
        }
    }

    // Everything held back above, covered with as few rectangles as it
    // takes. After the face loop rather than inside it because a
    // rectangle is a fact about a whole plane, and the loop only ever
    // sees one cell of one.
    if MERGE_COPLANAR_FACES {
        // ...and the seam: corners the chunk next door may have put on
        // our boundary. See `Neighbourhood::seam_marks`.
        for (word, seam) in direct_marks.iter_mut().zip(cache.seam_marks()) {
            *word |= seam;
        }
        emit_merged(mergeable, covered, vertices, by_face, leaves, &direct_marks);
    }

    // The lips of the cuts, as models: straight into the solid range, ahead
    // of the groups. See `TurfLip`.
    //
    // **Only with `PRIMITIVE_OPT_TURF_LIPS=1`** (`opt::turf_lips`): "убери
    // пиксельные 3д бортики на блоках". They are still found above, so the
    // switch brings back exactly what was drawn, and a test that is about
    // the lips asks for them on its own thread (`TURF_LIPS`).
    #[cfg(test)]
    let lips_drawn = TURF_LIPS.with(std::cell::Cell::get) && !NO_TURF_LIPS.with(std::cell::Cell::get);
    #[cfg(not(test))]
    let lips_drawn = crate::engine::opt::turf_lips();
    if !lips_drawn {
        lips.clear();
    }
    for lip in &lips {
        push_turf_lip(lip, textures, vertices, indices);
    }

    // The solid range is assembled last, group by group: whatever went
    // straight into `indices` -- racks, models -- and then the six
    // directions. See `MeshBuffers::solid_groups`.
    solid_groups[0] = indices.len() as u32;
    for (face, bucket) in by_face.iter_mut().enumerate() {
        // How high the two vertical groups reach, measured here because
        // this is where their vertices are all in one place. Walked as
        // indices rather than as quads: a quad is four of six indices
        // and telling them apart would mean knowing how each emitter
        // wound its triangles, where a minimum does not care.
        // See `MeshBuffers::up_faces_from`.
        match face {
            0 => {
                for &index in bucket.iter() {
                    *up_faces_from = up_faces_from.min(vertices[index as usize].position[1]);
                    mark_ground(&mut vertices[index as usize], textures, GROUND_UV_BIT);
                }
            }
            1 => {
                for &index in bucket.iter() {
                    *down_faces_to = down_faces_to.max(vertices[index as usize].position[1]);
                }
            }
            _ => {
                for &index in bucket.iter() {
                    mark_ground(&mut vertices[index as usize], textures, CUT_UV_BIT);
                }
            }
        }
        // By section inside the group, lowest first, so a column shown
        // from one height to another is one run of each group and not a
        // draw a section. See `engine::sections`.
        crate::engine::sections::sort_group(
            bucket,
            sort_scratch,
            |index| vertices[index as usize].position[1],
            indices.len() as u32,
            &mut sections.starts[face],
            &mut sections.reach[face],
        );
        indices.extend_from_slice(bucket);
        solid_groups[face + 1] = indices.len() as u32;
    }
    *solid_index_count = indices.len() as u32;
    // The canopy's shiver is already on its corners: see `shivers` for why
    // it is no longer laid over this whole range here.
    indices.extend_from_slice(leaves);
    // ...and the bare crowns' planes after the cubes: see `twig_from`.
    *twig_from = indices.len() as u32;
    indices.extend_from_slice(twigs);
    *leaf_end = indices.len() as u32;
    // **Whether anything here shines**, over the solid range *and* the
    // cut-out one: ice is drawn with the leaves (`types::is_cutout`, its
    // opacity of two), and a flag over the solid range alone missed every
    // frozen lake there is. A vertex a face would do, but a face is four of
    // six indices however its emitter wound it; every index is the question
    // asked without knowing.
    *shines = indices.iter().any(|&index| textures.shines(vertices[index as usize].tex_layer()));

    // The plants in the sprite bucket that wear the climate: see
    // `ROOTED_UV_BIT`. A flower's petals are not tinted and are not moved by
    // it, because the shader weighs the climate by how green a texel is.
    for &index in sprites.iter() {
        let vertex = &mut vertices[index as usize];
        if vertex.tint() != 0 {
            mark_ground(vertex, textures, ROOTED_UV_BIT);
        }
    }
    indices.extend_from_slice(sprites);
    *sprite_end = indices.len() as u32;
    indices.extend_from_slice(translucent);
    // See `MeshBuffers::top`.
    *top = vertices.iter().fold(f32::MIN, |high, vertex| high.max(vertex.position[1]));
}

/// One merged rectangle, before it is turned into four vertices.
///
/// Held rather than emitted straight away because a rectangle cannot be
/// judged alone: which vertices its edges need depends on the
/// rectangles beside it, and those may belong to another material. See
/// `t_points`.
#[derive(Clone, Copy)]
struct PlaneRect {
    u0: u32,
    v0: u32,
    w: u32,
    h: u32,
    key: u64,
    /// Which of the six directions, and which slice along its normal.
    /// Carried so that rectangles from every plane of the chunk can sit
    /// in one list and be checked against each other -- see
    /// `mark_corners` and `t_points`.
    face: u8,
    plane: u32,
}

/// The lattice points strictly inside a rectangle's four edges: where
/// some other quad's corner lands on it. `u` values along the bottom
/// and top edges, `v` values up the left and right, each ascending.
#[derive(Default, Debug)]
struct EdgePoints {
    bottom: Vec<u32>,
    top: Vec<u32>,
    left: Vec<u32>,
    right: Vec<u32>,
}

impl EdgePoints {
    fn clear(&mut self) {
        self.bottom.clear();
        self.top.clear();
        self.left.clear();
        self.right.clear();
    }

    fn len(&self) -> usize {
        self.bottom.len() + self.top.len() + self.left.len() + self.right.len()
    }
}

/// One bit per cell corner of the chunk: seventeen by sixty-five by
/// seventeen, three hundred words.
const LATTICE_X: usize = CHUNK_SIZE_X + 1;
const LATTICE_Y: usize = CHUNK_SIZE_Y + 1;
const LATTICE_Z: usize = CHUNK_SIZE_Z + 1;

fn lattice_index(x: usize, y: usize, z: usize) -> usize {
    (x * LATTICE_Y + y) * LATTICE_Z + z
}

/// Where a rectangle's (u, v) sits in the chunk, given its face.
fn rect_corner_cell(r: &PlaneRect, face_defs: &[Face; 6], u: usize, v: usize) -> (usize, usize, usize) {
    let face = &face_defs[r.face as usize];
    let n = face.normal_axis;
    let (a, b) = other_axes(n);
    let mut p = [0usize; 3];
    p[n] = r.plane as usize + face.corners[0][n] as usize;
    p[a] = u;
    p[b] = v;
    (p[0], p[1], p[2])
}

/// **`PRIMITIVE_NO_TSPLIT=1` leaves the T-junctions in.** Not a setting
/// -- nobody wants specks -- but the only way to measure what closing
/// them costs *from one binary in one session*: two builds benchmarked
/// minutes apart differ by more than the change does.
fn t_junctions_left_open() -> bool {
    static OFF: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *OFF.get_or_init(|| std::env::var("PRIMITIVE_NO_TSPLIT").is_ok())
}

/// Every corner of every quad in the chunk, as one bitset.
///
/// **Found by lookup, not by comparison.** Setting every rectangle's
/// four corners and then walking each rectangle's perimeter is a few
/// thousand bit tests per chunk and no pairwise anything.
///
/// The `extra_corners` are **the corners the rectangle list does not
/// contain.** A face lit unevenly at its corners -- every crease, every
/// step, the foot of every wall -- never enters the list: it is drawn
/// as itself. Its corners are corners all the same, and they are
/// exactly the ones that land on the edges of the long rectangles
/// beside them, because that is where creases are. Built by
/// `build_mesh` as it emits those faces, and folded in here.
///
/// **Three wrong answers came before that one, and the numbers are
/// kept.** The near-field count -- holes in a flat face, thirty frames,
/// one seat -- was 52 with no cutting, 44 cutting within a plane, 45
/// cutting across the whole chunk, and 4 with the merge switched off
/// entirely. So forty holes were the merge's and none of the cutting
/// reached them. The chunk seam was the obvious suspect: marking every
/// boundary cell corner cured it and cost a flat roof forty-six quads;
/// a grid of every fourth cell along the seam changed nothing (45);
/// marking the seam wherever the neighbouring chunk's block or light
/// changed -- read out of the cache -- changed nothing either (45), at
/// the price of the every-cell version. None of them could have worked,
/// because the corners were never on the seam: they were on the faces
/// the list had skipped. With those in, the count fell to eighteen --
/// and eighteen is what the terrain shows *with the merge switched off
/// entirely*, at the same render distance, at the same pixels: ledges
/// and trenches a pixel wide, seen edge-on, which no mesher can close.
/// Against that control the cracks the merge itself makes are 34 with
/// no cutting, 26 to 27 with any cutting that stops at the rectangle
/// list, and 0 with these corners in.
fn mark_corners(rects: &[PlaneRect], lattice: &mut Vec<u64>, face_defs: &[Face; 6], extra_corners: &[u64]) {
    lattice.clear();
    lattice.resize((LATTICE_X * LATTICE_Y * LATTICE_Z).div_ceil(64), 0);
    for r in rects {
        let (u0, v0, u1, v1) = (r.u0 as usize, r.v0 as usize, (r.u0 + r.w) as usize, (r.v0 + r.h) as usize);
        for (u, v) in [(u0, v0), (u1, v0), (u0, v1), (u1, v1)] {
            let (x, y, z) = rect_corner_cell(r, face_defs, u, v);
            let i = lattice_index(x, y, z);
            lattice[i / 64] |= 1 << (i % 64);
        }
    }
    for (word, marks) in lattice.iter_mut().zip(extra_corners) {
        *word |= *marks;
    }
}

/// The corners of other quads that lie strictly inside this rectangle's
/// edges -- its T-junctions -- whichever plane they came from.
///
/// **This is the whole of the white-speck fix**, and the fault it
/// removes is worth stating exactly. A greedy merge makes rectangles of
/// different lengths meet edge to edge: a long one may run from u=0 to
/// u=8 while the two beside it stop and start at u=4. The long
/// rectangle's edge and the short ones' edges lie on the same line, but
/// the point u=4 is a *vertex of one and the interior of an edge of the
/// other* -- a T-junction. The two triangles either side of it are then
/// rasterised from different equations, floating point does not promise
/// they agree to the last bit, and where they disagree a pixel belongs
/// to neither. Behind it is whatever is behind it: the sky, or the
/// block one cell back.
///
/// **Across planes, not within one -- and that was the second lesson.**
/// The first version looked only at the rectangles in the same plane,
/// and photographed looking *down* it was clean. Photographed looking
/// *along* the ground it was not: a long side face of a bank meets the
/// top faces of the blocks in front of it at a right angle, and every
/// one of those top faces puts a corner on the side face's edge. The
/// instrument that found it paints each face direction a flat colour,
/// and the picture was a red pixel -- a top face -- in the middle of a
/// blue wall. So the lattice holds the corners of every quad in the
/// chunk, in world cells, and a rectangle collects every set bit
/// strictly inside any of its edges.
///
/// A rectangle one cell wide has no interior on its short edges and
/// the range is empty, which is why an unmerged face never collects
/// anything.
fn t_points(rect: &PlaneRect, lattice: &[u64], face_defs: &[Face; 6], out: &mut EdgePoints) {
    out.clear();
    if t_junctions_left_open() {
        return;
    }
    let at = |u: usize, v: usize| {
        let (x, y, z) = rect_corner_cell(rect, face_defs, u, v);
        let i = lattice_index(x, y, z);
        lattice[i / 64] & (1 << (i % 64)) != 0
    };
    let (u0, v0) = (rect.u0 as usize, rect.v0 as usize);
    let (u1, v1) = (u0 + rect.w as usize, v0 + rect.h as usize);
    for u in u0 + 1..u1 {
        if at(u, v0) {
            out.bottom.push(u as u32);
        }
        if at(u, v1) {
            out.top.push(u as u32);
        }
    }
    for v in v0 + 1..v1 {
        if at(u0, v) {
            out.left.push(v as u32);
        }
        if at(u1, v) {
            out.right.push(v as u32);
        }
    }
}

/// Triangulates a rectangle whose edges carry extra vertices, into
/// exactly `points + 2` triangles, none of them degenerate.
///
/// **Why not cut the rectangle into smaller rectangles, which is what
/// this used to do.** A cut through a rectangle costs two triangles per
/// piece, and it puts a *new* corner on the far edge -- which is a new
/// T-junction for whatever lies beyond that edge, so the cutting had to
/// be repeated until nothing moved: sixty-four passes, because eight
/// left thirty-six holes where sixty-four left eighteen. Measured on
/// the benchmark seat at a render distance of twenty-four, the cutting
/// added 212 000 triangles to a 538 000-triangle frame and 0.22 ms to a
/// 0.76 ms solid pass -- and a flat-colour run showed the whole
/// fragment shader costs 0.08 ms, so the pass is paying for triangles,
/// not pixels. Inserting the vertex into the edge instead creates no
/// corner anywhere, needs one pass, and a rectangle with `k` points on
/// its boundary is `k + 2` triangles, which is the least any
/// triangulation of `k + 4` vertices can be.
///
/// **The construction, because a fan from a corner does not work.**
/// A fan from corner A puts A, a point on edge AB and B in one
/// triangle, which has no area: the point is still not a vertex of
/// anything drawn and the T-junction is still there. So: the left
/// column (A, its points, D) is fanned from the first point on the
/// bottom edge -- or B when there is none -- which lies off the column's
/// line; the right column (B, its points, C) from the last point on the
/// top edge, or D; and what is left is a strip between the bottom chain
/// and the top chain, two rows on two different lines, zipped together
/// in order of `u`. Every triangle has two vertices on one line and its
/// third on another, so none is flat.
///
/// `corners` are the vertex indices of A, B, C, D -- the (0,0), (w,0),
/// (w,h), (0,h) corners in (u, v) -- and the points follow from
/// `first_point` in the order `t_points` filled them; `ccw` says whether
/// the face's own winding runs counter-clockwise in (u, v), and the
/// output is flipped to match when it does not. Indices come out in
/// (u, v) counter-clockwise order otherwise.
///
/// The first triangle written always names the polygon's lowest vertex
/// index, like every other quad in the mesh: that is how the tests find
/// where one polygon ends and the next begins. See `polygon_runs`.
fn triangulate_edged_rect(points: &EdgePoints, corners: [u32; 4], first_point: u32, ccw: bool, out: &mut Vec<u32>) {
    let start = out.len();
    // Local numbering of the points: bottom, top, left, right, in the
    // order `t_points` filled them.
    let (a, b, c, d) = (corners[0], corners[1], corners[2], corners[3]);
    let bottom = |i: usize| first_point + i as u32;
    let top = |i: usize| first_point + (points.bottom.len() + i) as u32;
    let left = |i: usize| first_point + (points.bottom.len() + points.top.len() + i) as u32;
    let right =
        |i: usize| first_point + (points.bottom.len() + points.top.len() + points.left.len() + i) as u32;

    let mut emit = |p: u32, q: u32, r: u32| {
        if ccw {
            out.extend_from_slice(&[p, q, r]);
        } else {
            out.extend_from_slice(&[p, r, q]);
        }
    };

    // The apex for the left column: off the line u = u0.
    let p_apex = if points.bottom.is_empty() { b } else { bottom(0) };
    // ...and for the right column: off the line u = u1.
    let q_apex = if points.top.is_empty() { d } else { top(points.top.len() - 1) };

    // Left column, bottom to top: A, its points, D.
    let mut prev = a;
    for i in 0..points.left.len() {
        emit(prev, p_apex, left(i));
        prev = left(i);
    }
    emit(prev, p_apex, d);

    // Right column, bottom to top: B, its points, C.
    let mut prev = b;
    for i in 0..points.right.len() {
        emit(prev, right(i), q_apex);
        prev = right(i);
    }
    emit(prev, c, q_apex);

    // The strip between: the bottom chain from the left apex to B and
    // the top chain from D to the right apex, zipped by u.
    let lower_u = |i: usize| -> u32 {
        if i < points.bottom.len() { points.bottom[i] } else { u32::MAX }
    };
    let lower_id = |i: usize| -> u32 { if i < points.bottom.len() { bottom(i) } else { b } };
    let lower_len = points.bottom.len() + 1;
    let upper_u = |j: usize| -> u32 { if j == 0 { 0 } else { points.top[j - 1] } };
    let upper_id = |j: usize| -> u32 { if j == 0 { d } else { top(j - 1) } };
    let upper_len = points.top.len() + 1;
    let (mut i, mut j) = (0usize, 0usize);
    while i + 1 < lower_len || j + 1 < upper_len {
        let take_lower = j + 1 >= upper_len || (i + 1 < lower_len && lower_u(i + 1) <= upper_u(j + 1));
        if take_lower {
            emit(lower_id(i), lower_id(i + 1), upper_id(j));
            i += 1;
        } else {
            emit(lower_id(i), upper_id(j + 1), upper_id(j));
            j += 1;
        }
    }

    // The triangle that names the lowest index goes first. Triangle
    // order is nothing to the rasteriser; see the note above.
    let base = *corners.iter().min().expect("four corners");
    let found = out[start..]
        .chunks_exact(3)
        .position(|tri| tri.contains(&base))
        .expect("a corner is a vertex of some triangle");
    if found != 0 {
        let (head, rest) = out[start..].split_at_mut(3);
        head.swap_with_slice(&mut rest[(found - 1) * 3..found * 3]);
    }
}

/// How many cells a face direction's plane is, along the two axes a
/// rectangle grows in.
///
/// A chunk is sixteen by sixty-four by sixteen, so the plane a face
/// tiles is square for the two vertical directions and a tall strip for
/// the four sideways ones.
#[inline]
fn plane_extent(face_index: usize) -> (usize, usize) {
    let axis_size = |axis: usize| match axis {
        0 => CHUNK_SIZE_X,
        1 => CHUNK_SIZE_Y,
        _ => CHUNK_SIZE_Z,
    };
    let normal_axis = match face_index {
        0 | 1 => 1,
        2 | 3 => 0,
        _ => 2,
    };
    let (axis_a, axis_b) = other_axes(normal_axis);
    (axis_size(axis_a), axis_size(axis_b))
}


/// **Where the mesher's milliseconds go**, for
/// `what_the_mesher_spends_its_time_on`.
///
/// Test builds only: the shipped mesher has no clocks in it, and the
/// `#[cfg(test)]` on every statement below is what guarantees that rather
/// than a promise in a comment. Thread-local because the mesher runs on
/// several worker threads at once and a shared counter would measure the
/// contention instead of the work.
#[cfg(test)]
pub(crate) mod phase_clock {
    use std::cell::Cell;

    /// What each slot counts, in order.
    pub const NAMES: [&str; 4] =
        ["merge: greedy scan", "merge: corner lattice", "merge: emitting rects", "the face loop itself"];

    thread_local! {
        static NS: [Cell<u64>; NAMES.len()] = const { [const { Cell::new(0) }; NAMES.len()] };
        /// Whether this thread is taking the clock at all.
        ///
        /// **Off unless a test asks for it, and this is not a nicety.**
        /// The face-loop phase is timed *per cell*, so with the clock
        /// always on a test build paid two `Instant::now()` calls on
        /// every one of a chunk's 16,384 cells -- and on Windows that is
        /// a `QueryPerformanceCounter` each, tens of nanoseconds apiece.
        /// Every mesher measurement in this file is taken from a test
        /// binary, so `how_long_meshing_takes` and `measure_real_terrain`
        /// were reporting the mesher *plus* the stopwatch watching it,
        /// and a change that made the mesher faster moved a number that
        /// was part clock. `what_the_mesher_spends_its_time_on` turns it
        /// on for itself, which is the only place the breakdown is read.
        pub static ENABLED: Cell<bool> = const { Cell::new(false) };
    }

    /// Now, if this thread is timing; `None` if it is not. The call sites
    /// keep the `Instant::now()` itself behind this.
    #[inline(always)]
    pub fn started() -> Option<std::time::Instant> {
        ENABLED.with(Cell::get).then(std::time::Instant::now)
    }

    pub fn add(phase: usize, started: Option<std::time::Instant>) {
        if let Some(started) = started {
            let taken = started.elapsed();
            NS.with(|ns| ns[phase].set(ns[phase].get() + taken.as_nanos() as u64));
        }
    }

    /// The counts so far, and zero them for the next round.
    pub fn take() -> [u64; NAMES.len()] {
        NS.with(|ns| std::array::from_fn(|i| ns[i].replace(0)))
    }
}

/// **Whether a face in the cut-out range shivers in a wind**
/// (`engine::sway`): a crown's -- leaves of any tree or bush, and any other
/// living foliage drawn as a cube -- and nothing else drawn there.
///
/// The cut-out range is "lets light through", not "is a leaf": a wattle
/// panel is in it for the light between its rods, and so are a fish trap, a
/// salt pan, a firepit, a beaver dam and a pack set down. The shiver used to
/// be laid over the whole range after the face loop, on the argument that
/// the range is what "a leaf" means to the renderer -- and the daubed walls
/// of a house shivered with the trees in a storm while the log posts either
/// side of them stood still ("грани неполных блоков качаются на ветру, как
/// трава"). Now it is asked of the block where the face is made, the one
/// place that still knows it, and a merged rectangle carries the answer in
/// its key (`KEY_SHIVERS`).
///
/// **A burning crown is still a crown.** Its cell is one of a canopy whose
/// neighbours shiver, and the corners the two share must bend alike (the
/// bend is a function of where a corner is and of nothing else): a face of
/// it standing still beside them would open a crack along every edge.
#[inline]
fn shivers(id: BlockId) -> bool {
    primitive_shared::types::is_leafy(id)
        || is_foliage(id)
        || primitive_shared::types::block_kind(id) == primitive_shared::types::BLOCK_BURNING_LEAVES
}

/// A crown's corner, given the canopy's shiver: every corner of it the same
/// small reach, so a crown moves as one mass and two faces sharing a corner
/// move it the same way. Only on a block face (`MOTTLED_BIT`), and `swaying`
/// skips a model's box and water besides.
#[inline]
fn shiver(vertex: Vertex) -> Vertex {
    if vertex.packed & MOTTLED_BIT == 0 {
        return vertex;
    }
    vertex.swaying(crate::engine::sway::reach_bits(crate::engine::sway::LEAF_REACH))
}

/// Covers the held-back faces with rectangles and emits those instead.
///
/// **The standard greedy pass, per plane.** Take the lowest cell still
/// uncovered, run it as far as it goes along `u`, then grow that whole
/// run along `v` for as long as every cell of the next row is there.
/// That is not the *minimum* number of rectangles -- finding that is
/// expensive and the shapes here are runs of open ground and cave wall,
/// where the greedy answer and the optimal one are usually the same
/// rectangle.
///
/// Grouping is a sort rather than a map: a chunk hands this a few
/// hundred faces, and sorting a few hundred `u64`s costs less than the
/// hashing would, with no allocation at all.
///
/// The plane bitmap is at most 64 x 16 cells, so it fits in sixteen
/// words on the stack of this function -- one `Vec` reused across
/// chunks, cleared per group.
fn emit_merged(
    faces_left: &mut [Mergeable],
    covered: &mut Vec<u64>,
    vertices: &mut Vec<Vertex>,
    by_face: &mut [Vec<u32>; 6],
    leaves: &mut Vec<u32>,
    extra_corners: &[u64],
) {
    // Face, then plane, then everything the corners have to agree on:
    // that is the group. Within a group, `v` before `u` so the greedy
    // scan below meets cells in the order it wants them.
    faces_left.sort_unstable_by_key(|f| (f.face, f.plane, f.key, f.v, f.u));

    let face_defs = faces();
    let mut rects: Vec<PlaneRect> = Vec::new();
    let mut lattice: Vec<u64> = Vec::new();
    // **The whole chunk first, then the cutting, then the drawing.** The
    // greedy scan below still runs per key -- two cells with different
    // light or a different picture cannot be one rectangle -- but every
    // rectangle of every plane is collected before any is emitted,
    // because the fault they are collected for is *geometric* and
    // crosses planes. A crack does not care that the quad on the other
    // side of it is a different green, or a different direction: see
    // `split_t_junctions`.
    #[cfg(test)]
    let greedy_started = phase_clock::started();
    let mut plane_start = 0usize;
    while plane_start < faces_left.len() {
        let plane_head = faces_left[plane_start];
        let mut plane_end = plane_start + 1;
        while plane_end < faces_left.len()
            && faces_left[plane_end].face == plane_head.face
            && faces_left[plane_end].plane == plane_head.plane
        {
            plane_end += 1;
        }
        let plane = &faces_left[plane_start..plane_end];
        plane_start = plane_end;

        let face_index = plane_head.face as usize;
        let (u_count, v_count) = plane_extent(face_index);

        let mut start = 0usize;
        while start < plane.len() {
        let head = plane[start];
        let mut end = start + 1;
        while end < plane.len() && plane[end].key == head.key {
            end += 1;
        }
        let group = &plane[start..end];
        start = end;

        let words = (u_count * v_count).div_ceil(64);
        covered.clear();
        covered.resize(words, 0);
        for cell in group {
            let bit = cell.v as usize * u_count + cell.u as usize;
            covered[bit / 64] |= 1 << (bit % 64);
        }
        let occupied = |covered: &[u64], u: usize, v: usize| {
            let bit = v * u_count + u;
            covered[bit / 64] & (1 << (bit % 64)) != 0
        };

        for cell in group {
            let (u0, v0) = (cell.u as usize, cell.v as usize);
            if !occupied(covered, u0, v0) {
                continue; // already inside a rectangle emitted earlier
            }
            // Both runs stop at `MAX_RUN` as well as at the plane's
            // edge, because a rectangle longer than that cannot say how
            // long it is. Splitting it in two costs one extra quad and
            // keeps the texture in step with the blocks; see `MAX_RUN`.
            let mut width = 1;
            while u0 + width < u_count && width < MAX_RUN && occupied(covered, u0 + width, v0) {
                width += 1;
            }
            let mut height = 1;
            while v0 + height < v_count
                && height < MAX_RUN
                && (0..width).all(|step| occupied(covered, u0 + step, v0 + height))
            {
                height += 1;
            }
            for row in 0..height {
                for step in 0..width {
                    let bit = (v0 + row) * u_count + u0 + step;
                    covered[bit / 64] &= !(1 << (bit % 64));
                }
            }

            rects.push(PlaneRect {
                u0: u0 as u32,
                v0: v0 as u32,
                w: width as u32,
                h: height as u32,
                key: head.key,
                face: plane_head.face,
                plane: u32::from(plane_head.plane),
            });
        }
        }
    }

    #[cfg(test)]
    phase_clock::add(0, greedy_started);

    // **The T-junctions, closed before anything is drawn.** Every
    // corner in the chunk goes into one lattice; each rectangle then
    // collects the corners lying on its edges and is drawn as a polygon
    // with those as vertices. See `t_points` and
    // `triangulate_edged_rect`.
    #[cfg(test)]
    let corners_started = phase_clock::started();
    mark_corners(&rects, &mut lattice, &face_defs, extra_corners);
    #[cfg(test)]
    phase_clock::add(1, corners_started);
    let mut points = EdgePoints::default();

    // Whether each face's corner order runs counter-clockwise in its own
    // (u, v), which is what the triangulation has to match.
    let winding_ccw: [bool; 6] = std::array::from_fn(|face_index| {
        let face = &face_defs[face_index];
        let (a, b) = other_axes(face.normal_axis);
        let mut twice_area = 0.0f32;
        for i in 0..4 {
            let p = face.corners[i];
            let q = face.corners[(i + 1) % 4];
            twice_area += p[a] * q[b] - q[a] * p[b];
        }
        twice_area > 0.0
    });

    #[cfg(test)]
    let emitting_started = phase_clock::started();
    for rect in &rects {
        let face_index = rect.face as usize;
        let face = &face_defs[face_index];
        let normal_axis = face.normal_axis;
        let (axis_a, axis_b) = other_axes(normal_axis);
        let (u0, v0) = (rect.u0 as usize, rect.v0 as usize);
        let (width, height) = (rect.w as usize, rect.h as usize);
        let light = (rect.key & LIGHT_MASK as u64) as u32;
        let layer = ((rect.key >> KEY_LAYER_SHIFT) & KEY_LAYER_MASK) as u32;
        let tint = ((rect.key >> KEY_TINT_SHIFT) & 0xFF) as u32;
        let target: &mut Vec<u32> =
            if rect.key & KEY_CUTOUT != 0 { &mut *leaves } else { &mut by_face[rect.face as usize] };
        let mottle = if rect.key & KEY_UNMOTTLED != 0 { 0 } else { MOTTLED_BIT };
        let crown = rect.key & KEY_SHIVERS != 0;

        // How many cells the rectangle covers along each axis of the
        // world. The one along the face normal is always a single
        // cell -- a face has no thickness -- and `spanning_uv` never
        // reads it.
        let mut extent = [1.0f32; 3];
        extent[axis_a] = width as f32;
        extent[axis_b] = height as f32;

        // One vertex of the polygon, at cell (u, v) of the plane. The
        // corners are the unit face stretched over the rectangle: each
        // keeps which *end* of the quad it is and moves to where that
        // end now is. A point on an edge is the same thing part of the
        // way along -- but its position is taken from the whole cell
        // numbers, never from the fraction: the vertex on the other
        // side of the T-junction was placed from the same integers, and
        // closing the crack means being equal to it to the last bit.
        let push_vertex = |vertices: &mut Vec<Vertex>, u: usize, v: usize| {
            let mut position = [0.0f32; 3];
            position[normal_axis] = rect.plane as f32 + face.corners[0][normal_axis];
            position[axis_a] = u as f32;
            position[axis_b] = v as f32;
            let mut along = face.corners[0];
            along[axis_a] = (u - u0) as f32 / width as f32;
            along[axis_b] = (v - v0) as f32 / height as f32;
            let vertex = Vertex::tinted(
                position,
                spanning_uv(face_index, along, extent),
                layer,
                // The same bit the unmerged path sets: a rectangle
                // is still block faces, however many of them it
                // stands for. `head.key` carries only the light
                // word, so it has to be put back here -- unless the
                // material is one sheet, which the key does carry.
                light | mottle,
                tint,
            );
            vertices.push(if crown { shiver(vertex) } else { vertex });
        };

        let base = vertices.len() as u32;
        // The four corners first, in the face's own order, so that a
        // rectangle with nothing on its edges is byte-identical to the
        // quad it always was -- and so the tests can read a polygon's
        // rectangle off its first four vertices.
        let mut named = [0u32; 4];
        for (i, corner) in face.corners.iter().enumerate() {
            let u = u0 + if corner[axis_a] > 0.5 { width } else { 0 };
            let v = v0 + if corner[axis_b] > 0.5 { height } else { 0 };
            push_vertex(vertices, u, v);
            let which = match (corner[axis_a] > 0.5, corner[axis_b] > 0.5) {
                (false, false) => 0,
                (true, false) => 1,
                (true, true) => 2,
                (false, true) => 3,
            };
            named[which] = base + i as u32;
        }

        t_points(rect, &lattice, &face_defs, &mut points);
        if points.len() == 0 {
            // The winding the unmerged path uses when the four ambient
            // occlusion values are equal -- which, for anything that got
            // this far, they are. Matching it rather than picking one
            // is what makes a rectangle covering a single cell
            // byte-identical to the face it replaced -- including the
            // rotation that puts the base vertex in the first triangle.
            target.extend_from_slice(&[base + 3, base, base + 1, base + 1, base + 2, base + 3]);
            continue;
        }
        let first_point = vertices.len() as u32;
        let (v_bottom, v_top) = (v0, v0 + height);
        let (u_left, u_right) = (u0, u0 + width);
        for u in &points.bottom {
            push_vertex(vertices, *u as usize, v_bottom);
        }
        for u in &points.top {
            push_vertex(vertices, *u as usize, v_top);
        }
        for v in &points.left {
            push_vertex(vertices, u_left, *v as usize);
        }
        for v in &points.right {
            push_vertex(vertices, u_right, *v as usize);
        }
        triangulate_edged_rect(&points, named, first_point, winding_ccw[face_index], target);
    }
    #[cfg(test)]
    phase_clock::add(2, emitting_started);
}

/// How many cells of liquid stand at this cell and below it, capped.
///
/// Counted downward from the face's own cell rather than handed in,
/// because the only place that knows it is the mesher: the *server*
/// stores a column of water blocks and nothing anywhere records how
/// tall the column is.
///
/// **This answers a question about the surface, and only the surface
/// asks it.** Downward is the direction a ray takes through the top of
/// a lake; it is not the direction it takes through a wall of water,
/// and handing this number to the sides of a waterfall drew a
/// one-cell-thick sheet as opaquely as the pool it was falling into.
/// See where the tint byte is written, which is the one caller.
///
/// **Capped at `MAX_WATER_DEPTH`, and the cap is not arbitrary.** The
/// byte this rides in has to stay clear of the foliage tints, which
/// start at 1 and run to 225, so a small number is wanted anyway; and
/// the shader's fade has flattened out long before this many blocks, so
/// counting further would cost the loop and change nothing. The count
/// stops at the bottom of the chunk, which is stone, so it terminates.
pub(crate) const MAX_WATER_DEPTH: u32 = 24;

/// Where the surface of the water in the column beside a surface cell
/// stands, in that cell's own frame, and which cell of that column it is
/// (-1, 0 or 1): what a corner of the surface averages, and whose colour it
/// takes (`liquid_corners` in `build_mesh`). `None` for a column with no
/// surface the corner should meet.
///
/// * Water at this level with no water over it is a surface here, at its
///   depth -- what every corner always counted.
/// * Water at this level under a surface one cell up is that surface, a
///   cell higher: a stream lying on the sea, seen from the sea.
/// * Water at this level under more water than that, or with air under it
///   (a fall, or the front of one), is **pinned** at the height it is drawn
///   to, `fluid::drawn_top`: the third value is `true`, and a corner that
///   counts a pinned column stands at it rather than at an average (see
///   `liquid_corners`).
/// * And, for a cell that is itself lying on water, a surface one cell
///   down under nothing wet: the sea, seen from the stream lying on it.
///
/// The second and fourth are each other's mirror, so the two cells either
/// side of a step average the same four surfaces and meet exactly.
///
/// **Why the third is pinned, and was not.** It used to be counted at its
/// depth, "as it always was" -- and a column with water over it, or with air
/// under it, is not drawn at its depth: it is drawn to `1 - SURFACE_DROP`
/// whatever its depth says (`drawn_top`). The corner beside it averaged an
/// eighth-full fall front as an eighth, so where a stream ran into a fall or
/// over a ledge its surface bent *down* to meet a column that stood almost a
/// whole cell up -- and the faces between two cells of water are never
/// drawn, so what was left between the bent surface and the column's top was
/// a slot to the bed: the pits and the unnatural bends on running water
/// ("на наклонах течения дырки и изгибы"). Pinned, the surface rises to the
/// column it meets, which is where a stream's water is on its way.
fn neighbour_surface(cache: &Neighbourhood, cell: usize, y: i32, dx: i32, dz: i32, over_water: bool) -> Option<(f32, i32, bool)> {
    use primitive_shared::fluid::{is_falling, is_lid, surface_height};
    use primitive_shared::types::{block_kind, BLOCK_FISH_TRAP, BLOCK_WATER};
    // A trap counts as the full water it is drawn holding, whether this
    // cell can see that it holds any or not: one diagonal away its far sides
    // are past the padding, and both cells at a corner have to average the
    // same four or the surface opens along the seam. Only a spill short of
    // full can tell. **...and so does a crown**, for the same reason and one
    // more: the flooded crown is the cell asking (`crown_in_water`), and it
    // is not water by its id. Where four cells of a sunk bush met at a
    // corner, none of the four counted, the corner came out 0/0 -- NaN --
    // and the GPU dropped every triangle of the surface that touched it: the
    // pond open over the middle of every bush in it.
    let near = cache.block_near(cell, y, dx, 0, dz);
    let near = if block_kind(near) == BLOCK_FISH_TRAP || cubed_crown(near) { BLOCK_WATER } else { near };
    // **A floor counts as the water the layer says it holds, at its level**
    // (`Neighbourhood::floor_water`), and a dry one not at all. Left out, a
    // terrace of lips holding the water of one pool drew each cell flat at
    // its own level -- four eighths here, five beside it -- and between two
    // cells of water no face is drawn, so the step between them was a slot
    // open to the turf: a dry stripe across the pool. Counted, the cells of
    // the terrace average the same corners and are one surface.
    let near_cell = (cell as isize + dx as isize * STRIDE_X + dz as isize * STRIDE_Z) as usize;
    let near = match cache.floor_water(near_cell, y, near) {
        Some(0) => return None,
        Some(held) => primitive_shared::fluid::with_depth(primitive_shared::held::level(near, held)),
        None => near,
    };
    if is_liquid(near) {
        let up = cache.block_near(cell, y, dx, 1, dz);
        if is_liquid(up) {
            let over = cache.block_near(cell, y, dx, 2, dz);
            if !is_liquid(over) && !is_lid(over) {
                return Some((1.0 + surface_height(up), 1, false));
            }
            return Some((primitive_shared::fluid::drawn_top(near, up, BLOCK_WATER), 0, true));
        }
        let below = cache.block_near(cell, y, dx, -1, dz);
        if is_falling(near, below) {
            return Some((primitive_shared::fluid::drawn_top(near, up, below), 0, true));
        }
        return Some((surface_height(near), 0, false));
    }
    if over_water && !is_lid(near) {
        let under = cache.block_near(cell, y, dx, -1, dz);
        // **...and so does the cell under it**, asked the same way. A film
        // still levelling on a pool that holds a flooded campfire (`held::
        // stands_in`) slopes down to the pool under the air beside it -- and
        // on the fire's row the cell under that air is the ring, not water by
        // its id: the film's corners stood over the ring's surface and the
        // side under them was drawn, a pane of water on the ring's edge seen
        // through the surface as a dark bar a cell wide across the pond
        // («че за полоска»).
        let under = match cache.floor_water((near_cell as isize - STRIDE_Y) as usize, y - 1, under) {
            Some(0) => return None,
            Some(held) => primitive_shared::fluid::with_depth(primitive_shared::held::level(under, held)),
            None => under,
        };
        if is_liquid(under) && !is_falling(under, cache.block_near(cell, y, dx, -2, dz)) {
            return Some((surface_height(under) - 1.0, -1, false));
        }
    }
    None
}

/// **Is the diagonal cell `(dx, dz)` shut off from this one by the two cells
/// beside both of them** -- two blocks that hold no water, meeting at the
/// edge the corner of the surface stands on? Asked of the diagonal only; a
/// cell straight beside is either water or not.
///
/// The corner of a surface is the average of the surfaces of the cells
/// round it (`liquid_corners` in `build_mesh`), and that round included the
/// cell across the joint of a wall. The flow never moves an eighth that way
/// -- water crosses faces, not edges (`logic::water`, and the property tests
/// beside it) -- so a full pool on one side of an L of stone and a film or a
/// shallow swamp pool on the other were two bodies, and the film's corner
/// at the joint was dragged up to the pool's height: a spike of water
/// climbing into the corner against both walls, the pool seen "poured into
/// the corner through the wall" ("наливается в углы через стены"). Two
/// bodies that do not touch do not share a surface, and with this neither
/// counts the other; each stands at its own height at the joint, and the
/// walls hide the edge between them.
///
/// **Shut** is what holds water back and is not drawn holding any: not
/// water, not a cell water stands in (`can_be_displaced_by_falling`), not a
/// part block or a trap or a crown drawn full of the water round it
/// (`floods`, `trap_in_water`, `crown_in_water`), and not a hollow log, whose
/// ends are open. Only when *both* are shut: a gap on either side joins the
/// two cells face to face through it, and then they are one body whose
/// surfaces should meet, as they always did.
fn walled_off_diagonally(cache: &Neighbourhood, cell: usize, y: i32, dx: i32, dz: i32) -> bool {
    use primitive_shared::types::{block_kind, can_be_displaced_by_falling, BLOCK_FISH_TRAP};
    if dx == 0 || dz == 0 {
        return false;
    }
    let shut = |b: BlockId| {
        !is_liquid(b)
            && !can_be_displaced_by_falling(b)
            && !floods(b)
            && block_kind(b) != BLOCK_FISH_TRAP
            && !cubed_crown(b)
            && !primitive_shared::held::holds(b)
    };
    shut(cache.block_near(cell, y, dx, 0, 0)) && shut(cache.block_near(cell, y, 0, 0, dz))
}

fn liquid_depth_below(cache: &Neighbourhood, x: i32, y: i32, z: i32) -> u32 {
    let mut depth = 0;
    while depth < MAX_WATER_DEPTH {
        let below = y - depth as i32;
        // A trap in a column is the water it holds (`trap_in_water`): the
        // walk only ever meets one from water above it, which is what makes
        // it wet, or starts in one whose own water is being drawn.
        // ...and a crown is, for the same reason (`crown_in_water`): a bush
        // sunk in a pond is not a shelf the depth under the water starts
        // again below, or the pool over a drowned hedge is drawn shallower
        // than the pool beside it.
        let here = cache.block(x, below.max(0), z);
        // ...and a part block, for the same reason (`part_in_water`): a
        // slab sunk on the bed is not where the water over it ends, and the
        // water a lip holds is the one cell its surface is drawn over.
        let wet = is_liquid(here)
            || primitive_shared::types::block_kind(here) == primitive_shared::types::BLOCK_FISH_TRAP
            || cubed_crown(here)
            || floods(here);
        if below < 0 || !wet {
            break;
        }
        depth += 1;
    }
    depth
}

/// **Is this a fish trap standing in water**, and so drawn holding it?
///
/// Water on any side of it or over it -- or a trap over it that is, so a
/// stack is wet to the bottom. The rules call the trap solid and the water
/// round it stops at its faces (`types::BLOCK_FISH_TRAP`); what that drew
/// was a dry cell wrapped in walls of water surface, each lying in the
/// plane of the wicker and blended over it, and through the holes the far
/// walls again -- a basket of blue glass on the river bed with an air
/// pocket in it, and from above, a dry hole in the surface. So the cell
/// draws its water, and the water round it draws no wall into it
/// (`seen_by_water`).
///
/// **Asked only of the cell and upward**, because that is all the padding
/// reaches: a neighbour one to the side is one cell from the edge of what a
/// chunk can read, and its far side is not there. Water beside or over a
/// trap never needs to ask -- being there is what makes the trap wet.
///
/// Rejected: making the trap a liquid row, as kelp is. The flow rewrites a
/// liquid cell, and the fish would go with it.
fn trap_in_water(cache: &Neighbourhood, cell: usize, y: i32, id: BlockId) -> bool {
    use primitive_shared::types::{block_kind, BLOCK_FISH_TRAP};
    let (mut cell, mut y, mut id) = (cell, y, id);
    loop {
        if block_kind(id) != BLOCK_FISH_TRAP {
            return false;
        }
        let above = cache.block_near(cell, y, 0, 1, 0);
        if is_liquid(above)
            || [(1, 0), (-1, 0), (0, 1), (0, -1)].into_iter().any(|(dx, dz)| is_liquid(cache.block_near(cell, y, dx, 0, dz)))
        {
            return true;
        }
        if y + 1 >= CHUNK_SIZE_Y as i32 {
            return false;
        }
        (cell, y, id) = ((cell as isize + STRIDE_Y) as usize, y + 1, above);
    }
}

/// Is this a crown the mesher draws as a cube of leaf, and so one that can
/// be made to hold the water it stands in (`crown_in_water`)?
///
/// **Not a palm's crown**, which is canopy by every rule and not a cube by
/// any: its cells are fronds reaching out of a heart, drawn by a path of
/// their own (`palm_crown_block`) that this one would take the cell away
/// from. A drowned frond would come out as a cube of frond picture -- the
/// one shape the palm was written to stop being. So a frond drooping into
/// the sea keeps its bubble; a palm's crown stands on a trunk, which puts
/// that bubble at the top of a tree rather than in a pond.
#[inline]
fn cubed_crown(id: BlockId) -> bool {
    use primitive_shared::types::{block_kind, is_leafy, BLOCK_PALM_COCONUTS, BLOCK_PALM_FRONDS};
    is_leafy(id) && !matches!(block_kind(id), BLOCK_PALM_FRONDS | BLOCK_PALM_COCONUTS)
}

/// **Is this crown standing in water**, and so drawn holding it?
///
/// Water on any side of it, or water above it, or a crown above it that is
/// -- so a bush whose top cell is under the surface is wet to its root, and
/// a crown poking out into the air is not.
///
/// The trap's problem and the trap's shape (`trap_in_water`), including why
/// it only ever walks *up*: a cell one to the side is one cell from the edge
/// of what a chunk can read, and its own far side is not there.
///
/// **...and a crown walled in by crowns that are** (`wet_through_the_leaves`).
/// This used to stop at the walk, on the argument that a cell with leaves on
/// all four sides "cannot be seen from the water". It can: through the holes
/// in the leaves round it, which is what leaves are. The middle of any bush
/// three wide in a pond has water on no side of it, and where its top layer
/// is the surface there is air over it too -- so it was dry, the water round
/// it drew no wall into it (the pond's rule: a crown beside water is wet),
/// and the pond had a square hole in it over every sunk bush, with the sky
/// seen through it in specks from under the surface.
///
/// `x` and `z` are the cell's place in its chunk: the neighbour's evidence is
/// two cells away, and is only read where the chunk has it.
/// Rejected, twice over, was **a drowned crown of its own** -- the kelp
/// bargain, a row that is liquid so that every rule sees water
/// (`types::BLOCK_DROWNED_BOUGH` weighs the same three ways for a bough).
/// A bough is two ids; a crown is twelve, one per wood, and each would want
/// its row, its name, its picture and its line in every table that lists
/// leaves. The bit the drowned bough's note calls free is not: bits 10, 11
/// and 15 are the furniture's wood and 12 to 14 the variant, which a crown
/// already spends on whether its fruit has been picked. What the id would
/// buy over this is the flow running *through* a bush and a broken crown
/// leaving water behind rather than a hole the flow fills a cell later --
/// which is the trap's bargain exactly, and the trap has stood.
///
fn crown_in_water(cache: &Neighbourhood, cell: usize, [x, y, z]: [i32; 3], id: BlockId) -> bool {
    let (mut cell, mut y, mut id) = (cell, y, id);
    loop {
        if !cubed_crown(id) {
            return false;
        }
        let above = cache.block_near(cell, y, 0, 1, 0);
        if is_liquid(above) || wet_beside(cache, cell, y) || wet_through_the_leaves(cache, cell, [x, y, z]) {
            return true;
        }
        if y + 1 >= CHUNK_SIZE_Y as i32 {
            return false;
        }
        (cell, y, id) = ((cell as isize + STRIDE_Y) as usize, y + 1, above);
    }
}

/// Water on one of the four sides of this cell.
#[inline]
fn wet_beside(cache: &Neighbourhood, cell: usize, y: i32) -> bool {
    [(1, 0), (-1, 0), (0, 1), (0, -1)].into_iter().any(|(dx, dz)| is_liquid(cache.block_near(cell, y, dx, 0, dz)))
}

/// **A crown with crowns on all four sides, one of which has water on a side
/// of it or over it** -- the middle of a bush sunk in a pond. See
/// `crown_in_water`.
///
/// Walled in, because that is what makes it safe: a cell with air or ground
/// on a side is at the edge of the bush, and flooded on its neighbour's word
/// it would stand a pane of water against the air -- the hedge along a bank
/// drawn full of pond to the far end. A walled-in cell has no side the water
/// in it could show against except leaves.
///
/// **One cell of reach, and only inside the chunk.** The neighbour's own
/// sides are two cells from this one; the padding is one. A neighbour in
/// the padding gives no evidence, so the middle of a bush that straddles a
/// chunk seam, or of one five wide, keeps its dry cell -- walled off by the
/// water round it (`dry_beside_a_flooded_crown`) rather than left open.
/// Rejected: flooding a crown on any wet neighbour's word, transitively.
/// Every cell of a canopy that touched a pond anywhere would fill, and
/// whether it did would depend on how far the walk was allowed to go --
/// which a chunk and its neighbour would answer differently along the seam.
fn wet_through_the_leaves(cache: &Neighbourhood, cell: usize, [x, y, z]: [i32; 3]) -> bool {
    const SIDES: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
    if !SIDES.into_iter().all(|(dx, dz)| cubed_crown(cache.block_near(cell, y, dx, 0, dz))) {
        return false;
    }
    SIDES.into_iter().any(|(dx, dz)| {
        let inside = (0..CHUNK_SIZE_X as i32).contains(&(x + dx)) && (0..CHUNK_SIZE_Z as i32).contains(&(z + dz));
        let side = (cell as isize + dx as isize * STRIDE_X + dz as isize * STRIDE_Z) as usize;
        inside && (is_liquid(cache.block_near(side, y, 0, 1, 0)) || wet_beside(cache, side, y))
    })
}

/// **Is the crown beside a flooded crown dry**, so that the water in the
/// flooded one has to draw a wall into it?
///
/// `seen_by_water` answers "water" for any crown beside water, because a
/// crown beside a cell of *water* is wet by being there. A flooded crown's
/// cell is not water to that rule -- it is leaves drawn holding water -- so
/// the crown beside it need not be wet: the middle of a bush five wide, or
/// of one whose middle lies across a chunk seam, is dry even after
/// `wet_through_the_leaves`. The water round such a cell took the pond's
/// word for it and drew no wall into it, and nothing else did either, so
/// the cell was a hole through the water -- the sky in specks through the
/// leaves from under the surface.
///
/// So the flooded crown's water asks the neighbour itself, and walls off a
/// dry one: a pocket of air in the bush, which is what the cell is by every
/// rule the mesher has.
///
/// **Only inside the chunk**, for the reason `crown_in_water` gives: a
/// neighbour in the padding has its far side past what a chunk can read.
/// There the pond's answer stands, and the one face lying in the seam stays
/// open -- the price of not reading a second ring of every neighbouring
/// chunk for a bush.
#[inline]
fn dry_beside_a_flooded_crown(cache: &Neighbourhood, cell: usize, [x, y, z]: [i32; 3], n: [i32; 3], neighbour: BlockId) -> bool {
    let (nx, nz) = (x + n[0], z + n[2]);
    n[1] == 0
        && cubed_crown(neighbour)
        && (0..CHUNK_SIZE_X as i32).contains(&nx)
        && (0..CHUNK_SIZE_Z as i32).contains(&nz)
        && !crown_in_water(
            cache,
            (cell as isize + n[0] as isize * STRIDE_X + n[2] as isize * STRIDE_Z) as usize,
            [nx, y, nz],
            neighbour,
        )
}

/// What a cell of water sees in its neighbour at offset `n`: a trap holding
/// water (`trap_in_water`) or a crown standing in it (`crown_in_water`) is
/// water, so no wall is drawn into it, the column stays one box through it
/// and the surface meets over it. Anything else is itself. Only a neighbour
/// *above* has to be asked; one beside or under water is wet by being there,
/// and the asking cell is the water that makes it so.
///
/// **...and so is a part block standing in it** (`part_in_water`), on the
/// same terms: beside or under water it is wet by being there, over water it
/// is asked. The one difference is the asker: a part block's *own* water
/// (its second visit) is not water by its id, so a part block beside it is
/// not wet by being there and has to be asked too -- the second slab of a
/// jetty two wide, with no pond on any side of it, is dry, and the first
/// one's water draws its wall into it rather than leaving a slot.
#[inline]
fn seen_by_water(cache: &Neighbourhood, cell: usize, [x, y, z]: [i32; 3], n: [i32; 3], neighbour: BlockId) -> BlockId {
    use primitive_shared::types::{block_kind, BLOCK_FISH_TRAP, BLOCK_WATER};
    // **A floor is the water its layer says it holds, at its level**
    // (`Neighbourhood::floor_water`): the wall drawn into a dry one, and the
    // corners the water beside a wet one meets at the height the simulation
    // holds it rather than at full.
    let neighbour_cell = (cell as isize + n[0] as isize * STRIDE_X + n[1] as isize * STRIDE_Y + n[2] as isize * STRIDE_Z) as usize;
    if let Some(held) = cache.floor_water(neighbour_cell, y + n[1], neighbour) {
        return if held > 0 {
            primitive_shared::fluid::with_depth(primitive_shared::held::level(neighbour, held))
        } else {
            neighbour
        };
    }
    if floods(neighbour) {
        let wet = if n == [0, 1, 0] {
            part_in_water(cache, (cell as isize + STRIDE_Y) as usize, y + 1, neighbour)
        } else if n[1] == 0 && !is_liquid(cache.blocks[cell]) {
            // One cell of reach, and only inside the chunk, for the reason
            // `crown_in_water` gives: a neighbour in the padding has its far
            // side past what a chunk can read, and there the pond's answer
            // stands.
            let (nx, nz) = (x + n[0], z + n[2]);
            let inside = (0..CHUNK_SIZE_X as i32).contains(&nx) && (0..CHUNK_SIZE_Z as i32).contains(&nz);
            !inside
                || part_in_water(
                    cache,
                    (cell as isize + n[0] as isize * STRIDE_X + n[2] as isize * STRIDE_Z) as usize,
                    y,
                    neighbour,
                )
        } else {
            true
        };
        return if wet { BLOCK_WATER } else { neighbour };
    }
    let wet_above = |neighbour| {
        let (cell, y) = ((cell as isize + STRIDE_Y) as usize, y + 1);
        if cubed_crown(neighbour) {
            crown_in_water(cache, cell, [x, y, z], neighbour)
        } else {
            trap_in_water(cache, cell, y, neighbour)
        }
    };
    if block_kind(neighbour) != BLOCK_FISH_TRAP && !cubed_crown(neighbour) {
        return neighbour;
    }
    if n != [0, 1, 0] || wet_above(neighbour) {
        BLOCK_WATER
    } else {
        neighbour
    }
}

/// **Is this a part block standing in water**, and so drawn holding it?
///
/// The trap's bargain (`trap_in_water`) for every block that stands in its
/// cell without filling it: a slab, a step, a wall a course or two up, a
/// wattle panel, a block lowered from the top -- the lip of every slope that
/// comes down to a lake -- and the models: a stool, a table, a barrel, a
/// post. The rules call each of them solid and the flow stops at its faces,
/// so what the mesher drew was the pond's surface ending a cell short of
/// every one, and a wall of water standing in the plane of its side: a pane
/// of glass on every lip at the waterline, a basket of blue round every
/// stool in the shallows, the slab's own side shimmering through a second
/// copy of itself from under the water. "проработать полностью воду: её
/// стыки с переходами, плитами, ступеньками и прочим". Water fills the part
/// of a cell it can reach, so the cell draws its block and then its water,
/// and the water round it draws no wall into it (`seen_by_water`).
///
/// Water on any side of it or over it -- any water, a film as well as the
/// sea: the water it is drawn holding takes its surface from the corners of
/// the water round it (`liquid_corners`), so beside a film it is a film,
/// and under a slab's top that is out of sight. Walked up through a stack of
/// part blocks, as the trap is, so a step on a step under the surface is wet
/// to the bottom.
///
/// Three ways were weighed:
///
/// * *Crop the water's wall to what the part block leaves open*, and keep
///   the cell dry. The coplanar pair goes and the pane stays: water held
///   against nothing above the slab's top, at the very place a player
///   expects it to run over.
/// * *A waterlogged bit in the id, flowed by the server* -- the honest
///   answer, and the one that would let a player swim in the cell and the
///   flow pass through a doorway. The sixteen bits are spent (`dig::DUG`,
///   the variant, the wood of the furniture, the courses of a wall), and
///   every rule that reads one of these blocks would have to learn a second
///   of it. Left for when water itself needs it.
/// * **Drawn holding the water round it (chosen)**: no bit, no rule, the
///   same answer on every client from the cells round it, and the bargain
///   the trap and the drowned crown have already stood on.
///
/// What it costs is the trap's price: the cell is water to the eye and
/// ground to the collider, so a player wading onto a flooded lip is standing
/// on it rather than in the water over it.
fn part_in_water(cache: &Neighbourhood, cell: usize, y: i32, id: BlockId) -> bool {
    let (mut cell, mut y, mut id) = (cell, y, id);
    loop {
        if !floods(id) {
            return false;
        }
        // **A floor holds what the simulation put over it, and nothing it did
        // not** (`held::floor`, `Neighbourhood::floor_water`). Drawn on the
        // water round it, a half-dug floor at a pond's edge was a cell of pond
        // to the eye while the flow called it a wall -- the trench behind it
        // stayed dry under a picture of water that had plainly reached it.
        if let Some(held) = cache.floor_water(cell, y, id) {
            return held > 0;
        }
        let above = cache.block_near(cell, y, 0, 1, 0);
        if is_liquid(above) || wet_beside(cache, cell, y) {
            return true;
        }
        if y + 1 >= CHUNK_SIZE_Y as i32 {
            return false;
        }
        (cell, y, id) = ((cell as isize + STRIDE_Y) as usize, y + 1, above);
    }
}

/// Could this block be drawn holding water (`part_in_water`)? A table read:
/// asked of the four sides of every cell of water and of every cell there
/// is, the way `cover_table` is.
#[inline]
fn floods(id: BlockId) -> bool {
    #[cfg(test)]
    if PARTS_DRY_AS_BEFORE.with(std::cell::Cell::get) {
        return false;
    }
    static TABLE: std::sync::OnceLock<Box<[bool; 1 << 16]>> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = Box::new([false; 1 << 16]);
        for (id, slot) in table.iter_mut().enumerate() {
            *slot = stands_in_its_cell(id as BlockId);
        }
        table
    })[id as usize]
}

/// **A block that stands in its cell without filling it**, and that water
/// beside it would run into: see `part_in_water`.
///
/// **A tuft, a pebble and a stake too**: the flow would write its water over
/// them (`can_be_displaced_by_falling`), but still water never moves, and a
/// tuft on the brink of a lake that has lain still since the world was made
/// stood in the same glass box as the stool. Not a crown or a trap, which
/// have their own water already (`crown_in_water`, `trap_in_water`). Not a
/// branch, which drowns into a row of its own (`types::BLOCK_DROWNED_BOUGH`).
/// Not a thing set down, which is drawn by the frame and not by the cell.
/// And not snow, which a pond beside it does not flood but melts.
///
/// **A campfire, a firepit and a torch, by the water the layer says is in
/// them** (`held::stands_in`, `Neighbourhood::floor_water`), and by nothing
/// else: they were left out of this whole list once, because a flame drawn
/// under a surface the water round it guessed at was a fire the water had
/// not put out -- and a wall torch then stood in a shallow flood on a dry
/// square of floor the shape of its cell. The water that reaches their flame
/// puts it out now (`wildfire::drowned_by`), so what is drawn in their cell
/// is what the server holds there. **Not a kiln or a bloomery**, which hold
/// water too: theirs is behind the clay, and drawn it would be a box of
/// water standing through the furnace's walls.
fn stands_in_its_cell(id: BlockId) -> bool {
    use primitive_shared::types as t;
    if is_liquid(id) || id == BLOCK_AIR {
        return false;
    }
    if primitive_shared::held::stands_in(id) {
        return !is_furnace(id);
    }
    if primitive_shared::dig::snow_eighths(id).is_some() || t::is_snow(id) {
        return false;
    }
    let part = primitive_shared::dig::is_part(id) || t::is_step(id) || primitive_shared::drift::is_slab(id);
    let model = drawn_as_model(id)
        && !t::is_branch(id)
        && !cubed_crown(id)
        && !t::is_set_down(id)
        && !primitive_shared::campfire::has_ring(id)
        && !primitive_shared::wildfire::is_standing_torch(id)
        && !primitive_shared::pit::is_pit_kiln(id)
        // ...nor a kiln or a bloomery: a furnace was never a cell water
        // stood in, and drawn as a model it would have become one.
        && !is_furnace(id)
        && !primitive_shared::bees::is_hive(id)
        && !matches!(t::block_kind(id), t::BLOCK_WALL_TORCH | t::BLOCK_WALL_TORCH_OUT)
        && mod_model(id).is_none();
    (part || model) && t::block_kind(id) != t::BLOCK_FISH_TRAP
}

#[cfg(test)]
thread_local! {
    /// Part blocks left dry beside water, as they were before
    /// `part_in_water`: the "before" of
    /// `water_repro::what_water_looks_like_beside_partial_blocks`, taken with
    /// the same binary as its "after".
    pub(crate) static PARTS_DRY_AS_BEFORE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Plants drawn from their own cell's floor, as they were before
    /// `types::stand_drop`: the "before" of a before-and-after taken with one
    /// binary (`scenario`, the tufts on a slope's lips). Per thread, because
    /// the scenarios mesh side by side.
    pub(crate) static PLANTS_ON_THEIR_OWN_FLOOR: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Things that stand drawn from their own cell's floor, as they were
    /// before `geometry::standing_rest`: the "before" of the racks and beds
    /// on a slope's lips (`scenario::slope_tests`).
    pub(crate) static MODELS_ON_THEIR_OWN_FLOOR: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// How far below its cell a thing that stands is drawn: `geometry::standing_rest`,
/// asked of the cache. The collider and the aim ask the same function of the
/// world, so a rack on a lip is walked into, aimed at and seen in one place.
fn standing_drop_here(cache: &Neighbourhood, cell: usize, y: i32, id: BlockId) -> f32 {
    #[cfg(test)]
    if MODELS_ON_THEIR_OWN_FLOOR.with(std::cell::Cell::get) {
        return 0.0;
    }
    primitive_shared::geometry::standing_rest(id, |dx, dy, dz| cache.block_near(cell, y, dx, dy, dz))
}

/// **Whether this log's top is the flare of a trunk of pieces going on up**
/// -- an upright log with a piece of its own wood standing on it -- and so
/// wears its bark rather than its cut end.
///
/// The generator puts the log of a trunk's bark in the ground cell under a
/// trunk of pieces on a slope (`worldgen::lips`), a foot wider than the
/// piece on it, so that "it reads as the flare". It did not: the two
/// sixteenths of its top round the piece wore `birch_log_top.png`, a ring of
/// tan end grain with its dark rim, and from a standing eye that is a brown
/// seam round the foot of every birch on a hillside -- the screenshot of
/// "стык у берёзы". A trunk going on is not cut there; the palm learned the
/// same thing (`palm_trunk_block`: the cut end only where nothing of the
/// tree goes on).
fn flares_into(log: BlockId, above: BlockId) -> bool {
    use primitive_shared::types::{block_axis, block_kind, is_branch, piece_log, Axis};
    block_axis(log) == Axis::Y && is_branch(above) && piece_log(above) == Some(block_kind(log))
}

/// How far below its cell a cross in the cache is drawn: `types::stand_drop`,
/// asked of the cells under it. The second cell down is read only for the
/// upper half of a tall plant, the one cross that stands on another.
fn cross_drop(cache: &Neighbourhood, cell: usize, y: i32, id: BlockId) -> f32 {
    #[cfg(test)]
    if PLANTS_ON_THEIR_OWN_FLOOR.with(std::cell::Cell::get) {
        return 0.0;
    }
    let ground = cache.block_near(cell, y, 0, -1, 0);
    let under = if primitive_shared::types::is_plant_top(id) { cache.block_near(cell, y, 0, -2, 0) } else { BLOCK_AIR };
    primitive_shared::types::stand_drop(id, ground, under)
}

/// **The shape of a tuft, as four corners per plane.**
///
/// Shared rather than inlined into the mesher because the mining
/// overlay has to draw its cracks on exactly this, and the two drifting
/// apart is what "the crack texture is a box around the grass" was: the
/// overlay drew the *bounding box* of a tuft, so hitting a blade put a
/// metre cube of cracks in the air around it.
///
/// **Where the plant stands is not decided here** but in
/// `plant_spot::spot`, which the aim box on both sides of the socket reads
/// as well (`geometry::block_box_for_aim`). The mesher used to hash a small
/// jitter of its own and the aim box had to be the whole cell to be sure of
/// covering it; a plant that now wanders a sixth of a block and turns any
/// way would have been clicked from the empty grass beside it. One function,
/// three readers: this, the cracks, and the crosshair.
///
/// **A stem of kelp is one ribbon from the floor to its top**, and is the one
/// cross that stacks. Its cells took their wander and their height from the
/// cell like a tuft's, so each length of stem stood up to a tenth of a cell
/// aside from the one under it and stopped up to a sixth short of the one
/// over it: "ламинарии не связаны текстурой по вертикали", a stem drawn as a
/// pile of offset slips with water between them. Kelp takes its spot from
/// its column and fills its cell (`plant_spot::spot`), so the planes of one
/// stem are one pair of planes cut at the cell floors, and the picture --
/// drawn to tile down its height -- runs through the cuts.
///
/// **A bine of hop is its two strands** (`plant_spot::bine_strands`), so its
/// cracks lie on what is drawn and are aimed at by the same box. Past the
/// near line, where a bine is drawn as this cross (`plant_model`'s "Near and
/// far"), the strands wear the whole picture and its eight drawn columns come
/// out half as wide as near -- at sixty blocks, a smudge either way.
pub(crate) fn cross_planes(cell: [i32; 3], at: [f32; 3], block: BlockId) -> [[[f32; 3]; 4]; 2] {
    if primitive_shared::types::block_kind(block) == primitive_shared::types::BLOCK_HOP {
        return primitive_shared::plant_spot::bine_strands(cell).map(|plane| plane.map(|[x, y, z]| [at[0] + x, at[1] + y, at[2] + z]));
    }
    primitive_shared::plant_spot::spot(cell, block)
        .planes()
        .map(|plane| plane.map(|[x, y, z]| [at[0] + x, at[1] + y, at[2] + z]))
}

/// **The shape of a stone lying on the ground**, as four corners.
///
/// Shared for the same reason as `cross_planes`: the mining overlay
/// draws on this, and a bounding box would put a six-sided shell around
/// a quad two centimetres thick.
/// Takes the block rather than its measurements: how far in a flat thing
/// lies and how far above the floor are two answers to the same
/// question -- is this an object on a surface, or is it the surface --
/// and reading them from one id is what keeps them from disagreeing.
/// See `types::is_covering_flat`.
pub(crate) fn flat_quad(at: [f32; 3], block: BlockId) -> [[f32; 3]; 4] {
    let inset = primitive_shared::types::flat_inset(block);
    let lift = primitive_shared::types::flat_lift(block);
    let (lo, hi) = (inset, 1.0 - inset);
    [(lo, lo), (hi, lo), (hi, hi), (lo, hi)].map(|(x, z)| [at[0] + x, at[1] + lift, at[2] + z])
}

/// Two quads crossing at the cell's diagonals: grass, sticks, anything
/// standing *in* a block rather than being one.
///
/// **Two quads, not four.** This used to emit each plane twice, once in
/// each winding, on the argument that the terrain pipeline culls back
/// faces -- but plants go into the *cutout* pass, which has been
/// `cull_mode: None` since leaves needed to be visible from inside a
/// canopy. So both copies were drawn: two exactly coplanar,
/// depth-writing quads in the same place, z-fighting along every blade,
/// which is the shimmer you could see on a field of grass from a few
/// blocks away. It also doubled the geometry of the single densest
/// thing in the world -- a plains chunk is a tuft every three columns.
///
/// Inset from the cell's corners so a tuft does not poke through the
/// wall of the block beside it, and lit from its own cell rather than
/// per corner: there is nothing here for ambient occlusion to darken,
/// and a blade of grass shaded like a wall reads as a mistake.
///
/// Each tuft stands at a spot and a turn hashed from where it is
/// (`plant_spot`). Without it a field is a lattice -- every blade on the
/// same grid, at the same angle, and the regularity is obvious from any
/// distance where you can see more than a dozen of them at once. The
/// wander is bounded by what the turn leaves of the cell, so a shifted
/// tuft still cannot reach into the neighbouring cell.
/// How far up the cell the flame reaches, and how far in from its walls.
///
/// It starts at the top of the stones -- a quarter of the cell, see
/// `blocks::QUARTER_BLOCK` -- and stops short of the ceiling, because a
/// flame that fills its cell edge to edge is a block of fire rather than
/// a fire. Narrower than a tuft of grass as well: what is burning is the
/// wood in the middle of the ring, not the ring.
const FLAME_FOOT: f32 = 0.22;
const FLAME_TOP: f32 = 0.98;
const FLAME_INSET: f32 = 0.22;

/// How tall a flame of each size stands (its top, in the cell), how far in
/// from the cell's walls it is, and whether it wears the small fire's
/// picture. See `flame_block`.
///
/// The small one is a third of the steady one's height over the stones and
/// half its width: what a handful of kindling makes, and short enough that
/// the ring round it shows. The tall one reaches half a block over the
/// cell: a fire somebody has piled logs on, which from across a camp has to
/// read as the biggest fire there.
pub(crate) fn flame_shape(flame: primitive_shared::campfire::Flame) -> (f32, f32, bool) {
    use primitive_shared::campfire::Flame;
    match flame {
        Flame::Steady => (FLAME_TOP, FLAME_INSET, false),
        Flame::Roaring => (1.48, 0.12, false),
        Flame::Kindling => (0.58, 0.32, true),
        Flame::Smouldering => (0.48, 0.34, true),
    }
}

/// Two crossing quads of fire standing on a lit hearth.
///
/// The two wear **different pictures** -- see `FaceLayers::flame` -- and
/// that is not decoration: one picture on both quads is the same
/// silhouette at right angles to itself, which from any angle but the
/// diagonals reads as a flat X of flame rather than as something
/// burning. Only one of those sheets is drawn; the other is it mirrored
/// and a few frames behind, made when the atlas is built. Nothing here
/// has to know which is which.
///
/// Lit at full block light rather than from the cell, and the reason is
/// the same one that makes a torch texture bright: this *is* the light
/// source. Sampling the cell would light the flame by its own glow one
/// tick late, which flickers as the light engine catches up.
///
/// **Three sizes, and two pictures** (`campfire::Flame`). The steady fire is
/// the flame this always drew. A fire stacked high stands half again as tall
/// and wider -- out of its cell, as a bonfire does. A small one -- just
/// struck, on its last stick, the undergrowth alight, green wood sulking --
/// is low and narrow and wears **the torch's flame** (`FaceLayers::
/// torch_flame`), which was drawn for a small fire and flickers as one: the
/// hearth's own picture shrunk is a big fire seen from far off, not a little
/// one seen close. Both runs are in the animated block (`texture::
/// ANIMATED_LAYERS`), so either moves.
fn flame_block(
    cell: [i32; 3],
    at: [f32; 3],
    flame: primitive_shared::campfire::Flame,
    layers: &crate::engine::texture::FaceLayers,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    let sky = light & 0x0F;
    // Face 0 (up), like every other billboard here: a flame has no
    // normal worth the name and must not be darker from one side.
    let packed = pack_light(sky, primitive_shared::types::MAX_LIGHT, 3, 0);
    // The same jitter a tuft gets, from the same hash, so two fires
    // beside each other are not the same flame twice.
    let noise = cell_hash(cell[0], cell[1], cell[2]);
    let signed = |shift: u32| (((noise >> shift) & 0xFF) as f32 / 255.0) * 2.0 - 1.0;
    let lean = signed(0) * 0.05;
    let (top, inset, small) = flame_shape(flame);
    let height = FLAME_FOOT + (top - FLAME_FOOT) * (1.0 + signed(16) * 0.10);

    let (lo, hi) = (inset, 1.0 - inset);
    for (plane, (a, b)) in [((lo, lo), (hi, hi)), ((lo, hi), (hi, lo))].into_iter().enumerate() {
        let layer = if small { layers.torch_flame(plane as u32) } else { layers.flame(plane as u32) };
        let base = vertices.len() as u32;
        let corners = [
            (a.0, FLAME_FOOT, a.1),
            (b.0, FLAME_FOOT, b.1),
            (b.0, height, b.1),
            (a.0, height, a.1),
        ];
        for (corner, uv) in corners
            .into_iter()
            .zip([[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]])
        {
            // The lean is applied to the top corners only, so the flame
            // is rooted where the wood is and drifts at the tip.
            let drift = if corner.1 > FLAME_FOOT { lean } else { 0.0 };
            vertices.push(Vertex::new(
                [at[0] + corner.0 + drift, at[1] + corner.1, at[2] + corner.2 + drift],
                uv,
                layer,
                packed,
            ));
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

// ---- the campfire ----

/// The stones of a campfire's ring, in sixteenths: eight, round the edge of
/// the cell, of two heights so the ring is a ring of stones and not a wall.
/// Each sits on the bed (y 1), so no face of a stone is in a plane with a
/// face of the bed beside it -- the bed's side runs y 0..1 at the cell's
/// edge and a stone's would have run along it.
///
/// **The same after a quarter turn**, and everything in [`campfire_block`]
/// with it: a campfire has no front (`faces: false`), so nothing records
/// which way it was put down, and a drawing that a turn would change is a
/// fire that looks different depending on where its builder stood
/// (`a_block_turns_when_it_is_placed_exactly_when_turning_it_would_show`).
/// The four side stones are the taller, the four corner ones the lower.
const RING: [([f32; 3], [f32; 3]); 8] = [
    ([6.0, 1.0, 0.0], [10.0, 5.0, 3.0]),
    ([13.0, 1.0, 6.0], [16.0, 5.0, 10.0]),
    ([6.0, 1.0, 13.0], [10.0, 5.0, 16.0]),
    ([0.0, 1.0, 6.0], [3.0, 5.0, 10.0]),
    ([1.0, 1.0, 1.0], [5.0, 4.0, 5.0]),
    ([11.0, 1.0, 1.0], [15.0, 4.0, 5.0]),
    ([11.0, 1.0, 11.0], [15.0, 4.0, 15.0]),
    ([1.0, 1.0, 11.0], [5.0, 4.0, 15.0]),
];

/// A laid fire's sticks, in sixteenths: four laid round the middle like the
/// arms of a pinwheel, each along the next one's end -- which a quarter turn
/// carries each onto the next, so the lay looks the same from every side
/// (see [`RING`]). Crossed in two layers, the way a fire is really laid,
/// they were not: a turn put the other layer on top.
///
/// **Inside the corner stones, 5..11**, not under them: a stick reaching
/// in under a stone shared the floor of the ring with it, two faces in one
/// plane (`no_two_faces_of_a_block_model_a_raft_or_an_animal_fight_over_one_plane`).
const PINWHEEL: [([f32; 3], [f32; 3]); 4] = [
    ([5.0, 1.0, 5.0], [9.0, 3.0, 7.0]),
    ([9.0, 1.0, 5.0], [11.0, 3.0, 9.0]),
    ([7.0, 1.0, 9.0], [11.0, 3.0, 11.0]),
    ([5.0, 1.0, 7.0], [7.0, 3.0, 11.0]),
];

/// **A campfire: a bed, a ring of stones, and what is lying in the ring.**
///
/// It was a slab a quarter of a block tall with one picture on its top, and
/// the picture was the same for every fire: the same grey stones whatever
/// they were knapped from, and the laid sticks on a ring that had burnt to
/// ash ("Модель костра: камни вокруг. Текстура камней по материалу ...
/// Содержимое показывает состояние"). What is here instead, in boxes on the
/// texel grid:
///
/// * **the bed**, the whole cell a sixteenth deep: bare earth under a fire
///   laid, glowing embers (the lit hearth's own picture, its middle) under
///   one alight, ash under one burnt out.
/// * **the ring**, eight stones ([`RING`]) in the cobble of the rock the
///   fire was built of (`campfire::campfire_rock`).
/// * **what is in it**, by the state: four sticks laid round a stub
///   ([`PINWHEEL`]), laid; the same wood glowing, alight, and stacked
///   higher on a roaring fire; a small glowing heap, kindling; the lay in
///   its bark, green wood that has not caught; a black lump on the ash,
///   burnt out.
///
/// The flame is not here: it is stood on the cell by the caller
/// (`flame_block`), which is also how the hand draws one carried. It covers
/// nothing of its neighbours (`drawn_as_model`): the ground under it and a
/// wall beside it show between the stones.
///
/// The collider is still the slab's quarter block (`geometry::block_box`)
/// and every box here is inside it but the side stones, a sixteenth over --
/// nothing a foot notices.
pub(crate) fn campfire_block(
    at: [f32; 3],
    block: BlockId,
    textures: &crate::engine::texture::FaceLayers,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    use primitive_shared::campfire::{campfire_rock, flame_of, is_burnt, Flame};
    use primitive_shared::types::{
        BLOCK_ASH, BLOCK_BURNING_LOG, BLOCK_CAMPFIRE_LIT, BLOCK_CHARRED_LOG, BLOCK_DIRT, BLOCK_LOG,
    };
    let (sky, fire) = (light & 0x0F, (light >> 4) & 0x0F);
    let mut part = |from: [f32; 3], to: [f32; 3], layers: [u32; 6]| {
        push_box_faces(at, from, to, 0, layers, true, sky, fire, 0, vertices, indices);
    };
    let all = |id: BlockId, face: usize| [textures.layer_for_face(id, face); 6];
    let flame = flame_of(block);
    let burnt = is_burnt(block);

    // The bed.
    let bed = if flame.is_some() {
        BLOCK_CAMPFIRE_LIT
    } else if burnt {
        BLOCK_ASH
    } else {
        BLOCK_DIRT
    };
    part([0.0, 0.0, 0.0], [16.0, 1.0, 16.0], all(bed, 0));

    // The ring, in its rock's cobble.
    let rock = primitive_shared::ground::ROCKS[campfire_rock(block).min(primitive_shared::ground::ROCKS.len() - 1)];
    let stone: [u32; 6] = std::array::from_fn(|face| textures.layer_for_face(rock.cobble, face));
    for (from, to) in RING {
        part(from, to, stone);
    }

    // What is in it: the lay's four sticks round a stub standing in the
    // middle (`PINWHEEL`), and every other shape square about the middle,
    // for `RING`'s reason.
    let laid = |part: &mut dyn FnMut([f32; 3], [f32; 3], [u32; 6]), wood: [u32; 6], stub: f32| {
        for (from, to) in PINWHEEL {
            part(from, to, wood);
        }
        part([7.0, 1.0, 7.0], [9.0, stub, 9.0], wood);
    };
    let bark = all(BLOCK_LOG, 2);
    let glowing = all(BLOCK_BURNING_LOG, 2);
    match flame {
        // Burnt out: a black lump of what the fire did not finish, low on
        // the ash.
        None if burnt => part([6.0, 1.0, 6.0], [10.0, 2.0, 10.0], all(BLOCK_CHARRED_LOG, 2)),
        // Laid, or burning green wood that has not caught: the lay as it was
        // built, in its bark.
        None | Some(Flame::Smouldering) => laid(&mut part, bark, 5.0),
        Some(Flame::Steady) => laid(&mut part, glowing, 5.0),
        // Stacked: the stub taller and four more ends standing round it.
        Some(Flame::Roaring) => {
            laid(&mut part, glowing, 7.0);
            for (x, z) in [(5.0, 5.0), (10.0, 5.0), (10.0, 10.0), (5.0, 10.0)] {
                part([x, 3.0, z], [x + 1.0, 6.0, z + 1.0], glowing);
            }
        }
        // A handful of kindling: a small heap in the middle of the bed.
        Some(Flame::Kindling) => {
            part([6.0, 1.0, 6.0], [10.0, 2.0, 10.0], glowing);
            part([7.0, 2.0, 7.0], [9.0, 3.0, 9.0], glowing);
        }
    }
}

// ---- the drying rack ----
//
// **The one block in this game that is not a box or a billboard.** A
// tanner's rack is a square of poles standing on end with the skin
// stretched inside it, and every way of saying that with a cube was
// wrong in the same way: as a half-height slab it read as a doormat, and
// as a full cube with a picture of a frame on each face it read as a
// crate. What it needs is five boxes.
//
// The numbers below are in sixteenths of a cell, which is the unit the
// textures are drawn in and the one a person editing this can count on
// the picture.

/// One sixteenth, the unit everything here is written in.
const T: f32 = 1.0 / 16.0;

/// Draws a drying rack: the frame always, the skin if it has one.
///
/// The skin is a *variant bit* on the block (see `types::RACK_LOADED`),
/// which is what lets a player see across a camp which of their racks
/// are working -- the thing the screen tells them one at a time.
#[allow(clippy::too_many_arguments)]
/// A nest: a bowl of twigs, and the eggs in it.
///
/// **Drawn as a model rather than as the squat cube its row says**, for
/// the reason a carcass is: what a player sees when they climb to a
/// branch has to be a nest with eggs in it, and a two-eighths cube with
/// a picture of a nest on top of it is a *tile* seen from above and a
/// brown stripe from anywhere else. The bowl is four low walls with a
/// hollow in the middle, and the eggs are three small boxes sitting in
/// that hollow -- so the shape reads from the side, which is where a
/// player standing on the branch beside it is.
///
/// Costs no picture: the bowl wears the nest tile the block already
/// had, and the eggs wear `food/egg.png`, which is the egg the player
/// carries away. The empty nest is the same bowl with nothing in it,
/// which is exactly what breaking the full one leaves behind.
/// A bracket fungus: a shelf growing out of the wall it is fixed to.
///
/// **Two boxes and not one, and the taper is the whole silhouette.** A
/// bracket is thick where it leaves the bark and thin at its rim, and a
/// single slab reads as a shelf somebody screwed on. The lower box is
/// also inset, which is what puts the pale pored underside in shadow
/// from every angle a player stands at -- the pores face down because
/// that is how the thing drops spores, and it is the one feature that
/// says fungus rather than plank.
///
/// It grows from the wall at -z before the turn, which is the offset
/// `types::support_at` starts from; `quarters` turns both together.
pub(crate) fn bracket_block(
    at: [f32; 3],
    block: BlockId,
    textures: &crate::engine::texture::FaceLayers,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    let (sky, block_light) = (light & 0x0F, (light >> 4) & 0x0F);
    let skin = textures.layer_for_face(block, 0);
    let quarters = primitive_shared::types::block_facing(block).quarters();
    // In sixteenths of the cell. The shelf sits above the middle
    // because a bracket grows where the trunk is already dead, which is
    // never the very foot of it -- and because a shelf at floor level
    // would be hidden by whatever is growing in the cell below.
    //
    // **Two thirds of the cell wide and nearly half of it deep.** The
    // first go at this was a third as big and read as a twig somebody
    // had stuck in the bark: a bracket is a *shelf*, and the whole of
    // what makes one recognisable is that it is broad enough to stand a
    // cup on. Kept clear of the cell's own edges so two on neighbouring
    // trunks never touch.
    const SHELF: [([f32; 3], [f32; 3]); 2] = [
        // The thick root against the bark.
        ([2.5, 6.0, 0.0], [13.5, 9.5, 3.5]),
        // ...and the brim: wider than it is thick, dropping to a lip.
        ([3.5, 6.6, 3.5], [12.5, 8.6, 7.5]),
    ];
    for (from, to) in SHELF {
        push_box(at, from, to, quarters, skin, true, sky, block_light, vertices, indices);
    }
}

/// A blaze (`types::BLOCK_BLAZE`): one thin board laid against the bark,
/// at the height a person cuts one.
///
/// **A board and not a painted face.** The alternative was to draw the
/// mark onto the trunk's own quad, which is cheaper and wrong in the one
/// way that matters: a texture on a trunk is a property of that *block*,
/// so a mark cut into one cell of a tree would be wearing the picture of
/// a tree that has been blazed on all four sides, and a trunk id would
/// have to carry the mark -- which is exactly the variant bit `BLOCK_LOG`
/// has no room for. Standing it in the cell in front instead costs six
/// faces and buys a mark that can be taken off again by hand.
///
/// **Chest height, not the middle.** A blaze is cut where a walker's eye
/// is, and one at the foot of a trunk is a mark hidden by the first fern.
pub(crate) fn blaze_block(
    at: [f32; 3],
    block: BlockId,
    textures: &crate::engine::texture::FaceLayers,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    let (sky, block_light) = (light & 0x0F, (light >> 4) & 0x0F);
    let skin = textures.layer_for_face(block, 0);
    let quarters = primitive_shared::types::block_facing(block).quarters();
    // In sixteenths of the cell: a hand's width across, a forearm tall,
    // and barely off the bark -- a blaze is a shaving, and one drawn a
    // finger thick reads as a plank nailed to the tree.
    push_box(at, [5.0, 5.0, 0.0], [11.0, 12.0, 0.7], quarters, skin, true, sky, block_light, vertices, indices);
}

/// A clay jug: a foot, a belly, a shoulder, a neck, a lip round an
/// opening, and a handle.
///
/// **The taper is most of it.** A jug drawn as a cube is a clay crate,
/// and a jug drawn as one narrow box is a chimney: what says "vessel" is
/// that the widest part is low and the opening is much narrower than the
/// body. The body rounds in at both ends -- foot, lower belly, belly,
/// shoulder -- because two steps at each end read as a curve at the size
/// a jug is seen, and one reads as a corner.
///
/// **The lip is a ring, and there is something dark inside it.** The
/// first model promised a lip in this comment and drew a solid neck: a
/// jug with no opening is a clay post, and it was one. The ring steps out
/// past the neck -- an edge that steps out is what an eye reads as a rim
/// -- and the hole in it shows a plate of basalt a little way down, which
/// is the shadow in a narrow mouth. Basalt because the crop takes a
/// picture's corner and the basalt's corner is dark stone edge to edge.
///
/// **The handle stands off the belly.** A bar pressed against the side is
/// a rib; the gap between the grip and the body is what makes it
/// something a hand goes through. It is written on +X, which is where it
/// is on a jug facing north -- every jug from before jugs turned -- and a
/// jug turns with whoever set it down (`turned_from_north`), so the handle
/// is on the same side of it from where they stood.
///
/// It stands in from the cell's edges (a sixteenth and a half at the
/// handle, three and a half at the belly) so two jugs on neighbouring cells never
/// touch, and stops at ten sixteenths, which is the height its table row
/// claims. Its clay is `jug_clay.png`, not the icon: see `blocks.toml`.
pub(crate) fn jug_block(
    at: [f32; 3],
    block: BlockId,
    textures: &crate::engine::texture::FaceLayers,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    let (sky, block_light) = (light & 0x0F, (light >> 4) & 0x0F);
    let shadow = textures.layer_for_face(primitive_shared::types::BLOCK_BASALT, 0);
    // **An eggshell set down is an egg** (`types::JUG_SHELL`): the vessel is
    // the jug, the thing on the table is an ostrich's shell standing on its
    // end with the hole it was blown through at the top.
    if primitive_shared::types::is_shell_jug(block) {
        let shell = textures.layer_for_face(primitive_shared::types::BLOCK_OSTRICH_EGG, 0);
        for (from, to) in SHELL {
            push_box(at, from, to, 0, shell, true, sky, block_light, vertices, indices);
        }
        push_box(at, [7.0, 8.0, 7.0], [9.0, 9.0, 9.0], 0, shadow, true, sky, block_light, vertices, indices);
        return;
    }
    let clay = textures.layer_for_face(block, 0);
    let quarters = turned_from_north(primitive_shared::types::block_facing(block));
    // **On the texel grid** (`on_the_grid`, `logic::voxel_grid`): the belly
    // eight across and the lip a ring a texel wider than the neck. The neck
    // is a ring too, round the dark of the mouth, so the dark is the only
    // face over the middle -- a solid neck with the dark laid on it would put
    // two tops in one plane, and a dark a hair over the neck was the quarter
    // of a sixteenth this pass took out of every model.
    const CLAY: [([f32; 3], [f32; 3]); 14] = [
        // The foot, narrower than the belly so the jug is not a tube.
        ([5.0, 0.0, 5.0], [11.0, 1.0, 11.0]),
        // The belly, which is the widest part of it...
        ([4.0, 1.0, 4.0], [12.0, 6.0, 12.0]),
        // ...and the shoulder, drawing in.
        ([5.0, 6.0, 5.0], [11.0, 7.0, 11.0]),
        // The neck: a ring round the mouth, the long sides across the whole
        // width and the short ones between them, so no two of its boxes
        // share a plane.
        ([6.0, 7.0, 6.0], [10.0, 8.0, 7.0]),
        ([6.0, 7.0, 9.0], [10.0, 8.0, 10.0]),
        ([6.0, 7.0, 7.0], [7.0, 8.0, 9.0]),
        ([9.0, 7.0, 7.0], [10.0, 8.0, 9.0]),
        // The lip: the same ring a texel wider and two tall, round a
        // two-sixteenth opening.
        ([5.0, 8.0, 5.0], [11.0, 10.0, 7.0]),
        ([5.0, 8.0, 9.0], [11.0, 10.0, 11.0]),
        ([5.0, 8.0, 7.0], [7.0, 10.0, 9.0]),
        ([9.0, 8.0, 7.0], [11.0, 10.0, 9.0]),
        // The handle: an arm out of the neck, a grip standing off the
        // belly, and a short foot back into it low down. A whole sixteenth
        // of daylight between grip and belly: the first draft left half
        // of one, and photographed from a step away the handle was a lump
        // on the jug's side.
        ([10.0, 7.0, 7.0], [14.0, 8.0, 9.0]),
        ([13.0, 3.0, 7.0], [14.0, 7.0, 9.0]),
        ([12.0, 3.0, 7.0], [13.0, 4.0, 9.0]),
    ];
    for (from, to) in CLAY {
        push_box(at, from, to, quarters, clay, true, sky, block_light, vertices, indices);
    }
    // The dark in the mouth, down in the neck's ring: the one face over the
    // middle of the jug, a texel under the neck's top and two under the rim.
    push_box(
        at,
        [7.0, 7.0, 7.0],
        [9.0, 8.0, 9.0],
        quarters,
        shadow,
        true,
        sky,
        block_light,
        vertices,
        indices,
    );
}

/// An ostrich's eggshell standing on its end, in sixteenths: wider in the
/// middle than at either end, and a ring round the blown hole at the top so
/// the dark in it is the one face over the middle (the jug's neck's reason).
/// No turn: an egg has no handle and no front.
const SHELL: [([f32; 3], [f32; 3]); 7] = [
    ([6.0, 0.0, 6.0], [10.0, 1.0, 10.0]),
    ([5.0, 1.0, 5.0], [11.0, 6.0, 11.0]),
    ([6.0, 6.0, 6.0], [10.0, 8.0, 10.0]),
    ([6.0, 8.0, 6.0], [10.0, 9.0, 7.0]),
    ([6.0, 8.0, 9.0], [10.0, 9.0, 10.0]),
    ([6.0, 8.0, 7.0], [7.0, 9.0, 9.0]),
    ([9.0, 8.0, 7.0], [10.0, 9.0, 9.0]),
];

/// **What a cache is buried in, standing in its hole** (`cache`): the
/// owner's "увеличь тайник и замени модель" -- a stack lying in the bottom of
/// a hole as a small thing read as something lost; this is something *put
/// there*, twelve sixteenths across and fourteen tall, so it fills the pit to
/// two sixteenths under the turf and the open hole says from three steps off
/// what is in it.
///
/// * **The bundle**: a hide gathered round its load -- a wide low body, a
///   shoulder drawing in, a neck pinched by a cord, and the hide's ends
///   standing up over the tie, and a strap of the cord down the middle of
///   each side. **The same from all four sides**, and that is a rule
///   rather than a look: a model a quarter turn changes has to turn with the
///   player who put it down (`texture`'s quarter-turn test), and a bundle has
///   no front. Two cords crossing the body at two heights was the first
///   draft and changed under a turn. The hide is the row's sides and top;
///   the cord is its bottom picture (`blocks.toml`).
/// * **The pot**: the crucible's shape -- foot, belly, shoulder, neck -- with
///   a bowl turned over the neck for a lid and the bowl's foot for a knob.
///   The jug's clay on the sides, the lid's darker clay on top.
///
/// **On the texel grid** (`logic::voxel_grid`) and laid out so no two faces
/// pointing the same way share a plane over any area (`model_overlap`): the
/// cord that would have hidden the neck is set a texel above the neck's
/// foot, and each strap stands a texel off the side it runs down. No turn:
/// neither has a front.
pub(crate) fn cache_block(
    at: [f32; 3],
    block: BlockId,
    textures: &crate::engine::texture::FaceLayers,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    let (sky, block_light) = (light & 0x0F, (light >> 4) & 0x0F);
    let top = textures.layer_for_face(block, 0);
    let bottom = textures.layer_for_face(block, 1);
    let side = textures.layer_for_face(block, 2);
    type Part = ([f32; 3], [f32; 3], u8);
    // 0 is the side's picture, 1 the top's, 2 the bottom's (the cord).
    const BUNDLE: [Part; 9] = [
        // The body, wide and low, as a load wrapped in a hide sits.
        ([2.0, 0.0, 2.0], [14.0, 7.0, 14.0], 0),
        // The shoulder, the hide drawing in towards the tie.
        ([3.0, 7.0, 3.0], [13.0, 10.0, 13.0], 0),
        // The neck, pinched.
        ([6.0, 10.0, 6.0], [10.0, 13.0, 10.0], 1),
        // The tie round the neck, a texel above its foot.
        ([5.0, 11.0, 5.0], [11.0, 12.0, 11.0], 2),
        // The hide's ends standing up over the tie.
        ([5.0, 13.0, 5.0], [11.0, 14.0, 11.0], 1),
        // A strap of cord down the middle of each side, standing a texel off
        // the body.
        ([14.0, 1.0, 7.0], [15.0, 6.0, 9.0], 2),
        ([1.0, 1.0, 7.0], [2.0, 6.0, 9.0], 2),
        ([7.0, 1.0, 14.0], [9.0, 6.0, 15.0], 2),
        ([7.0, 1.0, 1.0], [9.0, 6.0, 2.0], 2),
    ];
    const POT: [Part; 6] = [
        // The foot, narrower than the belly.
        ([5.0, 0.0, 5.0], [11.0, 1.0, 11.0], 0),
        // The belly, the widest of it.
        ([2.0, 1.0, 2.0], [14.0, 10.0, 14.0], 0),
        // The shoulder and the neck, drawing in.
        ([3.0, 10.0, 3.0], [13.0, 11.0, 13.0], 0),
        ([5.0, 11.0, 5.0], [11.0, 12.0, 11.0], 0),
        // The bowl turned over the neck for a lid, a texel wider all round...
        ([4.0, 12.0, 4.0], [12.0, 13.0, 12.0], 1),
        // ...and its foot, which is the knob.
        ([7.0, 13.0, 7.0], [9.0, 14.0, 9.0], 1),
    ];
    let parts: &[Part] = if primitive_shared::types::block_kind(block) == primitive_shared::cache::BLOCK_CACHE_POT {
        &POT
    } else {
        &BUNDLE
    };
    for &(from, to, picture) in parts {
        let layer = match picture {
            1 => top,
            2 => bottom,
            _ => side,
        };
        push_box(at, from, to, 0, layer, true, sky, block_light, vertices, indices);
    }
}

/// **A stone mortar** (`mortar`): a foot, a thick floor, four walls round a
/// hollow six sixteenths across and three deep, and the hollow's floor worn
/// dark. The bowl only: what is in it and the pestle are the frame's
/// ([`mortar_moving`]), because both move -- the pestle on every stroke, the
/// contents sinking to paste as it goes -- and a chunk meshed again on every
/// stroke is sixteen thousand cells to move four boxes (the chest lid's
/// argument, `ChunkManager::advance_lids`).
///
/// On the texel grid. No turn: a bowl has no front.
pub(crate) fn mortar_block(
    at: [f32; 3],
    block: BlockId,
    textures: &crate::engine::texture::FaceLayers,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    let (sky, block_light) = (light & 0x0F, (light >> 4) & 0x0F);
    let stone = textures.layer_for_face(block, crate::engine::texture::FACE_EAST);
    let hollow = textures.layer_for_face(block, crate::engine::texture::FACE_BOTTOM);
    const STONE: [([f32; 3], [f32; 3]); 6] = [
        // The foot, narrower than the bowl, as a pecked stone stands.
        ([4.0, 0.0, 4.0], [12.0, 1.0, 12.0]),
        // The floor, the bowl's full width.
        ([3.0, 1.0, 3.0], [13.0, 2.0, 13.0]),
        // The four walls, four sixteenths over the floor: west and east the
        // whole depth, north and south between them, so no two meet face to
        // face. Low, because a mortar is a bowl and not a box -- the first
        // one drawn was seven high and read as a cube with a hole in it.
        ([3.0, 2.0, 3.0], [5.0, 6.0, 13.0]),
        ([11.0, 2.0, 3.0], [13.0, 6.0, 13.0]),
        ([5.0, 2.0, 3.0], [11.0, 6.0, 5.0]),
        ([5.0, 2.0, 11.0], [11.0, 6.0, 13.0]),
    ];
    for (from, to) in STONE {
        push_box(at, from, to, 0, stone, true, sky, block_light, vertices, indices);
    }
    // The hollow's floor, a texel of the darker stone the pounding wore
    // into it: what a mortar looks like from above is that dark round.
    push_box(at, [5.0, 2.0, 5.0], [11.0, 3.0, 11.0], 0, hollow, true, sky, block_light, vertices, indices);
}

/// The eight boxes of an octagonal ring `r` sixteenths from the middle of
/// the cell to its outside, a texel thick, from `y0` to `y1`: four straight
/// walls and four corner steps, each a texel off the next, which on a grid of
/// sixteenths is as round as a tub gets. Turned a quarter, the set of boxes
/// is the set it was (`a_block_turns_when_it_is_placed_exactly_when_turning_it_would_show`):
/// a churn has no front, and a tub that a turn changed would be one the
/// builder's position decided.
///
/// Boxes that touch and never overlap, for the reason the barrel's staves
/// do: two boxes sharing a stretch of one plane is two faces fighting over
/// it (`no_two_faces_of_a_block_model_a_raft_or_an_animal_fight_over_one_plane`).
fn octagon_ring(r: f32, y0: f32, y1: f32) -> [([f32; 3], [f32; 3]); 8] {
    let (c, a, b) = (8.0, r - 2.0, r - 1.0);
    [
        ([c - a, y0, c - r], [c + a, y1, c - b]),
        ([c - a, y0, c + b], [c + a, y1, c + r]),
        ([c - r, y0, c - a], [c - b, y1, c + a]),
        ([c + b, y0, c - a], [c + r, y1, c + a]),
        ([c - b, y0, c - b], [c - a, y1, c - a]),
        ([c + a, y0, c - b], [c + b, y1, c - a]),
        ([c - b, y0, c + a], [c - a, y1, c + b]),
        ([c + a, y0, c + a], [c + b, y1, c + b]),
    ]
}

/// **A plunge churn** (`churn`): a tall round tub, as a dairy's is -- an
/// octagon of staves six sixteenths from the middle at the foot and five
/// at the shoulder, so it narrows toward the top as a tub does, two dark
/// hoops, and a lid with a hole in it for the dasher's staff. Eighteen
/// sixteenths to the lid, an eighth over a block, with the dasher's handle
/// standing another seven over it at rest. The tub only: the dasher and
/// what is in it are the frame's ([`churn_moving`]), for the mortar's
/// reason -- the dasher moves on every stroke, and a chunk meshed again
/// for it would be sixteen thousand cells to move five boxes.
///
/// **Rejected: a square tub open at the top**, which is what it was: a
/// box with a hole in it read as a crate and not as a churn, and a bowl
/// of milk seen from above told nobody what the thing was for. **Rejected
/// too: sixteen-sided rings**, twice the boxes for a roundness a texel
/// grid cannot show. What is in the tub is seen through the lid's hole,
/// which is how a churn is watched; the splash a lid is for is in the
/// drops each stroke throws (`logic::mortar`).
///
/// **Taller than the collider** (`geometry::model_top`, twelve): the lid
/// is not a thing to stand a torch on, and a body that cannot walk through
/// the tub's lower half is as much as it asks.
///
/// Every ring is eight boxes round the outside ([`octagon_ring`]), never
/// one solid octagon: the milk stands in the tub, and a solid body would
/// have it standing in wood.
pub(crate) fn churn_block(
    at: [f32; 3],
    block: BlockId,
    textures: &crate::engine::texture::FaceLayers,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    use primitive_shared::churn::BLOCK_CHURN;
    let (sky, block_light) = (light & 0x0F, (light >> 4) & 0x0F);
    let _ = block;
    let staves = textures.layer_for_face(BLOCK_CHURN, crate::engine::texture::FACE_EAST);
    // Dark, as an iron or a charred-wood hoop is: in the staves' own brown
    // the two rings could not be told from the tub (the first shot of them).
    let hoop = textures.layer_for_face(primitive_shared::types::BLOCK_CHARRED_LOG, crate::engine::texture::FACE_EAST);
    // The floor: an octagon six out, a square and four slabs, the same
    // after a quarter turn.
    const FLOOR: [([f32; 3], [f32; 3]); 5] = [
        ([4.0, 0.0, 4.0], [12.0, 1.0, 12.0]),
        ([4.0, 0.0, 2.0], [12.0, 1.0, 4.0]),
        ([4.0, 0.0, 12.0], [12.0, 1.0, 14.0]),
        ([2.0, 0.0, 4.0], [4.0, 1.0, 12.0]),
        ([12.0, 0.0, 4.0], [14.0, 1.0, 12.0]),
    ];
    // The lid, an octagon five out with the staff's hole, four across, left
    // in the middle: four slabs for the octagon's sides, and round the
    // hole four strips laid as a pinwheel, each along the next one's end
    // (`PINWHEEL`'s reason: a quarter turn carries each onto the next).
    const LID: [([f32; 3], [f32; 3]); 8] = [
        ([5.0, 17.0, 3.0], [11.0, 18.0, 5.0]),
        ([5.0, 17.0, 11.0], [11.0, 18.0, 13.0]),
        ([3.0, 17.0, 5.0], [5.0, 18.0, 11.0]),
        ([11.0, 17.0, 5.0], [13.0, 18.0, 11.0]),
        ([5.0, 17.0, 5.0], [10.0, 18.0, 6.0]),
        ([10.0, 17.0, 5.0], [11.0, 18.0, 10.0]),
        ([6.0, 17.0, 10.0], [11.0, 18.0, 11.0]),
        ([5.0, 17.0, 6.0], [6.0, 18.0, 11.0]),
    ];
    // Stages: the foot, six out, and the shoulder, five out, then the lid.
    let staved = FLOOR.into_iter().chain(octagon_ring(6.0, 1.0, 9.0)).chain(octagon_ring(5.0, 9.0, 17.0)).chain(LID);
    for (from, to) in staved {
        push_box(at, from, to, 0, staves, true, sky, block_light, vertices, indices);
    }
    // Two hoops, a texel proud of the staves: round the foot and round the
    // shoulder, where a cooper drives them.
    for (r, y) in [(7.0_f32, 2.0_f32), (6.0, 12.0)] {
        for (from, to) in octagon_ring(r, y, y + 1.0) {
            push_box(at, from, to, 0, hoop, true, sky, block_light, vertices, indices);
        }
    }
}

/// **What is in a churn, and its dasher** (`churn`), drawn by the frame
/// over the tub the chunk draws ([`churn_block`]).
///
/// * **Milk** stands two sixteenths a milking over the floor, white. As it
///   is churned (`worked`, the strokes counted against those it wants)
///   flecks of yellow gather on it, a fleck a quarter of the way, so the
///   butter is seen coming before it has.
/// * **Butter come**: the surface goes the thin grey-green of buttermilk
///   and the butter floats on it in lumps, a lump a pat.
/// * **Buttermilk** alone once the butter is lifted.
/// * **The dasher**, a staff with a cross at its foot, standing in the
///   middle with its handle eight sixteenths over the rim, `drop` cells
///   down from there on a stroke (`logic::mortar::dasher_drop`). Its
///   boxes are on the grid in its own frame and where it is is not, for
///   the pestle's reason: a dasher that moved a texel at a time would
///   judder down the tub.
/// * **The surface heaves with the stroke**, half a texel at the bottom of
///   it: the milk the cross shoves up round the staff.
#[allow(clippy::too_many_arguments)]
pub(crate) fn churn_moving(
    at: [f32; 3],
    block: BlockId,
    worked: f32,
    drop: f32,
    textures: &crate::engine::texture::FaceLayers,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    use primitive_shared::churn::{contents, Stage, BLOCK_BUTTER, BLOCK_CHURN_FULL};
    use primitive_shared::types as t;
    let (sky, block_light) = (light & 0x0F, (light >> 4) & 0x0F);
    let butter = textures.layer_for_face(BLOCK_BUTTER, crate::engine::texture::FACE_TOP);
    if let Some(c) = contents(block) {
        // Eight over the old floor: the tub is seen through the lid's hole,
        // and a surface at the bottom of a tub eighteen high is a hole in the
        // dark. One milking stands ten up, four stand sixteen, a texel under
        // the lid.
        let level = 8.0 + 2.0 * f32::from(c.measures);
        let surface = match c.stage {
            Stage::Milk => textures.layer_for_face(BLOCK_CHURN_FULL, crate::engine::texture::FACE_TOP),
            // The whey's thin green-white: buttermilk is what whey is to
            // a cheese, the milk with its best taken out.
            Stage::Come | Stage::Buttermilk => textures.layer_for_face(t::BLOCK_BARREL_WHEY, crate::engine::texture::FACE_BOTTOM),
        };
        let heave = 0.5 / 16.0 * (drop / crate::logic::mortar::DASHER_TRAVEL);
        let lifted = [at[0], at[1] + heave, at[2]];
        push_box(lifted, [5.0, 1.0, 5.0], [11.0, level, 11.0], 0, surface, true, sky, block_light, vertices, indices);
        // Where the lumps float: round the staff, never on it, and in the
        // lid's hole where they are seen.
        const SPOTS: [(f32, f32); 4] = [(6.0, 6.0), (9.0, 6.0), (6.0, 9.0), (9.0, 9.0)];
        let flecks = match c.stage {
            Stage::Milk => (worked.clamp(0.0, 1.0) * 4.0).floor() as usize,
            _ => 0,
        };
        for &(x, z) in SPOTS.iter().take(flecks) {
            push_box(lifted, [x, level, z], [x + 1.0, level + 1.0, z + 1.0], 0, butter, true, sky, block_light, vertices, indices);
        }
        if c.stage == Stage::Come {
            let pats = primitive_shared::churn::butter_from(c.measures) as usize;
            for &(x, z) in SPOTS.iter().take(pats.max(1) * 2) {
                push_box(lifted, [x, level, z], [x + 2.0, level + 1.0, z + 1.0], 0, butter, true, sky, block_light, vertices, indices);
            }
        }
    }
    // The dasher: a cross of two bars at its foot (one whole, the other in
    // two halves either side of it, so no two tops lie in one plane), a
    // staff up through the lid's hole, and a T of a handle on top of it --
    // in two arms either side of the staff for the same reason. Peeled
    // wood, as a dasher is whittled from a pole. It was the planks' top
    // once, and at two texels a side what a staff showed of it was the dark
    // seam between boards: the handle came out black-edged, like a charred
    // stick (the owner: "another texture on the handle"). At rest the handle
    // stands seven over the lid; at the bottom of a stroke
    // (`DASHER_TRAVEL`) it is still a texel clear of it.
    let wood = textures.layer_for_face(t::BLOCK_STRIPPED_LOG, crate::engine::texture::FACE_EAST);
    let moved = [at[0], at[1] + 8.0 / 16.0 - drop, at[2]];
    const DASHER: [([f32; 3], [f32; 3]); 6] = [
        ([6.0, 0.0, 7.0], [10.0, 1.0, 9.0]),
        ([7.0, 0.0, 6.0], [9.0, 1.0, 7.0]),
        ([7.0, 0.0, 9.0], [9.0, 1.0, 10.0]),
        ([7.0, 1.0, 7.0], [9.0, 17.0, 9.0]),
        ([5.0, 15.0, 7.0], [7.0, 17.0, 9.0]),
        ([9.0, 15.0, 7.0], [11.0, 17.0, 9.0]),
    ];
    for (from, to) in DASHER {
        push_box(moved, from, to, 0, wood, true, sky, block_light, vertices, indices);
    }
}

/// **A spit's forked sticks** (`spit`): one each side of the fire, driven
/// into the ground **outside the ring**, a fork of two prongs at the top of
/// each that the pole rests in. The sticks only: the pole and the piece on
/// it turn, and are the frame's ([`spit_moving`]).
///
/// **Overhanging the cell**, a texel and a half past its west and east
/// sides (the churn's lid is the same arrangement upward): the sticks stand
/// in the neighbouring cells' air, on the ground the fire's own cell
/// stands on (sixteen down), with the pole across the middle of the fire
/// between them. They were drawn at three and twelve sixteenths, then at
/// one and fourteen, and both times the posts stood in the ring's stones and
/// in the flames: "the legs are right in the fire". What a neighbour holds
/// is the drawing's to overlap and nobody's to prevent -- a spit set up
/// beside a wall has a post in the wall, as a torch's flame is drawn over a
/// fence -- so placing one asks for no free cells beside the fire
/// (`spit::stands_over`), and the collider stays inside the cell
/// (`geometry::model_footprint`): nobody is stopped by a post they could
/// walk round.
///
/// The fork is two prongs either side of the pole in the north-south
/// direction, so the pole lies in the notch between them, and no face of
/// the pole shares a plane with a face of a prong that looks the same way.
pub(crate) fn spit_block(
    at: [f32; 3],
    textures: &crate::engine::texture::FaceLayers,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    use primitive_shared::types as t;
    let (sky, block_light) = (light & 0x0F, (light >> 4) & 0x0F);
    let bark = textures.layer_for_face(t::BLOCK_LOG, crate::engine::texture::FACE_EAST);
    const STICKS: [([f32; 3], [f32; 3]); 6] = [
        ([-3.0, -16.0, 7.0], [-1.0, 4.0, 9.0]),
        ([-3.0, 4.0, 6.0], [-1.0, 9.0, 7.0]),
        ([-3.0, 4.0, 9.0], [-1.0, 9.0, 10.0]),
        ([17.0, -16.0, 7.0], [19.0, 4.0, 9.0]),
        ([17.0, 4.0, 6.0], [19.0, 9.0, 7.0]),
        ([17.0, 4.0, 9.0], [19.0, 9.0, 10.0]),
    ];
    for (from, to) in STICKS {
        push_box(at, from, to, 0, bark, true, sky, block_light, vertices, indices);
    }
}

/// The roast's picture for a side `heat` of the way to charred (in 255ths,
/// as `ServerMessage::Roasting` carries it): raw under a quarter, browned
/// to a half (done is half the char, `spit::CHAR_AT`), done to the char,
/// and black at it. The four pictures ride on the spit's own faces
/// (`blocks.toml`).
fn roast_layer(heat: u8, textures: &crate::engine::texture::FaceLayers) -> u32 {
    use crate::engine::texture::{FACE_BOTTOM, FACE_EAST, FACE_TOP};
    use primitive_shared::spit::{BLOCK_SPIT, BLOCK_SPIT_LOADED};
    match heat {
        0..=63 => textures.layer_for_face(BLOCK_SPIT, FACE_TOP),
        64..=127 => textures.layer_for_face(BLOCK_SPIT, FACE_EAST),
        128..=254 => textures.layer_for_face(BLOCK_SPIT, FACE_BOTTOM),
        255 => textures.layer_for_face(BLOCK_SPIT_LOADED, FACE_TOP),
    }
}

/// **The spit's pole, and the piece on it, turned `angle` radians** about
/// the pole (`logic::spit`), drawn by the frame over the sticks the chunk
/// draws ([`spit_block`]).
///
/// **Each of the piece's four long faces is one side of the roast**, in the
/// colour of the heat it has had (`sides`, as heard): the face that is down
/// at no turn is side 0, and a quarter turn brings the next one down -- the
/// south face, then the top, then the north -- so the side that was facing
/// the fire is the side that browned, wherever it has been turned to since.
/// The two ends are the roast's middling colour. A fish, a joint of fowl
/// or of hare is a small piece; a haunch, a bear's haunch or a rack of ribs
/// a big one.
#[allow(clippy::too_many_arguments)]
pub(crate) fn spit_moving(
    at: [f32; 3],
    block: BlockId,
    sides: [u8; 4],
    angle: f32,
    textures: &crate::engine::texture::FaceLayers,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    use crate::engine::texture::{FACE_BOTTOM, FACE_EAST, FACE_NORTH, FACE_SOUTH, FACE_TOP, FACE_WEST};
    use primitive_shared::types as t;
    let (sky, block_light) = (light & 0x0F, (light >> 4) & 0x0F);
    // The pole is two by two about its axis, six sixteenths up the cell,
    // which the piece turns round: the middle of the fire's flames, a
    // forearm over the ring.
    let swing = Swing { axis: 0, pivot: [0.0, 6.0 / 16.0, 0.5], angle };
    let bark = textures.layer_for_face(t::BLOCK_LOG, crate::engine::texture::FACE_EAST);
    // The pole, peeled green wood, from fork to fork, its ends in the notches.
    push_box_moved(at, [-2.0, 5.0, 7.0], [18.0, 7.0, 9.0], 0, Some(swing), [bark; 6], true, sky, block_light, 0, 0, vertices, indices);
    let Some(piece) = primitive_shared::spit::piece(block) else { return };
    let raw = primitive_shared::spit::PIECES[piece].raw;
    let big = matches!(t::block_kind(raw), t::BLOCK_RAW_MEAT | t::BLOCK_BEAR_MEAT | t::BLOCK_WOLF_MEAT | t::BLOCK_RIBS);
    // **The piece is shaped, not a brick**: a haunch is a spindle -- a
    // knuckle, a fat belly, a shoulder, a shank -- and a fish a head, a deep
    // body and a tail, each a box on the pole's axis. The haunch's
    // silhouette swells and narrows along the pole and from above, so from
    // no side is it one rectangle (the first one was eight by eight by six
    // and read as a brick). Boxes touching on x and never overlapping, so
    // the pole is the only thing through them, and none the pole's own size
    // (a face in the pole's plane is a face fighting it). Every box wears
    // the same four heats on the same four faces, so the turn of the piece
    // is the turn of its sides. **A haunch fills the span between the
    // posts**: eight long and eight round it looked a scrap of meat once the
    // posts stood outside the ring, twenty apart (the owner: "the haunch
    // bigger"); eleven long and twelve round filled the whole span and was
    // a lump ("a little smaller"), so it is ten long and nine to ten round,
    // its ends a texel and a half thinner than the old ones. Half texels on
    // the round so the knuckle and the shank stand centred on the pole
    // without a face in the pole's planes (five and seven up, seven and
    // nine across).
    const HAUNCH: [([f32; 3], [f32; 3]); 4] = [
        ([4.0, 3.5, 5.5], [6.0, 8.5, 10.5]),
        ([6.0, 1.5, 3.5], [9.0, 10.5, 12.5]),
        ([9.0, 2.5, 3.0], [12.0, 9.5, 13.0]),
        ([12.0, 3.5, 5.5], [14.0, 8.5, 10.5]),
    ];
    const FISH: [([f32; 3], [f32; 3]); 4] = [
        ([5.0, 4.0, 6.0], [6.0, 8.0, 10.0]),
        ([6.0, 3.0, 6.0], [9.0, 9.0, 10.0]),
        ([9.0, 4.0, 6.0], [11.0, 8.0, 10.0]),
        ([11.0, 3.0, 7.0], [12.0, 9.0, 9.0]),
    ];
    let boxes: &[([f32; 3], [f32; 3])] = if big { &HAUNCH } else { &FISH };
    let middling = (sides.iter().map(|&s| u32::from(s)).sum::<u32>() / 4) as u8;
    let mut layers = [0u32; 6];
    layers[FACE_BOTTOM] = roast_layer(sides[0], textures);
    layers[FACE_SOUTH] = roast_layer(sides[1], textures);
    layers[FACE_TOP] = roast_layer(sides[2], textures);
    layers[FACE_NORTH] = roast_layer(sides[3], textures);
    layers[FACE_EAST] = roast_layer(middling, textures);
    layers[FACE_WEST] = roast_layer(middling, textures);
    for &(from, to) in boxes {
        push_box_moved(at, from, to, 0, Some(swing), layers, true, sky, block_light, 0, 0, vertices, indices);
    }
}

/// Where the pestle is this frame: how far its foot has moved from where it
/// rests, in cells, and how far it leans, in radians about the north-south
/// axis (negative toward the east rim).
/// See `logic::mortar::pestle_pose`, which eases it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PestlePose {
    pub offset: [f32; 3],
    pub lean: f32,
}

impl PestlePose {
    /// Left in the bowl the way a pestle is left: its end on the floor of
    /// the hollow, its shaft against the east rim a third of a right angle
    /// off upright (0.58 rad, 33 degrees), the handle out over the rim.
    pub const REST: PestlePose = PestlePose { offset: [0.0; 3], lean: -0.58 };
}

/// **What is in a mortar, and its pestle** (`mortar`), drawn by the frame
/// over the bowl the chunk draws ([`mortar_block`]).
///
/// * **Raw handfuls** are a heap of what they are -- leaves for the herbs and
///   the flowers, the rusty stone's own face, charcoal, bark -- higher for
///   each handful, with the flowers' colour in a few petals on top.
/// * **As it is pounded** (`ground`, 0 to 1, the strokes counted against
///   those it wants) the heap sinks and the paste rises under it, in the
///   paste's own picture -- so the colour comes up through the leaves the
///   way it does in a real bowl, and the last stroke leaves paste alone.
/// * **The pestle**, a head and a shaft of a paler stone, leaning on the
///   rim at rest and going round and down on a stroke (`pose`). Its boxes
///   are on the grid in its own frame; where its foot is and how far it
///   leans are not, because a pestle that moved a texel at a time would
///   stutter round the bowl.
#[allow(clippy::too_many_arguments)]
pub(crate) fn mortar_moving(
    at: [f32; 3],
    block: BlockId,
    ground: f32,
    pose: PestlePose,
    textures: &crate::engine::texture::FaceLayers,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    use primitive_shared::mortar::{contents, GRINDS};
    use primitive_shared::types as t;
    let (sky, block_light) = (light & 0x0F, (light >> 4) & 0x0F);
    // The floor the contents and the pestle stand on: the hollow's, three
    // sixteenths up.
    let mut floor = 3.0_f32;
    if let Some(c) = contents(block) {
        let grind = GRINDS[c.grind];
        let ground = if c.ground { 1.0 } else { ground.clamp(0.0, 1.0) };
        let count = c.count as f32;
        // The paste: half a texel a handful and one more, as much of it as
        // is pounded. A wet paste is lower than the heap it was.
        let paste_top = floor + ((count * 0.5 + 1.0) * ground).round();
        if paste_top > floor {
            let paste = textures.layer_for_face(grind.paste, crate::engine::texture::FACE_TOP);
            push_box(at, [5.0, floor, 5.0], [11.0, paste_top, 11.0], 0, paste, true, sky, block_light, vertices, indices);
            floor = paste_top;
        }
        // The heap of what is still whole, sinking as it goes.
        let heap = ((count * 0.75 + 1.0) * (1.0 - ground)).round();
        if heap >= 1.0 {
            let raw = match t::block_kind(grind.raw) {
                t::BLOCK_RUSTY_STONE => textures.layer_for_face(t::BLOCK_RUSTY_STONE, crate::engine::texture::FACE_TOP),
                t::BLOCK_COAL => textures.layer_for_face(t::BLOCK_CHARCOAL_PILE, crate::engine::texture::FACE_TOP),
                t::BLOCK_WILLOW_BARK => textures.layer_for_face(t::BLOCK_LOG, crate::engine::texture::FACE_EAST),
                // Leaves and petals: the green of cut stems, which the
                // leaf litter (an autumn floor, brown) was not.
                _ => textures.layer_for_face(t::BLOCK_GRASS, crate::engine::texture::FACE_TOP),
            };
            let base = (heap - 1.0).max(1.0);
            push_box(at, [5.0, floor, 5.0], [11.0, floor + base, 11.0], 0, raw, true, sky, block_light, vertices, indices);
            if heap > base {
                push_box(at, [6.0, floor + base, 6.0], [10.0, floor + heap, 10.0], 0, raw, true, sky, block_light, vertices, indices);
            }
            // A flower's colour, in petals on the top of the heap, while there
            // is a heap for them to be on.
            let petals = matches!(
                t::block_kind(grind.raw),
                t::BLOCK_CORNFLOWER | t::BLOCK_POPPY | t::BLOCK_HEATHER
            );
            if petals && ground < 0.6 {
                let petal = textures.layer_for_face(grind.paste, crate::engine::texture::FACE_TOP);
                let top = floor + heap;
                for (x, z) in [(6.0, 7.0), (8.0, 6.0), (8.0, 9.0)].into_iter().take(c.count as usize + 1) {
                    push_box(at, [x, top, z], [x + 1.0, top + 1.0, z + 1.0], 0, petal, true, sky, block_light, vertices, indices);
                }
            }
            floor += heap;
        }
    }
    // **The pestle: a slim shaft and a thicker grinding end**, ten and a
    // half sixteenths long -- a pestle's shape, not a club's. The end is
    // three across and two and a half high on a rounded tip two across; the
    // shaft two across above it. The first two drawn were a block as wide as
    // the hollow on a post, standing in the middle of the bowl, and read as
    // a bone or a little figure stood in it ("не пест"). Written standing on
    // its foot at the middle of the cell and leaned about that foot.
    //
    // **Off the texel grid, on purpose** (`push_box_as_written`): a shaft two
    // across and an end three across cannot share a middle on whole
    // sixteenths, and a pestle whose shaft rose from one side of its end was
    // the club again. It is a thing that moves and leans, so no face of it is
    // on the grid in the world anyway.
    //
    // **Granite**, a stone with its own grain against the bowl's plain grey:
    // a pestle of the bowl's own stone vanished into it in every picture, and
    // it is the thing that moves. It was sandstone, warm and pale, and the
    // owner read it as wood or bone ("пестик сделай из камня"); granite is
    // what pestles were knocked out of, and it is stone at a glance.
    let pestle = textures.layer_for_face(t::BLOCK_GRANITE, crate::engine::texture::FACE_EAST);
    // Its foot rests half a texel east of the middle, so leaning east its
    // shaft lies against the east rim and its handle stands out over it.
    let foot = [8.5 / 16.0 + pose.offset[0], floor / 16.0 + pose.offset[1], 8.0 / 16.0 + pose.offset[2]];
    let swing = Swing { axis: 2, pivot: [8.0 / 16.0, 0.0, 8.0 / 16.0], angle: pose.lean };
    let moved = [at[0] + foot[0] - 8.0 / 16.0, at[1] + foot[1], at[2] + foot[2] - 8.0 / 16.0];
    const PESTLE: [([f32; 3], [f32; 3]); 3] = [
        // The rounded tip that does the crushing...
        ([7.0, 0.0, 7.0], [9.0, 0.5, 9.0]),
        // ...the grinding end over it...
        ([6.5, 0.5, 6.5], [9.5, 3.0, 9.5]),
        // ...and the shaft, the hand's.
        ([7.0, 3.0, 7.0], [9.0, 10.5, 9.0]),
    ];
    for (from, to) in PESTLE {
        push_box_as_written(moved, from, to, 0, Some(swing), [pestle; 6], true, sky, block_light, 0, 0, vertices, indices);
    }
}

/// **An ostrich's scrape**: a ring of kicked-up sand round a hollow, and in
/// it the eggs that are left (`types::eggs_in_nest`), each as big as a
/// person's two fists -- which is what makes five of them a find and one of
/// them a meal for a camp.
///
/// On the texel grid, two sixteenths tall, the twig nest's row: the rim is
/// four bars round a floor that sits inside them (no two faces in a plane),
/// and the eggs stand on the floor, each a block of shell a texel narrower at
/// the top. Laid out in a ring in the order they are taken, so the scrape
/// empties from one side and a half-robbed nest reads as one.
pub(crate) fn ostrich_nest_block(
    at: [f32; 3],
    block: BlockId,
    textures: &crate::engine::texture::FaceLayers,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    let (sky, block_light) = (light & 0x0F, (light >> 4) & 0x0F);
    let sand = textures.layer_for_face(block, 0);
    const RIM: [([f32; 3], [f32; 3]); 4] = [
        ([1.0, 0.0, 1.0], [15.0, 2.0, 3.0]),
        ([1.0, 0.0, 13.0], [15.0, 2.0, 15.0]),
        ([1.0, 0.0, 3.0], [3.0, 2.0, 13.0]),
        ([13.0, 0.0, 3.0], [15.0, 2.0, 13.0]),
    ];
    for (from, to) in RIM {
        push_box(at, from, to, 0, sand, true, sky, block_light, vertices, indices);
    }
    push_box(at, [3.0, 0.0, 3.0], [13.0, 1.0, 13.0], 0, sand, true, sky, block_light, vertices, indices);
    let shell = textures.layer_for_face(primitive_shared::types::BLOCK_OSTRICH_EGG, 0);
    // Where the eggs lie, by the corner of each one's foot: a ring of four
    // and one in the middle, which is the last taken.
    const EGGS: [[f32; 2]; 5] = [[4.0, 4.0], [9.0, 4.0], [4.0, 9.0], [9.0, 9.0], [6.0, 6.0]];
    let eggs = usize::from(primitive_shared::types::eggs_in_nest(block)).min(EGGS.len());
    for &[x, z] in EGGS.iter().take(eggs) {
        // The middle one sits a texel up on the others' shoulders' height so
        // its sides are clear of theirs; the ring sits on the floor.
        let foot = if (x, z) == (6.0, 6.0) { 2.0 } else { 1.0 };
        push_box(at, [x, foot, z], [x + 3.0, foot + 3.0, z + 3.0], 0, shell, true, sky, block_light, vertices, indices);
        push_box(at, [x + 1.0, foot + 3.0, z + 1.0], [x + 2.0, foot + 4.0, z + 2.0], 0, shell, true, sky, block_light, vertices, indices);
    }
}

/// A water barrel: four walls of staves, two hoops standing proud of
/// them, and -- when there is any -- the water inside, at its level.
///
/// **Walls and no lid**, because the water is the point of the thing: a
/// player who pours a jug in has to see the level come up, or the barrel
/// is a chest without a window and "is it full" is a question answered
/// by trying. Each jug raises the surface twelve sixteenths over
/// `types::BARREL_JUGS`, from the floor to two below the rim.
///
/// **The walls wear their whole picture** (`cropped: false`) and the
/// hoops a crop of theirs. A crop takes the corner of a picture, and the
/// staves are not a corner of anything: `barrel_side.png` is one drawing
/// of staves and bands made for exactly this face, so the painted bands
/// sit under the hoop boxes on every wall whatever its width. The boxes
/// are what make a band catch light as an edge instead of reading as a
/// stripe.
///
/// The long walls run the full width and the short ones fit between
/// them, so no two walls share a plane; the hoops are four boxes a ring
/// for the same reason.
pub(crate) fn barrel_block(
    at: [f32; 3],
    block: BlockId,
    textures: &crate::engine::texture::FaceLayers,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    use primitive_shared::types::{barrel_contents, BARREL_JUGS, BLOCK_WATER};

    let (sky, block_light) = (light & 0x0F, (light >> 4) & 0x0F);
    let hoop = textures.layer_for_face(block, 0);
    let staves = textures.layer_for_face(block, 2);
    const FLOOR: ([f32; 3], [f32; 3]) = ([3.5, 0.0, 3.5], [12.5, 1.0, 12.5]);
    const WALLS: [([f32; 3], [f32; 3]); 4] = [
        ([2.0, 0.0, 2.0], [14.0, 14.0, 3.5]),
        ([2.0, 0.0, 12.5], [14.0, 14.0, 14.0]),
        ([2.0, 0.0, 3.5], [3.5, 14.0, 12.5]),
        ([12.5, 0.0, 3.5], [14.0, 14.0, 12.5]),
    ];
    // Where the two bands start, in sixteenths, a sixteenth and a half
    // tall each: a quarter of the way up and three quarters. They match
    // rows 11-12 and 3-4 of `barrel_side.png`, which is drawn to them.
    const HOOPS: [f32; 2] = [2.5, 10.0];
    const HOOP_HEIGHT: f32 = 1.5;

    push_box(at, FLOOR.0, FLOOR.1, 0, staves, true, sky, block_light, vertices, indices);
    for (from, to) in WALLS {
        push_box(at, from, to, 0, staves, false, sky, block_light, vertices, indices);
    }
    for low in HOOPS {
        let high = low + HOOP_HEIGHT;
        let ring: [([f32; 3], [f32; 3]); 4] = [
            ([1.5, low, 1.5], [14.5, high, 2.0]),
            ([1.5, low, 14.0], [14.5, high, 14.5]),
            ([1.5, low, 2.0], [2.0, high, 14.0]),
            ([14.0, low, 2.0], [14.5, high, 14.0]),
        ];
        for (from, to) in ring {
            push_box(at, from, to, 0, hoop, true, sky, block_light, vertices, indices);
        }
    }

    // **Grain at its level, on the water's scale**: a jug of wheat raises
    // the heap as far as a jug of water raises the surface, because both
    // are counted in the same jugs (`types::BARREL_JUGS`). Its picture is
    // the barrel's own bottom face (see `blocks.toml`), so the three grains
    // are three rows of the table and not a match on kinds here.
    // The dairy's barrels draw their milk, curd or whey the way grain is
    // drawn: the block's own bottom picture at the level (`dairy::level`).
    let dairy = primitive_shared::dairy::level(block);
    let (jugs, contents) = match primitive_shared::types::barrel_goods(block) {
        Some((_, jugs)) => (jugs, textures.layer_for_face(block, 1)),
        None if dairy.is_some() => (dairy.unwrap_or(0), textures.layer_for_face(block, 1)),
        None => (
            barrel_contents(block).map_or(0, |(_, jugs)| jugs),
            textures.layer_for_face(BLOCK_WATER, 0),
        ),
    };
    if jugs > 0 {
        let surface = 1.0 + 12.0 * jugs.min(BARREL_JUGS) as f32 / BARREL_JUGS as f32;
        push_box(
            at,
            [3.5, 1.0, 3.5],
            [12.5, surface, 12.5],
            0,
            contents,
            true,
            sky,
            block_light,
            vertices,
            indices,
        );
    }
}

/// A piece of an experimental tree: a square post of bark as wide as the
/// piece is, and an arm out to every piece of branch beside it.
///
/// **The boxes are `branch::wood_boxes`, the ones the collider walks into**,
/// and everything about their shape is argued there: which way the post runs,
/// why an arm is the thinner piece's width, why an arm between two upright
/// posts runs their height (`two_columns_of_trunk_leave_no_hole_in_the_seam_between_them`),
/// and which faces are buried and not drawn. The shape used to be worked out
/// here and nowhere else, and a bough was walked into as its whole cell while
/// a twig was walked through: "добавь коллизию веткам".
/// `a_piece_of_branch_is_drawn_exactly_where_it_is_walked_into` keeps the two
/// from parting again.
///
/// `joins` is what `branch::joins` reads off the cells round the piece; a
/// piece drawn with no world round it is given them by hand.
///
/// **Cover nothing.** The table rows say opacity zero for both pieces, so
/// `cover_table` gives them nothing and the ground and leaves round a
/// trunk keep every face -- see `a_piece_of_branch_hides_no_face_of_its_neighbours`.
///
/// Bark is the log's side -- the oak's, a birch's for a piece in birch bark
/// (`types::birch_branch`), a palm's own for a palm -- cut (`FINE_UV_BIT`) to
/// each face's width: a post four sixteenths wide wears four texels of bark,
/// not the whole picture squeezed into it.
pub(crate) fn branch_block(
    at: [f32; 3],
    block: BlockId,
    joins: BranchJoins,
    textures: &crate::engine::texture::FaceLayers,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    let (sky, block_light) = (light & 0x0F, (light >> 4) & 0x0F);
    // A palm wears its own ringed bark, and every other piece the side of its
    // wood's log (`types::piece_log`: a birch's white bark, a fir's red-brown
    // -- the log's own picture, no new layer).
    let wood = if primitive_shared::types::block_kind(block) == primitive_shared::types::BLOCK_PALM_TRUNK {
        primitive_shared::types::BLOCK_PALM_TRUNK
    } else {
        primitive_shared::types::piece_log(block).unwrap_or(primitive_shared::types::BLOCK_LOG)
    };
    let bark = textures.layer_for_face(wood, 2);
    for piece in primitive_shared::branch::wood_boxes(block, joins) {
        push_box_open(at, piece.from, piece.to, 0, bark, true, sky, block_light, piece.open, vertices, indices);
    }
}

/// What `branch_block` draws a piece of branch from: how wide the wood across
/// each face is (`None` where there is none), and for each face whether that
/// wood goes on past this post's two ends, `[plus, minus]` along the post.
pub(crate) type BranchJoins = (primitive_shared::branch::Joins, primitive_shared::branch::Beside);

/// Nothing beside a piece goes on anywhere: a piece drawn outside the world,
/// in a hand or a test.
pub(crate) const ALONE: primitive_shared::branch::Beside = primitive_shared::branch::ALONE;

/// One cell of a palm's trunk, as the slices `palm::trunk_slices` finds along
/// its course -- the leaning line the steps are read back into, see
/// `palm::PalmCourse` for why.
///
/// **The same slices `geometry::for_each_block_box` collides.** The course
/// used to live here and nowhere else, and the collider kept taking every
/// piece as its whole cell: a player walked into air beside the bark and
/// through the part of it that leaned out over the sand. One computation in
/// `primitive_shared` is what keeps the two from parting again, and
/// `a_palm_trunk_is_drawn_exactly_where_it_is_walked_into` holds them to it.
///
/// **Each slice is moved, not cut from a moved picture.** The box is centred in
/// its own frame and `at` carries the offset, so every slice wears the same
/// columns of bark and the grain follows the lean -- and a slice pushed half a
/// cell out does not ask `with_fine_uv` for a place left of the picture, which
/// it would clamp into a smear.
fn palm_trunk_block(
    at: [f32; 3],
    block: BlockId,
    near: impl Fn(i32, i32, i32) -> BlockId,
    textures: &crate::engine::texture::FaceLayers,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    use primitive_shared::types::{block_kind, is_palm_crown, BLOCK_PALM_TRUNK};
    let (sky, block_light) = (light & 0x0F, (light >> 4) & 0x0F);
    let bark = textures.layer_for_face(BLOCK_PALM_TRUNK, 2);
    // **The cut end (`palm_top.png`) only where the trunk ends.** Three places
    // for it were weighed:
    //
    // * *Every slice's top and bottom.* A leaning trunk shows a sliver of each
    //   slice's top at every step of its lean, and the palm came out banded
    //   like a stack of coins.
    // * *Whatever face of the cell has no trunk over it.* The lower piece of a
    //   step has air over it and bark going on sideways, half way up: its top
    //   is a join, and it would have worn a cut.
    // * **The cell's own floor and ceiling, with nothing of the palm past them
    //   (chosen).** A slice that reaches the top of its cell is the run's top
    //   there, because the lower piece of a step stops at half height
    //   (`palm::PalmCourse`); and "nothing of the palm" counts the crown, so a
    //   living palm is not cut under its heart. What is left is the root, the
    //   top of a palm whose crown was taken, and both sides of a piece broken
    //   out of it -- `a_palm_trunk_shows_its_cut_end_only_where_nothing_of_the_palm_goes_on`.
    let goes_on = |dy: i32| {
        let next = near(0, dy, 0);
        block_kind(next) == BLOCK_PALM_TRUNK || is_palm_crown(next)
    };
    let top = if goes_on(1) { bark } else { textures.layer_for_face(BLOCK_PALM_TRUNK, 0) };
    let bottom = if goes_on(-1) { bark } else { textures.layer_for_face(BLOCK_PALM_TRUNK, 1) };
    for slice in primitive_shared::palm::trunk_slices(block, &near) {
        let (lo, hi) = (8.0 - slice.half_width * 16.0, 8.0 + slice.half_width * 16.0);
        let [ox, oz] = slice.offset;
        let mut layers = [bark; 6];
        if slice.top >= 1.0 {
            layers[0] = top;
        }
        if slice.bottom <= 0.0 {
            layers[1] = bottom;
        }
        push_box_faces(
            [at[0] + ox, at[1], at[2] + oz],
            [lo, slice.bottom * 16.0, lo],
            [hi, slice.top * 16.0, hi],
            0,
            layers,
            true,
            sky,
            block_light,
            0,
            vertices,
            indices,
        );
    }
}

/// Which length of its frond a cell of a palm's crown holds. See `CrownPart`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FrondLength {
    /// Out of the heart: the trunk's top piece is under it on the inside.
    Root,
    /// The rest of the rise, level with the root.
    Middle,
    /// The drooping end, one lower than the length inside it.
    Tip,
}

/// **What one cell of a palm's crown is**, read off the cells round it.
///
/// A crown was a flat star of leaf cubes, and the player's word for it was
/// "странная": from the sea a palm was a green slab on a pole. A frond is a
/// long leaf that rises out of the top of the trunk and droops, and to draw
/// one a cell has to know which way its frond runs and how far along it the
/// cell is -- which the id does not say.
///
/// Three ways to say it were weighed:
///
/// * *A heading in the variant.* Eight headings fill its three bits, and the
///   picked frond already spends a value (`types::BLOCK_PALM_FRONDS_PICKED`);
///   the heading would have to be taught to growth, felling and the list of
///   ids the anti-cheat believes, for a picture.
/// * *Walking to the trunk.* The top piece is up to three columns from a tip,
///   and the mesher's padding holds one: a crown over a chunk seam would have
///   drawn the fronds on the far side pointing nowhere.
/// * **Read off the neighbours (chosen).** Every cell of the star the
///   generator grows (`worldgen::palm_cells`) can tell what it is from the
///   cells beside it. Over the trunk is the heart; level with the trunk's top
///   piece and beside it hangs a bunch of coconuts, or the stalk one was picked
///   from. Anything else leans away from the crown cells level with it and one
///   above, and from trunk at any of the three levels; it is the root of its
///   frond if the trunk is under it on the inside, the tip if its frond goes
///   on one level up on the inside, and the middle otherwise. Crown cells one
///   level *down* are not counted: a middle length's own tip is outward and
///   below it, and a bunch of coconuts is inward and below, and with one of
///   the diagonals bare -- as the generator grew one, and as a player can
///   still break one off -- either was enough to turn it towards a corner.
///   `a_palm_crown_reads_each_frond_off_the_cells_round_it` holds every palm
///   the generator can grow to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CrownPart {
    /// Over the top of the trunk, where every frond starts.
    Heart,
    /// Beside the top of the trunk and level with it. `away` is the side
    /// away from the trunk.
    Bunch { away: (i32, i32) },
    /// A length of one frond: which of eight ways it runs out of the heart.
    Frond { heading: (i32, i32), length: FrondLength },
    /// A crown cell with nothing of its crown round it.
    Stray,
}

/// See `CrownPart`. `near` is the block at an offset from the cell: at most
/// one away on every axis.
pub(crate) fn crown_part(near: impl Fn(i32, i32, i32) -> BlockId) -> CrownPart {
    use primitive_shared::types::{block_kind, BLOCK_PALM_COCONUTS, BLOCK_PALM_FRONDS, BLOCK_PALM_TRUNK};
    const SIDES: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];
    let trunk = |dx: i32, dy: i32, dz: i32| block_kind(near(dx, dy, dz)) == BLOCK_PALM_TRUNK;
    let crown = |dx: i32, dy: i32, dz: i32| matches!(block_kind(near(dx, dy, dz)), BLOCK_PALM_FRONDS | BLOCK_PALM_COCONUTS);
    if trunk(0, -1, 0) {
        return CrownPart::Heart;
    }
    if let Some((sx, sz)) = SIDES.into_iter().find(|&(sx, sz)| trunk(sx, 0, sz)) {
        return CrownPart::Bunch { away: (-sx, -sz) };
    }
    // Away from the trunk, weighed three to a crown cell's one: the trunk is
    // the one neighbour that is never a broken-off diagonal or a picked frond.
    let mut away = (0i32, 0i32);
    for dy in -1..=1 {
        for dz in -1..=1 {
            for dx in -1..=1 {
                if dx == 0 && dz == 0 {
                    continue;
                }
                let weight = if trunk(dx, dy, dz) {
                    3
                } else if dy >= 0 && crown(dx, dy, dz) {
                    1
                } else {
                    0
                };
                away.0 -= weight * dx;
                away.1 -= weight * dz;
            }
        }
    }
    let (ax, az) = (away.0.abs(), away.1.abs());
    if ax == 0 && az == 0 {
        return CrownPart::Stray;
    }
    // A diagonal only when the two pulls are close: a middle length with one
    // diagonal broken off beside it is pulled two out and one across.
    let heading = if 2 * ax.min(az) > ax.max(az) {
        (away.0.signum(), away.1.signum())
    } else if ax >= az {
        (away.0.signum(), 0)
    } else {
        (0, away.1.signum())
    };
    let length = if trunk(-heading.0, -1, -heading.1) {
        FrondLength::Root
    } else if crown(-heading.0, 1, -heading.1) {
        FrondLength::Tip
    } else {
        FrondLength::Middle
    };
    CrownPart::Frond { heading, length }
}

/// How far a frond reaches from the heart of its crown, in cells: the far
/// side of the drooping tip the generator puts `worldgen::PALM_FROND_REACH`
/// out, and a little past it so the tip is a point rather than a cut.
const FROND_LENGTH: f32 = 3.6;

/// How high a frond's rib is, `s` cells out from the heart, above the floor
/// of the trunk's top piece.
///
/// **A rise and a fall**, fitted through three heights the crown's cells give:
/// out of the heart a little over the trunk's top (1.15), back down to the
/// floor of the cells over the top piece where the rising lengths meet the
/// tips (1.0 at two and a half out), and near the floor of the tip's cell at
/// the end (0.3 at three and a half). The top of the arch is about a metre
/// out and a third of a cell up -- a frond seen from the beach is a curve,
/// not a ramp.
fn frond_rib(s: f32) -> f32 {
    1.15 + 0.397 * s - 0.183 * s * s
}

/// Half a frond's width `s` cells out: narrow where it leaves the heart,
/// widest along the middle, a point at the tip.
///
/// **Seven tenths of a cell at the widest, and it was half.** "мало листвы":
/// from under the crown a frond a cell across left the sky showing between
/// every two of them past a couple of cells out -- measured by
/// `a_palm_crown_hides_most_of_the_sky_over_its_trunk`. Wider still was
/// weighed and refused: the leaflets stand out of their cell sideways by
/// what passes half a cell, a chunk is culled by its own box
/// (`frustum::contains_chunk`), and a frond cut off at the edge of the
/// screen is a worse picture than a gap.
fn frond_half_width(s: f32) -> f32 {
    0.1 + 0.6 * (std::f32::consts::PI * (s / FROND_LENGTH).clamp(0.0, 1.0)).sin()
}

/// A palm's crown cell: fronds, the heart they rise from, or a bunch of
/// coconuts. See `CrownPart` for how a cell knows which.
#[allow(clippy::too_many_arguments)]
fn palm_crown_block(
    cell: [i32; 3],
    at: [f32; 3],
    block: BlockId,
    (part, near): (CrownPart, impl Fn(i32, i32, i32) -> BlockId),
    textures: &crate::engine::texture::FaceLayers,
    (light, model): (u8, u8),
    tint: u32,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    sprites: &mut Vec<u32>,
) {
    use primitive_shared::types::{block_kind, BLOCK_PALM_COCONUTS, BLOCK_PALM_FRONDS};
    let leaf = textures.layer_for_face(BLOCK_PALM_FRONDS, 0);
    match part {
        CrownPart::Heart => heart_tuft(at, leaf, light, tint, vertices, sprites),
        CrownPart::Frond { heading, length } => frond_block(at, heading, length, leaf, light, tint, vertices, sprites),
        // A lone cell of crown still droops, some way the cell's hash picks.
        CrownPart::Stray => {
            const HEADINGS: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];
            let heading = HEADINGS[(cell_hash(cell[0], cell[1], cell[2]) & 3) as usize];
            frond_block(at, heading, FrondLength::Tip, leaf, light, tint, vertices, sprites);
        }
        CrownPart::Bunch { away } => {
            // The top piece's bark as it is drawn, which a leaning trunk has
            // moved off the middle of its cell: see `bunch_nuts`.
            let slices: Vec<primitive_shared::palm::TrunkSlice> = primitive_shared::palm::slices_beside(away, near).collect();
            if block_kind(block) == BLOCK_PALM_COCONUTS {
                let nuts = bunch_nuts(away, &slices);
                coconut_bunch(cell, at, &nuts, textures.layer_for_face(BLOCK_PALM_COCONUTS, 0), model, vertices, indices);
            } else {
                // Picked: the stub of the stalk the bunch hung from, which
                // is where the next one sets -- out of the same bark.
                let bark = textures.layer_for_face(primitive_shared::types::BLOCK_PALM_TRUNK, 2);
                let (face, across) = bark_beside(away, &slices, 11.0, 15.0);
                let (a, b) = (bunch_point(away, face - 0.5, across - 1.0, 11.0), bunch_point(away, face + 3.5, across + 1.0, 15.0));
                let (from, to) = ([a[0].min(b[0]), a[1], a[2].min(b[2])], [a[0].max(b[0]), b[1], a[2].max(b[2])]);
                push_box(at, from, to, 0, bark, true, model & 0x0F, (model >> 4) & 0x0F, vertices, indices);
            }
        }
    }
}

/// The young leaves still folded in the heart of a crown: two narrow blades
/// crossing over the top of the trunk.
fn heart_tuft(at: [f32; 3], layer: u32, light: u8, tint: u32, vertices: &mut Vec<Vertex>, sprites: &mut Vec<u32>) {
    let packed = pack_light(light & 0x0F, (light >> 4) & 0x0F, 3, 0);
    for ((ax, az), (bx, bz)) in [((0.3, 0.3), (0.7, 0.7)), ((0.3, 0.7), (0.7, 0.3))] {
        let base = vertices.len() as u32;
        for ((x, y, z), uv) in [
            ((ax, 0.0, az), [0.0, 1.0]),
            ((bx, 0.0, bz), [1.0, 1.0]),
            ((bx, 0.6, bz), [1.0, 0.0]),
            ((ax, 0.6, az), [0.0, 0.0]),
        ] {
            vertices.push(Vertex::tinted([at[0] + x, at[1] + y, at[2] + z], uv, layer, packed, tint));
        }
        sprites.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

/// One cell's length of a frond: a rib along `frond_rib`, and a leaflet
/// hanging down from it on each side, in the cutout pass.
///
/// **The frond is drawn from where it is on the whole leaf, not from the cell.**
/// Each length draws its own stretch of the arch out of the heart -- the root
/// from beside the heart to half way into the second cell, the middle to half
/// way into the third, the tip to the end -- so the lengths of one frond meet
/// end to end whichever cells they were drawn from, and a length whose cell was
/// broken leaves a gap in the leaf rather than a floating square.
///
/// Rejected: *a textured cube with the frond painted on it*, which is what the
/// crown was, and a crown of cubes cannot droop. And *one quad per length* --
/// a flat plank of leaf from the side, where the pair hanging from the rib
/// reads as a leaf from any side the beach looks from.
///
/// **Two ranks of leaflets on each side**, since "мало листвы": the full width
/// spreading nearly flat off the rib, and under it a narrower rank hanging
/// steeply. One rank was a thin V from the beach, a line of leaf with sky
/// over and under it; two are a frond with body at eye height, and from under
/// the crown the flat rank is what closes the sky. More fronds on headings
/// between the eight were weighed -- drawn by the heart, they would stand
/// three cells out of the cell that draws them, past what a chunk's culling
/// box allows for.
#[allow(clippy::too_many_arguments)]
fn frond_block(
    at: [f32; 3],
    heading: (i32, i32),
    length: FrondLength,
    layer: u32,
    light: u8,
    tint: u32,
    vertices: &mut Vec<Vertex>,
    sprites: &mut Vec<u32>,
) {
    use std::f32::consts::{FRAC_1_SQRT_2, SQRT_2};
    let packed = pack_light(light & 0x0F, (light >> 4) & 0x0F, 3, 0);
    let diagonal = heading.0 != 0 && heading.1 != 0;
    let unit = if diagonal { FRAC_1_SQRT_2 } else { 1.0 };
    let (dx, dz) = (heading.0 as f32 * unit, heading.1 as f32 * unit);
    // How far out this cell's middle is, which stretch of the frond it draws,
    // and where the trunk's top piece is below its floor.
    let cells_out = |n: f32| if diagonal { n * SQRT_2 } else { n };
    let (middle, from, to, floor) = match length {
        FrondLength::Root => (cells_out(1.0), 0.35, cells_out(1.5), -1.0),
        FrondLength::Middle if !diagonal => (2.0, 1.5, 2.5, -1.0),
        // A diagonal frond is two lengths: the second is its tip, and a
        // diagonal the neighbours call a middle is drawn as one.
        FrondLength::Middle => (cells_out(2.0), cells_out(1.5), FROND_LENGTH, -1.0),
        FrondLength::Tip => (cells_out(if diagonal { 2.0 } else { 3.0 }), cells_out(if diagonal { 1.5 } else { 2.5 }), FROND_LENGTH, 0.0),
    };
    let rib = |s: f32| [at[0] + 0.5 + (s - middle) * dx, at[1] + floor + frond_rib(s), at[2] + 0.5 + (s - middle) * dz];
    // The leaflets hang further below the rib towards the tip, as a frond's
    // do: the spreading rank a little, the hanging rank most of its width.
    // (share of the half width, how far it drops at the heart, and how much
    // more by the tip.)
    const RANKS: [(f32, f32, f32); 2] = [(1.0, 0.22, 0.3), (0.55, 0.95, 0.35)];
    let edge = |s: f32, side: f32, (share, drop, droop): (f32, f32, f32)| {
        let r = rib(s);
        let w = frond_half_width(s) * share;
        [r[0] - dz * w * side, r[1] - w * (drop + droop * s / FROND_LENGTH), r[2] + dx * w * side]
    };
    let pieces = ((to - from) / 0.5).ceil().max(1.0) as usize;
    for piece in 0..pieces {
        let a = from + (to - from) * piece as f32 / pieces as f32;
        let b = from + (to - from) * (piece + 1) as f32 / pieces as f32;
        for rank in RANKS {
            for side in [-1.0, 1.0] {
                let base = vertices.len() as u32;
                for (corner, uv) in [(rib(a), [0.0, 0.0]), (rib(b), [0.0, 1.0]), (edge(b, side, rank), [1.0, 1.0]), (edge(a, side, rank), [1.0, 0.0])] {
                    vertices.push(Vertex::tinted(corner, uv, layer, packed, tint));
                }
                sprites.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
            }
        }
    }
}

/// A place in a bunch's cell, in sixteenths: `along` out from the face it
/// shares with the trunk, `across` from the middle of that face, `up` from
/// the floor.
fn bunch_point(away: (i32, i32), along: f32, across: f32, up: f32) -> [f32; 3] {
    match away {
        (1, _) => [along, up, 8.0 + across],
        (-1, _) => [16.0 - along, up, 8.0 - across],
        (_, 1) => [8.0 - across, up, along],
        _ => [8.0 + across, up, 16.0 - along],
    }
}

/// **One coconut: three boxes crossed through one middle**, in sixteenths.
///
/// A cube a coconut's size is a crate; three bars through one middle, each
/// long on its own axis, leave its corners cut off, which at a few metres is
/// a round thing. The short sides are two different fractions of the long one
/// so no two of the three boxes share a plane -- a shared plane is two
/// surfaces the depth buffer cannot tell apart (see `BITE`).
fn nut_boxes(centre: [f32; 3], radius: f32) -> [([f32; 3], [f32; 3]); 3] {
    // **Whole texels, each a texel apart**: three boxes whose half-sizes are
    // three different whole numbers of sixteenths, about a middle on the grid,
    // so the rounding every box goes through (`on_the_grid`) cannot put two of
    // their faces in one plane -- which is what rounding 3.4, 2.5 and 2.1 did.
    // Six across, four and two: the smallest ball three boxes make.
    let long = radius.round().max(3.0);
    let (wide, narrow) = (long - 1.0, long - 2.0);
    let centre = centre.map(f32::round);
    let spread = |e: [f32; 3]| {
        (
            [centre[0] - e[0], centre[1] - e[1], centre[2] - e[2]],
            [centre[0] + e[0], centre[1] + e[1], centre[2] + e[2]],
        )
    };
    [spread([long, wide, narrow]), spread([narrow, long, wide]), spread([wide, narrow, long])]
}

/// Where the bark of the top piece beside a bunch stands, between two heights
/// of the bunch's cell: how far out from the face the cell shares with the
/// trunk (negative, inside the trunk's cell) and how far across from that
/// face's middle, both in sixteenths, as `bunch_point` takes them.
///
/// The slice that stands out furthest towards the bunch of those level with
/// any part of the span, so a nut pressed to it goes into no other; with no
/// slice there, the bark of a straight top piece eight sixteenths across.
fn bark_beside(away: (i32, i32), slices: &[primitive_shared::palm::TrunkSlice], low: f32, high: f32) -> (f32, f32) {
    let (ax, az) = (away.0 as f32, away.1 as f32);
    slices
        .iter()
        .filter(|slice| slice.bottom * 16.0 < high && slice.top * 16.0 > low)
        .map(|slice| {
            let [ox, oz] = slice.offset;
            ((ox * ax + oz * az + slice.half_width - 0.5) * 16.0, (oz * ax - ox * az) * 16.0)
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .unwrap_or((-4.0, 0.0))
}

/// **Every nut a bunch can hang, pressed against the bark of the top of its
/// trunk as it is drawn**: its middle and its radius, in sixteenths of the
/// bunch's cell. The cell's hash takes the first two or all three.
///
/// "кокосы часто даже не касаются ствола". The nuts were placed against the
/// face the cell shares with the trunk, as though the bark were always four
/// sixteenths behind it, and two things were wrong with that. **The low nut
/// hung two and a half sixteenths further out than the other two**, so it
/// never met the bark at all -- 3.8 sixteenths of air beside a straight trunk,
/// where the upper two were a sixteenth short. **And a leaning trunk's top
/// piece is not over the middle of its cell**: its course comes up from the
/// step below (`palm::PalmCourse`), so level with the nuts its bark stands up
/// to a sixteenth nearer a bunch on the side it leans from and half a
/// sixteenth further from one on the side it leans to. Measured by the gap
/// `every_coconut_hangs_against_the_bark_of_the_top_of_its_trunk` asks for,
/// over every palm the generator grows: 3012 nuts of 4524 were more than a
/// sixteenth from their bark, the low nut every time, and the worst 4.2
/// sixteenths, on the side the palm leans to.
///
/// So each nut is pressed to the slice of bark level with it
/// (`bark_beside`), moved across with it, and a little into it -- a
/// different little for each nut, because nuts pressed to one plane to the
/// same depth put their faces in one plane (see `BITE`). Rejected: *moving
/// the bunch's cell* in the generator to the side the trunk comes nearer,
/// which fixes no palm already grown; and *one bark for the whole bunch*,
/// which pressed the low nut to a slice above it and left it a sixteenth off
/// its own.
fn bunch_nuts(away: (i32, i32), slices: &[primitive_shared::palm::TrunkSlice]) -> [([f32; 3], f32); 3] {
    // (across, up, how far out from the bark), in sixteenths. The low nut
    // sits between and under the other two, as low as the upper half of the
    // cell lets it.
    //
    // **On the texel grid, each nut three texels in radius** (`nut_boxes`),
    // every one pressed to the bark. Nuts whose middles are a whole number of
    // texels apart share the planes of their boxes wherever they share a
    // number, and two that overlap must keep every plane of one off the
    // other's: five texels either side of the middle for the upper pair and
    // three under them for the low one is the layout, found by trying them
    // all, in which none of them meet.
    const NUTS: [(f32, f32, f32); 3] = [(-5.0, 13.0, 0.0), (5.0, 13.0, 0.0), (0.0, 10.0, 0.0)];
    const RADIUS: f32 = 3.0;
    NUTS.map(|(across, up, out)| {
        let (face, shift) = bark_beside(away, slices, up - RADIUS, up + RADIUS);
        (bunch_point(away, face.round() + RADIUS + out, (across + shift).round(), up), RADIUS)
    })
}

/// **A bunch of coconuts: two or three round nuts hanging against the top of
/// the trunk**, under the first lengths of the fronds.
///
/// "кокосы надо добавлять как модели": the bunch was a cube of frond with
/// brown blots painted in it, standing beside the trunk -- from underneath, a
/// crate. The nuts hang in the upper half of the cell, pressed against the
/// bark (`bunch_nuts`), which is where a player looking up for them finds
/// them. Two or three by the cell's hash, so a crown's bunches are not
/// stamped.
fn coconut_bunch(
    cell: [i32; 3],
    at: [f32; 3],
    nuts: &[([f32; 3], f32); 3],
    husk: u32,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    let (sky, block_light) = (light & 0x0F, (light >> 4) & 0x0F);
    let count = 2 + (cell_hash(cell[0], cell[1], cell[2]) & 1) as usize;
    for &(centre, radius) in &nuts[..count] {
        for (from, to) in nut_boxes(centre, radius) {
            push_box(at, from, to, 0, husk, true, sky, block_light, vertices, indices);
        }
    }
}

/// A coconut on its own, as it lies dropped or is held: one nut of the bunch
/// the palm draws (`coconut_bunch`), standing on its floor in the middle of
/// its cell.
pub(crate) fn coconut_block(
    at: [f32; 3],
    textures: &crate::engine::texture::FaceLayers,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    let husk = textures.layer_for_face(primitive_shared::types::BLOCK_PALM_COCONUTS, 0);
    for (from, to) in nut_boxes([8.0, 3.0, 8.0], 3.0) {
        push_box(at, from, to, 0, husk, true, light & 0x0F, (light >> 4) & 0x0F, vertices, indices);
    }
}

/// Which faces of a piece of branch join the wood beside it, and how wide
/// that wood is: `branch::joins`, the collider's own reading, asked of the
/// padding ring -- which holds the next chunk's cells, so a limb that crosses
/// a border is joined across it. See `branch_block`.
fn branch_joins(cache: &Neighbourhood, cell: usize, y: i32) -> BranchJoins {
    primitive_shared::branch::joins(|dx, dy, dz| cache.block_near(cell, y, dx, dy, dz))
}

/// The boxes of a Rust mod's block, when it has a model rather than a cube
/// (`rustmod::BlockLook::boxes`). `None` for every block of the game's own
/// at the cost of one compare: the mods' kinds are the top of the range.
#[inline]
pub(crate) fn mod_model(id: BlockId) -> Option<&'static [([f32; 3], [f32; 3])]> {
    let kind = primitive_shared::types::block_kind(id);
    if kind < primitive_shared::rustmod::MOD_KINDS.start {
        return None;
    }
    let block = primitive_shared::rustmod::mod_block(kind)?;
    (!block.look.boxes.is_empty()).then_some(block.look.boxes.as_slice())
}

pub(crate) fn nest_block(
    at: [f32; 3],
    block: BlockId,
    textures: &crate::engine::texture::FaceLayers,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    use primitive_shared::types::{BLOCK_EGG, BLOCK_NEST_EGGS};

    let (sky, block_light) = (light & 0x0F, (light >> 4) & 0x0F);
    let twigs = textures.layer_for_face(block, 0);
    // The bowl: a floor and four walls, all in sixteenths of the cell.
    // Two sixteenths tall, which is what the block's own row says it is
    // (`blocks`, `thickness: 2`) -- the collider and the step height
    // read that number, and a model taller than its box is a thing you
    // walk through.
    // The floor fits inside the walls, as the barrel's does. It used to run
    // under them to the outside, and every outer face of the bowl's foot
    // was two faces in one plane (`model_overlap`).
    const FLOOR: ([f32; 3], [f32; 3]) = ([3.5, 0.0, 3.5], [12.5, 1.0, 12.5]);
    const WALLS: [([f32; 3], [f32; 3]); 4] = [
        ([2.0, 0.0, 2.0], [14.0, 2.0, 3.5]),
        ([2.0, 0.0, 12.5], [14.0, 2.0, 14.0]),
        ([2.0, 0.0, 3.5], [3.5, 2.0, 12.5]),
        ([12.5, 0.0, 3.5], [14.0, 2.0, 12.5]),
    ];
    push_box(at, FLOOR.0, FLOOR.1, 0, twigs, true, sky, block_light, vertices, indices);
    for (from, to) in WALLS {
        push_box(at, from, to, 0, twigs, true, sky, block_light, vertices, indices);
    }

    if primitive_shared::types::block_kind(block) != BLOCK_NEST_EGGS {
        return;
    }
    // Three eggs, at three sizes and three places, because a clutch
    // laid in a row reads as a machine. They stand a whisker proud of
    // the bowl's rim -- an egg entirely inside a two-sixteenth bowl is
    // an egg nobody can see.
    let shell = textures.layer_for_face(BLOCK_EGG, 0);
    const EGGS: [([f32; 3], [f32; 3]); 3] = [
        ([4.5, 1.0, 5.0], [7.5, 3.5, 8.0]),
        ([8.0, 1.0, 4.5], [10.5, 3.0, 7.0]),
        ([6.0, 1.0, 8.5], [9.0, 3.2, 11.5]),
    ];
    for (from, to) in EGGS {
        push_box(at, from, to, 0, shell, true, sky, block_light, vertices, indices);
    }
}

/// A cairn (`types::BLOCK_CAIRN`): three stones stacked, each smaller than
/// the one under it, in the cobble it wears.
///
/// Three boxes and not six: a heap of six pebbles drawn stone for stone
/// is a pile of dice at any distance a cairn is meant to be seen from,
/// and what reads as "somebody put this here" is the tapering stack.
/// Exactly `thickness` (six eighths) tall, the nest's rule: the collider
/// and the step read that number, and a heap taller than its box is a heap
/// walked through.
pub(crate) fn cairn_block(
    at: [f32; 3],
    block: BlockId,
    textures: &crate::engine::texture::FaceLayers,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    let (sky, block_light) = (light & 0x0F, (light >> 4) & 0x0F);
    // In the cobble of the rock its pebbles were (`campfire::carries_rock`),
    // as a ring of stones is: a granite cairn speckled, a chalk one white.
    let rocks = &primitive_shared::ground::ROCKS;
    let rock = rocks[primitive_shared::campfire::campfire_rock(block).min(rocks.len() - 1)];
    let stone = textures.layer_for_face(rock.cobble, 0);
    // In sixteenths, square about the middle so a quarter turn changes
    // nothing (the cairn has no front). Each stone stands in from the one
    // below, so no two faces share a plane (`model_overlap`); the undersides
    // lie on the stone below, where nothing can see them.
    const STONES: [([f32; 3], [f32; 3]); 3] = [
        ([2.5, 0.0, 2.5], [13.5, 5.0, 13.5]),
        ([4.0, 5.0, 4.0], [12.0, 9.5, 12.0]),
        ([5.5, 9.5, 5.5], [10.5, 12.0, 10.5]),
    ];
    for (from, to) in STONES {
        push_box(at, from, to, 0, stone, true, sky, block_light, vertices, indices);
    }
}

/// Whether `block` is a pebble of any rock (`ground::ROCKS[..].pebble`).
pub(crate) fn is_pebble(block: BlockId) -> bool {
    primitive_shared::ground::is_pebble(block)
}

/// The rock a lump of rubble is of (`build::block_of_handful`), the common
/// stone's for anything the id does not say.
fn lump_rock(block: BlockId) -> &'static primitive_shared::ground::Rock {
    use primitive_shared::ground::{rock_of, ROCKS};
    primitive_shared::build::block_of_handful(block).and_then(rock_of).map_or(&ROCKS[0], |(rock, _)| rock)
}

/// **What a photograph of the stones may change**, and nothing a build of
/// the game can reach: the size of a pebble cell's stones and whether a stone
/// wears its rock's face or its cobble. Two questions the owner answers by
/// looking (`boulder_repro`), each asked of one binary so a pair of pictures
/// differs in the one thing.
#[cfg(test)]
#[derive(Clone, Copy, Default)]
pub(crate) struct StonesForTest {
    /// `Some(None)`: the pebble drawn as its relief, as it was.
    pub pebbles: Option<Option<StoneLayout>>,
    pub cobble: bool,
}

#[cfg(test)]
thread_local! {
    pub(crate) static STONES_FOR_TEST: std::cell::Cell<StonesForTest> = std::cell::Cell::new(StonesForTest::default());
}

/// **The picture a stone of this rock wears**: the rock's own face, as the
/// bedrock shows it. A granite lump speckled pink, a chalk pebble white, a
/// basalt one near black -- the rock is the one thing that tells two of them
/// apart, so it is the one thing these models must not lose.
///
/// The rock's face and not its cobble: the cobble's picture is a wall of
/// stones with the joints between them in shadow, and wrapped round a single
/// stone those joints read as cracks through it.
fn rock_face(rock: &primitive_shared::ground::Rock, textures: &crate::engine::texture::FaceLayers) -> u32 {
    #[cfg(test)]
    if STONES_FOR_TEST.with(|s| s.get().cobble) {
        return textures.layer_for_face(rock.cobble, 0);
    }
    textures.layer_for_face(rock.stone, 0)
}

/// The three shapes a lump of rubble comes in, in sixteenths, each standing
/// on its floor: a broken block, a squat boulder and a long fragment. See
/// [`lump_block`].
///
/// **Each is a body and three lumps, every one pushed out past the body on
/// a side of its own and to a height of its own** -- never one box set on
/// another an even step in, which is a terrace. The first slab and wedge
/// were exactly that ("новые модели глыб не нравятся они как ступеньки"):
/// boxes nested inside each other, each a sixteenth or two in from the one
/// under it, read as stairs from every side. So no box here lies inside
/// another across both x and z, and along no axis do the tops climb box after
/// box from one end to the other -- the profile goes up and down.
///
/// In every shape each face stands on a different whole sixteenth from every
/// face of the others pointing its way (`model_overlap`) -- which is why the
/// numbers are what they are -- except the undersides, which lie on the floor.
const LUMPS: [&[([f32; 3], [f32; 3])]; 3] = [
    // A block: a body, a lower shelf out to one side, a ridge standing off
    // the middle and a knob out of one corner -- no middle and no front.
    &[
        ([3.0, 0.0, 4.0], [12.0, 6.0, 12.0]),
        ([2.0, 0.0, 3.0], [10.0, 4.0, 11.0]),
        ([4.0, 0.0, 6.0], [11.0, 8.0, 10.0]),
        ([9.0, 0.0, 8.0], [13.0, 5.0, 13.0]),
    ],
    // A squat boulder, wider than it is tall: a low body, a lower lobe out
    // to the east and the north, its highest shoulder out to the west and a
    // second, nearly as high, out to the north -- lopsided, as a stone that
    // rolled is.
    &[
        ([2.0, 0.0, 4.0], [12.0, 5.0, 12.0]),
        ([5.0, 0.0, 2.0], [14.0, 4.0, 10.0]),
        ([1.0, 0.0, 6.0], [8.0, 7.0, 11.0]),
        ([7.0, 0.0, 1.0], [11.0, 6.0, 7.0]),
    ],
    // A long fragment, split along its length: a low body twelve long, a
    // hump off its middle, its far end thick and turned aside, its near end
    // a thin tail -- low, high, low, high again from end to end.
    &[
        ([1.0, 0.0, 5.0], [13.0, 4.0, 10.0]),
        ([4.0, 0.0, 4.0], [9.0, 6.0, 9.0]),
        ([10.0, 0.0, 6.0], [15.0, 5.0, 11.0]),
        ([0.0, 0.0, 7.0], [4.0, 3.0, 12.0]),
    ],
];

/// **Which of the three shapes a lump in a hand is**: its rock's, so a
/// granite lump is held as the same stone every time it is taken out. A
/// stack in a pack has no identity of its own to carry a shape further than
/// that -- forty lumps are one number -- so the hand can only be steady per
/// rock.
fn held_lump_shape(block: BlockId) -> usize {
    let rock = lump_rock(block);
    primitive_shared::ground::ROCKS.iter().position(|r| r.stone == rock.stone).unwrap_or(0) % LUMPS.len()
}

/// **Which shape a lump lying on the ground is**: its entity's, mixed, so
/// lumps lying apart are three kinds of stone and the same lump keeps its
/// shape for as long as it lies there -- through every frame, the chunk
/// reloading round it, and the next player to walk up to it. Lumps that land
/// together lie as one stack (the server's), and a stack is one stone.
pub(crate) fn dropped_lump_shape(entity: u64) -> usize {
    // splitmix64's last step: neighbouring ids, which the server hands out
    // in a row as things are dropped, land on unrelated shapes.
    let mut z = entity.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((z ^ (z >> 31)) % LUMPS.len() as u64) as usize
}

/// **A lump of rubble** (`types::BLOCK_STONE_CHIPS`, a quarter of a heap of
/// cobble): one broken stone, in its own rock, as it lies dropped or is held,
/// in one of three shapes ([`LUMPS`]).
///
/// "вместо крошки породы сделай глыбы и им модели": what a swing at cobble
/// took off used to be carried as its icon cut into a plate, and the icon was
/// a heap of grit -- a powder, from a heap of stones each the size of a fist.
/// A quarter of a heap of cobble is a few big stones, and the thing a hand
/// can carry of it is one of them. "Сделай ещё 2 модели глыбы как
/// разновидности": one shape is a row of identical stones wherever lumps lie
/// apart, so there are three, told apart by their outline -- a block, a
/// squat boulder, a long fragment -- and not by a texel here and there.
///
/// Rejected: **a cube of the rock** at the dropped size -- the cube every
/// dropped block is, and the one shape a broken stone never has; **the
/// coconut's three crossed bars** -- round, and a rounded stone is a pebble
/// worn in a river, not a stone broken off in a dig.
#[allow(clippy::too_many_arguments)]
pub(crate) fn lump_block(
    at: [f32; 3],
    block: BlockId,
    shape: usize,
    textures: &crate::engine::texture::FaceLayers,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    let (sky, block_light) = (light & 0x0F, (light >> 4) & 0x0F);
    let stone = rock_face(lump_rock(block), textures);
    for &(from, to) in LUMPS[shape % LUMPS.len()] {
        push_box(at, from, to, 0, stone, true, sky, block_light, vertices, indices);
    }
}

/// A pebble cell's stones, as `ground::PEBBLE_STONES` writes them.
pub(crate) type StoneLayout = &'static [([f32; 2], [f32; 3])];

/// The stones of a pebble cell (`ground::PEBBLE_STONES`, the rules' --
/// they say where a player aims).
pub(crate) const PEBBLES: [([f32; 2], [f32; 3]); 3] = primitive_shared::ground::PEBBLE_STONES;

/// The stones a pebble cell is drawn with, or `None` for the relief it was.
fn pebble_layout() -> Option<StoneLayout> {
    #[cfg(test)]
    if let Some(layout) = STONES_FOR_TEST.with(|s| s.get().pebbles) {
        return layout;
    }
    Some(&PEBBLES)
}

/// Whether this cell is drawn as [`pebble_block`]: a pebble, at a distance
/// the stones on the ground have a thickness at all.
fn drawn_as_pebbles(id: BlockId, detail: crate::engine::lod::StoneDetail) -> bool {
    is_pebble(id) && detail != crate::engine::lod::StoneDetail::Flat && pebble_layout().is_some()
}

/// **Pebbles lying on a path, picked up or held** (`ground::ROCKS[..].pebble`):
/// a few stones worn round, each in its own rock.
///
/// "еще для камушков модели сделай". A pebble was the silhouette of its
/// picture stood up in two tiers (`relief`): honest about the outline, and
/// the outline was the picture's -- four flat discs with sides the colour of
/// the picture's rim. These are stones: each is a low slab with its corners
/// taken off by a second slab across it, and a crown on the big one, so from
/// the player's eye it is a rounded thing with a lit top and a shaded flank.
///
/// Each stone is boxes whose faces pointing one way stand on different
/// sixteenths (`model_overlap`): the slab inset a sixteenth along z, the cross
/// slab a sixteenth along x and only one sixteenth tall, the crown two in from
/// both. The undersides are left out in the world, where they lie on the
/// ground and could only fight it, and kept in the hand.
///
/// Rejected: **the relief with a third tier** -- the second erosion of a five
/// texel stone is a single texel, a spike (`relief`'s own note); **one stone
/// per cell** -- a pebble cell has always shown a few, and its icon does.
#[allow(clippy::too_many_arguments)]
pub(crate) fn pebble_block(
    at: [f32; 3],
    quarters: u32,
    lying: bool,
    block: BlockId,
    textures: &crate::engine::texture::FaceLayers,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    let (sky, block_light) = (light & 0x0F, (light >> 4) & 0x0F);
    let rock = primitive_shared::ground::rock_of(block).map_or(&primitive_shared::ground::ROCKS[0], |(rock, _)| rock);
    let stone = rock_face(rock, textures);
    // Lying in the world the underside is on the ground: left out (face 1).
    let open = if lying { 0b10 } else { 0 };
    for &([x, z], [w, h, d]) in pebble_layout().unwrap_or(&PEBBLES) {
        let slab = ([x, 0.0, z + 1.0], [x + w, 2.0f32.min(h), z + d - 1.0]);
        let cross = ([x + 1.0, 0.0, z], [x + w - 1.0, 1.0, z + d]);
        push_box_open(at, slab.0, slab.1, quarters, stone, true, sky, block_light, open, vertices, indices);
        push_box_open(at, cross.0, cross.1, quarters, stone, true, sky, block_light, open, vertices, indices);
        if h > 2.0 {
            let crown = ([x + 2.0, 0.0, z + 2.0], [x + w - 2.0, h, z + d - 2.0]);
            push_box_open(at, crown.0, crown.1, quarters, stone, true, sky, block_light, open, vertices, indices);
        }
    }
}

/// What one cell of a rack draws.
///
/// **Three answers, and they were two.** This was an `Option`: `Some` for the
/// near bottom of a whole rack, which draws all four cells' frame, and `None`
/// for everything else -- which meant both "a top or far cell of a whole
/// rack, whose frame the near bottom has already drawn" and "a lone cell from
/// an older save, which draws its own". `rack_block` could only take `None`
/// the second way, so every whole rack was drawn four times: the big frame
/// and a small one in each of its other three cells. Players saw a rack made
/// of four racks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RackColumns {
    /// A cell that is not one of four: the one-cell frame it always was.
    Lone,
    /// A top or far cell of a whole rack: drawn by its near bottom.
    Part,
    /// The near bottom of a whole rack, with the goods index of its near
    /// column and of its far one (`rack::HANGING`).
    Whole(u8, u8),
}

/// What this rack cell draws, read off the cells round it.
///
/// Whether the rack is whole is `types::rack_whole`, the rules' own answer,
/// so the mesher and the server agree on which racks are four cells.
fn rack_columns(cache: &Neighbourhood, cell: usize, y: i32, block: BlockId) -> RackColumns {
    use primitive_shared::types as t;
    let near = |(dx, dy, dz): (i32, i32, i32)| cache.block_near(cell, y, dx, dy, dz);
    if !t::rack_whole((0, 0, 0), block, |at| Some(near(at))) {
        return RackColumns::Lone;
    }
    if t::rack_anchor((0, 0, 0), block) != (0, 0, 0) {
        return RackColumns::Part;
    }
    let (dx, dz) = t::rack_far_step(t::block_facing(block));
    let near_top = near((0, 1, 0));
    let (far_bottom, far_top) = (near((dx, 0, dz)), near((dx, 1, dz)));
    RackColumns::Whole(t::rack_column_goods(block, near_top), t::rack_column_goods(far_bottom, far_top))
}

pub(crate) fn rack_block(
    at: [f32; 3],
    block: BlockId,
    columns: RackColumns,
    textures: &crate::engine::texture::FaceLayers,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    use primitive_shared::types::rack_is_loaded;

    // Through `turned_from_north` and not `Facing::quarters`, which turns
    // the other way: an east rack was drawn as a west one. The frame used to
    // stand a half sixteenth off the cell's middle, and the wrong turn put it
    // that far from the box `geometry::block_box` collides it as; it is
    // centred now, and the turn is still the right one.
    let quarters = turned_from_north(primitive_shared::types::block_facing(block));
    // Rough poles with the bark on and nothing else, as the player's
    // photograph is: two crossed A-frames and a ridge pole, every box `pole`
    // (`misc/drying_rack.bbmodel`, and `logic::model_notes` for why each piece
    // is where it is). No planks: a sawn board is not what a camp lashes a
    // rack out of. The skin is its `loaded` box, and worn uncropped: its
    // picture is drawn for that slab (`Material::StretchedHide`).
    // **Four cells, and only the near bottom draws them.** The frame is two
    // cells along its ridge and two high (`types::rack_cells`), so the model
    // is written to thirty-two sixteenths and stands out of its own cell --
    // the palm's arrangement, and the same reason: a thing that is bigger
    // than a cell is drawn once rather than sliced into four models that
    // have to meet exactly.
    if columns == RackColumns::Part {
        return;
    }
    if let RackColumns::Whole(near, far) = columns {
        // **The poles are a sixteenth longer than the frame at each end**
        // (y -1..33 in the model): a pole leaned twelve degrees out lifts its
        // end by a third of a sixteenth and tips its foot, so one cut to the
        // frame's own 0..32 stood its corner half a pixel off the ground --
        // and its splayed foot, now inside the two cells, became "the front
        // of the rack" to the scenario that holds the frame a body stops at
        // to the frame it sees
        // (`walking_into_a_two_by_two_rack_stops_where_the_rack_is_drawn_and_it_is_drawn_once`).
        // A foot is brushed past on purpose (`types::collision_depth`); it is
        // planted, a whole number of texels long on its own axis.
        let model = crate::logic::models::prop(crate::logic::models::Prop::DryingRack2x2);
        push_prop(at, model, quarters, false, Hinged::Whole, |_| 0, 0, textures, light, vertices, indices);
        // ...and what hangs under each ridge, the things themselves, so a
        // ridge of red strips turning dark from the far end is what a player
        // sees from across the camp (`rack::columns_showing`). Each column
        // keeps clear of the poles that cross at its end and of the joint in
        // the middle, under a ridge whose underside is at 25 sixteenths.
        for (goods, x0, ridge) in [(near, 5.0, 25.0), (far, 17.0, 25.0)] {
            hang_goods(at, goods, x0, ridge, quarters, textures, light, vertices, indices);
        }
        return;
    }
    // **The hide frame is a skin laced into a standing frame of poles**, its
    // own model (`misc/hide_frame.bbmodel`): the lacing hangs loose from the
    // poles while the frame is bare and runs taut to the skin once there is
    // one. A cured skin is the same boxes in leather's browns
    // (`Material::cured`), which is how a tanner sees from across the camp
    // that there is something to take up.
    if primitive_shared::types::block_kind(block) == primitive_shared::types::BLOCK_HIDE_FRAME {
        let pieces = hide_frame_pieces(block);
        push_prop(at, &pieces, quarters, rack_is_loaded(block), Hinged::Whole, |_| 0, 0, textures, light, vertices, indices);
        return;
    }
    // ...and a lone cell of the rack of two by two -- an old save's one-cell
    // rack before `World::load` has made it a hide frame, and the rack as it
    // is held in the hand -- is still the old frame of poles.
    let model = crate::logic::models::prop(crate::logic::models::Prop::DryingRack);
    push_prop(at, model, quarters, rack_is_loaded(block), Hinged::Whole, |_| 0, 0, textures, light, vertices, indices);
}

/// The boxes of a hide frame as this one is drawn: the model's own, with
/// the skin in leather's browns once it has cured (`types::hide_is_cured`).
/// Borrowed as it is for every frame but a cured one.
fn hide_frame_pieces(block: BlockId) -> std::borrow::Cow<'static, [PropBox]> {
    let model = crate::logic::models::prop(crate::logic::models::Prop::HideFrame);
    if !primitive_shared::types::hide_is_cured(block) {
        return std::borrow::Cow::Borrowed(model);
    }
    let cured = |piece: &PropBox| PropBox { material: if piece.loaded { piece.material.cured() } else { piece.material }, ..*piece };
    std::borrow::Cow::Owned(model.iter().map(cured).collect())
}

/// The picture a hung good is dressed in: the carried one where it has one
/// (a hide's is the folded skin, not the stretched one) and its face
/// otherwise. `texture::is_hung` reads its `Hung` off the same picture, so
/// a swatch is always a piece of the layer it is sampled from.
fn hung_picture(item: BlockId, textures: &crate::engine::texture::FaceLayers) -> u32 {
    textures.layer_for_item(item).unwrap_or_else(|| textures.layer_for_face(item, 0))
}

/// What a box of a hung good wears.
#[derive(Clone, Copy)]
enum Dress {
    /// A material laid on the box the way a pole wears its bark
    /// (`push_box`'s `cropped`).
    Material(u32, bool),
    /// One hole-free piece of a picture that has holes in it
    /// (`relief::Hung::swatch`), stretched over every face.
    Swatch(u32, [f32; 4]),
}

impl Dress {
    /// The picture a box of this good wears: its own material where the
    /// atlas has one with no holes, and a swatch of its carried picture
    /// where it has none.
    fn of(item: BlockId, material: Option<(BlockId, bool)>, textures: &crate::engine::texture::FaceLayers) -> Self {
        if let Some((block, cropped)) = material {
            return Dress::Material(textures.layer_for_face(block, 0), cropped);
        }
        let swatch = textures.hung(item).map_or([0.0, 0.0, 1.0, 1.0], |hung| hung.swatch);
        Dress::Swatch(hung_picture(item, textures), swatch)
    }
}

/// One box of a hung good, in the rack model's sixteenths.
///
/// A swatch is laid on after `push_box` has built the box, so the winding,
/// the turned face index and the hair's growth (`BITE`) are that function's
/// and nothing here can get them wrong: only the texture coordinate of each
/// face is moved -- to a piece of the swatch the face's own size, from the
/// swatch's first whole texel (`relief::Hung::swatch` is pulled half a texel
/// in from the picture's hole-free rectangle). **A piece, not a squeeze**:
/// the swatch used to be stretched over every face whatever its size, a
/// thing no other face in the game does (`logic::voxel_grid`). A face longer
/// than the swatch runs on into the picture past it, which is the good's own
/// colours; the goods are hung small enough that it rarely does.
#[allow(clippy::too_many_arguments)]
fn push_dressed(
    at: [f32; 3],
    from: [f32; 3],
    to: [f32; 3],
    quarters: u32,
    dress: Dress,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    let (sky, block_light) = (light & 0x0F, (light >> 4) & 0x0F);
    let (layer, cropped, swatch) = match dress {
        Dress::Material(layer, cropped) => (layer, cropped, None),
        Dress::Swatch(layer, swatch) => (layer, true, Some(swatch)),
    };
    let first = vertices.len();
    push_box(at, from, to, quarters, layer, cropped, sky, block_light, vertices, indices);
    let Some([u0, v0, _, _]) = swatch else {
        return;
    };
    let start = [u0, v0].map(|c| (c * 16.0).floor() / 16.0);
    for quad in vertices[first..].chunks_exact_mut(4) {
        let uvs = [0, 1, 2, 3].map(|k| quad[k].uv());
        let low = [0, 1].map(|a| uvs.iter().map(|uv| uv[a]).fold(f32::MAX, f32::min));
        for (vertex, uv) in quad.iter_mut().zip(uvs) {
            *vertex = vertex.with_fine_uv([start[0] + (uv[0] - low[0]), start[1] + (uv[1] - low[1])]);
        }
    }
}

#[cfg(test)]
thread_local! {
    /// **Earth dug into wearing the pick's chip marks**, as it did before the
    /// marks were kept to rock: the "before" of `bine_repro`'s cut faces.
    pub(crate) static SOFT_CHIPS_AS_BEFORE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether `SOFT_CHIPS_AS_BEFORE` is set; never, outside the tests.
fn soft_chips_as_before() -> bool {
    #[cfg(test)]
    let before = SOFT_CHIPS_AS_BEFORE.with(std::cell::Cell::get);
    #[cfg(not(test))]
    let before = false;
    before
}

#[cfg(test)]
thread_local! {
    /// **The fish and meat of "Всё воксельное", for the "before" of
    /// `rack_repro`** (`RACK_AS_VOXELS=1`): a fin, a body and a head of whole
    /// texels, and three strips a texel thick -- the rack the owner asked to
    /// have undone, kept in the tests so the two can be photographed from one
    /// binary.
    pub(crate) static RACK_GOODS_AS_VOXELS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The voxel fish and meat `RACK_GOODS_AS_VOXELS` draws, as they were.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
fn hang_goods_as_voxels(
    at: [f32; 3],
    item: BlockId,
    x0: f32,
    ridge: f32,
    quarters: u32,
    textures: &crate::engine::texture::FaceLayers,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    use primitive_shared::types as t;
    let top = ridge + 2.0;
    let meat = matches!(t::block_kind(item), t::BLOCK_RAW_MEAT | t::BLOCK_DRIED_MEAT | t::BLOCK_SALTED_MEAT | t::BLOCK_DRIED_SALTED_MEAT);
    if meat {
        let material = (t::block_kind(item) == t::BLOCK_RAW_MEAT).then_some((t::BLOCK_RAW_MEAT, true));
        let dress = Dress::of(item, material, textures);
        for (dx, low) in [(1.0, 19.0), (4.0, 20.0), (7.0, 18.0)] {
            let (from, to, front, back) = (x0 + dx, x0 + dx + 2.0, low, low + 1.0);
            push_dressed(at, [from, front, 6.0], [to, top, 7.0], quarters, dress, light, vertices, indices);
            push_dressed(at, [from, back, 9.0], [to, top, 10.0], quarters, dress, light, vertices, indices);
            push_dressed(at, [from, top, 6.0], [to, top + 1.0, 10.0], quarters, dress, light, vertices, indices);
        }
        return;
    }
    let cord = Dress::of(t::BLOCK_CORD, None, textures);
    let dress = Dress::of(item, None, textures);
    for (dx, cord_length) in [(1.0, 2.0), (4.0, 4.0), (7.0, 3.0)] {
        let x = x0 + dx;
        let tail = ridge - cord_length;
        push_dressed(at, [x + 1.0, tail, 8.0], [x + 2.0, ridge - 1.0, 9.0], quarters, cord, light, vertices, indices);
        push_dressed(at, [x + 1.0, ridge - 1.0, 6.0], [x + 2.0, top + 1.0, 10.0], quarters, cord, light, vertices, indices);
        push_dressed(at, [x, tail - 2.0, 8.0], [x + 3.0, tail, 9.0], quarters, dress, light, vertices, indices);
        push_dressed(at, [x, tail - 7.0, 7.0], [x + 3.0, tail - 2.0, 9.0], quarters, dress, light, vertices, indices);
        push_dressed(at, [x + 1.0, tail - 9.0, 7.0], [x + 2.0, tail - 7.0, 9.0], quarters, dress, light, vertices, indices);
    }
}

/// Whether `hang_goods` hangs this good as it was drawn before the texel
/// grid -- a fish's silhouette or strips of meat -- rather than as boxes on
/// the grid: everything but the hide, the leather, the sods, the hay and the
/// fronds, which is the meat's arm of its match and the fish's fallback.
/// For `logic::voxel_grid`, which leaves these out on the owner's word.
#[cfg(test)]
pub(crate) fn hangs_as_written(item: BlockId) -> bool {
    use primitive_shared::types as t;
    !matches!(
        t::block_kind(item),
        t::BLOCK_HIDE | t::BLOCK_LEATHER | t::BLOCK_PEAT | t::BLOCK_DRIED_PEAT | t::BLOCK_HAY | t::BLOCK_KELP_FROND | t::BLOCK_DRIED_KELP
    )
}

/// One box of a hung fish's cord or a strip of meat, **off the grid and with
/// its swatch squeezed**, exactly as the rack drew it before "Всё воксельное"
/// (`push_box_as_written`): a face's own range is pressed into the swatch,
/// so a strip a sixteenth and a half wide wears the whole hole-free piece of
/// the dried meat's picture rather than a texel and a half of it.
///
/// **Why not `push_dressed`**: that one puts every box on the grid and cuts
/// the swatch a texel to a sixteenth, which is right for a hide over a ridge
/// and turned these strips into three planks a texel thick -- the change the
/// owner asked to have undone ("не знаю кто и зачем переписал модель рыбы и
/// мяса на сушилке, верни то что было").
#[allow(clippy::too_many_arguments)]
fn push_dressed_as_written(
    at: [f32; 3],
    from: [f32; 3],
    to: [f32; 3],
    quarters: u32,
    dress: Dress,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    let (sky, block_light) = (light & 0x0F, (light >> 4) & 0x0F);
    let (layer, cropped, swatch) = match dress {
        Dress::Material(layer, cropped) => (layer, cropped, None),
        Dress::Swatch(layer, swatch) => (layer, true, Some(swatch)),
    };
    let first = vertices.len();
    push_box_as_written(at, from, to, quarters, None, [layer; 6], cropped, sky, block_light, 0, 0, vertices, indices);
    let Some([u0, v0, u1, v1]) = swatch else {
        return;
    };
    for quad in vertices[first..].chunks_exact_mut(4) {
        let uvs = [0, 1, 2, 3].map(|k| quad[k].uv());
        let low = [0, 1].map(|a| uvs.iter().map(|uv| uv[a]).fold(f32::MAX, f32::min));
        let high = [0, 1].map(|a| uvs.iter().map(|uv| uv[a]).fold(f32::MIN, f32::max));
        for (vertex, uv) in quad.iter_mut().zip(uvs) {
            let along = |a: usize| if high[a] > low[a] { (uv[a] - low[a]) / (high[a] - low[a]) } else { 0.5 };
            *vertex = vertex.with_fine_uv([u0 + (u1 - u0) * along(0), v0 + (v1 - v0) * along(1)]);
        }
    }
}

/// A picture's silhouette hung by its tail (`relief::Hung`): stood on end
/// in the plane of the ridge, turned so its long axis hangs plumb, and
/// mirrored through that plane into a solid -- a pebble's relief has no
/// underside, since it lies on one.
///
/// `hang` is where the tail is, in the model's sixteenths; `scale` is
/// sixteenths a texel.
///
/// **The face index is read off the winding of what is emitted**, not
/// turned by a table: a silhouette hung plumb is turned by whatever angle
/// its picture was drawn at, which no quarter-turn table holds, and the
/// shader makes the light's direction out of that index. Snapped to the
/// nearest of six, which is all a light word says (`item_model::nearest_face`).
#[allow(clippy::too_many_arguments)]
fn push_hung_silhouette(
    at: [f32; 3],
    hung: &crate::engine::relief::Hung,
    layer: u32,
    hang: [f32; 3],
    scale: f32,
    quarters: u32,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    let (sky, block_light) = (light & 0x0F, (light >> 4) & 0x0F);
    let [dx, dy] = hung.down;
    // In the picture x runs right and y down; `down` goes to -Y, and the
    // axis across it to X by (dy, -dx), which is the choice that keeps the
    // picture's winding: the map from (x, height, y) to (X, Y, Z) has
    // determinant dx^2 + dy^2 = 1 for the front half and -1 for the mirror.
    let place = |[x, h, y]: [f32; 3], side: f32| -> [f32; 3] {
        let (px, py) = (x - hung.tail[0], y - hung.tail[1]);
        let model = [
            hang[0] + scale * (px * dy - py * dx),
            hang[1] - scale * (px * dx + py * dy),
            hang[2] + side * scale * h,
        ];
        let (cx, cz) = (model[0] / 16.0 - 0.5, model[2] / 16.0 - 0.5);
        let (rx, rz) = match quarters % 4 {
            1 => (cz, -cx),
            2 => (-cx, -cz),
            3 => (-cz, cx),
            _ => (cx, cz),
        };
        [at[0] + rx + 0.5, at[1] + model[1] / 16.0, at[2] + rz + 0.5]
    };
    for side in [1.0f32, -1.0] {
        for facet in &hung.relief.drawn {
            let mut corners = [0, 1, 2, 3].map(|k| (place(facet.corners[k], side), facet.uv[k]));
            if side < 0.0 {
                // A mirror turns every quad inside out; run it the other way.
                corners.reverse();
            }
            let p = |k: usize| glam::Vec3::from_array(corners[k].0);
            let face = crate::engine::item_model::nearest_face((p(1) - p(0)).cross(p(2) - p(1)));
            let packed = pack_light(sky, block_light, 3, face);
            let base = vertices.len() as u32;
            for (corner, uv) in corners {
                vertices.push(Vertex::new(corner, [0.0, 0.0], layer, packed).with_fine_uv(uv));
            }
            indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }
}

#[cfg(test)]
thread_local! {
    /// **Goods on a rack hanging still in any wind**, as they did before
    /// `swing_on_hook`: the "before" of `rack_repro`'s clip.
    pub(crate) static RACK_GOODS_STILL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The sky light, of fifteen, a rack's goods must have to be in the wind:
/// `breeze`'s "out in it", so the eaves of a tree still count as outside and
/// a doorway three blocks in does not.
const GOODS_IN_THE_WIND: u8 = 14;

/// Where each piece on a ridge reads the wind, as a cell off the one it hangs
/// in (`sway::ANCHOR_SHIFT`), taken in turn down the ridge. Nine cells, so no
/// two of a column's pieces and few of a rack's share one; none of them along
/// a line, so neighbours are not a wave passing down the ridge.
const HOOK_PHASES: [(f32, f32); 9] = [(0.0, 0.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0), (-1.0, 0.0), (0.0, 1.0), (1.0, 0.0), (-1.0, -1.0), (0.0, -1.0)];

/// **A thing hung on a rack swings on its hook in the wind** ("мясо и рыба
/// на сушилке должны качаться на ветру"): `piece` is the vertices of one
/// hung thing -- a strip of meat, a fish and its cord -- and `hook` the
/// height it hangs from, in the chunk's units.
///
/// It is the grass's wind (`engine::sway`), held from above as hanging moss
/// is: each corner carries how far below the hook it hangs, and the shader
/// moves it that much along the world's wind -- nought at the hook, most at
/// the free end, so a piece turns about its hook the way a pendulum does at
/// the angles a wind gives (a lean of a few degrees and a flutter about it).
/// The strength is the world's wind and the player's setting, as for every
/// plant; a calm is a calm.
///
/// **Each piece its own phase.** The waves the wind is made of are read at
/// one place a piece (`Vertex::anchored`), so a piece swings as one body and
/// does not shear; and that place is a cell round the one it hangs in, a
/// different one for each piece down the ridge (`HOOK_PHASES`) -- the waves
/// are a few blocks long, so a cell apart is a third of a swing apart, and
/// four strips hung a few sixteenths apart do not move as one curtain.
///
/// **Not under a roof**: a rack whose sky light is under
/// [`GOODS_IN_THE_WIND`] hangs still -- the wind in a hut is not the wind
/// outside it. Read when the chunk is meshed, from the light the rack is lit
/// by, so a roof put up over a rack stills it at the remesh the roof causes.
///
/// The pieces were cut with a fine coordinate, which has no room for the
/// reach (`Vertex::swaying`); one that swings wears the same place in its
/// picture as a part coordinate (`PART_UV_BIT`), a quarter of a texel at
/// worst from where it was. Rejected: **swinging them on the CPU**, as the
/// frame draws a chest's lid -- a rack is in the chunk mesh, and moving it
/// would be a remesh a frame or a second mesh for everything hung in the
/// world; and **a rotation about the hook in the shader**, which is a hinge
/// and an axis a vertex would have to carry, for a swing a few degrees wide
/// that the shear already draws.
fn swing_on_hook(piece: &mut [Vertex], hook: f32, which: usize, sky: u8) {
    #[cfg(test)]
    if RACK_GOODS_STILL.with(std::cell::Cell::get) {
        return;
    }
    if sky < GOODS_IN_THE_WIND {
        return;
    }
    let Some(first) = piece.first() else { return };
    let (dx, dz) = HOOK_PHASES[which % HOOK_PHASES.len()];
    let root = [first.position[0].floor() + dx, first.position[2].floor() + dz];
    for vertex in piece.iter_mut() {
        let below = (hook - vertex.position[1]).max(0.0);
        let mut moved = *vertex;
        if moved.uv & FINE_UV_BIT != 0 {
            moved = moved.with_part_uv(vertex.uv());
        }
        *vertex = moved.swaying(crate::engine::sway::reach_bits(below)).anchored(root);
    }
}

/// What hangs under one column of a whole rack's ridge, in the rack model's
/// sixteenths before `quarters` turns it: the goods of row `goods` of
/// `rack::HANGING`, along `x0 .. x0 + 10`, under a ridge whose underside is
/// at `ridge`.
///
/// **A rack hangs a fish or a strip of meat, not a flat board.** This was
/// one slab twelve sixteenths by eight wearing the good's carried picture:
/// a board with a fish painted on it, and the picture's transparent margin
/// cut out of the board. Each good is now hung the way it is hung to dry,
/// and looks like itself from any side:
///
/// * **a hide or leather** is thrown over the ridge, one side longer than
///   the other -- still the stretched hide the lone frame shows;
/// * **meat** is thin strips draped over the ridge, four to a column, of
///   four lengths, since a haunch is cut into strips to be dried;
/// * **fish** hang by the tail from a cord looped round the ridge, three to a
///   column, each its own silhouette (`relief::Hung`), and **fronds** two,
///   built of boxes;
/// * **peat** is two sods hung on cords.
///
/// **The fish and the meat are off the texel grid, on purpose and by the
/// owner's word.** "Всё воксельное" put every good here on the grid
/// (`logic::voxel_grid`): the fish became a fin, a body and a head of whole
/// texels, the meat three strips a texel thick. Neither read as what it was,
/// and the owner asked for the old ones back ("верни то что было"). They are
/// drawn as they were, by `push_dressed_as_written` and
/// `push_hung_silhouette`, and the grid test leaves these two rows out and
/// says why. The hide, the leather, the sods and the fronds stay on the grid.
///
/// Raw on one column and cured on the other still reads from across the
/// camp (`rack::columns_showing`): strips of red beside strips of brown.
#[allow(clippy::too_many_arguments)]
fn hang_goods(
    at: [f32; 3],
    goods: u8,
    x0: f32,
    ridge: f32,
    quarters: u32,
    textures: &crate::engine::texture::FaceLayers,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    use primitive_shared::types as t;
    let Some(Some(item)) = primitive_shared::rack::HANGING.get(goods as usize).copied() else {
        return;
    };
    // The far column's pieces take their phases after the near column's
    // four (`swing_on_hook`).
    let column = if x0 >= 16.0 { 4 } else { 0 };
    #[cfg(test)]
    if hangs_as_written(item) && RACK_GOODS_AS_VOXELS.with(std::cell::Cell::get) {
        hang_goods_as_voxels(at, item, x0, ridge, quarters, textures, light, vertices, indices);
        return;
    }
    // The ridge is a pole two sixteenths square across z 7..9
    // (`misc/drying_rack_2x2.bbmodel`), its underside at `ridge`.
    const RIDGE_THICK: f32 = 2.0;
    const RIDGE_Z: (f32, f32) = (7.0, 9.0);
    let top = ridge + RIDGE_THICK;
    // Thrown over the ridge: a sheet down each side, a texel off the ridge's
    // faces, and a fold over its top that runs out over both sheets. The
    // sheets' tops meet the fold's underside and their outer faces its ends,
    // so every face is either in the open or flush with one pointing the
    // other way (`model_overlap`).
    let drape = |from: f32, to: f32, front: f32, back: f32, dress: Dress, v: &mut Vec<Vertex>, i: &mut Vec<u32>| {
        push_dressed(at, [from, front, 6.0], [to, top, 7.0], quarters, dress, light, v, i);
        push_dressed(at, [from, back, 9.0], [to, top, 10.0], quarters, dress, light, v, i);
        push_dressed(at, [from, top, 6.0], [to, top + 1.0, 10.0], quarters, dress, light, v, i);
    };
    // A cord from the ridge down to `low`, at `x`, and a loop of it round the
    // ridge: a texel square, running down the middle of what it holds. The
    // loop reaches a texel under the ridge, so a cord is at least two long or
    // it is all loop.
    let cord = Dress::of(t::BLOCK_CORD, None, textures);
    let tie = |x: f32, low: f32, v: &mut Vec<Vertex>, i: &mut Vec<u32>| {
        push_dressed(at, [x, low, 8.0], [x + 1.0, ridge - 1.0, 9.0], quarters, cord, light, v, i);
        push_dressed(at, [x, ridge - 1.0, 6.0], [x + 1.0, top + 1.0, 10.0], quarters, cord, light, v, i);
    };

    match t::block_kind(item) {
        // The stretched hide the lone frame wears, drawn for its slab and so
        // worn uncropped (`Material::StretchedHide`).
        t::BLOCK_HIDE => drape(x0 + 1.0, x0 + 9.0, 17.0, 19.0, Dress::Material(textures.layer_for_face(t::BLOCK_HIDE, 0), false), vertices, indices),
        t::BLOCK_LEATHER => drape(x0 + 1.0, x0 + 9.0, 18.0, 19.0, Dress::of(item, None, textures), vertices, indices),
        t::BLOCK_RAW_MEAT
        | t::BLOCK_DRIED_MEAT
        | t::BLOCK_SALTED_MEAT
        | t::BLOCK_DRIED_SALTED_MEAT
        // ...and smoked, in the smoke's brown (`smoking`): strips hung over
        // the pole as the dried ones are, so a smokehouse's ridge reads as a
        // larder and not as something new.
        | t::BLOCK_SMOKED_MEAT => {
            // Raw meat has a material with no holes -- the flesh a carcass
            // is cut open to -- and the cured kinds only their icons.
            let material = (t::block_kind(item) == t::BLOCK_RAW_MEAT).then_some((t::BLOCK_RAW_MEAT, true));
            let dress = Dress::of(item, material, textures);
            // **Four thin strips, as the rack hung them before "Всё
            // воксельное"**, and as the owner asked to have them back: half
            // a sixteenth thick and a sixteenth and a half wide, off the grid
            // (`push_dressed_as_written`). Rounded onto the grid they were
            // three planks a texel thick, which read as boards on a pole.
            //
            // Four lengths, so the strips read as cut by hand and not as a
            // comb; the back halves a little shorter, as a strip thrown over
            // a pole falls.
            const STRIPS: [(f32, f32); 4] = [(0.8, 18.6), (3.2, 20.2), (5.6, 17.9), (8.0, 19.4)];
            const THICK: f32 = 0.5;
            // A tenth of a sixteenth clear of the ridge's faces, which are
            // at z 7 and 9 since the frame went on the grid (it was a pole a
            // sixteenth and a half thick, 7.25..8.75, when these were drawn):
            // so the clearance is the one they had, from the pole as it is.
            let (near, far) = (RIDGE_Z.0 - 0.1 - THICK, RIDGE_Z.1 + 0.1 + THICK);
            for (n, (dx, low)) in STRIPS.into_iter().enumerate() {
                let piece = vertices.len();
                let (from, to) = (x0 + dx, x0 + dx + 1.6);
                let back = low + 1.6;
                // A sheet down each side and a fold over the top, the fold
                // bigger than the sheets every way by more than the depth
                // buffer needs to keep two faces apart
                // (`model_overlap::CLEARANCE`): a hair less and the fold and
                // the sheet under it boil where they meet.
                push_dressed_as_written(at, [from, low, near], [to, top + 0.3, near + THICK], quarters, dress, light, vertices, indices);
                push_dressed_as_written(at, [from, back, far - THICK], [to, top + 0.3, far], quarters, dress, light, vertices, indices);
                push_dressed_as_written(
                    at,
                    [from - 0.2, top, near - 0.2],
                    [to + 0.2, top + THICK, far + 0.2],
                    quarters,
                    dress,
                    light,
                    vertices,
                    indices,
                );
                swing_on_hook(&mut vertices[piece..], at[1] + top / 16.0, n + column, light & 0x0F);
            }
        }
        // **Hay hangs as the sods do**: two hanks, each on its cord.
        t::BLOCK_PEAT | t::BLOCK_DRIED_PEAT | t::BLOCK_HAY => {
            let material = (t::block_kind(item) == t::BLOCK_PEAT).then_some((t::BLOCK_PEAT, true));
            let dress = Dress::of(item, material, textures);
            // Two sods, each on its own cord, at two heights.
            for (dx, cord_length) in [(2.0, 2.0), (7.0, 3.0)] {
                let x = x0 + dx;
                let low = ridge - cord_length;
                tie(x, low, vertices, indices);
                push_dressed(at, [x - 1.0, low - 3.0, 7.0], [x + 2.0, low, 10.0], quarters, dress, light, vertices, indices);
            }
        }
        // Fronds: two long ribbons of the frond, each on a cord.
        t::BLOCK_KELP_FROND | t::BLOCK_DRIED_KELP => {
            let dress = Dress::of(item, None, textures);
            for (dx, cord_length, length) in [(2.0, 2.0, 9.0), (6.0, 3.0, 8.0)] {
                let x = x0 + dx;
                let tail = ridge - cord_length;
                tie(x, tail, vertices, indices);
                push_dressed(at, [x - 1.0, tail - length, 8.0], [x + 2.0, tail, 9.0], quarters, dress, light, vertices, indices);
            }
        }
        // Fish, and whatever a later row adds: **the thing's own silhouette,
        // hung by its tail** (`push_hung_silhouette`), as the rack drew it
        // before "Всё воксельное" and as the owner asked to have it back.
        // For three weeks a fish here was a fin, a body and a head of whole
        // texels: three bricks stacked on a cord, which nobody took for a
        // fish.
        //
        // Three to a column, the middle one lower and hung a little behind
        // the other two: a fish is up to three and a half sixteenths across
        // once its slant is taken out, wider than the three and a third
        // between cords, and two fish overlapping in one plane are two faces
        // the depth buffer cannot tell apart (`model_overlap`).
        _ => {
            let Some(hung) = textures.hung(item) else {
                return;
            };
            let layer = hung_picture(item, textures);
            let cord = Dress::of(t::BLOCK_CORD, None, textures);
            // Half a sixteenth a texel: a fish drawn corner to corner of its
            // picture hangs a little over half a block long.
            const SCALE: f32 = 0.5;
            for (n, (dx, cord_length, z)) in [(1.7, 0.9, 8.0), (5.0, 2.0, 8.4), (8.3, 1.3, 8.0)].into_iter().enumerate() {
                let piece = vertices.len();
                let x = x0 + dx;
                let tail = ridge - cord_length;
                // The cord from the ridge down to the tail, down the middle
                // of the fish so its faces are inside it rather than a hair
                // off its own; and a loop of it round the ridge, a quarter of
                // a sixteenth clear of the pole on every side.
                let low = tail - 0.4;
                push_dressed_as_written(at, [x - 0.2, low, z - 0.2], [x + 0.2, ridge, z + 0.2], quarters, cord, light, vertices, indices);
                push_dressed_as_written(
                    at,
                    [x - 0.4, ridge - 0.25, RIDGE_Z.0 - 0.25],
                    [x + 0.4, top + 0.25, RIDGE_Z.1 + 0.25],
                    quarters,
                    cord,
                    light,
                    vertices,
                    indices,
                );
                push_hung_silhouette(at, hung, layer, [x, tail, z], SCALE, quarters, light, vertices, indices);
                swing_on_hook(&mut vertices[piece..], at[1] + top / 16.0, n + column, light & 0x0F);
            }
        }
    }
}

/// How far a pile's log is bevelled at each of its four long edges, in
/// sixteenths: what makes a log of boxes read round.
///
/// **One sixteenth**, a texel of bark off each corner of a log a little over
/// five across. Square logs are what the pit kiln draws, and from the side a
/// stack of square logs is a wall of bark with seams in it -- the cube
/// again. A bevel puts a dark notch
/// where two logs meet, and the notches are what the eye counts.
const PILE_LOG_BEVEL: f32 = 1.0;

/// An unlit pile of logs, in its cell's space: the logs in it
/// (`pit::PILE_LOGS_AT`), each lying the length of the cell along z with its
/// cut ends facing north and south, in the wood the pile is made of.
///
/// **What it replaced.** A pile was the cube its row describes, wearing the
/// log's end picture on its four sides and the bark on its top, the same
/// whatever the count -- "у дровницы непонятная текстура": one picture of
/// rings sixteen texels across does not read as eight logs, it reads as a
/// strange block. Now one log is one log lying on the grass, and eight are a
/// woodpile three, two and three high.
///
/// **Each end wears the middle of the end picture**, so every log shows its
/// own heart and rings, cut to its size (`FINE_UV_BIT`) and never squeezed:
/// the log is written centred on the cell and moved into place by `at`,
/// which moves the corners and not the place in the picture they read.
///
/// **Written standing and laid down by a hinge** (`Swing`, a quarter about
/// x) rather than written lying, and the reason is the bark's grain.
/// `face_uv` reads a side's `v` down the cell's height, so a box written
/// lying wears the grain of a standing trunk -- across the log, which from
/// two paces reads as corrugated iron. Written standing, the grain runs up
/// the log; laid down, it runs along it, and the four faces are lit as the
/// directions they come to point (`Swing::face_after`).
///
/// Each log is a cross of three boxes -- the core the full height of the
/// log and a slab on either flank a bevel shorter -- so its four long edges
/// are notched a sixteenth ([`PILE_LOG_BEVEL`]). The slabs' inner faces lie
/// inside the core and are left out.
pub(crate) fn log_pile_block(
    at: [f32; 3],
    block: BlockId,
    textures: &crate::engine::texture::FaceLayers,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    use primitive_shared::pit::pile_log_boxes;
    use primitive_shared::types::furniture_wood;
    let log = primitive_shared::wood::WOODS[furniture_wood(block)].log;
    let end = textures.layer_for_face(log, crate::engine::texture::FACE_TOP);
    let bark = textures.layer_for_face(log, 2);
    let layers = [end, end, bark, bark, bark, bark];
    let (sky, block_light) = (light & 0x0F, (light >> 4) & 0x0F);
    // A quarter turn about x through the middle of the cell: written (x, y,
    // z) lies at (x, 1 - z, y), so the written height becomes the length
    // along z and the written z the height -- centred, a log's middle.
    let lay = Swing { axis: 0, pivot: [0.0, 0.5, 0.5], angle: std::f32::consts::FRAC_PI_2 };
    let b = PILE_LOG_BEVEL;
    // **Each log's edges on the texel grid**, where a third of a cell is five
    // and a third sixteenths: the rows are 0..5, 5..11 and 11..16 across and
    // up, the middle course in the grooves at 3..8 and 8..13. So the middle
    // log of a course is a texel fatter than the two beside it, which a
    // woodpile's logs are anyway, and no log's edge falls inside a texel
    // (`on_the_grid`, `logic::voxel_grid`). The collider keeps its thirds
    // (`pit::pile_log_boxes`): a third of a texel is not a step anybody's
    // feet can find.
    let texel = |cells: f32| (cells * 16.0 + 0.5).floor();
    for (from, to) in pile_log_boxes(block) {
        let (x0, x1) = (texel(from[0]), texel(to[0]));
        let (y0, y1) = (texel(from[1]), texel(to[1]));
        // Written lying along y and turned onto z by `lay`, which puts the
        // written z at the height `16 - z`: so the height y0..y1 is written
        // as 16 - y1..16 - y0.
        let (z0, z1) = (16.0 - y1, 16.0 - y0);
        // (from, to, faces left out): the core, the west slab, the east slab.
        let parts: [([f32; 3], [f32; 3], u8); 3] = [
            ([x0 + b, 0.0, z0], [x1 - b, 16.0, z1], 0),
            ([x0, 0.0, z0 + b], [x0 + b, 16.0, z1 - b], 1 << 2),
            ([x1 - b, 0.0, z0 + b], [x1, 16.0, z1 - b], 1 << 3),
        ];
        for (part_from, part_to, open) in parts {
            push_box_moved(at, part_from, part_to, 0, Some(lay), layers, true, sky, block_light, 0, open, vertices, indices);
        }
    }
}

/// **A hollow log** (`primitive_shared::hollow`): its four walls, in the
/// bark and the end grain of the log it rotted out of, with the punk wood of
/// the row's own bottom picture lining the core.
///
/// **The lying log's own picture, texel for texel.** The walls are written
/// where they lie in the cell, and every face wears the piece of its picture
/// that the cube path would put there on a lying log of the same wood
/// (`face_uv`, then the lying block's quarter turn, `axis_uv_turn`). So the
/// bark runs along the trunk exactly as the sound log's beside it does, and
/// the ends are that log's own end picture with the hole cut out of it -- a
/// ring round a hole in the wood's own colours, with no picture of a ring
/// drawn for it. `mesh_hollow_tests` holds the two to each other face by
/// face. **This replaced a tube written standing and laid down by a quarter
/// turn**, as the log pile's logs are (`log_pile_block`): the grain came out
/// along the trunk, but turned half round on the flanks and a quarter round
/// on the ends, and a birch's dashes read as big upright ovals beside the
/// lying birch next to it.
///
/// **An outer face is left out where it is buried** (`near`, the six cells
/// round it in the mesher's face order): against anything opaque, and
/// against another hollow log wherever that log's face toward this one is
/// whole, or both faces are ends -- a row of hollow logs is one tube, with
/// no rings drawn inside it where two cells meet. A whole side against
/// another log's end stays: the end has a hole in it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn hollow_log_block(
    at: [f32; 3],
    block: BlockId,
    near: [BlockId; 6],
    textures: &crate::engine::texture::FaceLayers,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    use primitive_shared::hollow;
    use primitive_shared::types::Axis;
    let axis = hollow::axis(block);
    let lying = primitive_shared::types::oriented(hollow::log_of(block), axis);
    let inside = textures.layer_for_face(primitive_shared::types::BLOCK_HOLLOW_LOG, crate::engine::texture::FACE_BOTTOM);
    let (sky, block_light) = (light & 0x0F, (light >> 4) & 0x0F);
    // Which axis each world face looks along: 0 y, 1 x, 2 z, by pairs.
    let face_axis = |face: usize| match face / 2 {
        1 => Axis::X,
        2 => Axis::Z,
        _ => Axis::Y,
    };
    let buried = |face: usize| {
        let next = near[face];
        if primitive_shared::types::is_opaque(next) {
            return true;
        }
        if !hollow::is_hollow_log(next) {
            return false;
        }
        let looking = face_axis(face);
        let theirs_is_an_end = hollow::axis(next) == looking;
        !theirs_is_an_end || axis == looking
    };
    // The lying log's picture on each world face, and its quarter turn: the
    // bark and the ends as the cube path draws the sound log.
    let pictures: [u32; 6] = std::array::from_fn(|face| textures.layer_for_face(lying, face));
    let turns: [u32; 6] = std::array::from_fn(|face| axis_uv_turn(axis, face));
    let (core_lo, core_hi) = hollow::core(axis);
    for (lo, hi) in hollow::walls(axis) {
        let mut open = 0u8;
        let mut layers = pictures;
        for (face, layer) in layers.iter_mut().enumerate() {
            let (normal, outward) = match face {
                0 => (1, 1.0),
                1 => (1, -1.0),
                2 => (0, 1.0),
                3 => (0, -1.0),
                4 => (2, 1.0),
                _ => (2, -1.0),
            };
            let plane = if outward > 0.0 { hi[normal] } else { lo[normal] };
            if plane <= 0.0 || plane >= 1.0 {
                // On the cell's own face: bark or an end, unless buried.
                if buried(face) {
                    open |= 1 << face;
                }
                continue;
            }
            // Inside the cell: the core's lining if the face looks into the
            // core, and buried in the next wall if it does not.
            let mut probe = [0.0f32; 3];
            for k in 0..3 {
                probe[k] = (lo[k] + hi[k]) * 0.5;
            }
            probe[normal] = plane + outward * 0.01;
            let in_core = (0..3).all(|k| probe[k] > core_lo[k] && probe[k] < core_hi[k]);
            if in_core {
                *layer = inside;
            } else {
                open |= 1 << face;
            }
        }
        push_box_with_turns(
            at,
            lo.map(|c| c * 16.0),
            hi.map(|c| c * 16.0),
            0,
            None,
            layers,
            true,
            sky,
            block_light,
            0,
            open,
            turns,
            vertices,
            indices,
        );
    }
}

// ---- the torch ----
//
// **One head, on every torch there is.** A torch is a stick with a wad bound
// to its end, and the game has two: the one carried in the hand
// (`types::BLOCK_TORCH`, three states) and the standing one driven into the
// ground (`types::BLOCK_STANDING_TORCH`, a pole and a top). Both are drawn
// with [`torch_head`], from the same boxes and the same pictures, so the fire
// on a pole at the camp, in the hand, in somebody else's hand and lying in
// the grass is one fire -- and a change to the head is a change to all four.
//
// What it replaced, and why it was not kept:
//
// * **The hand torch was its icon given a texel of thickness**, with the
//   flame a flat quad laid over the head. Turned to the edge -- a swing,
//   anybody else holding it seen from the side -- it was a sliver of a stick
//   and a sliver of fire; and dropped, it was a sticker on the grass.
// * **The standing torch was a pole and a box of embers with the hearth's
//   own two crossed quads on top**: a campfire's flame, drawn to fill a cell
//   inside a ring of stones, standing most of a cell wide on a wad five
//   sixteenths across, with no binding at all. Its wad also sat half a texel
//   off the grid (5.5 to 10.5), which `on_the_grid` rounded to a wad six
//   across.
//
// Rejected: **a model file** (`assets/models`) for the head. The head is the
// same in five states and three places, and what differs between them --
// which picture, whether there is fire, whether the wad has burnt to a stub --
// is the block's state, which a file cannot read.

/// Where a hand torch's head sits on its stick, in sixteenths: the binding
/// starts here. **The icon's own layout** (`tools/torch.png`: seven texels of
/// stick, the cord at row eight), because the hand holds the model exactly
/// where it held the icon (`hand::held_transform`) -- a head anywhere else
/// would be a torch held by a different place than every pose was tuned for.
pub(crate) const HAND_TORCH_FOOT: f32 = 7.0;

/// The head's boxes, in sixteenths, standing on its foot at nought.
///
/// **Four across on a stick two across**, the icon's proportions, and the
/// binding as wide as the wad: on the texel grid a ring round a stick two
/// wide is four wide or nothing, and the cord reads as cord by its picture
/// (`generate_torch_wad`, rows thirteen and fifteen), not by standing proud.
pub(crate) const TORCH_BINDING: ([f32; 3], [f32; 3]) = ([6.0, 0.0, 6.0], [10.0, 1.0, 10.0]);
pub(crate) const TORCH_WAD: ([f32; 3], [f32; 3]) = ([6.0, 1.0, 6.0], [10.0, 5.0, 10.0]);
/// ...the knot of fibre on top of a fresh one, which the fire takes first...
const TORCH_CROWN: ([f32; 3], [f32; 3]) = ([7.0, 5.0, 7.0], [9.0, 7.0, 9.0]);
/// ...and what is left of the wad once it has burnt: half as tall, with a
/// lump of char where the crown was.
const TORCH_STUB: ([f32; 3], [f32; 3]) = ([6.0, 1.0, 6.0], [10.0, 3.0, 10.0]);
const TORCH_STUB_KNOT: ([f32; 3], [f32; 3]) = ([7.0, 3.0, 7.0], [9.0, 4.0, 9.0]);

/// **The fire: two crossed cards through the head's axis, and a small solid
/// core inside them.**
///
/// The cards wear the torch's drawing of fire, one on its drawn sheet and one
/// on the sheet mirrored and half a loop late (`FaceLayers::torch_flame`), so
/// they never show one silhouette at right angles to itself and never swell
/// together. The core is a knot of embers two texels across at full fire, so
/// from straight above -- where crossed cards are an X of two lines -- the
/// middle of the fire is still a bright thing, not a gap.
///
/// **Rejected, after it was built and shown**: the fire as three boxes
/// stepped in 6-4-2, each wearing the drawing cut out by its alpha. The
/// owner: "оно как куб с прозрачными частями" -- a box's four faces wear the
/// drawing four times with straight vertical edges where they meet, and
/// through the cut-out the far faces drew the same box again; from any angle
/// but straight on it read as a lantern with holes, not as fire. A card has
/// no edges but the drawing's own.
///
/// `TORCH_FIRE_CARD` is the card's side in sixteenths: the whole sixteen
/// texels of the drawing on twelve, so the tongue -- seven texels by
/// fourteen in its picture -- is five sixteenths across by ten and a half
/// tall over a head four across. A sprite, as the hearth's fire and a tuft of
/// grass are: a picture laid on a card, and not boxes on the texel grid.
/// `TORCH_FIRE_FOOT` is where the drawing's bottom row stands, two texels
/// down the wad -- a fire wraps what it burns -- and `TORCH_CORE` sits on the
/// wad's top inside the cards' foot.
const TORCH_FIRE_CARD: f32 = 12.0;
const TORCH_FIRE_FOOT: f32 = 3.0;
const TORCH_CORE: ([f32; 3], [f32; 3]) = ([7.0, 5.0, 7.0], [9.0, 7.0, 9.0]);

/// The two crossed cards of a torch's fire, `foot` the drawing's bottom row
/// over the middle of the cell at `at`. Lit as face 0 at full fire, as the
/// hearth's flame is (`flame_block`): a flame has no side darker than another.
fn torch_fire_cards(at: [f32; 3], foot: f32, textures: &crate::engine::texture::FaceLayers, sky: u8, vertices: &mut Vec<Vertex>, flames: &mut Vec<u32>) {
    let packed = pack_light(sky, primitive_shared::types::MAX_LIGHT, 3, 0);
    let half = TORCH_FIRE_CARD * T * 0.5 * std::f32::consts::FRAC_1_SQRT_2;
    let (bottom, top) = (at[1] + foot * T, at[1] + (foot + TORCH_FIRE_CARD) * T);
    let middle = [at[0] + 0.5, at[2] + 0.5];
    for (sheet, (dx, dz)) in [(0u32, (half, half)), (1, (half, -half))] {
        let layer = textures.torch_flame(sheet);
        let base = vertices.len() as u32;
        let (a, b) = ([middle[0] - dx, middle[1] - dz], [middle[0] + dx, middle[1] + dz]);
        let corners = [[a[0], bottom, a[1]], [b[0], bottom, b[1]], [b[0], top, b[1]], [a[0], top, a[1]]];
        for (corner, uv) in corners.into_iter().zip([[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]]) {
            vertices.push(Vertex::new(corner, uv, layer, packed));
        }
        flames.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

/// What a torch's head is in this state. `None` for everything that is not
/// a torch.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum TorchHead {
    /// A hand torch wadded with fibre, not yet lit.
    Fibre,
    /// A standing torch's lump of resin, as it is carried before it is set
    /// up (the top a pole is set up with is lit at once).
    Resin,
    /// Alight: embers through the wad, and the fire on it.
    Lit,
    /// Burnt out: a stub of char on a scorched binding.
    Spent,
}

impl TorchHead {
    pub(crate) fn of(block: BlockId) -> Option<TorchHead> {
        use primitive_shared::types as t;
        match t::block_kind(block) {
            t::BLOCK_TORCH => Some(TorchHead::Fibre),
            t::BLOCK_TORCH_LIT | t::BLOCK_STANDING_TORCH_LIT | t::BLOCK_WALL_TORCH => Some(TorchHead::Lit),
            t::BLOCK_TORCH_SPENT | t::BLOCK_STANDING_TORCH_OUT | t::BLOCK_WALL_TORCH_OUT => Some(TorchHead::Spent),
            t::BLOCK_STANDING_TORCH => Some(TorchHead::Resin),
            _ => None,
        }
    }

    /// The row whose picture the wad wears (`blocks.toml`: each torch row's
    /// `all` is its head's material, and its `item` the icon).
    fn picture(self) -> BlockId {
        use primitive_shared::types as t;
        match self {
            TorchHead::Fibre => t::BLOCK_TORCH,
            TorchHead::Resin => t::BLOCK_STANDING_TORCH,
            TorchHead::Lit => t::BLOCK_TORCH_LIT,
            TorchHead::Spent => t::BLOCK_TORCH_SPENT,
        }
    }
}

/// **A torch's head**, its binding's foot at `at`: the cord, the wad, and on
/// a lit one the fire, which goes into `flames` -- the cut-out pass in the
/// world, where the tongue's empty texels are let through.
///
/// **A lit wad is drawn at full fire**, as the flame is: it is embers, and
/// embers lit by the room would go dark in exactly the dark a torch is for.
/// The binding is lit by the room, so the glow stops at the cord.
#[allow(clippy::too_many_arguments)]
pub(crate) fn torch_head(
    at: [f32; 3],
    head: TorchHead,
    textures: &crate::engine::texture::FaceLayers,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    flames: &mut Vec<u32>,
) {
    let (sky, block_light) = (light & 0x0F, (light >> 4) & 0x0F);
    let full = primitive_shared::types::MAX_LIGHT;
    let wad = textures.layer_for_face(head.picture(), 0);
    // Faces buried in the box above or below: the binding's top under the
    // wad, and the wad's bottom on the binding.
    const TOP: u8 = 1 << 0;
    const BOTTOM: u8 = 1 << 1;
    push_box_open(at, TORCH_BINDING.0, TORCH_BINDING.1, 0, wad, true, sky, block_light, TOP, vertices, indices);
    match head {
        TorchHead::Spent => {
            push_box_open(at, TORCH_STUB.0, TORCH_STUB.1, 0, wad, true, sky, block_light, BOTTOM, vertices, indices);
            push_box(at, TORCH_STUB_KNOT.0, TORCH_STUB_KNOT.1, 0, wad, true, sky, block_light, vertices, indices);
        }
        TorchHead::Fibre | TorchHead::Resin => {
            push_box_open(at, TORCH_WAD.0, TORCH_WAD.1, 0, wad, true, sky, block_light, BOTTOM, vertices, indices);
            push_box(at, TORCH_CROWN.0, TORCH_CROWN.1, 0, wad, true, sky, block_light, vertices, indices);
        }
        TorchHead::Lit => {
            push_box_open(at, TORCH_WAD.0, TORCH_WAD.1, 0, wad, true, sky, full, BOTTOM, vertices, indices);
            push_box(at, TORCH_CORE.0, TORCH_CORE.1, 0, wad, true, sky, full, vertices, indices);
            torch_fire_cards(at, TORCH_FIRE_FOOT, textures, sky, vertices, flames);
        }
    }
}

/// **A hand torch as a model**: a stick two sixteenths across and the head
/// on its end, standing on the bottom of its cell -- laid out on the icon
/// (`HAND_TORCH_FOOT`), so held through the icon's own transform it is
/// where the icon was. See [`torch_head`].
///
/// The stick wears the oak's bark, as the standing torch's pole does: one
/// stick, whichever torch it is.
pub(crate) fn hand_torch_model(
    block: BlockId,
    textures: &crate::engine::texture::FaceLayers,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    let Some(head) = TorchHead::of(block) else {
        return;
    };
    let (sky, block_light) = (light & 0x0F, (light >> 4) & 0x0F);
    let bark = textures.layer_for_face(primitive_shared::types::BLOCK_LOG, 2);
    // Open at the top: it ends inside the binding.
    push_box_open([0.0; 3], [7.0, 0.0, 7.0], [9.0, HAND_TORCH_FOOT, 9.0], 0, bark, true, sky, block_light, 1, vertices, indices);
    let mut flames = Vec::new();
    torch_head([0.0, HAND_TORCH_FOOT * T, 0.0], head, textures, light, vertices, indices, &mut flames);
    indices.extend(flames);
}

/// A standing torch's cell, in its cell's space: the pole in the lower cell,
/// and in the top one the head (`torch_head`) standing on the pole's end,
/// with its fire into `flames`.
///
/// **Two sixteenths across**, a haft's thickness (`BLOCK_WORKED_STICK`): the
/// pole is two hafts end to end, and a post as thick as a fence rail would
/// be a lamp-post, not a torch. The pole wears the bark the world already
/// has.
///
/// **The head stands on the floor of the top cell, and that is where the
/// light is.** The light map lights a torch from its top cell, and a lamp's
/// shadows are cast from that cell's middle (`lamp_shadow`); the fire runs
/// from three sixteenths up the cell to fifteen, so its middle is the
/// cell's to within a texel.
/// It used to stand on four sixteenths of pole with the hearth's flame lifted
/// over that, from half the cell to a quarter of the way into the cell above:
/// a flame whose middle was most of a quarter of a block off the light it was
/// drawn as the source of.
#[allow(clippy::too_many_arguments)]
pub(crate) fn standing_torch_block(
    at: [f32; 3],
    block: BlockId,
    textures: &crate::engine::texture::FaceLayers,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    flames: &mut Vec<u32>,
) {
    use primitive_shared::types::{block_kind, BLOCK_LOG, BLOCK_STANDING_TORCH};
    let (sky, block_light) = (light & 0x0F, (light >> 4) & 0x0F);
    if block_kind(block) == BLOCK_STANDING_TORCH {
        let pole = textures.layer_for_face(BLOCK_LOG, 2);
        push_box(at, [7.0, 0.0, 7.0], [9.0, 16.0, 9.0], 0, pole, true, sky, block_light, vertices, indices);
        return;
    }
    if let Some(head) = TorchHead::of(block) {
        torch_head(at, head, textures, light, vertices, indices, flames);
    }
}

/// A standing torch as it is carried: the pole, and on it the head of the
/// top it names -- resin, for the item itself.
fn standing_torch_model(
    block: BlockId,
    textures: &crate::engine::texture::FaceLayers,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    let mut flames = Vec::new();
    standing_torch_block([0.0; 3], primitive_shared::types::BLOCK_STANDING_TORCH, textures, light, vertices, indices, &mut flames);
    if let Some(head) = TorchHead::of(block) {
        torch_head([0.0, 1.0, 0.0], head, textures, light, vertices, indices, &mut flames);
    }
    indices.extend(flames);
}

// ---- the torch on a wall ----

/// How far a torch on a wall leans out of it: a sixteenth of a turn, a
/// little under twenty-three degrees. Upright it is a torch glued flat to
/// the stone with its fire licking the wall; much further out and the stick
/// is a shelf with a fire on its end. This is the lean of a torch pushed
/// into a ring or a crack, which is what a wall offers a stick.
pub(crate) const WALL_TORCH_LEAN: f32 = std::f32::consts::PI / 8.0;
/// How much stick shows under the head on a wall, in sixteenths, from the
/// wall's face to the binding.
///
/// **Six, and it was three.** Three kept the fire at two thirds of the cell,
/// near the light it is drawn as the source of, and what was on the wall
/// was a head with no torch under it -- the owner: "выглядит слишком
/// коротким". Six is most of the hand torch's seven, which is what a torch
/// pushed into a wall is; the fire stands in the upper half of its own cell
/// (`a_torch_on_a_wall_burns_in_its_own_cell`), its top in the cell above as
/// a standing torch's always was.
const WALL_TORCH_STICK: f32 = 6.0;
/// ...and how much of it is in the wall, behind the face. See
/// `wall_torch_block` for why there is any.
const WALL_TORCH_SOCKET: f32 = 3.0;

/// **A torch on a wall** (`types::BLOCK_WALL_TORCH`): the hand torch's own
/// stick and head (`torch_head`) leaning out of the wall behind the cell,
/// its foot on the wall's face. Written against the north wall (z nought)
/// and turned by the block's facing, as a blaze and a bracket are; the wall
/// is the one `types::support_at` names, so the torch is drawn on the wall
/// that holds it up.
///
/// **Built upright and leaned by a matrix**, through `place_carried` -- the
/// same arithmetic that holds a torch in a hand or lays one on the grass, so
/// a leaning box keeps its winding and is lit as the face it has become, and
/// the fire's cards keep their light as fire. The boxes go to `indices` and
/// the fire to `flames`, the cut-out pass, as on a pole.
///
/// **The stick goes into the wall** (`WALL_TORCH_SOCKET`), its axis meeting
/// the wall's face at the bottom of the cell, so the face cuts the whole
/// stick across and it comes out of the stone (`a_torch_on_a_wall_touches_its_wall`).
/// It used to stop at the face, its back lower edge put on the wall's plane:
/// a leaning box meets a plane along one edge, and from anywhere but square
/// on that is a stick standing on its corner a hair off the stone -- the
/// owner: "уголком не касается стены". The part in the wall is behind the
/// wall's face and never seen; the front of the stick crosses the face a
/// little under the cell's floor, which against a floor is under the floor's
/// top and against air is the stick going on into the wall below.
#[allow(clippy::too_many_arguments)]
pub(crate) fn wall_torch_block(
    at: [f32; 3],
    block: BlockId,
    textures: &crate::engine::texture::FaceLayers,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    flames: &mut Vec<u32>,
) {
    let Some(head) = TorchHead::of(block) else {
        return;
    };
    let (sky, block_light) = (light & 0x0F, (light >> 4) & 0x0F);
    let bark = textures.layer_for_face(primitive_shared::types::BLOCK_LOG, 2);
    let (mut model, mut solid, mut fire) = (Vec::new(), Vec::new(), Vec::new());
    push_box_open([0.0; 3], [7.0, -WALL_TORCH_SOCKET, 7.0], [9.0, WALL_TORCH_STICK, 9.0], 0, bark, true, sky, block_light, 1, &mut model, &mut solid);
    torch_head([0.0, WALL_TORCH_STICK * T, 0.0], head, textures, light, &mut model, &mut solid, &mut fire);
    let quarters = primitive_shared::types::block_facing(block).quarters();
    let centre = glam::Vec3::new(0.5, 0.0, 0.5);
    let transform = glam::Mat4::from_translation(glam::Vec3::from_array(at) + centre)
        * glam::Mat4::from_rotation_y(quarters as f32 * std::f32::consts::FRAC_PI_2)
        * glam::Mat4::from_translation(glam::Vec3::new(0.0, 0.0, -0.5))
        * glam::Mat4::from_rotation_x(WALL_TORCH_LEAN)
        * glam::Mat4::from_translation(-centre);
    let solid_count = solid.len();
    let mut placed = Vec::with_capacity(solid_count + fire.len());
    solid.extend(fire);
    place_carried(&model, &solid, transform, (sky, block_light), vertices, &mut placed);
    indices.extend_from_slice(&placed[..solid_count]);
    flames.extend_from_slice(&placed[solid_count..]);
}

// ---- the door ----

/// Half a door, in its cell's space: one slab of boards three sixteenths
/// thick, across the back of the cell shut and a quarter turn round open
/// (`types::door_quarters`), wearing its own half's picture.
///
/// **One box, and the picture is the door.** A door read as a door from
/// across a clearing is a board face with a frame round it and a handle,
/// and that is a picture, not a model -- a handle modelled a sixteenth
/// proud is four more boxes a door, in a wall of them, for a thing the eye
/// finds just as well painted. The thin faces wear the edge of the same
/// picture, which is the frame's stile, cropped rather than squeezed
/// (`push_box`).
///
/// **Written at its north and turned by `turned_from_north`**, the rack's
/// arrangement, so the slab turns the way `geometry::block_box` turns the
/// box a player walks into; `a_door_is_drawn_exactly_where_it_is_walked_into`
/// holds the two together for every facing, open and shut.
///
/// Which face of the door the handle is on is whichever way the picture
/// lands on each side of the slab, and the two sides are mirror images of
/// each other -- which is what a real door's two faces are: the handle is at
/// the free edge from both sides.
///
/// **`lights` is three: the edges, the front face and the back face**, and
/// the broad faces are lit from the rooms they look into. Light is kept per
/// cell and a shut door's own cell is dark (`types::light_opacity`), so the
/// door used to be drawn whole from the brighter of its neighbours: the
/// inside of a hut's door at noon was lit like the sunny side, and at night
/// the outside glowed with the hearth indoors. The front face looks through
/// the door's own cell to the one beyond; the back face is at the cell's
/// edge and looks straight into its neighbour (`door_face_offset`).
pub(crate) fn door_block(
    at: [f32; 3],
    block: BlockId,
    textures: &crate::engine::texture::FaceLayers,
    lights: [u8; 3],
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    use primitive_shared::types::{block_kind, DOOR_THICKNESS};
    // The kind, not the id: the picture is one for every facing, and the
    // facing is the box's to turn rather than the texture table's.
    let piece = if block_kind(block) == primitive_shared::types::BLOCK_DOOR_TOP {
        crate::engine::texture::WoodPiece::DoorTop
    } else {
        crate::engine::texture::WoodPiece::Door
    };
    let boards = crate::engine::texture::extra_in_wood(primitive_shared::types::furniture_wood(block), piece)
        .map_or_else(|| textures.layer_for_face(block_kind(block), 0), |index| textures.extra(index));
    // Face 4 is the box's +z (back), face 5 its -z (front), as written.
    const BACK: u8 = 1 << 4;
    const FRONT: u8 = 1 << 5;
    for (light, open) in [(lights[0], BACK | FRONT), (lights[1], !FRONT), (lights[2], !BACK)] {
        push_box_open(
            at,
            [0.0, 0.0, 16.0 - DOOR_THICKNESS * 16.0],
            [16.0, 16.0, 16.0],
            door_turn(block),
            boards,
            true,
            light & 0x0F,
            (light >> 4) & 0x0F,
            open,
            vertices,
            indices,
        );
    }
}

/// How far a door's box is turned from north, in the quarters `push_box` takes.
fn door_turn(block: BlockId) -> u32 {
    use primitive_shared::types::{door_quarters, Facing};
    turned_from_north(match door_quarters(block) {
        1 => Facing::East,
        2 => Facing::South,
        3 => Facing::West,
        _ => Facing::North,
    })
}

/// The neighbour a door's front (`toward_back` false) or back face looks
/// into: +z or -z as the box is written, turned the way `push_box_faces`
/// turns a corner.
fn door_face_offset(block: BlockId, toward_back: bool) -> (i32, i32) {
    let z = if toward_back { 1 } else { -1 };
    match door_turn(block) % 4 {
        1 => (z, 0),
        2 => (0, -z),
        3 => (-z, 0),
        _ => (0, z),
    }
}

/// A stake in its cell: a bundle of sharpened poles stood in the ground, or
/// three driven into the wall behind it -- `misc/stake.bbmodel` and
/// `misc/stake_wall.bbmodel`, in the wood's own bark with pale cut points.
///
/// **A model, and a bundle of spikes rather than one pole**, for "у кола нету
/// модели, и я хотел шипы, а не одну палку". It was two boxes of the row's
/// own picture -- a leaning pole drawn for the *pack*, mostly transparent --
/// laid on a two-sixteenths stick, so what stood in the world was a stick
/// with a few texels of bark on it and holes where the picture had none.
/// What a stake is for is keeping something off, and a thing that keeps
/// something off points at it from several sides: four poles leaning out
/// round one upright, each sharpened.
///
/// **Two poses and one block** (`types::STAKE_UPRIGHT`). A driven stake is
/// written pointing out of the -z wall and turned by its facing's own count
/// of quarters -- the turn `types::wall_behind` makes of that wall -- so the
/// cell that holds it up (`types::support_at`) is the cell it is drawn
/// driven into. **Not `turned_from_north`**, which it was: that counts the
/// other way round, and every stake driven into an east or a west wall was
/// drawn sticking out of the far side of its cell into the air, butt first,
/// while the wall behind it held it up. North and south are the same either
/// way, which is how it went unseen.
///
/// Rejected: the cross of two quads its row's shape would give
/// (`Shape::Cross`). A cross is the same picture from every side, so a
/// driven stake would look like a stake standing in the air beside a wall,
/// and turning it would show nothing -- which is what
/// `a_block_turns_when_it_is_placed_exactly_when_turning_it_would_show`
/// says out loud. The row keeps the cross for what it decides: a thing
/// walked through rather than into, and aimed at across its cell -- which is
/// where the spikes reach (`a_stake_is_aimed_at_round_what_is_drawn_of_it`).
pub(crate) fn stake_block(
    at: [f32; 3],
    block: BlockId,
    textures: &crate::engine::texture::FaceLayers,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    use crate::logic::models::{prop, Prop};
    let (model, quarters) = if primitive_shared::types::stake_is_upright(block) {
        (Prop::Stake, 0)
    } else {
        (Prop::StakeWall, primitive_shared::types::block_facing(block).quarters())
    };
    // Wood 0: the plain log's bark and planed wood -- a stake is cut from
    // sticks, which carry no wood of their own.
    push_prop(at, prop(model), quarters, false, Hinged::Whole, |_| 0, 0, textures, light, vertices, indices);
}

// ---- steps ----

/// A step, in its cell's space: the tread, the lower half of the cell, and
/// the riser over the back of it, cut or joined at a corner of two flights
/// by the steps round it (`geometry::StepShape`) -- the boxes
/// `geometry::step_boxes` collides, taken in their written pose from the
/// same list (`geometry::step_pose_boxes`) and turned by
/// `turned_from_north`, the door's arrangement. `near` is the block at an
/// offset from the step; a step carried in a hand has no neighbours and is
/// the straight one it is placed as.
///
/// **Turned rather than written where it stands**, so a tread's courses of
/// tiles or planks run along the step whichever way it faces: a roof whose
/// east slope showed its tiles across the slope and whose north slope
/// showed them along it would read as two materials.
///
/// **Cropped**, so a tread shows the eight rows of planks or tiles under it
/// at the density of the wall beside it rather than the whole picture
/// squeezed into half a cell: a roof of steps reads as one surface of
/// courses, which is what a roof is.
///
/// Rejected: drawing a step as a cube with its back corner cut away by the
/// cube path's layer table. That table is heights up from the floor and
/// nothing else (`blocks::BlockDef::thickness`), and a riser is a height
/// over half a cell only.
pub(crate) fn step_block(
    at: [f32; 3],
    block: BlockId,
    near: impl Fn(i32, i32, i32) -> BlockId,
    textures: &crate::engine::texture::FaceLayers,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    use primitive_shared::geometry::{step_pose_boxes, step_shape};
    use primitive_shared::types::{block_facing, block_kind};
    let (sky, block_light) = (light & 0x0F, (light >> 4) & 0x0F);
    let quarters = turned_from_north(block_facing(block));
    // The kind: the picture is one for every facing, as the door's is.
    let layer = textures.layer_for_face(block_kind(block), 0);
    for (min, max) in step_pose_boxes(step_shape(block, near)).iter() {
        let sixteenths = |p: [f32; 3]| p.map(|v| v * 16.0);
        push_box(at, sixteenths(min), sixteenths(max), quarters, layer, true, sky, block_light, vertices, indices);
    }
}

// ---- dripstone ----

/// A stalagmite or a stalactite, in its cell's space: the stepped spike
/// `dripstone::tiers` gives, each tier a box of the row's own picture.
///
/// **Cropped**, so every face shows the texels of rock under it at the
/// density of the wall beside it: a tip two sixteenths wide wears two
/// columns of the picture, not all sixteen squeezed (`push_box`).
///
/// **Every face of every tier, and the depth test buries the rest.** A
/// tier's top is covered by the tier on it only where the two overlap, and
/// the ring outside is a ledge a player sees from above -- so no face is
/// known to be buried whole, and `push_box_open` has nothing to leave out.
pub(crate) fn dripstone_block(
    at: [f32; 3],
    block: BlockId,
    textures: &crate::engine::texture::FaceLayers,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    let (sky, block_light) = (light & 0x0F, (light >> 4) & 0x0F);
    let rock = textures.layer_for_face(block, 2);
    for (from, to) in primitive_shared::dripstone::tiers(block) {
        push_box(at, from, to, 0, rock, true, sky, block_light, vertices, indices);
    }
}

/// **A prickly pear: its pads, and its flowers or its fruit** -- exactly
/// `opuntia::pieces`, the boxes the collider and the aim are measured from.
///
/// The three pictures are the row's three faces (`blocks.toml`): the pad on
/// the sides, the flower on the top, the fruit on the bottom. A clump is never
/// drawn as the cube those faces describe, so the faces are free to be its
/// three materials -- and not three entries in `EXTRA_TEXTURES`, whose
/// numbering every new picture there has to be fitted into. The stem a grown
/// clump stands on wears the saxaul's bark: grey-brown and cracked, the
/// desert's own wood, and a layer the atlas already has.
///
/// **Every face wears the part of its picture under it** (`push_box`'s
/// `cropped`): the pad picture is spines on areoles laid out on the texel
/// grid, so a pad wears the areoles where it stands in the cell and a pad's
/// edge, two texels thick, wears two texels of them -- the spines are in the
/// picture, not in a box of their own per spine.
///
/// `cell` is the world cell, for the turn the cell gives the clump
/// (`opuntia::turn_of`); `(rooted, crowned)` say whether the clump stands on
/// the ground (and so on a stem) and whether another stands on it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn opuntia_block(
    at: [f32; 3],
    block: BlockId,
    cell: (i32, i32, i32),
    (rooted, crowned, crown): (bool, bool, Option<u8>),
    textures: &crate::engine::texture::FaceLayers,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    use primitive_shared::opuntia::{crown_pieces, pieces, Matter};
    let (sky, block_light) = (light & 0x0F, (light >> 4) & 0x0F);
    let kind = primitive_shared::types::BLOCK_CACTUS;
    // **A clump on the top of its tree's trunk is the tree's crown**
    // (`opuntia::crown_pieces`), limbs, fans and all, as big as the trunk
    // under it says (`crown`, from `opuntia::crown_size`); one on the sand or
    // on another clump is a shrub's.
    let drawn = match crown {
        Some(size) => crown_pieces(block, cell, size),
        None => pieces(block, cell, rooted, crowned),
    };
    for piece in drawn {
        let layer = match piece.matter {
            Matter::Pad => textures.layer_for_face(kind, 2),
            Matter::Bark => textures.layer_for_face(primitive_shared::types::BLOCK_SAXAUL_LOG, 2),
            Matter::Flower => textures.layer_for_face(kind, 0),
            Matter::Fruit => textures.layer_for_face(kind, 1),
        };
        push_box(at, piece.from, piece.to, 0, layer, true, sky, block_light, vertices, indices);
    }
}

#[cfg(test)]
mod opuntia_tests {
    use super::*;
    use primitive_shared::opuntia::{at_stage, Stage};

    #[test]
    fn a_prickly_pear_is_drawn_from_the_floor_of_its_cell_in_every_turn_with_no_gap_under_it() {
        // "The lowest pad may hover above the sand" -- asked of the vertices
        // the mesher emits, not of the table they came from: whatever the
        // stage and whichever way the cell turns the clump, the lowest of
        // them is the floor of the cell, give or take the hair every box is
        // grown by (`BITE`), and so the top of the sand under it.
        let layers = crate::engine::texture::FaceLayers::empty_for_test();
        for stage in Stage::ALL {
            for cell in [(0, 0, 0), (1, 0, 0), (2, 0, 0), (3, 0, 0), (5, 1, 9), (-7, 4, 2)] {
                for place in [(true, false, None), (false, true, None), (true, false, Some(0)), (true, false, Some(3)), (true, false, Some(4))] {
                    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
                    opuntia_block([0.0; 3], at_stage(stage), cell, place, &layers, 0xFF, &mut vertices, &mut indices);
                    let (lo, _) = extent(&vertices);
                    assert!(
                        lo.y <= 0.0 && lo.y > -0.01,
                        "{stage:?} at {cell:?} {place:?}: its lowest vertex is at {} of a cell",
                        lo.y
                    );
                }
            }
        }
    }
}

// ---- the pit kiln ----
//
// **A hole with things laid in it, in the player's order**: «кладутся в
// низ предметы для обжога и кладётся 8 сена а сверху 8 брёвен». So the
// pots stand on the floor, the fibre goes in a quarter of the floor at a time
// and then a second layer over the first, and the logs go on in two
// courses, the second across the first -- which is how a stack of logs
// stays a stack and how a player counts to eight at a glance.
//
// Every material is a picture the world already wears, read off the
// stage's own row in `blocks.toml` (see the note there): no stage costs a
// layer of the atlas.
//
// **Each piece is drawn as itself**: a pot as a pot, a jug with its neck
// and handle, a mould as a shallow tray and a brick as a brick. The id says
// only how many and whether fired (`pit::Stage`); which pieces comes from
// the server beside it (`ServerMessage::PitPottery`), and a pit nobody has
// been told about draws that many pots, which is all this ever drew. "You
// can't see what the player places -- a brick or a mould looks like jugs"
// was the report.

/// How far the flame over a burning kiln is raised from the floor of its
/// pit: onto the upper course of logs, so it burns over the ground rather
/// than inside the wood.
const PIT_FLAME_RISE: f32 = 0.7;

/// Where each pot stands, by the order it went in: the four quarters of the
/// floor, the first two diagonal so a pit of two reads as a pit of two.
const PIT_POTS: [[f32; 2]; 4] = [[4.0, 4.0], [12.0, 12.0], [12.0, 4.0], [4.0, 12.0]];

/// Where the pit's `index`th piece stands: its column on the floor and the
/// height its feet are at, in sixteenths.
///
/// **The second tier stands on the first**, in the same four places and in
/// the same order (the fifth on the first), and at the *top of whatever it
/// stands on* rather than at one height for all. A flat second floor at the
/// pots' height hung a pot over a brick two and a half sixteenths high in a
/// gap of air; a pot set on a brick is a pot on a brick. A pot's mouth is
/// narrower than its foot, so the upper one overhangs the lower a sixteenth
/// each side -- which is how pots are nested in a real pit, and reads from
/// the rim as a second row.
fn pit_slot(index: usize, pieces: Option<&[BlockId]>, fired: bool) -> ([f32; 2], f32) {
    let column = PIT_POTS[index % PIT_POTS.len()];
    if index < PIT_POTS.len() {
        return (column, 0.0);
    }
    let below = pieces.and_then(|known| known.get(index - PIT_POTS.len()).copied());
    let top = pottery_boxes(below, fired).iter().map(|(_, to, _)| to[1]).fold(0.0, f32::max);
    (column, top)
}

/// Where each armful of fibre lies: the corner of its quarter of the floor.
const PIT_FIBRE: [[f32; 2]; 4] = [[0.0, 0.0], [8.0, 8.0], [8.0, 0.0], [0.0, 8.0]];

/// A pit kiln at whatever stage its id says, in its cell's space.
pub(crate) fn pit_kiln_block(
    at: [f32; 3],
    block: BlockId,
    pieces: Option<&[BlockId]>,
    textures: &crate::engine::texture::FaceLayers,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    use primitive_shared::pit::{Stage, LOGS_NEEDED};
    use primitive_shared::types::{BLOCK_PIT_KILN, BLOCK_PIT_KILN_FIBRE, BLOCK_PIT_KILN_LIT, BLOCK_PIT_KILN_LOGS};
    let Some(stage) = Stage::of(block) else {
        return;
    };
    let (sky, block_light) = (light & 0x0F, (light >> 4) & 0x0F);
    let mut boxed = |from: [f32; 3], to: [f32; 3], layer: u32| {
        push_box(at, from, to, 0, layer, true, sky, block_light, vertices, indices);
    };
    // **The straw a little higher** ("сделай солому в pit kiln выше чуть"): an
    // armful is five sixteenths, and it was four, which from the rim read as
    // a thin mat over the pots rather than a heap; the full bed under the
    // logs is ten. The logs go three thick instead of four, so two courses
    // on the higher bed still end at the top of the cell.
    const ARMFUL: f32 = 5.0;
    const FIBRE_BED: f32 = 10.0;
    // A log is a course of the stack: the lower four along x, the upper
    // four across them. **Half a texel short of its neighbour on each
    // side**, so the fibre shows pale between them. The first picture had
    // them a quarter apart, and eight logs seen from the rim were a square
    // of dug earth -- bark from above is brown, and so is soil.
    let log = |index: u8| -> ([f32; 3], [f32; 3]) {
        let (course, place) = (f32::from(index / 4), f32::from(index % 4) * 4.0);
        let (y0, y1) = (FIBRE_BED + course * 3.0, FIBRE_BED + 3.0 + course * 3.0);
        if index / 4 == 0 {
            ([0.0, y0, place + 0.5], [16.0, y1, place + 3.5])
        } else {
            ([place + 0.5, y0, 0.0], [place + 3.5, y1, 16.0])
        }
    };
    match stage {
        Stage::Pottery { pieces: count, fired } => {
            for index in 0..count as usize {
                let ([cx, cz], y) = pit_slot(index, pieces, fired);
                let piece = pieces.and_then(|known| known.get(index).copied());
                for (from, to, fired_clay) in pottery_boxes(piece, fired) {
                    // Raw clay off the row's side, fired clay off its top.
                    let clay = textures.layer_for_face(BLOCK_PIT_KILN, if fired_clay { 0 } else { 2 });
                    boxed([cx + from[0], y + from[1], cz + from[2]], [cx + to[0], y + to[1], cz + to[2]], clay);
                }
            }
        }
        Stage::Fibre(armfuls) => {
            // **The pottery is still there under the fibre**, and only
            // what an armful lies over is hidden. The report: "placing
            // straw deletes all elements -- delete only what the straw
            // covers". The first armful fills the quarter the first piece
            // stands in to five sixteenths (`ARMFUL`), so a pot shows its neck over it
            // and a brick is gone under it; the second layer covers the
            // tallest. Drawn only when the server has said what is there:
            // this id does not carry how many pieces.
            for (index, piece) in pieces.unwrap_or(&[]).iter().take(primitive_shared::pit::POTTERY_MAX as usize).enumerate() {
                let ([cx, cz], y) = pit_slot(index, pieces, false);
                for (from, to, fired_clay) in pottery_boxes(Some(*piece), false) {
                    let clay = textures.layer_for_face(BLOCK_PIT_KILN, if fired_clay { 0 } else { 2 });
                    boxed([cx + from[0], y + from[1], cz + from[2]], [cx + to[0], y + to[1], cz + to[2]], clay);
                }
            }
            let fibre = textures.layer_for_face(BLOCK_PIT_KILN_FIBRE, 0);
            for index in 0..armfuls {
                let [qx, qz] = PIT_FIBRE[usize::from(index % 4)];
                let y0 = f32::from(index / 4) * ARMFUL;
                boxed([qx, y0, qz], [qx + 8.0, y0 + ARMFUL, qz + 8.0], fibre);
            }
        }
        Stage::Logs(logs) => {
            boxed([0.0; 3], [16.0, FIBRE_BED, 16.0], textures.layer_for_face(BLOCK_PIT_KILN_FIBRE, 0));
            let bark = textures.layer_for_face(BLOCK_PIT_KILN_LOGS, 2);
            for index in 0..logs {
                let (from, to) = log(index);
                boxed(from, to, bark);
            }
        }
        Stage::Burning => {
            // The fibre gone to embers, the lower course still bark and the
            // upper course glowing: what a kiln an hour from done looks like
            // from the rim.
            let embers = textures.layer_for_face(BLOCK_PIT_KILN_LIT, 0);
            let bark = textures.layer_for_face(BLOCK_PIT_KILN_LIT, 2);
            boxed([0.0; 3], [16.0, FIBRE_BED, 16.0], embers);
            for index in 0..LOGS_NEEDED {
                let (from, to) = log(index);
                boxed(from, to, if index < 4 { bark } else { embers });
            }
        }
    }
}

/// The boxes one piece of pottery in a pit is drawn as, centred on its
/// place on the floor: from, to, and whether the clay is fired. `None` is a
/// piece nobody has said the kind of, drawn as the pot every pit drew
/// before it could be told; `fired` is the stage's word for it then.
///
/// In sixteenths. **Each the shape a player knows the piece by** from its
/// icon: the pot squat with a narrower mouth; the jug taller, with a neck
/// and a handle standing off one side; the mould a shallow open tray, its
/// hollow showing from the rim of the pit; the brick a bar longer than it
/// is wide, lying flat.
fn pottery_boxes(piece: Option<BlockId>, fired: bool) -> Vec<([f32; 3], [f32; 3], bool)> {
    use primitive_shared::types::{
        block_kind, BLOCK_BRICK, BLOCK_BRICK_RAW, BLOCK_JUG, BLOCK_JUG_RAW, BLOCK_MOULD, BLOCK_MOULD_RAW,
    };
    let fired = match piece {
        Some(piece) => primitive_shared::pit::fires_into(piece).is_none(),
        None => fired,
    };
    match piece.map(block_kind) {
        Some(BLOCK_JUG | BLOCK_JUG_RAW) => vec![
            ([-2.5, 0.0, -2.5], [2.5, 6.0, 2.5], fired),
            ([-1.5, 6.0, -1.5], [1.5, 8.0, 1.5], fired),
            ([2.5, 3.0, -0.5], [3.5, 6.0, 0.5], fired),
        ],
        Some(BLOCK_MOULD | BLOCK_MOULD_RAW) => vec![
            ([-3.5, 0.0, -3.5], [3.5, 1.0, 3.5], fired),
            ([-3.5, 1.0, -3.5], [3.5, 2.5, -2.5], fired),
            ([-3.5, 1.0, 2.5], [3.5, 2.5, 3.5], fired),
            ([-3.5, 1.0, -2.5], [-2.5, 2.5, 2.5], fired),
            ([2.5, 1.0, -2.5], [3.5, 2.5, 2.5], fired),
        ],
        Some(BLOCK_BRICK | BLOCK_BRICK_RAW) => vec![([-3.5, 0.0, -1.75], [3.5, 2.5, 1.75], fired)],
        // **Six sixteenths across and seven tall.** The first picture drew
        // pots four across, and from the rim of a pit a metre deep a pot
        // that size was a pebble on the floor of a hole.
        _ => vec![([-3.0, 0.0, -3.0], [3.0, 5.0, 3.0], fired), ([-2.0, 5.0, -2.0], [2.0, 7.0, 2.0], fired)],
    }
}

/// What a box of furniture is made of, which is which picture it wears.
///
/// **Materials, never a picture drawn for the piece.** Every one of these
/// is a surface that tiles -- boards, bark, dry grass, wool, hide -- so a
/// face of any size wears the part of it under that face at one texel to a
/// sixteenth (see `push_box_open`) and nothing is cut through a feature.
/// And all but one of them are pictures the world already wears: a stool
/// made of boards should look like the boards it was made of, which is the
/// argument `types` makes for furniture costing no texture. The one is
/// straw, because nothing in the atlas was -- see `Material::Straw`.
///
/// **That argument lost, to a player looking at it.** "A stool made of
/// boards should look like the boards it was made of" made every stool,
/// chair, table and bed out of the wall's own planks -- black seams every
/// four texels and nail heads in a seat nobody nailed -- and legs out of a
/// log's bark, and the player's word for all of it was "just wood". So
/// furniture has four pictures of its own now, still surfaces that tile and
/// are still cut under each face: `Timber`, `Post`, `Iron` and `Fur`. What
/// the old argument got right survives: a stool is still the wood of the
/// camp, only planed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Material {
    /// Sawn boards, `planks.png`.
    Boards,
    /// A pole with the bark on: the oak log's side, as the rack's frame.
    Pole,
    /// Loose straw, `plants/straw.png`, which is the straw pallet's own row:
    /// what a pallet is and what a mattress is stuffed with.
    ///
    /// **Twice wrong before it was straw.** The pallet's row named
    /// `fiber.png`, the *icon* of a hank of fibre, mostly empty pixels --
    /// drawn as a solid cube it was a white slab with fibres painted on it.
    /// Then this was the savanna turf's top, which is ground: a khaki speckle
    /// with no stalk in it, and a player looking at a pallet of it asked for
    /// one that "looks like straw".
    Straw,
    /// Wool, for the pillow.
    Wool,
    /// The stretched hide the bed's top wore, for the blanket.
    Hide,
    /// The drying rack's skin: [`crate::engine::texture::EXTRA_STRETCHED_HIDE`],
    /// a picture *drawn for that slab* -- margin, lace holes and all -- and
    /// so the one material here worn whole rather than cut (see `cropped`).
    StretchedHide,
    /// The same skin cured: [`crate::engine::texture::EXTRA_STRETCHED_LEATHER`],
    /// drawn for the same slab and worn whole for the same reason. What a
    /// hide frame's skin wears once it has dried (`types::HIDE_CURED`).
    StretchedLeather,
    /// A piece of that cured skin cut the way `Hide` is cut from the raw one
    /// (`cropped`), for a piece of skin too small to wear the whole picture:
    /// its laced margin squeezed into a sixteenth reads as noise. So that a
    /// model cutting a raw skin into pieces (`Hide`) cures as one.
    Leather,
    /// Planed boards, grain running along the piece: a seat, a table top, a
    /// chest's sides. `furniture/timber.png`.
    Timber,
    /// A squared post, grain running up it: a leg, an upright, a rung.
    /// `furniture/post.png`. Its own picture rather than `Timber` turned,
    /// because a box's picture is never turned -- a leg wearing `Timber`
    /// would have its grain running across it like a stack of coins.
    Post,
    /// Wrought iron: a chest's bands, a vice screw, a knife on a bench.
    /// `furniture/iron.png`.
    Iron,
    /// A skin with the hair on, for a bed's blanket. `furniture/fur.png`.
    /// The bed costs two leathers and was covered in the drying rack's
    /// laced skin, lace holes and all.
    Fur,
    /// Dressed stone, the world's own: the mason's slab and the wheel's
    /// flywheel are the rock they came out of.
    Stone,
    /// Cast bronze: the anvil, and the one material here that is a block
    /// nobody would tile a wall with. `furniture/bronze.png`, which is the
    /// anvil's own row in `blocks.toml`.
    Bronze,
    /// Wet clay, the world's own: what is on the potter's wheel.
    Clay,
    /// A chest's boards: the chest row's own side picture
    /// (`terrain/chest_side.png`), boards four texels deep with a dark seam
    /// between each, so a body ten sixteenths tall shows three seams and the
    /// lid its own.
    ///
    /// **Its own picture and not `Timber`**, because "сундук выглядит как
    /// табурет": `Timber`'s boards are eight texels deep, so a chest's front
    /// was one seam across a plain plank, the stool's seat stood on end. And
    /// **the row's picture rather than a new one**, because the row already
    /// has a layer nobody saw since the chest became a model -- the far,
    /// simplified chest wears it -- and a layer is the one thing the atlas
    /// runs out of.
    Chest,
    /// **A butcher's table's top**: the row's own top picture
    /// (`furniture/butcher_top.png`), the oak's end grain scored by the
    /// chopper, and one of the three bloodied pictures in its place as the
    /// blood soaks in (`butcher_table_block`). Its own material and not
    /// `Timber`, because planed boards are side grain and a chopping block is
    /// end grain -- the rings are what say a blade comes down on it.
    ButcherTop,
    /// A heap of fallen leaves: the leaf litter's picture with the earth
    /// between the leaves painted in (`plants/pit_cover.png`, the pit
    /// cover's row), which is what a lean-to is thatched and
    /// bedded with. The litter rather than the green handful, because what a
    /// traveller rakes up for a roof is last year's leaves off the floor of a
    /// wood, and the litter's row is already in the atlas.
    Leaves,
    /// **The furnace's own clay, face by face**: a box of a kiln or a
    /// bloomery wears the block's own row -- its top picture on its top, its
    /// front picture on the face toward the mouth, its side picture on the
    /// rest -- cut to where the box lies in the cell, alight or cold as the
    /// block is (`furnace_block`). So the painted stoke hole of
    /// `kiln_front.png` is what the back of the modelled one shows, the dark
    /// square of `kiln_top.png` is the floor of the flue, and the glowing
    /// joints of `kiln_lit_side.png` are on the clay of a kiln alight.
    ///
    /// Rejected: **a material each** (`daub`, `kiln_mouth`, `flue`, and their
    /// lit twins). Six names for what the block's six pictures already say,
    /// and the lit/cold pair would have had to be two boxes everywhere the
    /// clay is, where the row does it by being two rows.
    ///
    /// Anywhere else (`layer`) it is the kiln's side, the daub.
    Hearth,
    /// **Coals alight**: the burning log's side, the campfire's glowing wood
    /// (`campfire_block`). The bed of coals in a kiln's stoke hole and the
    /// slag running out of a bloomery's tap.
    Embers,
}

impl Material {
    /// Every material, in the order a model file's reader lists them when
    /// a texture names none of them.
    pub(crate) const ALL: [Material; 20] = [
        Material::Boards,
        Material::Pole,
        Material::Straw,
        Material::Wool,
        Material::Hide,
        Material::StretchedHide,
        Material::StretchedLeather,
        Material::Leather,
        Material::Timber,
        Material::Post,
        Material::Iron,
        Material::Fur,
        Material::Stone,
        Material::Clay,
        Material::Chest,
        Material::Bronze,
        Material::Leaves,
        Material::ButcherTop,
        Material::Hearth,
        Material::Embers,
    ];

    /// The picture in a wood (`types::furniture_wood`): boards, poles and
    /// the planed pieces come in the wood the furniture was made of, and
    /// everything else -- iron, fur, straw, stone -- is what it is.
    pub(crate) fn layer_in(self, textures: &crate::engine::texture::FaceLayers, wood: usize) -> u32 {
        use crate::engine::texture::{extra_in_wood, WoodPiece};
        let Some(timber) = primitive_shared::wood::WOODS.get(wood).filter(|_| wood > 0) else {
            return self.layer(textures);
        };
        let piece = match self {
            Material::Boards => return textures.layer_for_face(timber.planks, 0),
            Material::Pole => return textures.layer_for_face(timber.log, 2),
            Material::Timber => WoodPiece::Timber,
            Material::Post => WoodPiece::Post,
            Material::Chest => WoodPiece::ChestSide,
            _ => return self.layer(textures),
        };
        extra_in_wood(wood, piece).map_or_else(|| self.layer(textures), |index| textures.extra(index))
    }

    pub(crate) fn layer(self, textures: &crate::engine::texture::FaceLayers) -> u32 {
        use crate::engine::texture::EXTRA_FURNITURE;
        use primitive_shared::types::{BLOCK_BED, BLOCK_CLAY, BLOCK_LOG, BLOCK_PLANKS, BLOCK_STONE, BLOCK_STRAW_BED, BLOCK_WOOL};
        match self {
            Material::Boards => textures.layer_for_face(BLOCK_PLANKS, 0),
            Material::Pole => textures.layer_for_face(BLOCK_LOG, 2),
            Material::Straw => textures.layer_for_face(BLOCK_STRAW_BED, 0),
            Material::Wool => textures.layer_for_face(BLOCK_WOOL, 0),
            Material::Hide => textures.layer_for_face(BLOCK_BED, 0),
            Material::StretchedHide => textures.stretched_hide(),
            Material::StretchedLeather | Material::Leather => textures.stretched_leather(),
            Material::Timber => textures.extra(EXTRA_FURNITURE),
            Material::Post => textures.extra(EXTRA_FURNITURE + 1),
            Material::Iron => textures.extra(EXTRA_FURNITURE + 2),
            Material::Fur => textures.extra(EXTRA_FURNITURE + 3),
            Material::Stone => textures.layer_for_face(BLOCK_STONE, 0),
            Material::Clay => textures.layer_for_face(BLOCK_CLAY, 0),
            // **The anvil's own block picture**, the way stone and clay take
            // theirs. An extra texture would have been a fifth index in a run
            // `extra_in_wood` counts past (`EXTRA_FURNITURE + 4`), and a
            // number in two places is a number that drifts; a block that *is*
            // the metal needs none of it.
            Material::Bronze => textures.layer_for_face(primitive_shared::types::BLOCK_ANVIL, 0),
            // Face 2, a side: the row's north is the front picture with the
            // hasp painted on, for the far chest that has no hasp box.
            Material::Chest => textures.layer_for_face(primitive_shared::types::BLOCK_CHEST, 2),
            // The lean-to's own row: spruce boughs (`plants/lapnik.png`).
            // It was the pit cover's leaf litter, which read as "осенние
            // кленовые листья" on a shelter that is laid with boughs.
            Material::Leaves => textures.layer_for_face(primitive_shared::types::BLOCK_LEAN_TO, 0),
            // Face 0, the top: the row's sides are only the far table's.
            Material::ButcherTop => textures.layer_for_face(primitive_shared::types::BLOCK_BUTCHER_TABLE, 0),
            Material::Hearth => textures.layer_for_face(primitive_shared::types::BLOCK_KILN, 2),
            Material::Embers => textures.layer_for_face(primitive_shared::types::BLOCK_BURNING_LOG, 2),
        }
    }

    /// Whether a face wears the piece of the picture under it (a material
    /// that tiles) or the whole picture (one drawn for the face). See
    /// `push_box`.
    pub(crate) fn cropped(self) -> bool {
        !matches!(self, Material::StretchedHide | Material::StretchedLeather)
    }

    /// What this is once the skin it is cut from has dried: the raw hide's
    /// two materials become the cured one's, and nothing else changes. Asked
    /// of a hide frame's `loaded` boxes when its skin is cured
    /// (`rack_block`), so a model file says "the skin" once and not twice.
    pub(crate) fn cured(self) -> Self {
        match self {
            Material::StretchedHide => Material::StretchedLeather,
            Material::Hide => Material::Leather,
            other => other,
        }
    }

    /// The texture name that means this material in a model file
    /// (`assets/models/README.md`).
    pub(crate) fn name(self) -> &'static str {
        match self {
            Material::Boards => "boards",
            Material::Pole => "pole",
            Material::Straw => "straw",
            Material::Wool => "wool",
            Material::Hide => "hide",
            Material::StretchedHide => "stretched_hide",
            Material::StretchedLeather => "stretched_leather",
            Material::Leather => "leather",
            Material::Timber => "timber",
            Material::Post => "post",
            Material::Iron => "iron",
            Material::Fur => "fur",
            Material::Stone => "stone",
            Material::Clay => "clay",
            Material::Chest => "chest",
            Material::Bronze => "bronze",
            Material::Leaves => "leaves",
            Material::ButcherTop => "butcher_top",
            Material::Hearth => "hearth",
            Material::Embers => "embers",
        }
    }
}

/// One box of a model read from `assets/models/furniture` or `misc`: from
/// and to in sixteenths of the cell as the model is written, and what it
/// is made of. See `logic::models`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PropBox {
    /// Read by a person and by the tests; nothing that draws looks at it.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) name: &'static str,
    pub(crate) from: [f32; 3],
    pub(crate) to: [f32; 3],
    pub(crate) material: Material,
    /// Drawn only when the block carries its load -- the rack's skin (a
    /// group named `loaded` in the file).
    pub(crate) loaded: bool,
    /// Drawn only when it does not -- a hide frame's cords lying loose on
    /// the ground, which are pulled taut to the skin once there is one (a
    /// group named `bare`). See `misc/hide_frame.bbmodel` in
    /// `logic::model_notes`.
    pub(crate) bare: bool,
    /// **Lit as the inside of something shut** -- no sky, and a quarter of
    /// the fire its cell has ([`in_the_dark`]) -- because it is: the floor and the
    /// lining of a chest (a group named `inside` in the file). See
    /// `furniture/chest.bbmodel` in `logic::model_notes`.
    pub(crate) inside: bool,
    /// Turned about one axis through a point, as the file's `rotation` and
    /// `origin` say -- a stake's spikes leaning out of their bundle. `None`
    /// for a box square to its cell, which is every box of every model
    /// but those.
    pub(crate) tilt: Option<Tilt>,
}

/// **A box turned about one axis, as its file writes it**: the axis, the
/// point it turns about in sixteenths, and degrees -- the file's own numbers,
/// kept as they were typed so a model written back out (`prop_project`) is
/// the same file to the digit. Drawn as a [`Swing`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Tilt {
    pub axis: usize,
    pub origin: [f32; 3],
    pub degrees: f32,
}

impl Tilt {
    pub(crate) fn swing(self) -> Swing {
        Swing { axis: self.axis, pivot: self.origin.map(|o| o / 16.0), angle: self.degrees.to_radians() }
    }
}

/// **The light inside a box that is open at the top**: no sky, and a
/// quarter of the fire.
///
/// "сундук внутри не полый, сделай там черноту": a chest drawn with its lid
/// up showed a floor of boards as bright as its lid, and a well-lit floor
/// one board under the rim reads as a solid block with a picture of boards
/// on it. Sky light is what the sun is let through by (`sun_sky` in
/// shader.wgsl): where shadows are cast, *any* sky at all takes the whole
/// beam, so a quarter of the sky -- which this was first -- drew the floor in
/// full noon sun, photographed as bright as the rim. None puts it at the
/// floor every shut space has, which is the black asked for; a quarter of
/// the fire keeps a torch held over an open chest showing what is in it.
///
/// Rejected: a black picture. It would be the one texture in the atlas that
/// is not a material, a layer spent on nothing, and black by a fire, which
/// a box is not; the lighting word already carries exactly the quantity
/// that is wrong.
pub(crate) fn in_the_dark(block_light: u8) -> (u8, u8) {
    (0, block_light / 4)
}

/// The light a model is lit by: channel by channel, the brightest of its
/// own cell and the cells round it that light can stand in.
///
/// **A model's own cell is lit through the model**, and a block that stops
/// any light takes its share off its own cell as the flood passes into it:
/// a drying rack (opacity two) holds three levels less than the air it
/// stands in, sky and fire alike. By day that is a frame a shade dimmer
/// than it should be. At night, where a fire is the only light and its
/// reach runs out a level a cell, it is the difference between a frame lit
/// like the stones either side of it and a frame at nought -- and a player
/// photographed exactly that: a rack drawn pitch black between two lit
/// blocks. The six cells round a model are the air its boxes face into,
/// which is what a cube's face is lit by as well; full ones are passed
/// over, or a model standing against a wall would be lit through it.
///
/// Rejected: lighting each box face from the cell it faces, as the cube
/// path does. A model's faces are mostly inside its cell -- the inner side
/// of a rack's upright faces its other upright -- so "the cell it faces"
/// is the model's own cell for most of them, which is the value that was
/// wrong.
#[inline]
fn model_light(cache: &Neighbourhood, cell: usize, y: i32, cover_table: &[u8; 1 << 16]) -> u8 {
    let (mut sky, mut block) = (0u8, 0u8);
    for (dx, dy, dz) in [(0, 0, 0), (1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)] {
        let open = (dx, dy, dz) == (0, 0, 0)
            || cover_table[cache.block_near(cell, y, dx, dy, dz) as usize] != FULL_COVER;
        if open {
            let light = cache.light_near(cell, y, dx, dy, dz);
            sky = sky.max(light & 0x0F);
            block = block.max((light >> 4) & 0x0F);
        }
    }
    sky | (block << 4)
}

/// **Which half of a hinged model this call draws**, and how far the hinge
/// has turned.
///
/// One model in the game has a moving part, and it moves while the chunk it
/// is in is not being meshed: a chest's lid, up while somebody has the chest
/// open and down after (`chest_lid_block`). So the chest is drawn from two
/// places and this says from which -- the chunk mesh draws `Bodied` for as
/// long as the frame is drawing `Lid`, and `Whole` the rest of the time,
/// which is every chest in the world that nobody is standing at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Hinged {
    /// Every box of the model, standing still. Everything that is not a
    /// chest, and every chest whose lid is shut and staying shut.
    Whole,
    /// Everything but the lid, which the frame is drawing.
    Bodied,
    /// The lid alone, swung this far.
    Lid(Swing),
}

/// **The pieces that go up when a chest is opened**, by the names they carry
/// in `furniture/chest.bbmodel`.
///
/// The lid and its crown, obviously; the two straps, which are iron bands
/// laid into the crown and run down over the lid's front edge, so a strap
/// left behind would be two bands floating in the air over an open chest;
/// and the hasp, the plate that hangs down the front off the lid. (There was
/// a staple on the body for the hasp to drop over; on the grid it would have
/// stood in front of the cell, and it went.)
fn on_the_lid(piece: &PropBox) -> bool {
    matches!(piece.name.split_whitespace().next(), Some("lid" | "strap" | "hasp"))
}

/// **Where a chest's lid is hinged**: (y, z) in the cell, at the bottom of
/// the lid along its back edge, as `furniture/chest.bbmodel` writes it -- the
/// lid's underside at 10 sixteenths and its back face at 15, both whole
/// texels since the chest was laid on the grid (`logic::voxel_grid`).
///
/// The chest is written facing north (`furniture_block`) and `Swing` lifts
/// what lies in front of the hinge, so the lid rises toward whoever is
/// standing at the chest, whichever way it was put down.
pub(crate) const LID_HINGE: [f32; 2] = [10.0 / 16.0, 15.0 / 16.0];

/// **How far a chest's lid stands open**: a right angle, so the lid stands
/// up and what is inside is in plain view from in front of it.
///
/// **It leans into the cell above, and every angle worth drawing does.** The
/// lid is twelve and a half sixteenths deep, so it is past the top of its own
/// cell at anything over a quarter of this -- an angle nobody would read as
/// open. A chest under a low ceiling has its lid drawn through the ceiling
/// for the third of a second it is moving and while it stands open; the
/// alternative is a lid that opens a hand's width, which is a chest that
/// looks stuck.
pub(crate) const LID_OPEN: f32 = std::f32::consts::FRAC_PI_2;

/// How long the lid takes to go from shut to open, in seconds.
///
/// The length of the sound it is drawn with (`Sfx::ChestOpen`, 0.47 s of
/// recorded hinge) less the part of it that is the latch letting go. Slower
/// than this and the chest is opened by somebody being careful; faster and
/// the lid is a cut rather than a swing -- which is what "a lid that snaps"
/// means, and it is the thing this was written to stop being.
pub(crate) const LID_SWING_SECONDS: f32 = 0.35;

/// The boxes of a model read from a file, turned and put in their cell.
///
/// `open` says, per box, which of its faces as written to leave out (see
/// `push_box_open`); `loaded` whether the block carries what a `loaded`
/// box shows; `hinged` which of a chest's two halves this is (`Hinged`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn push_prop(
    at: [f32; 3],
    boxes: &[PropBox],
    quarters: u32,
    loaded: bool,
    hinged: Hinged,
    open: impl Fn(&PropBox) -> u8,
    wood: usize,
    textures: &crate::engine::texture::FaceLayers,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    let (sky, block_light) = (light & 0x0F, (light >> 4) & 0x0F);
    let wanted = |piece: &PropBox| match hinged {
        Hinged::Whole => true,
        Hinged::Bodied => !on_the_lid(piece),
        Hinged::Lid(_) => on_the_lid(piece),
    };
    // **What is inside is drawn only while the lid is off it.** A shut chest
    // -- every chest in the world nobody is standing at, and every one in a
    // hand -- has its floor and lining boxed in on six sides, and a quad
    // nobody can see still costs its vertices in every chunk that has one.
    let seen = |piece: &PropBox| !piece.inside || hinged != Hinged::Whole;
    let swing = match hinged {
        Hinged::Lid(swing) => Some(swing),
        _ => None,
    };
    let carried = |piece: &PropBox| if loaded { !piece.bare } else { !piece.loaded };
    for piece in boxes.iter().filter(|piece| carried(piece) && wanted(piece) && seen(piece)) {
        let (sky, block_light) = if piece.inside { in_the_dark(block_light) } else { (sky, block_light) };
        push_box_moved(
            at,
            piece.from,
            piece.to,
            quarters,
            // A lid's hinge or a box's own lean: never both, because the
            // only thing with a hinge is a chest's lid and nothing on a lid
            // is written leaning.
            swing.or(piece.tilt.map(Tilt::swing)),
            [piece.material.layer_in(textures, wood); 6],
            piece.material.cropped(),
            sky,
            block_light,
            0,
            open(piece),
            vertices,
            indices,
        );
    }
}

/// Is this a piece of furniture the mesher draws as boxes?
#[inline]
pub(crate) fn is_furniture(id: BlockId) -> bool {
    use primitive_shared::types::{
        block_kind, BLOCK_BED, BLOCK_CHAIR, BLOCK_CHEST, BLOCK_STOOL, BLOCK_STRAW_BED, BLOCK_TABLE,
    };
    matches!(block_kind(id), BLOCK_BED | BLOCK_STRAW_BED | BLOCK_STOOL | BLOCK_TABLE | BLOCK_CHAIR | BLOCK_CHEST)
        || primitive_shared::crafting::Station::of_workshop(id).is_some()
        // **The anvil is not a workshop `Station`**, and that is on purpose:
        // it runs no recipe rows, it runs a mini-game (`minigame`), so it is
        // not in `Station::WORKSHOPS` and `of_workshop` has never heard of
        // it. It is furniture here all the same -- a model on a stump that
        // leaves the floor of its cell showing round the base.
        || block_kind(id) == primitive_shared::types::BLOCK_ANVIL
        // ...and the two stations of the edge, models on legs and a stump.
        || block_kind(id) == primitive_shared::types::BLOCK_SAWHORSE
        || block_kind(id) == primitive_shared::types::BLOCK_HONING_STONE
        // ...and the butcher's table, a slab on legs (`butchery`).
        || block_kind(id) == primitive_shared::types::BLOCK_BUTCHER_TABLE
        // ...and the lean-to, a hut of sticks and leaves drawn by its middle.
        || block_kind(id) == primitive_shared::types::BLOCK_LEAN_TO
        // ...and the two furnaces, a kiln and a bloomery of clay with a
        // mouth and an open top (`furnace_block`).
        || is_furnace(id)
}

/// Is this a kiln or a bloomery, cold or alight -- a furnace the mesher
/// draws as its model (`furnace_block`)?
#[inline]
pub(crate) fn is_furnace(id: BlockId) -> bool {
    use primitive_shared::types::{block_kind, BLOCK_BLOOMERY, BLOCK_BLOOMERY_LIT, BLOCK_KILN, BLOCK_KILN_LIT};
    matches!(block_kind(id), BLOCK_KILN | BLOCK_KILN_LIT | BLOCK_BLOOMERY | BLOCK_BLOOMERY_LIT)
}

/// How many of `push_box`'s quarter turns lay a bed written head-toward
/// -z so that its head points away from where its foot faces.
///
/// **Not `Facing::quarters`, and the difference is the whole of which end
/// the pillow is at.** `push_box` turns (x, z) to (z, -x) per quarter, which
/// carries the written front (+z, south) to east, then north, then west --
/// the reverse of the order `Facing` counts in. Using the facing's own
/// count put every east- and west-facing bed's pillow at the foot. Held by
/// `a_bed_has_its_pillow_at_the_head_whichever_way_it_lies`.
fn bed_quarters(facing: primitive_shared::types::Facing) -> u32 {
    use primitive_shared::types::Facing;
    match facing {
        Facing::South => 0,
        Facing::East => 1,
        Facing::North => 2,
        Facing::West => 3,
    }
}

/// How many of `push_box`'s quarter turns carry a model, as it is written,
/// round to `facing`, for a model whose written pose is its north.
///
/// `push_box` turns north to west, the opposite sense to the order
/// `Facing` counts in, so an east-facing model takes three of its turns
/// and not one. The rack used `Facing::quarters` directly and was drawn
/// mirrored east for west; the jug and the stool turn through this, and
/// `every_turned_model_looks_the_same_from_where_its_placer_stood` holds
/// all of them to it. North is none, so a jug or a stool from a save made
/// before they turned is drawn exactly as it was. The bed, the straw pallet
/// and the chair are written facing south and have `bed_quarters`, which is
/// this and a half turn.
fn turned_from_north(facing: primitive_shared::types::Facing) -> u32 {
    (4 - facing.quarters()) % 4
}

/// Furniture: the two halves of a bed or a straw pallet, a stool and a table,
/// each a handful of boxes wearing what it is made of.
///
/// **Drawn as models rather than as the part-height cubes their rows
/// say**, for the reason a carcass and a barrel are. A cube three eighths
/// tall with a picture of hide on top and boards squeezed down its sides
/// is a crate, and it was one: a player photographed "a planks bed-like
/// block with dark stripes" in the gallery, the stripes being board seams
/// squeezed into six sixteenths. The rows still say what the collider and
/// the step height need, and the models are written to their heights.
///
/// `partnered` is whether the other half of a bed is where it should be;
/// the boxes that run into it leave their seam faces open only then, so a
/// lone half from an older save is a closed box and not a hollow one.
/// Covers nothing -- see `drawn_as_model`.
pub(crate) fn furniture_block(
    at: [f32; 3],
    block: BlockId,
    partnered: bool,
    textures: &crate::engine::texture::FaceLayers,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    furniture_block_hinged(at, block, partnered, Hinged::Whole, textures, light, vertices, indices);
}

/// The same, told which half of a chest to draw (`Hinged`). Every other
/// piece of furniture is `Whole` and has no other answer.
#[allow(clippy::too_many_arguments)]
pub(crate) fn furniture_block_hinged(
    at: [f32; 3],
    block: BlockId,
    partnered: bool,
    hinged: Hinged,
    textures: &crate::engine::texture::FaceLayers,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    use primitive_shared::types::{
        block_facing, block_kind, is_bed, is_bed_head, BLOCK_BED, BLOCK_CHAIR, BLOCK_CHEST, BLOCK_LEATHER_BENCH,
        BLOCK_MASON_BLOCK, BLOCK_POTTERS_WHEEL, BLOCK_STOOL, BLOCK_STRAW_BED, BLOCK_TABLE, BLOCK_WORKBENCH,
    };
    use crate::logic::models::{prop, Prop};
    let bed = is_bed(block);
    let head = is_bed_head(block);
    let (model, quarters) = match block_kind(block) {
        BLOCK_BED if head => (Prop::BedHead, bed_quarters(block_facing(block))),
        BLOCK_BED => (Prop::BedFoot, bed_quarters(block_facing(block))),
        // Written as the bed is, so turned as the bed is: a pallet turned by
        // the stool's count -- which it was, as a one-cell heap -- would lie
        // with its bolster at the foot of every east- and west-facing one.
        BLOCK_STRAW_BED if head => (Prop::StrawBedHead, bed_quarters(block_facing(block))),
        BLOCK_STRAW_BED => (Prop::StrawBedFoot, bed_quarters(block_facing(block))),
        // Not the same after a quarter turn -- the odd leg -- so it faces
        // whoever put it down.
        BLOCK_STOOL => (Prop::Stool, turned_from_north(block_facing(block))),
        // Written front toward +z like the bed's foot, so the bed's count
        // of quarter turns is the chair's too: see `bed_quarters`, and
        // `a_chair_has_its_back_behind_whoever_sits_in_it_whichever_way_it_faces`.
        BLOCK_CHAIR => (Prop::Chair, bed_quarters(block_facing(block))),
        BLOCK_TABLE => (Prop::Table, 0),
        // **The chest is a model now**, lid, bands and hasp, where it was a
        // cube wearing a painting of them. Written front toward north, as
        // its `north` picture was, so turned the stool's way.
        BLOCK_CHEST => (Prop::Chest, turned_from_north(block_facing(block))),
        // The workshops are written with the side a player works from toward
        // north as well: the bench's vice, the wheel's open side.
        BLOCK_WORKBENCH => (Prop::Workbench, turned_from_north(block_facing(block))),
        BLOCK_MASON_BLOCK => (Prop::MasonBlock, turned_from_north(block_facing(block))),
        BLOCK_POTTERS_WHEEL => (Prop::PottersWheel, turned_from_north(block_facing(block))),
        BLOCK_LEATHER_BENCH => (Prop::LeatherBench, turned_from_north(block_facing(block))),
        // The anvil, written with its face toward north and the horn to the
        // east, so it is turned the way the four workshops are.
        primitive_shared::types::BLOCK_ANVIL => {
            (Prop::Anvil, turned_from_north(block_facing(block)))
        }
        // Worked from north, as the bench is: the joiner at the end of the
        // board, the grinder in front of the slab.
        primitive_shared::types::BLOCK_SAWHORSE => (Prop::Sawhorse, turned_from_north(block_facing(block))),
        primitive_shared::types::BLOCK_HONING_STONE => (Prop::HoningStone, turned_from_north(block_facing(block))),
        // Worked from north as the bench is, the cleaver driven in from the
        // butcher's side; its blood and its cleaver are its own drawing.
        primitive_shared::types::BLOCK_BUTCHER_TABLE => {
            butcher_table_block(at, block, textures, light, vertices, indices);
            return;
        }
        // **A lean-to is drawn whole by its middle cell** and by no other: the
        // hut is fifteen cells (`lean_to::PARTS`), written as one model three
        // cells long with its mouth toward +z where a bed's foot is, so turned
        // as the bed is (`lean_to::quarters` is this count, and
        // `a_lean_to_is_drawn_where_it_is_walked_into_whichever_way_it_faces`
        // holds the two together). Drawn once rather than sliced into fifteen
        // models that have to meet: the rack's reason (`rack_block`). **Not
        // asked whether the other fourteen are there**, unlike the rack: the
        // server puts down and takes away all fifteen together, and the one
        // time a mesher sees fewer is a neighbouring chunk that has not
        // arrived yet -- when a hut drawn whole is right and a hut drawn as
        // nothing is a hole in the camp until it does.
        primitive_shared::types::BLOCK_LEAN_TO if primitive_shared::lean_to::is_anchor(block) => {
            lean_to_block(at, block, textures, light, vertices, indices);
            return;
        }
        primitive_shared::types::BLOCK_LEAN_TO => return,
        _ if is_furnace(block) => {
            furnace_block(at, block, textures, light, vertices, indices);
            return;
        }
        _ => return,
    };
    // Face 4 is +z and 5 is -z, as the piece is written. Measured on the
    // boxes rather than named in the file, so a blanket lengthened to the
    // seam in Blockbench opens its end there too.
    // Not a lean-to's: its model is the whole hut, and nothing in it runs
    // into a partner's cell to be left open at the seam.
    let bed = bed && block_kind(block) != primitive_shared::types::BLOCK_LEAN_TO;
    let open = |piece: &PropBox| match (bed && partnered, head) {
        (true, true) if piece.to[2] >= 16.0 => 1 << 4,
        (true, false) if piece.from[2] <= 0.0 => 1 << 5,
        _ => 0,
    };
    push_prop(at, prop(model), quarters, false, hinged, open, primitive_shared::types::furniture_wood(block), textures, light, vertices, indices);
}

/// **A kiln or a bloomery** (`workstations/kiln.bbmodel`,
/// `workstations/bloomery.bbmodel`): clay round a fire, written with the
/// mouth toward north and turned as the workshops are, to face whoever put
/// it down -- the side they feed it from.
///
/// **They were cubes**, a picture of a stoke hole on one face and of a flue on
/// the top ("сделай настоящие 3D модели горна и домницы"). A kiln is a squat
/// dome of daub on a footing of stones, broad at the belly, narrowing to a
/// collar round its flue, with an arched stoke hole low in front; a bloomery
/// is a narrower shaft of clay in courses, open at the top, a clay tuyere let
/// into its foot on one side for the bellows and a tap hole in front for the
/// slag, on a stone hearth. Each stays inside its one cell and fills its box
/// (the footing is the whole floor, the collar and the rim reach the top),
/// so the collider, the ray and the outline -- the server's cube, the cell,
/// the model's own faces -- all agree without either side changing a rule.
///
/// What is drawn differently from any other model of boxes, and why:
///
/// * **`Material::Hearth` wears the block's own row face by face**, cold or
///   alight, in the pose the model is written in (the plain kind, facing
///   north): the row's pictures are drawn for exactly this -- the painted
///   hole is where the modelled hole's back wall is, the flue's dark square
///   is where the flue is.
/// * **The `bare` boxes are drawn cold and the `loaded` ones alight**, as
///   on a rack (`RACK_LOADED`), with "alight" read off the id
///   (`types::is_burning`) rather than a variant bit.
/// * **A `loaded` box is lit by itself**: the fire's own light, the brightest
///   there is, as the flame over a campfire is (`flame_block`). It is the
///   light the cell is lit by, so lighting it by the cell would draw the
///   coals at the level of the turf beside them -- at night, a dull ember in
///   a hole, where the stoke hole of a working kiln is the brightest thing in
///   the yard.
///
/// Rejected: **a model built by arithmetic here**, the way the pit kiln and
/// the campfire are (`pit_kiln_block`, `campfire_block`). Those are functions
/// of what is in them -- pots, fibre, logs, a ring's rock, a flame's size --
/// and a file of one state would be wrong in the others. A furnace is two
/// fixed shapes, cold and alight, which is what a file with a `bare` and a
/// `loaded` group says; written as a file, it is a model the owner can open
/// in Blockbench and move a box of, as the anvil and the workbench are.
pub(crate) fn furnace_block(
    at: [f32; 3],
    block: BlockId,
    textures: &crate::engine::texture::FaceLayers,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    use crate::logic::models::{prop, Prop};
    use primitive_shared::types::{block_facing, block_kind, is_burning, BLOCK_BLOOMERY, BLOCK_BLOOMERY_LIT, MAX_LIGHT};
    let model = if matches!(block_kind(block), BLOCK_BLOOMERY | BLOCK_BLOOMERY_LIT) { Prop::Bloomery } else { Prop::Kiln };
    let quarters = turned_from_north(block_facing(block));
    let alight = is_burning(block);
    // The row as the model is written: the kind alone faces north, so face 5
    // (-z, where the mouth is written) is the row's front picture.
    let plain = block_kind(block);
    let own: [u32; 6] = std::array::from_fn(|face| textures.layer_for_face(plain, face));
    let (sky, block_light) = (light & 0x0F, (light >> 4) & 0x0F);
    for piece in prop(model).iter().filter(|piece| if alight { !piece.bare } else { !piece.loaded }) {
        let layers = if piece.material == Material::Hearth { own } else { [piece.material.layer(textures); 6] };
        let fire = if piece.loaded { MAX_LIGHT } else { block_light };
        push_box_moved(
            at,
            piece.from,
            piece.to,
            quarters,
            piece.tilt.map(Tilt::swing),
            layers,
            piece.material.cropped(),
            sky,
            fire,
            0,
            0,
            vertices,
            indices,
        );
    }
}

/// **A butcher's table** (`workstations/butcher_table.bbmodel`): written
/// worked from north, turned as the workshops are.
///
/// **What is in its id is what is drawn**: the cleaver standing in its top is
/// the file's `loaded` group, shown while `butchery::CLEAVER_IN` is set -- the
/// rack's skin's arrangement -- and the top's boxes (`Material::ButcherTop`)
/// wear the bloodied picture for the blood in it (`butchery::blood`,
/// `texture::EXTRA_BUTCHER_BLOOD`) in place of the clean one. The rest is the
/// table as the file has it.
///
/// Rejected: **blood as stains of their own**, thin boxes laid over the top a
/// level at a time. Two faces a quarter sixteenth apart flicker at a distance,
/// and blood that sits *on* the wood rather than in it is paint; a picture of
/// the grain with the blood run into the chop marks is what a table that has
/// been used looks like.
pub(crate) fn butcher_table_block(
    at: [f32; 3],
    block: BlockId,
    textures: &crate::engine::texture::FaceLayers,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    use crate::logic::models::{prop, Prop};
    use primitive_shared::butchery::{blood, has_cleaver};
    let quarters = turned_from_north(primitive_shared::types::block_facing(block));
    let model = prop(Prop::ButcherTable);
    let (tops, rest): (Vec<PropBox>, Vec<PropBox>) = model.iter().partition(|piece| piece.material == Material::ButcherTop);
    push_prop(at, &rest, quarters, has_cleaver(block), Hinged::Whole, |_| 0, 0, textures, light, vertices, indices);
    let level = blood(block);
    let top = if level == 0 {
        Material::ButcherTop.layer(textures)
    } else {
        textures.extra(crate::engine::texture::EXTRA_BUTCHER_BLOOD + usize::from(level) - 1)
    };
    let (sky, block_light) = (light & 0x0F, (light >> 4) & 0x0F);
    for piece in tops.iter().filter(|piece| !piece.loaded && !piece.inside) {
        push_box_moved(
            at,
            piece.from,
            piece.to,
            quarters,
            piece.tilt.map(Tilt::swing),
            [top; 6],
            true,
            sky,
            block_light,
            0,
            0,
            vertices,
            indices,
        );
    }
}

/// **A lean-to, drawn whole by its middle cell** (`lean_to::is_anchor`):
/// `furniture/lean_to.bbmodel`, turned as a bed is (`bed_quarters`, which is
/// `lean_to::quarters`).
///
/// **Its `inside` is the hollow under the thatch, drawn always and in the
/// shade.** In a chest the group is the lining a shut lid boxes in, so it is
/// left out unless the lid is up (`push_prop`); a hut has no lid, and its
/// bed, its ribs and the undersides of its leaves are what anybody looking
/// in at the mouth sees. Lit by the cell as the rest of the model is, they
/// were as bright as the grass outside -- a hut that was a heap of leaves
/// round a sunlit floor. So they are drawn with a third of the sky and half
/// the fire: dim enough to read as the inside of something roofed, not the
/// black of a shut box, because a debris hut is open at one end.
pub(crate) fn lean_to_block(
    at: [f32; 3],
    block: BlockId,
    textures: &crate::engine::texture::FaceLayers,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    use crate::logic::models::{prop, Prop};
    let quarters = bed_quarters(primitive_shared::types::block_facing(block));
    let model = prop(Prop::LeanTo);
    let outside: Vec<PropBox> = model.iter().filter(|piece| !piece.inside).copied().collect();
    let under: Vec<PropBox> = model.iter().filter(|piece| piece.inside).map(|piece| PropBox { inside: false, ..*piece }).collect();
    push_prop(at, &outside, quarters, false, Hinged::Whole, |_| 0, 0, textures, light, vertices, indices);
    let (sky, fire) = (light & 0x0F, (light >> 4) & 0x0F);
    let shaded = (sky / 3) | ((fire / 2) << 4);
    push_prop(at, &under, quarters, false, Hinged::Whole, |_| 0, 0, textures, shaded, vertices, indices);
}

/// **A chest's lid alone, swung `angle` radians open**, in its cell's space
/// like everything the frame draws (`at` is the cell's corner measured from
/// the render origin).
///
/// Drawn by the frame and not by the mesher for the reason the things a hand
/// set down are (`ChunkManager::set_down`): it moves while the chunk stands
/// still, and a chunk remeshed on every frame of a third of a second of
/// swing is forty-odd rebuilds for one lid. The chunk mesh leaves the lid
/// out for exactly as long as this is drawing it (`Hinged::Bodied`), so the
/// two never both draw it and there is never a gap where neither does.
pub(crate) fn chest_lid_block(
    at: [f32; 3],
    block: BlockId,
    angle: f32,
    textures: &crate::engine::texture::FaceLayers,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    let hinged = Hinged::Lid(Swing::lid(angle));
    furniture_block_hinged(at, block, false, hinged, textures, light, vertices, indices);
}

/// Whether a block that is carried or lies dropped is drawn as its own model
/// -- the boxes `build_mesh` stands in the world -- rather than as a cube or
/// a sprite. See [`carried_model`].
pub(crate) fn has_carried_model(block: BlockId) -> bool {
    use primitive_shared::types as t;
    let kind = t::block_kind(block);
    // A plant dug up whole: its planes in a clod (`rooted_plant_model`).
    primitive_shared::garden::is_rooted(block)
        || t::is_barrel(block)
        || t::is_branch(block)
        || t::is_campfire(block)
        || is_furniture(block)
        || t::is_door(block)
        || t::is_step(block)
        // ...and a cache's bundle or pot (`cache_block`).
        || primitive_shared::cache::is_holder(block)
        // ...and a mortar, its pestle leaning in it (`mortar_block`).
        || primitive_shared::mortar::is_mortar(block)
        // ...and a churn, its dasher standing in it (`churn_block`).
        || primitive_shared::churn::is_churn(block)
        // ...and a spit (`spit_block`).
        || primitive_shared::spit::is_spit(block)
        // ...and every torch, which is one head on two sticks (`torch_head`).
        || t::is_torch(block)
        || primitive_shared::wildfire::is_standing_torch(block)
        // ...and the rubble of a dig and the pebbles of a path, which are
        // stones of their own rock (`lump_block`, `pebble_block`).
        || is_pebble(block)
        || matches!(
            kind,
            t::BLOCK_STONE_CHIPS
                | t::BLOCK_JUG
                | t::BLOCK_DRYING_RACK
                | t::BLOCK_HIDE_FRAME
                | t::BLOCK_NEST
                | t::BLOCK_NEST_EGGS
                | t::BLOCK_OSTRICH_NEST
                | t::BLOCK_COCONUT
                | t::BLOCK_CAIRN
        )
}

/// A block as it is carried or dropped: the geometry `build_mesh` draws it
/// with in the world, built outside the world, in its own cell's space -- 0
/// to 1 across, standing on its floor at 0. Emits nothing and answers false
/// for a block with no model of its own.
///
/// **The report this answers**: "у предметов нету 3д модели только блок или
/// текстура". A barrel stood in the camp as staves round water and was held
/// in the hand as a flat picture of a barrel given a texel of thickness,
/// because `TextureManager::load` cuts an item model out of any block with a
/// carried picture, and the carried picture is the *icon*. A table with no
/// icon was a cube of planks. Both were the rule "a block with no model of its
/// own is a cube", written before any block had one.
///
/// Three ways were weighed:
///
/// * **A model per item, drawn or modelled separately.** A second shape for
///   every piece of furniture, free to disagree with the first the next time
///   either changes -- the bed has already been rebuilt twice.
/// * **Meshing a one-block world around it** with `build_mesh`. The same
///   geometry, but a neighbourhood of chunks to fill per model and a
///   frame's worth of meshing for every barrel on the floor.
/// * **The emitters themselves** (chosen). `jug_block`, `barrel_block` and
///   the rest take a place and a light and write boxes; called here with a
///   place of nought they are the world's model and nothing else, for a few
///   dozen quads a frame.
///
/// **Built with a light that is a marker, not a light**: all the sky and no
/// fire. [`place_carried`] relights every vertex where the thing actually is,
/// and the one thing it keeps is fire found in the model -- the flame of a lit
/// hearth, which `flame_block` builds at full block light because it is the
/// source.
pub(crate) fn carried_model(
    block: BlockId,
    textures: &crate::engine::texture::FaceLayers,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) -> bool {
    use primitive_shared::types as t;
    const OPEN_SKY: u8 = 0x0F;
    let kind = t::block_kind(block);
    if primitive_shared::garden::is_rooted(block) {
        rooted_plant_model(block, textures, OPEN_SKY, vertices, indices);
    } else if t::is_barrel(block) {
        barrel_block([0.0; 3], block, textures, OPEN_SKY, vertices, indices);
    } else if kind == t::BLOCK_JUG {
        jug_block([0.0; 3], block, textures, OPEN_SKY, vertices, indices);
    } else if kind == t::BLOCK_LEAN_TO {
        // **The whole hut**, drawn by its middle cell as it stands in the
        // world: carried and dropped as one thing, and placed as fifteen.
        furniture_block([0.0; 3], primitive_shared::lean_to::cell(t::Facing::South, 8), true, textures, OPEN_SKY, vertices, indices);
    } else if t::is_bed(block) {
        // **Both halves**, the head to the north of the foot and the seam
        // between them left open, as a bed stands in the world. A bed -- or a
        // straw pallet -- is carried as one thing and placed as two cells, and
        // half of one on its own is a crate with a pillow at one end.
        furniture_block([0.0, 0.0, -1.0], t::bed_half_of(kind, t::Facing::South, true), true, textures, OPEN_SKY, vertices, indices);
        furniture_block([0.0; 3], t::bed_half_of(kind, t::Facing::South, false), true, textures, OPEN_SKY, vertices, indices);
    } else if is_furniture(block) {
        furniture_block([0.0; 3], block, false, textures, OPEN_SKY, vertices, indices);
    } else if t::is_door(block) {
        // **Both halves**, the top over the bottom, for the bed's reason: a
        // door is carried as one thing and hung as two cells, and the lower
        // half alone is a square of boards with a handle on it.
        let lower = t::faced(t::BLOCK_DOOR, t::Facing::North);
        door_block([0.0; 3], lower, textures, [OPEN_SKY; 3], vertices, indices);
        door_block([0.0, 1.0, 0.0], t::door_partner((0, 0, 0), lower).map_or(lower, |(_, top)| top), textures, [OPEN_SKY; 3], vertices, indices);
    } else if t::is_step(block) {
        step_block([0.0; 3], block, |_, _, _| t::BLOCK_AIR, textures, OPEN_SKY, vertices, indices);
    } else if matches!(kind, t::BLOCK_DRYING_RACK | t::BLOCK_HIDE_FRAME) {
        rack_block([0.0; 3], block, RackColumns::Lone, textures, OPEN_SKY, vertices, indices);
    } else if matches!(kind, t::BLOCK_NEST | t::BLOCK_NEST_EGGS) {
        nest_block([0.0; 3], block, textures, OPEN_SKY, vertices, indices);
    } else if kind == t::BLOCK_OSTRICH_NEST {
        ostrich_nest_block([0.0; 3], block, textures, OPEN_SKY, vertices, indices);
    } else if primitive_shared::cache::is_holder(block) {
        cache_block([0.0; 3], block, textures, OPEN_SKY, vertices, indices);
    } else if primitive_shared::mortar::is_mortar(block) {
        mortar_block([0.0; 3], block, textures, OPEN_SKY, vertices, indices);
        mortar_moving([0.0; 3], block, 0.0, PestlePose::REST, textures, OPEN_SKY, vertices, indices);
    } else if primitive_shared::churn::is_churn(block) {
        churn_block([0.0; 3], block, textures, OPEN_SKY, vertices, indices);
        churn_moving([0.0; 3], block, 0.0, 0.0, textures, OPEN_SKY, vertices, indices);
    } else if primitive_shared::spit::is_spit(block) {
        // Carried, the sticks would hang a cell under the hand: the pole
        // alone, lifted to where the forks would hold it.
        spit_moving([0.0; 3], block, [0; 4], 0.0, textures, OPEN_SKY, vertices, indices);
    } else if kind == t::BLOCK_CAIRN {
        cairn_block([0.0; 3], block, textures, OPEN_SKY, vertices, indices);
    } else if kind == t::BLOCK_STONE_CHIPS {
        lump_block([0.0; 3], block, held_lump_shape(block), textures, OPEN_SKY, vertices, indices);
    } else if is_pebble(block) {
        // The stones as they lay in the cell, unturned: a pebble picked up
        // is the few stones the path showed, not one of them blown up to the
        // size every dropped thing is drawn at.
        pebble_block([0.0; 3], 0, false, block, textures, OPEN_SKY, vertices, indices);
    } else if kind == t::BLOCK_COCONUT {
        // A nut of the palm's own bunch, not the icon given a texel of
        // thickness: "кокосы надо добавлять как модели".
        coconut_block([0.0; 3], textures, OPEN_SKY, vertices, indices);
    } else if kind == t::BLOCK_PALM_TRUNK {
        // A lone piece, as the world draws one with no palm round it: an
        // upright post the height of its cell, with its cut at both ends the
        // way a carried log shows its own. The branch path below would wear
        // bark all round.
        palm_trunk_block([0.0; 3], block, |_, _, _| t::BLOCK_AIR, textures, OPEN_SKY, vertices, indices);
    } else if t::is_branch(block) {
        // **Standing on end, the height of its cell.** A lone piece joined
        // to nothing is drawn as a knot -- a cube its own width -- which is
        // right in a tree and reads as a block of bark in a hand. Joined
        // above and below to "a piece of width nought" it runs the full
        // height and keeps both cut ends, because nothing nought wide can
        // bury them.
        branch_block([0.0; 3], block, ([Some(0), Some(0), None, None, None, None], ALONE), textures, OPEN_SKY, vertices, indices);
    } else if t::is_torch(block) {
        hand_torch_model(block, textures, OPEN_SKY, vertices, indices);
    } else if primitive_shared::wildfire::is_standing_torch(block) {
        standing_torch_model(block, textures, OPEN_SKY, vertices, indices);
    } else if t::is_campfire(block) {
        // A ring carried is the ring set down (`campfire_block`); a fire pit
        // has no ring and is still its box.
        if primitive_shared::campfire::has_ring(block) {
            campfire_block([0.0; 3], block, textures, OPEN_SKY, vertices, indices);
        } else {
            hearth_box(block, textures, vertices, indices);
        }
        if let Some(flame) = primitive_shared::campfire::flame_of(block) {
            flame_block([0, 0, 0], [0.0; 3], flame, textures, OPEN_SKY, vertices, indices);
        }
    } else {
        return false;
    }
    true
}

/// **A piece of branch as it stood in its tree**, in its own cell's space,
/// joined to whatever `near` says is round it -- the post and arms the
/// mesher drew it with, rather than the lone upright post a piece in a hand
/// is ([`carried_model`]). For a felled tree's pieces as they fall
/// (`logic::tree_fall`), with `near` the tree that stood and nothing else.
/// Emits nothing and answers false for a block that is not a piece.
pub(crate) fn piece_model(
    block: BlockId,
    near: impl Fn(i32, i32, i32) -> BlockId,
    textures: &crate::engine::texture::FaceLayers,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) -> bool {
    use primitive_shared::types as t;
    const OPEN_SKY: u8 = 0x0F;
    if t::block_kind(block) == t::BLOCK_PALM_TRUNK {
        palm_trunk_block([0.0; 3], block, near, textures, OPEN_SKY, vertices, indices);
    } else if t::is_branch(block) {
        branch_block([0.0; 3], block, primitive_shared::branch::joins(near), textures, OPEN_SKY, vertices, indices);
    } else {
        return false;
    }
    true
}

/// The clod a plant dug up whole carries (`garden::is_rooted`), in
/// sixteenths: a lump of earth six across and four tall, lifted off the floor
/// by the roots under it. Its sides wear the clod's own picture where the
/// lump is drawn in it (`plants/root_clod.png`, rows 10 to 13 and columns 5
/// to 10, read as `face_uv` reads a side), its top and bottom the earth's.
const CLOD: ([f32; 3], [f32; 3]) = ([5.0, 2.0, 5.0], [11.0, 6.0, 11.0]);
/// The roots under it: four strands a sixteenth thick and one or two long,
/// hanging off the clod's floor near its corners -- uneven, so they read as
/// roots and not as the legs of a stool.
const ROOTS: [([f32; 3], [f32; 3]); 4] = [
    ([6.0, 0.0, 6.0], [7.0, 2.0, 7.0]),
    ([9.0, 1.0, 6.0], [10.0, 2.0, 7.0]),
    ([7.0, 0.0, 9.0], [8.0, 2.0, 10.0]),
    ([9.0, 1.0, 9.0], [10.0, 2.0, 10.0]),
];
/// How far in from the cell's corners the plant's two planes stand, and how
/// tall they are over the clod's top: a tuft's own inset and a block of
/// height, so the plant in the hand is the plant that stood in the meadow.
const ROOTED_INSET: f32 = 0.15;
/// Where a rooted plant's planes stand: the top of its clod, in its cell's
/// space -- what a fist holds it by (`player_model::laid_in_frame`).
pub(crate) const ROOTED_FOOT: f32 = CLOD.1[1] * T;

/// **A plant dug up whole, as a thing in the hand or on the ground**: the
/// plant's own two crossed planes standing in a clod of earth with its roots
/// hanging out of the bottom.
///
/// "У добытых цельных растений нет корня и земли". A flower dug up with its
/// root was carried as the sprite cut from the flower's own picture -- the
/// same flat flower a picked one is -- so what a careful dig gave a player
/// was invisible in the one place they look at it longest. Three ways were
/// weighed:
///
/// * **A rooted picture per plant**, cut into a sprite like any item. Forty
///   pictures for forty plants, and the clod would be a stripe of brown
///   painted on a flat card.
/// * **The sprite with a clod model under it**: a flat card standing in a
///   lump of earth, half one kind of thing and half the other.
/// * **The world's own planes over a voxel clod (chosen)**: the plant is
///   drawn exactly as it stood -- the two crossed quads the mesher gives every
///   cross, its own picture -- and the clod and its roots are boxes on the
///   texel grid like every model (`logic::voxel_grid`). One model for every
///   plant, built from the plant's id, and nothing to draw when a plant is
///   added.
///
/// **The leaves yellow as it wilts** (`garden::life_left`): the planes carry a
/// climate tint walking from the picture's own green toward the steppe's
/// straw (`pack_tint`, hot and drying out), which the shader lays on the
/// green of a texel and not on its brown. The earth never yellows.
fn rooted_plant_model(
    block: BlockId,
    textures: &crate::engine::texture::FaceLayers,
    sky: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    use primitive_shared::types as t;
    let clod = textures.root_clod();
    let earth = textures.layer_for_face(t::BLOCK_DIRT, 0);
    push_box_faces([0.0; 3], CLOD.0, CLOD.1, 0, [earth, earth, clod, clod, clod, clod], true, sky, 0, 0, vertices, indices);
    let root = textures.layer_for_face(t::BLOCK_HAYSTACK, 2);
    for (from, to) in ROOTS {
        push_box([0.0; 3], from, to, 0, root, true, sky, 0, vertices, indices);
    }
    // The plant, standing on the clod's top.
    let kind = t::block_kind(block);
    let layer = textures.layer_for_face(kind, cross_face(kind));
    let foot = ROOTED_FOOT;
    let tint = wilt_tint(block);
    let packed = pack_light(sky, 0, 3, 0);
    let (lo, hi) = (ROOTED_INSET, 1.0 - ROOTED_INSET);
    for (a, b) in [((lo, lo), (hi, hi)), ((lo, hi), (hi, lo))] {
        let base = vertices.len() as u32;
        let corners = [(a.0, foot, a.1), (b.0, foot, b.1), (b.0, foot + 1.0, b.1), (a.0, foot + 1.0, a.1)];
        for (corner, uv) in corners.into_iter().zip([[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]]) {
            vertices.push(Vertex::tinted([corner.0, corner.1, corner.2], uv, layer, packed, tint));
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

/// The tint a rooted plant's leaves are drawn in: none while it is fresh,
/// then a climate (`pack_tint`) at the hot end, drier the further it has
/// wilted -- the swamp's deep green going to the steppe's straw. See
/// [`rooted_plant_model`].
pub(crate) fn wilt_tint(block: BlockId) -> u32 {
    let gone = 1.0 - primitive_shared::garden::life_left(block);
    if gone < 0.25 {
        return 0;
    }
    pack_tint(1.0, (1.0 - gone) * 0.6)
}

/// A ring of stones as `build_mesh` draws one: the block's own six pictures
/// on a cube as tall as its row, the sides wearing the top rows of their
/// picture as `side_crop` cuts them in the world.
fn hearth_box(
    block: BlockId,
    textures: &crate::engine::texture::FaceLayers,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    let top = primitive_shared::types::block_height(block);
    for (face_index, face) in faces().iter().enumerate() {
        let layer = textures.layer_for_face(block, face_index);
        let packed = pack_light(15, 0, 3, face_index as u8);
        let base = vertices.len() as u32;
        for corner in face.corners.iter() {
            let uv = face_uv(face_index, *corner);
            let vertex = Vertex::new([corner[0], corner[1] * top, corner[2]], uv, layer, packed);
            vertices.push(if face_index >= 2 { vertex.with_fine_uv([uv[0], uv[1] * top]) } else { vertex });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

/// The smallest and largest corner of a model, per axis.
pub(crate) fn extent(vertices: &[Vertex]) -> (glam::Vec3, glam::Vec3) {
    extent_through(vertices, glam::Mat4::IDENTITY)
}

/// ...and of the model put through `transform` first.
pub(crate) fn extent_through(vertices: &[Vertex], transform: glam::Mat4) -> (glam::Vec3, glam::Vec3) {
    vertices.iter().fold((glam::Vec3::splat(f32::MAX), glam::Vec3::splat(f32::MIN)), |(low, high), v| {
        let p = transform.transform_point3(glam::Vec3::from_array(v.position));
        (low.min(p), high.max(p))
    })
}

/// Whether a carried model lies on its side when it is dropped rather than
/// standing on its floor: **a torch**, which is a stick. Stood on its end it
/// is a stake somebody drove into the grass, and at the size a dropped thing
/// is drawn (`entities::MODEL_DRAWN`, by the longest side) a stick on end is
/// a hair of a thing; on its side it is a torch somebody let go of.
pub(crate) fn lies_down_when_dropped(block: BlockId) -> bool {
    primitive_shared::types::is_torch(block) || primitive_shared::wildfire::is_standing_torch(block)
}

/// A model from [`carried_model`], put somewhere: every corner through
/// `transform`, and every vertex lit by `light` -- the sky and the fire where
/// the thing now is.
///
/// **The face index turns with the geometry**, and this is the third place in
/// this codebase to learn it. The shader makes a normal out of the index, so a
/// barrel spun on the floor with its model-space indices is lit as though it
/// had not turned: its shading welded to the barrel instead of to the sun
/// (`entities::spun_face`, `animal_model::world_face_of`). Each index is
/// turned by the same transform and snapped to the nearest of the six --
/// all a light word can say -- the answer `item_model::nearest_face` gives a
/// sprite. Turning the declared index rather than asking the winding keeps a
/// flame a flame: its crossed quads say "up" so a fire is as bright from
/// every side, and the winding would say "sideways".
///
/// **...but a face whose index *is* its winding is asked its winding again.**
/// A leaning box -- a lace of a hide frame, a stake's spike -- was already snapped once when it was built, to the
/// nearest of six; turning that snapped axis and snapping again answers for
/// an axis the face never pointed along, and a hide frame held at an angle
/// lit a cord's top as its side. So a quad whose built index is the nearest
/// face to its built winding takes the nearest face to its placed winding,
/// which is the index it would have had if it had been built where it is;
/// only a quad lit on purpose against its winding -- the flame -- has its
/// declared index turned.
///
/// **Fire the model carries is kept**: a vertex built with block light keeps
/// the brighter of its own and the cell's, so the flame on a lit hearth in the
/// hand burns in the dark.
pub(crate) fn place_carried(
    model: &[Vertex],
    model_indices: &[u32],
    transform: glam::Mat4,
    (sky, block_light): (u8, u8),
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    let base = vertices.len() as u32;
    let winding = |corners: &[glam::Vec3]| (corners[1] - corners[0]).cross(corners[2] - corners[1]);
    // Quads when the model is quads, which every carried model is; a vertex
    // on its own when it is not, and then the declared index is all there is.
    let quad = if model.len().is_multiple_of(4) { 4 } else { 1 };
    for corners in model.chunks_exact(quad) {
        // Arrays and not vectors: this runs for the thing in the hand on
        // every frame.
        let mut built = [glam::Vec3::ZERO; 4];
        let mut placed = [glam::Vec3::ZERO; 4];
        for (k, vertex) in corners.iter().enumerate() {
            built[k] = glam::Vec3::from_array(vertex.position);
            placed[k] = transform.transform_point3(built[k]);
        }
        let declared = (((corners[0].packed & LIGHT_MASK) >> 10) & 7).min(5) as u8;
        let lit_by_winding = quad == 4
            && winding(&built).length_squared() > 0.0
            && winding(&placed).length_squared() > 0.0
            && crate::engine::item_model::nearest_face(winding(&built)) == declared;
        for (vertex, position) in corners.iter().zip(placed.iter()) {
            let word = vertex.packed & LIGHT_MASK;
            let own_fire = ((word >> 4) & 15) as u8;
            let turned = if lit_by_winding {
                crate::engine::item_model::nearest_face(winding(&placed))
            } else {
                let (axis, sign) = FACE_OUTWARD[((word >> 10) & 7).min(5) as usize];
                let mut normal = glam::Vec3::ZERO;
                normal[axis] = sign as f32;
                crate::engine::item_model::nearest_face(transform.transform_vector3(normal))
            };
            vertices.push(Vertex {
                position: position.to_array(),
                packed: (vertex.packed & !LIGHT_MASK) | pack_light(sky, block_light.max(own_fire), 3, turned),
                uv: vertex.uv,
            });
        }
    }
    indices.extend(model_indices.iter().map(|index| base + index));
}

/// **Small boxes of a block's own picture, added to a chunk's mesh**, for a
/// photograph: `(chunk-local centre, half a side in blocks, texture layer)`.
///
/// For the scenarios' shots (`scenario::shots`), whose offscreen tool draws
/// meshes and nothing else -- no particles, no entities -- so the float on
/// the water, the ring a fish makes and the fish itself would be missing
/// from exactly the pictures that are about them. Put in the solid pass's
/// group of faces that look no one way, where the models already are, so
/// the renderer's per-direction culling never throws one away.
#[cfg(test)]
pub(crate) fn add_geometry(buffers: &mut MeshBuffers, vertices: &[Vertex], indices: &[u32]) {
    // Whatever else a scenario's picture has to show that is not the world:
    // the animals, built by the entity list itself around this chunk's
    // corner (`scenario::shots`). Into the same group the specks go in, for
    // the same reason.
    let base = buffers.vertices.len() as u32;
    buffers.vertices.extend_from_slice(vertices);
    let extra: Vec<u32> = indices.iter().map(|i| i + base).collect();
    let added = extra.len() as u32;
    let into = buffers.solid_groups[0] as usize;
    buffers.indices.splice(into..into, extra);
    for end in &mut buffers.solid_groups {
        *end += added;
    }
    for start in buffers.sections.starts.iter_mut().flatten() {
        *start += added;
    }
    buffers.solid_index_count += added;
    buffers.twig_from += added;
    buffers.leaf_end += added;
    buffers.sprite_end += added;
    buffers.top = vertices.iter().fold(buffers.top, |top, v| top.max(v.position[1]));
}

/// Boxes, for a scenario's photograph: see `add_geometry` for the other thing
/// a picture can be handed.
#[cfg(test)]
pub(crate) fn add_specks(buffers: &mut MeshBuffers, specks: &[([f32; 3], f32, u32)]) {
    let mut extra = Vec::new();
    for &(centre, half, layer) in specks {
        let at = [centre[0].floor(), centre[1].floor(), centre[2].floor()];
        let from = [
            (centre[0] - at[0] - half) * 16.0,
            (centre[1] - at[1] - half) * 16.0,
            (centre[2] - at[2] - half) * 16.0,
        ];
        let to = [from[0] + half * 32.0, from[1] + half * 32.0, from[2] + half * 32.0];
        push_box(at, from, to, 0, layer, false, 15, 0, &mut buffers.vertices, &mut extra);
    }
    let added = extra.len() as u32;
    let into = buffers.solid_groups[0] as usize;
    buffers.indices.splice(into..into, extra);
    for end in &mut buffers.solid_groups {
        *end += added;
    }
    for start in buffers.sections.starts.iter_mut().flatten() {
        *start += added;
    }
    buffers.solid_index_count += added;
    buffers.twig_from += added;
    buffers.leaf_end += added;
    buffers.sprite_end += added;
    buffers.top = specks.iter().fold(buffers.top, |top, &(centre, half, _)| top.max(centre[1] + half));
}

/// One axis-aligned box of a bespoke model, in sixteenths of a cell.
///
/// `quarters` turns it about the middle of the cell, so a model is
/// written once facing north and the four facings come out of the same
/// numbers -- see `types::Facing`.
///
/// **Every face wears a strip of the picture cut to its own size.** A
/// terrain vertex carries one *bit* of texture coordinate per axis, so
/// for a long time every face wore the whole picture corner to corner --
/// a pole two sixteenths wide showed all sixteen columns of bark
/// squeezed into two, which reads as noise glued to a stick. A crop code
/// in the tint byte fixed that for sizes that were powers of two, and a
/// real place in the picture fixes it for every size (see `FINE_UV_BIT`):
/// a face two sixteenths wide shows two texels of bark, the density the
/// block beside it is drawn at, and a face six sixteenths tall shows six.
/// `cropped` says whether the faces wear the piece of the picture that
/// lies under them (a material: bark, bare wood) or the middle of it (a
/// picture drawn for the face, like the stretched hide) -- the same
/// distinction `animal_model::Skin::tiles` makes. Neither squeezes.
#[allow(clippy::too_many_arguments)]
fn push_box(
    at: [f32; 3],
    from: [f32; 3],
    to: [f32; 3],
    quarters: u32,
    layer: u32,
    cropped: bool,
    sky: u8,
    block_light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    push_box_open(at, from, to, quarters, layer, cropped, sky, block_light, 0, vertices, indices);
}

/// `push_box`, leaving out the faces whose bits are set in `open` -- bit
/// `n` for face `n` of the box as it is written, before `quarters` turns
/// it.
///
/// For a model whose boxes run into each other end to end, where a face is
/// known to be buried: see `branch_block`. Every other model draws all six
/// and lets the depth test bury them, which is right for a box whose
/// neighbour might not cover it.
#[allow(clippy::too_many_arguments)]
fn push_box_open(
    at: [f32; 3],
    from: [f32; 3],
    to: [f32; 3],
    quarters: u32,
    layer: u32,
    cropped: bool,
    sky: u8,
    block_light: u8,
    open: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    push_box_faces(at, from, to, quarters, [layer; 6], cropped, sky, block_light, open, vertices, indices);
}

/// **A hinge**: which axis a box turns about, through where, and how far.
///
/// Two things turn on one. A chest's lid, about an east-west axis along its
/// back edge ([`Swing::lid`]): a chest is written facing north
/// (`furniture_block`), so the lid rises toward the player standing in front
/// of it. And a box a model file writes leaning -- a stake's spikes -- about
/// whichever one axis its `rotation` names (`models::prop_boxes`).
///
/// **One axis, never three.** Blockbench turns a box about x, y and z in an
/// order the file does not state, and a reader that guessed the order would
/// draw a box the editor shows somewhere else; about one axis there is no
/// order to guess. It is also what Minecraft's own model format allows, so a
/// modeller already works within it.
///
/// In cell coordinates, 0..1, like everything `push_box_moved` works in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Swing {
    /// 0 x (east-west), 1 y, 2 z (north-south).
    pub axis: usize,
    /// A point the axis passes through.
    pub pivot: [f32; 3],
    /// Radians, turned right-handed about the axis, as Blockbench turns.
    /// About x, positive lifts what lies in front of the axis (`-z`).
    pub angle: f32,
}

impl Swing {
    /// A chest's lid, `angle` radians open about [`LID_HINGE`].
    pub(crate) fn lid(angle: f32) -> Swing {
        Swing { axis: 0, pivot: [0.0, LID_HINGE[0], LID_HINGE[1]], angle }
    }

    /// Where a point ends up, turned about the axis through the pivot.
    #[inline]
    fn turn(self, point: [f32; 3]) -> [f32; 3] {
        let (u, v) = ((self.axis + 1) % 3, (self.axis + 2) % 3);
        let (du, dv) = (point[u] - self.pivot[u], point[v] - self.pivot[v]);
        let (sin, cos) = self.angle.sin_cos();
        let mut out = point;
        out[u] = self.pivot[u] + du * cos - dv * sin;
        out[v] = self.pivot[v] + du * sin + dv * cos;
        out
    }

    /// Which of the six faces (`push_box_moved`'s order) face `face` has come
    /// to look along: its normal turned, and the nearest of the six.
    fn face_after(self, face: usize) -> usize {
        const NORMALS: [[f32; 3]; 6] =
            [[0.0, 1.0, 0.0], [0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 0.0, -1.0]];
        let normal = Swing { pivot: [0.0; 3], ..self }.turn(NORMALS[face]);
        (0..6)
            .max_by(|&a, &b| {
                let dot = |f: usize| (0..3).map(|k| NORMALS[f][k] * normal[k]).sum::<f32>();
                dot(a).total_cmp(&dot(b))
            })
            .unwrap_or(face)
    }
}

/// A box of a block's model, in sixteenths, laid on the texel grid: every
/// face on a whole sixteenth, and no box thinner than one.
///
/// **"Всё должно быть воксельным."** A block's model is boxes on a picture
/// sixteen texels across, and a box whose edge falls inside a texel shows a
/// sliver of that texel along it -- a stripe a fraction of a pixel wide on a
/// world drawn in whole pixels. Many of the models that go through here are
/// arithmetic on the block, not a table somebody typed: a barrel's staves
/// round a circle, a jug's fill, a log pile's rows, a rack's goods hung by
/// their count. Arithmetic lands wherever it lands, and asking each of
/// thirty emitters to land on the grid is thirty places to forget.
///
/// **Every plane rounded on its own, halves toward the middle of the cell.**
/// Planes and not boxes, so two boxes that met still meet: a model made of
/// pieces -- a log's core between its two bevelled slabs -- snapped a box at
/// a time came apart, because each piece rounded its own way. Halves toward
/// the middle so a model that was symmetric stays symmetric and a pair of
/// legs keeps its size: 0.5..2.5 and 13.5..15.5 become 1..3 and 13..15,
/// where rounding every half up would have put one leg a texel in from its
/// edge and the other flush with it, and rounding halves away from the
/// middle would have made a centred pole a texel wide into one two wide. A
/// box the rounding closes up entirely -- a cord a quarter of a sixteenth
/// thick, or a pole one wide centred on the cell -- is one sixteenth thick,
/// from the texel its middle is in: the thinnest thing a voxel can be.
///
/// Rejected: **laying each model out on the grid by hand** and leaving this
/// out. That is what the model files do (`assets/models`), and it is right
/// for a table somebody drew; for a model computed from the block's state it
/// is a promise every future emitter has to keep, and this is the rule that
/// keeps it for them. `logic::voxel_grid` holds everything drawn to it.
pub(crate) fn on_the_grid(from: [f32; 3], to: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    // Ties toward eight: `round` takes them away from nought, so the
    // distance from the middle is rounded with its halves taken down.
    let snap = |x: f32| {
        let from_middle = x - 8.0;
        let whole = from_middle.abs();
        let down = if whole - whole.floor() <= 0.5 + 1e-4 { whole.floor() } else { whole.ceil() };
        8.0 + down.copysign(from_middle)
    };
    let mut lo = from.map(snap);
    let mut hi = to.map(snap);
    for axis in 0..3 {
        if hi[axis] - lo[axis] < 1.0 {
            let middle = (from[axis] + to[axis]) * 0.5;
            lo[axis] = middle.floor();
            hi[axis] = lo[axis] + 1.0;
        }
    }
    (lo, hi)
}

/// `push_box_open`, with a picture for each face: `layers` in the box's face
/// order as it is written, before `quarters` turns it.
///
/// For the one model whose ends are not its sides, a palm's trunk
/// (`palm_trunk_block`). Every other box is one material all round.
#[allow(clippy::too_many_arguments)]
fn push_box_faces(
    at: [f32; 3],
    from: [f32; 3],
    to: [f32; 3],
    quarters: u32,
    layers: [u32; 6],
    cropped: bool,
    sky: u8,
    block_light: u8,
    open: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    push_box_moved(at, from, to, quarters, None, layers, cropped, sky, block_light, 0, open, vertices, indices);
}

/// **A box on a hinge, wearing a tint**: everything `push_box_faces` does,
/// and the two things exactly one caller each needs.
///
/// * `swing` turns the box about an axis running east-west -- a chest's
///   lid rising off its body ([`LID_HINGE`]) -- before `quarters` turns
///   the model. Written as a hinge and an angle rather than a matrix
///   because the picture on each face has to stay the picture on that
///   face: the texture coordinates come from the corner *as the model is
///   written* (`face_uv`), and only the position and the face's own
///   direction move.
/// * `tint` is a foliage tint (`pack_tint`), for a crown standing in water:
///   drawn here rather than by the cube path, and untinted it came out the
///   grey-green of a leaf with no climate beside the tinted crown over it
///   (`crown_in_water`).
///
/// Split off rather than folded into `push_box_faces` so the twenty-odd
/// models that want neither pay for neither and read as they did.
#[allow(clippy::too_many_arguments)]
fn push_box_moved(
    at: [f32; 3],
    from: [f32; 3],
    to: [f32; 3],
    quarters: u32,
    swing: Option<Swing>,
    layers: [u32; 6],
    cropped: bool,
    sky: u8,
    block_light: u8,
    tint: u32,
    open: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    // **On the texel grid, whatever the arithmetic asked for.** See
    // `on_the_grid`: every box of every block's model goes through here, so
    // this is the one place a barrel stave at 3.48 or a table's leg half a
    // texel in from its corner becomes a box of whole sixteenths.
    let (from, to) = on_the_grid(from, to);
    push_box_as_written(at, from, to, quarters, swing, layers, cropped, sky, block_light, tint, open, vertices, indices);
}

/// `push_box_moved` without the grid: the box exactly where it was written.
///
/// **For the one model the owner asked to have back as it was** -- the fish
/// and the strips of meat on a drying rack (`hang_goods`), which hung off the
/// grid before "Всё воксельное" and read as fish and meat because they did:
/// a strip half a sixteenth thick is a strip, and the same strip rounded to a
/// whole texel is a plank. Everything else goes through `push_box_moved`, and
/// `logic::voxel_grid` holds it there.
#[allow(clippy::too_many_arguments)]
fn push_box_as_written(
    at: [f32; 3],
    from: [f32; 3],
    to: [f32; 3],
    quarters: u32,
    swing: Option<Swing>,
    layers: [u32; 6],
    cropped: bool,
    sky: u8,
    block_light: u8,
    tint: u32,
    open: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    push_box_with_turns(at, from, to, quarters, swing, layers, cropped, sky, block_light, tint, open, [0; 6], vertices, indices);
}

/// `push_box_as_written`, with each face's piece of the picture given a
/// quarter turn of its own (`turned_uv`), on a cropped box: what a lying
/// block's model needs to wear its picture the way the cube path lays it on
/// the lying cube (`axis_uv_turn`). See `hollow_log_block`.
#[allow(clippy::too_many_arguments)]
fn push_box_with_turns(
    at: [f32; 3],
    from: [f32; 3],
    to: [f32; 3],
    quarters: u32,
    swing: Option<Swing>,
    layers: [u32; 6],
    cropped: bool,
    sky: u8,
    block_light: u8,
    tint: u32,
    open: u8,
    uv_turns: [u32; 6],
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    // About the centre of the cell, in the same direction `Facing`
    // counts: anticlockwise from north.
    let turn = |x: f32, z: f32| -> (f32, f32) {
        let (cx, cz) = (x - 0.5, z - 0.5);
        let (rx, rz) = match quarters % 4 {
            1 => (cz, -cx),
            2 => (-cx, -cz),
            3 => (-cz, cx),
            _ => (cx, cz),
        };
        (rx + 0.5, rz + 0.5)
    };

    // **Grown by a hair, and that hair is the whole of a bug report.**
    // Two boxes of a model that touch exactly share a plane -- a nest's
    // wall against its floor, an egg on that floor, a bracket against
    // the bark it grows out of -- and a shared plane is two surfaces the
    // depth buffer cannot tell apart: which one wins is rounding, it
    // changes as the camera moves, and it reads as the model flickering.
    // A player reported it as "textures laid over each other".
    //
    // Pushing every box out by a fiftieth of a sixteenth buries the
    // hidden face inside its neighbour, where the depth test throws it
    // away and keeps throwing it away. One eight-hundredth of a block:
    // nothing an eye can measure, and no extra geometry, pass or sort.
    //
    // Named rather than written twice: the tests that hold a model
    // inside its cell have to allow exactly this much and no more, and a
    // tolerance somebody typed by hand would go out of step with it.
    let lo = [
        (from[0] - BITE) * T,
        (from[1] - BITE) * T,
        (from[2] - BITE) * T,
    ];
    let hi = [(to[0] + BITE) * T, (to[1] + BITE) * T, (to[2] + BITE) * T];
    // Face order is the mesher's own: 0 +Y, 1 -Y, 2 +X, 3 -X, 4 +Z, 5 -Z.
    // Each face is four corners wound so the outside is what is seen,
    // and two of the box's three sizes for its texture.
    let faces: [(usize, [[f32; 3]; 4], [f32; 2]); 6] = [
        (0, [[lo[0], hi[1], hi[2]], [hi[0], hi[1], hi[2]], [hi[0], hi[1], lo[2]], [lo[0], hi[1], lo[2]]], [hi[0] - lo[0], hi[2] - lo[2]]),
        (1, [[lo[0], lo[1], lo[2]], [hi[0], lo[1], lo[2]], [hi[0], lo[1], hi[2]], [lo[0], lo[1], hi[2]]], [hi[0] - lo[0], hi[2] - lo[2]]),
        (2, [[hi[0], lo[1], hi[2]], [hi[0], lo[1], lo[2]], [hi[0], hi[1], lo[2]], [hi[0], hi[1], hi[2]]], [hi[2] - lo[2], hi[1] - lo[1]]),
        (3, [[lo[0], lo[1], lo[2]], [lo[0], lo[1], hi[2]], [lo[0], hi[1], hi[2]], [lo[0], hi[1], lo[2]]], [hi[2] - lo[2], hi[1] - lo[1]]),
        // **These two are wound the way they are for a reason, and it
        // was got wrong for as long as this model existed.** A face is
        // front-facing when its corners run counter-clockwise *seen
        // from outside* -- that is what `FrontFace::Ccw` means. These
        // two ran the other way, so the pipeline culled the face
        // pointing at the player and drew the one behind it: every box
        // of the rack was rendered inside-out. Nothing about the
        // coordinates was ever wrong, which is why every check on them
        // passed while the frame kept sprouting thin bright slivers at
        // its corners -- those were the far side of a pole, seen
        // through the near side that should have hidden it.
        (4, [[lo[0], lo[1], hi[2]], [hi[0], lo[1], hi[2]], [hi[0], hi[1], hi[2]], [lo[0], hi[1], hi[2]]], [hi[0] - lo[0], hi[1] - lo[1]]),
        (5, [[hi[0], lo[1], lo[2]], [lo[0], lo[1], lo[2]], [lo[0], hi[1], lo[2]], [hi[0], hi[1], lo[2]]], [hi[0] - lo[0], hi[1] - lo[1]]),
    ];
    // **Which world face this box face becomes once the model is
    // turned.** One quarter turn about Y sends +X to -Z, -Z to -X, -X
    // to +Z and +Z to +X; the top and the bottom stay where they are.
    // Applying it `quarters` times is the whole mapping.
    //
    // This is the fix for the blades. The geometry was rotated below
    // and the *face index* was not, so a turned rack carried a light
    // word claiming each face pointed the opposite way. The shader
    // turns that index into a normal (see `face_normal` in
    // shader.wgsl), so on a south-facing frame every surface got the
    // shade meant for the surface behind it: the uprights' inner sides
    // -- which should sit at the dark end of the lambert term -- came
    // out near twice as bright as the front they are attached to, and a
    // sliver of wood lit like that, seen edge-on at a wide field of
    // view, reads as a thin bright blade standing off the model.
    // Nothing was ever wrong with the boxes, which is why every check
    // on their coordinates passed.
    const TURN_FACE: [usize; 6] = [0, 1, 5, 4, 2, 3];
    // **And the same for the hinge**: the face's own direction turned about
    // it (`Swing::face_after`) -- for a lid, a quarter of a swing sends +Y
    // to +Z, +Z to -Y, -Y to -Z and -Z to +Y, and leaves the two ends of the
    // hinge where they are.
    //
    // **Counted to the nearest quarter, which is a choice and not a
    // rounding.** A face index is one of six directions and a lid mid-swing
    // points between two of them; the shader has nothing finer to be told
    // (`face_normal` in shader.wgsl). So the lid is lit as the shut lid
    // until it is past halfway and as a standing one after: one step in
    // brightness, in the middle of a swing that takes a third of a second,
    // on a piece that is moving -- against the alternative, which is a lid
    // standing wide open lit as though it were still lying shut, bright
    // side up, for as long as somebody is rummaging in the chest.
    // A stake's spike leans a third of a quarter, and so is lit as the
    // upright it nearly is.
    for (face, corners, _) in faces {
        if open & (1 << face) != 0 {
            continue;
        }
        let mut world_face = swing.map_or(face, |swing| swing.face_after(face));
        for _ in 0..(quarters % 4) {
            world_face = TURN_FACE[world_face];
        }
        // Lit as the face it is, so the four sides of a pole are not the
        // same brightness -- which is the whole of what makes a box read
        // as round enough. Unoccluded: nothing in a frame occludes
        // anything else in it.
        let packed = pack_light(sky, block_light, 3, world_face as u8);
        // **One texel to a sixteenth, on every face, at every size.** Each
        // corner wears the place in the picture that lies under it, read
        // the way a whole block's face reads its picture (`face_uv`) from
        // the corner's position in the cell as the model is written -- so
        // the grain turns with the model, a pole two sixteenths wide shows
        // two texels of bark, and two boxes side by side continue one
        // picture across the join instead of each starting it again.
        //
        // A box whose picture was drawn for it (`cropped` false: the skin
        // on a rack) wears its middle rather than the piece under it, so
        // what the picture was drawn around stays in view -- still cut,
        // never squeezed. See `FINE_UV_BIT` for what this replaced.
        let middle = [(lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5, (lo[2] + hi[2]) * 0.5];
        let place = |corner: [f32; 3]| {
            let uv = face_uv(face, corner);
            if cropped {
                turned_uv(uv, uv_turns[face])
            } else {
                // The middle, to the texel: a face an odd number of
                // sixteenths across cannot be centred on a picture sixteen
                // wide without starting between two texels, and a piece that
                // starts between two texels is a picture half a texel off
                // every edge of its box. So the piece starts on the texel
                // left of the exact middle.
                let from_middle = face_uv(face, middle);
                let start = |c: f32| ((0.5 - c) * 16.0).floor() / 16.0;
                [uv[0] + start(from_middle[0]), uv[1] + start(from_middle[1])]
            }
        };
        // **Moved by whole pictures to where the coordinate cannot be
        // negative.** `face_uv` reads a side's `v` as `1 - y`, which is the
        // picture's own top-down order for anything inside its cell; a model
        // bigger than its cell -- the two-by-two drying rack, thirty-two
        // sixteenths tall -- has corners at `y` 2, and `1 - 2` is -1. A fine
        // coordinate is unsigned (`with_fine_uv`), so everything below
        // nought came out as nought: the upper cell of every pole wore one
        // row of bark stretched the length of it, in streaks, and the far
        // end of the ridge the same along `1 - x`. The picture repeats
        // (`texture::BLOCK_ADDRESS_MODE`), so a whole picture's shift is the
        // same bark, continued, and the face still meets the one beside it.
        let shift = [0, 1].map(|axis| {
            let least = corners.iter().map(|&corner| place(corner)[axis]).fold(f32::INFINITY, f32::min);
            // Only where the packing would round below nought: the hair
            // every box is grown by (`BITE`) puts a corner a fraction of a
            // texel under it, which rounds to nought and was always right.
            if least * FINE_UNITS < -0.5 {
                (-least).ceil()
            } else {
                0.0
            }
        });
        let base = vertices.len() as u32;
        for corner in corners {
            // The hinge first and the yaw after, which is the order the
            // model is written in: the lid swings in the chest's own
            // north-facing frame, and then the whole chest is turned to
            // face where it was put down.
            let [cx, cy, cz] = swing.map_or(corner, |swing| swing.turn(corner));
            let (x, z) = turn(cx, cz);
            let uv = place(corner);
            let uv = [uv[0] + shift[0], uv[1] + shift[1]];
            vertices.push(
                Vertex::tinted([at[0] + x, at[1] + cy, at[2] + z], [0.0, 0.0], layers[face], packed, tint)
                    .with_fine_uv(uv),
            );
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

/// Which face's picture a cross-shaped plant is drawn with.
///
/// **The top picture, except the lower half of a tall plant and its shoot,
/// which wear the side.** Every cross was drawn from face 0, and a row that
/// names one picture puts it on every face, so nothing changes for them. A
/// tall plant's row names two -- `top` for its upper half, `side` for its
/// stalk (`blocks.toml`) -- which is how one row draws two cells without a
/// second id (`types::PLANT_TOP`).
pub(crate) fn cross_face(id: BlockId) -> usize {
    use primitive_shared::types::{is_plant_top, is_tall_plant};
    if is_tall_plant(id) && !is_plant_top(id) {
        2
    } else {
        0
    }
}

/// `cross_face`, for a season: **a flower out of its season wears its side
/// picture**, which is its leaves (`blocks.toml`, and `types::is_in_bloom`).
/// With no season -- a snapshot nobody told -- every flower is in flower.
pub(crate) fn cross_face_in(id: BlockId, season: Option<primitive_shared::season::Season>) -> usize {
    match season {
        Some(season) if primitive_shared::types::is_flower(id) && !primitive_shared::types::is_in_bloom(id, season) => 2,
        _ => cross_face(id),
    }
}

/// **A plant drawn in its own shape** (`plant_model`), if it has one: the
/// pictures it is painted with and what hangs over and under a bine. `false`
/// for a plant drawn as a cross, which is then drawn by `cross_block` as it
/// always was.
#[allow(clippy::too_many_arguments)]
fn shaped_plant(
    cache: &Neighbourhood,
    cell: usize,
    at_world: [i32; 3],
    at: [f32; 3],
    id: BlockId,
    textures: &crate::engine::texture::FaceLayers,
    tint: u32,
    year: crate::engine::year::Pick,
    vertices: &mut Vec<Vertex>,
    sprites: &mut Vec<u32>,
) -> bool {
    use crate::engine::plant_model::{emit, shape, Art, Hanging};
    use crate::engine::texture::{FACE_BOTTOM, FACE_EAST, FACE_TOP};
    use primitive_shared::plant_form::{form, Form};
    use primitive_shared::types::{block_kind, is_plant_top, BLOCK_HOP};
    let form = form(id);
    if form == Form::Cross {
        return false;
    }
    let y = at_world[1];
    let mut hanging = Hanging::default();
    if block_kind(id) == BLOCK_HOP {
        hanging.continues_below = block_kind(cache.block_near(cell, y, 0, -1, 0)) == BLOCK_HOP;
        hanging.cells_above = (1..=4).take_while(|&up| block_kind(cache.block_near(cell, y, 0, up, 0)) == BLOCK_HOP).count() as u8;
    }
    let Some(drawn) = shape(at_world, id, form, hanging) else {
        return false;
    };
    // The frond of a bracken is its upper half's own picture; every other
    // shape wears its row's side.
    let shape_face = if is_plant_top(id) && matches!(form, Form::Fern(_)) { FACE_TOP } else { FACE_EAST };
    let art = Art {
        shape: textures.in_year(textures.layer_for_face(id, shape_face), year, false),
        tip: textures.in_year(textures.layer_for_face(id, FACE_BOTTOM), year, false),
        tint,
    };
    let light = cache.light_near(cell, y, 0, 0, 0);
    // A bine is held from above, the whole of it from the bough it hangs off:
    // its reach is counted from there, so the strands of one bine swing as
    // one rope (`Root::Top`).
    // Everything else is held at its foot, as its cross was: a fern's fronds
    // bend from the crown, a bracken's from a block below its own floor, so
    // its top and the stalk under it are one stalk in a wind
    // (`Root::reach`). It used to be the bine alone, and the fern stood
    // still over a meadow that moved.
    let sway = if form == Form::Vine {
        Some(Root::Top { height: 1.0 + f32::from(hanging.cells_above) })
    } else {
        rooted_at(id)
    };
    #[cfg(test)]
    let sway = if FERNS_STIFF.with(std::cell::Cell::get) && form != Form::Vine { None } else { sway };
    emit(&drawn, at, &art, light, sway, vertices, sprites);
    true
}

/// **The picture of a crown's planes this cell wears**, if the crown is
/// planes on the year's day: its tree's turn (`YearColumns::pick`) taken
/// through `FaceLayers::crown_planes`. Asked of a cell and of the cell beside
/// it, by the same function, so the two can never disagree about which of
/// them is a cube.
#[allow(clippy::too_many_arguments)]
#[inline]
fn planed_crown(
    year_columns: &mut YearColumns,
    cache: &Neighbourhood,
    world: &primitive_shared::worldgen::WorldGen,
    origin: (i32, i32),
    textures: &FaceLayers,
    id: BlockId,
    x: i32,
    z: i32,
) -> Option<u32> {
    let summer = textures.layer_for_face(id, 0);
    if !textures.turns(summer) {
        return None;
    }
    let pick = year_columns.pick(cache, world, origin, x, z);
    textures.crown_planes(summer, pick)
}

/// **A crown cell in its bare months: two crossed planes of twigs**
/// (`year::planes_of`), corner to corner on the cell's diagonals as a plant
/// stands (`cross_block`), into the leaf range after the cubes (`twig_from`).
///
/// **Corner to corner and not turned by a hash**, so that the planes of two
/// cells along a diagonal are one plane, and a limb the picture runs off its
/// edge carries on in the next cell's (`tools/textures/draw_seasons.py` wraps them):
/// through a crown the twigs are two sheets of branches crossing, not one
/// sprig to a cell. What a hash turns instead is the picture, mirrored in
/// every other cell, so the sheets do not repeat one drawing down their
/// length.
///
/// **Lit by the cell's own light**, as a plant is, from above
/// (`pack_light`'s upward face): a plane has no side that looks at the sun
/// more than the other, and the light inside a crown is what the light
/// engine says is left there, so the planes deep in a crown are as dim as the
/// cube faces between its leaves were. **It shivers with the canopy**, the
/// same reach every crown corner is given (`shiver`), so a bare tree moves
/// in a wind with the full one beside it. Its collision, its breaking, the
/// light through it and its shadow are the leaf block's, which did not
/// change: the planes are cut out by their own alpha in the shadow picture
/// as the cube's twigs were (`fs_shadow_cutout`).
///
/// Two quads where a cube near the player drew up to six (its faces between
/// its own leaves are kept to `lod::CROWN_INSIDES_CHUNKS`), and two where a
/// far shell drew its outside.
fn bare_crown(
    cell: [i32; 3],
    at: [f32; 3],
    layer: u32,
    light: u8,
    tint: u32,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    let (sky, block_light) = (light & 0x0F, (light >> 4) & 0x0F);
    let packed = pack_light(sky, block_light, 3, 0);
    let mirrored = cell_hash(cell[0], cell[1], cell[2]) & 1 != 0;
    const PLANES: [[[f32; 3]; 4]; 2] = [
        [[0.0, 0.0, 0.0], [1.0, 0.0, 1.0], [1.0, 1.0, 1.0], [0.0, 1.0, 0.0]],
        [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 1.0], [1.0, 1.0, 0.0]],
    ];
    let shiver = crate::engine::sway::reach_bits(crate::engine::sway::LEAF_REACH);
    for plane in PLANES {
        let base = vertices.len() as u32;
        for (corner, uv) in plane.into_iter().zip([[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]]) {
            let uv = if mirrored { [1.0 - uv[0], uv[1]] } else { uv };
            let position = [at[0] + corner[0], at[1] + corner[1], at[2] + corner[2]];
            vertices.push(Vertex::tinted(position, uv, layer, packed, tint).swaying(shiver));
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

#[allow(clippy::too_many_arguments)]
fn cross_block(

    cell: [i32; 3],
    at: [f32; 3],
    block: BlockId,
    layer: u32,
    light: u8,
    tint: u32,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    let (sky, block_light) = (light & 0x0F, (light >> 4) & 0x0F);
    // Face 0 (up) for the light direction: a plant has no normal worth
    // the name, and shading it as an upward face keeps it the same
    // brightness from every side, which is what a billboard wants.
    let packed = pack_light(sky, block_light, 3, 0);

    // The corners come from `cross_planes`, which the mining overlay
    // reads too -- see there for why they are not worked out here.
    let rooted = rooted_at(block);
    for plane in cross_planes(cell, at, block) {
        let base = vertices.len() as u32;
        for (corner, uv) in plane.into_iter().zip([[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]])
        {
            let reach = rooted.map_or(0, |root| crate::engine::sway::reach_bits(root.reach(corner[1] - at[1])));
            vertices.push(Vertex::tinted(corner, uv, layer, packed, tint).swaying(reach).anchored([at[0], at[2]]));
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

/// Where a cross-shaped thing is held, for the wind (`engine::sway`): by
/// its foot, by its top, or not at all.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Root {
    /// A plant on the ground. `upper` is the second cell of a tall plant,
    /// whose root is a whole block below its own floor.
    Foot { upper: bool, tall: bool },
    /// Moss hanging from a bough: the free end is the bottom.
    Top { height: f32 },
}

impl Root {
    /// How far a corner `y` above its own cell's floor is from where the
    /// thing is held, in the units `sway::reach_bits` takes.
    ///
    /// **A tall plant bends over its whole two blocks**, not twice over
    /// one: its lower half's top and its upper half's foot are one point
    /// of one stalk and must be given one reach, or the stalk would kink at
    /// the seam in a wind. Halving both cells' heights over the root does
    /// that and keeps the top at a block's reach, which is the cap.
    pub(crate) fn reach(self, y: f32) -> f32 {
        match self {
            Root::Foot { upper, tall } => {
                let above = y + if upper { 1.0 } else { 0.0 };
                if tall {
                    above * 0.5
                } else {
                    above
                }
            }
            Root::Top { height } => (height - y).max(0.0),
        }
    }
}

/// Whether the wind moves this cross, and from which end. `None` for what
/// is not a plant -- a stake, a lattice, a fire -- for what stands in water
/// (kelp is moved by a current, not a wind, and that is not drawn), and for
/// a fungus, which is rooted in wood and stands stiff.
pub(crate) fn rooted_at(block: BlockId) -> Option<Root> {
    use primitive_shared::blocks::{definition, Work};
    use primitive_shared::types::{
        block_kind, is_plant_top, is_tall_plant, stands_in_water, BLOCK_BRACKET_FUNGUS, BLOCK_HANGING_MOSS,
        BLOCK_MUSHROOM, BLOCK_TOADSTOOL,
    };
    if definition(block).work != Work::Plant || stands_in_water(block) {
        return None;
    }
    match block_kind(block) {
        BLOCK_MUSHROOM | BLOCK_TOADSTOOL | BLOCK_BRACKET_FUNGUS => None,
        BLOCK_HANGING_MOSS => Some(Root::Top { height: 1.0 }),
        _ => Some(Root::Foot { upper: is_plant_top(block), tall: is_tall_plant(block) }),
    }
}

#[allow(clippy::too_many_arguments)]
fn flat_block(
    cell: [i32; 3],
    at: [f32; 3],
    block: BlockId,
    layer: u32,
    relief: Option<&crate::engine::relief::Relief>,
    detail: crate::engine::lod::StoneDetail,
    light: u8,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    // **A stone stands up from the ground; a coating lies on it.** Which
    // blocks have a thickness, and why ash, snow and a lily pad do not, is
    // `relief::has_relief`; the shape is the picture's own, see `relief`.
    // The quad below is what is left for those three -- and for a table
    // with no shapes in it, which is how a before-and-after is taken from
    // one binary (`FaceLayers::without_reliefs`).
    if let Some(relief) = relief {
        let inset = primitive_shared::types::flat_inset(block);
        relief.append(cell, at, inset, layer, light, detail, vertices, indices);
        return;
    }
    let (sky, block_light) = (light & 0x0F, (light >> 4) & 0x0F);
    // Face 0 (up), which is the way it faces and the light it should
    // catch.
    let packed = pack_light(sky, block_light, 3, 0);

    // A quarter turn per step, as a rotation of which corner gets which
    // texture coordinate.
    let turn = (cell_hash(cell[0], cell[1], cell[2]) & 3) as usize;
    const UVS: [[f32; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];

    // A coating that lets the floor under it be drawn lies flush on it and
    // is told apart from it by depth alone: see `DECAL_TINT`.
    let tint = if primitive_shared::types::is_covering_flat(block) && !primitive_shared::types::hides_the_floor(block) {
        DECAL_TINT
    } else {
        0
    };
    let base = vertices.len() as u32;
    // The corners come from `flat_quad`, shared with the mining overlay.
    for (corner, position) in flat_quad(at, block).into_iter().enumerate() {
        vertices.push(Vertex::tinted(position, UVS[(corner + turn) % 4], layer, packed, tint));
    }
    indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

/// How many levels of light a leaf gives up to the canopy around it.
///
/// Two of fifteen: about a seventh, which is the difference between a
/// wood you look *into* and a green wall.
const CANOPY_SHADE: u8 = 2;

/// A leaf's light, with the shade of the canopy it is part of taken off.
///
/// **Why leaves need this and nothing else does.** Every other face gets
/// smooth lighting: the light at each corner is averaged over the cells
/// that touch it, so a surface picks up the shadow of whatever stands
/// near it. Leaves opted out of that for speed -- a canopy is the
/// densest geometry in the world and eighteen samples a face is a great
/// deal to spend on a surface made of holes -- and take the light of the
/// single cell in front of them instead.
///
/// That is cheap and it is also *too bright*, in the one place it is
/// used. The cell in front of a leaf on the outside of a tree is open
/// sky, so it reads the full fifteen; a real canopy is a stack of
/// leaves each shading the ones under it, and the flat version has no
/// way to know. So a forest came out the colour of a lawn, and from a
/// distance a wood was a bright green mass with no depth in it at all.
///
/// A flat discount is the honest fix for a flat approximation: it costs
/// the one subtraction the fast path was built to afford, and it gives
/// back exactly what that path threw away. Both channels, because a
/// torch under a tree lights the underside of the canopy no differently
/// than the sun lights the top of it.
#[inline]
fn shaded_canopy(light: u8) -> u8 {
    let sky = (light & 0x0F).saturating_sub(CANOPY_SHADE);
    let block = ((light >> 4) & 0x0F).saturating_sub(CANOPY_SHADE);
    sky | (block << 4)
}

/// The quarter turn that keeps a texture's "up" pointing along a lying
/// block's own top, per world face.
///
/// `FaceLayers::layer_for_face` rotates *which image* each world face of
/// a turned block shows; this is the matching rotation of how that image
/// lies on the face. Without it the side of a fallen log wore the right
/// bark with the grain running across the trunk -- the layer had been
/// turned and the coordinates had not.
///
/// The values are the rotations written out, one per face, exactly like
/// `local_face`'s tables and checked the same way: the test below
/// reconstructs each face's world-space "up" from the UVs this produces
/// and demands it point along the block's axis, with no mirroring. The
/// faces that show the block's own ends (the cut rings of a log) get no
/// turn -- an end has no grain direction for one to preserve.
#[inline]
fn axis_uv_turn(axis: primitive_shared::types::Axis, face_index: usize) -> u32 {
    use primitive_shared::types::Axis;
    match axis {
        Axis::Y => 0,
        Axis::X => match face_index {
            0 | 1 | 4 => 1,
            5 => 3,
            _ => 0, // the ends
        },
        Axis::Z => match face_index {
            0 => 2,
            2 => 3,
            3 => 1,
            _ => 0, // face 1 already reads along +Z; 4 and 5 are the ends
        },
    }
}

pub(crate) fn cell_hash(x: i32, y: i32, z: i32) -> u32 {
    let mut h = (x as u32)
        .wrapping_mul(0x9E37_79B1)
        ^ (y as u32).wrapping_mul(0x85EB_CA6B)
        ^ (z as u32).wrapping_mul(0xC2B2_AE35);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2545_F491);
    h ^ (h >> 13)
}

#[inline]
fn other_axes(normal_axis: usize) -> (usize, usize) {
    match normal_axis {
        0 => (1, 2),
        1 => (0, 2),
        _ => (0, 1),
    }
}

#[cfg(test)]
#[path = "mesh_tests.rs"]
mod tests;

/// The reported bug, at the level of a finished mesh rather than a
/// culling rule: a lake at the edge of the loaded world used to grow a
/// skin of water faces along the seam.
#[cfg(test)]
#[path = "mesh_frontier_tests.rs"]
mod frontier_tests;

#[cfg(test)]
#[path = "mesh_uv_and_light_tests.rs"]
mod uv_and_light_tests;

#[cfg(test)]
#[path = "mesh_turned_texture_tests.rs"]
mod turned_texture_tests;

#[cfg(test)]
#[path = "mesh_transparency_tests.rs"]
mod transparency_tests;

#[cfg(test)]
#[path = "mesh_part_block_tests.rs"]
mod part_block_tests;

#[cfg(test)]
#[path = "mesh_felled_log_tests.rs"]
mod felled_log_tests;

#[cfg(test)]
#[path = "mesh_liquid_surface_tests.rs"]
mod liquid_surface_tests;

#[cfg(test)]
#[path = "mesh_furnace_tests.rs"]
mod furnace_tests;

#[cfg(test)]
#[path = "mesh_stone_tests.rs"]
mod stone_tests;

/// A wall-clock measurement of the two things the client does most.
///
/// An ignored test rather than a `#[bench]` (nightly) or a criterion
/// dependency (a whole crate to measure code that already has a
/// millisecond budget in the frame loop). Run it explicitly:
///
/// ```text
/// cargo test --release -p primitive_client --lib \
///     -- --ignored --nocapture bench
/// ```
///
/// Release matters: a debug build is ten to twenty times slower here and
/// the ratios between the stages shift, so debug numbers say nothing
/// about what a player experiences.
#[cfg(test)]
#[path = "mesh_bench_tests.rs"]
mod bench;

#[cfg(test)]
mod perf_probe {
    use super::*;
    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::types::ChunkPos;
    use primitive_shared::worldgen::WorldGen;

    #[test]
    #[ignore]
    fn measure_real_terrain() {
        // Several patches, far apart, because one patch is one kind of
        // country: a sample taken in an ocean says terrain is free, and
        // one taken in a mountain range says it is ruinous.
        const PATCHES: [(i32, i32); 4] = [(0, 0), (40, -25), (-60, 70), (120, 120)];
        let seed: u32 = std::env::var("PRIMITIVE_TERRAIN_SEED")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(1337);
        let gen = WorldGen::new(seed);
        let r = 3;

        let (mut gen_ms, mut light_ms, mut mesh_ms) = (0.0f32, 0.0f32, 0.0f32);
        let (mut verts, mut tris, mut n, mut worst) = (0usize, 0usize, 0usize, 0usize);
        let layers = crate::engine::texture::FaceLayers::empty_for_test();
        let mut cache = Neighbourhood::default();
        let mut out = MeshBuffers::default();

        for (ox, oz) in PATCHES {
            let mut chunks = ChunkManager::new(8);
            let t0 = std::time::Instant::now();
            for cx in -r..=r {
                for cz in -r..=r {
                    chunks.insert(gen.generate_chunk(ChunkPos::new(ox + cx, oz + cz)));
                }
            }
            gen_ms += t0.elapsed().as_secs_f32() * 1000.0;

            let mut light = LightMap::new();
            let t1 = std::time::Instant::now();
            for cx in -r..=r {
                for cz in -r..=r {
                    light.load_chunk(&chunks, ChunkPos::new(ox + cx, oz + cz));
                }
            }
            light_ms += t1.elapsed().as_secs_f32() * 1000.0;

            let t2 = std::time::Instant::now();
            for cx in -(r - 1)..=(r - 1) {
                for cz in -(r - 1)..=(r - 1) {
                    let pos = ChunkPos::new(ox + cx, oz + cz);
                    cache.fill(pos, &chunks, &light);
                    build_mesh(pos, &cache, &layers, &primitive_shared::worldgen::WorldGen::new(0), &mut out);
                    verts += out.vertices.len();
                    tris += out.indices.len() / 3;
                    worst = worst.max(out.vertices.len());
                    n += 1;
                }
            }
            mesh_ms += t2.elapsed().as_secs_f32() * 1000.0;
        }

        let chunks_generated = PATCHES.len() * ((2 * r + 1) * (2 * r + 1)) as usize;
        println!(
            "seed {seed}: gen {:.2} ms/chunk | light {:.2} ms/chunk | mesh {:.2} ms/chunk |              {} verts/chunk (worst {worst}) | {} tris/chunk",
            gen_ms / chunks_generated as f32,
            light_ms / chunks_generated as f32,
            mesh_ms / n as f32,
            verts / n,
            tris / n
        );
    }
}

/// Where a column's triangles sit in height, against the ground over it.
///
/// The instrument that decided whether this column is worth cutting into
/// sixteen-block sections for drawing (`renderer`'s section cull): it
/// meshes real terrain the way the game does and tallies, per sixteen-block
/// band, how many solid triangles lie wholly below the lowest surface of
/// the chunk and its eight neighbours -- cave walls a player standing on
/// the ground cannot see except down a cave mouth. Run in release:
/// `cargo test --release -p primitive_client --lib section_probe -- --ignored --nocapture`.
#[cfg(test)]
mod section_probe {
    use super::*;
    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::types::{ChunkPos, CHUNK_SIZE_X, CHUNK_SIZE_Z};
    use primitive_shared::worldgen::{Preset, Scale, WorldGen, Zone};

    #[test]
    #[ignore]
    fn how_much_of_a_column_lies_under_its_ground() {
        let worlds = [
            ("night", WorldGen::with_scale(4242, Preset::Normal, Zone::Temperate, Scale::Regional)),
            ("1337", WorldGen::new(1337)),
        ];
        let r = 4;
        let layers = crate::engine::texture::FaceLayers::empty_for_test();
        let mut cache = Neighbourhood::default();
        let mut out = MeshBuffers::default();
        for (name, gen) in worlds {
            let (sx, sz) = gen.spawn_column();
            let (ox, oz) = (sx.div_euclid(16), sz.div_euclid(16));
            let mut chunks = ChunkManager::new(8);
            for cx in -r..=r {
                for cz in -r..=r {
                    chunks.insert(gen.generate_chunk(ChunkPos::new(ox + cx, oz + cz)));
                }
            }
            let mut light = LightMap::new();
            for cx in -r..=r {
                for cz in -r..=r {
                    light.load_chunk(&chunks, ChunkPos::new(ox + cx, oz + cz));
                }
            }
            let (mut total, mut buried, mut mesh_ms, mut n) = (0usize, 0usize, 0.0f32, 0usize);
            let mut bands = [0usize; 24];
            for cx in -(r - 1)..=(r - 1) {
                for cz in -(r - 1)..=(r - 1) {
                    let pos = ChunkPos::new(ox + cx, oz + cz);
                    // The lowest ground over this chunk and its eight
                    // neighbours: below it, nothing is open to the sky.
                    let mut floor = i32::MAX;
                    for dx in -1..=1 {
                        for dz in -1..=1 {
                            let c = chunks.get(ChunkPos::new(pos.x + dx, pos.z + dz)).unwrap();
                            for x in 0..CHUNK_SIZE_X {
                                for z in 0..CHUNK_SIZE_Z {
                                    floor = floor.min(c.height_at(x, z));
                                }
                            }
                        }
                    }
                    let t = std::time::Instant::now();
                    cache.fill(pos, &chunks, &light);
                    build_mesh(pos, &cache, &layers, &gen, &mut out);
                    mesh_ms += t.elapsed().as_secs_f32() * 1000.0;
                    n += 1;
                    let solid = out.solid_index_count as usize;
                    for tri in out.indices[..solid].chunks_exact(3) {
                        let top = tri
                            .iter()
                            .map(|&i| out.vertices[i as usize].position[1])
                            .fold(f32::MIN, f32::max);
                        total += 1;
                        bands[((top - 0.01).max(0.0) as usize / 16).min(23)] += 1;
                        if top < floor as f32 - 1.0 {
                            buried += 1;
                        }
                    }
                }
            }
            println!(
                "{name}: {n} chunks, mesh {:.2} ms/chunk, {} solid tris/chunk, {:.1}% wholly under the lowest ground near them",
                mesh_ms / n as f32,
                total / n,
                buried as f32 * 100.0 / total.max(1) as f32
            );
            println!("  by band (tris/chunk): {:?}", bands.map(|b| b / n));
        }
    }
}

/// Loose material, now that it fills its cell like everything else.
///
/// What is left of the old layer suite is the half that was never about
/// depth: a block of sand has to mesh exactly like a block of stone,
/// and two of them side by side have to share their wall. The tests
/// that measured surfaces at eighths of a block went with the feature.
#[cfg(test)]
#[path = "mesh_loose_material_tests.rs"]
mod loose_material_tests;

/// The plants: how much geometry a tuft of grass costs, and what colour
/// it comes out.
#[cfg(test)]
#[path = "mesh_plant_tests.rs"]
mod plant_tests;

/// A hollow log wears a lying log's bark and ends, texel for texel.
#[cfg(test)]
#[path = "mesh_hollow_tests.rs"]
mod hollow_tests;

/// Leaves and sprites are both alpha cutouts and are still kept apart.
#[cfg(test)]
#[path = "mesh_cutout_split_tests.rs"]
mod cutout_split_tests;

/// **How much greedy meshing would actually buy, on this mesher.**
///
/// The received wisdom is that merging coplanar faces removes half the
/// geometry, and on a mesher whose faces carry a position and a texture
/// and nothing else it does. These faces carry per-corner ambient
/// occlusion, per-corner sky light and per-corner block light, and two
/// faces can only become one rectangle if a single set of corner values
/// describes both -- which near an edge, an overhang, a tree or a cave
/// mouth they do not.
///
/// So the number is worth having before the vertex format, the shader
/// and `build_mesh` are rewritten around it. This counts what a merge
/// would find on real generated terrain: how many faces are even the
/// right *shape* (a layer of snow is not a unit square), how many of
/// those are lit uniformly enough for one rectangle to describe them,
/// and what the merge then does with what is left.
///
/// ```text
/// cargo test --release -p primitive_client --lib \
///     -- --ignored --nocapture greedy
/// ```
#[cfg(test)]
#[path = "mesh_greedy_potential_tests.rs"]
mod greedy_potential;

/// What the padded neighbourhood is allowed to contain, now that filling
/// it stops at the skyline.
#[cfg(test)]
#[path = "mesh_filling_tests.rs"]
mod filling_tests;

/// The section cull checked by line of sight over real terrain. See
/// `engine::sections`.
#[cfg(test)]
#[path = "mesh_sections_tests.rs"]
mod sections_tests;

/// What merging coplanar faces is allowed to change, and what it is not.
#[cfg(test)]
#[path = "mesh_merging_tests.rs"]
mod merging_tests;


/// Leaves in water, ice against everything, and a model bigger than its
/// cell -- each held to the mechanism a photograph found, not to the
/// photograph. `water_repro::what_leaves_and_ice_look_like` and
/// `rack_repro::what_a_whole_rack_looks_like` are the pictures.
#[cfg(test)]
#[path = "mesh_leaf_ice_rack_tests.rs"]
mod leaf_ice_rack_tests;


/// **What a face's two triangles are allowed to disagree about**, which is
/// the question a report of diagonal wedges asks.
///
/// The report was "что с тенями": big stone faces in a quarry cut corner to
/// corner by a hard line, one half of the face a sixth brighter than the
/// other, and a saw of little triangles down the column of faces beside it.
/// A quad is two triangles meeting along a diagonal, so "the diagonal did
/// it" is the first thing anyone says -- and there are exactly two ways a
/// diagonal *can* show, and both are ruled out here rather than argued
/// about:
///
/// * **A flat interpolant taken from the provoking vertex.** `lambert`, the
///   texture layer, the tint and the two flags are `@interpolate(flat)` in
///   `shader.wgsl`, and a triangle takes them from its own first vertex.
///   Two triangles of one quad have different first vertices
///   (`triangulate_edged_rect` emits `(a, b, d)` and `(b, c, d)`), so if
///   ever a face's corners disagreed about any of them, its two halves
///   would come out painted differently with a razor edge between. They
///   never do, and `every_triangle_of_a_terrain_face_carries_one_flat_word`
///   is what says so.
/// * **A merged rectangle's corner light stretched over its whole length.**
///   The greedy merge only ever joins cells whose four corners agree
///   *exactly* -- the `uniform` test in `build_mesh` -- so a rectangle
///   thirty-one cells long carries one sky, one block level and one
///   occlusion at every one of its corners, and nothing is interpolated
///   across it at all.
///   `a_face_merged_across_cells_carries_one_light_at_every_corner` holds
///   that, because the day somebody relaxes `uniform` to merge "nearly
///   equal" faces is the day a corner's shadow really is smeared over
///   several metres.
///
/// Everything else a terrain fragment reads is either a smooth interpolant
/// -- continuous across the diagonal by construction, two triangles agreeing
/// along the edge they share -- or a screen derivative of `uv`, and `uv` is
/// an affine function of the world position on a planar face, which
/// perspective-correct interpolation reproduces exactly and identically in
/// both triangles. So a *hard* line down a face's diagonal cannot come from
/// the shading at all; it is a shadow's edge, or two surfaces meeting.
#[cfg(test)]
#[path = "mesh_one_face_one_word_tests.rs"]
mod one_face_one_word;

/// **A whole block as one cube, in its own cell's space** (0 to 1 across,
/// standing on its floor at 0), with the pictures the world draws it in:
/// each face's layer (`layer_for_face`, which knows a lying log's ends from
/// its bark) and the quarter turn a lying block puts on its bark
/// (`axis_uv_turn`). `tint` is the foliage or surface tint the world would
/// give it there (`tint_in_the_world`).
///
/// For a felled tree's pieces as they fall (`logic::tree_fall`): the last
/// frame of a log is this cube at its cell, and the cell the mesher draws a
/// moment later is the same faces with the same pictures turned the same
/// way, so the handover shows nothing -- the hash turn of a block whose faces
/// turn (`types::texture_turns`) included, read off `cell` as the mesher
/// reads it.
pub(crate) fn block_cube_model(
    block: BlockId,
    cell: (i32, i32, i32),
    textures: &FaceLayers,
    tint: u32,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    let axis = primitive_shared::types::block_axis(block);
    for (face_index, face) in faces().iter().enumerate() {
        let layer = textures.layer_for_face(block, face_index);
        let hashed = if primitive_shared::types::texture_turns(block, face_index) {
            cell_hash(cell.0, cell.1, cell.2) >> (face_index as u32 * 2)
        } else {
            0
        };
        let turn = hashed + axis_uv_turn(axis, face_index);
        let base = vertices.len() as u32;
        for corner in face.corners.iter() {
            vertices.push(Vertex::tinted(
                *corner,
                turned_uv(face_uv(face_index, *corner), turn),
                layer,
                pack_light(15, 0, 3, face_index as u8),
                tint,
            ));
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

/// The tint the mesher gives `block` at `cell`: the climate's for foliage,
/// a surface's for soot and moss, nought for the rest. The mesher's own rule
/// in `build_mesh`, said once more for a block drawn outside a chunk.
pub(crate) fn tint_in_the_world(world: &primitive_shared::worldgen::WorldGen, block: BlockId, cell: (i32, i32, i32)) -> u32 {
    if primitive_shared::types::is_foliage(block) {
        let (temperature, humidity) = world.climate_column(cell.0, cell.2);
        pack_tint(cooled_by_altitude(temperature, cell.1, world.lapse_stretch()), humidity)
    } else {
        surface_tint(block).unwrap_or(0)
    }
}

#[cfg(test)]
#[path = "mesh_snow_drift_tests.rs"]
mod snow_drift_tests;
