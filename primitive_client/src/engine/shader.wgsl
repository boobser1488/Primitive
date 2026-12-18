// Chunk terrain shader.
//
// Lighting model, per fragment:
//   sky   = baked skylight level (0..1) x current daylight strength
//   block = baked block-light level (0..1), unaffected by time of day
//   light = max(sky x lambert, block) + ambient
//
// Keeping the two channels separate is what makes the day/night cycle
// free: the mesh never changes, only `globals.sun.w` does. Taking the max
// (rather than adding) is the standard voxel approximation -- a torch in
// daylight shouldn't blow the surface out to white.
//
// Fog is applied last, toward the sky colour, so the render-distance
// boundary dissolves into the horizon instead of showing as a hard edge.
//
// Transparency comes in two kinds, and they are not interchangeable:
//
//   * **Cutout** -- leaves. Their texture is fully opaque or fully
//     absent per texel, so the empty texels are simply discarded. This
//     runs in the opaque pass and keeps writing depth, which is what
//     lets a tree be drawn in any order.
//   * **Blended** -- water. Flagged per vertex by the mesher, drawn in
//     a second pass with depth writes off. Without the flag the water
//     texture's own alpha (which is 1.0 everywhere) would make lakes
//     look like poured concrete.

struct Globals {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    // xyz: direction the sunlight travels; w: daylight strength 0..1
    sun: vec4<f32>,
    fog_color: vec4<f32>,
    // x: fog start, y: fog end, z: ambient, w: viewport aspect
    fog_params: vec4<f32>,
    // x: block-light boost, y: AO strength, z: underwater flag, w: fog on/off
    extra: vec4<f32>,
    // x: texture resolution in texels, y..w spare
    texture_params: vec4<f32>,
    // The four fields between here and the one this shader wants are
    // declared and unread. A uniform block is an *offset table*: leaving
    // one out does not skip it, it shifts everything after it. See the
    // `every_shader_reads_the_same_globals` test.
    inv_view_proj: mat4x4<f32>,
    sky_params: vec4<f32>,
    render_origin: vec4<f32>,
    hand_view_proj: mat4x4<f32>,
    // x: the first layer of the animated run, y: how many frames,
    // z: frames per second, w: spare. See `animated`.
    anim: vec4<f32>,
    // The colour of the direct light, and of the sky that fills its
    // shadows. Both at luminance one, so they carry hue and nothing
    // else -- see `shade`.
    sun_color: vec4<f32>,
    fill_color: vec4<f32>,
    // The sun's shadow map, read only by the `_shadowed` entry points
    // at the end of this file. Appended, for the reason `anim` gives.
    // See `engine::shadow`.
    shadow_view_proj: mat4x4<f32>,
    // x: how much of the direct light a shadow takes, y..z: the fade
    // toward the map's edge in blocks, w: tap spacing in map uv
    shadow_params: vec4<f32>,
    // x: normal offset in blocks, y: depth bias in map depth, z: the leaf
    // push in map depth, w: 1 for hard shadows and 0 for soft (`shadow::Mode`)
    shadow_bias: vec4<f32>,
    // The sunset toward the sun -- xyz its colour, w how strongly it
    // replaces the fog colour -- and the halo round the sun, xyz already
    // scaled by its strength. Zero at the Simple step. See `glow_over`.
    // Appended, for the reason `anim` gives.
    horizon_glow: vec4<f32>,
    sun_haze: vec4<f32>,
    // xz: the sun's compass bearing, flat and unit length, worked out once
    // a frame so no pixel has to. See `glow_lobe`.
    glow_dir: vec4<f32>,
    // The moon: xyz the direction its light travels, w how much the night's
    // floor under open sky is scaled by, less one (nought by day). See
    // `Sky::moon_uniform`. Appended, for the reason `anim` gives.
    moon: vec4<f32>,
    // x: how much of the weather's rain has reached the ground, 0..1 --
    // what `WET_DARKEN` below is scaled by. Appended, for the reason `anim`
    // gives; the other shaders that declare this block declare a prefix of
    // it and are untouched by a field on the end.
    // y: the curve of a planet's horizon, blocks of drop per square block
    // of distance from the eye -- see `curved`. z: the level the shadow
    // casters cut a leaf's holes from, per picture -- see `caster_alpha`.
    weather: vec4<f32>,
    // **The wind in the grass** (`engine::sway::Breeze::uniform`): xy the
    // way the wind blows (x, z), z how hard with the player's step already
    // in it, w how far from the eye the turf's blades have sunk into the
    // ground (`meadow::Density::fade_line`). Then the gust's and the two
    // flutters' phases at the render origin. Appended, for the reason `anim`
    // gives.
    breeze: vec4<f32>,
    breeze_phase: vec4<f32>,
};

// **Which lighting step this module was compiled for**: 0 Simple, 1
// Balanced, 2 High. Rewritten by `engine::lighting::Quality::specialise`
// before the source is compiled, so every `if (LIGHTING >= 1u)` below is a
// branch on a constant the compiler removes, and the Simple step is this
// file with some dead code in it. The line is matched exactly -- see
// `every_shader_carries_the_lighting_switch_exactly_once` before touching
// it.
const LIGHTING: u32 = 0u;

// **Whether the Vivid step's touches are compiled in** -- the light of
// the hour drawn harder, HIGH's step (`engine::lighting::Quality::Vivid`).
// Vivid is `LIGHTING` 1, Balanced, with this on top: rewritten by the same
// `specialise`, matched as exactly, and false in every other step, so
// ULTRA, MEDIUM and the rest compile the text they compiled before.
// See `only_the_vivid_step_compiles_the_vivid_touches_and_only_the_terrain_carries_them`.
const VIVID: bool = false;

// **How much sharper Vivid cuts a face's share of the sun.** Half-Lambert
// gives a wall the sun strikes at a slant nearly the light a top gets, and
// the cube reads as a soft lump; two and a half times the cosine, clamped,
// puts every face the sun faces at all at or near full and leaves the
// turned-away ones on the floor -- the lit/unlit split a block is read by.
// 2.5 is the figure the idea came with (Miniature); see the pictures in
// `what_the_lighting_looks_like` for what it does here.
const VIVID_SHARPEN: f32 = 2.5;

// **A tuft's share of the sun under Vivid**: one number for every face.
// A tuft, a stalk or the turf's own blades is a set of crossed planes
// standing for a mass of thin things lit from all round; sharpened like a
// wall, half a tuft would go dark and half lit along the planes' own
// diagonal -- a pattern of the mesh, not of light. 0.84 is the share a face
// turned half-way to the sun gets (`half_lambert` at a cosine of 0.75).
//
// **Only what is rooted in the ground (`ROOTED_UV_BIT`), not everything
// that wears the climate's tint.** It was every tinted face at first, and
// the first pictures (`what_high_looks_like`, forest at noon and sunset)
// showed what that does: a crown is a stack of cubes, and lit flat it lost
// its lit and shaded sides and read as a green smear; against the sun the
// crowns facing the eye glowed as if the sun were behind the camera; and
// the top of every turf, tinted too, stood a sixth under the sun it faces.
// A cube is a wall to the light, whatever grows on it.
const VIVID_THIN_LAMBERT: f32 = 0.84;

// **The shade under Vivid is all sky.** Balanced hands seven tenths of the
// half-Lambert floor to the sky's colour (`SKY_OF_FLOOR`, and its note for
// why not all of it there); Vivid hands it all, so a shadow is blue rather
// than a darker copy of the ground -- the owner's "shade tinted, not only
// darker". The amount is unchanged: both colours are at luminance one.
const VIVID_SKY_OF_FLOOR: f32 = 1.0;

// **The moon's beam under Vivid, against the sun's.** Balanced's night key
// is the moon at `Sky::sun_intensity`; Vivid keeps six tenths of it, and
// the moon's colour bluer (`Sky::sun_color_for`). The floor the moon lifts
// is untouched -- that is the night's darkness, asked for twice and set --
// so what dims is the lit side of a block against its dark side, which is
// what makes moonlight read as faint rather than as a grey afternoon.
const VIVID_MOON_BEAM: f32 = 0.6;

// **How much less the sun lifts a pale picture under Vivid**: the key is
// scaled by `1 - VIVID_PALE * luma^3`. Snow (luma ~0.85) keeps about three
// quarters of the beam, sand (~0.65) nine tenths, grass and bark nearly all
// of it. The light clamps at 1.4 (`shade_lit_sky`), and with the sharper
// split a snowfield in full sun reaches it in every channel -- white with
// no texture. Cubed so that the middle tones the world is made of are left
// alone and only what is near white pays.
const VIVID_PALE: f32 = 0.35;

// **A fire's light by how far it has come, under Vivid**: near-white at the
// flame, yellow a few blocks out, orange-red at the edge of its reach --
// each at luminance one, as `FIRE_COLOR_WARM` is, so a torch lights exactly
// as far and as brightly as on Balanced and only its colour walks. Mixed by
// the block light itself, which is the distance from the flame in levels;
// the white only very near (the eighth power), as a flame's own glare is.
const VIVID_FIRE_INNER: vec3<f32> = vec3<f32>(1.069, 0.994, 0.855);
const VIVID_FIRE_MIDDLE: vec3<f32> = vec3<f32>(1.224, 0.979, 0.551);
const VIVID_FIRE_OUTER: vec3<f32> = vec3<f32>(1.711, 0.855, 0.342);

/// The layer to actually sample, given the one the vertex named.
///
/// **The only animation in the game, and it costs a compare.** A mesh is
/// built once and its vertices carry a fixed texture layer, so nothing
/// drawn out of a chunk can change picture -- unless the *choice of
/// picture* is made here instead. The fire's frames are a contiguous run
/// in the array (see `texture::EXTRA_FLAME`), and a layer that falls
/// inside that run is advanced by the clock.
///
/// Everything else in the world tests one comparison against a number it
/// will fail, which is free next to the texture fetch that follows.
fn animated(layer: u32) -> u32 {
    let first = u32(globals.anim.x);
    let frames = u32(globals.anim.y);
    let total = u32(globals.anim.w);
    if (frames < 2u || layer < first || layer >= first + total) {
        return layer;
    }
    // **Which sheet, then which frame of it.** The run holds more than
    // one animation back to back -- the fire is two sheets of four, one
    // per crossing quad -- so the layer names both, and advancing it
    // means advancing *within* its own sheet. Dividing finds the sheet;
    // the remainder is the frame it happens to be showing.
    //
    // `sky_params.z` is seconds since the client started -- a clock that
    // only counts up, unlike the time of day, which wraps at midnight
    // and would make the fire stutter once a day.
    let sheet = (layer - first) / frames;
    let step = u32(globals.sky_params.z * globals.anim.z) % frames;
    return first + sheet * frames + step;
}

@group(0) @binding(0)
var<uniform> globals: Globals;

/// **The curve of a planet's horizon, for the eye alone** (`engine::curvature`):
/// a point lowered by the drop a sphere of the planet's radius puts between
/// the eye and it, `d² / 2R` at a horizontal distance `d`, before it is
/// projected. Nothing else reads the lowered point -- the fog, the light,
/// the shadow lookup and the depth of the water all see the flat world --
/// so the physics and the picture agree everywhere but in where the far
/// country is drawn, which is the whole of what the curve is. Nought on a
/// world that is not a planet and with the row off, and then this is the
/// position it was given.
fn curved(world: vec3<f32>) -> vec3<f32> {
    let away = world.xz - globals.camera_pos.xz;
    return vec3<f32>(world.x, world.y - globals.weather.y * dot(away, away), world.z);
}

/// **A point of the world to clip space, multiplied about the eye rather
/// than about the frame's origin.** The same matrix and the same answer to
/// within a rounding, but not the same rounding, and the difference is what
/// a decal lives or dies by.
///
/// `view_proj * vec4(p, 1)` sums four products each as large as `p`, and `p`
/// is the point's place from the render origin -- which the game moves only
/// once the eye is `ORIGIN_STEP` (64) blocks from it, so on almost every
/// frame it is tens of blocks off. A float of sixty holds it to 4e-6, and
/// that is what each corner's clip depth wanders by, independently, for a
/// result that is only as large as the corner's distance from the eye. Two
/// coplanar faces with different corners -- litter and the turf it lies on
/// (`DECAL_DEPTH`) -- then disagree by several millionths of the depth range
/// within arm's reach, where the litter's nudge is one: the turf came up
/// through the leaves in patches that changed as the eye moved ("опавшая
/// листва мерцает"). `litter_repro` had measured the nudge from under the
/// eye, the one frame in sixty-four blocks the game draws that way.
///
/// Splitting the point into the eye plus what is left keeps the large
/// number out of the sum the corners differ by: `p - eye` is exact to its
/// own size, the matrix times it rounds in proportion to the distance from
/// the eye, and the eye's own image (`view_proj * vec4(eye, 1)`) is computed
/// the same way by every vertex of the frame, so whatever rounding it
/// carries moves every face alike and two coplanar faces stay coplanar.
///
/// Measured (`litter_repro::litter_while_the_eye_walks_off_the_origin`):
/// sixty blocks off, between 520 and 17 500 pixels of litter a frame were
/// turf, a different set every frame of a slow walk, at one sample and at
/// four; from under the eye, none; multiplied about the eye, none from
/// either.
///
/// Rejected: *a larger nudge*, chasing an error that grows with how far the
/// origin happens to be, paid for by every decal standing further off its
/// face at every distance -- the sliver at the foot of a trunk the nudge
/// was kept small to avoid; and *the origin under the eye on every frame*,
/// which is every chunk's instance offset and all the moving geometry
/// rebuilt each time the eye crosses a block.
fn about_the_eye(point: vec3<f32>) -> vec4<f32> {
    let eye = globals.camera_pos.xyz;
    return globals.view_proj * vec4<f32>(point - eye, 0.0) + globals.view_proj * vec4<f32>(eye, 1.0);
}

@group(1) @binding(0)
var block_textures: texture_2d_array<f32>;
@group(1) @binding(1)
var block_sampler: sampler;

// Bound only to the shadowed pipelines. An entry point that does not
// name these does not need them in its layout, which is what lets the
// ordinary terrain pipelines stay exactly as they were.
@group(2) @binding(0)
var shadow_map: texture_depth_2d;
@group(2) @binding(1)
var shadow_sampler: sampler_comparison;
// The fires' shadows, bound with the sun's map and read by the same entry
// points (see `engine::lamp_shadow`): which cells round the player stop
// light, a byte a cell, and the fires nearest the eye.
@group(2) @binding(2)
var lamp_cells: texture_3d<f32>;
@group(2) @binding(3)
var<uniform> lamps: Lamps;
// The row over the highest thing that casts in each column of the volume, a
// byte a column: what lets a ray toward the sun pass a whole column it is
// above without looking at a cell of it. See `sun_ray`.
@group(2) @binding(4)
var lamp_heights: texture_2d<f32>;
// The sun's near picture: the same shadows round the player, several times
// as dense (`shadow::NearCache`), read through `shadow_sampler`.
@group(2) @binding(5)
var near_map: texture_depth_2d;

// **What the water mirrors** (`engine::reflection`), bound only to the
// water's own pipeline: `fs_water` is the one entry point that names these,
// as the `_shadowed` ones are the only ones that name the maps above. In
// group 2 past the shadows' numbers, so the one group serves both and
// neither layout carries the other's -- a water lid is never drawn with a
// shadow, and a shadowed pipeline never draws water.
//
// The sky's upper half, taken by the sky's own shader each frame
// (`fs_sky_dome` in sky.wgsl): the Sky step and everything above it.
@group(2) @binding(6)
var water_sky: texture_2d<f32>;
// The world as it was drawn before the water, its distance from the eye in
// the alpha (`reflection.wgsl`): what the screen's ray marches through.
@group(2) @binding(7)
var water_scene: texture_2d<f32>;
// The world drawn mirrored in the water's plane, the alpha what of each
// pixel it covered: the Full step.
@group(2) @binding(8)
var water_mirror: texture_2d<f32>;
@group(2) @binding(9)
var water_linear: sampler;
// `reflection::ProbeUniform`, byte for byte.
struct WaterProbe {
    // x: the mirror's plane, its height from the render origin; y: one when
    // a mirror was drawn this frame; zw: the frame's size in pixels.
    plane: vec4<f32>,
};
@group(2) @binding(10)
var<uniform> water_probe: WaterProbe;

// **What `fs_water` found for the lid it is shading**, handed to the water
// lid in `shade_lit_sky` -- private, because that function is shared by
// every entry point and only one of them may read the pictures above.
// Zero everywhere else, which is the Off step's mirror: the horizon's
// colour, no world, nothing known to be open sky.
var<private> water_probed: bool;
// The sky in the mirrored direction.
var<private> water_sky_seen: vec3<f32>;
// What of the world the mirror sees there: rgb its colour, a how sure.
var<private> water_world_seen: vec4<f32>;
// One where something looked and the mirror's ray met open sky.
var<private> water_open: f32;

// `lamp_shadow::LampUniform`, byte for byte.
struct Lamps {
    // xyz: the volume's lowest corner relative to the render origin,
    // w: how many of `lamps` are filled
    volume: vec4<f32>,
    // x: 1 when a volume has been written, y: the row over the highest thing
    // in it that casts, counted from the corner
    grid: vec4<f32>,
    // xyz: the middle of a fire's cell relative to the render origin,
    // w: the level it gives out
    lamps: array<vec4<f32>, 16>,
    // The near picture (`shadow::NearPlan::uniform`): x the scale and yz the
    // offset from the main picture's clip x and y to its own, w one when
    // there is one; then the lookups' spread in its uv, and how many blocks
    // it spans.
    near: vec4<f32>,
    near_soft: vec4<f32>,
};

// Everything but the position rides in one word. See `mesh::Vertex` for
// the layout and for why it is worth packing at all.
struct VertexInput {
    @location(0) position: vec3<f32>,
    // Where this vertex's chunk is, relative to the point the frame is
    // drawn around. One value per draw rather than per vertex -- see
    // `mesh::Vertex::instance_layout`, and note that this is the whole
    // reason `position` is a number between -1 and 17 instead of the
    // seven-digit one it used to be.
    @location(2) chunk_offset: vec4<f32>,
    @location(1) packed: u32,
    /// Where this corner sits on the texture, counted in **cells rather
    /// than corners**.
    ///
    /// It used to be two bits inside `packed`: a face was one block
    /// across, so a corner was either 0 or 1 on each axis and two bits
    /// said everything there was to say. A merged rectangle spans
    /// several cells and has to tile the picture across them, which
    /// needs five bits an axis and does not fit. See `Vertex::uv` in
    /// `mesh.rs`; the vertex grew four bytes to carry it.
    @location(3) uv_cells: u32,
};

// Must match `LAYER_SHIFT` and `TINT_SHIFT` in mesh.rs.
const LAYER_SHIFT: u32 = 16u;
const LAYER_MASK: u32 = 255u;
// The layer's ninth bit, on its own below the other eight: the field ran
// out at 256 layers and the atlas reached it. Must match
// `LAYER_HIGH_SHIFT` in mesh.rs -- a shader reading eight bits of a
// nine-bit layer dresses every picture past the 256th in the picture 256
// before it, which looks like a mistake in blocks.toml and is not.
const LAYER_HIGH_SHIFT: u32 = 15u;
// The tenth and eleventh, in the other word (`uv_cells`): nine bits ran out
// at 512 and the atlas reached 522. Must match `LAYER_TOP_SHIFT` in mesh.rs.
// Which *array* a layer is in is not decided here -- the layer stays one
// number, and `texture::AtlasSplit::specialise` splits it at the fetch.
const LAYER_TOP_SHIFT: u32 = 29u;
const TINT_SHIFT: u32 = 24u;
// Steps per climate axis; must match `TINT_LEVELS` in mesh.rs.
const TINT_LEVELS: u32 = 15u;
// Where a surface tint starts -- soot, ash on a furrow; must match
// `SURFACE_TINT_BASE` in mesh.rs, which says what they are.
const SURFACE_TINT_BASE: u32 = 226u;
// A quad lying flush on a face drawn under it -- leaf litter -- is pulled
// toward the eye by `DECAL_DEPTH` and wears no tint. Must match `DECAL_TINT`
// in mesh.rs, which weighs it against a lift and a pipeline bias.
const DECAL_TINT: u32 = 255u;
// **How a face of water reads the coordinate word.** Must match the bit
// table at `mesh::WATER_CLIMATE_SHIFT`, which says why water has a reading
// of its own: it carries a colour, and a colour does not fit in the tint
// byte the rest of the world's climate rides in.
const WATER_V_SHIFT: u32 = 1u;
const WATER_V_UNITS: f32 = 255.0;
const WATER_V_MASK: u32 = 255u;
const WATER_DEPTH_SHIFT: u32 = 9u;
const WATER_DEPTH_MASK: u32 = 31u;
const WATER_CLIMATE_SHIFT: u32 = 14u;
const WATER_CLIMATE_MASK: u32 = 16383u;
// Steps of each climate axis; must match `CHILL_STEPS` and `SILT_STEPS` in
// engine/water.rs, which says why they differ.
const WATER_CHILL_STEPS: u32 = 32u;
const WATER_SILT_STEPS: u32 = 512u;
// How far, as a share of the depth range: sixteen steps of a 32-bit float
// buffer where the ground is (depth past a half, where a step is 2^-24) --
// and more the more edge-on the eye sees the face, which is the polygon
// offset's slope term done by hand: the error two triangles of one plane
// disagree by grows with how fast depth changes across a pixel, and for a
// floor that is the camera's height over it, whatever the distance (depth
// per pixel is near * pixel angle / height). Measured by `litter_repro`
// (`how_litter_lies_on_the_ground`): with no nudge the turf came through
// half the litter from every eye; with the constant alone, none from a
// standing player's eyes (1.62 over the floor) or higher, and a fifth of the
// litter a lying body sees an arm's length off (0.25 over it); with the
// slope term as well, none from any eye the tool looks from. Sixteen steps
// are a hundredth of a block at ten blocks away and a fifth of one at a
// hundred -- a sliver of litter a pixel high showing through the foot of a
// trunk, where a lift was a sheet hovering over the whole floor.
// All of that was measured with the render origin under the eye, and holds
// anywhere else only because the terrain is projected about the eye
// (`about_the_eye`): multiplied whole, sixty blocks off, the turf came
// through this nudge in patches.
const DECAL_DEPTH: f32 = 9.5e-7;
const DECAL_SLOPE: f32 = 6.0e-7;
// The light word is still the bottom fourteen bits of `packed`. Above it
// sit the block-face flag and the layer's ninth bit -- see `uv_cells`,
// which took the texture coordinate out of this word and freed them.
const LIGHT_MASK: u32 = 16383u;
// Must match `V_SHIFT` and `UV_MASK` in mesh.rs.
const V_SHIFT: u32 = 5u;
const UV_MASK: u32 = 31u;
// A coordinate that is a place in the picture rather than a count of
// cells: the top bit set, `u` in the fourteen bits below `FINE_V_SHIFT` and
// `v` in the fourteen above them, in 256ths of a picture. What a model's small faces and a
// part-height block's sides wear, so they are cut from the picture rather
// than squeezed. Must match `FINE_UV_BIT`, `FINE_V_SHIFT` and `FINE_UNITS`
// in mesh.rs, where the argument is.
const FINE_UV_BIT: u32 = 2147483648u;
const FINE_V_SHIFT: u32 = 14u;
const FINE_MASK: u32 = 16383u;
const FINE_UNITS: f32 = 256.0;
// A place inside one picture that can still sway (a fern's frond): on a
// plain coordinate, `u` in seven bits and `v` in the seven above, in
// sixty-fourths of a picture. Must match `mesh::PART_UV_BIT`, `PART_UNITS`.
const PART_UV_BIT: u32 = 16777216u;
const PART_V_SHIFT: u32 = 7u;
const PART_MASK: u32 = 127u;
const PART_UNITS: f32 = 64.0;

// ---- the wind in the grass (`engine::sway`, where the argument is) ----
//
// How far a corner stands above its root, in `SWAY_STEPS`ths of a block, at
// `SWAY_SHIFT` in the coordinate word -- only on a plain cell coordinate that
// is not water; and the bit that says it is one of the turf's blades. Every
// number here is also written in sway.rs, and
// `the_shader_bends_by_the_numbers_this_file_names` reads them off this file.
const SWAY_SHIFT: u32 = 15u;
const SWAY_STEPS: u32 = 15u;
// Which cell a plant's root is in, two bits an axis from the corner's own
// cell (0: not said). See `sway::ANCHOR_SHIFT` for why a fern needs it.
const SWAY_ANCHOR_SHIFT: u32 = 25u;
const COVER_BIT: u32 = 524288u;
const SWAY_REACH: f32 = 0.22;
const SWAY_LEAN: f32 = 0.35;
const SWAY_GUST: f32 = 0.65;
const SWAY_GUST_LENGTH: f32 = 22.0;
const SWAY_FLUTTER_ALONG: f32 = 0.3;
const SWAY_FLUTTER_ACROSS: f32 = 0.12;
const SWAY_SINK: f32 = 0.35;
const SWAY_A_X: f32 = 0.8;
const SWAY_A_Z: f32 = 0.6;
const SWAY_A_LENGTH: f32 = 3.3;
const SWAY_B_X: f32 = -0.447;
const SWAY_B_Z: f32 = 0.894;
const SWAY_B_LENGTH: f32 = 4.8;
// How many blocks the turf's blades take to sink into the ground, inside the
// line where they are gone (`meadow::Density::fade_line`).
const COVER_FADE: f32 = 12.0;
const TAU: f32 = 6.2831853;

// Where this corner of the terrain is drawn: where the mesher put it, bent by
// the wind if it is a plant, and sunk toward its root if it is one of the
// turf's blades near the edge of the ring they are drawn in.
//
// **A root never moves**: a corner with no reach returns before anything is
// worked out, and everything past that is multiplied by the reach. That is
// the branch nearly every vertex of the world takes -- stone, earth and wood
// carry no reach -- and it is a compare against a word already fetched.
fn swayed(in: VertexInput) -> vec3<f32> {
    let world = in.position + in.chunk_offset.xyz;
    if ((in.uv_cells & FINE_UV_BIT) != 0u || (in.packed & TRANSLUCENT_BIT) != 0u) {
        return world;
    }
    let steps = (in.uv_cells >> SWAY_SHIFT) & SWAY_STEPS;
    if (steps == 0u) {
        return world;
    }
    let height = f32(steps) / f32(SWAY_STEPS);
    var bent = world;
    if ((in.uv_cells & COVER_BIT) != 0u) {
        // Sunk by as much of its height as the fade has taken: the edge of
        // the lawn is grass getting shorter, not a ring where it stops.
        let out_there = length(world.xz - globals.camera_pos.xz);
        let line = globals.breeze.w;
        let kept = 1.0 - smoothstep(line - COVER_FADE, line, out_there);
        bent.y = bent.y - height * (1.0 - kept);
    }
    let strength = globals.breeze.z;
    if (strength <= 0.0) {
        return bent;
    }
    let toward = globals.breeze.xy;
    // The waves are read where the plant is held, so one plant has one
    // phase and bends as one piece (`sway::held_at`): at the root's cell
    // when the corner names it, at the corner when it does not.
    let anchor_x = (in.uv_cells >> SWAY_ANCHOR_SHIFT) & 3u;
    let anchor_z = (in.uv_cells >> (SWAY_ANCHOR_SHIFT + 2u)) & 3u;
    var held = world.xz;
    if (anchor_x != 0u && anchor_z != 0u) {
        held = floor(world.xz) + vec2<f32>(f32(anchor_x), f32(anchor_z)) - vec2<f32>(1.5, 1.5);
    }
    let crest = 0.5 + 0.5 * sin(dot(held, toward) * (TAU / SWAY_GUST_LENGTH) + globals.breeze_phase.x);
    let gust = crest * crest * (3.0 - 2.0 * crest);
    let flutter = 0.6 * sin(dot(held, vec2<f32>(SWAY_A_X, SWAY_A_Z)) * (TAU / SWAY_A_LENGTH) + globals.breeze_phase.y)
        + 0.4 * sin(dot(held, vec2<f32>(SWAY_B_X, SWAY_B_Z)) * (TAU / SWAY_B_LENGTH) + globals.breeze_phase.z);
    let push = strength * (SWAY_LEAN + SWAY_GUST * gust);
    let along = push * (1.0 + SWAY_FLUTTER_ALONG * flutter);
    let across = strength * SWAY_FLUTTER_ACROSS * flutter;
    let reach = height * SWAY_REACH;
    bent.x = bent.x + reach * (toward.x * along - toward.y * across);
    bent.z = bent.z + reach * (toward.y * along + toward.x * across);
    bent.y = bent.y - reach * SWAY_SINK * along * along;
    return bent;
}
struct VertexOutput {
    // **Invariant, because the cut-out is drawn twice over the same
    // depth.** With `opt::cutout_prepass` the near leaves lay their depth
    // down first and are shaded in a second draw that only passes where
    // its depth matches (`CompareFunction::LessEqual`, no write); a
    // compiler free to contract the two entry points' arithmetic
    // differently would put the second draw a rounding behind the first,
    // and the leaf would be a hole. `ShadowedVertexOutput` says the same,
    // since the shadowed shading pass is drawn over the plain prepass.
    @invariant @builtin(position) clip_position: vec4<f32>,
    // **Centroid, because the frame is multisampled.** With several
    // samples per pixel a pixel on the edge of a face is covered by
    // some of them and not others, and the fragment shader still runs
    // once, at the pixel *centre* -- which for such a pixel lies outside
    // the face. A plain interpolant is then extrapolated past the edge:
    // at the top edge of a flower's crossed quads `v` came out a little
    // below zero, the block sampler wraps (`BLOCK_ADDRESS_MODE`), and
    // what was fetched was the *bottom* row of the picture -- the stem
    // and the soil, opaque -- painted along the top edge of every plant
    // as a bright hairline, a small cross hanging over each flower.
    // `centroid` moves the evaluation point to a covered sample, which is
    // always inside the face, so the coordinate never leaves the quad.
    // At one sample it is the pixel centre as before and changes nothing.
    @location(0) @interpolate(perspective, centroid) uv: vec2<f32>,
    @location(1) @interpolate(flat) tex_layer: u32,
    // How far this vertex is from the eye.
    //
    // A distance rather than the position it was worked out from: the
    // fragment shader wanted nothing else from it, and a `length` is a
    // square root that was being taken on every pixel of the screen to
    // recover a number three of its four neighbours already knew. The
    // interpolation is perspective-correct and the faces are a block
    // across, so what arrives is the same number to well within the
    // width of the fog ramp.
    @location(2) view_distance: f32,
    // sky, block, ao -- interpolated across the quad so AO reads smooth
    @location(3) light_terms: vec3<f32>,
    // How much sun this face catches. Constant across a quad -- it
    // depends only on which way the face points -- so it is worked out
    // once per vertex rather than per fragment, which also lets the
    // face index stop being carried at all.
    @location(4) @interpolate(flat) lambert: f32,
    @location(5) @interpolate(flat) translucent: u32,
    // Foliage colour for the climate this block grew in, or white.
    @location(6) @interpolate(flat) tint: vec3<f32>,
    // **Where on the block grid this fragment is**, measured from the
    // frame's origin and stepped half a block into the face -- which
    // is to say, the cell whose shade this fragment wears. See
    // `BLOCK_VARIATION`.
    //
    // Interpolated, and it used to be the finished colour with `flat`
    // on it. That was correct only for as long as one quad meant one
    // block. A merged rectangle stands for as many as thirty-one of
    // them (see `mesh::MERGE_COPLANAR_FACES`), and a flat value takes
    // the provoking vertex's cell for the whole of it -- so an open
    // meadow came out as a chequerboard of sixteen-block squares, each
    // a few percent lighter or darker than the next, and a mine's flat
    // walls grew pale patches where one rectangle met another. The
    // shade has to be worked out where the block is known, which is
    // here, per fragment.
    //
    // Relative to the render origin rather than absolute, for the same
    // reason the position is: an absolute world coordinate is an f32
    // holding seven digits, and interpolating it quantises. The origin
    // is a whole number of blocks, so `floor` and the addition commute
    // and the pattern still stays welded to the world.
    @location(7) shade_cell: vec3<f32>,
    // Whether this fragment is a block face at all -- see
    // `mesh::MOTTLED_BIT`. An animal or a dropped item is one object
    // and gets no mottling.
    @location(8) @interpolate(flat) mottled: u32,
    // How many cells of water stand under this fragment, or zero where
    // there is none. See `WATER_DEPTH_FADE`.
    //
    // Flat, because it is a property of the cell rather than of the
    // corner: one water face is one block, liquids being the one thing
    // the mesher never merges.
    @location(9) @interpolate(flat) water_depth: f32,
};

// What plant life looks like at the four corners of the climate square,
// as a multiplier over the texture's own colour.
//
// Multiplicative rather than a replacement: the textures are already
// green, and a tint that *is* the colour throws away everything the
// artist put in the image. These shift the hue and let the pixels keep
// their shape.
//
// Linear reflectance multipliers after the foliage pigment correction.
// Keep blue in cold needles and bring out the straw in sun-dried grass.
const TINT_COLD_DRY: vec3<f32> = vec3<f32>(1.14, 0.96, 1.12); // tundra, faded sage
const TINT_COLD_WET: vec3<f32> = vec3<f32>(0.72, 0.84, 1.36); // taiga, cool needles
const TINT_HOT_DRY: vec3<f32> = vec3<f32>(1.85, 0.95, 0.69);  // steppe, warm olive
const TINT_HOT_WET: vec3<f32> = vec3<f32>(0.74, 0.88, 0.86);  // wet woods, deep green

// Unpacks the tint byte the mesher wrote. Zero means "not foliage",
// which is most of the world, and comes back as white.
fn foliage_tint(code: u32) -> vec3<f32> {
    if (code == 0u) {
        return vec3<f32>(1.0);
    }
    // A surface tint comes back *negative*, which is how the fragment
    // shader tells it from a climate: a climate is weighed by how green a
    // texel is, and soot lies on all of it. Three stages of soot, each a
    // step darker and a touch warmer (the brown of old smoke), and ash on
    // a furrow, which greys the earth rather than darkening it.
    if (code >= SURFACE_TINT_BASE) {
        let stage = code - SURFACE_TINT_BASE;
        if (stage == 4u) {
            return -vec3<f32>(1.10, 1.08, 1.06);
        }
        // Moss (`MOSS_TINT`, stage 9): a deep yellow-green that keeps the
        // stone's grain -- dark where the rock is dark -- and never as dark as
        // soot, so a mossy wall and a sooted one are not one wall.
        if (stage == 9u) {
            return -vec3<f32>(0.69, 0.82, 0.52);
        }
        // A tired furrow (`TIRED_FURROW_TINT`, stage 10): the earth paled
        // and dried towards straw. Before the weather's arm, which would
        // otherwise draw it as a rotten board.
        if (stage == 10u) {
            return -vec3<f32>(1.12, 1.04, 0.84);
        }
        // A board's years in the rain (`weathering`), stages 5..8: the
        // brown goes out of it first -- grey, a cold multiply that takes
        // more red than blue -- then it darkens, and rotten is dark and a
        // little green. Never as black as soot, so a sooted ceiling and a
        // rotten roof are not the same board at a glance.
        if (stage >= 5u) {
            let years = f32(min(stage, 8u) - 4u);
            let dark = 1.0 - 0.13 * years;
            let green = select(0.0, 0.05, stage >= 8u);
            return -vec3<f32>(dark * 0.84, dark * (0.90 + green), dark * 1.0);
        }
        let dark = 1.0 - 0.22 * f32(min(stage, 3u));
        return -vec3<f32>(dark * 1.02, dark, dark * 0.96);
    }
    let index = code - 1u;
    let steps = f32(TINT_LEVELS - 1u);
    return climate_tint(f32(index / TINT_LEVELS) / steps, f32(index % TINT_LEVELS) / steps);
}

// The tint at a point of the climate square: the four corners, mixed. Its own
// function because the ground's variation moves the point (`ground_climate`)
// and has to land on the same colours the unmoved point does.
fn climate_tint(temperature: f32, humidity: f32) -> vec3<f32> {
    return mix(
        mix(TINT_COLD_DRY, TINT_HOT_DRY, temperature),
        mix(TINT_COLD_WET, TINT_HOT_WET, temperature),
        humidity,
    );
}

// ---- what colour water is ----
//
// **Eight colours and three curves, and every one of them is written
// twice**: here, where the surface is painted, and in `engine::water`,
// where the murk a swimmer sees at distance is worked out on the CPU and
// handed over as the fog colour. `water::tests::the_shader_paints_the_
// water_this_file_mixes` parses this text and holds the two together --
// they were allowed to drift once, and the note over `fog::UNDERWATER`
// says what that looked like.
//
// Read `engine::water`'s module note for what the colour is made of. The
// short of it: the climate as two smooth fields and never a biome, the
// depth of the column under the face, and the sky on it as a highlight
// rather than a wash.
const WATER_MEDIAN: vec3<f32> = vec3<f32>(0.041, 0.147, 0.509);
const WATER_DEEP_COLD: vec3<f32> = vec3<f32>(0.014, 0.038, 0.115);
const WATER_DEEP_WARM: vec3<f32> = vec3<f32>(0.012, 0.070, 0.330);
const WATER_SHOAL: vec3<f32> = vec3<f32>(1.60, 1.90, 1.35);
const WATER_SHOAL_TROPIC: vec3<f32> = vec3<f32>(2.40, 3.20, 1.55);
const WATER_PEAT_WARM: vec3<f32> = vec3<f32>(0.045, 0.030, 0.012);
const WATER_PEAT_COLD: vec3<f32> = vec3<f32>(0.026, 0.020, 0.011);
const WATER_FLOUR_WARM: vec3<f32> = vec3<f32>(0.045, 0.150, 0.185);
const WATER_FLOUR_COLD: vec3<f32> = vec3<f32>(0.038, 0.130, 0.170);
const WATER_SHOAL_CELLS: f32 = 5.0;
const WATER_TROPIC_FROM: f32 = 0.45;
const WATER_TROPIC_FULL: f32 = 1.00;
const WATER_PEAT_SHALLOW: f32 = 2.0;
const WATER_PEAT_DEEP: f32 = 10.0;

// **What every water takes out of everything, per block, whatever colour
// it is**: even the channel a water lets through is dimmed by being
// looked through, and without a floor the brightest channel of a marsh
// would reach a swimmer undimmed over twenty blocks.
const ABSORB_FLOOR: f32 = 0.06;
// How much absorption one e-fold of the murk's hue stands for.
//
// Chosen so that plain temperate water lands on the three constants this
// replaced -- (0.42, 0.11, 0.06), measured and argued over -- rather than
// on a new number nobody has looked at. See where it is used.
const ABSORB_PER_LOG: f32 = 0.27;

// The water's own colour, as a multiplier over its picture.
//
// `code` is the fourteen bits a translucent vertex carries in its
// coordinate word (`water::WaterTint::code`): how cold the water is, and
// what is suspended in it. `depth` is the cells of column under the face.
//
// The divide by `WATER_MEDIAN` is what makes the picture a *ripple* rather
// than a colour: the texel's deviation from its own middle survives and
// the hue is entirely this palette's. Without it a marsh wanted a red
// multiplier of fourteen over a blue picture, and a multiplier of fourteen
// turns a dither into stripes.
fn water_body(code: u32, depth: f32) -> vec3<f32> {
    let index = min(code, WATER_CHILL_STEPS * WATER_SILT_STEPS - 1u);
    let warmth = 1.0 - f32(index / WATER_SILT_STEPS) / f32(WATER_CHILL_STEPS - 1u);
    let silt = f32(index % WATER_SILT_STEPS) / f32(WATER_SILT_STEPS - 1u);
    // Peat below the middle of the axis, flour above it, nothing in the
    // middle -- two half-ranges rather than one square, because the
    // average of brown and turquoise is mud.
    let flour = clamp(silt * 2.0 - 1.0, 0.0, 1.0);
    // ...and peat only where the water is shallow enough to be a marsh.
    // This is what tells a creek from the bay it runs into without asking
    // the continent spline; see `worldgen::water_climate_of`.
    let peat = clamp(1.0 - silt * 2.0, 0.0, 1.0)
        * (1.0 - smoothstep(WATER_PEAT_SHALLOW, WATER_PEAT_DEEP, depth));

    let clear = mix(WATER_DEEP_COLD, WATER_DEEP_WARM, warmth);
    var body = mix(clear, mix(WATER_PEAT_COLD, WATER_PEAT_WARM, warmth), peat);
    body = mix(body, mix(WATER_FLOUR_COLD, WATER_FLOUR_WARM, warmth), flour);

    // The bed, showing through what little column there is.
    let shallow = clamp(1.0 - (depth - 1.0) / WATER_SHOAL_CELLS, 0.0, 1.0);
    let tropic = smoothstep(WATER_TROPIC_FROM, WATER_TROPIC_FULL, warmth);
    let shoal = mix(vec3<f32>(1.0), mix(WATER_SHOAL, WATER_SHOAL_TROPIC, tropic), shallow);
    return body * shoal / WATER_MEDIAN;
}

// How the light budget is split between the beam and the sky.
//
// They sum to one, and both colours arrive at luminance one, so this
// pair changes *what colour* a lit face is and not how bright it is:
// turning coloured light on moved the exposure of the game by nothing.
//
// Sixteen per cent is a real sky and not a stylistic one. It is enough
// that a shaded face is visibly cooler than a lit one -- which is the
// relation the eye uses to read a surface as a surface -- and little
// enough that a wall in shadow is still obviously in shadow.
const SUN_SHARE: f32 = 0.84;
const SKY_SHARE: f32 = 0.16;

// What a torch, a hearth or a seam of glowstone puts out.
//
// Warm, and it has to be: it was white, and white fire is the other
// half of the plastic problem. Every cave in the game was lit by a
// colourless lamp, so stone underground came out as the same grey it is
// in the texture -- and nothing in the world ever told the eye what
// kind of light it was standing in.
const FIRE_COLOR: vec3<f32> = vec3<f32>(1.35, 0.97, 0.57);

// The floor under everything, so nothing is ever absolutely black.
//
// Faintly cool rather than neutral. It stands for light that has
// bounced its way somewhere the sky cannot reach, and a dead-grey floor
// under a warm torch is the one place a cave still looked moulded.
const AMBIENT_COLOR: vec3<f32> = vec3<f32>(0.90, 0.94, 1.06);

// **Fire, past the Simple step**: a deeper orange at the same luminance
// (1.01 against 1.02), so a torch lights exactly as far and as brightly
// and only its colour moves. Against the cooler shade that step gives
// daylight, the old lamp read as a pale yellow bulb; this is flame.
const FIRE_COLOR_WARM: vec3<f32> = vec3<f32>(1.48, 0.93, 0.46);

// **The floor under open sky at night, past the Simple step.** Moonlit
// blue at the luminance `AMBIENT_COLOR` has (0.93 against 0.94), so the
// night is exactly as dark as it was -- which was asked for twice -- and
// reads as night rather than as an unlit grey room.
//
// Mixed in by the fragment's sky light, and that is what keeps a cave a
// cave: rock with no sky over it keeps `AMBIENT_COLOR`, and the blue only
// reaches ground the moon could.
const MOONLIT_FLOOR: vec3<f32> = vec3<f32>(0.76, 0.95, 1.30);

// How much of the half-Lambert floor the sky's colour takes past the
// Simple step. See the note in `shade_lit` for why it is not all of it.
const SKY_OF_FLOOR: f32 = 0.7;

// ---- the horizon, shared with sky.wgsl ----
//
// **Both shaders carry this block, character for character**, and
// `the_sky_and_the_terrain_draw_the_same_horizon` in `engine::lighting`
// compares the two copies. The terrain fades into this colour and the sky
// is this colour at its horizon; if the two ever computed it differently
// the edge of the world would show as a line -- and toward a sunset,
// where the colour is changing fastest, as a bright one.

// How fast the sunset fades going up the sky: `1 / (1 + GLOW_RISE * up)^2`
// of the sine of the height above the horizon, so it is a third as strong
// fourteen degrees up and an eighth by thirty-five. A squared rational
// rather than the `exp` it replaced, which drew nearly the same curve for
// a transcendental function on every pixel of fog and sky.
const GLOW_RISE: f32 = 3.0;

// How much of the sunset stands in direction `dir`, 0..1: a lobe round the
// sun's compass bearing, fading upward. Wide on purpose -- still a third
// at sixty degrees off -- because a sunset lights a quarter of the sky,
// not a disc of it.
//
// **`dir` need not be normalised, and the bearing arrives flat and unit
// length** (`glow_dir.xz`, once a frame on the CPU). The first version
// normalised both here -- two square roots a pixel, one of them of a
// number that was the same for every pixel of the frame -- and Balanced
// measured 0.7 ms dearer than Simple in the view with the most fragments.
fn glow_lobe(dir: vec3<f32>) -> f32 {
    let across = dot(dir.xz, dir.xz) + 1e-8;
    let facing = dot(dir.xz, globals.glow_dir.xz) * inverseSqrt(across) * 0.5 + 0.5;
    let wide = facing * facing;
    let up = max(dir.y, 0.0) * inverseSqrt(across + dir.y * dir.y);
    let rise = 1.0 / (1.0 + GLOW_RISE * up);
    return globals.horizon_glow.w * wide * wide * rise * rise;
}

// `base` -- the fog colour, or the sky -- as it looks in direction `dir`
// once the sunset and the sun's halo are put in. `dir` need not be
// normalised. Returns `base` untouched at the Simple step.
fn glow_over(base: vec3<f32>, dir: vec3<f32>) -> vec3<f32> {
    var colour = base;
    if (LIGHTING >= 1u) {
        colour = mix(colour, globals.horizon_glow.rgb, glow_lobe(dir));
    }
    if (LIGHTING >= 2u) {
        // Two powers of the angle to the sun rather than one `pow`: a
        // wide soft skirt and a tighter bright core, the shape a real halo
        // has, from multiplies alone.
        let c = max(dot(dir, -globals.sun.xyz), 0.0) * inverseSqrt(dot(dir, dir) + 1e-8);
        let c2 = c * c;
        let c4 = c2 * c2;
        let c16 = c4 * c4 * c4 * c4;
        colour = colour + globals.sun_haze.rgb * (c4 * 0.45 + c16 * 0.55);
    }
    return colour;
}
// ---- end of the shared horizon ----

// ---- the grade, shared with sky.wgsl and particles.wgsl ----
//
// **The last thing every lit colour in the world goes through**: the
// terrain, the water, the models, the hand, the outline, the particles and
// the sky. One function, carried character for character by the three
// shaders that write the world's pixels, and
// `every_shader_that_writes_the_world_grades_it_the_same_way` in
// `engine::grade` compares the copies -- the sky and the terrain have to
// meet at the fog's end, and two grades would draw that meeting as a line.
// `engine::grade` also carries the same arithmetic in Rust, which is what
// its tests hold to the numbers.
//
// Written for "сделай нормальную цветокоррекцию, игра слишком резкая", with
// Vintage Story and TerraFirmaCraft as the reference; what was taken from
// them is in `engine::grade`. In short: their greens lean olive and are
// never the green of a traffic light, their shadows are never black ink,
// their brightest surfaces do not clip to paper, and the light in their
// middle tones is a shade to the warm side.
//
// `GRADE` is a switch (`engine::opt::grade`, `PRIMITIVE_OPT_GRADE=0`), a
// constant compiled in so that a build without it is the shader that was
// there before, branch and all folded away.
const GRADE: bool = true;
const GRADE_LUMA: vec3<f32> = vec3<f32>(0.2126, 0.7152, 0.0722);
// How much of its saturation everything keeps. Not the place the colour
// went wrong -- that is the greens, below -- but a whole picture at full
// chroma was part of "резкая": every block edge a step in hue as well as
// in light. A tenth, and no more: at 0.88 the meadow already read as a
// print left in the sun.
const GRADE_SATURATION: f32 = 0.90;
// ...and how much a colour that is *mostly green* keeps. The turf at noon
// came out about (0.16, 0.42, 0.05) linear: green leading red by two and a
// half times, a hue no meadow has. Weighted by how far the green channel
// leads the other two, so stone, sand, skin and the sky pay only the plain
// number above.
//
// **Only a little more than everything else, on purpose.** Taking a green
// toward its own grey *adds blue* to it -- its blue is the channel furthest
// under the grey -- and the first try, at 0.74, turned the meadow mint
// rather than olive. The greens' softening is done by `GRADE_OLIVE`
// instead, which takes the lead away by raising red and leaves blue low.
const GRADE_FOLIAGE_SATURATION: f32 = 0.85;
// How far a leading green turns toward yellow: this share of its lead over
// red is given to red. The olive of a VS meadow and the sage of a TFC
// spruce wood, and it is the difference between grass and a green-painted
// floor: the turf's hue goes from about 102 degrees to about 86.
const GRADE_OLIVE: f32 = 0.28;
// The tone curve, `x (1 + k) / (x + k)` per channel and then `GRADE_GAIN`.
// One at one, a slope of `(1 + k) / k` at nought: the shadows come up a
// little, the middle a little and the top is eased -- a softer picture,
// with no `pow` in it. Five is about nine per cent more light at mid grey
// once the gain has taken its share back. Three was the first try and it
// was a washed print: every dark crown in a forest went grey.
const GRADE_CURVE: f32 = 5.0;
// What white comes out as. Under one so the brightest surface in a noon
// savanna stops a little short of paper -- the "too sharp" the owner named
// was as much the sand and the clouds clipping as anything.
const GRADE_GAIN: f32 = 0.94;
// The floor, in linear light: about five levels of 255 once the screen
// has encoded it, faintly warm. Black stays nearly black -- a cave is still
// a cave -- but the darkest pixel of a shaded face is not ink any more.
// Seven levels was tried and greyed the shade under every crown.
const GRADE_LIFT: vec3<f32> = vec3<f32>(0.0016, 0.0014, 0.0012);
// The warmth in the middle tones, as a share per channel at the peak of
// the middle. Peaks a third of the way up in linear light (two thirds on
// the screen) and is gone at both ends, so a white stays white and a
// night sky does not go brown.
const GRADE_WARM: vec3<f32> = vec3<f32>(0.04, 0.008, -0.035);

fn grade(colour: vec3<f32>) -> vec3<f32> {
    if (!GRADE) {
        return colour;
    }
    let c = max(colour, vec3<f32>(0.0));
    let luma = dot(c, GRADE_LUMA);
    let lead = c.g - max(c.r, c.b);
    let foliage = clamp(lead / (c.g + 1e-4) * 2.5, 0.0, 1.0);
    var g = mix(vec3<f32>(luma), c, mix(GRADE_SATURATION, GRADE_FOLIAGE_SATURATION, foliage));
    g.r = g.r + foliage * GRADE_OLIVE * max(g.g - g.r, 0.0);
    g = g * ((1.0 + GRADE_CURVE) * GRADE_GAIN) / (g + vec3<f32>(GRADE_CURVE));
    let l = clamp(dot(g, GRADE_LUMA), 0.0, 1.0);
    let rest = 1.0 - l;
    let middle = 6.75 * l * rest * rest;
    g = g * (vec3<f32>(1.0) + GRADE_WARM * middle);
    return GRADE_LIFT + g * (vec3<f32>(1.0) - GRADE_LIFT);
}
// ---- end of the shared grade ----

// **The shoulder**, past the Simple step: where the brightest channel
// passes `KNEE`, the colour is scaled down along its own hue toward a
// ceiling a hair over one.
//
// What it is for is the warm light. A sunlit face of sand under a golden
// key comes out around `(1.15, 0.97, 0.66)`, and the screen clips the red
// at one: what is drawn is *less* orange than what was lit, and the
// warmest surfaces in the world were the ones the warmth was taken out of.
// Scaling all three channels by the one ratio keeps the hue.
//
// Rejected: a filmic curve over the whole range (Reinhard, ACES). Both
// darken the middle of the picture to make room at the top, and this
// game's exposure is decided by numbers people argued over -- the night,
// the ambient floor -- which a curve under all of them would quietly move.
// Below the knee this is the identity, so none of them moves.
//
// A rational shoulder, `over * ROOM / (over + ROOM)`, which leaves the knee
// at the same slope of one and approaches the same kind of ceiling: the
// `exp` it replaced was a transcendental function on every bright pixel
// of a noon savanna, which is most of them.
const KNEE: f32 = 0.9;
const SHOULDER_ROOM: f32 = 0.15;

// ---- four ways a surface stops being a painted one ----
//
// **What "пластиково" names is not one fault.** The light in this file is
// already a warm key against a cool sky fill, with occlusion, a moonlit
// floor and a sunset in the fog. What was left is that *every material in
// the world behaved identically*: a perfect diffuser, returning the same
// colour in every direction, dry in a downpour, opaque from behind. Four
// small terms, each of them something one real material does and no other --
// water mirrors, wet ground darkens, a leaf passes light, and a thing that
// is not the world takes its ambient from the sky above it.
//
// **Every one is zero-able**, and `look_repro` compiles a copy with all four
// at nought to photograph the same seat before and after. They are constants
// and not settings on purpose: a player asked for the game not to look like
// plastic, not for a menu about it.

// **How much of the sky a water surface mirrors**, over Fresnel.
//
// Water is the one material in this game whose look the eye knows without
// being told, and it was a perfectly matte blue sheet -- which is a painted
// floor, exactly. Looked into from above water is a window and keeps its
// bed; looked along it is a mirror, and the Fresnel curve below carries the
// whole of that shape.
//
// **A ceiling, not a strength, and it is there because a sea has waves.**
// Schlick over a flat surface goes to one at the horizon, and a mirror of a
// noon sky is white: photographed on the beach of seed 32 at midday, the far
// half of the sea came out the colour of the haze over it and the water
// stopped being water. A real sea is rough at every scale, and the roughness
// is what stops the grazing reflection ever getting there -- every facet
// points somewhere else.
//
// **It was five and a half tenths and is now three**, and the player who
// asked for it put it exactly right: "от неба она голубая" -- the water
// was taking its colour from the sky instead of having one. Five and a
// half tenths is a reasonable ceiling for a *mirror*; it is far too much
// for a wash, and the far half of any open water in the game came out the
// pale blue of the haze over it. Three tenths still lays the horizon along
// the water at a grazing angle -- which is the shape the eye reads as a
// surface -- and leaves the near and middle field the water's own colour,
// which is now a colour and not a picture (see `water_body`).
//
// The sun's own glitter is not scaled with it: a highlight is a highlight
// and the complaint was never about the highlight.
//
// **Read now only by the water as it shipped** (`water_before.wgsl`, put
// back by `PRIMITIVE_OPT_WATER_LOOK=0`). The water lid's sky is Fresnel's
// whole share under `WATER_MIRROR`, and in its alpha -- the wash at three
// tenths with the bed showing through it was the "almost no reflection".
const WATER_SHEEN: f32 = 0.30;
// What water gives back at normal incidence -- the real number, and it
// matters: at nought a pond looked straight down into goes dead, and this is
// the faint sheen a still puddle has from directly above.
const WATER_F0: f32 = 0.02;
// **The sun's own glitter on it**, in a tight lobe round the mirror
// direction. Bright, because a specular highlight is brighter than the
// surface it sits on, and narrow -- the forty-eighth power -- so a low sun
// lays a path across a lake rather than a flare over half of it. At the
// twenty-fourth, which is where this started, the path was a soft white
// patch a third of the frame wide and read as a bloom rather than as the
// sun on water.
//
// **Its own ceiling now, and the number is the product of the two it used
// to be** (0.75 through `WATER_SHEEN` at 0.55): the sun's path on the
// water is exactly what it was measured to be, while the sky's wash came
// down by nearly half. See where it is used.
const WATER_GLITTER: f32 = 0.41;
// **How much of that the player asked for** (`water::Reflections`): 0 the
// horizon's colour by Fresnel, 1 the sky itself with the sun's glitter, 2
// the screen's ray over that, 3 the mirrored world over that. A constant
// `engine::opt::specialise` rewrites, as `GROUND_LOOK` is -- so the stock
// text is the desktop's picture, and a lower step is a shader the compiler
// has taken the unused arithmetic out of rather than a branch every water
// fragment pays to skip.
const WATER_REFLECT: u32 = 2u;

// **How high over the horizon the world is likely to stand** in a mirror
// nothing has looked into, as the sine of the angle: the Off and Sky steps,
// and a screen's ray that left the frame (`water_bank`). Open water's far
// shore stands a few degrees up; shallow water is shallow because its bank
// is near, and a marsh's trees stand all round it to a sixth of the sky.
// Under it the mirrored ray runs into the world rather than into the sky,
// which is the whole of "цвета неба" -- see the water lid.
const WATER_BANK_RISE: f32 = 0.08;
const WATER_BANK_RISE_NEAR: f32 = 0.15;
// **How bright the bank is against the haze over it**: the reeds and trunks
// and the dark under them, lit by the same sky, at about a fifth of the sky
// near the horizon -- a forest edge photographs at a sixth to a quarter of
// the sky beside it.
const WATER_BANK_SHADE: f32 = 0.22;
// ...and its hue: what stands round still water is mostly leaves, reeds and
// bark, an olive at the haze's own brightness. Grey would be a bank of
// stone; the haze's own blue was the sky again, darker.
const WATER_BANK_HUE: vec3<f32> = vec3<f32>(0.86, 1.0, 0.78);
// How far past the water the bank is taken to stand, in blocks, before the
// haze takes it: what keeps a marsh's bank dark a few blocks off and lets the
// far half of a sea mirror the haze, as the far bank does when it is there.
const WATER_BANK_BEYOND: f32 = 16.0;
// **The screen's ray** (`water_screen`), the Screen step and the Full step's
// fallback: its first step in blocks, how much each step grows by, and how
// many there are -- a quarter of a block at the water's edge, so a reed
// standing in it is met, and a hundred and fifty blocks by the last.
const SCREEN_FIRST: f32 = 0.25;
const SCREEN_GROWTH: f32 = 1.3;
const SCREEN_STEPS: i32 = 20;
// How far behind a surface on the screen a step may land and still be taken
// for meeting it, in blocks, at least: a ray that passes behind a trunk is
// not a reflection of the trunk.
const SCREEN_THICK: f32 = 0.75;
// How far in from the screen's edge the ray's find fades in, as a share of
// the screen: a reflection cut off at the frame's edge is a line drawn on the
// water, and fading it hands the edge to the sky under it.
const SCREEN_EDGE: f32 = 0.08;
// What a pixel of the world the screen's ray reads is taken to be when it
// is the sky: `reflection::SKY_DISTANCE`, which the copy writes there.
const SCREEN_SKY: f32 = 30000.0;
// How near the mirror's plane a lid must be to read the mirror, in blocks:
// the Full step mirrors one plane a frame (`reflection::plane_for`), and a
// pond on the hill over the lake is not on it -- it falls back to the ray.
const MIRROR_SLACK: f32 = 0.05;

// **What rain leaves on what it falls on**, as a multiplier over the albedo.
//
// A wet surface is much darker than the same surface dry: the film on it
// lets light in and gives less of it back. Three tenths is the order of it
// for soil and stone, and it is the answer a storm needs -- the light going
// grey while the ground does not change at all is the moment a world reads
// as painted rather than lit.
const WET_DARKEN: f32 = 0.70;

// **How brightly a leaf lit from behind glows.**
//
// A blade of grass and a birch leaf are thin enough that the sun goes
// through them, and the far side comes out the leaf's own colour at several
// times the brightness of the same leaf lit from the front. It is the
// loudest thing a real canopy does; without it a tree against a low sun is a
// green cut-out. Scaled by how green the texel already is, so this happens
// to foliage and costs stone a multiply by nought.
const LEAF_GLOW: f32 = 0.42;

// **How much of a model's ambient comes from the sky rather than from every
// direction at once.** See `model_openness`.
const MODEL_SKY_FILL: f32 = 0.7;

// **How much colour the air between the eye and a surface takes out of it**,
// at the far end of that curve.
//
// Photographed at noon over the forest at spawn, the trees a hundred blocks
// away were exactly as saturated and exactly as contrasty as the trunk an arm
// from the camera -- so the whole picture sat on one plane and read as a
// printed backdrop. That is the largest single thing the word "пластиково"
// was pointing at in the frame it was reported from, and it is not a
// lighting fault: the light was fine and the *air* was missing.
//
// **This is not the fog, and it must not become it.** The fog begins at three
// quarters of the render distance and finishes on the sky's exact colour, so
// the edge of the loaded world dissolves; that number is the player's and two
// other things agree with it. What air does is different and continuous: it
// scatters its own light in over the whole distance, and what the eye reads
// from it is that far things are *less saturated*, not that they are hidden.
// So this takes saturation only -- toward the sky's own hue at the surface's
// own brightness -- and it saturates at a third, which is depth rather than
// haze. A surface a hundred blocks off keeps three quarters of its colour and
// the fog, when it arrives, still finds the same picture it used to.
//
// **In blocks, not in a share of the render distance.** Air does not know how
// far a machine can draw, and a player who turns the distance up would
// otherwise find the middle of their world going flat again.
const AIR_DEPTH: f32 = 0.34;
// Where half of it has happened. Fifty-five blocks is about where a real
// hillside starts visibly losing its green, and it is inside the render
// distance of every machine this runs on -- a curve whose knee is past the
// far plane is a constant.
const AIR_HALF: f32 = 55.0;
// **How much of the sky's hue the air leaves out.** The air took a surface
// toward the sky's own colour at its brightness, and the sky's colour at
// noon is a clear blue: a forest eighty blocks off came out a bluish green
// and a grey cliff came out blue -- "то что в тумане выглядит часто
// голубым". The long path scatters every colour nearly alike, so most of
// the hue goes: toward a grey of the same weight, which `fill_color`
// already is at luminance one, so exposure still does not move.
const AIR_GREY: f32 = 0.6;
// **How much of the air's own light comes in with it**, as a share of
// `AIR_DEPTH`'s curve: toward the fog colour, so the middle distance goes
// paler as well as greyer.
//
// The note above says the air must keep luminance and must not become the
// fog, and for the saturation half that still holds. What it left out is
// the half the references are made of: a Vintage Story ridge two hundred
// blocks off is not only less green than the near one, it is *lighter* --
// the long path scatters sunlight in toward the eye -- and a far forest as
// dark as a near one is the second half of the cut-out look. A third of
// the air's share: at a hundred blocks about nine per cent of the way to
// the horizon's colour, well before the fog begins, and a ridge at the
// edge of a 24-chunk world a tenth. Only with the grade
// (`PRIMITIVE_OPT_GRADE=0` takes it away with the rest).
const AIR_LIGHT: f32 = 0.35;

fn shoulder(c: vec3<f32>) -> vec3<f32> {
    let peak = max(max(c.r, c.g), c.b);
    if (peak <= KNEE) {
        return c;
    }
    let over = peak - KNEE;
    let squeezed = KNEE + over * SHOULDER_ROOM / (over + SHOULDER_ROOM);
    return c * (squeezed / peak);
}

// How much a block's own shade varies from its neighbours', either way.
//
// **The second half of the fix.** A wall of stone is one image repeated
// a hundred times, and a hundred identical copies of anything read as a
// printed sheet rather than as a hundred rocks -- however good the
// image is. Real materials vary between one piece and the next, and the
// eye is extremely good at noticing when they do not.
//
// Two axes, because one was not enough and the wrong one. Brightness
// alone gives a wall of the same colour at slightly different volumes,
// which is the plastic problem in miniature; what a heap of real stone
// varies in is *temperature* -- some of it warmer, some cooler -- and
// that is the half the eye actually reads.
//
// The stone texture in this game is four greys with `r == g == b` (79,
// 67, 92, 85) and the grass is eight levels of one saturated green. Neither
// has a hue to vary on its own, so this is where it comes from.
//
// Deliberately small. At two per cent it does nothing; past about eight
// the wall goes blotchy and the variation becomes the pattern.
// **The torch in the player's own hand**, in the same light levels the
// chunk map is baked in.
//
// It is the one light in this game that is not a cell of the world.
// Every other lamp pours into the chunk light map, which is baked per
// block and re-flooded when a block changes -- exactly right for a lamp
// that stays where it is put, and useless for one that walks. A carried
// light cannot live there at all: it has no cell, it moves every frame,
// and re-flooding the map at sixty hertz around a walking player would
// be the whole lighting engine run as a per-frame cost.
//
// So it is not lit *from* anywhere: it falls off with the distance from
// the camera, which is already on this vertex for the fog. That is a lie
// about geometry -- a wall between the player and a corner does not
// shadow it -- and it is the right lie: what a torch actually does for a
// player is show them the few blocks they are standing among, and those
// are the blocks with nothing between.
//
// **One level per block, which is the rule the light map itself
// propagates by**, so a torch of emission twelve carried in the hand
// reaches exactly as far as the same torch would if it could be set in
// the wall. The first draft was an inverse square with the emission as
// a fraction, and it was wrong by a factor of four at arm's length and
// by everything at six blocks: photographed at night, the ground under
// the player came out eight per cent brighter than with no torch at
// all. A light nobody can see is not a light.
//
// `texture_params.z` is the emission, in levels, and it is zero
// whenever nothing is alight -- which is nearly always, and this then
// costs one subtract and one clamp.
fn carried_level(view_distance: f32) -> f32 {
    return max(globals.texture_params.z - view_distance, 0.0) / LIGHT_LEVELS;
}

/// How many steps of light there are, matching `types::MAX_LIGHT`.
const LIGHT_LEVELS: f32 = 15.0;

const BLOCK_VARIATION: f32 = 0.055;
/// ...and how far the warm/cool drift goes, which is the half that
/// stops it being a brightness knob.
const BLOCK_TEMPERATURE: f32 = 0.035;

// A hash of a block's position, in 0..1.
//
// Integer arithmetic rather than the usual `fract(sin(dot(...)))`: that
// idiom depends on the precision of `sin` at huge arguments, which is
// not specified and differs between drivers -- so the same wall would
// be mottled differently on two machines, and on some of them would
// band visibly.
fn block_hash(cell: vec3<i32>) -> f32 {
    var h = u32(cell.x) * 73856093u ^ u32(cell.y) * 19349663u ^ u32(cell.z) * 83492791u;
    h = h ^ (h >> 13u);
    h = h * 1274126177u;
    h = h ^ (h >> 16u);
    return f32(h & 0xffffffu) / f32(0xffffffu);
}

// Must match `mesh::TRANSLUCENT_BIT`.
const TRANSLUCENT_BIT: u32 = 8192u;
// Must match `mesh::MOTTLED_BIT`.
const MOTTLED_BIT: u32 = 16384u;
// **This face looks up**, worked out in the vertex stage from the normal it
// already builds and carried in the spare bottom of the `mottled` slot.
//
// Not from mesh.rs: that word arrives holding `MOTTLED_BIT` and nothing below
// it, and a flag the fragment stage wants and the vertex stage can answer for
// free has no business costing a bit in the vertex format. What wants it is
// the water sheen, which is a property of a horizontal surface and would be
// nonsense on the cut side of a column.
//
// **Why not the depth byte, which was tried.** Only the top face carries a
// depth past one, so `water_depth > 1.0` looked like a test for "is the lid"
// -- and it is the wrong way round: a *side* also carries one, and so does
// the lid of every pond and every flooded footprint a block deep. On the
// beach of seed 32 that condition put the sheen on the open sea and left it
// off every inch of the shore, which is the water a player is actually
// standing in.
const UPWARD_BIT: u32 = 1u;
// **This fragment is foliage**, set beside it and for the same reason: the
// leaf glow needs to know, and greenness alone does not say so.
//
// A skin, a garment and a dropped stack all come through `shade_lit` with a
// white tint and a `shade_cell` of nought -- the models have no cell, they
// never needed one -- so a green shirt would have been lit from behind by a
// ray computed from the origin of the frame. Which is a lamp nobody can see,
// and the last time this game had one of those it was a bug report.
const FOLIAGE_BIT: u32 = 2u;
// Must match `mesh::CHIPPED_BIT`: the cut face of a part-dug block. Only
// ever set beside `FINE_UV_BIT`, and handed to the fragment in the
// `mottled` slot beside `MOTTLED_BIT` -- see `chip_shade`.
const CHIPPED_BIT: u32 = 268435456u;
// **The chip picture**, a row a number and two bits a texel from the left:
// 0 the stone as it was, 1 a groove, 2 a fresh edge, 3 a pit. Drawn in
// `mesh::CHIP_MARKS`, which is the copy to edit; a test holds this one to it.
//
// A private variable rather than a `const` array because it is indexed by
// the texel under the fragment, and a runtime index into a value array is
// what naga turned away in the shaders this was tried in.
var<private> CHIP_ROWS: array<u32, 16> = array<u32, 16>(
    134217856u,
    100860000u,
    150995520u,
    67109120u,
    402654720u,
    268960780u,
    537273344u,
    69632u,
    50487328u,
    16408u,
    134217872u,
    101449792u,
    150995328u,
    16908544u,
    33655040u,
    17408u
);
// What each code does to the light: a groove is in its own shadow, a fresh
// edge is paler than the weathered face round it, and a pit is the darkest.
// Chosen on the pictures themselves, the marks laid over every rock and
// soil at these numbers: at a quarter darker they vanished into a speckled
// stone like gneiss, and much past a third darker the face stops being the
// same rock with marks on it and becomes a different, darker block.
const CHIP_GROOVE: f32 = 0.68;
const CHIP_EDGE: f32 = 1.16;
const CHIP_PIT: f32 = 0.56;

// How the light on a fresh-cut face is changed by the chip picture at `uv`:
// the texel of `CHIP_ROWS` under the fragment, on the same sixteen-texel grid
// as the stone's own picture, so a groove is one texel of the stone and not
// a line drawn across it.
fn chip_shade(uv: vec2<f32>) -> f32 {
    let texel = vec2<u32>(clamp(floor(fract(uv) * 16.0), vec2<f32>(0.0), vec2<f32>(15.0)));
    let code = (CHIP_ROWS[texel.y] >> (texel.x * 2u)) & 3u;
    if (code == 1u) {
        return CHIP_GROOVE;
    }
    if (code == 2u) {
        return CHIP_EDGE;
    }
    if (code == 3u) {
        return CHIP_PIT;
    }
    return 1.0;
}
// Texels below this are thrown away rather than drawn. 0.5 is the usual
// choice: the leaf textures are 0 or 255, so anything in between only
// comes from filtering at the texel edges.
const ALPHA_CUTOFF: f32 = 0.5;
// How much of what is behind it a block of water hides, seen at a
// glancing angle. See `WATER_ALPHA_OVERHEAD` for straight down.
const WATER_ALPHA: f32 = 0.72;

// **...and seen from straight above.** A surface reflects the sky at a
// glancing angle and lets the eye through when looked into, and a pond
// looked down into from its bank shows its bed better than the same pond
// from across it. One number for both was a lid that hid a reef three
// blocks down exactly as well from a boat as from the shore. Mixed in
// with the fourth power of the steepness, so it is the overhead view
// that clears and anything flatter than about forty-five degrees keeps
// within a few hundredths of `WATER_ALPHA`.
const WATER_ALPHA_OVERHEAD: f32 = 0.54;

// The flattest a ray through the surface is taken to be, as the sine of
// its angle below the horizon. Only there so the path length below has
// a ceiling: at this and flatter, a block of depth is twenty of water.
const WATER_GRAZE: f32 = 0.05;

// **How fast the sea closes over its own bed, per block of depth.**
//
// The alpha above used to be the whole story: one number, applied to
// every water fragment in the world, so ten blocks of ocean hid what
// was under them exactly as poorly as a puddle. That is the bug a
// player photographed and described as white noise -- and it was not
// noise, it was the sea bed.
//
// Why the bed is *speckled* rather than merely visible: skylight lost
// three levels for every block of water it crossed (water's
// `light_opacity` was 2, and every step costs one more; it is two a
// block now, see water's row in blocks.rs), so a bed that
// shelves away gently comes out in hard brightness terraces, one per
// block of depth. Seen from a beach at a grazing angle those terraces
// are one and two pixels tall, and through a 28% window they read as
// light dots and short horizontal dashes strewn over dark blue --
// thicker toward the horizon, because perspective packs more of them
// into every pixel, and twinkling whenever the camera turns, because
// nothing here is anti-aliased and a one-pixel feature is decided by
// which side of a pixel centre it falls on.
//
// So the window closes with depth, which is what water actually does.
// The constants the submerged camera already uses (`absorb`, `murk`
// further down) are the same physics from the other side of the
// surface; this is that view from above, expressed in the one channel
// a single blended pass has.
//
// The number is measured rather than chosen. On the beach of world
// `12345`, standing on the headland at (140, 41, 80) and looking down
// the shelf, the light thrown up by the bed was 142 levels of
// luminance above the water's own median -- which is the same 142 an
// earlier investigation measured and could not account for. Opaque
// water leaves 14. At 0.30 per block the figure is 72; at 0.55 it is
// 52, and what is left of it is the shoreline, which is supposed to
// show its sand.
//
// The fade is measured from the *first* cell, so a one-block puddle is
// exactly as clear as it always was: `alpha` is `WATER_ALPHA` at depth
// 1. That matters more than it sounds. Shallow water reading as
// shallow is what tells a player how deep it is before they walk in,
// and a steeper curve that started at zero would turn every pond to
// slate to cure a fault that only the open sea has.
//
// **Per block of water the ray crosses, not per block of depth.** At
// 0.55 per block of depth a reef five blocks down let three per cent of
// itself through when looked at from straight above, which is a sea
// that shows nothing: a player on a boat over a tropical reef saw the
// water's texture and no reef (measured by
// `how_much_of_the_bed_shows_through_the_sea`). But the specks were a
// *grazing* fault -- terraces one or two pixels tall far out from a
// beach -- and a ray at a grazing angle crosses many blocks of water for
// every block of depth. Dividing by the steepness is that path, and it
// takes the two complaints apart instead of trading one for the other:
// 0.08 per block of path is the old 0.55 per block of depth at about
// eight degrees below the horizon, closes the sea harder than before
// anywhere flatter -- where the terraces were -- and opens it looking
// down into it. The light that reaches the bed is the other half of
// seeing a reef, and is `light_opacity` of water in the shared crate.
const WATER_DEPTH_FADE: f32 = 0.08;

// **How much of the light crossing a block of water is lost to it**, as
// an e-fold rate per block of the path the eye's ray takes from the lid to
// the bed (the water lid in `shade_lit_sky`). `WATER_DEPTH_FADE` above is
// what the water before it closes its window with, and still what a lid
// with the reflections turned off does.
//
// Three quarters a fold: a puddle looked straight down into keeps nearly
// half its sand, two blocks of shallows a fifth, and from a standing eye a
// few paces off -- a path three or four times the depth -- a tenth at most,
// which reads as a tinted bed and not as glass. Five blocks down is gone
// from any angle, which is where a lake goes dark. The old window's numbers
// for the same places were a half, two fifths and a quarter, and a fifth of
// the bed under ten blocks of sea.
//
// **Not half, which was tried first.** The bed comes through the blend at
// its own colour -- a single blended pass has one alpha, and the red the
// water should take out of the light from the sand it cannot take -- so a
// third of a grey gravel shelf under a blue lid is a lavender lid, and on
// the bank of seed 1337 the shallows at a half read exactly that way. The
// palette already carries what a bed gives a shallow (`WATER_SHOAL`: brighter
// and greener over the first five cells), so the share of the bed itself can
// be the smaller one.
const WATER_EXTINCTION: f32 = 0.75;
// **The most of the sky a lid gives back**, at the horizon, as a share of
// what Fresnel says. A flat mirror goes to one along its own plane; a lake
// has waves, and every facet turned away from the eye shows it the water
// instead -- and a lid that was all sky at the far shore drew the far half
// of every lake as a band of haze (`WATER_SHEEN` says when). So four fifths:
// the far water is mostly sky, as it is, and never only sky.
const WATER_MIRROR: f32 = 0.8;
// How far up the sky a wavelet sends the eye, as the sine of an angle
// added to the mirrored ray's. The overhead blue starts seven degrees up
// (`fs_sky`), and a flat mirror looked along from a bank sees only the
// haze under it -- which is the "almost no reflection" of the report, a
// white sky on a pale lake. The slopes of the ripple are some degrees, so
// the eye along the water meets the sky's own blue, as it does.
const WATER_RIPPLE_LIFT: f32 = 0.08;
// **How much of the light on the lid the water's own colour is lit by.**
//
// The lid is lit as the top of a block is, the sun's beam and all, and
// what the water gives back is not a surface's diffuse light: it is light
// that went in through the surface, was scattered by the column and came
// back out through it, losing a share each way. Fifteen per cent of that
// is the order of it, and it is the difference between a sea that reads as
// a body of water under its sky and one that reads as a blue floor -- the
// "светлая" of the report, measured off the noon bank at 108/129/155 of 255
// with the whole of the light, and 96/120/149 with this and the extinction
// above (the water as it shipped: 103/123/147).
const WATER_BODY_LIGHT: f32 = 0.85;
// **The sun's path, as a share over `WATER_GLITTER`**, on the water lid
// as it is now. The glitter was tuned while it was blended at the old
// alpha -- three quarters of it reached the screen -- and against a sky
// mixed in at three tenths; over a lid whose sky is now Fresnel's whole
// share the same number left a sunset with no road across the water, only
// the haze's soft patch beside it.
const WATER_SUN_PATH: f32 = 3.0;

// **Water is a flat surface here, on purpose.**
//
// It reflected the sky for a while: Fresnel against the horizon
// colour, two crossing wavelets tilting the normal, and the sun
// scattered into glitter on the ripple. It read well and it cost
// about 0.05 ms of the water pass -- and it went, because the game
// asked for it to go. What is left is what a lake was before: a
// translucent surface with its own texture and its own depth tint,
// which is also the one thing on the screen that never argues with
// the night being dark.
//
// If it comes back, it comes back whole: the reflectance belongs in
// the alpha as well as in the colour, or the far end of a lake is a
// mirror you can see the sand through.

// Texel-snapped texture coordinates.
//
// Anisotropic filtering is only legal in wgpu when *every* filter mode
// is linear, magnification included -- and linear magnification turns
// 16x16 pixel art into a smear the moment you stand next to a block.
//
// So the coordinate is fixed rather than the sampler. Inside a texel the
// UV is pulled to that texel's centre; only across the boundary between
// two texels is it allowed to ramp, and the ramp is exactly one pixel
// wide in screen space (`fwidth`). Under magnification that reproduces
// nearest-neighbour with an antialiased edge; under minification the
// ramp covers whole texels and the sampler does its ordinary filtered,
// mipmapped, anisotropic work -- which is where the shimmer this exists
// to remove actually is.
//
// `ramp` -- one screen pixel measured in texels -- is passed in rather
// than taken here, and that is not a matter of taste. It used to come
// from `fwidth`, which is a derivative, and a derivative may only be
// taken in uniform control flow. Handing it in lets the caller skip this
// whole function on the fragments that provably do not need it (see
// `sample_block`), which is most of the screen.
fn crisp_uv(uv: vec2<f32>, resolution: f32, ramp: vec2<f32>) -> vec2<f32> {
    if (resolution <= 0.0) {
        return uv;
    }
    let texel = uv * resolution;

    // The seam is the *boundary* between two texels -- an integer -- and
    // that is what everything is measured from.
    //
    // Getting this backwards is subtle and total. Measuring from the
    // texel *centre* (`floor(texel) + 0.5`) and pushing away from it
    // lands every sample on a boundary, where a linear filter returns a
    // 50/50 blend of the two texels either side. That is not a slightly
    // soft image, it is every texture in the game permanently blurred,
    // and it looks exactly like the filtering the snapping was supposed
    // to defeat.
    let seam = floor(texel + 0.5);
    let offset = texel - seam;

    // Pushed away from the seam to the nearest texel centre, except
    // within one screen pixel of the seam, where it ramps across. Under
    // magnification that is nearest-neighbour with an antialiased edge.
    let snapped = seam + clamp(offset / ramp, vec2<f32>(-0.5), vec2<f32>(0.5));
    return snapped / resolution;
}

// **The four ablations, and why they are constants.**
//
// A phone said that shading, not geometry, is where the solid pass goes:
// `PRIMITIVE_SPECKS=1` replaces this whole fragment shader with one flat
// colour a face and took the pass from 14.08 ms to 5.87 at the same 255
// thousand triangles. That is 8.2 ms of per-fragment work and no way to
// tell which part of it is which -- so each part gets a switch that takes
// it away, and the device prices them one at a time. See `engine::opt`.
//
// **Constants rather than uniforms**, the way `MIP_BIAS` and the lighting
// step are: a `false` here is dead code before the driver sees it, so a
// build with no switch set compiles to exactly the shader that was here
// before, and a build with one set is not paying for a branch on top of
// the thing it is measuring.
//
// Each of these makes the picture wrong on purpose. They are instruments,
// not settings, and nothing in the game turns them on.
//
// **`SKIP_TEXTURE` reaches the two plain entry points and not the shadowed
// pair.** `fs_solid_shadowed` and `fs_cutout_shadowed` still fetch, because
// the device this was written for draws with shadows off -- its stage line
// reads `shadow 0.000` -- and a second pair of branches would be two more
// places for the instrument to disagree with itself. The other three
// ablations live in `shade_lit_sky`, which every entry point goes through,
// so they apply either way. A run with shadows on is measuring a different
// frame in any case.
const SKIP_TEXTURE: bool = false;
const SKIP_MOTTLE: bool = false;
const SKIP_LIGHT: bool = false;
const SKIP_FOG: bool = false;

// **The one that reads everything and computes almost nothing.**
//
// `SKIP_LIGHT` takes the light's arithmetic away *and* the varyings it
// read: four of the ten this shader carries stop being interpolated, and
// the driver drops the vertex work that fed them. So its 2.63 ms on an
// Adreno 710 is two costs in a trench coat, and nothing so far can tell
// them apart -- which matters, because the cures are opposite. If the
// arithmetic is the cost, fold it; if the interpolation is, the answer is
// to pack ten locations into six and no amount of folding will help.
//
// This reads every value the real light reads -- the sky level, the block
// level, the occlusion, the face's share of the beam -- and spends about a
// tenth of the operations on them. Set beside `SKIP_LIGHT`:
//
// * near `SKIP_LIGHT`, and the cost is arithmetic;
// * near a stock frame, and the cost is the varyings.
const CHEAP_LIGHT: bool = false;

// What a fragment wears when `SKIP_TEXTURE` takes its picture away.
//
// Mid grey and fully opaque: the cut-out's `discard` reads this alpha, so
// anything under one would throw the leaves away and measure a smaller
// scene rather than a cheaper one. The colour is the rough mean of the
// atlas so the frame still reads as a world and a screenshot of the
// ablation is worth looking at.
const FLAT_ALBEDO: vec4<f32> = vec4<f32>(0.42, 0.40, 0.36, 1.0);

// **How much the decal nudge is multiplied by**, for a depth buffer with
// fewer bits than the one these numbers were chosen against.
//
// `DECAL_DEPTH` is 9.5e-7 of clip depth, which a 32-bit float buffer
// resolves with room to spare and a 16-bit one cannot see at all: at 16
// bits a step is about 1.5e-5, so every decal would sink into the ground
// it is drawn on and z-fight with it. `engine::opt::depth16` rewrites
// this line when it takes the buffer down, and the price is a decal
// standing further off its surface -- visible at a grazing angle, which
// is why the smaller buffer is an experiment and not the default.
const DECAL_SCALE: f32 = 1.0;

// **How many mip levels sharper the terrain is fetched.**
//
// Nought is the game's own picture and the line below is the one
// `engine::opt::specialise` rewrites when `PRIMITIVE_OPT_MIP_BIAS` names
// a number -- the same mechanism the lighting step uses, and for the same
// reason: it cannot change while the game runs, so a uniform read per
// fragment would carry a constant across the whole screen for nothing.
//
// It exists because of what a phone photographed at anisotropy 1. With no
// anisotropic taps the hardware picks one level from the *longer* of the
// two derivatives, so ground running away from the eye is fetched from a
// level far coarser than its short axis needs -- and with `Nearest`
// between levels there is nothing to soften where one ends. Half a level
// is roughly what the missing anisotropy costs a surface at 45 degrees.
// See `engine::opt::mip_bias` for the range and for why it is a dial.
//
// A constant, so the branch below folds away: a build without the switch
// compiles to the single `textureSample` that was here before.
const MIP_BIAS: f32 = 0.0;

// The plain fetch, and the mip bias if there is one.
//
// A function of its own rather than two lines inside `sample_block`, and
// the reason is the shape of the statement: `engine::opt` rewrites the
// constant, but `renderer`'s own ablation tool
// (`where_the_sampling_seams_come_from`) rewrites the *line* that fetches,
// and a call it can replace whole is what keeps that tool working. The
// condition is a module constant, so it is uniform by construction --
// which is what makes `textureSample`, legal only in uniform control flow,
// legal inside it -- and one of the two arms is dead before the driver
// ever sees it.
fn plain_fetch(uv: vec2<f32>, layer: i32) -> vec4<f32> {
    if (MIP_BIAS == 0.0) {
        return textureSample(block_textures, block_sampler, uv, layer);
    }
    return textureSampleBias(block_textures, block_sampler, uv, layer, MIP_BIAS);
}

// Samples a block texture with the snapped coordinate but the *original*
// gradients.
//
// This split is not optional, and getting it wrong is what made every
// texture in the game blurry and cost a large slice of the frame rate.
//
// `textureSample` derives the mip level from the derivative of whatever
// coordinate it is handed. The snapped coordinate is deliberately flat
// inside a texel and near-vertical at the boundary between two, so its
// derivative is nonsense: almost zero across most of a face and enormous
// along the seams. Fed to the mip selector that reads as "this fragment
// covers a huge area", so the hardware fetches from the smallest mip it
// has -- a 1x1 average of the whole texture. Hence the blur. And because
// neighbouring fragments then disagree wildly about which level to read,
// the texture cache misses on nearly every fetch, which is where the
// frame rate went.
//
// `textureSampleGrad` takes the gradients explicitly, so the mip level
// comes from the real UV while the fetch position comes from the snapped
// one. Crisp up close, correctly filtered at distance.
fn sample_block(uv: vec2<f32>, named: u32) -> vec4<f32> {
    let layer = animated(named);
    let resolution = globals.texture_params.x;

    // **Taken unconditionally, and that is the whole trick.**
    //
    // `textureSample` works out its own gradients from the pixel quad,
    // which the language only permits in uniform control flow -- so it
    // cannot be tucked inside the branch below. Hoisted up here it is
    // legal, and on every fragment that turns out to be minified it is
    // also the entire answer.
    //
    // That matters because the explicit-gradient form is not merely a
    // different spelling. Handing the gradients in by hand switches off
    // the hardware that derives them, and on this class of GPU that is
    // a materially slower instruction -- which the stage breakdown puts
    // at about two thirds of the frame, in a shader that measurement
    // shows is not limited by texture fetches at all (sixteen
    // anisotropic taps cost the same as one). The instruction was the
    // cost, not the taps, and it was being paid on every pixel of
    // terrain to serve the handful that are close enough to need it.
    let plain = plain_fetch(uv, i32(layer));

    // Filtering off: the sampler is nearest and there are no mips in
    // play, so the coordinate needs no fixing. The branch is on a
    // uniform, so it costs nothing.
    if (resolution <= 0.0) {
        return plain;
    }

    let ddx = dpdx(uv);
    let ddy = dpdy(uv);

    // The pixel's extent along each texture axis, in texels, the cheap way:
    // the same expression as `cell_footprint`, so the compiler keeps one.
    let across = (abs(ddx) + abs(ddy)) * resolution;

    // **Snapping is a magnification trick, and most of the screen is
    // minified.**
    //
    // Once a texel is smaller than a pixel the ramp spans whole texels,
    // the clamp stops clamping, and `crisp_uv` provably returns the
    // coordinate it was handed. An unsnapped coordinate sampled with its
    // own gradients is exactly what `textureSample` already computed --
    // the same position, the same mip, the same answer -- so the
    // expensive call has nothing left to contribute and the cheap one
    // taken above is returned instead.
    //
    // The branch is safe: `textureSampleGrad` is handed its gradients
    // explicitly and so is legal in non-uniform control flow, which is
    // precisely what `textureSample` would not have been.
    //
    // **Both axes, and past the square root of two.** It used to leave on
    // `max(ramp) >= 1`: a face minified along one texture axis and still
    // magnified along the other went to the plain bilinear fetch unsnapped
    // across the axis where a texel is still wider than a pixel. And the
    // threshold is on the cheap extent, which is up to `sqrt(2)` longer
    // than the ramp below; leaving at one would send a band of fragments
    // whose ramp is still under a texel to the unsnapped fetch.
    if (min(across.x, across.y) >= 1.4143) {
        return plain;
    }

    // One screen pixel measured in texels *across a seam*. A seam is a line
    // of constant u (or v), and the distance from it in pixels is the
    // coordinate over the length of its gradient -- so the ramp is that
    // length, not the sum of the two derivatives. The sum is the same on a
    // face square to the screen and up to `sqrt(2)` wider on one turned
    // off it -- which is every face a player looks at from anywhere but
    // straight down a row of blocks -- and at anisotropy 4 and 16 every
    // texel edge was drawn a pixel and a half soft where the unfiltered
    // sampler draws it hard: "с анизотропией текстуры мыльные". Guarded
    // because a face seen exactly edge-on gives a derivative of zero.
    let ramp = max(sqrt(ddx * ddx + ddy * ddy) * resolution, vec2<f32>(1e-5));
    // And an axis already minified is handed back unchanged rather than
    // squeezed: `offset / ramp` with a ramp over one texel pulls the sample
    // *toward* the seam, a blend of the two texels either side of it.
    let snapped = crisp_uv(uv, resolution, min(ramp, vec2<f32>(1.0)));
    // **A magnified axis is handed to the sampler with no extent.** The
    // snap has already chosen the texel along it and ramped the one-pixel
    // seam; the pixel's real footprint along that axis only tells an
    // anisotropic sampler to spread its taps around the snapped point --
    // half a pixel either side of it, into the neighbouring texel -- and
    // to blend each tap bilinearly. That undid the snap: every texel edge
    // up close came out two or three pixels soft at anisotropy 4 and 16
    // and hard at 1, the other half of "с анизотропией мыльно". Zeroing
    // only the magnified axis leaves the level and the tap count of a
    // minified one exactly as they were: the level is chosen from the
    // longer axis over the tap limit, which is still the minified one,
    // and on a face magnified both ways the level was the full-size
    // picture already.
    let spread = select(vec2<f32>(1.0), vec2<f32>(0.0), ramp < vec2<f32>(1.0));
    return textureSampleGrad(block_textures, block_sampler, snapped, i32(layer), ddx * spread, ddy * spread);
}

// **A cut-out picture ends at the top of its quad, and the sampler does not
// know it.** The sampler repeats, because a merged face tiles its picture
// across the cells it covers; so a fetch at the very top of a plant's plane
// -- `v` a hair above zero -- filters across that edge into the bottom row of
// the same picture, which is the opaque foot of the stems. Each of a tuft's
// two crossed planes kept a line of it along its top, and from above the pair
// drew a small cross over every tuft, flower, crop and flame: "над креста
// образными объектами по типу травы или огня есть какой то крестик который мы
// чинили но не починили". `centroid` on the interpolated UV was that first
// repair, and it closed the other way the edge reaches the foot -- a sample
// taken outside the triangle -- not this one. `cross_top_repro` takes the two
// apart.
//
// **Held down at the top edge only, and by no more than two texels.** Magnified
// that is half a texel, the centre of the top row, which `crisp_uv` then never
// ramps past; minified, half the footprint plus the level's own reach. Every
// other edge was left to wrap: the sides and the bottom of a plant meet
// transparent columns and rows across the wrap, and on a merged leaf face an
// edge inside the quad is a seam the repeat is there to tile over. The cap
// is the rejected alternative's lesson: the control in `cross_top_repro`
// clamped every edge by the whole footprint, which far off is half the
// picture, and flattened the top half of every distant leaf face to keep a
// line nobody can see at that distance.
//
// No branch, so `sample_block`'s derivatives stay in uniform control flow.
fn sample_cutout(uv: vec2<f32>, named: u32) -> vec4<f32> {
    // **The picture's own size, never `texture_params.x`.** That uniform is
    // the resolution only while filtering is on and zero with anisotropy
    // off -- it is `sample_block`'s switch, not a measurement. Read here as
    // `max(.., 1.0)` it made a texel the whole picture: the reach below came
    // out at half a picture or more, every fetch in the top half of a plant
    // was held on its middle row, and with anisotropy off each tuft, flower,
    // flame and campfire was drawn as solid vertical stripes of one row
    // stretched up the plane ("при отключении анизотропной фильтрации
    // растения, огонь и костры ломаются"). `aniso_repro` photographs it.
    let resolution = f32(textureDimensions(block_textures).x);
    let ddx = dpdx(uv);
    let ddy = dpdy(uv);
    let lx = length(ddx);
    let ly = length(ddy);
    let footprint = max(min(lx, ly), max(lx, ly) / 16.0);
    let reach = min(0.5 * (abs(ddx.y) + abs(ddy.y)) + max(0.5 / resolution, footprint), 2.0 / resolution);
    let held = vec2<f32>(uv.x, max(uv.y, reach));
    let filtered = sample_block(held, named);
    // **Magnified, the cut-out is the texel under the fragment's alpha, not
    // the filtered one.** `crisp_uv` ramps across the pixel at a seam, which
    // along a straight edge crosses one half exactly on the seam -- the same
    // edge either way -- but at a corner it blends four texels, and inside
    // the one opaque texel of a convex corner the blend is a quarter plus a
    // bit, under the cut-off: a fragment a third of a pixel inside the
    // picture was thrown away. On a leaf that is a corner shaved by a
    // fraction of a pixel. On a stone lying on the ground (`engine::relief`)
    // there is nothing behind its top but the ground under it, and it was a
    // pixel of grass in the middle of a stick -- found in `relief_repro`'s
    // `where_the_seams_on_a_stone_come_from`, where this alone took those
    // out. Minified the filtered alpha stands: the ramp covers whole texels
    // there and the mip chain is what keeps a distant canopy from sparkling.
    // `textureLoad` takes no derivative, so it is legal past nothing and
    // costs one fetch on the near fragments of a cut-out.
    let ramp = (abs(ddx) + abs(ddy)) * resolution;
    // **Behind the branch, not behind a `select`.** `select` is a value and
    // both of its arms are evaluated, so the fetch below was taken on every
    // cut-out fragment in the frame and thrown away on the minified ones --
    // which is most of a canopy and every distant tuft. `textureLoad` takes
    // no derivative, so it is legal in non-uniform control flow and the
    // branch is allowed where `textureSampleGrad`'s would not be. The
    // answer is unchanged to the byte; what changes is one fetch a fragment
    // on the far two thirds of the foliage.
    var alpha = filtered.a;
    if (max(ramp.x, ramp.y) < 1.0) {
        let size = vec2<f32>(textureDimensions(block_textures).xy);
        alpha = textureLoad(
            block_textures,
            vec2<i32>(clamp(fract(held) * size, vec2<f32>(0.0), size - 1.0)),
            i32(animated(named)),
            0,
        ).a;
    }
    return vec4<f32>(filtered.rgb, alpha);
}

// How much of the sun a face turned along `normal` catches, 0.35..1.
//
// Half-lambert: a face turned away from the sun goes dim, not black, which
// is what you want when the only other light source is ambient.
//
// **Below the horizon the beam has no direction, and it is taken away.**
// The sun's direction is a vector through the world, and nothing stopped it
// when the sun set: from dusk to dawn the light travelled *up*, so the faces
// that caught it were the ones looking down and the ones looking at a sun
// already under the hills. Measured through this shader, one face direction
// at a time (`what_the_night_looks_like_up_close`): half an hour of game time
// after sunset the walls facing where the sun went down were lit as brightly
// as the open ground in front of them, and in a forest more than twice as
// brightly as the floor under the crowns -- walls glowing at a sun nobody
// could see, and every block edge where one met the dusk drawn as a line.
// That is the report of a night "too harsh, with the corners showing". Taken
// away, those walls lose a quarter to two fifths of their light, the step
// between neighbouring pixels -- how hard the edges are -- falls by twelve to
// twenty per cent looking toward the lost sun, and the frame comes out a per
// cent or two darker rather than lighter. Midnight was barely touched: by
// then the faces that look down see too little sky for the beam to matter.
//
// So as the sun goes under, every face's share of the beam comes down to the
// floor it already had facing away, over the first `NIGHT_FLAT_BY` of the
// sun's drop -- nothing at the moment of sunset, so the evening does not
// jump. **The floor, and not an average of the faces**: no face is given
// more light than it had, so the night cannot come out brighter anywhere,
// and what comes down is only what a sun under the world was lighting. What
// the night keeps -- the dusk's `sun.w`, the sky fill, the ambient floor --
// is untouched and the same from every direction, which is what light from
// a dark sky is.
//
// Rejected: mirroring the sun above the horizon as a moon. It keeps the
// shape a lit face gives -- and it is a directional light at night that was
// never there, which lights every top face with the full beam -- by this
// shader's own constants, open ground at midnight 1.6 times as bright as it
// is, for a player who has asked twice for the night to be darker.
const NIGHT_FLAT_BY: f32 = 0.1;

fn half_lambert(normal: vec3<f32>) -> f32 {
    var facing = max(dot(normal, -globals.sun.xyz), 0.0);
    // Vivid cuts the split sharper: see `VIVID_SHARPEN`.
    if (VIVID) {
        facing = min(facing * VIVID_SHARPEN, 1.0);
    }
    let lit = facing * (1.0 - LAMBERT_FLOOR) + LAMBERT_FLOOR;
    // `sun.y` turns positive as the light starts travelling upward: the sun
    // is under the world.
    return mix(lit, LAMBERT_FLOOR, smoothstep(0.0, NIGHT_FLAT_BY, globals.sun.y));
}

// **How much of the ambient a point on a model gets, by the way it faces.**
//
// A chunk's vertices carry occlusion the mesher counted from the blocks
// round each corner. A model's carry three -- fully open -- on every vertex
// of every box, because there are no blocks to count: so an animal is a set
// of cuboids every face of which takes the same fill, its belly as bright as
// its back, and that is precisely what the word "пластиково" names. A toy,
// moulded in one colour, with the light painted on.
//
// What is missing is not detail, it is the *sky*. Ambient light comes from
// above: a surface turned up sees the whole of it, one turned down sees the
// ground and sees much less. That is one component of the normal the vertex
// already carries, and it rounds a box without bevelling it.
//
// **Handed through the occlusion slot** rather than added as a term of its
// own, because it is the same quantity -- how much of the ambient reaches
// here -- and the fragment already squares it, clamps it and scales it by
// the player's own ambient-occlusion setting. No interpolant, no uniform,
// and it follows a limb as it swings, because the normal does.
//
// Multiplied into whatever occlusion the caller had, so anything that ever
// learns to count its own keeps it.
fn model_openness(normal_y: f32, ao: f32) -> f32 {
    return ao * (1.0 - MODEL_SKY_FILL * (0.5 - 0.5 * normal_y));
}

fn face_normal(face: u32) -> vec3<f32> {
    if (face == 0u) { return vec3<f32>(0.0, 1.0, 0.0); }
    if (face == 1u) { return vec3<f32>(0.0, -1.0, 0.0); }
    if (face == 2u) { return vec3<f32>(1.0, 0.0, 0.0); }
    if (face == 3u) { return vec3<f32>(-1.0, 0.0, 0.0); }
    if (face == 4u) { return vec3<f32>(0.0, 0.0, 1.0); }
    return vec3<f32>(0.0, 0.0, -1.0);
}

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    return terrain_vertex(in);
}

// The body of `vs_main`, as a function so the shadowed entry point and
// the shadow caster can reuse it rather than carry a second copy of the
// crop and tint decoding. Inlined by every compiler this runs through.
fn terrain_vertex(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    let light = in.packed & LIGHT_MASK;

    // Bent by the wind, if it is a plant: see `swayed`.
    let world = swayed(in);
    // Cells, not corners: a merged rectangle four blocks wide hands
    // this a 4, and the sampler's `Repeat` mode tiles the picture
    // across it. An unmerged face hands it a 1 and comes out exactly as
    // it always did, which is what makes `MERGE_COPLANAR_FACES = false`
    // a real switch rather than a different-looking mode.
    var uv = vec2<f32>(
        f32(in.uv_cells & UV_MASK),
        f32((in.uv_cells >> V_SHIFT) & UV_MASK),
    );
    if ((in.uv_cells & FINE_UV_BIT) != 0u) {
        uv = vec2<f32>(
            f32(in.uv_cells & FINE_MASK),
            f32((in.uv_cells >> FINE_V_SHIFT) & FINE_MASK),
        ) / FINE_UNITS;
    } else if ((in.uv_cells & PART_UV_BIT) != 0u && (light & TRANSLUCENT_BIT) == 0u) {
        uv = vec2<f32>(
            f32(in.uv_cells & PART_MASK),
            f32((in.uv_cells >> PART_V_SHIFT) & PART_MASK),
        ) / PART_UNITS;
    }
    // **The top of a lip wears the meadow where it lies** (`mesh::WORLD_UV_BIT`):
    // a sixteenth past its block, so the sixteenth of the picture past the
    // block's edge, which no count of cells can say. An upward face reads a
    // picture as x and z (`mesh::face_uv`), and `world` is off the frame's
    // origin by whole blocks, so its fraction is the world's.
    if ((in.uv_cells & (FINE_UV_BIT | WORLD_UV_BIT)) == WORLD_UV_BIT && (light & TRANSLUCENT_BIT) == 0u) {
        uv = world.xz;
    }
    if ((light & TRANSLUCENT_BIT) != 0u) {
        // **A face of water reads this word its own way**, because it has
        // three things to put in it and nothing else has: where it is in
        // its picture, how much water stands under it, and what colour the
        // water is. It can afford the room because water is the one thing
        // the mesher never merges, so a coordinate is nought or one cell
        // and wants a bit rather than five. See `mesh::WATER_CLIMATE_SHIFT`
        // for the bit table and for why a colour does not fit in the byte.
        uv = vec2<f32>(
            f32(in.uv_cells & 1u),
            f32((in.uv_cells >> WATER_V_SHIFT) & WATER_V_MASK) / WATER_V_UNITS,
        );
    }
    out.clip_position = about_the_eye(curved(world));
    out.uv = uv;
    out.tex_layer = ((in.packed >> LAYER_SHIFT) & LAYER_MASK)
        | (((in.packed >> LAYER_HIGH_SHIFT) & 1u) << 8u)
        | (((in.uv_cells >> LAYER_TOP_SHIFT) & 3u) << 9u);
    out.view_distance = length(world - globals.camera_pos.xyz);
    out.translucent = light & TRANSLUCENT_BIT;
    // The byte is a foliage tint. It used to carry a texture crop above
    // 225 as well; a small face carries a real place in the picture now
    // (`FINE_UV_BIT` above), so the byte has one reading on a solid face.
    let raw_code = in.packed >> TINT_SHIFT;
    // A decal is untinted and nudged toward the eye (`DECAL_TINT`). Not for
    // water, whose byte is a depth.
    let decal = out.translucent == 0u && raw_code == DECAL_TINT;
    let code = select(raw_code, 0u, decal);
    if (decal) {
        // A decal lies on an upward face (`flat_block`), so the eye's height
        // over it is how edge-on it is seen. Never under a twentieth, or a
        // floor level with the eye -- a line on the screen -- would be pulled
        // through everything in front of it.
        let over = max(abs(globals.camera_pos.y - world.y), 0.05);
        out.clip_position.z = out.clip_position.z - DECAL_SCALE * (DECAL_DEPTH + DECAL_SLOPE / over) * out.clip_position.w;
    }
    if (out.translucent != 0u) {
        // **How much water stands under this face.** Only the lid of a
        // body of water carries a count; a side carries nought, and
        // reading that as one cell is what keeps every vertical face of
        // water drawn exactly as it was before the fade existed.
        let cells = (in.uv_cells >> WATER_DEPTH_SHIFT) & WATER_DEPTH_MASK;
        out.water_depth = max(f32(cells), 1.0);
        // ...and what colour this water is. Negative, which is how the
        // fragment shader is told the tint covers the whole texel rather
        // than only the green of it -- the same road a surface tint takes
        // (see `foliage_tint`), and the right one here for the same
        // reason: water's colour is the water's, not a shift of whatever
        // its picture happens to be.
        out.tint = -water_body(
            (in.uv_cells >> WATER_CLIMATE_SHIFT) & WATER_CLIMATE_MASK,
            out.water_depth,
        );
    } else {
        out.tint = foliage_tint(code);
        out.water_depth = 0.0;
    }
    // Nought is "not foliage", which is most of the world; a surface tint
    // (soot, ash) is a code of its own and comes back negative. See
    // `foliage_tint`.
    let foliage = out.translucent == 0u && code != 0u && out.tint.x > 0.0;

    // See `half_lambert` for what a face's share of the sun is, and for
    // why it has no direction at night.
    let normal = face_normal((light >> 10u) & 7u);
    out.lambert = half_lambert(normal);
    // Vivid lights a tuft flat: see `VIVID_THIN_LAMBERT`, and for why the
    // bit is read only on a plain coordinate, the `mottled` word below.
    // Through the same night fade `half_lambert` ends in, so a meadow has
    // no direction at night either.
    let rooted = foliage && (in.uv_cells & FINE_UV_BIT) == 0u && (in.uv_cells & ROOTED_UV_BIT) != 0u;
    if (VIVID && rooted) {
        out.lambert = mix(VIVID_THIN_LAMBERT, LAMBERT_FLOOR, smoothstep(0.0, NIGHT_FLAT_BY, globals.sun.y));
    }
    // Under the speck hunt the flat slot carries the *face index*
    // instead, so the fragment can paint each direction its own colour.
    // See `speck_colour`.
    if (globals.texture_params.w > 0.5) {
        out.lambert = f32((light >> 10u) & 7u);
    }

    let sky = f32(light & 15u) / 15.0;
    let block = f32((light >> 4u) & 15u) / 15.0;
    let ao = f32((light >> 8u) & 3u) / 3.0;
    out.light_terms = vec3<f32>(sky, block, ao);

    // **Where this fragment will have to look to find its block.**
    //
    // Stepped half a block *into* the face, or the two blocks either
    // side of a shared plane would land in the same cell and a wall
    // would come out in stripes. Handed on relative to the frame's
    // origin; `mottled_shade` puts the origin back. See `shade_cell`.
    out.shade_cell = world - normal * 0.5;
    out.mottled = (in.packed & MOTTLED_BIT)
        | select(0u, UPWARD_BIT, normal.y > 0.5)
        | select(0u, FOLIAGE_BIT, foliage);
    // ...and whether it is the face a pick has just opened, in the same flat
    // slot: the word it rides in is the `uv` word, and only a fine
    // coordinate carries it. See `mesh::CHIPPED_BIT`.
    if ((in.uv_cells & FINE_UV_BIT) != 0u) {
        out.mottled = out.mottled | (in.uv_cells & CHIPPED_BIT);
    } else if (out.translucent == 0u) {
        // ...and whether it is open ground or a plant rooted in it, which
        // only a plain coordinate carries. See `ground_variation`.
        out.mottled = out.mottled
            | select(0u, GROUND_BIT, (in.uv_cells & GROUND_UV_BIT) != 0u)
            | select(0u, ROOTED_BIT, (in.uv_cells & ROOTED_UV_BIT) != 0u)
            | select(0u, CUT_BIT | select(0u, CUT_ALONG_Z_BIT, abs(normal.x) > 0.5), (in.uv_cells & CUT_UV_BIT) != 0u);
        // **Which climate this grew in**, as the tint byte names it, for the
        // ground's lush and dry patches to move its point in the climate
        // square (`ground_climate`). In the water's slot, which on a solid
        // face is nought and read by nothing: negative, so that nought still
        // means "no climate here", and a flat value, because the tint it
        // belongs to is one. A slot of its own would be a thirteenth location
        // in a struct three others copy -- and GLES promises fifteen.
        if (foliage) {
            out.water_depth = -f32(code);
        }
    }
    return out;
}

// This block's own shade, a hair either side of white -- a colour and
// not a number, because what a heap of real stone varies in is
// temperature and not volume.
//
// `cell` arrives relative to the frame's origin, which is a whole
// number of blocks (see `FrameParams::render_origin`), so putting the
// origin back after the `floor` recovers the true cell exactly. Hashing
// the relative position instead would make the whole pattern crawl
// across the terrain every time the player walked far enough to move
// the origin.
//
// **What running it per pixel costs, measured.** Two hashes per
// fragment against two per vertex: the solid pass went from 0.179 ms to
// 0.248 ms at 1280x720 on a GTX 1050 Ti, in a frame whose whole GPU
// time is around 0.3 ms and whose length is decided elsewhere entirely.
// Sixty microseconds is the price of the merge being invisible, and the
// merge is worth 30-60% of the terrain's vertices.
fn mottled_shade(cell_relative: vec3<f32>) -> vec3<f32> {
    let cell = vec3<i32>(floor(cell_relative)) + vec3<i32>(floor(globals.render_origin.xyz));
    // **One hash, two numbers, and the reason is the phone.** This was
    // two independent hashes -- one for brightness, one for warmth --
    // which on a desktop card cost 0.07 ms and on the phone this game
    // is aimed at cost *three milliseconds*: measured at the same spot
    // in the same world, the terrain pass went 4.0 ms without any
    // mottling and 7.1 ms with two hashes, which is 119 frames a second
    // against 196. Three and a half million pixels and a mobile GPU's
    // integer units make a per-pixel hash a different purchase from the
    // one the desktop measurement priced.
    //
    // The mixing below is what makes one hash enough. Its whole job is
    // to leave no correlation between distant bits, so the top half of
    // the word and the bottom half are already two independent draws --
    // taking them separately costs nothing and asks for no second
    // avalanche. Twelve bits each is 4096 levels for a quantity that
    // moves the colour by five per cent.
    var h = u32(cell.x) * 73856093u ^ u32(cell.y) * 19349663u ^ u32(cell.z) * 83492791u;
    h = h ^ (h >> 13u);
    h = h * 1274126177u;
    h = h ^ (h >> 16u);
    let bright = f32(h & 0xfffu) / f32(0xfffu);
    let warm = f32((h >> 12u) & 0xfffu) / f32(0xfffu);
    let value = 1.0 + (bright - 0.5) * 2.0 * BLOCK_VARIATION;
    let warmth = (warm - 0.5) * 2.0 * BLOCK_TEMPERATURE;
    return vec3<f32>(value + warmth, value, value - warmth);
}

// ---- the ground's own variation ----
//
// **"Все называют её клоном Minecraft."** The owner, on what everybody he
// showed the game to said within three seconds -- and of the two signs he
// named, the second was the ground: one sixteen-by-sixteen picture on every
// block of a meadow, so that from a hill the meadow is a chessboard of
// identical tiles. No picture can fix that, because the fault is that there
// is one picture and it repeats every block. What a real meadow has and this
// one did not is variation *on the scale of the land*: patches lusher and
// drier tens of blocks across, clover in drifts, thin turf where the ground
// is poor -- the things that make a field read as a field from a distance at
// which no single blade is visible.
//
// So this lays a field over the ground, sampled at the world position of the
// fragment, on top of the picture and under the light:
//
// * **wetness**, two octaves of smooth noise at fifty-seven and twenty-six
//   blocks, which moves the turf's colour *along its own climate's wet axis*
//   (`ground_climate`) -- in the steppe a lush patch is green in straw and a
//   dry one straw-yellow, in the taiga a lush patch is the deep blue-green and
//   a dry one washed out. It is the climate tint that is moved, not a colour
//   laid over it, so the biome's colour and this are one thing;
// * **clover**, drifts eight blocks across where the ground is not dry;
// * **thin turf**, where it is dry and the fine octave is low: the green of the
//   picture going over toward the soil under it;
// * and on what is not green -- bare earth, sand, gravel, the dry turf's
//   straw -- the same wetness as a tone: damp darker and cooler, dry paler and
//   warmer.
//
// **Three ways to get the field were weighed:**
//
// * *A small texture of noise, sampled at the world position.* One fetch an
//   octave, and on a phone a fetch from a tiny texture is cheap. But it is a
//   new binding in the atlas's group, for every pipeline built over it, on a
//   device that has spent eleven of its sixteen texture units already (see
//   `texture::AtlasSplit`) -- and a texture is a period, which at the scales
//   wanted here is a tile again, only bigger.
// * *Worked out per vertex and interpolated.* Free per fragment, and wrong for
//   the reason `shade_cell` gives: a merged rectangle is up to thirty-one
//   blocks long, a field interpolated across it is a straight ramp, and two
//   rectangles of different lengths meeting along a seam disagree about it.
//   `a_block_wears_its_own_shade_however_many_blocks_the_quad_covers` is that
//   trap, and the ground's variation is held to it too.
// * **Value noise per fragment (chosen)**, three octaves, twelve hashes of a
//   few multiplies each, only on a fragment the mesher marked as ground or as a
//   plant rooted in it -- everything else takes one branch on a flat value and
//   pays nothing. See `GROUND_LOOK` for what it costs and how it is turned off.
//
// **Honest at any distance from the origin.** The fragment's position is
// relative to the render origin, which is a whole number of blocks but can be
// forty million of them (`render_origin_for`); added back as a float it would
// keep four blocks of precision and the field would come out in steps. So the
// origin is reduced modulo `GROUND_PERIOD` *as an integer*, exactly, and only
// the remainder is added to the fragment's small offset. Every octave repeats
// after exactly `GROUND_PERIOD` blocks -- its lattice is a whole number of
// cells across it and the hash wraps there -- so the jump the remainder takes
// when the origin crosses a multiple of the period is invisible: the field on
// either side of it is the same field. Four thousand blocks is further than any
// render distance, so the repeat itself is never on one screen.
//
// **The octaves are turned**, by integer matrices -- (2,-1;1,2), (3,4;-4,3),
// (4,1;-1,4) -- because a lattice noise laid square to the world has its
// creases along the block grid, which is the one direction this exists to
// hide. An integer matrix keeps the period: moving `GROUND_PERIOD` blocks moves
// every lattice a whole number of wraps.

// **Whether the ground varies at all**: a setting (`ClientSettings::ground_
// variation`, `engine::opt::ground_variation`), and so a constant compiled in
// rather than a branch on a uniform, for the reason `SKIP_MOTTLE` is one --
// with it off this is the shader that was here before, and the flags and the
// noise are dead code the compiler drops. `PRIMITIVE_OPT_GROUND=0|1` decides it
// on a device that cannot be driven to a menu.
const GROUND_LOOK: bool = true;

// Must match `mesh::GROUND_UV_BIT` and `mesh::ROOTED_UV_BIT`.
const GROUND_UV_BIT: u32 = 1048576u;
const ROOTED_UV_BIT: u32 = 2097152u;
// The same two, handed to the fragment in the `mottled` slot beside
// `UPWARD_BIT` and `FOLIAGE_BIT`.
const GROUND_BIT: u32 = 4u;
const ROOTED_BIT: u32 = 8u;
// Must match `mesh::CUT_UV_BIT`; handed on as `CUT_BIT`, with which way the
// face runs (`CUT_ALONG_Z_BIT`: a face looking along x runs along z).
const CUT_UV_BIT: u32 = 4194304u;
// Must match `mesh::WORLD_UV_BIT`: an upward face sampled at its x and z.
const WORLD_UV_BIT: u32 = 8388608u;
const CUT_BIT: u32 = 16u;
const CUT_ALONG_Z_BIT: u32 = 32u;

// Every octave repeats after this many blocks, and it is a power of two so
// the origin's remainder is a mask. See the note above.
const GROUND_PERIOD: i32 = 4096;

// How far the wetness moves the climate along its wet axis, in the climate
// square's own units (a whole axis is one). A third of the axis is a patch
// that reads from a hill and is not a different biome under the player's feet.
const GROUND_WET_REACH: f32 = 0.56;
// ...and how much of that a patch moves the warmth the other way: dry ground
// is the warmer ground, and the warm-dry corner is the one whose grass is
// yellow, which is the colour a dry patch is seen by.
const GROUND_WARM_SHARE: f32 = 0.5;
// ...and how much darker a lush patch is than a dry one, as well as greener:
// the green channel carries the grass picture's brightness and the climate's
// wet axis hardly moves it, so without this a lush patch is a different hue
// at the same value and reads from a hill as nothing at all.
const GROUND_LUSH_DARK: f32 = 0.15;
// How much of the blocks' own shade (`mottled_shade`) open ground keeps. A
// hash a block is a chessboard on a meadow -- each cell five per cent off its
// neighbours, square-edged -- which is the very grid this section exists to
// hide; on a wall of stone it is what it was written for, and stays.
const GROUND_MOTTLE: f32 = 0.3;
// How hard the two octaves of wetness are pushed toward their ends. Value
// noise sits near its middle most of the time; without this the patches are
// there and nobody sees them.
const GROUND_WET_CONTRAST: f32 = 4.5;
// What clover does to the climate's colour: cooler and a touch lighter,
// because a drift of clover is bluer than the grass round it.
const CLOVER_TINT: vec3<f32> = vec3<f32>(0.87, 1.05, 1.20);
// How far damp and dry move the tone of bare ground, and how warm dry is.
const GROUND_DAMP: f32 = 0.10;
const GROUND_WARMTH: f32 = 0.04;
// The colour thin turf goes toward, as a multiple of the texel's own
// luminance: last year's dead grass with the soil between, which from any
// distance is straw over brown. A grey-brown here read as a stain.
const BARE_SOIL: vec3<f32> = vec3<f32>(1.21, 0.94, 0.60);
// How much of the picture's green a patch of thin turf gives up at most. Never
// all of it: a meadow with brown holes in it is a meadow somebody has dug.
const GROUND_BARE: f32 = 0.5;
const GROUND_LUMA: vec3<f32> = vec3<f32>(0.2126, 0.7152, 0.0722);
// How far the small octave moves the ground's brightness either way: the
// blocks' own shade was five and a half per cent a block; this is that much
// again, laid off the lattice.
const GROUND_SPECKLE: f32 = 0.07;

// A hash of a lattice point, in 0..1. Arithmetic on small floats only --
// the points are wrapped to under a few hundred before they get here -- so it
// asks nothing of `sin`'s precision (see `block_hash`) and no integer
// multiply, which a phone's shader core does at a fraction of the rate.
fn ground_hash(point: vec2<f32>) -> f32 {
    var p = fract(vec3<f32>(point.x, point.y, point.x) * 0.1031);
    p = p + dot(p, p.yzx + 33.33);
    return fract((p.x + p.y) * p.z);
}

// Smooth value noise on a lattice that wraps after `wrap` cells.
fn ground_noise(at: vec2<f32>, wrap: f32) -> f32 {
    let cell = floor(at);
    let f = at - cell;
    let s = f * f * (3.0 - 2.0 * f);
    let low = cell - wrap * floor(cell / wrap);
    let high = select(low + 1.0, vec2<f32>(0.0), low + 1.0 >= vec2<f32>(wrap));
    let a = ground_hash(low);
    let b = ground_hash(vec2<f32>(high.x, low.y));
    let c = ground_hash(vec2<f32>(low.x, high.y));
    let d = ground_hash(high);
    return mix(mix(a, b, s.x), mix(c, d, s.x), s.y);
}

// The field at a place: x the wetness (-1 dry .. 1 lush), y how much clover,
// z how thin the turf is, w the small mottle of the ground (-1 .. 1).
// `relative` is the fragment's position across the ground, relative to the
// render origin -- `shade_cell.xz`.
//
// **Two octaves for the wetness and one small one for everything else.** The
// wetness is fifty-seven and twenty blocks: patches a hill shows. The small
// octave, four blocks, is the clover, the thin turf and the ground's own
// mottle -- and it is the one that hides the tile: at twenty blocks a block
// is a dozen pixels, a picture repeating every dozen pixels is a lattice, and
// a shade that is not on the lattice is what the eye cannot find it through.
// It replaces the blocks' own shade on open ground (`GROUND_MOTTLE`), which
// was the other lattice -- a hash a block, square-edged.
fn ground_variation(relative: vec2<f32>) -> vec4<f32> {
    let origin = vec2<i32>(i32(globals.render_origin.x), i32(globals.render_origin.z)) & vec2<i32>(GROUND_PERIOD - 1);
    let w = vec2<f32>(origin) + relative;
    let broad = ground_noise(vec2<f32>(2.0 * w.x - w.y, w.x + 2.0 * w.y) / 128.0, 32.0);
    let middle = ground_noise(vec2<f32>(w.x + 3.0 * w.y, w.y - 3.0 * w.x) / 64.0, 64.0);
    let small = ground_noise(vec2<f32>(4.0 * w.x + w.y, 4.0 * w.y - w.x) / 16.0, 256.0);
    let wet = clamp((0.55 * broad + 0.45 * middle - 0.5) * GROUND_WET_CONTRAST, -1.0, 1.0);
    // `1 - smoothstep` rather than a smoothstep with its edges reversed: WGSL
    // defines the reversed form and HLSL, which this is translated to on half
    // the desktops, says its result is undefined.
    let clover = smoothstep(0.64, 0.80, small) * smoothstep(-0.6, -0.1, wet);
    let bare = (1.0 - smoothstep(0.18, 0.34, small)) * (1.0 - smoothstep(-0.5, 0.0, wet));
    return vec4<f32>(wet, clover, bare, 2.0 * small - 1.0);
}

// The climate's tint at a point moved by the field: a lush patch is the
// climate a little wetter and cooler, a dry one a little drier and warmer --
// the steppe's corner, where the grass is straw. The colours are the four
// corners `foliage_tint` mixes, so this is the biome's own palette and not
// one of ours laid over it: in the taiga a lush patch is its deep blue-green
// and a dry one washed out, in the steppe a lush patch is green in the straw.
// Past the square's edge by a little at most -- the corners are linear, so
// that is only further along the same line -- and held off black.
fn ground_climate(code: u32, look: vec4<f32>) -> vec3<f32> {
    let index = code - 1u;
    let steps = f32(TINT_LEVELS - 1u);
    let shift = GROUND_WET_REACH * look.x;
    let temperature = clamp(f32(index / TINT_LEVELS) / steps - GROUND_WARM_SHARE * shift, -0.15, 1.15);
    let humidity = clamp(f32(index % TINT_LEVELS) / steps + shift, -0.15, 1.15);
    let moved = max(climate_tint(temperature, humidity), vec3<f32>(0.05));
    return moved * (1.0 - GROUND_LUSH_DARK * look.x) * mix(vec3<f32>(1.0), CLOVER_TINT, look.y);
}

// What the field does to open ground: rgb a tone -- damp darker and cooler,
// dry paler and warmer, which only what is not green takes, and the small
// mottle, which everything takes -- and a how thin the turf is, which only
// what *is* green gives way to.
fn ground_tone(look: vec4<f32>) -> vec4<f32> {
    let dry = -look.x;
    let value = 1.0 + GROUND_DAMP * dry;
    let warm = GROUND_WARMTH * dry;
    return vec4<f32>(value * (1.0 + warm), value, value * (1.0 - warm), GROUND_BARE * look.z);
}



// ---- the fringe of a cut of turf ----
//
// "Where a turf block's side face is exposed to air, the top of that face is
// the sod mat: a dark band 3-4 px tall of root-bound soil, and from its lower
// edge ragged strands hang down 1-7 px" -- and **not one repeated pattern**.
// The side picture carries the mat's thatch and three rows of humus
// (`tools/textures/draw_turf_edge.py`), the same on every block; this repaints the
// rows under it per texel column of the *world*, so the band's lower edge
// and every strand are a hash of where they hang: two cuts side by side, or
// one bank a hundred blocks long, never show the same strand twice in a
// place. The column is reduced to the field's period as an integer, the
// way `ground_variation` reduces its origin, so it is the same strand at
// forty million blocks.
//
// What hangs is the climate's (the tint byte's, carried in `water_depth`, see
// `ground_climate`): moss and fine dark roots where the turf grew wet, pale
// roots and now and then a blade of grass curling over the lip on a meadow,
// a few short straw-pale roots on the dry turf, which carries no climate.
// Sand and snow are not turf and hang nothing.
//
// **A strand is one texel and has no mip chain**, so it fades out over the
// sizes at which a texel goes under a pixel, as the blocks' own shade does
// (`MOTTLE_FADE_FROM`) -- the picture's own band, filtered, is what is left,
// which is the fallback the owner asked for at a distance. The lip and the
// strands as geometry are the mesher's, in a fine chunk (`mesh::TurfLip`).

// The first row under the picture's band of humus, which a column's band
// reaches into or not.
const CUT_BAND: f32 = 4.0;
// The first row the mat's blades never reach: they hang over rows one and
// two of the picture at the most.
const CUT_BLADES_TO: f32 = 3.0;
// Texels to the pixel over which the painted strands fade into the picture.
// Narrow roots alias before a whole texel fits inside a screen pixel,
// especially along a bank seen edge-on. Let the filtered soil take over.
const CUT_FADE_FROM: f32 = 0.35;
const CUT_FADE_TO: f32 = 0.95;
// Linear colours, the picture's own palette's: the humus of the band, moss,
// the fine dark roots of wet ground, the pale roots of a meadow, a blade of
// grass (green, so the climate tints it), the dry country's straw.
const CUT_HUMUS: vec3<f32> = vec3<f32>(0.029, 0.022, 0.016);
const CUT_MOSS: vec3<f32> = vec3<f32>(0.10, 0.13, 0.06);
const CUT_DARK_ROOT: vec3<f32> = vec3<f32>(0.035, 0.024, 0.016);
const CUT_PALE_ROOT: vec3<f32> = vec3<f32>(0.20, 0.14, 0.085);
const CUT_BLADE: vec3<f32> = vec3<f32>(0.020, 0.16, 0.010);
const CUT_STRAW: vec3<f32> = vec3<f32>(0.36, 0.28, 0.12);

fn cut_fringe(in: VertexOutput, colour: vec3<f32>, cell_px: f32) -> vec3<f32> {
    let seen = 1.0 - smoothstep(CUT_FADE_FROM, CUT_FADE_TO, cell_px * 16.0);
    let row = floor(clamp(in.uv.y, 0.0, 0.999) * 16.0);
    // Row nought is the mat's own edge and is the picture's, always.
    if (seen <= 0.0 || row < 1.0 || row > CUT_BAND + 8.0) {
        return colour;
    }
    let origin = vec3<i32>(globals.render_origin.xyz) & vec3<i32>(GROUND_PERIOD - 1);
    let along_z = (in.mottled & CUT_ALONG_Z_BIT) != 0u;
    let place = select(f32(origin.x) + in.shade_cell.x, f32(origin.z) + in.shade_cell.z, along_z);
    let column = floor(place * 16.0);
    let span = f32(GROUND_PERIOD * 16);
    let at = vec2<f32>(column - span * floor(column / span), f32(origin.y) + floor(in.shade_cell.y));
    let band = ground_hash(at);
    let here = ground_hash(at + vec2<f32>(0.0, 517.0));
    let reach = ground_hash(at + vec2<f32>(0.0, 1031.0));
    let kind = ground_hash(at + vec2<f32>(0.0, 2053.0));
    // **The blades the mat hangs over its brow** are the picture's, rows one
    // and two, in the turf's own colours so the climate and the season carry
    // them (`draw_turf_edge.py`); what this does is take some of them away
    // again, per column of the world, so a bank is not one fringe stamped
    // sixteen texels wide along it. A blade is told from the humus and the
    // roots by being green: an autumn's or a winter's picture has none that
    // are, and keeps the fringe it was drawn.
    if (row < CUT_BLADES_TO) {
        let hangs = ground_hash(at + vec2<f32>(0.0, 4099.0));
        let length = select(select(2.0, 1.0, hangs < 0.9), 0.0, hangs < 0.35);
        // A filtered blade changes colour continuously as the camera moves.
        // A binary green test made its entire edge blink between leaf and soil.
        let blade = smoothstep(1.35, 1.65, colour.g / max(0.001, max(colour.r, colour.b)));
        if (row > length) {
            return mix(colour, CUT_HUMUS * (1.1 + 0.4 * kind), seen * blade);
        }
        return colour;
    }
    if (row < CUT_BAND) {
        return colour;
    }
    // The band reaches one row further down in about half the columns.
    let band_end = CUT_BAND + select(0.0, 1.0, band < 0.5);
    if (row < band_end) {
        return mix(colour, CUT_HUMUS * (0.8 + 0.4 * kind), seen);
    }
    // Which strands hang here, how thick they grow, and how long they reach.
    var strand = CUT_STRAW;
    var thick = 0.18;
    var longest = 3.0;
    if (in.water_depth < 0.0) {
        let code = u32(-in.water_depth + 0.5) - 1u;
        let humidity = f32(code % TINT_LEVELS) / f32(TINT_LEVELS - 1u);
        if (humidity > 0.62) {
            strand = select(CUT_DARK_ROOT, CUT_MOSS, kind < 0.6);
            thick = 0.55;
            longest = 7.0;
        } else {
            strand = select(CUT_PALE_ROOT, CUT_BLADE, kind < 0.25);
            thick = 0.4;
            longest = 6.0;
        }
    }
    let length = 1.0 + floor(reach * reach * longest);
    if (here >= thick || row >= band_end + length) {
        return colour;
    }
    // Darker toward the tip, where a root thins and a moss strand dries.
    let tip = (row - band_end) / max(length, 1.0);
    return mix(colour, strand * (1.1 - 0.35 * tip), seen);
}

// Dropped items: a sprite given thickness, rather than a cube.
//
// Its own vertex format and so its own entry point, because the terrain
// vertex packs its texture coordinate into two bits -- block faces are
// mapped corner to corner and never need anything else -- and a sprite
// quad covers an arbitrary rectangle of its texture. Everything after
// this is shared: the output struct is the terrain's, so `fs_cutout`
// draws these with exactly the light, fog and cutout the world around
// them gets.
struct ItemVertexInput {
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<f32>,
    // Texture layer in the top half, the light word in the bottom.
    @location(2) packed: u32,
};

@vertex
fn vs_item(in: ItemVertexInput) -> VertexOutput {
    return item_vertex(in);
}

// The body of `vs_item`, as a function for the reason `terrain_vertex` is
// one: `vs_item_shadowed` builds on it, and an entry point cannot be called.
fn item_vertex(in: ItemVertexInput) -> VertexOutput {
    var out: VertexOutput;
    let light = in.packed & LIGHT_MASK;

    out.clip_position = globals.view_proj * vec4<f32>(curved(in.position), 1.0);
    out.uv = in.uv;
    out.tex_layer = in.packed >> 16u;
    out.view_distance = length(in.position - globals.camera_pos.xyz);
    out.translucent = 0u;
    out.water_depth = 0.0;
    out.tint = vec3<f32>(1.0);

    let normal = face_normal((light >> 10u) & 7u);
    out.lambert = half_lambert(normal);
    // Under the speck hunt the flat slot carries the *face index*
    // instead, so the fragment can paint each direction its own colour.
    // See `speck_colour`.
    if (globals.texture_params.w > 0.5) {
        out.lambert = f32((light >> 10u) & 7u);
    }

    let sky = f32(light & 15u) / 15.0;
    let block = f32((light >> 4u) & 15u) / 15.0;
    let ao = f32((light >> 8u) & 3u) / 3.0;
    // The underside of a barrel lying in the grass sees no sky and the lid
    // of it sees all of it. See `model_openness`.
    out.light_terms = vec3<f32>(sky, block, model_openness(normal.y, ao));
    // A dropped stack is one object rather than one of a hundred
    // identical ones, so there is nothing here for the mottling to fix --
    // but where it *is* still has to be right: the fog's glow and the air
    // between it and the eye are both taken from this, and a barrel eighty
    // blocks off with a `shade_cell` of nought was hazed as if it lay at the
    // frame's origin, which is under the player's feet.
    out.shade_cell = in.position;
    out.mottled = 0u;
    return out;
}

// `vs_item`, with where the item sits in the sun's shadow map, for
// `fs_cutout_shadowed`. A dropped stack in the shade of a tree was drawn in
// full sun, because the item pipeline had no shadowed twin. Looked up from a
// point pushed off the face, as `vs_main_shadowed` does and for its reason.
//
// **`ShadowedVertexOutput` and not `ModelVertexOutput`**: wgpu refuses a
// pipeline whose vertex stage hands on a location its fragment stage does not
// take, and `fs_cutout_shadowed` takes no colour at 11. See
// `every_pipeline_takes_in_its_fragment_stage_what_its_vertex_stage_hands_on`.
@vertex
fn vs_item_shadowed(in: ItemVertexInput) -> ShadowedVertexOutput {
    let normal = face_normal(((in.packed & LIGHT_MASK) >> 10u) & 7u);
    let lifted = in.position + normal * globals.shadow_bias.x;
    let v = item_vertex(in);
    var out: ShadowedVertexOutput;
    out.clip_position = v.clip_position;
    out.uv = v.uv;
    out.tex_layer = v.tex_layer;
    out.view_distance = v.view_distance;
    out.light_terms = v.light_terms;
    out.lambert = v.lambert;
    out.translucent = v.translucent;
    out.tint = v.tint;
    out.shade_cell = v.shade_cell;
    out.mottled = v.mottled;
    out.water_depth = v.water_depth;
    out.shadow_coord = (globals.shadow_view_proj * vec4<f32>(lifted, 1.0)).xyz;
    // **Set, not left to the zero a `var` starts at.** Nought is the render
    // origin, which is beside the player and inside the fires' volume, so a
    // dropped stack would have been lit by whatever a fire could see of the
    // player's feet.
    out.lamp_point = in.position + normal * LAMP_LIFT;
    // Handed on because `fs_cutout_shadowed` takes it, and read by nothing
    // there (see `lamp_faces`).
    out.lamp_face = ((in.packed & LIGHT_MASK) >> 10u) & 7u;
    return out;
}

// ---- other players and the view model, lit as the ground is ----
//
// **These entry points are in this file because the light is.** Other
// players had `actor.wgsl` and the hand had `hand.wgsl`, and each carried its
// own idea of how lit a thing is: one number -- the sun's strength on a
// half-Lambert, plus a floor -- multiplying the picture. That was the whole
// of the lighting when they were written. Then light became a colour
// (`shade_lit`: a warm key, a cool fill from the sky, the moonlit floor, the
// lighting step) and the sun began to cast shadows, all of it here, and
// neither copy followed. At sunset the ground went gold and blue and the
// figure standing on it stayed the grey of noon; in a tree's shade a player
// was in full sun; the barrel in the hand was lit by a lamp nobody else in the
// world could see. The report was "освещение не работает на 3д модели".
//
// Three ways were weighed:
//
// * **Port the colour into both files.** Two more copies of `shade_lit`,
//   each free to fall behind the next time the light changes -- which is
//   precisely how this happened.
// * **Splice this file's lighting into theirs at load.** WGSL has no
//   include, so it would be text surgery, a fourth thing the lighting step
//   rewrites, and a test of its own to keep it honest.
// * **Entry points here** (chosen). What differs is only the vertex stage --
//   a hand built in view space, a figure with a real normal and a skin -- and
//   what those stages hand on is a `VertexOutput`, so the fragment runs
//   `shade_lit` exactly as the ground's does: the same step, the same colours,
//   the same fog, and a shadowed variant for the price of an entry point. The
//   pipelines are built from the module the step compiles (`LookPipelines`),
//   so changing the step changes them with the terrain.

// `VertexOutput`, and two more: where the vertex is in the shadow map (10),
// read only by the `_shadowed` fragment stages, and the colour its picture is
// multiplied by (11) -- white on a skin, a garment's dye on a held shirt. One
// struct for both kinds of fragment stage; a stage that does not read a
// location simply does not.
struct ModelVertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) @interpolate(perspective, centroid) uv: vec2<f32>,
    @location(1) @interpolate(flat) tex_layer: u32,
    @location(2) view_distance: f32,
    @location(3) light_terms: vec3<f32>,
    @location(4) @interpolate(flat) lambert: f32,
    @location(5) @interpolate(flat) translucent: u32,
    @location(6) @interpolate(flat) tint: vec3<f32>,
    @location(7) shade_cell: vec3<f32>,
    @location(8) @interpolate(flat) mottled: u32,
    @location(9) @interpolate(flat) water_depth: f32,
    @location(10) shadow_coord: vec3<f32>,
    @location(11) @interpolate(flat) albedo: vec3<f32>,
};

fn modelled(v: VertexOutput, shadow_coord: vec3<f32>, albedo: vec3<f32>) -> ModelVertexOutput {
    var out: ModelVertexOutput;
    out.clip_position = v.clip_position;
    out.uv = v.uv;
    out.tex_layer = v.tex_layer;
    out.view_distance = v.view_distance;
    out.light_terms = v.light_terms;
    out.lambert = v.lambert;
    out.translucent = v.translucent;
    out.tint = v.tint;
    out.shade_cell = v.shade_cell;
    out.mottled = v.mottled;
    out.water_depth = v.water_depth;
    out.shadow_coord = shadow_coord;
    out.albedo = albedo;
    return out;
}

// Must match `hand::HandVertex`.
struct HeldVertexInput {
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) packed: u32,
    @location(3) tint: vec4<f32>,
};

// Must match `hand::UNTEXTURED`.
const HELD_UNTEXTURED: u32 = 65535u;

// Where the light on the hand comes from.
//
// **A fixed direction in view space, not the sun**, and the decision
// outlived the file it was made in. The hand is the one object in the frame
// that never moves relative to the viewer, and a light that stays with it is
// what makes it read as held rather than as scenery; lit by the real sun, its
// shading swings as the player turns on the spot. What the sun gives it now
// is everything else: its colour, the sky's fill, the step, the night, the
// shade. Over the left shoulder, the usual key for a thing held before a
// camera.
const KEY_LIGHT: vec3<f32> = vec3<f32>(-0.45, 0.72, 0.53);

// How far below the eye the hand looks up its shadow: about where a held
// thing is. At the eye itself, a player whose head is just clear of a wall's
// shadow holds a lit barrel down in it. Read only while the player's own
// figure is not in the map: it stands under the eye, and this point is in
// its shadow (`renderer::hand_reads_the_sun`).
const HELD_BELOW_EYE: f32 = 0.45;

@vertex
fn vs_held(in: HeldVertexInput) -> ModelVertexOutput {
    var v: VertexOutput;
    let light = in.packed & LIGHT_MASK;
    v.clip_position = globals.hand_view_proj * vec4<f32>(in.position, 1.0);
    v.uv = in.uv;
    v.tex_layer = in.packed >> 16u;
    // At the eye. The hand is nearer than anything the fog, the water's
    // absorption or the carried torch's fall-off measure, and nought is what
    // each of them says about the nearest thing there is.
    v.view_distance = 0.0;
    v.translucent = 0u;
    v.water_depth = 0.0;
    v.tint = vec3<f32>(1.0);
    let normal = face_normal((light >> 10u) & 7u);
    // ...and when the sun goes under, the key goes flat with every face of
    // the ground: `half_lambert`'s rule, for a direction of the hand's own.
    let keyed = max(dot(normal, KEY_LIGHT), 0.0) * (1.0 - LAMBERT_FLOOR) + LAMBERT_FLOOR;
    v.lambert = mix(keyed, LAMBERT_FLOOR, smoothstep(0.0, NIGHT_FLAT_BY, globals.sun.y));
    v.light_terms = vec3<f32>(
        f32(light & 15u) / 15.0,
        f32((light >> 4u) & 15u) / 15.0,
        // **In view space, with the key.** The hand's light is fixed
        // relative to the viewer for the reason `KEY_LIGHT` gives, and the
        // sky its ambient comes from has to be the same one -- an ambient
        // in world space would turn the shading over inside a held barrel
        // every time the player looked down. See `model_openness`.
        model_openness(normal.y, f32((light >> 8u) & 3u) / 3.0),
    );
    // **At the eye, and not at nought.** `shade_lit_sky` takes the air's
    // depth from `shade_cell - camera_pos` -- that, and not
    // `view_distance`, is what it measures the haze by -- and nought is
    // the render origin, which a walking player stands anywhere from none
    // to sixty-four blocks from (`ORIGIN_STEP`). The hand was hazed by how
    // far the player had walked since the origin last moved: greyed toward
    // the sky's fill and, once the grade brought the air's own light in,
    // paled toward the horizon -- a stone axe the colour of slate at
    // sixty blocks, a cobblestone in a pitch-dark cave glowing milky, and
    // all of it snapping back to its colour the frame the origin caught
    // up. "Освещение или что-то другое странно влияет на предметы в
    // руках." The eye is where the hand is for every other term here
    // (`view_distance` above), so the ray every term reads is nought.
    // `the_hand_looks_the_same_wherever_the_render_origin_stands`.
    v.shade_cell = globals.camera_pos.xyz;
    v.mottled = 0u;
    let at = globals.camera_pos.xyz - vec3<f32>(0.0, HELD_BELOW_EYE, 0.0);
    return modelled(v, (globals.shadow_view_proj * vec4<f32>(at, 1.0)).xyz, in.tint.rgb);
}

// What the held thing is made of before the light: its picture times its
// tint, or the tint alone where it has no picture. The picture is sampled
// either way, at a layer that exists: a sample that takes derivatives may not
// sit behind a branch on a varying.
fn held_surface(in: VertexOutput, albedo: vec3<f32>) -> vec4<f32> {
    let sampled = sample_block(in.uv, select(in.tex_layer, 0u, in.tex_layer == HELD_UNTEXTURED));
    if (in.tex_layer == HELD_UNTEXTURED) {
        return vec4<f32>(albedo, 1.0);
    }
    return vec4<f32>(sampled.rgb * albedo, sampled.a);
}

// `shadow_coord` is taken and not read. `vs_held` hands it on for the shadowed
// twin, and wgpu refuses a pipeline whose fragment stage leaves a location of
// the vertex stage's untaken -- the first draft did, and the game would not
// have started. See `every_pipeline_takes_in_its_fragment_stage_what_its_vertex_stage_hands_on`.
@fragment
fn fs_held(
    in: VertexOutput,
    @location(10) shadow_coord: vec3<f32>,
    @location(11) @interpolate(flat) albedo: vec3<f32>,
) -> @location(0) vec4<f32> {
    let surface = held_surface(in, albedo);
    // A tool is a sprite with holes in it: cut out, not blended, or its
    // corners come out as whatever the plate had behind it.
    if (surface.a < ALPHA_CUTOFF) {
        discard;
    }
    return shade_lit(in, surface, in.lambert);
}

@fragment
fn fs_held_shadowed(
    in: VertexOutput,
    @location(10) shadow_coord: vec3<f32>,
    @location(11) @interpolate(flat) albedo: vec3<f32>,
) -> @location(0) vec4<f32> {
    let surface = held_surface(in, albedo);
    if (surface.a < ALPHA_CUTOFF) {
        discard;
    }
    return shade_lit(in, surface, shadowed_lambert(in.lambert, in.light_terms.x, shadow_coord, in.view_distance, vec3<f32>(0.0), false));
}

// Must match `remote_players::ActorVertex`.
struct ActorVertexInput {
    @location(0) position: vec3<f32>,
    @location(1) color: vec3<f32>,
    @location(2) normal: vec3<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) light: u32,
};

@vertex
fn vs_actor(in: ActorVertexInput) -> ModelVertexOutput {
    var v: VertexOutput;
    let light = in.light & LIGHT_MASK;
    v.clip_position = globals.view_proj * vec4<f32>(curved(in.position), 1.0);
    v.uv = in.uv;
    // Which skin, or the garments' picture: the bits above the light
    // (`player_model::SKIN_LAYER_SHIFT`).
    v.tex_layer = in.light >> 16u;
    v.view_distance = length(in.position - globals.camera_pos.xyz);
    v.translucent = 0u;
    v.water_depth = 0.0;
    v.tint = vec3<f32>(1.0);
    // The real normal and not one of six: a figure's limbs swing, and what
    // the CPU hands over is the cross product of the corners it emitted.
    // `half_lambert`, so a figure's beam goes flat when the sun goes under,
    // as the ground's does.
    v.lambert = half_lambert(in.normal);
    v.light_terms = vec3<f32>(
        f32(light & 15u) / 15.0,
        f32((light >> 4u) & 15u) / 15.0,
        // The sky is over a deer as it is over the grass it stands on. See
        // `model_openness`.
        model_openness(in.normal.y, f32((light >> 8u) & 3u) / 3.0),
    );
    // Only the fog's glow reads this, for which way the fragment lies.
    v.shade_cell = in.position;
    v.mottled = 0u;
    let lifted = in.position + in.normal * globals.shadow_bias.x;
    return modelled(v, (globals.shadow_view_proj * vec4<f32>(lifted, 1.0)).xyz, in.color);
}

// `crisp_uv` on a sheet that is not square, per axis, with the size read off
// the picture: a resource pack may hand over a skin drawn at twice the size,
// and the shader has no other way to find out.
fn crisp_sheet_uv(uv: vec2<f32>, size: vec2<f32>, ramp: vec2<f32>) -> vec2<f32> {
    let texel = uv * size;
    let seam = floor(texel + 0.5);
    let snapped = seam + clamp((texel - seam) / ramp, vec2<f32>(-0.5), vec2<f32>(0.5));
    return snapped / size;
}

fn actor_colour(in: VertexOutput, albedo: vec3<f32>, lambert: f32) -> vec4<f32> {
    // Taken before the branch: a derivative may only be taken in uniform
    // control flow, and a figure and an outline can share a quad of pixels.
    let size = vec2<f32>(textureDimensions(block_textures, 0));
    let ddx = dpdx(in.uv);
    let ddy = dpdy(in.uv);
    let ramp = max(sqrt(ddx * ddx + ddy * ddy) * size, vec2<f32>(1e-5));
    // The same two faults `sample_block` had and for the same reasons (see
    // there): `textureSample` took its level from the *snapped* coordinate,
    // flat inside a texel and near-vertical at a seam, so with filtering on
    // every seam of a figure fetched from its smallest level; and a ramp
    // over one texel squeezed a distant figure's samples onto the seams.
    let skin = textureSampleGrad(
        block_textures,
        block_sampler,
        crisp_sheet_uv(in.uv, size, min(ramp, vec2<f32>(1.0))),
        i32(in.tex_layer),
        ddx,
        ddy,
    );
    if (in.uv.x < 0.0) {
        return outline_colour(in, albedo);
    }
    return shade_lit(in, vec4<f32>(skin.rgb * albedo, 1.0), lambert);
}

// The outline of the block under the crosshair, which rides the actor
// pipeline with no picture (`remote_players::UNTEXTURED`).
//
// **Not lit as the ground is, on purpose.** It is the one line in the world
// that says what a click will hit, and lit by `shade_lit` it would sink into
// the dark of the very cave it is most needed in. This is the light it always
// had, as `actor.wgsl` worked it out: the sun's strength on a half-Lambert,
// the ambient and a quarter of full brightness, then the fog.
fn outline_colour(in: VertexOutput, colour: vec3<f32>) -> vec4<f32> {
    let facing = (in.lambert - LAMBERT_FLOOR) / (1.0 - LAMBERT_FLOOR);
    let light = clamp(globals.sun.w * (facing * 0.6 + 0.4) + globals.fog_params.z + 0.25, 0.0, 1.3);
    var lit = colour * light;
    if (globals.extra.w > 0.5) {
        let fog_start = globals.fog_params.x;
        let fog_end = max(globals.fog_params.y, fog_start + 1.0);
        let t = clamp((in.view_distance - fog_start) / (fog_end - fog_start), 0.0, 1.0);
        lit = mix(lit, globals.fog_color.rgb, t * t);
    }
    return vec4<f32>(grade(lit), 1.0);
}

// ---- the line round the silhouette of what the crosshair is on ----
//
// Two draws of the target's faces (`engine::outline`): the mask marks in the
// stencil every pixel of the target that can be seen, and the band -- each
// face widened on the screen -- is drawn black wherever the mark is not, so
// what is left of it is a rim round the outside and nothing across the
// target's own parts.

struct OutlineInput {
    @location(0) position: vec3<f32>,
    @location(1) prev: vec3<f32>,
    @location(2) next: vec3<f32>,
    // -1 the face's surface (the mask's), 1 an end of an edge
    // (`outline::INSIDE`, `EDGE`).
    @location(3) role: f32,
};

// How wide the line is, in pixels of a picture 1080 tall, and so a share of
// the screen's height rather than a count of its pixels: the same thin line
// at any resolution and any `resolution_scale`, and the same at five blocks
// as at arm's length. "Тонкой": two pixels is the narrowest that stays
// unbroken along an edge that runs nearly level, where one pixel steps.
const OUTLINE_PIXELS: f32 = 2.0;
// What the line is drawn in. Black, as asked, and not lit: it is the one mark
// in the world that says what a click will hit, and it has to read in the
// dark of the cave it is most needed in as well as on snow at noon.
const OUTLINE_INK: vec3<f32> = vec3<f32>(0.0, 0.0, 0.0);
// How far toward the eye the mask is pulled, as a share of its distance: the
// target's faces are the very faces the mesher drew for it, and coplanar
// against the depth test is a coin toss. A thousandth is a hundredth of a
// block at ten, far over the depth buffer's rounding there (a few
// hundred-thousandths) and far under anything that could stand in front.
//
// Not larger: the mask is what the band is kept off, and a mask pulled out
// of the floor a block is sunk in marks the strip of floor in front of its
// near edge as "target" -- exactly where that edge's line has to go.
const OUTLINE_MASK_PULL: f32 = 0.001;
// ...and how far the band is, which is more, on purpose. Where a face meets
// the ground -- a block's foot, a chair's leg -- the strip of floor just past
// the edge on the screen is nearer the eye than the face's own continuation
// under it, by about the band's width over the tangent of the angle the eye
// looks down at. Only the strip's outer sides are pulled this far (its middle
// sits on the face's edge with the mask's pull), so the pull grows across the
// line as that strip of floor does. A fiftieth of the distance keeps the line
// along a foot seen from as low as about ten degrees; what it gives away is a
// block standing within a fiftieth of the target's distance in front of it,
// which inside a player's reach is a tenth of a block -- nothing that can
// stand there hides a line on the target's own edge.
//
// Not more: a face buried under the grass round a block sunk in the floor
// is "in front" of the grass wherever it is less than the pull below it, and
// at a twenty-fifth its rim came through as a tick a few pixels long at each
// corner of the block (`outline_repro`, the floor shot).
const OUTLINE_BAND_PULL: f32 = 0.02;

// A corner to clip space, pulled toward the eye by `pull` of its distance,
// about the eye for `about_the_eye`'s reason, on the planet's curve.
fn outline_clip(point: vec3<f32>, pull: f32) -> vec4<f32> {
    let eye = globals.camera_pos.xyz;
    let bent = curved(point);
    return globals.view_proj * vec4<f32>((bent - eye) * (1.0 - pull), 0.0) + globals.view_proj * vec4<f32>(eye, 1.0);
}

@vertex
fn vs_outline_mask(in: OutlineInput) -> @builtin(position) vec4<f32> {
    return outline_clip(in.position, OUTLINE_MASK_PULL);
}

// The band: every pixel within `OUTLINE_PIXELS` of an edge of the target on
// the screen (`outline::push_face`). Each edge comes as a strip, the width
// either side of it and past both its ends; this places the strip's corners
// and hands the fragment the edge's two ends, and `fs_outline_band` keeps the
// pixels within the width of the edge -- a capsule round it. The union of the
// capsules, less the target's own pixels, is the silhouette grown by the
// width: one round bend at every corner, nothing past it.
struct OutlineBandOutput {
    @builtin(position) clip_position: vec4<f32>,
    // Where this point of the strip is on the screen, and the edge's two
    // ends, in heights of half the screen with square pixels.
    @location(0) @interpolate(linear) here: vec2<f32>,
    @location(1) @interpolate(flat) end_a: vec2<f32>,
    @location(2) @interpolate(flat) end_b: vec2<f32>,
};

fn outline_width() -> f32 {
    return OUTLINE_PIXELS * 2.0 / 1080.0;
}

@vertex
fn vs_outline_band(in: OutlineInput) -> OutlineBandOutput {
    var out: OutlineBandOutput;
    out.clip_position = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    out.here = vec2<f32>(0.0);
    out.end_a = vec2<f32>(0.0);
    out.end_b = vec2<f32>(1.0);
    // The face's surface is the mask's, not the band's: folded to a point,
    // so its triangles draw nothing.
    if (in.role < -0.5) {
        return out;
    }
    let across = in.next.y;
    // On the edge itself pulled only as far as the mask is (twice, to win
    // against a neighbour's coplanar face as the mask wins against its own);
    // the strip's outer sides by the whole band's pull, so the pull grows
    // across the line as the floor in front of a foot rises toward the eye --
    // and an edge buried under the grass comes through as a sliver at most.
    let pull = select(OUTLINE_BAND_PULL, OUTLINE_MASK_PULL * 2.0, abs(across) < 0.5);
    let clip = outline_clip(in.position, pull);
    let other = outline_clip(in.prev, pull);
    // An end at or behind the eye has no place on the screen: an edge
    // crossing the near plane is cut there by the screen's own edge, which
    // needs no line. The whole strip folds away.
    if (min(clip.w, other.w) < 0.02) {
        return out;
    }
    let aspect = vec2<f32>(globals.fog_params.w, 1.0);
    let here = clip.xy / clip.w * aspect;
    let there = other.xy / other.w * aspect;
    let span = here - there;
    let length_on_screen = length(span);
    // An edge seen end on is a point, and its capsule a disc.
    let along = select(vec2<f32>(1.0, 0.0), span / max(length_on_screen, 1e-9), length_on_screen > 1e-7);
    let side = vec2<f32>(-along.y, along.x);
    // A little over the width, so the round end's last pixels are inside the
    // strip rather than cut by its square corner.
    let reach = outline_width() * 1.1;
    let placed = here + (along + side * across) * reach;
    out.clip_position = vec4<f32>(placed / aspect * clip.w, clip.zw);
    out.here = placed;
    out.end_a = here;
    out.end_b = there;
    return out;
}

@fragment
fn fs_outline_band(in: OutlineBandOutput) -> @location(0) vec4<f32> {
    let span = in.end_b - in.end_a;
    let t = clamp(dot(in.here - in.end_a, span) / max(dot(span, span), 1e-12), 0.0, 1.0);
    if (length(in.here - (in.end_a + span * t)) > outline_width()) {
        discard;
    }
    return vec4<f32>(OUTLINE_INK, 1.0);
}

@fragment
fn fs_outline() -> @location(0) vec4<f32> {
    return vec4<f32>(OUTLINE_INK, 1.0);
}

// `shadow_coord` taken and not read, for the reason `fs_held` gives.
@fragment
fn fs_actor(
    in: VertexOutput,
    @location(10) shadow_coord: vec3<f32>,
    @location(11) @interpolate(flat) albedo: vec3<f32>,
) -> @location(0) vec4<f32> {
    return actor_colour(in, albedo, in.lambert);
}

@fragment
fn fs_actor_shadowed(
    in: VertexOutput,
    @location(10) shadow_coord: vec3<f32>,
    @location(11) @interpolate(flat) albedo: vec3<f32>,
) -> @location(0) vec4<f32> {
    return actor_colour(in, albedo, shadowed_lambert(in.lambert, in.light_terms.x, shadow_coord, in.view_distance, vec3<f32>(0.0), false));
}
// ---- end of the models ----

// Solid terrain: no `discard` anywhere in this entry point.
//
// That is the entire reason there are two. A fragment shader that can
// discard forces the GPU to run it before it knows whether the fragment
// survives, so hardware early-depth rejection is disabled for every draw
// using that shader. With one shared shader, the alpha cutout that makes
// leaves work was costing early-Z on all the terrain -- which is most of
// the triangles in the frame, and exactly what the near-to-far draw
// order exists to let the depth test throw away cheaply.
// **Six flat colours, one per face direction, for the speck hunt.**
//
// Flat black found the holes with sky behind them and was blind to the
// rest: a crack between a block's side and the block *behind* it shows
// that block, and black through black is black. Painted by direction,
// the side is one colour and whatever shows through the crack is
// another, so a hole is a pixel of the wrong colour among its
// neighbours whatever is behind it. Saturated and far apart so that no
// blend of two of them is a third. The sky stays the white clear.
fn speck_colour(face: f32) -> vec4<f32> {
    let f = u32(face + 0.5);
    if (f == 0u) { return vec4<f32>(1.0, 0.0, 0.0, 1.0); }
    if (f == 1u) { return vec4<f32>(0.0, 1.0, 0.0, 1.0); }
    if (f == 2u) { return vec4<f32>(0.0, 0.0, 1.0, 1.0); }
    if (f == 3u) { return vec4<f32>(1.0, 1.0, 0.0, 1.0); }
    if (f == 4u) { return vec4<f32>(1.0, 0.0, 1.0, 1.0); }
    return vec4<f32>(0.0, 1.0, 1.0, 1.0);
}

@fragment
fn fs_solid(in: VertexOutput) -> @location(0) vec4<f32> {
    // Flat black, so that what is *not* black is the answer. See
    // `fs_cutout` above and `FrameParams::speck_hunt`.
    if (globals.texture_params.w > 0.5) {
        return speck_colour(in.lambert);
    }
    // The fetch, or the flat colour standing in for it. The branch is on
    // a module constant, so it is uniform and `sample_block`'s derivatives
    // are legal inside it; one arm is dead before the driver sees it.
    var sampled: vec4<f32>;
    if (SKIP_TEXTURE) {
        sampled = FLAT_ALBEDO;
    } else {
        sampled = sample_block(in.uv, in.tex_layer);
    }
    // **A hole drawn solid is not a hole -- it is what was behind it.**
    //
    // The complaint this fixes, in the player's words: *"при выключении
    // прозрачной листвы текстуры становятся будто 32 на 32"*. Turn the
    // cutout off and a canopy comes out a flat, pale green tile with no
    // detail in it at all -- which is exactly what a low-resolution
    // texture looks like, and exactly what was being drawn.
    //
    // The reason is one step upstream and is itself correct: every
    // invisible texel of a cutout picture is given the average colour
    // of its visible neighbours before the atlas is built (see
    // `texture::bleed_into_transparency`), so that mips and bilinear
    // taps average leaf colours rather than black. Drawn *solid*, that
    // smear is what shows: a third of the leaf tile is the mean of the
    // rest of it, and a picture that is one third its own average is a
    // picture with a third less detail.
    //
    // So the hole is shaded rather than shown. Behind a gap in a canopy
    // is the inside of the tree, which is darker than the leaf facing
    // the sun; multiplying by `HOLE_SHADE` puts that back and the
    // canopy reads as foliage again. It costs one compare and one
    // multiply, on the fragments of a picture that has holes at all --
    // every ordinary block texture is opaque and takes the `1.0` branch
    // without a memory access.
    //
    // **This is every canopy past the see-through line**, not only the
    // "solid everywhere" end of it: a chunk meshed past
    // `ClientSettings::transparent_leaves_chunks` sends its leaves through
    // this pass (`MeshBuffers::leaves_solid`, `renderer::cutout_range`),
    // so without the shade the same smear was on every distant canopy in
    // the default configuration.
    let solid_hole = step(sampled.a, ALPHA_CUTOFF);
    let filled = vec4<f32>(
        sampled.rgb * mix(1.0, HOLE_SHADE, solid_hole),
        sampled.a,
    );
    // **The footprint is a derivative pair on every terrain fragment**, and
    // it exists only to fade the block-to-block shade out at range (see
    // `MOTTLE_FADE_FROM`). Under `SKIP_MOTTLE` nothing reads it, so it is
    // not taken -- otherwise the ablation would leave half of what it is
    // meant to be measuring in place.
    var footprint = NO_FOOTPRINT;
    if (!SKIP_MOTTLE || GROUND_LOOK) {
        footprint = cell_footprint(in.uv);
    }
    return shade(in, filled, footprint);
}

/// How dark a hole in a cutout picture is drawn when the picture is
/// drawn solid.
///
/// A little over half. Dark enough that the gaps read as depth rather
/// than as a lighter shade of the same green, light enough that a
/// canopy does not turn into a black lattice at noon -- which is what
/// the first attempt at 0.25 looked like.
const HOLE_SHADE: f32 = 0.55;

// **The water's picture is a glint, and a glint is seen only from above,
// along the surface.**
//
// `terrain/water.png` is a blue field crossed by light dashes, and the
// dashes are what make a lake read as rippled: the sky caught on the
// slopes of the wavelets. They were painted on the surface whatever the
// eye was doing, at three quarters of the colour (`WATER_ALPHA`), and that
// was the "светлые полосы под водой" the owner saw twice over:
//
// * **from under the water** the lid is a ceiling a block or less over the
//   eye and every dash on it ran out to the vanishing point -- a fan of
//   pale rays over a swimmer's head (`what_a_swimmer_sees`, and the shipped
//   game under the sea at -82, 64.3, 199 of world `12345`). Nothing glints
//   from below: the underside of a surface is the water's own colour
//   wherever it is not a window onto the sky;
// * **from above a shallow bed**, looking down into it, the dashes lay at
//   three quarters strength over the sand the window showed, all one way,
//   and read as stripes painted on the bed -- a picture has nothing that
//   puts them on the surface instead.
//
// So the dashes are weighed as a reflection is: by how flat the eye looks
// along the surface, the square of `1 - steep`, the way Schlick rises at the
// grazing end. The far end of a lake keeps every ripple it had; the water
// at a player's feet, looked down into, is its colour and its bed; and from
// under the surface it is the picture's mean, its own coarsest mip -- one
// fetch at a fixed level, no derivative, so it is legal wherever it is
// called.
//
// Rejected: a separate, dash-free picture for the underside. It is one more
// layer of a full atlas for what the mip chain already holds, and it would
// still show the dashes from above over the bed.
fn water_glint(in: VertexOutput, sampled: vec4<f32>) -> vec4<f32> {
    if (in.translucent == 0u) {
        return sampled;
    }
    let mean = textureSampleLevel(block_textures, block_sampler, in.uv, i32(animated(in.tex_layer)), 16.0);
    var glint = 0.0;
    if (globals.extra.z < 0.5 && (in.mottled & UPWARD_BIT) != 0u) {
        // `shade_cell` is half a block under the face: put back up, as
        // the alpha does.
        // The fragment's own distance, for the lid's reason: see there.
        let rise = abs(in.shade_cell.y + 0.5 - globals.camera_pos.y);
        let flat = 1.0 - clamp(rise / max(distance(in.shade_cell + vec3<f32>(0.0, 0.5, 0.0), globals.camera_pos.xyz), 0.001), 0.0, 1.0);
        glint = flat * flat;
    } else if (globals.extra.z < 0.5) {
        // A side, seen from the air: a fall or a step in a stream, which
        // is looked at across rather than into. Its picture as it was.
        glint = 1.0;
    }
    return vec4<f32>(mix(mean.rgb, sampled.rgb, glint), sampled.a);
}

// Leaves. Same shading, plus the cutout -- and the early-Z cost, which
// is now paid only by the handful of chunks that contain a tree.
@fragment
fn fs_cutout(in: VertexOutput) -> @location(0) vec4<f32> {
    return cutout_shaded(in);
}

// **The water, through the one entry point bound to what it mirrors**
// (`engine::reflection`): looks where the lid's mirrored ray goes -- the sky
// at the Sky step, the screen's ray at Screen, the mirrored world at Full --
// and hands what it found to the water lid (`water_sky_seen` and the rest),
// then shades the fragment exactly as `fs_cutout` does. Everything the water
// pass draws comes through here: the lid, its sides, and from under it, where
// nothing is looked up.
@fragment
fn fs_water(in: VertexOutput) -> @location(0) vec4<f32> {
    if (WATER_REFLECT >= 1u && in.translucent != 0u && (in.mottled & UPWARD_BIT) != 0u && globals.extra.z < 0.5) {
        let surface = in.shade_cell + vec3<f32>(0.0, 0.5, 0.0);
        let ray = surface - globals.camera_pos.xyz;
        let mirrored = vec3<f32>(ray.x, -ray.y, ray.z);
        water_probed = true;
        // The sky, lifted as the lid lifts its own: a wavelet's slope sends
        // the eye higher up the sky than a flat mirror would (`WATER_RIPPLE_LIFT`).
        let level = length(mirrored.xz);
        let lifted = vec3<f32>(mirrored.x, mirrored.y + WATER_RIPPLE_LIFT * max(level, 1e-3), mirrored.z);
        // The screen and the dome must sample the same ray.
        // Switching to the dome at a shoreline used to displace the cloud.
        let dome_ray = select(lifted, mirrored, WATER_REFLECT >= 2u);
        water_sky_seen = textureSampleLevel(water_sky, water_linear, reflection_dome_uv(dome_ray), 0.0).rgb;
        if (WATER_REFLECT >= 2u) {
            // Both settings that copy the scene can reuse its clouds wherever it
            // holds it: see `water_frame_sky`.
            let framed = water_frame_sky(mirrored);
            water_sky_seen = mix(water_sky_seen, ungrade(framed.rgb), framed.a);
        }
        var found = false;
        if (WATER_REFLECT >= 3u && water_probe.plane.y > 0.5 && abs(surface.y - water_probe.plane.x) < MIRROR_SLACK) {
            // The mirrored frame was drawn with its picture turned left for
            // right (`reflection::mirror_view_proj`), so it is read back so.
            let uv = vec2<f32>(1.0 - in.clip_position.x / water_probe.plane.z, in.clip_position.y / water_probe.plane.w);
            let mirror = textureSampleLevel(water_mirror, water_linear, uv, 0.0);
            // Premultiplied by what it covered: the mirror's clear is
            // nothing at all, so a filtered edge between a trunk and the sky
            // is the trunk's colour at the share it covers. What it did not
            // cover is open sky, known -- not a bank to be guessed at.
            // Taken back out of the grade it was drawn through: see `ungrade`.
            water_world_seen = vec4<f32>(ungrade(mirror.rgb / max(mirror.a, 1e-3)), mirror.a);
            water_open = 1.0;
            found = true;
        }
        if (WATER_REFLECT >= 2u && !found) {
            water_world_seen = water_screen(surface, mirrored);
        }
    }
    return cutout_shaded(in);
}

// **The sky in the mirrored direction as the frame itself drew it**, the
// Full step's: rgb its colour, a how sure -- nought off the frame, behind
// the eye, or where the frame shows the world rather than the sky there.
//
// The owner's "включил максимальные ... такая же мыльная каша": the mirrored
// world was already the shore's own pixels (`MirrorResolution::Full`), and a
// calm lake from a hill was still mush, because what most of a lake mirrors
// is the sky, and the sky came from the dome (`reflection::DOME_SIZE`). That
// picture is 512 texels round the compass -- seven tenths of a degree each,
// four to six pixels of a frame at the player's fov, filtered -- and it is
// drawn by `sky_in`, the flat deck, while the High sky over it is the marched
// volume (`engine::clouds`): the clouds in the water were soft *and* other
// clouds than the ones over them. A dome four times finer took the softness
// and left the wrong clouds (`target/sharp_reflections`, the ablation).
//
// The sky is at infinity, so the frame's pixel in a direction is the sky in
// that direction from any eye on the lake: a point at infinity projected
// (`w` nought) is exact, and the copy the screen's ray reads (`water_scene`)
// holds the sky drawn, volume and sun and all, with its distance past
// `SCREEN_SKY`. Read by `textureLoad`, the nearest pixel: the mirror lands
// on the frame at its own scale, and a filter would only soften it. A lake
// looked down into mirrors the sky behind and above the eye, off the top of
// the frame -- the case the dome exists for, and it is still read there,
// faded into over `SCREEN_EDGE` so the seam is not a line on the water.
//
// The lift a wavelet gives the dome's lookup (`WATER_RIPPLE_LIFT`) is not
// taken here: the Full step is the calm mirror, and the world over this sky
// is mirrored without one (`water_mirror`), so a lifted sky stood its clouds
// a few degrees off the trees they were behind.
//
// Rejected: the volume marched again from under the water into the dome.
// The march is the frame's dearest pass after the terrain, at a quarter of
// the frame (`clouds::MARCH_SCALE`), and the dome would still be a texel to
// every few pixels -- a second march to arrive at a softer copy of what the
// frame already holds.
fn water_frame_sky(dir: vec3<f32>) -> vec4<f32> {
    let clip = globals.view_proj * vec4<f32>(dir, 0.0);
    if (clip.w <= 1e-4) {
        return vec4<f32>(0.0);
    }
    let uv = vec2<f32>(clip.x / clip.w * 0.5 + 0.5, 0.5 - clip.y / clip.w * 0.5);
    let edge = min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y));
    if (edge <= 0.0) {
        return vec4<f32>(0.0);
    }
    let size = vec2<f32>(textureDimensions(water_scene));
    let shown = textureLoad(water_scene, vec2<i32>(min(uv * size, size - 1.0)), 0);
    if (shown.a < SCREEN_SKY) {
        return vec4<f32>(0.0);
    }
    return vec4<f32>(shown.rgb, smoothstep(0.0, SCREEN_EDGE, edge));
}

// **`grade` undone**, near enough, for a picture the water reads that was
// drawn through it: the mirrored world (`fs_solid`, `fs_cutout`) and the
// frame's own sky (`water_frame_sky`). The lid grades what it mirrors with
// itself, so a graded picture mixed in was graded twice -- the second
// pass took another tenth of the saturation and bent the top of the curve
// again, and the trees in a still lake came out greyer and paler than the
// trees over it, a milky film the eye reads as soft. The dome is drawn
// ungraded for this very reason (`fs_sky_dome`); these two cannot be, as
// they are the frame's own pipelines.
//
// The steps backwards: the lift, the warmth (its weight taken from the
// graded luma rather than the one it was computed from), the curve, which
// is exact per channel, then the foliage's olive and the saturation about
// the luma it kept. Those last two hang on how much of a leaf the colour
// is, which `grade` read off the colour it started from: read here off the
// colour as it comes back and read again, three times, which lands a leaf
// within a level of where it began. Left out, a crown in the water came
// back a dozen levels redder than the crown over it (the test below).
//
// Rejected: drawing the mirror ungraded. `grade` is the last line of every
// terrain entry point, and the mirror draws through the terrain's own
// pipelines so that what it shows is what the bank looks like; a second
// variant of `fs_solid` and `fs_cutout` for one switch at their end is two
// more pipelines to keep in step for what this does in a dozen operations.
fn ungrade(colour: vec3<f32>) -> vec3<f32> {
    if (!GRADE) {
        return colour;
    }
    var g = max((colour - GRADE_LIFT) / (vec3<f32>(1.0) - GRADE_LIFT), vec3<f32>(0.0));
    let l = clamp(dot(g, GRADE_LUMA), 0.0, 1.0);
    let rest = 1.0 - l;
    g = g / (vec3<f32>(1.0) + GRADE_WARM * (6.75 * l * rest * rest));
    // The curve's ceiling is its gain: a channel at it came from no finite
    // light, so it is held a hair under.
    let ceiling = (1.0 + GRADE_CURVE) * GRADE_GAIN;
    g = min(g, vec3<f32>(ceiling * 0.98));
    g = g * GRADE_CURVE / (vec3<f32>(ceiling) - g);
    var foliage = clamp((g.g - max(g.r, g.b)) / (g.g + 1e-4) * 2.5, 0.0, 1.0);
    var back = g;
    for (var i = 0; i < 3; i++) {
        // The olive pushed red a share of the way toward green.
        let push = foliage * GRADE_OLIVE;
        var h = g;
        if (h.g > h.r) {
            h.r = (h.r - push * h.g) / (1.0 - push);
        }
        let luma = dot(h, GRADE_LUMA);
        back = vec3<f32>(luma) + (h - vec3<f32>(luma)) / mix(GRADE_SATURATION, GRADE_FOLIAGE_SATURATION, foliage);
        foliage = clamp((back.g - max(back.r, back.b)) / (back.g + 1e-4) * 2.5, 0.0, 1.0);
    }
    return max(back, vec3<f32>(0.0));
}

// **Where in the sky's picture a direction is** (`fs_sky_dome` in sky.wgsl,
// which is the inverse): the compass across, and the square root of the
// height's sine down from the top. Below the horizon is the horizon's row.
fn reflection_dome_uv(dir: vec3<f32>) -> vec2<f32> {
    let unit = dir * inverseSqrt(max(dot(dir, dir), 1e-8));
    let around = atan2(unit.z, unit.x) * 0.15915494 + 0.5;
    return vec2<f32>(around, 1.0 - sqrt(clamp(unit.y, 0.0, 1.0)));
}

// **What of the world a mirror nothing looked into probably sees**, at a
// mirrored ray `steep` over the horizon off water `depth` cells deep: the
// Off and Sky steps everywhere, and the Screen step where its ray left the
// frame. Low rays run into whatever stands round the water, and how high
// that stands goes with how near the bank is -- which a column's depth
// says: shallow water is near its bank, and a marsh is ringed by its trees
// (`WATER_BANK_RISE_NEAR`), where the open sea looked along really does
// mirror the haze at its far edge (`WATER_BANK_RISE`, and the bank's colour
// lost into the haze with distance in the lid). A guess, and named as one:
// it is what is left when nothing could look, and the steps above it look.
fn water_bank(steep: f32, depth: f32) -> f32 {
    let near = 1.0 - smoothstep(2.0, 12.0, depth);
    return 1.0 - smoothstep(0.0, mix(WATER_BANK_RISE, WATER_BANK_RISE_NEAR, near), steep);
}

// **The screen's ray**: from `start` on the lid along `dir`, through the
// world as it was drawn before the water (`water_scene`, its distance from
// the eye in the alpha). Steps that grow (`SCREEN_FIRST`, `SCREEN_GROWTH`) so
// the reed at the water's edge and the hill across the lake are both met in
// twenty; the first step that lands behind what the screen shows, by no
// more than a step, is a hit, and four halvings put it on the surface.
//
// Returns the colour found and how sure of it, which fades to nothing at the
// screen's edge (`SCREEN_EDGE`) and at the end of the reach. A ray that
// leaves the frame comes back with nothing and the lid guesses the bank
// (`water_bank`); one that stays on the frame to its end over nothing but
// the sky sets `water_open`, and the lid mirrors the sky without a guess.
//
// Rejected: marching in screen space, a pixel at a time. The cheaper loop on
// a long ray, and the wrong one here: a lake looked along mirrors along rays
// a few pixels long on the screen and hundreds of blocks long in the world,
// and steps sized in the world are what find a bank a hundred blocks off.
fn water_screen(start: vec3<f32>, dir: vec3<f32>) -> vec4<f32> {
    let size = vec2<f32>(textureDimensions(water_scene));
    let eye = globals.camera_pos.xyz;
    let unit = dir * inverseSqrt(max(dot(dir, dir), 1e-8));
    var near = 0.0;
    var step = SCREEN_FIRST;
    var last = vec2<f32>(0.5, 0.5);
    var last_depth = 0.0;
    for (var i = 0; i < SCREEN_STEPS; i++) {
        let far = near + step;
        let at = water_screen_uv(start + unit * far);
        if (at.z <= 0.0 || any(at.xy < vec2<f32>(0.0)) || any(at.xy > vec2<f32>(1.0))) {
            // Off the frame, or behind the eye: nothing known.
            return vec4<f32>(0.0);
        }
        let shown = textureLoad(water_scene, vec2<i32>(min(at.xy * size, size - 1.0)), 0).a;
        let behind = distance(start + unit * far, eye) - shown;
        if (behind > 0.0 && behind < max(step * 2.0, SCREEN_THICK)) {
            var lo = near;
            var hi = far;
            var hit = at.xy;
            for (var j = 0; j < 4; j++) {
                let mid = 0.5 * (lo + hi);
                let half_at = water_screen_uv(start + unit * mid);
                let half_shown = textureLoad(water_scene, vec2<i32>(clamp(half_at.xy * size, vec2<f32>(0.0), size - 1.0)), 0).a;
                if (distance(start + unit * mid, eye) > half_shown) {
                    hi = mid;
                    hit = half_at.xy;
                } else {
                    lo = mid;
                }
            }
            // A depth discontinuity (e.g. the near shore against the sky)
            // can pass the coarse thickness test without intersecting the
            // ray. As the eye moved, that foreground pixel was dragged into
            // an arc. Check the refined hit, not the whole march step.
            let candidate = start + unit * hi;
            let offset = candidate - eye;
            let radial = max(length(offset), 1e-4);
            let depth = textureLoad(water_scene, vec2<i32>(min(hit * size, size - 1.0)), 0).a;
            let error = radial - depth;
            let surface_y = eye.y + offset.y * (depth / radial);
            if (error > max(0.06, step / 16.0 + radial * 0.002) || surface_y < start.y - 0.03) {
                return vec4<f32>(0.0);
            }
            let colour = textureSampleLevel(water_scene, water_linear, hit, 0.0).rgb;
            let edge = min(min(hit.x, 1.0 - hit.x), min(hit.y, 1.0 - hit.y));
            let reach = SCREEN_FIRST * (pow(SCREEN_GROWTH, f32(SCREEN_STEPS)) - 1.0) / (SCREEN_GROWTH - 1.0);
            let sure = smoothstep(0.0, SCREEN_EDGE, edge) * (1.0 - smoothstep(0.6, 1.0, hi / reach));
            // The captured bank is already graded, just like the planar
            // mirror. The water will grade the composite once more.
            return vec4<f32>(ungrade(colour), sure);
        }
        near = far;
        step = step * SCREEN_GROWTH;
        last = at.xy;
        last_depth = shown;
    }
    // The whole reach on the frame and nothing met: open sky if the last
    // look was at the sky, and a distance too great to tell if it was not.
    if (last_depth > SCREEN_SKY) {
        // The adjacent ray can end just off-screen. Fade the open-sky
        // evidence as well as hits, or that boundary cuts a wedge in the sea.
        let edge = min(min(last.x, 1.0 - last.x), min(last.y, 1.0 - last.y));
        water_open = smoothstep(0.0, SCREEN_EDGE, edge);
    }
    return vec4<f32>(0.0);
}

// A point of the world on the screen: xy the frame's uv, z its depth ahead
// of the eye (the clip w), which is nought or less behind it.
fn water_screen_uv(point: vec3<f32>) -> vec3<f32> {
    let clip = about_the_eye(point);
    let w = max(clip.w, 1e-4);
    return vec3<f32>(clip.x / w * 0.5 + 0.5, 0.5 - clip.y / w * 0.5, clip.w);
}

// The body of `fs_cutout`, shared with `fs_water`.
fn cutout_shaded(in: VertexOutput) -> vec4<f32> {
    // **The speck hunt keeps the holes shut.** A leaf block is a
    // silhouette with a hundred gaps in it, every one of them showing
    // the sky, and counting those was how three earlier attempts at
    // this measured foliage and called it a crack. Here the cut-out is
    // switched off, so a canopy is one solid black shape and the only
    // white left in the frame is a pixel the mesh failed to cover. See
    // `FrameParams::speck_hunt`.
    if (globals.texture_params.w > 0.5) {
        return speck_colour(in.lambert);
    }
    // As in `fs_solid`: the fetch or the flat colour. `FLAT_ALBEDO` is
    // opaque so the `discard` below keeps every fragment, and the ablation
    // measures a cheaper scene rather than a smaller one.
    var sampled: vec4<f32>;
    if (SKIP_TEXTURE) {
        sampled = FLAT_ALBEDO;
    } else {
        sampled = sample_cutout(in.uv, in.tex_layer);
        // The water comes through this pass: see `water_glint`.
        sampled = water_glint(in, sampled);
    }
    // Before the cut-out throws anything away: see `shade`.
    let cell_px = cell_footprint(in.uv);

    // Leaf textures carry alpha-0 texels, and without this they were
    // drawn as whatever colour happened to sit under them -- a solid
    // block of it, since the pass does not blend. This is the whole of
    // the fix for "trees are cubes".
    if (sampled.a < ALPHA_CUTOFF) {
        discard;
    }
    return shade(in, sampled, cell_px);
}

// **The cut-out's depth alone**, for `opt::cutout_prepass`: the same
// alpha decision `fs_cutout` makes -- the same function, so the two
// cannot disagree about a texel -- and no colour (the pipeline writes
// none). The shading draw that follows passes only where its depth
// matches what this laid down, so each pixel of a canopy is shaded once
// instead of once for every leaf face behind it that the discard let
// through before the nearer one arrived. The speck hunt keeps its holes
// shut here too, or the prepass would open them under it.
@fragment
fn fs_cutout_depth(in: VertexOutput) -> @location(0) vec4<f32> {
    if (globals.texture_params.w > 0.5 || SKIP_TEXTURE) {
        return vec4<f32>(0.0);
    }
    let sampled = sample_cutout(in.uv, in.tex_layer);
    if (sampled.a < ALPHA_CUTOFF) {
        discard;
    }
    return vec4<f32>(0.0);
}

// The cracks on the block being mined.
//
// **This does not draw anything. It decides how much darker the block
// underneath gets**, and the pipeline multiplies rather than blends --
// so what ends up on screen is the block's own texture, its own light
// and its own fog, with the damage taken out of it. Nothing is laid over
// it.
//
// The difference is not subtle at the two moments that matter. Laid over
// the top, the cracks carried a brightness of their own: they had to, or
// they would be invisible on a block being mined in a cave, where the
// light on that face is zero. So they were drawn at full brightness --
// grey damage glowing faintly on a black wall, reading as a decal
// hanging in front of the block rather than as the block giving way. And
// on a bright sunlit face the same fixed grey was too weak to see.
// A multiplier has neither problem, because it has no colour of its own:
// it takes a share of whatever is already there, so the damage is as
// dark as the block is and no darker.
//
// `mix` rather than the sampled colour outright: the crack images are
// transparent everywhere except the damage, so alpha is what says
// "there is a crack here" and the undamaged texels have to come out as
// 1.0 -- multiplying by a transparent black texel would paint the face
// solid black.
@fragment
fn fs_crack(in: VertexOutput) -> @location(0) vec4<f32> {
    let sampled = sample_block(in.uv, in.tex_layer);
    return vec4<f32>(mix(vec3<f32>(1.0), sampled.rgb, sampled.a), 1.0);
}

// ---- prints in the ground (`engine::tracks`) ----
//
// **They draw nothing either: they say how much darker or lighter the
// ground already drawn gets**, as the cracks above do, so a print in sand is
// the sand's colour in the sand's light. The pipeline doubles the multiply
// (`dst * src * 2`), so a half here is "no change" -- and the shade read out
// of the picture is divided by `TRACK_NEUTRAL` to make its flat grey exactly
// one. See `engine::tracks` for why a multiply and not a picture of a print.

struct TrackInput {
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<f32>,
    // Which way across the ground the picture's u runs, then its v (x, z).
    @location(2) axes: vec4<f32>,
    // The shade's layer, and the normal map's above sixteen bits.
    @location(3) layers: u32,
    // Sky light, block light, and how plain the print still is (0..255).
    @location(4) look: u32,
};

struct TrackOutput {
    // Invariant for `VertexOutput`'s reason.
    @invariant @builtin(position) clip_position: vec4<f32>,
    // Centroid for `VertexOutput`'s reason: the sampler repeats, and a
    // coordinate a hair outside the quad would fetch the far edge.
    @location(0) @interpolate(perspective, centroid) uv: vec2<f32>,
    @location(1) @interpolate(flat) layers: u32,
    @location(2) view_distance: f32,
    // Sky light, block light, plainness, and how deep the ground lets the
    // print go (`tracks::print_depth`).
    @location(3) @interpolate(flat) light: vec4<f32>,
    @location(4) @interpolate(flat) axes: vec4<f32>,
    // Where the sun's shadow map is read, and where the voxels' sun walk
    // starts from: only the shadowed entry point reads them.
    @location(5) shadow_coord: vec3<f32>,
    @location(6) at: vec3<f32>,
};

// What a byte of 188 decodes to through the atlas's sRGB curve: the grey
// `tools/textures/draw_tracks.py` writes for "no change", in the shade and in both
// halves of the normal map. Must match `NEUTRAL_BYTE` there.
const TRACK_NEUTRAL: f32 = 0.50289;

// What the depth byte of a print's `look` is a fraction of
// (`tracks::DEEPEST_PRINT`; `the_shader_unpacks_a_print_s_depth_with_the_number_that_packed_it`).
const TRACK_DEEPEST: f32 = 2.0;
// How many texels wide the edge between two of a print's texels is drawn
// once the print is about to melt: a fresh print is as crisp as the ground's
// own pixels and an old one is soft, which is the other half of reading its
// age after its paleness. See `sample_print` and `tracks::strength`.
const TRACK_AGE_SOFT: f32 = 1.0;
// The light a flat patch of ground gets that is not the sun's beam, in the
// beam's own units: what the relief's ratio is taken against. About the
// fill and the floor of `shade_lit_sky` at noon; it only sets how deep the
// shaded wall of a print goes, and the pictures chose it.
const TRACK_FILL: f32 = 0.32;

@vertex
fn vs_track(in: TrackInput) -> TrackOutput {
    var out: TrackOutput;
    let world = in.position;
    out.clip_position = about_the_eye(curved(world));
    // **Pulled toward the eye by twice a decal's nudge** (`DECAL_DEPTH`): a
    // print lies flush on the snow cover, which is itself a nudged decal, and
    // has to win against it as surely as the cover wins against the turf.
    let over = max(abs(globals.camera_pos.y - world.y), 0.05);
    out.clip_position.z = out.clip_position.z - 2.0 * DECAL_SCALE * (DECAL_DEPTH + DECAL_SLOPE / over) * out.clip_position.w;
    out.uv = in.uv;
    out.layers = in.layers;
    out.view_distance = length(world - globals.camera_pos.xyz);
    out.light = vec4<f32>(
        f32(in.look & 15u) / 15.0,
        f32((in.look >> 4u) & 15u) / 15.0,
        f32((in.look >> 8u) & 255u) / 255.0,
        f32((in.look >> 16u) & 255u) / 255.0 * TRACK_DEEPEST,
    );
    out.axes = in.axes;
    // The ground's own lift off its face for the map (`shadow_bias.x`), so a
    // print is in shadow exactly where the snow round it is.
    let lifted = world + vec3<f32>(0.0, globals.shadow_bias.x, 0.0);
    out.shadow_coord = (globals.shadow_view_proj * vec4<f32>(lifted, 1.0)).xyz;
    out.at = world + vec3<f32>(0.0, LAMP_LIFT, 0.0);
    return out;
}

// **A print's picture, fetched as crisply as a block's**: `sample_block`'s
// snap to the texel under magnification (`crisp_uv`), which a print needs
// more than a block does -- its sixteen texels are spread over a third of a
// block, and fetched plainly they were the one smeared thing on a ground of
// hard-edged pixels. `soft` widens the ramp between texels to that many
// texels, which is how an old print is drawn blurred with no second fetch.
//
// Gradients taken here, before anything branches, so callers fetch first.
fn sample_print(uv: vec2<f32>, layer: u32, soft: f32) -> vec4<f32> {
    let resolution = globals.texture_params.x;
    let ddx = dpdx(uv);
    let ddy = dpdy(uv);
    if (resolution <= 0.0) {
        return textureSampleGrad(block_textures, block_sampler, uv, i32(layer), ddx, ddy);
    }
    let ramp = max(sqrt(ddx * ddx + ddy * ddy) * resolution, vec2<f32>(max(soft, 1e-5)));
    let snapped = crisp_uv(uv, resolution, min(ramp, vec2<f32>(1.0)));
    let spread = select(vec2<f32>(1.0), vec2<f32>(0.0), ramp < vec2<f32>(1.0));
    return textureSampleGrad(block_textures, block_sampler, snapped, i32(layer), ddx * spread, ddy * spread);
}

// The factor, given the two fetches and how much of the sun's beam reaches
// this patch of ground (one in the open, less in a shadow).
fn track_factor(in: TrackOutput, shade: vec4<f32>, tilt: vec4<f32>, sun_reach: f32) -> vec4<f32> {
    let plain = in.light.z;
    // **Deeper in a drift** (`tracks::print_depth`): the packed floor darker
    // and the walls steeper by the same factor, so a stride into a metre of
    // snow is a hole and the same stride in a dusting a mark. Clamped below
    // a whole tilt: a wall past vertical is a normal under the ground.
    let deep = in.light.w;
    // The packed floor and the dark walls, faded with age.
    let albedo = max(mix(1.0, shade.r / TRACK_NEUTRAL, plain * deep), 0.0);
    // The tilt of the ground at this texel, in the picture's own frame, and
    // turned onto the ground the way the foot pointed. Flattened with age:
    // an old print is shallow as well as pale.
    var across = (tilt.rg - vec2<f32>(TRACK_NEUTRAL)) * 2.0 * plain * deep;
    let steep = length(across);
    if (steep > 0.95) {
        across = across * (0.95 / steep);
    }
    let up = sqrt(max(1.0 - dot(across, across), 0.0));
    let normal = normalize(vec3<f32>(
        in.axes.x * across.x + in.axes.z * across.y,
        up,
        in.axes.y * across.x + in.axes.w * across.y,
    ));
    // **How much more or less of the beam the tilted texel catches than the
    // flat ground it is drawn over** -- the ground's own half-Lambert, asked
    // of both, so a print at dawn throws long shade off its walls and one at
    // noon barely any, and at night (when `half_lambert` has no direction)
    // none. Under open sky only, and only as far as the beam reaches.
    //
    // **In colour, not only in amount**: the beam is the sun's colour and the
    // rest is the sky's fill (`sun_color`, `fill_color`, both at luminance
    // one), so a wall turned from a low sun keeps the blue of the sky and
    // loses the warm of the sun -- the blue shade in a footprint in snow at
    // evening -- where a grey ratio would only have made it darker.
    let beam = globals.sun.w * in.light.x * sun_reach * SUN_SHARE;
    let fill = TRACK_FILL * globals.fill_color.rgb;
    let sun = beam * globals.sun_color.rgb;
    let relief = (fill + sun * half_lambert(normal)) / max(fill + sun * half_lambert(vec3<f32>(0.0, 1.0, 0.0)), vec3<f32>(1e-4));
    var factor = albedo * relief;
    // ...and nothing at all in the fog, which the ground under it already
    // wears: a multiply would darken the fog itself. The same ramp
    // `shade_lit_sky` draws it with.
    if (globals.extra.w > 0.5 && !SKIP_FOG) {
        let fog_start = globals.fog_params.x;
        let fog_end = max(globals.fog_params.y, fog_start + 1.0);
        let t = clamp((in.view_distance - fog_start) / (fog_end - fog_start), 0.0, 1.0);
        factor = mix(factor, vec3<f32>(1.0), t * t);
    }
    return vec4<f32>(clamp(factor, vec3<f32>(0.0), vec3<f32>(2.0)) * 0.5, 1.0);
}

@fragment
fn fs_track(in: TrackOutput) -> @location(0) vec4<f32> {
    // Both fetches before anything branches: they take the pixel quad's
    // derivatives.
    let soft = (1.0 - in.light.z) * TRACK_AGE_SOFT;
    let shade = sample_print(in.uv, in.layers & 65535u, soft);
    let tilt = sample_print(in.uv, in.layers >> 16u, soft);
    return track_factor(in, shade, tilt, 1.0);
}

// `fs_track`, where the sun casts shadows: the beam's share is what the
// shadow map leaves of it, so a print in the player's shadow keeps its shade
// and loses the relief only the sun gives it.
@fragment
fn fs_track_shadowed(in: TrackOutput) -> @location(0) vec4<f32> {
    let soft = (1.0 - in.light.z) * TRACK_AGE_SOFT;
    let shade = sample_print(in.uv, in.layers & 65535u, soft);
    let tilt = sample_print(in.uv, in.layers >> 16u, soft);
    let lambert = half_lambert(vec3<f32>(0.0, 1.0, 0.0));
    let shadowed = shadowed_lambert(lambert, in.light.x, in.shadow_coord, in.view_distance, in.at, true);
    let reach = clamp((shadowed - LAMBERT_FLOOR) / max(lambert - LAMBERT_FLOOR, 1e-4), 0.0, 1.0);
    return track_factor(in, shade, tilt, reach);
}

// **Told the footprint rather than taking it**: `fs_cutout` throws its
// holes away with `discard` before it gets here, and a derivative taken
// after that is one taken where some of the quad has gone.
fn shade(in: VertexOutput, sampled: vec4<f32>, cell_px: f32) -> vec4<f32> {
    return shade_lit_sky(in, sampled, in.lambert, in.light_terms.x, cell_px);
}

// `shade`, told how much of the beam this face catches rather than
// reading it off the vertex -- which is the one number a shadow changes.
// See `shadowed_lambert`.
//
// **The one the models use**, and so the one that may not take a
// derivative: `actor_colour` calls it past a branch that returns, which
// is not uniform control flow. It hands `NO_FOOTPRINT` down, and nothing
// reads it -- a model carries no `mottled` bit. See `cell_footprint`.
fn shade_lit(in: VertexOutput, sampled: vec4<f32>, lambert: f32) -> vec4<f32> {
    return shade_lit_sky(in, sampled, lambert, in.light_terms.x, NO_FOOTPRINT);
}

// How much of the world one screen pixel covers here, in blocks.
//
// **Measured on the texture coordinate, which costs nothing.** The
// terrain's `uv` is in *cells* -- a merged rectangle four blocks wide
// hands the vertex a four, and a small face hands it sixteenths (see
// `terrain_vertex`) -- so the screen derivative of `uv` is already blocks
// to the pixel, and `sample_block` takes that very derivative one line
// earlier to choose its filtering. Taken this way the two are the same
// expression and the compiler keeps one.
//
// It was the derivative of `shade_cell` instead, with a `length` on each:
// its own pair of derivatives and two square roots on every terrain
// fragment, which measured 0.2 ms of a 3.2 ms frame at 1920x1080 on the
// forest of `where_the_shadows_spend_the_frame` -- six per cent of the
// frame to fade a hash out. The same form as `ramp` in `sample_block`
// costs nothing that was not already being paid.
//
// **Only the terrain's entry points may call this**, and they call it
// before anything branches. A derivative is only defined in uniform
// control flow, and `shade_lit`'s other callers are past a branch.
fn cell_footprint(uv: vec2<f32>) -> f32 {
    let across = abs(dpdx(uv)) + abs(dpdy(uv));
    return max(across.x, across.y);
}

// What a caller with no footprint to give hands over: nought, which is a
// block filling the screen -- the answer that changes nothing for
// anything that has no `mottled` bit to read it.
const NO_FOOTPRINT: f32 = 0.0;

// **How much of the blocks' own shade survives at this size.**
//
// `mottled_shade` is a hash of the cell under the fragment: one value a
// block, with no mip chain and nothing to filter it. While a block is
// several pixels across that is exactly the point of it. Once a block is
// under two pixels it is being sampled below its own spacing, and the
// answer is a fresh lottery every time the sample point moves -- which on
// a far plain is every frame the eye moves at all. The report was "при
// прыжке на дистанции в плоскости видны искажения": a jump lifts the eye
// a block and a half straight up, the whole far ground slides at once,
// and the noise redraws itself across all of it.
//
// Measured over a flat sand plain at 1920x1080 with the player's own
// settings (`what_a_jump_does_to_a_distant_plane`), the hash put 3.3
// levels of 255 of roughness into the row just under the horizon and 1.9
// into the row at the player's feet: *more* where it cannot be made out
// than where it can, which is the signature of something sampled under
// its own spacing.
//
// So it is faded out over the last sizes at which it is legible, which is
// what a mip chain would do to it -- a cell smaller than a pixel averages
// to one, and one is where the fade ends. The fade begins at two pixels a
// block, which is the point past which there is nothing to see either
// way, and the hash is skipped entirely beyond it.
//
// **Rejected: fading by distance.** The fault is a *grazing* one. Ground
// seen nearly edge-on is a block to the pixel at thirty blocks, and the
// same ground looked at square on is eighteen pixels to the block there;
// a distance that was right for the horizon would have taken the shade
// off the wall a player is standing next to.
const MOTTLE_FADE_FROM: f32 = 0.5;
const MOTTLE_FADE_TO: f32 = 1.5;

// **How much of the moon a face sees: the sky straight over it, and no
// other.** "Лунный свет проходит сквозь шалаш." The night's light -- the
// beam and the fill, which are the moon's once the sun is down, and the
// floor the moon lifts -- went by the sky level itself, and the sky level is
// a flood: under a roof it is one less a cell in from the open, so the floor
// of a lean-to with the meadow a cell away was 13 or 14 of 15 -- measured,
// 86% as moonlit as the meadow, while by day the shadow map put the same
// floor in shade. The moon casts no shadow map (see
// `shadow::strength`), so the flood is the only thing that knows a roof is
// there, and what it says about one is exactly this step: only a column
// open to the sky keeps the full fifteen (`lighting`: the sky falls straight
// down for nothing and loses a level a cell sideways). So the moon is taken
// as falling straight down, as the flood's sun does, and a face sees it in
// full at fifteen, half at fourteen -- a cell in under an eave -- and none
// at thirteen.
//
// Rejected: *a shadow map from the moon*. It is the sun's pass run all night
// for a light a tenth of the floor the night already has, on the phone the
// pass is off on, and the sun's pass is skipped at night for exactly that
// reason. Rejected too: *the lean-to's cells dark to the light engine*, which
// darkens what stands in them by day as well; they are dimmed by two levels
// only (`types::light_opacity`), which is what takes the column under them
// off fifteen.
fn moon_seen(sky_level: f32) -> f32 {
    return smoothstep(13.0 / 15.0, 1.0, sky_level);
}

// How far into the night it is, 0 by day and 1 once the sun is a fifth under
// the horizon: the ramp `Sky::night_floor` eases the moon in over, so the
// light the moon is let through by and the floor it lifts change together.
// The sun's height is read off the direction its light travels.
fn moon_night() -> f32 {
    return 1.0 - smoothstep(-0.2, 0.0, -globals.sun.y);
}

// `shade_lit`, told what sky the sun's share is scaled by -- which is the
// flood fill's everywhere but where real shadows are cast (see `sun_sky`)
// -- and how big a block is here, for `MOTTLE_FADE_FROM`.
fn shade_lit_sky(in: VertexOutput, drawn: vec4<f32>, lambert: f32, sky_for_sun: f32, cell_px: f32) -> vec4<f32> {
    // **At night the beam and the fill are the moon's** (`Sky::sun_intensity`
    // is the moon's light once the sun is down), and the moon is seen only
    // where the sky is seen straight up: see `moon_seen`.
    let night = moon_night();
    let sun_sky = mix(sky_for_sun, moon_seen(sky_for_sun), night);
    let sky_fill = mix(in.light_terms.x, moon_seen(in.light_terms.x), night);
    // The cut of a turf hangs its mat's roots and moss over its picture
    // before anything lights it. See `cut_fringe`.
    var sampled = drawn;
    if (GROUND_LOOK && (in.mottled & CUT_BIT) != 0u) {
        sampled = vec4<f32>(cut_fringe(in, drawn.rgb, cell_px), drawn.a);
    }

    let sky_level = in.light_terms.x;
    let block_level = in.light_terms.y;
    let ao = in.light_terms.z;

    // **Light is a colour, not a number.**
    //
    // It used to be one scalar multiplying the albedo, and that is the
    // single biggest reason the world looked moulded rather than built:
    // scaling a colour keeps its hue and its saturation exactly, at
    // every brightness, so a face in shadow was the same colour as the
    // face beside it in sun, only quieter. Nothing real behaves that
    // way. Outdoors the direct light is warm and the light filling its
    // shadows comes from the sky and is blue, and the *difference*
    // between those two is what the eye reads a surface by.
    //
    // Both colours arrive at luminance one and the two shares sum to
    // one, so none of this changed how bright anything is. See
    // `Sky::sun_color`.
    let sun_term = sun_sky * globals.sun.w * lambert * SUN_SHARE;
    // **The torch in the player's own hand**, folded into the block
    // light rather than added after it -- see `carried_level`. It is a
    // lamp, so it goes where the lamps go, and the `max` two lines down
    // is then doing its job for a torch as well as for a hearth.
    let fire_reach = max(block_level, carried_level(in.view_distance));
    let block_term = fire_reach * globals.extra.x;

    // The brightest source wins rather than the two adding -- the
    // standard voxel approximation, and the reason a torch in daylight
    // does not blow a wall out to white. Component by component, so a
    // warm lamp still warms a face the cool sky is already lighting.
    var direct = max(sun_term * globals.sun_color.rgb, block_term * FIRE_COLOR);
    var light_floor = AMBIENT_COLOR;

    // **Past the Simple step, the floor of the half-Lambert is the sky's.**
    //
    // Half-Lambert gives a face turned away from the sun a third of the
    // light a face toward it gets, and Simple paints that third in the
    // sun's colour -- so the north side of a block at sunset is a dim
    // orange, and a shadow is the lit ground at a lower volume. That
    // third is not sunlight. It stands for the light from the sky and
    // from the ground around, which is what reaches a surface the sun
    // cannot, and outdoors that is blue.
    //
    // So the sun's share is split where the floor is: what is above it
    // keeps the sun's colour, what is below it takes the fill's. **The
    // amount is exactly Simple's** -- the same `sun_term`, and a mix of
    // two colours both at luminance one -- so nothing is brighter or
    // darker than it was; a face in shade is cooler and a face in sun is
    // as warm as the key. It also keeps the torch rule: the brighter of
    // the sky and the fire still wins, component by component, as before.
    //
    // A shadow falls out of this for free. `shadowed_lambert` takes a
    // face down to the floor, the floor is the sky's colour, and the
    // shadow of a tree is the blue of the sky rather than a dark patch of
    // the ground's own colour.
    //
    // **The sky takes seven tenths of the floor, not all of it**, and the
    // pictures decided that. Handing it the whole floor was right for
    // shade and wrong for everything the sun actually lights: a face
    // only half turned to a golden-hour sun has a lambert near 0.55, the
    // floor is 0.35 of that, and a key that was two thirds sky blue came
    // out neutral green -- golden hour photographed with the sun at the
    // camera's back was the same picture at every step. At seven tenths
    // a shaded face keeps three tenths of the sun's hue and a lit one
    // about three quarters, which is warm light on cool shade rather than
    // cool light everywhere. The amount is untouched either way.
    //
    // Written multiplied out. The idea is `sun_term * mix(fill, sun,
    // 1 - SKY_OF_FLOOR * LAMBERT_FLOOR / lambert)`, and since `sun_term`
    // carries a `lambert` the division cancels exactly: what is left is
    // the sun's colour at `lambert` less `SKY_OF_FLOOR * LAMBERT_FLOOR` of
    // it handed to the sky. No divide and no clamp -- the mix factor
    // cannot leave 0..1, because `lambert` never falls below the floor --
    // on a line every terrain fragment runs.
    if (LIGHTING >= 1u) {
        let skylit = sun_sky * globals.sun.w * SUN_SHARE;
        // `min`, because a shadowed fragment's floor can be under
        // `LAMBERT_FLOOR` (`SHADOW_FLOOR`), and handing the sky more than
        // the beam there is would push the sun's colour negative -- black
        // shade with a coloured fringe. Everywhere else `lambert` is at or
        // over the floor and this is the constant it always was.
        let handed = select(SKY_OF_FLOOR, VIVID_SKY_OF_FLOOR, VIVID) * min(lambert, LAMBERT_FLOOR);
        var key_light = skylit * (lambert * globals.sun_color.rgb - handed * (globals.sun_color.rgb - globals.fill_color.rgb));
        var fire = FIRE_COLOR_WARM;
        if (VIVID) {
            // The moon dimmer (`VIVID_MOON_BEAM`), a pale picture lifted
            // less (`VIVID_PALE`), and the fire's colour by its reach
            // (`VIVID_FIRE_INNER`).
            let pale = dot(sampled.rgb, GROUND_LUMA);
            key_light = key_light * mix(1.0, VIVID_MOON_BEAM, night) * (1.0 - VIVID_PALE * pale * pale * pale);
            let near = fire_reach * fire_reach;
            let glare = near * near * near * near;
            fire = mix(mix(VIVID_FIRE_OUTER, VIVID_FIRE_MIDDLE, fire_reach), VIVID_FIRE_INNER, glare);
        }
        direct = max(key_light, block_term * fire);
        light_floor = mix(AMBIENT_COLOR, MOONLIT_FLOOR, sky_level);
    }

    // ...and the sky fills what the beam missed, in proportion to how
    // much sky the face can actually see. A cave has none, which is
    // exactly right.
    let fill = sky_fill * globals.sun.w * SKY_SHARE * globals.fill_color.rgb;

    // **A floor, not a tax.** This used to add the ambient to whatever
    // the sun and the sky had already given, and by day that is
    // invisible -- noon is fifty times it. At midnight it was more than
    // half the light on an open meadow: measured on a lit stone wall
    // with the night floor at 0.03, the ground came out at 13.5 levels
    // of 255, of which 7 were this term. So a player asking for a
    // darker night was asking about a constant (`NIGHT_INTENSITY`) that
    // could only ever reach a third of what they could see, and the
    // rest was a number meant to keep caves navigable.
    //
    // Taking the larger of the two is what "floor" meant all along, and
    // it is the same rule the line above uses for the sun against a
    // torch. Nothing that was lit is dimmer than the floor, so nothing
    // that was navigable stops being: a cave still gets exactly this
    // number, because a cave has neither of the other two. What goes is
    // the *addition*, and the addition is only ever significant where
    // the real light is as faint as the floor -- which is night, which
    // is the place it was making bright.
    // **The moon's share of the night.** A moonless night takes the floor
    // down under open sky and a full moon lifts it, **where the sky is seen
    // straight up** (`moon_seen`), so a cave, the inside of a hut and the
    // ground under a roof keep the floor they had. See `MOONLESS_FLOOR` in
    // `sky.rs`.
    light_floor = light_floor * (1.0 + globals.moon.w * moon_seen(sky_level));
    var light = max(direct + fill, globals.fog_params.z * light_floor);
    // Ambient occlusion darkens creases; strength is configurable so it
    // can be dialled down without touching the mesher.
    //
    // **Squared, so a seam is a shade and a corner is dark.** The mesher's
    // level counts how many of a corner's three neighbours are solid, and a
    // straight line of the darkening -- which this was -- took a third of
    // the strength off for one: every corner where a floor meets a wall, on
    // every block of every wall, came down by fifteen per cent at the
    // default strength and drew the grid of the world on the ground. The
    // player's word for it was "видны углы". Squared, one neighbour takes a
    // ninth of the strength (five per cent at the default), two take four
    // ninths, and a corner shut in on all sides still takes all of it --
    // the crease is kept where there is one. `mesh::corner_brightness`
    // weighs the corners the same way.
    let open = 1.0 - ao;
    let ao_factor = 1.0 - globals.extra.y * open * open;
    // ...and this block's own shade, so a wall of one texture is not a
    // hundred identical copies of it. See `BLOCK_VARIATION`.
    //
    // Worked out here rather than handed down from the vertex shader:
    // one quad is no longer one block, and a shade fetched per vertex
    // paints a whole merged rectangle in the colour of one of its
    // corners. See `shade_cell`.
    var variation = vec3<f32>(1.0);
    // Inside the flat branch, so nothing that is not a merged block pays
    // for the fade at all.
    if ((in.mottled & MOTTLED_BIT) != 0u && !SKIP_MOTTLE) {
        let mottle_seen = 1.0 - smoothstep(MOTTLE_FADE_FROM, MOTTLE_FADE_TO, cell_px);
        if (mottle_seen > 0.0) {
            variation = mix(vec3<f32>(1.0), mottled_shade(in.shade_cell), mottle_seen);
            // Open ground keeps a little of it: see `GROUND_MOTTLE`.
            if (GROUND_LOOK && (in.mottled & GROUND_BIT) != 0u) {
                variation = mix(vec3<f32>(1.0), variation, GROUND_MOTTLE);
            }
        }
    }
    light = clamp(light * ao_factor * variation, vec3<f32>(0.0), vec3<f32>(1.4));
    // ...and the marks of the pick on a face somebody is digging into. Off
    // the fine coordinate, which on a cut face is the place in the stone's
    // own picture: the marks sit on its texels. See `chip_shade`.
    //
    // **After the clamp, not inside it.** They were one more factor of
    // `variation`, and a factor under a clamp is a factor the clamp eats: in
    // a light bright enough to reach 1.4 a groove came out as bright as the
    // stone round it, and a little dimmer it came back -- so under a torch,
    // whose light breathes, the marks came and went with every flicker
    // ("трещины на блоке мерцают и зависят от света"). A mark cut into a
    // face is the same depth whatever is shining on it.
    if ((in.mottled & CHIPPED_BIT) != 0u) {
        light = light * chip_shade(in.uv);
    }
    // Everything above -- the beam, the fill, the floor, the occlusion and
    // the block-to-block shade -- thrown away in one line, so the driver
    // can drop the lot as dead. See `SKIP_LIGHT`.
    if (SKIP_LIGHT) {
        light = vec3<f32>(1.0);
    }
    // ...and the same throw-away, except that the four varyings the light
    // reads are read here, so the interpolation stays and only the
    // arithmetic goes. See `CHEAP_LIGHT` for what the pair of them
    // separates.
    if (CHEAP_LIGHT) {
        let carried = sky_level + block_level + ao + lambert;
        light = vec3<f32>(carried * 0.25);
    }

    // Tinted in proportion to how green the texel already is.
    //
    // This is what lets the *side* of a grass block take the colour: it
    // is one image of turf over dirt, and tinting the whole of it turns
    // the exposed earth savanna-yellow, which reads as a bug. Greenness
    // separates the two without a second texture, a second layer or a
    // bit in the vertex to say which is which -- the picture already
    // knows. For a leaf or a blade, every texel is green and the whole
    // thing is tinted; for soil the term is zero and nothing happens.
    //
    // Free for everything that is not foliage: the tint is white there,
    // so the mix has nothing to do either way.
    // Branching past this when the tint is white -- which is most of
    // the world -- was tried and measured: `solid` 0.402 ms against
    // 0.397, which is the noise. The same answer the sine-free hash and
    // the anisotropy gave, and for the same reason: this shader is not
    // waiting on its arithmetic.
    let green_excess = max(sampled.g - max(sampled.r, sampled.b), 0.0);
    let greenness = min(green_excess * 4.0, 1.0);
    // The source turf has very little red or blue. Redistribute only the
    // surplus green, in linear light, before both sunlight and backlighting.
    // Bark, petals, dry blades, snow and autumn litter keep their own hues.
    let pigment = select(0.0, green_excess, (in.mottled & FOLIAGE_BIT) != 0u);
    let albedo = sampled.rgb + pigment * vec3<f32>(0.23, -0.11, 0.12);
    // **The ground's own variation**, which moves the climate before it
    // tints anything: see `ground_variation`. Behind a flat flag, so a stone,
    // a plank and every model skip all of it, and behind a constant, so the
    // setting off is this file without it.
    var tint = in.tint;
    var ground = vec4<f32>(1.0, 1.0, 1.0, 0.0);
    var speckle = 0.0;
    if (GROUND_LOOK && (in.mottled & (GROUND_BIT | ROOTED_BIT)) != 0u) {
        let look = ground_variation(in.shade_cell.xz);
        if (in.water_depth < 0.0) {
            tint = ground_climate(u32(-in.water_depth + 0.5), look);
        }
        if ((in.mottled & GROUND_BIT) != 0u) {
            ground = ground_tone(look);
            speckle = look.w;
        }
    }
    // A negative tint is a surface tint and covers the whole texel -- see
    // `foliage_tint`. The branch is a select, not an `if`: see the note
    // above on what a branch here was measured to cost.
    let surface = in.tint.x < 0.0;
    let tinted = select(mix(vec3<f32>(1.0), tint, greenness), -in.tint, surface);
    // **Rain darkens what it falls on**, and nothing in this world got wet.
    //
    // Scaled by the sky the face can see, so a floor under a roof and the
    // whole of a cave stay dry, and by how much of the shower has actually
    // reached the ground (`Sky::rain_arrived`) rather than by how overcast
    // it is -- the cloud closes a good minute before the first drop, and a
    // meadow soaked by a sky that is merely grey is the same lie the other
    // way round. See `WET_DARKEN`.
    let wet = globals.weather.x * sky_level;
    var color = albedo * tinted * light * mix(1.0, WET_DARKEN, wet);
    // The ground's tone on what is not green (the soil, the sand, the dry
    // turf's straw), and its thin patches on what is: see `ground_tone`.
    // White and nought everywhere else, which is a multiply and a mix by
    // nothing.
    color = color * mix(ground.rgb, vec3<f32>(1.0), greenness) * (1.0 + GROUND_SPECKLE * speckle);
    color = mix(color, dot(color, GROUND_LUMA) * BARE_SOIL, ground.a * greenness);

    // **A leaf lit from behind glows**, and nothing in this world did.
    //
    // Free of a normal, which this fragment has not got: foliage glows when
    // the *eye* is down-sun of it -- the beam travelling along `sun.xyz` and
    // the view ray pointing the same way -- and in proportion to how little
    // of that beam the face itself catches, which is what a `lambert` at its
    // floor means. Both numbers are already here, and `sun_sky` is already
    // nought in the shadow of the trunk, so a leaf the sun cannot reach does
    // not light up.
    //
    // **Greenness and not a flag.** A leaf, a blade of grass and the turf on
    // top of a dirt block are the things this happens to and they have no bit
    // in common -- but the picture knows, the same way the foliage tint knows
    // (see the note above it). Stone's greenness is nought and it pays a
    // multiply. See `LEAF_GLOW`.
    if ((in.mottled & FOLIAGE_BIT) != 0u && greenness > 0.0) {
        let ray = in.shade_cell - globals.camera_pos.xyz;
        let through = max(dot(ray, globals.sun.xyz), 0.0) * inverseSqrt(dot(ray, ray) + 1e-8);
        let t2 = through * through;
        let t4 = t2 * t2;
        // How far this face is from facing the sun, 0 lit and 1 turned away.
        let turned = clamp((1.0 - lambert) / (1.0 - LAMBERT_FLOOR), 0.0, 1.0);
        let glow = LEAF_GLOW * greenness * t4 * t4 * turned * sun_sky * globals.sun.w;
        color = color + albedo * tinted * globals.sun_color.rgb * glow;
    }
    // Before the water and the fog, so it shapes the lit surface and
    // never the colour the world fades into: the fog's end has to be the
    // sky's colour exactly, and a shoulder over it would not be.
    if (LIGHTING >= 1u) {
        color = shoulder(color);
    }
    var distance = in.view_distance;

    // Under water, before fog and independently of it.
    //
    // This used to ride entirely on the fog, which meant pressing F --
    // the fog toggle -- made being submerged look exactly like being in
    // open air. Water is not haze: it absorbs red first and keeps
    // absorbing with depth, and that is a property of the medium rather
    // than a distance cue the player may switch off.
    if (globals.extra.z > 0.5) {
        // Beer-Lambert per channel, and **what it takes out is read off
        // the water's own colour**.
        //
        // It was three constants -- (0.42, 0.11, 0.06), red soaked up
        // fastest -- which is the right shape for a clear lake and the
        // wrong one for every other water there is: a marsh takes the
        // *blue* out first, which is the whole reason it is brown. The
        // fog colour under water is the murk of the water the head is in
        // (`water::WaterTint::murk`), so its hue already says which
        // channel survives; a channel that comes back at a fraction of
        // the brightest one is a channel this water eats, and the log of
        // that fraction is what a Beer-Lambert coefficient is.
        //
        // Rejected: a second uniform carrying the absorption. It would be
        // the same three numbers derived from the same colour, in a place
        // where nothing holds the two together -- and the last time two
        // halves of the underwater look were free to disagree, the far
        // bed stood out of the water in flat bright bands.
        let medium = max(globals.fog_color.rgb, vec3<f32>(1e-4));
        let share = medium / max(max(medium.r, medium.g), medium.b);
        let absorb = ABSORB_FLOOR - ABSORB_PER_LOG * log(share);
        let depth = distance + 1.5;
        color *= exp(-absorb * depth);
        // ...and everything trends toward the colour of the water rather
        // than to black, or deep water reads as a cave. The fog colour
        // unscaled: it is what `fs_sky` paints under water and what the fog
        // below finishes on, and it took all three agreeing to stop the far
        // bed standing out of the water in bands (see `water::WaterTint::murk`).
        let murk = clamp(depth / 26.0, 0.0, 0.85);
        color = mix(color, globals.fog_color.rgb, murk);
    }

    // **A sheet of water with no highlight on it is a sheet of plastic.**
    //
    // Every surface in this game was a perfect diffuser -- the same colour
    // returned in every direction -- so a lake gave back exactly what a
    // painted floor of the same blue would. Water is the one material whose
    // look the eye knows without being told, and it is the loudest thing in
    // a screenshot of a meadow.
    //
    // Two terms, both off the one cosine the alpha at the end of this
    // function already needs:
    //
    // * **the sky, by Fresnel** -- a window looked into and a mirror looked
    //   along, so the pond at the player's feet keeps its bed and the far
    //   end of the lake goes the colour of the horizon, which is what the
    //   fog colour *is*;
    // * **the sun, as a glitter** -- a tight lobe round the mirror
    //   direction, laid over the reflected sky.
    //
    // **Only the lid**, and only from above it. A water *side* is a cut
    // through the column with no sky over it (a depth past one is the top --
    // see the alpha below), and from under the surface this would be a
    // reflection of a sky the swimmer is not on the same side of.
    //
    // Before the fog, so the far end of a lake still fades into the horizon
    // rather than shining out of it, and after the shoulder, because a
    // highlight is allowed to be the brightest thing in the frame.
    // The legacy water branch does not subtract reflections from fog.
    var reflected_share = 0.0;
    // ---- the water lid: `engine::opt::water_as_before` swaps this for water_before.wgsl ----
    // **A water lid seen from the air, as a surface over a volume**: of what
    // the eye gets back from it, a share is the sky it mirrors (`mirror`), a
    // share is the bed's light that survived the column (`through`, less the
    // mirror's), and the rest is the water's own colour -- composed here, the
    // alpha included, because the reflectance and the depth are both *in* the
    // alpha: a mirror the sand shows through is not a mirror. `water::Lid` is
    // the same three shares on the CPU, where the tests can hold them.
    //
    // **What it replaced, and why each part was wrong** -- the owner's
    // "слишком прозрачная и светлая, а отражения почти не видно", taken apart
    // on the bank of seed 1337 (`water_repro::what_water_looks_like_from_its_bank`):
    //
    // * **The window looked into and the window looked along were nearly
    //   the same window.** The alpha was a window of a quarter to a half
    //   (`WATER_ALPHA`, `WATER_ALPHA_OVERHEAD`) closed by eight hundredths a
    //   block of path, so ten blocks of sea looked straight down into still
    //   showed a fifth of its bed, and the shallows from a standing eye showed
    //   half the sand under them, untinted. Light that has crossed a column of
    //   water is mostly gone: here the bed is what survives `WATER_EXTINCTION`
    //   per block of the *path*, the depth over the steepness, and nothing else.
    // * **The sky was mixed in at three tenths and left out of the alpha.** So
    //   at a grazing angle -- the one place a lake is a mirror -- the surface
    //   was a tenth sky and the rest the bed and the water, and the far end of a
    //   lake read as more glass. Here the sky's share is Fresnel's, under a
    //   ceiling for the waves (`WATER_MIRROR`), and it is opaque: what a
    //   surface reflects it does not also let through.
    // * **The sky it mirrored was the horizon's haze**, the palest colour in
    //   the sky, so even where the reflection was strong it whitened the water
    //   rather than making it look like the sky. Here it is the sky in the
    //   mirrored direction as `fs_sky` paints it -- haze at the horizon, the
    //   overhead blue seven degrees up -- raised by `WATER_RIPPLE_LIFT`, because
    //   a wavelet's slope sends the eye higher up the sky than a flat mirror
    //   would.
    //
    // **Reflecting the shore was rejected here once**, against the Adreno
    // 710's sixteen milliseconds, and it is the Screen and Full steps now --
    // a desktop's, never a phone's (`water::Reflections::offered`). What the
    // mirror sees is handed in by `fs_water`, the one entry point bound to
    // the pictures it is read from: the sky in the mirrored direction
    // (`water_sky_seen`), and over it what of the world the screen's ray or
    // the mirrored frame found there (`water_world_seen`). `fs_cutout`,
    // which nothing draws a lid through, finds neither and mirrors the
    // horizon's colour, which is the Off step.
    //
    // **Why swamp water looked along went one flat sky colour** -- "вода под
    // определённым углом становится цвета неба", the eye at the water's
    // level in a marsh. Three things at once, and the first is the one that
    // made it *flat*:
    //
    // * **What the mirror saw at a grazing angle did not depend on where it
    //   looked.** The mirrored ray of a fragment far off along the surface
    //   points at the horizon, and the sky there was the horizon's haze for
    //   every one of them -- the overhead blue only came in seven degrees
    //   up, the glow only toward the sun. With the eye a block or two over
    //   a marsh, the whole of the water in view is under five degrees, so
    //   the whole of it mirrored the same colour.
    // * **Fresnel had taken all of it.** Schlick under five degrees is past
    //   seven tenths, under the waves' ceiling four fifths of the pixel; the
    //   rest was the bed, gone under the column a grazing path crosses.
    // * **And marsh water has almost no colour of its own to set against
    //   that** -- peat is a twentieth of the haze's brightness
    //   (`WATER_PEAT_WARM`) -- so the fifth that was left was dark brown
    //   under four fifths of pale sky, and the sum was the sky.
    //
    // What a marsh at eye level really mirrors under five degrees is not the
    // sky at all: it is the far bank -- reeds and trunks and the dark under
    // them -- and the sky only over their tops. So that is what it mirrors
    // now: the world where the screen's ray or the mirror found it, and where
    // nothing could look (`Off`, `Sky`, or a ray that left the frame) the
    // world's likely share of a ray that low (`water_bank`) as a dark bank
    // fading into the haze with distance. Fresnel is untouched -- it is
    // right, and a grazing lake *is* mostly mirror; what was wrong was what
    // the mirror was shown.
    //
    // **The old water is not in this file.** `PRIMITIVE_OPT_WATER_LOOK=0` --
    // the before of every picture and timing of this -- is the text between
    // these two lines swapped for `water_before.wgsl` (`engine::opt::
    // water_as_before`), not a constant choosing between two branches: so
    // the before is the shader that shipped, character for character, and
    // the stock module carries one water rather than two.
    //
    // Every step draws the lid, Off included: the lake with no lid at all
    // (the old alpha below, the step that was called Off) was a window at
    // every angle, and from a marsh bank a window shows the mud.
    var lid_alpha = -1.0;
    if (in.translucent != 0u && (in.mottled & UPWARD_BIT) != 0u && globals.extra.z < 0.5) {
        // `shade_cell` sits half a block under the face, as the alpha below
        // has to put back for the same reason.
        let ray = in.shade_cell + vec3<f32>(0.0, 0.5, 0.0) - globals.camera_pos.xyz;
        // **The fragment's own distance, not `view_distance`.** That is a
        // length taken at the corners and interpolated straight across the
        // face, and a marsh is a few merged lids twenty blocks across: at
        // the eye's feet the corners' mean is a dozen blocks where the water
        // is one, so the water under a low eye was taken to be seen edge-on,
        // Fresnel made it a mirror, and it mirrored the sky. That is the
        // first half of "цвета неба" -- see the water lid.
        let reach = length(ray);
        // The corners of a merged ocean lid may already be in full fog
        // while the fragment is near. Interpolating their lengths drew
        // the quad's diagonal in sky colour near the edge of wide views.
        distance = reach;
        let steep = clamp(abs(ray.y) / max(reach, 0.001), 0.0, 1.0);
        // Schlick over water's own reflectance at normal incidence.
        let grazing = 1.0 - steep;
        let g2 = grazing * grazing;
        let mirrored = vec3<f32>(ray.x, -ray.y, ray.z);
        // The Off step mirrors the horizon's colour and nothing round the
        // sun, lifted by the ripple toward the overhead blue as `fs_sky`
        // paints it: the haze at the horizon, the blue from seven degrees
        // up, greyed as the deck closes -- a mirror of a blue sky under a
        // storm is a lake that has not noticed the storm. Every step above
        // it mirrors the sky itself (`water_sky_seen`).
        var sky_seen = globals.fog_color.rgb;
        let overhead = select(vec3<f32>(0.62, 0.74, 1.06), vec3<f32>(0.57, 0.72, 1.10), GRADE);
        let blue = mix(overhead, vec3<f32>(1.0), clamp(globals.sky_params.w, 0.0, 1.0));
        sky_seen = sky_seen * mix(vec3<f32>(1.0), blue, smoothstep(0.0, 0.12, steep + WATER_RIPPLE_LIFT));
        if (WATER_REFLECT >= 1u && water_probed) {
            sky_seen = water_sky_seen;
        }
        // Where nothing looked, the world's likely share of a ray this low,
        // as a bank darker than the sky over it and lost into the haze as
        // far off as the bank is likely to be; where something looked and
        // saw open sky (`water_open`), none.
        // At the scene-reflection steps a miss means unknown, not land.
        // The angle-only guess on a level pond is a circle centred on
        // the camera. Use the reflected sky for missing scene pixels.
        let bank = select(water_bank(steep, in.water_depth), 0.0, WATER_REFLECT >= 2u) * (1.0 - water_open);
        // The bank is as far again as the water it is mirrored in, and the
        // fog takes it as it takes any hill that far off: the same ramp.
        let bank_at = 2.0 * reach + WATER_BANK_BEYOND;
        let fogged = clamp((bank_at - globals.fog_params.x) / max(globals.fog_params.y - globals.fog_params.x, 1.0), 0.0, 1.0);
        let haze_light = dot(globals.fog_color.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
        let bank_colour = mix(WATER_BANK_HUE * (haze_light * WATER_BANK_SHADE), globals.fog_color.rgb, fogged * fogged);
        var seen = mix(sky_seen, bank_colour, bank);
        // ...and over both, the world where the screen's ray or the mirror
        // found it, by how sure of it they are.
        seen = mix(seen, water_world_seen.rgb, clamp(water_world_seen.a, 0.0, 1.0));
        let schlick = WATER_F0 + (1.0 - WATER_F0) * g2 * g2 * grazing;
        // The lid's two shares: `x` the sky it mirrors -- Fresnel under the
        // waves' ceiling -- and `y` the bed's light that survives the
        // column, the path being the depth over the steepness, with a floor
        // on the steepness so a ray along the surface still has an end.
        // `water::Lid::seen` is these on the CPU. Composed with the water's
        // own colour between them and un-premultiplied for the blend, which
        // multiplies by the alpha again; what is divided is never more than
        // the alpha's own share of it, so this cannot run away -- at its
        // smallest the lid is the water's colour.
        // A broader shoulder keeps a reflected bank legible halfway between
        // the horizon and straight down. Keep the narrow sun glitter below.
        let mirror_curve = WATER_F0 + (1.0 - WATER_F0) * g2 * g2;
        let lid = vec2<f32>(WATER_MIRROR * mirror_curve, exp(-WATER_EXTINCTION * max(in.water_depth, 1.0) / max(steep, WATER_GRAZE)));
        let alpha = 1.0 - (1.0 - lid.x) * lid.y;
        color = (color * (WATER_BODY_LIGHT * (1.0 - lid.x) * (1.0 - lid.y)) + seen * lid.x) / max(alpha, 1e-3);
        lid_alpha = alpha;
        // The reflected scene already contains the air to the bank, and
        // the reflected sky its own horizon. Fogging that light again
        // replaced the grazing reflection with a pale strip in the distance.
        if (water_probed) { reflected_share = lid.x / max(alpha, 1e-3); }
        // ...and the sun itself, where the mirrored ray points at it. Two
        // squarings and a cube rather than a `pow`, the way `glow_over`
        // shapes its halo -- through the same Fresnel as the sky, because
        // the sun is part of what the surface reflects, and through its own
        // ceiling (`WATER_GLITTER`, `WATER_SUN_PATH`): a highlight is a
        // highlight. Over the alpha as the rest is. Not where the mirror
        // sees the world: the sun behind a reflected tree is behind the tree.
        let facing = max(dot(mirrored, -globals.sun.xyz), 0.0) * inverseSqrt(dot(mirrored, mirrored) + 1e-8);
        let f2 = facing * facing;
        let f8 = f2 * f2 * f2 * f2;
        let f24 = f8 * f8 * f8;
        if (WATER_REFLECT >= 1u) {
            let open = (1.0 - bank) * (1.0 - clamp(water_world_seen.a, 0.0, 1.0));
            color = color + globals.sun_color.rgb * (globals.sun.w * WATER_GLITTER * WATER_SUN_PATH * schlick * f24 * f24 * open / max(alpha, 1e-3));
        }
    }
    // ---- end of the water lid ----

    // **The air between here and the eye**, which used to be nothing at all
    // until the fog began. See `AIR_DEPTH`.
    //
    // Under water this is left out: `absorb` and `murk` above are the same
    // idea in the medium that is actually there, measured, and running both
    // would take the colour out of a reef twice.
    //
    // Luminance is kept exactly -- the mix is between a colour and a grey of
    // its own weight, tinted by the sky's hue -- so this moves no exposure
    // and nothing anybody argued over. `fill_color` is the sky at luminance
    // one, already on the uniform for the shadow fill.
    if (globals.extra.z < 0.5 && !SKIP_FOG) {
        // **The fragment's own distance, squared, and not the vertex's.**
        //
        // `view_distance` is a `length` taken per vertex and interpolated
        // linearly, and linear interpolation of a distance sags in the
        // middle of a big quad -- by nothing anybody could see, until a term
        // that reads it applies to the near field. A merged rectangle
        // fourteen blocks across then shaded a few levels differently from
        // the same rectangle cut into its cells, which is precisely the
        // fault `a_block_wears_its_own_shade_however_many_blocks_the_quad_covers`
        // exists to catch, and it caught it.
        //
        // `shade_cell` is a *position*, interpolated perspective-correctly
        // and therefore exact across a planar quad however it is cut. Kept
        // squared so the curve needs no square root: the knee is still
        // `AIR_HALF`, and what changes is that the first twenty blocks take
        // less of the haze, which is what air does.
        let ray = in.shade_cell - globals.camera_pos.xyz;
        let far = dot(ray, ray);
        let luma = dot(color, vec3<f32>(0.2126, 0.7152, 0.0722));
        let air = AIR_DEPTH * far / (far + AIR_HALF * AIR_HALF);
        color = mix(color, luma * mix(globals.fill_color.rgb, vec3<f32>(1.0), AIR_GREY), air);
        // ...and, with the grade, the light the air *adds*. See `AIR_LIGHT`.
        if (GRADE) {
            color = mix(color, globals.fog_color.rgb, air * AIR_LIGHT);
        }
    }

    if (globals.extra.w > 0.5 && !SKIP_FOG) {
        let fog_start = globals.fog_params.x;
        let fog_end = max(globals.fog_params.y, fog_start + 1.0);
        // Squared falloff: closer to how real aerial perspective behaves
        // than a straight linear ramp, and it keeps the near field clear.
        let t = clamp((distance - fog_start) / (fog_end - fog_start), 0.0, 1.0);
        // **Toward the sunset, the distance is the sunset.** The same
        // `glow_over` the sky draws its horizon with, in the direction of
        // this fragment, so the far hills under a setting sun melt into
        // orange and the ones behind the player into dusk -- and the two
        // agree at the horizon in every direction.
        //
        // The direction comes from `shade_cell`, which is this fragment's
        // position half a block inside its face, already interpolated for
        // the mottling; half a block is nothing at the distances the fog
        // acts at, and a new interpolant would be paid for on every
        // fragment at every step. Skipped where the fog has not begun,
        // which is the whole near field.
        var fog_colour = globals.fog_color.rgb;
        if (LIGHTING >= 1u && t > 0.0) {
            fog_colour = glow_over(fog_colour, in.shade_cell - globals.camera_pos.xyz);
        }
        color = mix(color, fog_colour, t * t * (1.0 - reflected_share));
    }

    var alpha = sampled.a;
    if (lid_alpha >= 0.0) { alpha = lid_alpha; } else if (in.translucent != 0u) {
        // Deeper water lets less of its bed through. `max(_, 0.0)`
        // rather than trusting the byte: a depth of zero on a face
        // flagged translucent would otherwise brighten the water
        // instead of darkening it.
        let depth = max(in.water_depth - 1.0, 0.0);
        // **How steeply the eye looks through the surface.** The only
        // face that carries a depth past one is the top of the water
        // (`only_the_top_of_water_is_faded_by_the_column_under_it`), and
        // `shade_cell` sits half a block under that face -- so it is put
        // back up there, or the lid right over a swimmer's head reads as
        // seen edge-on. A side (depth one) needs no lift and its
        // exponent is zero anyway.
        let lift = select(0.0, 0.5, in.water_depth > 1.0);
        let steep = clamp(
            abs(in.shade_cell.y + lift - globals.camera_pos.y) / max(in.view_distance, 0.001),
            WATER_GRAZE,
            1.0,
        );
        let window = mix(1.0 - WATER_ALPHA, 1.0 - WATER_ALPHA_OVERHEAD, steep * steep * steep * steep);
        alpha = 1.0 - window * exp(-WATER_DEPTH_FADE * depth / steep);
    }
    // Last, after the fog, so the far hills and the sky they fade into are
    // graded alike and still meet without a line. See `grade`.
    return vec4<f32>(grade(color), alpha);
}

// ---------------------------------------------------------------------
// The sun's shadows. See `engine::shadow` for the design and for the
// two approaches this was chosen over.
//
// None of what follows is reached unless the player has turned shadows
// on *and* the sun is up: the game switches to these entry points
// rather than branching on a flag inside the ordinary ones, so the
// frame without shadows runs the code above and nothing else.
// ---------------------------------------------------------------------

// What half-Lambert leaves a face the sun cannot see. The shadow takes
// a lit face down to exactly this and no further, so a shaded top is as
// dark as the north side of the same block -- never darker, which is
// what "the sky still lights it" means.
const LAMBERT_FLOOR: f32 = 0.35;

// `VertexOutput`, plus where the fragment sits in the shadow map.
//
// A struct of its own because a vertex stage returns one struct and the
// ordinary one must not grow: an extra interpolant is paid for on every
// fragment of the frame, shadows or not.
struct ShadowedVertexOutput {
    // Invariant for `VertexOutput`'s reason: see there.
    @invariant @builtin(position) clip_position: vec4<f32>,
    @location(0) @interpolate(perspective, centroid) uv: vec2<f32>,
    @location(1) @interpolate(flat) tex_layer: u32,
    @location(2) view_distance: f32,
    @location(3) light_terms: vec3<f32>,
    @location(4) @interpolate(flat) lambert: f32,
    @location(5) @interpolate(flat) translucent: u32,
    @location(6) @interpolate(flat) tint: vec3<f32>,
    @location(7) shade_cell: vec3<f32>,
    @location(8) @interpolate(flat) mottled: u32,
    @location(9) @interpolate(flat) water_depth: f32,
    // Linear in the world, because the sun's camera is orthographic:
    // there is no divide to get wrong, and interpolating it across a
    // face gives exactly the point that fragment would project to.
    @location(10) shadow_coord: vec3<f32>,
    // Where the fires' shadows are looked up from: the fragment, just in
    // front of its face. See `LAMP_LIFT`.
    @location(11) lamp_point: vec3<f32>,
    // Which way the face looks (the face index `face_normal` reads), so a
    // fire behind its plane lights it no more than the flood fill's share.
    // See `lamp_faces`. Flat: one face, one direction.
    @location(12) @interpolate(flat) lamp_face: u32,
};

@vertex
fn vs_main_shadowed(in: VertexInput) -> ShadowedVertexOutput {
    let v = terrain_vertex(in);
    var out: ShadowedVertexOutput;
    out.clip_position = v.clip_position;
    out.uv = v.uv;
    out.tex_layer = v.tex_layer;
    out.view_distance = v.view_distance;
    out.light_terms = v.light_terms;
    out.lambert = v.lambert;
    out.translucent = v.translucent;
    out.tint = v.tint;
    out.shade_cell = v.shade_cell;
    out.mottled = v.mottled;
    out.water_depth = v.water_depth;

    // Looked up from a point pushed off the face along its normal. See
    // `shadow::NORMAL_OFFSET_TEXELS` for the seam along the foot of every
    // wall that this removes.
    let world = in.position + in.chunk_offset.xyz;
    let face = ((in.packed & LIGHT_MASK) >> 10u) & 7u;
    let normal = face_normal(face);
    let lifted = world + normal * globals.shadow_bias.x;
    out.shadow_coord = (globals.shadow_view_proj * vec4<f32>(lifted, 1.0)).xyz;
    out.lamp_point = world + normal * LAMP_LIFT;
    out.lamp_face = face;
    return out;
}

// Where `coord` (the main picture's clip coordinates) lands in the near
// picture, as a texture coordinate, and how much the near picture is to be
// believed there: one over most of it, falling to nought over the band before
// its rim, nought where there is no near picture at all. The near picture is
// the main one scaled about a point (`NearCache::plan`), so this is a multiply
// and an add and no interpolant.
fn near_place(coord: vec3<f32>) -> vec3<f32> {
    if (lamps.near.w < 0.5) {
        return vec3<f32>(0.0);
    }
    let at = coord.xy * lamps.near.x + lamps.near.yz;
    let rim = max(abs(at.x), abs(at.y));
    return vec3<f32>(at * vec2<f32>(0.5, -0.5) + vec2<f32>(0.5), 1.0 - smoothstep(NEAR_BLEND.x, NEAR_BLEND.y, rim));
}

// Where in the near picture, as a share of its half-width, the main one
// starts to take over and where it has: the last fifth or so, which at the
// usual 25 blocks is the last four. The near picture is retaken when the eye
// walks `NEAR_RECENTRE` (four blocks) from its centre, so the eye's own
// surroundings are always well inside the first number.
const NEAR_BLEND: vec2<f32> = vec2<f32>(0.78, 0.94);

// One filtered compare in the near picture or the main one. A branch rather
// than a texture handed in as an argument: a GLES shader cannot take a
// sampler as a parameter, and both pictures are read through one sampler.
fn sample_compare(near: bool, uv: vec2<f32>, depth: f32) -> f32 {
    if (near) {
        return textureSampleCompareLevel(near_map, shadow_sampler, uv, depth);
    }
    return textureSampleCompareLevel(shadow_map, shadow_sampler, uv, depth);
}

// How much of the sun one picture lets through at `uv`, 0..1: Hard's one
// squeezed compare or Soft's filter. `o` is the lookups' spacing in the
// picture's uv, and `blocks_across` how many blocks the picture spans, which
// turns the penumbra's width in blocks into its uv.
//
// Four hardware-filtered lookups a little apart, so sixteen texels vote:
// one alone gives a hard edge with a staircase a texel high, which up
// close is the grid of the map drawn on the ground.
// `textureSampleCompareLevel` rather than `textureSampleCompare`: it
// takes no derivatives, so it may sit behind the branches in
// `shadowed_lambert` that skip it for most of the screen.
fn filtered_share(near: bool, uv: vec2<f32>, depth: f32, o: f32, blocks_across: f32) -> f32 {
    var seen: f32;
    if (globals.shadow_bias.w > 0.5) {
        // **Hard shadows take one filtered compare** (`shadow::Mode::Hard`):
        // the hardware's own four texels around the point, bilinearly
        // weighted, in one lookup.
        //
        // **It read a single texel and compared it here**, `textureLoad`
        // and a `select`, which is in-or-out with nothing blended. That
        // was chosen against the filter on a canopy at 13:24 -- the
        // filtered read crossed from lit to shaded over 18 pixels where
        // the voxel walk crossed in 1 ("тени от листвы размытые",
        // `what_a_canopy_casts`) -- and the reason it survived was that
        // the picture is laid out in the world's own x and z
        // (`LightView::around`), so every edge a block has along either
        // axis is already a straight line of whole texels.
        //
        // **And the edges that are not along an axis are everything a
        // player digs.** The report was "что с тенями": a quarry's own
        // benches throw shadows across wide stone faces at whatever angle
        // the hour gives, and an unfiltered compare draws those as a
        // razor. Measured on the wall of `build_quarry` at
        // `shadow_distance` 192 (`where_a_walls_shadow_lands`), the far
        // edge of a five-block wall's shadow crossed from dark to lit in
        // **0.3 of a pixel** against Soft's 10.5 -- a step of a third of
        // the light with no pixel in between, which is not an edge the eye
        // reads as a shadow at all. It reads as the face being broken: two
        // triangles of different brightness with a seam down the middle.
        //
        // One filtered compare crosses in about a texel, which is where
        // this started -- but a texel is no longer what it was when the 18
        // pixels were measured. The spread that made a crown's shadow a
        // smudge was `SOFTNESS_TEXELS` at six tenths on *four* taps plus
        // the High ring at 2.2 times that: a footprint some three and a
        // half texels wide. The plain compare is one, and Soft still puts
        // eight taps over about three. So the two steps are a third apart
        // in edge and eight lookups to one in cost, which is the
        // distinction the step is for.
        //
        // Rejected, with their numbers, in `where_a_walls_shadow_lands`
        // and `what_the_shadow_steps_cost`:
        //
        // * **a bigger map at the same radius** -- 4096 is four times the
        //   depth-pass fill and four times the memory to halve a texel,
        //   and halving a texel halves the ramp as well, so it buys the
        //   sharpness back and not the edge;
        // * **snapping the map to its texel grid** -- already done
        //   (`ShadowCache::plan`, `a_still_block_stays_on_its_texel_while_
        //   the_camera_walks`), and it is about the edge crawling as the
        //   player walks, not about its width;
        // * **a bigger depth bias** -- moves the edge instead of softening
        //   it, and the measurement says the edge is already where it
        //   belongs: Hard and Soft put this wall's shadow in the same
        //   place to within seven hundredths of a block.
        //
        // **In the near picture the ramp is left whole.** Its texel is a
        // quarter of a main one or finer (`shadow::NearCache`), so the
        // filtered compare's own ramp there is already the width HARD_EDGE
        // squeezes the main picture's to -- and squeezed again it was a
        // quarter of that, a razor once more, with the near picture's own
        // texels along it as teeth four pixels apart at arm's length.
        //
        // **And in the near picture it is four compares, not one.** One
        // bilinear compare draws the right edge only along the picture's
        // own axes. Across them it draws the texels: the half-way contour of
        // four in-or-out texels blended by their distance runs straight
        // where they are straight and bends round every texel the edge
        // steps through, so a diagonal edge is a row of rounded teeth a near
        // texel apart. On the ground that is hidden: the Hard step answers
        // the blocks' shadows from the voxel walk and asks the picture only
        // for what moves. On a model it is all there is -- a model's cell
        // hands the ray to the picture (`MAP_STOPS`), an animal and a figure
        // are read from it whole -- and a model is what a player looks at
        // from a pace away, where a texel at the default 2048 is six or
        // seven pixels: "ступенчатые тени на 3д моделях"
        // (`model_shadow_steps::what_shadows_on_models_look_like`).
        // Four lookups half a texel round the point are a box two texels
        // wide, whose half-way contour follows the edge's own slope to a
        // fraction of a texel; squeezed to its middle half it crosses over
        // about the one texel the single compare did, so the edge is as
        // crisp as it was and straight.
        if (near && NEAR_LEAST_SPREAD > 0.0) {
            let h = NEAR_LEAST_SPREAD / f32(textureDimensions(near_map).x);
            let box = (sample_compare(true, uv + vec2<f32>(-h, -h), depth)
                + sample_compare(true, uv + vec2<f32>(h, -h), depth)
                + sample_compare(true, uv + vec2<f32>(-h, h), depth)
                + sample_compare(true, uv + vec2<f32>(h, h), depth)) * 0.25;
            seen = smoothstep(NEAR_HARD_EDGE.x, NEAR_HARD_EDGE.y, box);
        } else {
            let raw = sample_compare(near, uv, depth);
            seen = select(smoothstep(HARD_EDGE.x, HARD_EDGE.y, raw), raw, near);
        }
    } else {
        // **A shadow blurs with the distance to what casts it** (High and
        // up): a trunk's shadow is crisp at its foot and soft under the
        // crown -- «сделай размытие». How far the caster is comes from
        // four more compares against a reference lifted `PENUMBRA_PROBE`
        // blocks toward the sun: a texel still in shade there has its
        // caster further up than that. Not a blocker search by
        // `textureLoad`, which is the textbook way: on GLES a depth
        // texture read through a comparison sampler is a `sampler2DShadow`,
        // and a texel fetch from one does not compile -- the phone would
        // lose the shader for a softer edge.
        var spread = o;
        // **Never under half a texel in the near picture**, for the reason
        // the Hard step above gives. `SOFTNESS_TEXELS` is counted in the
        // picture's own texels, and with the sun over thirty degrees it is a
        // fifth of one: the four taps sat inside one texel's bilinear
        // footprint, eight lookups drew the single compare's teeth, and Soft
        // was as stepped on a model as Hard. The main picture keeps the fifth
        // -- its texels are four times the size and the voxel-straight edges
        // it was narrowed for are along its axes.
        if (near) {
            spread = max(spread, NEAR_LEAST_SPREAD / f32(textureDimensions(near_map).x));
        }
        if (LIGHTING >= 2u) {
            let range = DEPTH_BIAS_BLOCKS_SHADER / max(globals.shadow_bias.y, 1e-9);
            let lifted = depth - PENUMBRA_PROBE / range;
            let p = spread * 3.0;
            let far = 1.0 - (sample_compare(near, uv + vec2<f32>(p, 0.0), lifted)
                + sample_compare(near, uv + vec2<f32>(-p, 0.0), lifted)
                + sample_compare(near, uv + vec2<f32>(0.0, p), lifted)
                + sample_compare(near, uv + vec2<f32>(0.0, -p), lifted)) * 0.25;
            spread = spread + far * PENUMBRA_BLOCKS / blocks_across;
        }
        seen = (sample_compare(near, uv + vec2<f32>(-spread, -spread), depth)
            + sample_compare(near, uv + vec2<f32>(spread, -spread), depth)
            + sample_compare(near, uv + vec2<f32>(-spread, spread), depth)
            + sample_compare(near, uv + vec2<f32>(spread, spread), depth)) * 0.25;
        // **At the High lighting step, a second ring**: four more taps on the
        // axes, further out, averaged half and half with the first. Thirty-two
        // texels vote instead of sixteen, over a footprint nearly twice as
        // wide, so the edge of a tree's shadow is a soft penumbra rather than
        // a soft line -- for four more lookups on the fragments that reach
        // this far, which is what the step's cost table prices.
        if (LIGHTING >= 2u) {
            let r = spread * 2.2;
            let ring = sample_compare(near, uv + vec2<f32>(r, 0.0), depth)
                + sample_compare(near, uv + vec2<f32>(-r, 0.0), depth)
                + sample_compare(near, uv + vec2<f32>(0.0, r), depth)
                + sample_compare(near, uv + vec2<f32>(0.0, -r), depth);
            seen = seen * 0.5 + ring * 0.125;
        }
    }
    return seen;
}

// How much of the sun reaches this point, 0..1, with the fade toward
// the map's edge and the day's strength already applied.
//
// **Read from the near picture where there is one** (`shadow::NearCache`):
// the same shadows, round the player, four times as dense -- which is the
// whole of what took the staircase off the edge of a figure's shadow and
// the seam of sun off the foot of every wall. Past it the main picture, and
// over a band between them both, blended, so the change of density is not a
// line on the ground.
//
// `open_sky` is the Hard step's walk having seen open sky
// (`sun_visibility`): the blocks cast nothing here, and only what the walk
// cannot see -- an animal, a player, a dropped thing -- can, so only the
// near picture, which has them, is asked; outside it the answer is the
// walk's, lit.
//
// **A far caster's shadow is read at the middle of the receiver's texel**
// (`texel_lookup`, set by the terrain's two shadowed entry points): see
// `texel_snapped` for why, and `TEXEL_SHADOW_FROM` for which casters.
fn sunlit_share(coord: vec3<f32>, view_distance: f32, open_sky: bool) -> f32 {
    let uv = coord.xy * vec2<f32>(0.5, -0.5) + vec2<f32>(0.5);
    let depth = coord.z - globals.shadow_bias.y;
    if (any(uv <= vec2<f32>(0.0)) || any(uv >= vec2<f32>(1.0)) || depth >= 1.0) {
        return 1.0;
    }
    let near = near_place(coord);
    // The Hard step reads every caster at the texel's middle, figures too
    // -- but not on a model: see `TEXEL_SHADOW_FROM`.
    let hard = globals.shadow_bias.w > 0.5 && !on_a_model;
    var seen = 1.0;
    if (near.z > 0.0) {
        var near_uv = near.xy;
        var near_depth = depth;
        if (texel_lookup.w > 0.5) {
            // On Soft: four compares at the corners of the receiver's texel, against a
            // reference lifted `TEXEL_SHADOW_FROM` blocks toward the sun:
            // anything still in shade there has a caster higher than that
            // within the texel, and the whole texel takes the answer at its
            // middle. **Asked of the texel and not of the fragment**: asked
            // at the fragment, the sunlit gaps between a crown's leaves found
            // no caster over them, kept the exact lookup, and drew the edges
            // of the dapple as smoothly as before -- only the shaded parts
            // came out in texels (`desert_palm_0819`, first try). Asked
            // where every fragment of the texel asks it, the texel decides
            // once.
            let centre = near_place(texel_lookup.xyz).xy;
            let centre_depth = texel_lookup.z - globals.shadow_bias.y;
            // On Hard nothing is asked: every texel takes its middle's
            // answer, and the four compares are not paid for.
            var snap = 1.0;
            if (!hard) {
                let range = DEPTH_BIAS_BLOCKS_SHADER / max(globals.shadow_bias.y, 1e-9);
                let lifted = centre_depth - TEXEL_SHADOW_FROM / range;
                let r = 0.5 / (texel_lookup.w * lamps.near_soft.y);
                let high = sample_compare(true, centre + vec2<f32>(-r, -r), lifted)
                    + sample_compare(true, centre + vec2<f32>(r, -r), lifted)
                    + sample_compare(true, centre + vec2<f32>(-r, r), lifted)
                    + sample_compare(true, centre + vec2<f32>(r, r), lifted);
                // A single grazing tap should not move the entire lookup to
                // a different point. Blend across partly covered corners.
                snap = smoothstep(0.0, 1.0, 4.0 - high);
            }
            near_uv = mix(near_uv, centre, snap);
            near_depth = mix(near_depth, centre_depth, snap);
        }
        seen = filtered_share(true, near_uv, near_depth, lamps.near_soft.x, lamps.near_soft.y);
    }
    if (near.z < 1.0) {
        var far = 1.0;
        if (!open_sky) {
            // On Hard the main picture is read at the texel's middle as
            // well, so the line where the near picture hands over is not
            // a line where the ground's pixels stop.
            var far_uv = uv;
            var far_depth = depth;
            if (hard && texel_lookup.w > 0.5) {
                far_uv = texel_lookup.xy * vec2<f32>(0.5, -0.5) + vec2<f32>(0.5);
                far_depth = texel_lookup.z - globals.shadow_bias.y;
            }
            // The map is `2 * (radius + MARGIN)` blocks across.
            far = filtered_share(false, far_uv, far_depth, globals.shadow_params.w, 2.0 * (globals.shadow_params.z + 8.0));
        }
        seen = mix(far, seen, near.z);
    }
    // **Faded toward the picture's rim as well as toward the radius.** The
    // picture is laid out over the ground at the player's height
    // (`shadow::LightView::around`), and a receiver far above or below slides
    // across it -- at dawn a hillside up-sun can slide off. Faded over the
    // last twelfth of the square, that is a shadow thinning out on a far
    // slope rather than one cut off along a line.
    let rim = 1.0 - max(abs(coord.x), abs(coord.y));
    let edge = (1.0 - smoothstep(globals.shadow_params.y, globals.shadow_params.z, view_distance))
        * smoothstep(0.0, 0.08, rim);
    return 1.0 - (1.0 - seen) * globals.shadow_params.x * edge;
}

// **How much of the filtered compare's ramp the Hard step keeps.**
//
// One hardware compare answers with the four texels round the point
// bilinearly weighted, so its edge crosses over a whole texel. That is
// what Soft is for. Squeezed to the middle half of the ramp, Hard's edge
// crosses over about a quarter of a texel -- still a ramp, so a pixel on
// it is never the only pixel between full light and full shade, and still
// three or four times crisper than Soft over the same seat. Measured on
// the wall of `build_quarry`: see `what_the_shadow_steps_cost` for the
// table.
//
// Not nought and one: that is the `textureLoad` this replaced, and the
// razor it drew is the report this const exists for.
const HARD_EDGE: vec2<f32> = vec2<f32>(0.38, 0.62);

// How far apart the near picture's lookups are at the least, in its own
// texels, at both steps: half a texel round the point, so that four
// bilinear lookups are a box two texels wide and a diagonal edge comes out
// a line rather than the texels it steps through (`filtered_share`).
//
// Reasoned, not measured, against the two either side: a quarter makes the
// box a texel and a half, with the teeth lower and still there; a whole
// texel makes it three wide, and the Hard step's squeeze would have to
// throw two thirds of it away to stay crisp. Half is what was photographed
// (`model_shadow_steps`). `opt::near_raw_shadow` rewrites this line to
// nought, which is the single compare it replaced.
const NEAR_LEAST_SPREAD: f32 = 0.5;

// How much of the near picture's four-lookup ramp the Hard step keeps: the
// middle half. The box crosses over two texels, and the middle half of it
// is the one texel the single compare crossed over before -- the same
// crispness, without its teeth. `HARD_EDGE`'s quarter would be half a near
// texel, which is the razor the note at `HARD_EDGE` was written against.
const NEAR_HARD_EDGE: vec2<f32> = vec2<f32>(0.25, 0.75);

// `shadow::DEPTH_BIAS_BLOCKS`, so the depth bias in the globals gives the
// map's depth range back in blocks without another uniform.
const DEPTH_BIAS_BLOCKS_SHADER: f32 = 0.02;

// How far toward the sun a caster has to be, in blocks, before the edge
// it throws starts to widen: under that it is a step or a wall's foot,
// whose shadow should stay as crisp as it was.
const PENUMBRA_PROBE: f32 = 3.0;

// How much wider, in blocks, the taps spread for a caster well above the
// probe. A third of a block was tried first and washed a crown's shadow
// out (the shade under it went from 57 to 62 of 255 in
// `what_a_canopy_casts`); at 0.15 it went to 59 -- the penumbra shows and
// the shadow stays a shadow. A step's shadow, under the probe, is as crisp
// as it was.
const PENUMBRA_BLOCKS: f32 = 0.15;

// What the beam's floor comes down to where the shadows reach.
//
// **The half-Lambert floor is a stand-in for shadows, and here there are
// real ones.** Without a shadow map, a third of the sun on every face
// turned away from it is what keeps the north side of a hill from going
// black -- light from the sky and the ground, faked as a little of the
// sun. With the setting on, that same third was the *bottom* of every
// shadow: a shaded top came down only as far as a north face, which was
// already bright, and a noon shadow under a tree took at most sixty-seven
// levels of a pixel's brightness (`what_the_shadows_look_like`). The
// player looked at the pictures and at the game and said the shadows were
// too weak to see. Where the map reaches, the floor comes down to this,
// shade and turned-away faces alike -- so the two still match, and the
// sky's own fill (`SKY_SHARE`) is what lights them, as it is outdoors.
//
// Fifteen hundredths rather than nothing: the sky fill is a sixth of the
// light, and shade that is a sixth of sunlit ground under a bright sky is
// darker than the eye expects of a day. The floor is still blended back to
// `LAMBERT_FLOOR` by `shadow_reach`, so the edge of the map and the dusk
// fade are not a line where the world changes brightness.
const SHADOW_FLOOR: f32 = 0.15;

// How fully the shadows act here, 0..1: the day's strength (fading in at
// dawn, out under cloud) times the fade toward the map's edge -- the same
// two things `sunlit_share` scales the shadow by.
fn shadow_reach(view_distance: f32) -> f32 {
    return globals.shadow_params.x
        * (1.0 - smoothstep(globals.shadow_params.y, globals.shadow_params.z, view_distance));
}

// The face's share of the beam once the shadow has had its say.
//
// Rebuilt from the cosine the vertex's half-Lambert was made of, so a face
// full in the sun still gets all of it and one turned away gets the floor,
// with the floor where the shadows reach at `SHADOW_FLOOR` and elsewhere
// at `LAMBERT_FLOOR` -- the ordinary pipelines' answer, exactly, where the
// reach is nothing.
//
// **Skipped where it cannot matter**: a face turned away from the sun
// takes the floor without sampling the map, and a fragment with no sky
// light gets no beam at all -- a cave, the inside of a house -- and keeps
// what it had.
//
// **`at` is where the terrain looks for the sun at the Hard step** (its
// `lamp_point`), and `voxels` whether to: the models' entry points have no
// point in the volume to walk from and read the map at every step.
fn shadowed_lambert(lambert: f32, sky_level: f32, coord: vec3<f32>, view_distance: f32, at: vec3<f32>, voxels: bool) -> f32 {
    let least = shadow_least(lambert, sky_level, view_distance);
    // **No sun casting here** -- no sky, night, a closed storm deck, past
    // the map's radius -- and `shadow_least` has answered `lambert` itself:
    // what the rest of this would work out to exactly, after a lookup into a
    // map that decides nothing. These entry points run at night now, for the
    // fires' shadows, so the lookup is skipped rather than paid on every
    // sky-lit pixel of a dark world.
    if (least >= lambert) {
        return least;
    }
    let beam = (lambert - LAMBERT_FLOOR) / (1.0 - LAMBERT_FLOOR);
    if (beam <= 1e-4) {
        return least;
    }
    var share: f32;
    if (voxels && globals.shadow_bias.w > 0.5) {
        share = sun_visibility(at, coord, view_distance);
    } else {
        share = sunlit_share(coord, view_distance, false);
    }
    return least + (1.0 - least) * beam * share;
}

// What `shadowed_lambert` keeps whatever the shadow says: the floor of the
// beam, which stands for the light off the sky and the ground rather than
// the sun (see `SHADOW_FLOOR`). `lambert` itself where no shadow is cast --
// no sky over the face, or no reach -- so that a caller can tell the part
// of a face's light the sun's beam gave it from the part it would have
// had anyway. `sun_sky` needs exactly that split.
fn shadow_least(lambert: f32, sky_level: f32, view_distance: f32) -> f32 {
    let reach = shadow_reach(view_distance);
    if (sky_level <= 0.0 || reach <= 0.0) {
        return lambert;
    }
    let beam = (lambert - LAMBERT_FLOOR) / (1.0 - LAMBERT_FLOOR);
    // A face turned away from the sun keeps `AWAY_FLOOR`; one the sun is
    // on, and something stands in front of, comes down to `SHADOW_FLOOR`.
    // The two meet smoothly over the first `AWAY_BLEND` of the beam, so a
    // wall the sun comes round onto does not step darker as it starts to
    // be lit.
    let kept = mix(AWAY_FLOOR, SHADOW_FLOOR, smoothstep(0.0, AWAY_BLEND, beam));
    return min(mix(LAMBERT_FLOOR, kept, reach), lambert);
}

// **What a face turned away from the sun keeps where the shadows reach.**
//
// It was `SHADOW_FLOOR`, the darkness of a shadow, and the report was the
// contrast: a sunlit top almost white against dark sides, on pale stone at
// 13:24. Measured on the step scene (`what_a_step_casts_and_a_pale_wall_is_lit`),
// a shaded side came out at 0.55 of its top with shadows on against 0.70
// without them -- turning shadows on made every block harder, not only the
// ground under a tree darker. The two are not the same light. A floor in a
// shadow has the thing casting it over it; a wall turned from the sun has
// half the sky in front of it and the lit ground at its foot throwing light
// back up. So the side keeps a quarter of the beam and a cast shadow still
// comes down to fifteen hundredths: the shadows are as dark as the player
// asked for, and a block is not.
const AWAY_FLOOR: f32 = 0.25;

// Over how much of the beam a face goes from `AWAY_FLOOR` to `SHADOW_FLOOR`
// as the sun comes round onto it. A step at nought would light a wall in
// shade darker the moment the sun touched it than a moment before.
const AWAY_BLEND: f32 = 0.3;

// ---------------------------------------------------------------------
// The fires' shadows. See `engine::lamp_shadow` for the design and what it
// was chosen over; `lamp_ray_clear` is a line-for-line copy of
// `Volume::ray_is_clear` there, and the tests of that are the tests of this.
// ---------------------------------------------------------------------

// Must match `lamp_shadow::SIDE` and `lamp_shadow::MAX_STEPS`
// (`the_shader_walks_the_grid_this_file_fills`).
const LAMP_SIDE: f32 = 64.0;
const LAMP_STEPS: i32 = 32;

// What a fire's light keeps on a face that cannot see the fire.
//
// **Not nought.** The flood fill has already walked the light round what is
// in the way, and what it brought stands for the light off the walls and the
// ground: the floor behind a pillar in a lit room is not black. Three tenths
// keeps a shadow a shadow at a glance -- about as dark against the lit floor
// as the sun's `SHADOW_FLOOR` leaves shade against a meadow -- without making
// the back of every wall in a camp a cave.
const LAMP_BLOCKED_SHARE: f32 = 0.3;

// How far in front of its face a fragment looks for fires from. A face lies
// exactly on a cell boundary and a fragment's cell is `floor` of where it is,
// so a point on the face itself is in the wall half the time; a twentieth
// out, it is always in the air the face looks into.
const LAMP_LIFT: f32 = 0.05;

// Soft shadows aim at four corners of a cube this far round the middle of
// the fire's cell -- **out into the cells beside it, and it was inside**.
//
// At 0.3 all four targets lay in the fire's own cell, and the walk
// (`lamp_ray_clear`) goes by cells: four rays ending in one cell cross almost
// the same cells on the way, so they agreed nearly everywhere and the "soft"
// shadow had the sharp one's edge ("тени от огня выглядят острыми, хотя
// выключены мягкие"). At 0.9 each ray ends in a different neighbouring cell
// and takes its own path past a post, so the edge is a penumbra about a block
// wide -- the width a camp fire's flames and glow actually throw. The sharp
// setting is still the one ray to the middle.
const LAMP_FLAME: f32 = 0.9;

// The two cuts a cell's byte is read through: over `LAMP_STOPS` it stops a
// fire's light (`lamp_shadow::STOPS_ALL`, a whole block), over `SUN_STOPS` it
// stops the sun (`STOPS_SUN` as well: leaves and thick wood).
const LAMP_STOPS: f32 = 0.75;
const SUN_STOPS: f32 = 0.25;
// ...and over `MAP_STOPS` and not over `SUN_STOPS` a model is in the cell
// (`lamp_shadow::ASKS_THE_MAP`): the walk cannot say what its boxes cover, and
// hands the ray to the map, which drew them.
const MAP_STOPS: f32 = 0.1;

// Must match `lamp_shadow::MAX_SUN_COLUMNS`.
const SUN_COLUMNS: i32 = 32;

// The row over the highest thing that casts in a column, counted from the
// volume's floor, and the row over the lowest; nought and nought for a
// column with nothing in it. See `lamp_shadow::Volume::lows`.
fn lamp_column(column: vec2<i32>) -> vec2<i32> {
    return vec2<i32>(round(textureLoad(lamp_heights, column, 0).rg * 255.0));
}

// Whether a cell, counted from the volume's corner, stops a fire's light.
// Nothing outside the volume does.
fn lamp_stops(cell: vec3<i32>) -> bool {
    if (any(cell < vec3<i32>(0)) || any(cell >= vec3<i32>(i32(LAMP_SIDE)))) {
        return false;
    }
    return textureLoad(lamp_cells, cell, 0).r > LAMP_STOPS;
}

// Where a ray from `start`, counted from the volume's corner, toward the sun
// ends: 0 in a cell that casts, 1 above everything in the volume that casts,
// 2 when it cannot tell -- out of a side, or out of steps. `Volume::sun_ray`,
// line for line, with its tests.
//
// **Wood does not shade the wood it grows from.** The bark of a post lies
// inside its own cell, so a ray from a trunk's side started in a cell that
// casts and went straight up into the next piece of the same trunk: every
// trunk was in its own shadow on the side facing the sun. While the ray is in
// its starting column, a cell short of a whole block is passed through if the
// start was one as well.
//
// **Walked a column at a time, not a cell at a time.** The first walk stepped
// into every cell the ray crossed and looked each one up, and an open meadow
// at noon is a ray rising twenty cells to clear the highest crown in the
// volume: twenty lookups on every sunlit pixel. Measured with the savanna
// scene of `what_the_lighting_costs` at 1920x1080, the Hard step's frame was
// 5.8 ms against the map's 2.9 at noon, and 10.8 against 4.0 with the sun low
// behind the camera. So the walk crosses columns, works out the rows the ray
// is at while it is over each one, and looks up only the rows under that
// column's own height (`lamp_heights`); a column the ray is above costs one
// lookup, and the walk ends as soon as the ray is above the whole volume.
// Whether the receiver stands in a model's cell, as `sun_ray` found it:
// read by `sunlit_share`, which on the Hard step reads every shadow at the
// ground's texel except on a model. See `TEXEL_SHADOW_FROM`.
var<private> on_a_model: bool = false;

fn sun_ray(start: vec3<f32>) -> u32 {
    let side = i32(LAMP_SIDE);
    let origin = vec3<i32>(floor(start));
    if (any(origin < vec3<i32>(0)) || any(origin >= vec3<i32>(side))) {
        return 2u;
    }
    let dir = -globals.sun.xyz;
    if (dir.y <= 0.0) {
        return 2u;
    }
    let own = textureLoad(lamp_cells, origin, 0).r;
    if (own > MAP_STOPS && own <= SUN_STOPS) {
        on_a_model = true;
        return 2u;
    }
    let from_caster = own > SUN_STOPS;
    let top = i32(lamps.grid.y) - 1;
    var column = origin.xz;
    let flat_dir = dir.xz;
    let stride = vec2<i32>(sign(flat_dir));
    let inverse = 1.0 / max(abs(flat_dir), vec2<f32>(1e-6));
    let base = floor(start.xz);
    var t_max = select(start.xz - base, base + 1.0 - start.xz, flat_dir > vec2<f32>(0.0)) * inverse;
    // A parallel ray never crosses this axis, even if the receiver is
    // exactly on the grid line. Clip the upward walk to the volume top.
    let sky_exit = (f32(top + 2) - start.y) / dir.y;
    t_max = select(t_max, vec2<f32>(sky_exit), flat_dir == vec2<f32>(0.0));
    var t_enter = 0.0;
    for (var n = 0; n < SUN_COLUMNS; n = n + 1) {
        let t_exit = min(t_max.x, t_max.y);
        let y_enter = i32(floor(start.y + dir.y * t_enter));
        if (y_enter > top) {
            return 1u;
        }
        let y_exit = max(y_enter, i32(ceil(start.y + dir.y * t_exit)) - 1);
        let own_column = all(column == origin.xz);
        let bounds = lamp_column(column);
        let last = min(min(y_exit, bounds.x - 1), side - 1);
        // Started at the lowest thing in the column, not at the row the ray
        // came in on: under a crown that is twenty cells of air looked up
        // one at a time, on every sunlit pixel of the ground in a wood.
        // `lamp_shadow::Volume::lows` and its copy of this walk.
        for (var y = max(max(y_enter, 0), bounds.y - 1); y <= last; y = y + 1) {
            if (own_column && y == origin.y) {
                continue;
            }
            let stops = textureLoad(lamp_cells, vec3<i32>(column.x, y, column.y), 0).r;
            if (stops > MAP_STOPS && stops <= SUN_STOPS) {
                return 2u;
            }
            if (stops > SUN_STOPS && !(from_caster && stops < LAMP_STOPS && own_column)) {
                return 0u;
            }
        }
        if (y_exit > top) {
            return 1u;
        }
        // At a corner the ray enters the diagonal column directly. Visiting
        // a side column for zero distance let its block cast a dark seam.
        if (t_max.x == t_exit) {
            column.x = column.x + stride.x;
            t_max.x = t_max.x + inverse.x;
        }
        if (t_max.y == t_exit) {
            column.y = column.y + stride.y;
            t_max.y = t_max.y + inverse.y;
        }
        t_enter = t_exit;
        if (any(column < vec2<i32>(0)) || any(column >= vec2<i32>(side))) {
            return 2u;
        }
    }
    return 2u;
}

// How much of the sun reaches a terrain fragment at the Hard step: the
// volume's walk where it can tell, and the map where it cannot. See
// `engine::lamp_shadow`, "The sun, at the Hard step".
fn sun_visibility(at: vec3<f32>, coord: vec3<f32>, view_distance: f32) -> f32 {
    if (lamps.grid.x > 0.5) {
        let ray = sun_ray(at - lamps.volume.xyz);
        if (ray == 0u) {
            return 1.0 - globals.shadow_params.x;
        }
        if (ray == 1u) {
            // Open sky to the blocks -- and to nothing else: the walk has
            // never heard of an animal or a player, and answering lit here
            // left every one of them without a shadow at the Hard step
            // within the volume's thirty-two blocks (`what_shadow_edges_look_like`,
            // the figure at 15:30). The near picture has them.
            return sunlit_share(coord, view_distance, true);
        }
    }
    return sunlit_share(coord, view_distance, false);
}

// 1 if the line from `start` to `goal`, both counted from the volume's
// corner, reaches the cell `goal` is in without entering a cell that stops
// light; 0 if it does not. A grid walk -- see `Volume::ray_is_clear` for the
// rules at its ends and its ties, which have to be the same here. (`from` and
// `to` there; `from` is a word WGSL keeps for itself.)
fn lamp_ray_clear(start: vec3<f32>, goal: vec3<f32>) -> f32 {
    let dir = goal - start;
    var cell = vec3<i32>(floor(start));
    let end = vec3<i32>(floor(goal));
    let stride = vec3<i32>(sign(dir));
    let inverse = 1.0 / max(abs(dir), vec3<f32>(1e-6));
    let base = floor(start);
    var t_max = select(start - base, base + 1.0 - start, dir > vec3<f32>(0.0)) * inverse;
    for (var n = 0; n < LAMP_STEPS; n = n + 1) {
        if (all(cell == end)) {
            return 1.0;
        }
        var axis = 2;
        if (t_max.x < t_max.y && t_max.x < t_max.z) {
            axis = 0;
        } else if (t_max.y < t_max.z) {
            axis = 1;
        }
        if (t_max[axis] > 1.0) {
            return 1.0;
        }
        cell[axis] = cell[axis] + stride[axis];
        t_max[axis] = t_max[axis] + inverse[axis];
        if (all(cell == end)) {
            return 1.0;
        }
        if (lamp_stops(cell)) {
            return 0.0;
        }
    }
    return 1.0;
}

// Where a Soft ray aims at a fire: `LAMP_FLAME` off its middle, **unless that
// is inside something that stops light**, and then at the middle itself.
// `Volume::flame_aim`, line for line.
//
// A fire stands on a floor. Two of the four corners are below its middle, in
// the row under it -- the ground -- and a ray walked to a point inside the
// ground crosses the ground on the way: the floor round every hearth and the
// walls of the room it was in lost half the fire's light, in wedges, the
// moment the Soft step was chosen (`what_layers_plants_and_caves_cast`,
// `cave_room`). The same held for a fire against a wall and glowstone in a
// ceiling. A corner in rock is not a part of the flame anything can see.
fn flame_aim(flame: vec3<f32>, off: vec3<f32>) -> vec3<f32> {
    let aim = flame + off;
    if (lamp_stops(vec3<i32>(floor(aim)))) {
        return flame;
    }
    return aim;
}

// Whether a face can see the point `aim` of a fire at all: whether `aim` is
// on the side of the face's own plane the face looks out on, or the face is
// the fire's own block. `Volume::faces` in `lamp_shadow.rs`, line for line.
//
// **The walk alone cannot say it.** It starts `LAMP_LIFT` in front of the
// face and goes in a straight line, so toward a fire *behind* the face's
// plane it sinks back through that plane -- and where it does so past the
// face's own edge it is in open air, and clear. The owner's snowfield is the
// picture ("на снимке ошибка падения света"): a glowstone on the meadow, its
// middle half a block under the snow's top, ten blocks off. The first row of
// snow came out lit in full and every row behind it at the blocked share, a
// warm rectangle with hard sides on a field that is flat to the eye, with
// reddish specks beside it where the walk's last few hundredths decided.
// The further the fire, the shallower the ray and the wider the strip past
// every edge it fakes: a tenth of a block for every block away, for a fire
// half a block under the face.
//
// `normal` nought is a face with no side -- the cut-out pass hands that: a
// leaf, a blade of grass and a dropped stack are lit through from either
// side, as the walk has always treated them.
//
// **Its own block is exempt**: a glowstone's faces look away from its middle
// and must still see it (`what_stands_in_the_fires_own_cell_sees_it`); a
// face lying on the fire's cell is either the fire's own or looks into it.
// **A plane through the aim counts as facing it**, by a hundredth: a slab or a
// drift four layers deep has its top level with a fire's middle, and the
// flame of a fire is above its middle, not beside it.
fn lamp_faces(at: vec3<f32>, normal: vec3<f32>, flame: vec3<f32>, aim: vec3<f32>) -> bool {
    let face = at - normal * LAMP_LIFT;
    if (all(abs(face - (floor(flame) + 0.5)) <= vec3<f32>(0.5 + LAMP_FACE_SLACK))) {
        return true;
    }
    return dot(normal, aim - face) > -LAMP_FACE_SLACK;
}

// See `lamp_faces`.
const LAMP_FACE_SLACK: f32 = 0.01;

// `lamp_ray_clear` toward `aim`, a point of the fire whose middle is
// `flame`, for a face that can see that point's side at all.
fn lamp_seen(at: vec3<f32>, normal: vec3<f32>, flame: vec3<f32>, aim: vec3<f32>) -> f32 {
    if (!lamp_faces(at, normal, flame, aim)) {
        return 0.0;
    }
    return lamp_ray_clear(at, aim);
}

// How many cells past the flood fill's own reach a fire still counts.
//
// **Two, because smooth lighting carries a level that far.** A face's
// light at a corner is the mean of the four cells round that corner, so a
// fragment in a cell the flood fill left dark is still lit from a
// neighbour, one cell along and one across. Counted by the flood fill's
// rule alone, such a fragment had no fire in reach and kept all of the
// light it was handed: along the rim of every fire's diamond the cells
// came out brighter than the shadowed ones inside it -- the reddish
// patches at the corners of the owner's snowfield, which a face turned
// from the fire (`lamp_faces`) does not remove because they never asked it.
const LAMP_RIM: f32 = 2.0;

// How much of its block light a point keeps once the fires round it have
// had their say: 1 where the brightest fire in reach is in view,
// `LAMP_BLOCKED_SHARE` where no fire is.
//
// A fire's weight here is what the flood fill's own rule leaves of it -- its
// level less the cells between, counted along the axes -- and the brightest
// wins, as it does in the flood fill: the share is the brightest fire in view
// against the brightest in reach. A fire that could not beat one already
// seen is not walked to at all, which is most of them in a camp of several.
fn lamp_visibility(at: vec3<f32>, normal: vec3<f32>) -> f32 {
    let count = u32(lamps.volume.w);
    let local = at - lamps.volume.xyz;
    if (count == 0u || any(local < vec3<f32>(1.0)) || any(local >= vec3<f32>(LAMP_SIDE - 1.0))) {
        return 1.0;
    }
    let soft = globals.shadow_bias.w < 0.5;
    var reached = 0.0;
    var seen = 0.0;
    for (var i = 0u; i < count; i = i + 1u) {
        let lamp = lamps.lamps[i];
        let flame = lamp.xyz - lamps.volume.xyz;
        let apart = abs(floor(local) - floor(flame));
        let reach = lamp.w + LAMP_RIM - (apart.x + apart.y + apart.z);
        reached = max(reached, reach);
        if (reach <= seen) {
            continue;
        }
        var clear: f32;
        if (soft) {
            clear = 0.25 * (lamp_seen(local, normal, flame, flame_aim(flame, vec3<f32>(LAMP_FLAME, LAMP_FLAME, LAMP_FLAME)))
                + lamp_seen(local, normal, flame, flame_aim(flame, vec3<f32>(LAMP_FLAME, -LAMP_FLAME, -LAMP_FLAME)))
                + lamp_seen(local, normal, flame, flame_aim(flame, vec3<f32>(-LAMP_FLAME, LAMP_FLAME, -LAMP_FLAME)))
                + lamp_seen(local, normal, flame, flame_aim(flame, vec3<f32>(-LAMP_FLAME, -LAMP_FLAME, LAMP_FLAME))));
        } else {
            clear = lamp_seen(local, normal, flame, flame);
        }
        seen = max(seen, reach * clear);
    }
    if (reached <= 0.0) {
        return 1.0;
    }
    return mix(LAMP_BLOCKED_SHARE, 1.0, seen / reached);
}

// The sky the sun's share is scaled by, where real shadows are cast.
//
// **The flood fill's sky is a shadow of its own, and a second one.** Sky light
// is walked down from the top of the world and spread sideways a level a
// cell, so under a roof, beside a cliff or near a crown it fades in a soft
// patch straight *under* the thing -- and the sun's term was multiplied by
// it. With shadows on, a roof then darkened the sand twice: a soft patch
// under itself from the flood fill, and its real shadow off along the beam,
// and sand the sun did reach under the roof's edge still came out dim. The
// report was "освещение ванильное и новые тени конфликтуют"; the overhang in
// `what_uneven_sand_looks_like` is the picture. Where a shadow decides whether
// the sun arrives (`shadow_reach`), a face with any sky over it takes the
// whole beam the shadow lets through; the sky's own fill (`SKY_SHARE`) still
// follows the flood fill, which is what a roof really does to the light from
// the rest of the sky. Past the map's reach and at night it is the flood
// fill's sky exactly, so the ordinary pipelines and these agree there.
//
// **Only the beam, and not the floor under it.** `lambert` here is
// `shadowed_lambert`'s: the floor (`shadow_least`) and, over it, what the
// shadow let through. The floor is not sunlight -- it stands for the light
// off the sky and the ground, which is what a roof really does take away --
// and it was scaled by the whole sky with the beam. In a cave that is the
// difference between dark and lit: a room reached by a tunnel has a sky
// level of a few sixteenths, the walk finds rock over every fragment of it,
// and the floor of fifteen to twenty-five hundredths of the *full* sun then
// lit every wall of it, where the frame without shadows gave it that floor
// times its few sixteenths. Turning shadows on made caves brighter
// ("в пещерах проблемы с тенями"; `what_layers_plants_and_caves_cast`,
// `cave_dark`: the dead end of a gallery grey where the frame without shadows
// is black, and a room with no fire in it -- the first photograph -- 409
// thousand pixels of 922 lighter at dusk). So the floor takes the
// flood fill's sky, as the ordinary pipelines give it, and what the sun
// adds over it takes the whole sky wherever the sun gets through.
// `the_shadow_floor_of_a_cave_follows_its_sky_and_not_the_open_sky` holds it.
fn sun_sky(in: VertexOutput, lambert: f32) -> f32 {
    let sky = in.light_terms.x;
    let open = mix(sky, step(1e-4, sky), shadow_reach(in.view_distance));
    let least = shadow_least(in.lambert, sky, in.view_distance);
    return (sky * least + open * max(lambert - least, 0.0)) / max(lambert, 1e-4);
}

// `in` with its block light cut to what the fires round it can see, and
// untouched where it has none -- which is all of a day's screen away from a
// camp, and costs one comparison there.
fn lamp_lit(in: VertexOutput, at: vec3<f32>, normal: vec3<f32>) -> VertexOutput {
    if (in.light_terms.y <= 0.0) {
        return in;
    }
    var lit = in;
    lit.light_terms.y = in.light_terms.y * lamp_visibility(at, normal);
    return lit;
}

// **Where a terrain fragment's shadow is looked up when its caster is far:
// the middle of the texel of its own picture that it lies in**, in the shadow
// picture's clip coordinates, and `w` the picture's texels a side when that
// applies at all (`texel_snapped`), nought when it does not. Private
// to the invocation; set by `fs_solid_shadowed` and `fs_cutout_shadowed`
// before anything asks `sunlit_share`, and nought everywhere else -- a model,
// a print, a hand -- so those read the shadow where they are.
var<private> texel_lookup: vec4<f32> = vec4<f32>(0.0);

// How far above a receiver, in blocks of height, a caster has to stand
// before its shadow is read texel by texel **on the Soft step**:
// `shadow::FIGURE_HEIGHT`, a standing figure with a tool raised over its
// head.
//
// **On the Hard step there is no such height: every shadow is read at the
// receiving texel's middle, a figure's included.** The owner, shown the
// figure's smooth shadow on pixel ground beside the crowns' pixel dapple,
// said «режь» -- cut it to the grid. So Hard (HIGH's step) draws every
// shadow in the ground's own pixels, and the staircase along a figure's
// shadow that the paragraph below was written to avoid is accepted there:
// it is the same staircase every block edge on that ground already has,
// and it is what the step is now for. Soft (ULTRA's) keeps the line drawn
// here and everything below, unchanged. It also skips the four probe
// compares on Hard, which is the one place the step got cheaper.
//
// **Except on a model** (`on_a_model`: the walk found the receiver in a
// model's cell). A table or a bench is meshed with the terrain and has a
// texel like the ground's, and at first Hard cut on it too -- which drew
// the edge a wall throws across a table top as a staircase again, 0.35 of
// a near texel off its line against 0.18 before, the very "ступенчатые
// тени на 3д моделях" `model_shadow_steps` holds the line against. A model
// is looked at from a pace away and its own edges are not a block's; so on
// a model Hard keeps what it had, the line below and the four lookups of
// `NEAR_LEAST_SPREAD`, and the ground takes the cut alone.
//
// **On Soft, not every shadow, because a figure's is not.** "Резкие тени от модели
// игрока ... превращаются в лесенку, а не чёткие векторные линии" is why the
// near picture exists: a figure's shadow at its own feet, two blocks from the
// eye, drawn in sixteenths of a block would be that staircase again -- a step
// fifteen pixels long. Under this height are the figures, a step, a wall's
// foot, a fence; they keep their edges. Over it are the crowns, a palm's
// fronds, an overhang -- the shadows that were smooth ripples on pixel ground.
//
// The figure's height and not `PENUMBRA_PROBE`'s three blocks, though the
// two mean nearly the same thing: the line is drawn by what must keep its
// edge, and a figure is what that is. A palm's fronds hang from a crown six
// to nine blocks up and a tree's lowest leaves are three or more, so both
// are well over it on level ground.
const TEXEL_SHADOW_FROM: f32 = 2.5;

// Off for the "before" from the same binary: `opt::smooth_leaf_shadow`
// rewrites this line (`opt::SWITCH_LINES`).
const TEXEL_SHADOWS: bool = true;

// `coord` (linear across the face, as the shadow coordinate is) moved to the
// middle of the texel of the face's picture that `uv` lies in.
//
// "Тени от листвы как векторные блики и пятна": inside a palm's shadow at
// 08:19 the sand was a grey ripple like light under water. Part of that was
// the casters' filtered alpha (`caster_alpha`), and taking that away was not
// enough: a frond's leaflets hang on tilted planes, and a low sun lays each
// texel of them on the sand as a sliver a fraction of a sand texel wide -- in
// the near picture, eighty texels a block, drawn exactly, then softened by its
// filter into smooth lozenges. Geometry, not filtering, and true of any
// shadow finer than the ground it falls on. A pixel-art ground cannot show a
// shadow finer than its own texels, so it is not asked to: a fragment looks
// its shadow up at its texel's middle, every fragment of one texel gets one
// answer, and the dapple under a crown is drawn in the ground's own pixels,
// lit, half lit and shaded -- which is what the picture over it is made of.
//
// `w` is the picture's side in texels, which `sunlit_share` measures a texel
// by: it cannot ask the atlas itself, being reached from entry points --
// a figure, a print, the hand -- whose pipelines have no atlas bound.
//
// Moved through the screen derivatives: `uv` and `coord` are both linear on
// the face, so the step in `coord` for a step in `uv` is the one Jacobian
// times the other's inverse, exact within a triangle. Where `uv` does not
// change across the pixel (a degenerate or edge-on face) `coord` is left
// where it is.
//
// Rejected:
//
// * **Snapping every shadow** on Soft -- the figure's staircase above. On
//   Hard it is what was asked for, and done (`sunlit_share`).
// * **Snapping in the shadow picture** to a sixteenth of a block (the way
//   Miniature does it, looked at again when Hard took this on) -- the
//   picture's grid is the ground's only on ground of one height and only at
//   one hour's shear; on a slope or a wall it is not the texel the eye sees.
// * **A wider filter** -- turns the ripple into a smudge, still not pixels.
// * **The fronds' shadows left out** (`PlantShadows::Trees` already does it
//   for every sprite) -- a palm with no shadow at all.
fn texel_snapped(coord: vec3<f32>, uv: vec2<f32>) -> vec4<f32> {
    let resolution = f32(textureDimensions(block_textures).x);
    let du_x = dpdx(uv);
    let du_y = dpdy(uv);
    let dc_x = dpdx(coord);
    let dc_y = dpdy(coord);
    let det = du_x.x * du_y.y - du_x.y * du_y.x;
    if (abs(det) < 1e-14) {
        return vec4<f32>(coord, 0.0);
    }
    let d = (floor(uv * resolution) + 0.5) / resolution - uv;
    let a = (d.x * du_y.y - d.y * du_y.x) / det;
    let b = (du_x.x * d.y - du_x.y * d.x) / det;
    // Once several texture texels share a screen pixel, snapping that
    // pixel's shadow to whichever texel centre it happens to cover is
    // temporal aliasing. Ease back to the continuous shadow coordinate
    // as the receiver is minified, keeping the close-up pixel-art edge.
    let footprint = max(length(du_x), length(du_y)) * resolution;
    let snap = 1.0 - smoothstep(0.75, 1.5, footprint);
    return vec4<f32>(coord + (dc_x * a + dc_y * b) * snap, resolution);
}

// `fs_solid`, shadowed. The hole shading is `fs_solid`'s, and the note
// on why it exists is there.
@fragment
fn fs_solid_shadowed(
    in: VertexOutput,
    @location(10) shadow_coord: vec3<f32>,
    @location(11) lamp_point: vec3<f32>,
    @location(12) @interpolate(flat) lamp_face: u32,
) -> @location(0) vec4<f32> {
    texel_lookup = select(vec4<f32>(0.0), texel_snapped(shadow_coord, in.uv), TEXEL_SHADOWS);
    let sampled = sample_block(in.uv, in.tex_layer);
    let solid_hole = step(sampled.a, ALPHA_CUTOFF);
    let filled = vec4<f32>(sampled.rgb * mix(1.0, HOLE_SHADE, solid_hole), sampled.a);
    let lambert = shadowed_lambert(in.lambert, in.light_terms.x, shadow_coord, in.view_distance, lamp_point, true);
    return shade_lit_sky(lamp_lit(in, lamp_point, face_normal(lamp_face)), filled, lambert, sun_sky(in, lambert), cell_footprint(in.uv));
}

// `fs_cutout`, shadowed: leaves, grass, and the animals.
@fragment
fn fs_cutout_shadowed(
    in: VertexOutput,
    @location(10) shadow_coord: vec3<f32>,
    @location(11) lamp_point: vec3<f32>,
    // Taken because the vertex stage hands it on, and not read: a leaf, a
    // blade and a dropped stack have no side a fire is behind (`lamp_faces`).
    @location(12) @interpolate(flat) lamp_face: u32,
) -> @location(0) vec4<f32> {
    texel_lookup = select(vec4<f32>(0.0), texel_snapped(shadow_coord, in.uv), TEXEL_SHADOWS);
    let sampled = water_glint(in, sample_cutout(in.uv, in.tex_layer));
    // Before the cut-out throws anything away: see `shade`.
    let cell_px = cell_footprint(in.uv);
    if (sampled.a < ALPHA_CUTOFF) {
        discard;
    }
    let lambert = shadowed_lambert(in.lambert, in.light_terms.x, shadow_coord, in.view_distance, lamp_point, true);
    return shade_lit_sky(lamp_lit(in, lamp_point, vec3<f32>(0.0)), sampled, lambert, sun_sky(in, lambert), cell_px);
}

// The casters: the world drawn from the sun, depth only.
@vertex
fn vs_shadow(in: VertexInput) -> @builtin(position) vec4<f32> {
    // The same bend the picture has (`swayed`), or a crown's shadow would
    // stand still under a crown that shivers.
    var clip = globals.shadow_view_proj * vec4<f32>(swayed(in), 1.0);
    // **Into the near picture a face that looks at the sun is drawn too,
    // most of a block behind itself** (`shadow::NEAR_SOLID_CASTER_CULL`;
    // the main picture's pipeline culls such faces, so this never fires
    // there). With the faces turned away from the sun alone, rock is hollow
    // in the picture: a beam that goes into the ground through a sunlit top
    // and never comes out into air wrote nothing, so the texels over every
    // buried solid said "sun", and the filter's lookups from a mine's wall
    // that reached a texel past the edge of the ceiling counted light there
    // -- a bright line along every edge of a lit tunnel ("в углах и у блоков
    // есть полоска света", `what_a_mine_looks_like_in_the_sun`). Pushed back
    // by the leaves' push (`shadow_bias.z`), the lit face meets the
    // comparison a lit face meets against its block's far side, and does not
    // shade itself; anything further down the same beam than that is behind
    // the face, which is what a shadow is.
    let normal = face_normal(((in.packed & LIGHT_MASK) >> 10u) & 7u);
    if (dot(normal, globals.sun.xyz) < 0.0) {
        clip.z = clip.z + globals.shadow_bias.z;
    }
    return clip;
}

struct ShadowCutoutOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) tex_layer: u32,
};

// Leaves and animals, which need their picture to know where they have
// holes. The coordinate comes from `terrain_vertex` so a cropped model
// face is cut out by the same piece of picture it is drawn with.
@vertex
fn vs_shadow_cutout(in: VertexInput) -> ShadowCutoutOutput {
    let v = terrain_vertex(in);
    var out: ShadowCutoutOutput;
    out.clip_position = globals.shadow_view_proj * vec4<f32>(swayed(in), 1.0);
    // **A face that looks at the sun is drawn behind itself.** These are
    // drawn from both sides -- `shadow::LEAF_CASTER_CULL` says why a canopy
    // let the light through when they were not -- and a face turned toward
    // the sun is a receiver as well: at its own depth it would be compared
    // against itself and shade itself in a moire. Pushed most of a cell
    // away from the sun (`shadow_bias.z`, already in depth, where an
    // orthographic depth is linear and a constant is a distance), it meets
    // the comparison a solid block's lit face meets against the block's far
    // side. Only the depth moves, so the shadow's outline does not.
    //
    // Against the true sun rather than the stepped one the picture is taken
    // along: the two are a twentieth of a degree apart, and a face whose
    // answer differs between them is edge-on to the beam and casts nothing.
    let normal = face_normal(((in.packed & LIGHT_MASK) >> 10u) & 7u);
    if (dot(normal, globals.sun.xyz) < 0.0) {
        out.clip_position.z = out.clip_position.z + globals.shadow_bias.z;
    }
    out.uv = v.uv;
    out.tex_layer = v.tex_layer;
    return out;
}

// The players, into the shadow map: "добавь тень от игрока". The animals'
// rule (`vs_shadow_cutout`) on the actor's own vertex -- drawn from both
// sides, a limb being a quarter of a block through, and a face that looks at
// the sun pushed behind itself so the figure does not shade itself in a
// moire -- with no picture to cut out, because a figure is whole boxes. Its
// normal is the cross product the CPU emitted, so this asks the true face.
@vertex
fn vs_shadow_actor(in: ActorVertexInput) -> @builtin(position) vec4<f32> {
    var clip = globals.shadow_view_proj * vec4<f32>(in.position, 1.0);
    if (dot(in.normal, globals.sun.xyz) < 0.0) {
        clip.z = clip.z + globals.shadow_bias.z;
    }
    return clip;
}

// Grass, flowers, ferns and crops, when the player asks for their shadows
// (`shadow::PlantShadows::All`).
//
// **Not `vs_shadow_cutout`.** That pushes a face that looks at the sun most of
// a cell behind itself, which is right for a leaf cell a block deep and wrong
// for a tuft: a sprite's two planes carry the up face whatever way they stand
// (`mesh::cross_block`), so at noon every one of them would be pushed three
// quarters of a block down -- under the grass it stands on -- and cast
// nothing. A tuft is a plane with nothing behind it, so it is pushed only as
// far as keeps a blade from being compared against its own depth.
//
// **How far that is depends on the sun, and a fixed push lifted every shadow
// off its plant.** The picture's depth is height (`shadow::LightView::around`),
// so a push is a drop in height, and a blade that stands less than the push
// above the ground (plus the receivers' own lift, `shadow_bias.x`, which the
// ground's lookup climbs by and the shadow's near end slides back by) casts
// nothing: the shadow began that height times `cot(elevation)` out from the
// foot. It was a sixth of the leaves' push, an eighth of a block, always --
// half a block of bare sand between a fireweed and its shadow at the golden
// hour and a whole block at dusk, and a tuft's shadow a scrap lying on its
// own well away from it (`what_layers_plants_and_caves_cast`, `sand_plot`).
//
// What a blade needs is set by the one texel the Hard step reads: a point
// lands up to half a texel's diagonal from the texel's middle, where its own
// plane was drawn, and across that a plane standing in the beam changes
// height by the distance over `cot(elevation)` -- a lot at noon, almost
// nothing with the sun low. So the push is the receivers' lift times
// `tan(elevation)`: the gap it leaves at the foot is then the same lift at
// every hour, a texel and a half, and at noon, where a steep sun makes the
// most of every texel's error, the push is larger than the old eighth.
// Capped at the leaves' push, which is what a sun straight overhead would
// otherwise run it past.
const LEAF_PUSH_BLOCKS: f32 = 0.75;
@vertex
fn vs_shadow_plant(in: VertexInput) -> ShadowCutoutOutput {
    let v = terrain_vertex(in);
    var out: ShadowCutoutOutput;
    out.clip_position = globals.shadow_view_proj * vec4<f32>(swayed(in), 1.0);
    let rise = max(-globals.sun.y, 1e-3);
    let run = max(length(globals.sun.xz), 1e-3);
    let push = min(globals.shadow_bias.x * rise / run, LEAF_PUSH_BLOCKS);
    // `shadow_bias.z` is `LEAF_PUSH_BLOCKS` in depth: the ratio turns blocks
    // of height into depth.
    out.clip_position.z = out.clip_position.z + push * globals.shadow_bias.z / LEAF_PUSH_BLOCKS;
    out.uv = v.uv;
    out.tex_layer = v.tex_layer;
    return out;
}

// The sprites' range holds the flames as well (`mesh::flame_block`), and a
// fire throws light, not a shadow: the animated run is only ever the fire's
// frames (`animated`), so a layer in it is left out of the picture.
@fragment
fn fs_shadow_plant(in: ShadowCutoutOutput) {
    let first = u32(globals.anim.x);
    if (in.tex_layer >= first && in.tex_layer < first + u32(globals.anim.w)) {
        discard;
    }
    if (caster_alpha(in.uv, in.tex_layer) < ALPHA_CUTOFF) {
        discard;
    }
}

// How much of a leaf, a frond or a tuft stands at `uv` for a shadow picture:
// **the texel of the level `globals.weather.z` names, fetched whole**
// (`shadow::leaf_shadow_level`, which also says why the level differs between
// the two pictures and what else was weighed).
//
// It was a filtered fetch from level one, and a level above nought is
// minification, so the linear block sampler blended the alpha of the eight
// texels a block between them and the cut-off drew the contour of the blend:
// smooth round-cornered curves. The near picture, at eighty texels a block,
// drew them exactly -- a ripple like light under water in the sand under a
// palm, smooth pale blots on the pixel grass under the tufts -- under leaves
// the main pass draws in square texels. Fetched whole, a hole is the leaf's
// own texel and its shadow is that texel's.
//
// Below nought is the filtered fetch as it was (`opt::smooth_leaf_shadow`),
// for the "before" from the same binary. A uniform branch, so it costs the
// casters nothing on the path they take.
fn caster_alpha(uv: vec2<f32>, layer: u32) -> f32 {
    let level = globals.weather.z;
    if (level < 0.0) {
        return textureSampleLevel(block_textures, block_sampler, uv, i32(layer), 1.0).a;
    }
    let size = vec2<f32>(textureDimensions(block_textures, i32(level)).xy);
    return textureLoad(
        block_textures,
        vec2<i32>(clamp(fract(uv) * size, vec2<f32>(0.0), size - 1.0)),
        i32(layer),
        i32(level),
    ).a;
}

// **A level no finer than the picture it is drawn into** (`caster_alpha`
// above picks it; it was level one in both pictures). A leaf picture is
// sixteen texels a block and the main shadow map about ten, so the full-size
// holes were sampled below their own spacing: each time the picture is
// taken at a new sub-texel phase -- a step of the sun, a new centre -- a
// different half of them survived, and the dapple under a tree changed
// pattern rather than position. Eight texels a block is under that map's
// density, so a hole is drawn as the same hole every time; the near map is
// eighty, under which the full-size picture is. The cutout keeps
// the same share of every level as of the full picture
// (`texture::held_to_coverage`), so the crown is no denser or thinner for
// it. A level the CPU chooses because the depth pass has no screen to take
// a derivative from.
//
// **Fire throws no shadow here either.** The entities go through this
// caster, and a dropped lit torch or a hearth carried and set down brings
// its flame with it (`mesh::torch_head`, `mesh::carried_model`): without the
// test below the fire on a torch lying in the grass cast a shadow of itself
// on the ground it was lighting. The same compare `fs_shadow_plant` makes;
// leaves are never in the fire's run, so for them it is a compare that fails.
@fragment
fn fs_shadow_cutout(in: ShadowCutoutOutput) {
    let first = u32(globals.anim.x);
    if (in.tex_layer >= first && in.tex_layer < first + u32(globals.anim.w)) {
        discard;
    }
    if (caster_alpha(in.uv, animated(in.tex_layer)) < ALPHA_CUTOFF) {
        discard;
    }
}
