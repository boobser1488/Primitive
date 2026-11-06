// The sky: gradient, sun, moon, stars and cloud.
//
// ## No geometry
//
// One triangle covering the screen, and everything else worked out per
// fragment from the direction that pixel is looking in. A skybox would
// need a cube, six textures and a seam at every edge of it; a dome would
// need geometry that has to be tessellated finely enough that the sun is
// round. Here the sun *is* round, because it is a distance test against
// a direction rather than a shape someone had to build.
//
// ## No overdraw
//
// Drawn after the terrain with the depth test on and the sky's own depth
// pinned to the far plane, so it survives only where nothing was drawn.
// The alternative -- sky first, terrain over it -- shades every pixel of
// the sky and then throws most of it away, and standing in a cave that
// is the whole screen wasted.
//
// ## What the time of day drives
//
// Everything. The sun rides the same circle the lighting uses, the moon
// sits opposite it, the stars are fixed to a sphere that turns with
// them, and each fades in and out with how much daylight is left. There
// is one clock, it comes from the server, and nothing here has an
// animation of its own -- so every player sees the same sky at the same
// moment, which is the whole reason the clock is server-side.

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
    // Turns a clip-space point back into a world-space direction. The
    // whole pass rests on this: without it a fragment knows where it is
    // on the screen and nothing about where it is looking.
    inv_view_proj: mat4x4<f32>,
    // x: time of day 0..1, y: how cloudy, z: seconds since start,
    // w: how overcast the weather has made it
    sky_params: vec4<f32>,
    // Where the frame's origin is in the world. Only the cloud layer
    // wants it: everything else here is happier measured from the eye,
    // and a cloud has to stay over the same field as the origin moves
    // under it.
    render_origin: vec4<f32>,
    // Declared and unread, down to the two this shader wants: a uniform
    // block is an offset table, and leaving a field out shifts every one
    // after it. See `shader.wgsl`, which reads them.
    hand_view_proj: mat4x4<f32>,
    anim: vec4<f32>,
    sun_color: vec4<f32>,
    fill_color: vec4<f32>,
    shadow_view_proj: mat4x4<f32>,
    shadow_params: vec4<f32>,
    shadow_bias: vec4<f32>,
    // The sunset and the halo. See `glow_over` below.
    horizon_glow: vec4<f32>,
    sun_haze: vec4<f32>,
    // The sun's compass bearing, flat and unit length, in x and z. See
    // `glow_lobe`. y and w are the cloud deck's drift -- see the cloud below.
    glow_dir: vec4<f32>,
    // The moon: xyz the direction its light travels, w the night floor's
    // scale less one. See the moon below, and `Sky::moon_uniform`.
    moon: vec4<f32>,
    // Declared and unread here, for `hand_view_proj`'s reason.
    weather: vec4<f32>,
    breeze: vec4<f32>,
    breeze_phase: vec4<f32>,
    // The night sky (`Sky::star_uniform`). Three rows that turn a world
    // direction into the sky's own frame -- the hour, the day of the year
    // and the latitude are all in them, worked out once a frame on the
    // CPU -- with tonight's moonlight in `star_x.w`; and the direction the
    // moon's face is lit from, with how much of it is lit in w. All zero in
    // a tool that never heard of them: see the stars and the moon below.
    star_x: vec4<f32>,
    star_y: vec4<f32>,
    star_z: vec4<f32>,
    moon_light: vec4<f32>,
};

// Which lighting step this module was compiled for. See the same line in
// `shader.wgsl`; the two are rewritten together.
const LIGHTING: u32 = 0u;

// Which cloud the glare asks about (`cloud_cover`): 0 the deck, 1 the
// volume. Rewritten by `engine::clouds::specialise`, for the sun's module
// only -- the sky itself is two entry points and a pipeline picks one.
const CLOUD_VOLUME: u32 = 0u;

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

@group(0) @binding(0)
var<uniform> globals: Globals;

// The cloud field, as a picture. See `texture::CloudTexture` and
// `gen_placeholder_textures::generate_clouds`.
@group(1) @binding(0)
var cloud_texture: texture_2d<f32>;
@group(1) @binding(1)
var cloud_sampler: sampler;
// The world's stars and its milky band, painted from its seed
// (`engine::stars::paint`): twenty-four layers, four a cube face, one
// texel a star cell holding up to two stars. The stars are read with `textureLoad` -- a texel says which
// star and where, and nothing between two of them means anything -- and
// the band with `cloud_sampler`, filtered, because it is a smooth light.
@group(1) @binding(2)
var star_texture: texture_2d_array<f32>;
// The volume's noise, 32 texels a side and tiling (`engine::clouds::
// noise_texture`): r the puffs a cloud's edge is made of, g and b finer
// ones. Read with `cloud_sampler`, which repeats in all three directions.
@group(1) @binding(3)
var cloud_noise: texture_3d<f32>;
// The march's picture, a quarter of the frame each way, premultiplied
// (`engine::clouds::CloudVolume`). Group 2 because the march reads group 1
// while it writes this; binding 0 of group 2 is the sun's block, which no
// sky pipeline binds.
@group(2) @binding(1)
var cloud_picture: texture_2d<f32>;
@group(2) @binding(2)
var cloud_picture_sampler: sampler;

// The frame the march and the gather are on (`engine::clouds::CloudFrame`,
// the same fields in the same order).
struct CloudFrame {
    // The last frame's view-projection: where a direction stood on the
    // screen one frame ago.
    last_view_proj: mat4x4<f32>,
    // xy: this frame's ray inside its small texel, in small texels from the
    // centre; z: 1 where the history may be read; w: 1 where the march is
    // gathered over frames.
    offset: vec4<f32>,
    // xy: the small picture's size; zw: the frame's.
    sizes: vec4<f32>,
};
@group(2) @binding(3)
var<uniform> cloud_frame: CloudFrame;
// The gathered picture the last frame left, the frame's size
// (`fs_cloud_resolve`).
@group(2) @binding(4)
var cloud_history: texture_2d<f32>;

struct SkyOut {
    @builtin(position) clip_position: vec4<f32>,
    // This pixel's point on the far plane, still homogeneous, worked
    // out **once per corner** instead of once per pixel.
    //
    // The fragment shader used to be handed the screen position and ask
    // the inverse matrix which way it was looking -- two 4x4 multiplies
    // and two divides, on every pixel of sky. Both are avoidable, and
    // for different reasons.
    //
    // The near-plane point was avoidable because it was never needed:
    // the eye is on the same ray, and `camera_pos` is already a uniform,
    // so the direction is `far - eye` and the near plane never comes
    // into it.
    //
    // The matrix itself is avoidable because unprojecting the far plane
    // is *affine* in the screen position, and this triangle is drawn
    // with a constant clip w -- so what the rasterizer interpolates
    // between the three corners is exactly what the multiply would have
    // produced. The perspective divide stays per-pixel, because that
    // part is not affine.
    @location(0) far_point: vec4<f32>,
    // Where on the screen this is, 0..1 from the top left: where the
    // volume's small picture is read (`fs_sky_volume`). Linear across the
    // triangle, so it costs the interpolator and not the fragment.
    @location(1) screen_uv: vec2<f32>,
};

// One triangle rather than two, so there is no diagonal seam down the
// middle where the two halves meet and no fragment is shaded twice.
@vertex
fn vs_sky(@builtin(vertex_index) index: u32) -> SkyOut {
    var out: SkyOut;
    let x = f32((index << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(index & 2u) * 2.0 - 1.0;
    out.far_point = globals.inv_view_proj * vec4<f32>(x, y, 1.0, 1.0);
    out.screen_uv = vec2<f32>(x * 0.5 + 0.5, 0.5 - y * 0.5);
    // z = 1: the far plane, so the depth test keeps this only where
    // nothing nearer was drawn.
    out.clip_position = vec4<f32>(x, y, 1.0, 1.0);
    return out;
}

// A hash good enough for stars: uncorrelated, cheap, and the same every
// frame so a star does not twinkle by accident.
fn hash3(p: vec3<f32>) -> f32 {
    let q = fract(p * vec3<f32>(0.1031, 0.1030, 0.0973));
    let r = q + dot(q, q.yxz + 33.33);
    return fract((r.x + r.y) * r.z);
}

/// **The sine stays, and it was measured.**
///
/// This is the hash the cloud layer is built out of, and up to
/// forty-one of them are taken per pixel of cloud -- the warp is two
/// `noise2`, the density a `fbm2`, the self-shadowing another, and each
/// `noise2` is four hashes. That count is exactly the argument for
/// replacing `fract(sin(...))` with one of the sine-free mixes, which
/// is received wisdom old enough to be quoted without checking.
///
/// It was checked. The replacement -- the same multiply-dot-fract trick
/// `hash3` above uses -- moved the sky stage from 0.83 ms to **1.08**
/// at an identical viewpoint (`solid` 0.145 against 0.143, the same two
/// hundred draws). Thirty per cent slower.
///
/// The reason is the hardware rather than the arithmetic. A sine here
/// is one instruction on a unit that exists to do nothing else, and it
/// runs alongside the arithmetic pipeline rather than in it; the
/// "cheap" hash is fifteen-odd ordinary operations that queue up behind
/// everything else the shader is already doing. Trading one special
/// instruction for fifteen general ones is only a win where the special
/// one is emulated, and on this card it is not.
///
/// The sky is still the most expensive thing in the frame. What it
/// needs is fewer pixels, not cheaper ones.
fn hash2(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453);
}

/// How far toward the sun the deck looks for the cloud that shades it, in
/// the layer's units (about twenty blocks).
const CLOUD_SHADE_STEP: f32 = 0.045;

/// How much of this layer's coordinate space one tile of the cloud
/// picture covers. Matches `CLOUD_TILE` in the generator: get the two
/// out of step and a cloud is the wrong size.
const CLOUD_TILE: f32 = 6.0;

/// The brightness of the air (the fog colour's luminance) below which a
/// cloud dims with the sky instead of keeping its own floor. Under the
/// darkest the day gets -- a storm at noon -- and over the deep blue an
/// hour past sunset, so the day is untouched and the night follows the
/// moon. `a_night_cloud_is_a_little_lighter_than_the_night_sky` holds both
/// ends.
const CLOUD_DARK_BELOW: f32 = 0.25;

/// The cloud field.
///
/// **Was four octaves of value noise computed here**, plus a second
/// stack for the warp and a third for the self-shadowing: about forty
/// hashes on every pixel of sky, in the one pass that runs for every
/// pixel the terrain did not cover. It is one fetch, and the field is a
/// file somebody can open and repaint.
///
/// `.r` is the density the threshold below cuts; `.g` and `.b` are the
/// two fields that bend a cloud's outline. One fetch brings back all
/// three, because a fetch brings back four numbers whether they are
/// wanted or not.
///
/// The picture carries the same distribution the noise had -- see the
/// generator, which explains at length why normalising it would ruin
/// the sky -- so every threshold below is the number it always was.
fn cloud_field(p: vec2<f32>) -> vec3<f32> {
    return textureSampleLevel(cloud_texture, cloud_sampler, p / CLOUD_TILE, 0.0).rgb;
}

/// How many squares across half of one face of the sky is.
///
/// **A square is no longer the star**, so its size on screen is no longer
/// how big a star is: a star is a disc of `STAR_SIZE` pixels drawn round
/// the exact place its texel records. What the grid still decides is how
/// far that disc may reach (`star_reach`): a cell either way of its own,
/// which at the corner of a face, where a cell is narrowest (0.47 of its
/// width at the face's middle, because a cube face is not equal-angle), is
/// `0.47 / STAR_GRID` radians. At 1080 pixels and 70 degrees that is 2.4
/// pixels; `every_star_s_disc_fits_in_the_cells_painted_round_it` in
/// `engine::renderer` does that arithmetic against `STAR_SIZE` and fails
/// if a change here would cut the figures' stars short at a corner.
const STAR_GRID: f32 = 150.0;

/// How far from its own cell's middle a star is painted, in cells: the
/// picture's `stars::SPREAD`, which the offset bytes are scaled by.
const STAR_SPREAD: f32 = 1.5;

/// How wide a star is drawn, as a radius in screen pixels: `x` for every
/// star, `y` more for each unit of its brightness, `z` more for the big
/// stars of the figures and the pole -- so the faintest is a pixel and a
/// half across, the brightest of the field two and a half, a figure's lead
/// nearly four. No bigger, because a figure's lead with its edge must fit
/// in one cell at a face's corner at 1080 lines (`star_reach`, and the test
/// that names it above). Pixels and not an angle, so a star is a point at every
/// resolution and field of view, as a real one is; anti-aliased over one
/// pixel at its edge, so it moves smoothly when the camera turns rather
/// than snapping from pixel to pixel, which is what made the old sub-pixel
/// points crawl.
const STAR_SIZE: vec3<f32> = vec3<f32>(0.65, 0.75, 0.45);

/// How much brighter a star's middle is than the light its texel records.
/// A star used to be a whole cell, three to twenty-five pixels of it; a
/// disc a pixel or two wide carries a fraction of that light, and at the
/// texel's own brightness the faint half of the field was lost against the
/// band. Never so much that the brightest field star (0.74) clips white.
const STAR_GAIN: f32 = 1.3;

/// Which face of the sky a direction falls on, and where on it.
///
/// **Projecting onto the dominant axis**, so every cell is a square on one
/// of six faces and none of them is a sliver. The stars used to be indexed
/// by `floor(dir * 90)`, which cuts direction space into cubes and then
/// asks where the unit sphere crosses them -- and the sphere clips some of
/// those cubes almost tangentially.
///
/// Returns the place on the face, -1..1 each way, and which face (0..5).
/// `engine::stars::face_of` is this function again, including which face
/// wins a tie, and paints the picture by it. The cell is `floor(uv *
/// STAR_GRID + 0.5)`, half a cell off the plain floor, so that the middle
/// of a face is the middle of a cell: the pole is the middle of the -z
/// face, and its star is the middle of its cell however the sky turns.
fn star_face(dir: vec3<f32>) -> vec3<f32> {
    let a = abs(dir);
    if (a.x >= a.y && a.x >= a.z) {
        return vec3<f32>(dir.yz / max(a.x, 1e-6), select(1.0, 0.0, dir.x > 0.0));
    }
    if (a.y >= a.z) {
        return vec3<f32>(dir.xz / max(a.y, 1e-6), select(3.0, 2.0, dir.y > 0.0));
    }
    return vec3<f32>(dir.xy / max(a.z, 1e-6), select(5.0, 4.0, dir.z > 0.0));
}

/// The direction through `uv` on `face`'s plane, not normalised: the
/// inverse of `star_face`, and `stars::face_point` in Rust.
fn star_face_point(face: i32, uv: vec2<f32>) -> vec3<f32> {
    switch face {
        case 0: { return vec3<f32>(1.0, uv.x, uv.y); }
        case 1: { return vec3<f32>(-1.0, uv.x, uv.y); }
        case 2: { return vec3<f32>(uv.x, 1.0, uv.y); }
        case 3: { return vec3<f32>(uv.x, -1.0, uv.y); }
        case 4: { return vec3<f32>(uv.x, uv.y, 1.0); }
        default: { return vec3<f32>(uv.x, uv.y, -1.0); }
    }
}

/// **The furthest a star's disc may reach at `uv`, in radians**: one cell,
/// across the narrower of its two ways. The picture paints each star into
/// the cell it falls in and the eight round it (`stars::SPREAD`), so a
/// pixel within one cell of a star always finds that star in its own
/// texel, and a disc that reached further would be cut square by the next
/// texel along -- the cube's grid drawn back into the stars. A cell spans
/// `sqrt(1 + w^2) / (1 + u^2 + v^2)` of `1 / STAR_GRID` radians across
/// `u`, `w` being the other coordinate: 1 at a face's middle, 0.47 at its
/// corner.
fn star_reach(uv: vec2<f32>) -> f32 {
    let across = sqrt(1.0 + min(uv.x * uv.x, uv.y * uv.y)) / (1.0 + dot(uv, uv));
    return 0.98 * across / STAR_GRID;
}

// How much moonlight it takes to put a star out, as a brightness: under a
// full moon high in the sky only stars brighter than this are left, which
// is the field's two brightest steps and every figure. The real full moon
// takes the sky from thousands of stars to a few hundred, and a full-moon
// night that looked like a moonless one would make the moon a lamp and not
// a sky.
const STAR_WASH: f32 = 0.40;

// The milky band at its densest, in linear light added to the sky: grey,
// the least bit cool, because the galaxy's light is old stars and the eye
// sees it without colour at all -- the blue-white it once was (0.042,
// 0.047, 0.062) is what made a smooth band read as spilt milk -- and
// `BAND_WARM` toward the core, where the oldest and reddest of them are
// (`Band::warmth`). Neither ever reaches the field's faintest star
// (`LEVELS[0]`, 0.13), so the band is never mistaken for stars.
//
// **Smooth, and read filtered.** It was grain for a day: each cell a few
// chance specks, so a band of grey squares three to five pixels across --
// "полоса галактики слегка с шумом серым". Its structure is the density's
// own now (the core, the rifts, the ragged edges, all a degree or more
// across), and its points are its own crowd of faint stars, drawn as
// stars.
const BAND_LIGHT: vec3<f32> = vec3<f32>(0.036, 0.037, 0.039);
const BAND_WARM: vec3<f32> = vec3<f32>(0.046, 0.039, 0.030);

// **How dark the sky must be for the band to show**, as `night` (0 at the
// day's end, 1 once the sun is well down): from nothing at 0.70 to all of
// it at 1. The stars come out through the dusk and the band only after it,
// as on Earth -- in twilight the band is the first thing lost, long before
// the stars are. The moon does the same (`band_dark` in `clear_sky`): past
// a third of the moonlight it is gone, where the stars only thin.
const BAND_NIGHT: vec2<f32> = vec2<f32>(0.70, 1.0);

// **How wide a pixel of the picture being drawn is, in radians**: set by
// each fragment entry point from the derivative of its direction before it
// asks for the sky, because a star is a disc of so many *pixels* and a
// derivative cannot be taken inside the branches the stars are drawn in.
// A module-level private rather than a parameter, so `sky_in` and
// `clear_sky` keep the one argument every reader of them knows. Nought --
// an entry point that forgot -- draws every star at its reach's floor.
var<private> sky_pixel: f32 = 0.0;

// The width of a pixel at `dir`, from how `dir` changes across the quad.
fn pixel_of(dir: vec3<f32>) -> f32 {
    return max(length(dpdx(dir)), length(dpdy(dir)));
}

// A shooting star's light at its head, linear: brighter than any star of
// the field (0.74 at most) and a little warm, the colour of a meteor's
// sodium and iron rather than a star's.
const METEOR_COLOUR: vec3<f32> = vec3<f32>(1.15, 1.08, 0.92);

// **A shooting star's light toward `dir`**: the star `id` (`stars::Meteor`)
// at `progress` through its fall. Its path is drawn from the number here,
// not sent: where it starts (a bearing, and twenty to fifty-seven degrees
// up), which way it falls (downward, up to seventy degrees either side of
// straight down) and how long its arc is (seven to eighteen degrees). The
// clock that chose `id` is the server's, so every player's hash of it is
// the same path.
//
// A thin line along the great circle: a head that runs the arc, and a tail
// up to forty-five hundredths of it behind, brightest at the head and gone
// at its far end. It flares in over the first eighth and fades over the
// last third, so it neither switches on nor off.
//
// In the world's frame, not the stars': it burns in the air, and does not
// turn with the sky.
//
// Rejected: **its own pass**, a quad drawn over the sky. A pipeline, a
// buffer and a draw for something on the screen a second a night; here it
// is a branch every pixel takes the same way and a few dozen instructions
// on the frames it is in.
fn meteor_light(dir: vec3<f32>, progress: f32, id: f32) -> vec3<f32> {
    let azimuth = hash3(vec3<f32>(id, 3.1, 7.7)) * 6.2831853;
    let elevation = 0.35 + 0.65 * hash3(vec3<f32>(id, 11.3, 1.9));
    let start = vec3<f32>(cos(elevation) * cos(azimuth), sin(elevation), cos(elevation) * sin(azimuth));
    let down = normalize(vec3<f32>(0.0, -1.0, 0.0) + start * start.y);
    let side = cross(start, down);
    let lean = (hash3(vec3<f32>(id, 5.3, 23.1)) - 0.5) * 2.4;
    let heading = down * cos(lean) + side * sin(lean);
    let arc = 0.12 + 0.20 * hash3(vec3<f32>(id, 17.9, 2.3));
    // Where `dir` is, along the great circle from `start` and across it.
    let along = atan2(dot(dir, heading), dot(dir, start));
    let across = abs(dot(dir, cross(start, heading)));
    let head = arc * progress;
    let tail = max(head - arc * 0.45, 0.0);
    // Half a width of about a pixel and a half at the sizes people play at.
    let width = 0.0018;
    if (across > width || along < tail || along > head) {
        return vec3<f32>(0.0);
    }
    let core = 1.0 - across / width;
    let behind = (along - tail) / max(head - tail, 1e-4);
    let envelope = smoothstep(0.0, 0.12, progress) * (1.0 - smoothstep(0.66, 1.0, progress));
    let strength = 0.6 + 0.8 * hash3(vec3<f32>(id, 29.7, 13.1));
    return METEOR_COLOUR * core * behind * behind * envelope * strength;
}

// The moon's angular radius, in radians. Six times the real moon's, which
// is the size a moon has to be on a screen to be a face rather than a dot.
const MOON_RADIUS: f32 = 0.055;

// The moon's halo: the strengths of a tight core (about eight degrees to
// half), a middle skirt (about twenty) and a wide aureole (about thirty
// five), each a power of the cosine to the moon, at a full moon high. The
// core is the one that reads; the aureole is a lightening of the sky round
// the moon that is felt rather than seen. Tuned against the pictures of
// `what_the_night_sky_looks_like`: the core any brighter and a full moon
// became a street lamp with a smear round it.
const MOON_HALO: vec3<f32> = vec3<f32>(0.12, 0.030, 0.010);
// A little cool of the moon's own light: it is the air scattering, and air
// scatters blue.
const MOON_HALO_COLOUR: vec3<f32> = vec3<f32>(0.80, 0.88, 1.0);

// How much of a star's light each channel keeps for each *extra* airmass it
// crosses (`air_passes`). Blue is scattered out most and red least -- the
// reason a star on the horizon is amber -- but the numbers are gentler
// than the real atmosphere's, because a sky shown at the size of a screen
// shows the horizon's stars as a band of orange sand if they are not.
const AIR_PER_AIRMASS: vec3<f32> = vec3<f32>(0.065, 0.115, 0.200);

// How much of the light that left a point of the sky at height `up` (the
// sine of its elevation) reaches the eye, per channel: 1 at the zenith.
// The airmass is the rational `1.1 / (up + 0.1)`, the flat-slab airmass
// with a floor so that it stays finite at the horizon instead of going to
// infinity there; it is 11 at the horizon and 2 at thirty degrees. `exp`
// of a vector, once a pixel, and only on a pixel with stars to dim.
fn air_passes(up: f32) -> vec3<f32> {
    let airmass = 1.1 / (max(up, 0.0) + 0.1);
    return exp(-AIR_PER_AIRMASS * (airmass - 1.0));
}

// The faint green sky of a dark night: a band rising out of the horizon
// (where the air has eaten it) and fading by forty degrees up. Barely above
// the night's own colour -- it should be felt as a clear horizon lighter
// than the sky over it, not seen as a coloured stripe -- and mostly green
// with red and blue enough to keep it from being pure.
fn airglow(up: f32) -> vec3<f32> {
    let h = max(up, 0.0);
    let rise = smoothstep(0.0, 0.10, h);
    let fall = 1.0 / (1.0 + h * h * 28.0);
    return AIRGLOW_COLOUR * (rise * fall * fall);
}
const AIRGLOW_COLOUR: vec3<f32> = vec3<f32>(0.0014, 0.0058, 0.0028);

// The moon's face, sixteen pixels a row, two bits a pixel (0 the darkest
// sea, 3 a bright crater), the leftmost pixel lowest. The picture, in a form
// a person can read and redraw, is `engine::moon_face::PICTURE`, and
// `the_shader_carries_this_picture` holds these words to it.
//
// A private array rather than a texture: sixteen words cost nothing, and a
// binding for a sixteen-pixel picture is a texture unit the phone path
// counts (CLAUDE.md, "Hard limits").
var<private> MOON_ROWS: array<u32, 16> = array<u32, 16>(0xaaaaaaaau, 0xaaa556aau, 0xaa4a006au, 0xaa020016u, 0xa1080006u, 0x880a4006u, 0xa801a402u, 0xa406b902u, 0x9066a402u, 0xa06aa40au, 0xa4a4681au, 0xaa90681au, 0xaaaaa96au, 0xaaaaeaaau, 0xaaaaaaaau, 0xaaaaaaaau);

// The moon's lit colour, a little warm of white, and the earthshine's, a
// little blue of grey: the dark part of a crescent moon is lit by the Earth,
// which is a blue planet near its full.
const MOON_COLOUR: vec3<f32> = vec3<f32>(0.93, 0.91, 0.85);
const EARTHSHINE_COLOUR: vec3<f32> = vec3<f32>(0.62, 0.70, 0.90);

// How far into the light a pixel of the moon has to be for the full light,
// and the terminator's tone short of it. See `engine::moon_face`, which
// carries both.
const MOON_TERMINATOR: f32 = 0.18;
const MOON_EDGE: f32 = 0.62;

// ---- where the cloud is: one plan for the deck and the volume ----
//
// **The plan is the cloud field where the wind has carried it, and nothing
// else.** Both drawings of the cloud -- the flat deck (`deck_at`) and the
// marched volume (`cloud_density`) -- read the field at the same place for
// the same point of the sky, so the deck a phone draws, the volume a
// desktop draws and the water's picture of either have their clouds over
// the same fields.
//
// What the plan used to have and does not:
//
// * **A grid.** The field was snapped to cells about twelve blocks square,
//   so a cloud would read as pixel art. From the ground at any angle but
//   straight up a cell is a long thin parallelogram, and a nearly hard cut
//   across a grid leaves each cell on a cloud's edge part-transparent: the
//   edge was a staircase of slanted bands, which is the picture the owner's
//   friend called "наркотские" (`target/clouds/noon_n_cloud_edge_2x.png`).
//   The grid was the stair; a soft cut across a smooth field has none.
// * **A warp.** A second fetch bent the field by half a tile, which is
//   what curled every outline into the same S -- the swirl that read as a
//   cartoon. The volume's own noise frays an edge without a direction.

// The cut the cloud setting and the weather make together, in the field's
// own values: below it is clear sky.
//
// `cloudiness` decides where the cut is: at 0 nothing survives it, at 1
// most of the field does. Weather is the *other* half of where it lands. A
// player's cloud setting says what a fair sky looks like; the front says
// how far it has been overrun. So the two are combined rather than one
// winning: rain takes a sparse sky to nearly solid, and a player who turned
// clouds down still gets weather, because a downpour out of an empty sky is
// worse than either setting.
fn cloud_cut(overcast: f32) -> f32 {
    let cover = mix(globals.sky_params.y, 0.94, overcast);
    return 0.60 - cover * 0.40;
}

// Where the plan is read for a point of the world's ground plan.
//
// **Carried by the wind, not by the clock** (`Sky::blow_the_clouds`): the
// CPU integrates the world's wind into the drift, so a gale runs the cloud
// across the sky and a calm nearly stops it. 0.0022 a block is `CLOUD_SCALE`
// in `sky.rs`; the drift wraps at a whole number of tiles of both the field
// and the volume's noise, so the wrap moves no cloud.
fn cloud_plan_at(world_xz: vec2<f32>) -> vec2<f32> {
    let drift = vec2<f32>(globals.glow_dir.y, globals.glow_dir.w);
    return world_xz * 0.0022 + drift;
}

// ---- the deck: where a view ray meets the plane of the cloud ----
//
// Out of `fs_sky` so the sun's glare can ask the same question of the
// direction of the sun (`cloud_cover`, below): a ghost that shone through a
// cloud the player can see would be the flare read as a sticker. One
// function, so the two cannot disagree about where a cloud is.
struct Deck {
    // How squarely the ray meets the layer. At or under 0.015 it does not,
    // and nothing below is filled in.
    toward: f32,
    travel: f32,
    sample_at: vec2<f32>,
    density: f32,
    // How much cloud there is, 0..1, before the layer thins edge-on.
    amount: f32,
    // How deep into a cloud this is, 0 at its edge and 1 in a core: what
    // makes a belly grey and an edge bright.
    thick: f32,
    // 1 looking up at the deck, 0 looking down on it from above.
    from_below: f32,
};

fn deck_at(dir: vec3<f32>, overcast: f32) -> Deck {
    var deck: Deck;
    let eye = globals.camera_pos.xyz + globals.render_origin.xyz;
    let layer_height = CLOUD_BASE;
    let below = eye.y < layer_height;
    // Toward the layer: up if it is over us, down if we have climbed
    // above it. Rays going the other way never reach it at all.
    let toward = select(-dir.y, dir.y, below);
    deck.toward = toward;
    deck.from_below = select(0.0, 1.0, below);
    if (toward > 0.015) {
        let travel = abs(layer_height - eye.y) / max(toward, 1e-4);
        let sample_at = cloud_plan_at(eye.xz + dir.xz * travel);
        let density = cloud_field(sample_at).r;
        let cut = cloud_cut(overcast);
        // **A soft cut, a tenth of the field's range wide.** It was three
        // hundredths, which across a grid only ever landed inside one cell;
        // across a smooth field it would be a hard white outline a pixel
        // wide, the paper cut-out the deck was. A real cloud's edge is
        // where it thins to nothing, and this is that.
        deck.amount = smoothstep(cut - 0.02, cut + 0.08, density);
        deck.thick = smoothstep(cut, cut + 0.30, density);
        deck.travel = travel;
        deck.sample_at = sample_at;
        deck.density = density;
    }
    return deck;
}

// ---- the volume: a slab of air, marched ----
//
// See `engine::clouds` for why, and for what was rejected. The slab's base
// is the deck's plane, so the deck is the volume's floor drawn flat.

// The cloud's base and how deep the slab is, in world blocks. **The base
// is the deck's height**; the depth is what lets a cumulus over a meadow
// stand as tall as it is wide.
const CLOUD_BASE: f32 = 190.0;
const CLOUD_DEPTH: f32 = 150.0;

// The volume's noise, tiles a layer unit: two, so one tile is 227 blocks --
// the size of a cumulus's heads. A whole number of tiles in `CLOUD_WRAP`
// (78 units), so the drift's wrap moves no cloud.
const NOISE_TILES: f32 = 2.0;

// How much light a block of cloud at full density takes out. A cumulus
// core thirty blocks through is then opaque, and its frayed edge, at a
// tenth of the density, lets two thirds of the sky through forty blocks of
// it. It was 0.06, and every cloud had a fringe a hundred blocks wide: a
// soft grey smudge with no edge to catch the light.
const CLOUD_EXTINCTION: f32 = 0.10;

// Steps along a view ray through the slab, and the furthest a ray is
// followed. Sixteen steps cover a ray straight up at ten blocks a step; a
// ray at the horizon is cut at the reach, past which the fade and the haze
// have taken the cloud anyway. **Sixteen and not twenty-four**: the march
// measured 0.77 ms looking straight up into a bank at twenty-four steps and
// four light samples, and 0.55 at this and three (`what_the_clouds_cost`);
// the jitter (`ray_jitter`) and the tent the sky reads the picture through
// make the four rays under a tent one ray of sixty-four steps.
const CLOUD_STEPS: i32 = 16;
const CLOUD_REACH: f32 = 3200.0;

// How much of the cloud `cloud_density` builds: the plan and the column's
// profile alone (a light sample far from the point it lights), the large
// puffs on it, or the fine ones as well (what the eye sees).
const CLOUD_PLAN_ONLY: u32 = 0u;
// How far the fine puffs are drawn, in blocks along the ray.
const CLOUD_FINE_REACH: f32 = 1200.0;
const CLOUD_PUFFS: u32 = 1u;
const CLOUD_FINE: u32 = 2u;

// **The billows**: the noise tile again, this many times smaller (69
// blocks a tile, its puffs nine to seventeen blocks across), and how much
// of a cloud's density they may take away. They were there before, at
// 0.55 and only where the cloud was already under seven tenths and
// scaled down by how dense it was -- so they frayed a wisp and never
// touched an edge, and the owner's noon cloud at Высоко was a smooth
// gradient with no heads on it («размыты и будто в низком качестве»).
// Now they bite everywhere a cloud is, as hard as 0.85: a core is still a
// core (a remap from a low threshold leaves one at one), but the rim and
// the crown are where the threshold lands, and they come out as rounded
// heads.
//
// The plan's own ramp was steepened as well, to half its width, and taken
// back: every cloud grew into its neighbour, the gaps between them closed,
// and the lit flank of a bank rang with contour lines.
const CLOUD_BILLOW_TILES: f32 = 3.3;
const CLOUD_BILLOW: f32 = 0.85;

// The nearest light sample sees the billows too, so a head shades the
// crease beside it -- the cauliflower is light as much as outline. One
// more fetch a lit step (`CLOUD_PUFFS` there was the large puffs alone).
const CLOUD_LIGHT_DETAIL: u32 = 2u;

// **How much denser the eye finds a cloud than its density says**, capped
// at a core's. The density's edges are ramps a hundred blocks long (the
// plan is a smooth field, and the crown falls off over six tenths of the
// column), and at a tenth of `CLOUD_EXTINCTION` a ray through a ramp gave
// a fringe of half-transparent grey round every cloud: the soft edge read
// as a low-quality picture whatever the resolution, because a march at
// the frame's full size drew it too (`what_the_sharp_clouds_look_like`).
// Two and a half times makes what the billows leave nearly opaque within
// a few blocks of its surface, so the edge is where the billows put it.
// Four was tried: hard enough that the edge stepped from one small texel
// to the next, a saw along the holes in a sunset bank. The light is not
// scaled -- the shading is the cloud's as it was, only its outline moved.
const CLOUD_FILL: f32 = 2.5;

// **The towers**: how tall a column stands is its plan's crown times this
// much and this much more of the large puffs (`n.r`), so a field of cloud
// is a row of rounded towers of different heights over one flat base --
// not one slab with a dome on it, which from anywhere but straight under
// read as a grey ceiling. The large puffs then bite the column by up to
// `CLOUD_PUFF_BITE` of their own lack (it was 0.8 when they were the only
// shape; the towers carry part of that now).
const CLOUD_TOWER_LOW: f32 = 0.55;
const CLOUD_TOWER_SPAN: f32 = 0.6;
const CLOUD_PUFF_BITE: f32 = 0.6;

// **More steps where the cloud is** (`cloud_march`): a ray that finds
// cloud goes back most of a step and walks on at a third of it, never
// finer than ten blocks, until two samples running find none; at most six
// steps more than `CLOUD_STEPS` a ray. 1 on; 0 is the even march, for a
// before-and-after.
//
// Not more steps everywhere: sixty-four even steps drew this picture and
// cost four times the march. A lit flank seen low is where the even march
// failed -- the large puffs, sixty blocks across, sampled forty and more
// blocks apart along a grazing ray, came out as moire, the faint rings of
// contour lines the owner saw on the sunlit side of a bank, which neither
// the jitter nor the mean of a step's two ends took away.
const CLOUD_REFINE: u32 = 1u;
const CLOUD_INSIDE: f32 = 0.34;
const CLOUD_INSIDE_LEAST: f32 = 10.0;
const CLOUD_INSIDE_EXTRA: i32 = 6;

// Samples toward the sun from a lit step: five, twenty and sixty-five
// blocks out, the nearest with the billows on it. Three and not four, and
// one of them fine and not two, for the cost (`HIGH_MARCH_SCALE`): with
// four and two the march at a half was 3.4 ms looking up.
const CLOUD_LIGHT_TAPS: u32 = 3u;

// **Light that scatters more than once**, as three octaves: each the last
// one's share times this, through a third of the cloud, with a phase half
// as peaked (the octaves' phases are made once a ray, `phases` in
// `cloud_march`). It was one octave with a floor (`max(beer, half of a
// tenth of it)`), and the floor was the flat grey of every shaded body:
// whatever the depth, the light came out the same.
const CLOUD_SCATTER_KEEP: f32 = 0.5;
// The three octaves together, scaled back: unshadowed they sum to one and
// three quarters of the single one they replaced, and every sunlit flank
// came out the flat white of a clipped picture, its billows gone in it.
const CLOUD_SCATTER_NORM: f32 = 0.7;

// How much of the sky's light a step keeps however buried it is under the
// cloud just above it; the rest goes with the near light sample's depth.
const CLOUD_AMBIENT_FLOOR: f32 = 0.45;

// **The lumps' own shade**: a step at the heart of a puff (`cloud_lump` at
// one) stands out of the body and catches more of the sky and the sun than
// a step in a crease between two (at nought), by this much either way.
// The light samples find the large creases; a crease ten blocks wide is
// narrower than their first leg, and the belly seen from under it, lit by
// the sky alone, had nothing else to tell one puff from the next -- the
// smooth grey mass the owner called it.
const CLOUD_LUMP_DARK: f32 = 0.7;
const CLOUD_LUMP_BRIGHT: f32 = 1.15;

// How much of the billows this ray may have, 0..1, set by the march from
// its step (`cloud_march`); one everywhere else.
var<private> cloud_billow_weight: f32 = 1.0;
// How much of a puff's heart the last `cloud_density` stood in, 0..1: the
// large puffs, and the billows where the step can hold them. Read by the
// march straight after its own sample, before the light samples overwrite
// it.
var<private> cloud_lump: f32 = 0.5;

// The slab for this much weather: **lower and deeper under rain** -- the
// grey ceiling a storm is comes down to meet the hills, and stands taller
// than any fair-weather cloud.
fn cloud_slab(overcast: f32) -> vec2<f32> {
    let base = CLOUD_BASE - 30.0 * overcast;
    return vec2<f32>(base, base + CLOUD_DEPTH + 80.0 * overcast);
}

// `x` measured from `low` up to one: what is left of a density once
// `low` of it has been taken away, stretched so a core is still a core.
fn remap_from(x: f32, low: f32) -> f32 {
    return clamp((x - low) / max(1.0 - low, 1e-3), 0.0, 1.0);
}

// **The cloud at a point of the world**, 0..1: the one function the sky's
// march and the glare's `volume_cover` both read.
//
// The plan says how deep into a cloud the column is (`core`); the core says
// how tall the column stands, so a thick cloud is a tower and a thin one a
// flat-topped puff; the base is flat, as a cumulus's base is flat (it is
// the height the air reaches its dew point, the same for every cloud over
// a field); the top is rounded. Then the noise takes the cloud away where
// it is low -- the large puffs everywhere, the fine ones (`fine`) only
// where the cloud is already thin, so a core stays solid and an edge
// frays into heads.
fn cloud_density(p: vec3<f32>, cut: f32, slab: vec2<f32>, detail: u32) -> f32 {
    let h = (p.y - slab.x) / (slab.y - slab.x);
    if (h <= 0.0 || h >= 1.0) {
        return 0.0;
    }
    let at = cloud_plan_at(p.xz);
    let plan = cloud_field(at).r;
    // A little outside the deck's cut, so the noise has an edge to bite.
    let core = clamp((plan - cut + 0.06) / 0.16, 0.0, 1.0);
    if (core <= 0.0) {
        return 0.0;
    }
    let crown = mix(0.28, 1.0, core);
    let rise = clamp(h / 0.08, 0.0, 1.0);
    if (detail == CLOUD_PLAN_ONLY) {
        let fall = clamp((crown - h) / (crown * 0.6), 0.0, 1.0);
        // What the noise takes away on average, so a light sample read
        // from the plan alone is not a shadow of a cloud that is not there.
        return core * rise * fall * (2.0 - fall) * 0.55;
    }
    let n = textureSampleLevel(cloud_noise, cloud_sampler, vec3<f32>(at.x, p.y * 0.0022, at.y) * NOISE_TILES, 0.0);
    let tower = crown * (CLOUD_TOWER_LOW + CLOUD_TOWER_SPAN * n.r);
    let fall = clamp((tower - h) / (tower * 0.5), 0.0, 1.0);
    var d = core * rise * fall * (2.0 - fall);
    d = remap_from(d, (1.0 - n.r) * CLOUD_PUFF_BITE);
    cloud_lump = n.r;
    if (detail == CLOUD_FINE && d > 0.0) {
        // The same tile again, CLOUD_BILLOW_TILES times smaller and turned
        // on its side, so its puffs do not line up with the large ones:
        // the billows on a cloud's rim and crown, a dozen blocks across.
        let q = vec3<f32>(at.y, p.y * 0.0022, -at.x) * (NOISE_TILES * CLOUD_BILLOW_TILES) + vec3<f32>(0.37, 0.11, 0.73);
        let m = textureSampleLevel(cloud_noise, cloud_sampler, q, 0.0);
        let billows = m.r * 0.55 + m.g * 0.30 + m.b * 0.15;
        cloud_lump = mix(n.r, billows * 0.6 + n.r * 0.4, cloud_billow_weight);
        // Billowed over the top and wisped under it: the puffs' rounded
        // heads are what is left where they are dense, and near the flat
        // base the inverse -- what is left between them -- is the ragged
        // fringe a cumulus's underside trails.
        let shape = mix(billows, 1.0 - billows, smoothstep(0.03, 0.15, h));
        d = remap_from(d, shape * (CLOUD_BILLOW * cloud_billow_weight));
    }
    return d;
}

// Where a ray from `eye` is inside the slab: from x to y along it, or
// y <= x when it never is.
fn slab_span(eye: vec3<f32>, dir: vec3<f32>, slab: vec2<f32>) -> vec2<f32> {
    if (abs(dir.y) < 1e-5) {
        let inside = eye.y > slab.x && eye.y < slab.y;
        return select(vec2<f32>(1.0, 0.0), vec2<f32>(0.0, CLOUD_REACH), inside);
    }
    let a = (slab.x - eye.y) / dir.y;
    let b = (slab.y - eye.y) / dir.y;
    let near = max(min(a, b), 0.0);
    return vec2<f32>(near, min(max(a, b), near + CLOUD_REACH));
}

// How the slab thins toward the horizon: the deck's own fade, so the
// volume ends where the deck did and the sky at the horizon is still the
// fog's colour exactly (`engine::fog`).
fn cloud_edge_on(dir: vec3<f32>) -> f32 {
    return smoothstep(0.015, 0.30, abs(dir.y));
}

// The Henyey-Greenstein phase, times four pi so that light scattered the
// same way in every direction is one.
fn henyey_greenstein(cos_angle: f32, g: f32) -> f32 {
    let g2 = g * g;
    let denominator = 1.0 + g2 - 2.0 * g * cos_angle;
    return (1.0 - g2) / (denominator * sqrt(denominator));
}

// A pixel's offset along its ray, 0..1, so neighbouring rays sample the
// slab at different depths and the step shows as a fine grain the sky's
// tent then smooths (`fs_sky_volume`), not as contour lines across every
// cloud.
//
// **A 2x2 ordered (Bayer) pattern, so that every two-by-two block of the
// small picture holds the same four offsets a quarter of a step apart**:
// the tent the sky reads the picture through averages such a block, and
// the four rays under it are then one ray of sixty-four steps rather than
// four guesses at a ray of sixteen.
//
// It was the 4x4 pattern, whose two-by-two blocks are the same four
// offsets shifted by an eighth or a sixteenth of a step from one block to
// the next -- a finer depth the tent cannot average, because it never
// covers more than one block. At a quarter's texel that shift was sixteen
// screen pixels apart and nobody saw it; marched at a half for Высоко, a
// crown thinner than a step came out as streaks eight pixels apart, the
// fur back (`the_top_of_a_cloud_has_no_fur_of_columns`: 1.16 at a half,
// 0.86 with this; and 1.67 against a pass at the frame's full size).
//
// It was interleaved gradient noise, which is a stripe pattern: one column
// to the next its offset moves on by 0.556 of a step, so neighbouring
// columns alternate early and late. Wherever a cloud is thinner than a step
// -- the crown of a cloud a few hundred blocks off, the frayed top of a
// bank near the horizon at sunset -- whether a ray finds it depends on that
// offset alone, and the crown came out as a fur of vertical streaks one
// small texel (four screen pixels) apart. It was not the upsample: marched
// at full size the fur was there too, and with every ray at the middle of
// its step there was none (and contour lines instead). Forty-eight steps
// took it away as well, at three times the steps; this takes it away for
// nothing (`the_top_of_a_cloud_has_no_fur_of_columns`).
fn ray_jitter(pixel: vec2<f32>) -> f32 {
    let at = vec2<u32>(pixel) & vec2<u32>(1u);
    // Indexed by a value, so a `var`: WGSL indexes a `let` array only by a
    // constant.
    var bayer = array<f32, 4>(0.0, 2.0, 3.0, 1.0);
    return (bayer[at.y * 2u + at.x] + 0.5) / 4.0;
}

// **The colours of a cloud, which are the weather.** A fair-weather cloud
// is a white thing with a grey underside. A rain cloud is neither: it is
// dark all over, blue-grey rather than white-grey, and it has *less*
// contrast across it, not more -- the shape stops reading because there is
// no gap for the light to come through. The deck and the volume both start
// from these.
struct CloudTones {
    sunlit: vec3<f32>,
    shaded: vec3<f32>,
};

fn cloud_tones(overcast: f32) -> CloudTones {
    var tones: CloudTones;
    let sunlit = mix(vec3<f32>(1.02, 0.99, 0.95), vec3<f32>(0.40, 0.42, 0.48), overcast);
    let shaded = mix(vec3<f32>(0.48, 0.52, 0.62), vec3<f32>(0.20, 0.21, 0.26), overcast);
    tones.sunlit = sunlit;
    tones.shaded = shaded;
    return tones;
}

// **A cloud's colour once it is in the air**: dimmed with the hour, warmed
// by a sunset, faded into the air with distance. The same for the deck and
// the volume, which is what keeps a night cloud dim on both.
//
// `sunset` is how much of the cloud the sunset's underglow may replace:
// the deck, which has no light of its own to speak of, takes nine tenths;
// the volume, already lit from the side by a low sun, takes less.
fn cloud_in_air(lit: vec3<f32>, dir: vec3<f32>, travel: f32, sunset: f32) -> vec3<f32> {
    let daylight = globals.sun.w;
    // Warmed by a low sun, like everything else in the sky is.
    var cloud = lit * mix(vec3<f32>(0.30, 0.33, 0.42), vec3<f32>(1.0), daylight);
    // **...and after dark, lit by the air it hangs in.** The line above
    // takes a cloud down to about a third of its noon brightness and no
    // further, while the sky behind it goes from noon to midnight by a
    // factor of twenty-five: at midnight the deck came out five to six
    // times as bright as the sky round it and five times the moonlit
    // ground under it (measured off the game at 0.92, ULTRA and MEDIUM
    // alike: cloud 163 of 255, sky 53, sand 25) -- a lamp-lit ceiling
    // over a dark world, and the brightest thing in a night frame, with
    // every hole in a canopy against it a white speck. Scaled by the
    // air's own brightness (the fog colour, which carries the hour, the
    // moon and the weather) once that falls below `CLOUD_DARK_BELOW`, so
    // a night cloud stays a little lighter than the night sky -- the
    // same proportion whether the moon is full or new -- and the same
    // thing the murk under water already does (`Fog::color`). Above the
    // threshold this is one: noon, a storm at noon and the sunset the
    // deck catches below are exactly what they were.
    let air = dot(globals.fog_color.rgb, GRADE_LUMA);
    cloud = cloud * min(air / CLOUD_DARK_BELOW, 1.0);
    // **Past the Simple step, the cloud catches the sunset.** Cloud on
    // the sun's side of a low sky is lit from underneath by light that
    // has crossed the most air, and that underside is the colour of
    // the glow, only brighter than the sky beside it -- which is the
    // one sight that makes a sunset worth stopping for. Its own
    // brightness is kept (the mix is toward the glow at the cloud's
    // luminance) so a grey rain cloud is not turned into a lamp.
    if (LIGHTING >= 1u) {
        let luma = dot(cloud, vec3<f32>(0.2126, 0.7152, 0.0722));
        let lit_from_below = globals.horizon_glow.rgb * luma * 1.7;
        cloud = mix(cloud, lit_from_below, clamp(glow_lobe(vec3<f32>(dir.x, 0.0, dir.z)) * sunset, 0.0, 1.0));
    }
    // Aerial perspective -- cloud thirty kilometres away is the colour of
    // the air between, and without it the layer reads as a ceiling
    // painted directly overhead. Toward the air's colour in *this*
    // direction, sunset included, or a distant cloud on the sun's side
    // would fade to lavender against an orange horizon.
    let haze = clamp(travel / 26000.0, 0.0, 0.75);
    return mix(cloud, glow_over(globals.fog_color.rgb, dir), haze);
}

// **The march.** Premultiplied light in rgb, how much of the sky behind is
// hidden in a.
//
// Each step that finds cloud takes three samples toward the sun
// (`CLOUD_LIGHT_TAPS`) and lets through what Beer-Lambert says survives
// that much cloud, in three octaves for the light that scatters more than
// once (`CLOUD_SCATTER_KEEP`), without which a cumulus's shaded side is
// black where a real one is grey. Inside a cloud the steps are a third as
// long (`CLOUD_REFINE`). Then:
//
// * **the phase**: most of a cloud's light goes on forward, so the thin
//   edge of a cloud between the eye and the sun is the brightest thing in
//   it -- the silver lining -- and the side away from the sun is lit
//   mostly by the sky;
// * **the powder**: the outer skin of a cloud facing the eye scatters less
//   back at it than the inside does, so a lit cumulus has darker rims and
//   bright folds, the cauliflower look, unless the sun is behind it;
// * **the ambient**: the sky lights the top and the ground does not light
//   the base, so a belly is grey whatever the sun does.
fn cloud_march(dir: vec3<f32>, pixel: vec2<f32>) -> vec4<f32> {
    let overcast = clamp(globals.sky_params.w, 0.0, 1.0);
    let slab = cloud_slab(overcast);
    let fade = cloud_edge_on(dir);
    let eye = globals.camera_pos.xyz + globals.render_origin.xyz;
    let span = slab_span(eye, dir, slab);
    if (span.y <= span.x || fade <= 0.0) {
        return vec4<f32>(0.0);
    }
    let cut = cloud_cut(overcast);
    let to_sun = -globals.sun.xyz;
    // A sun under the horizon still lights the slab's underside for a
    // while, from just under it, and never from below the ground.
    let light_dir = normalize(vec3<f32>(to_sun.x, max(to_sun.y, 0.06), to_sun.z));
    let mu = dot(dir, to_sun);
    let phases = vec3<f32>(
        mix(henyey_greenstein(mu, -0.15), henyey_greenstein(mu, 0.72), 0.32),
        mix(henyey_greenstein(mu, -0.075), henyey_greenstein(mu, 0.36), 0.32) * CLOUD_SCATTER_KEEP,
        mix(henyey_greenstein(mu, -0.0375), henyey_greenstein(mu, 0.18), 0.32) * CLOUD_SCATTER_KEEP * CLOUD_SCATTER_KEEP,
    );
    let forward = clamp(mu, 0.0, 1.0);
    let tones = cloud_tones(overcast);
    // The direct light: the sun's colour (warm when it is low), and less
    // of it the more weather is in the way.
    let sun_up = smoothstep(-0.10, 0.04, to_sun.y);
    let direct = tones.sunlit * globals.sun_color.rgb * (0.95 * (1.0 - overcast * 0.7) * sun_up);
    // **A fair-weather base is a light grey, not a slate one.** The first
    // numbers here were the deck's shaded tone at six tenths, and every
    // cumulus at noon came out the grey of a storm.
    let top = tones.sunlit * 0.92;
    let belly = mix(tones.shaded, tones.sunlit, 0.3) * 0.8;

    let dt = (span.y - span.x) / f32(CLOUD_STEPS);
    // **The billows only where the step can see them.** A head a dozen
    // blocks across, sampled forty blocks apart along a low ray, is found
    // or missed by the jitter alone, and the crown of every bank off
    // toward the horizon came out as a fur of vertical streaks, column by
    // column (the fur `ray_jitter` was written against). Looking up, a
    // step is ten to twenty blocks and the heads are all there; toward the
    // horizon they fade out and the large puffs draw the edge, as before.
    // Measured on the step inside a cloud (`CLOUD_INSIDE`), which is the
    // one that meets them.
    cloud_billow_weight = 1.0 - smoothstep(8.0, 28.0, dt * CLOUD_INSIDE);
    var t = span.x + dt * ray_jitter(pixel);
    var through = 1.0;
    var light = vec3<f32>(0.0);
    var depth = 0.0;
    var last = 0.0;
    var step = dt;
    var inside = false;
    var entry = 0.0;
    for (var i = 0; i < CLOUD_STEPS + CLOUD_INSIDE_EXTRA; i = i + 1) {
        if (t > span.y) {
            break;
        }
        let p = eye + dir * t;
        // The fine puffs only near: a dozen blocks across, a kilometre off
        // they are a quarter of a pixel, and sampled two hundred blocks
        // apart along a low ray they came out as a fur of vertical streaks
        // on every distant cloud.
        cloud_lump = 0.5;
        let d = cloud_density(p, cut, slab, select(CLOUD_PUFFS, CLOUD_FINE, t < CLOUD_FINE_REACH));
        let lump = smoothstep(0.25, 0.75, cloud_lump);
        if (CLOUD_REFINE == 1u && !inside && d > 0.002) {
            inside = true;
            entry = t;
            let fine = max(dt * CLOUD_INSIDE, min(dt, CLOUD_INSIDE_LEAST));
            if (fine < dt * 0.9) {
                step = fine;
                if (t - (dt - step) > span.x) {
                    t = t - (dt - step);
                    continue;
                }
            }
        }
        if (d > 0.002) {
            // Toward the sun, five, twenty and sixty-five blocks out
            // (`CLOUD_LIGHT_TAPS`); the nearest twice over for the sky's
            // light, which comes from above as the noon sun does.
            var shade = 0.0;
            var near = 0.0;
            var reach = 0.0;
            var leg = 5.0;
            for (var j = 0u; j < CLOUD_LIGHT_TAPS; j = j + 1u) {
                reach = reach + leg;
                var kind = CLOUD_PLAN_ONLY;
                if (j < 1u) {
                    kind = CLOUD_FINE;
                } else if (j == 2u) {
                    kind = CLOUD_PUFFS;
                }
                let s = cloud_density(p + light_dir * reach, cut, slab, kind) * leg;
                shade = shade + s;
                if (j < 1u) {
                    near = near + s * 2.0;
                }
                leg = leg * 3.0;
            }
            let optical = shade * CLOUD_EXTINCTION;
            let beer = (exp(-optical) * phases.x + exp(-optical * 0.35) * phases.y + exp(-optical * 0.1225) * phases.z) * CLOUD_SCATTER_NORM;
            let powder = mix(1.0 - exp(-(optical + d) * 2.0), 1.0, 0.35 + 0.65 * forward);
            let h = (p.y - slab.x) / (slab.y - slab.x);
            // The sky's light, from above: less of it under more cloud, so a
            // thick tower's base is darker than a thin puff's and the
            // underside of a bank reads as the shapes above it.
            let ambient = mix(belly, top, smoothstep(0.0, 0.7, h)) * (CLOUD_AMBIENT_FLOOR + (1.0 - CLOUD_AMBIENT_FLOOR) * exp(-near * CLOUD_EXTINCTION * 0.9));
            let lum = (direct * (beer * powder) + ambient) * mix(CLOUD_LUMP_DARK, CLOUD_LUMP_BRIGHT, lump);
            // **The step's cloud is the mean of its two ends**, not the far
            // end's alone. With the fill (`CLOUD_FILL`) a ray's first
            // sample inside a cloud takes most of the light it will ever
            // have, so where it lands -- a quarter of a step early or late,
            // by the jitter -- decided the colour, and a lit flank seen
            // low came out as rings of contour lines a quarter step apart.
            // The mean shares the entry between two samples.
            let kept = exp(-min(0.5 * (d + last) * CLOUD_FILL, 1.0) * CLOUD_EXTINCTION * step);
            light = light + lum * (through * (1.0 - kept));
            depth = depth + t * (through * (1.0 - kept));
            through = through * kept;
            if (through < 0.05) {
                break;
            }
        }
        if (inside && t > entry && d <= 0.002 && last <= 0.002) {
            inside = false;
            step = dt;
        }
        last = d;
        t = t + step;
    }
    let alpha = 1.0 - through;
    if (alpha < 0.002) {
        return vec4<f32>(0.0);
    }
    let cloud = cloud_in_air(light / alpha, dir, depth / alpha, 0.45);
    // The 0.96 the deck has: even a thick bank lets a twenty-fifth of the
    // sky through, so it never reads as a hole cut in the sky.
    let seen = alpha * fade * 0.96;
    return vec4<f32>(cloud * seen, seen);
}

// How much of the sky `cloud_march` would find hidden in `dir`, and
// nothing else: the same steps, the same refinement inside a cloud, the
// same fill and the same mean of a step's two ends -- the alpha to the
// last bit -- without the three taps toward the sun each step inside a
// cloud pays for its light. The rim's coverage at the frame's own size
// (`fs_sky_volume`); its colour comes from the small picture.
fn cloud_coverage_from(dir: vec3<f32>, jitter: f32) -> f32 {
    let overcast = clamp(globals.sky_params.w, 0.0, 1.0);
    let slab = cloud_slab(overcast);
    let fade = cloud_edge_on(dir);
    let eye = globals.camera_pos.xyz + globals.render_origin.xyz;
    let span = slab_span(eye, dir, slab);
    if (span.y <= span.x || fade <= 0.0) {
        return 0.0;
    }
    let cut = cloud_cut(overcast);
    let dt = (span.y - span.x) / f32(CLOUD_STEPS);
    cloud_billow_weight = 1.0 - smoothstep(8.0, 28.0, dt * CLOUD_INSIDE);
    var t = span.x + dt * jitter;
    var through = 1.0;
    var last = 0.0;
    var step = dt;
    var inside = false;
    var entry = 0.0;
    for (var i = 0; i < CLOUD_STEPS + CLOUD_INSIDE_EXTRA; i = i + 1) {
        if (t > span.y) {
            break;
        }
        let d = cloud_density(eye + dir * t, cut, slab, select(CLOUD_PUFFS, CLOUD_FINE, t < CLOUD_FINE_REACH));
        if (CLOUD_REFINE == 1u && !inside && d > 0.002) {
            inside = true;
            entry = t;
            let fine = max(dt * CLOUD_INSIDE, min(dt, CLOUD_INSIDE_LEAST));
            if (fine < dt * 0.9) {
                step = fine;
                if (t - (dt - step) > span.x) {
                    t = t - (dt - step);
                    continue;
                }
            }
        }
        if (d > 0.002) {
            through = through * exp(-min(0.5 * (d + last) * CLOUD_FILL, 1.0) * CLOUD_EXTINCTION * step);
            if (through < 0.05) {
                break;
            }
        }
        if (inside && t > entry && d <= 0.002 && last <= 0.002) {
            inside = false;
            step = dt;
        }
        last = d;
        t = t + step;
    }
    let alpha = 1.0 - through;
    if (alpha < 0.002) {
        return 0.0;
    }
    return alpha * fade * 0.96;
}

// How much of the sky the volume hides in direction `dir`: the march with
// no light in it, on a dozen steps. The glare's corners ask it
// (`cloud_cover`), five times a quad.
fn volume_cover(dir: vec3<f32>) -> f32 {
    let overcast = clamp(globals.sky_params.w, 0.0, 1.0);
    let slab = cloud_slab(overcast);
    let eye = globals.camera_pos.xyz + globals.render_origin.xyz;
    let span = slab_span(eye, dir, slab);
    if (span.y <= span.x) {
        return 0.0;
    }
    let cut = cloud_cut(overcast);
    let dt = (span.y - span.x) / 12.0;
    var optical = 0.0;
    for (var i = 0; i < 12; i = i + 1) {
        // Filled as the sky's march fills it (`CLOUD_FILL`), so a sun
        // behind a rim the player sees as solid is hidden by it.
        let d = cloud_density(eye + dir * (span.x + dt * (f32(i) + 0.5)), cut, slab, CLOUD_PUFFS);
        optical = optical + min(d * CLOUD_FILL, 1.0) * dt;
    }
    return (1.0 - exp(-optical * CLOUD_EXTINCTION)) * cloud_edge_on(dir) * 0.96;
}

@fragment
fn fs_sky(in: SkyOut) -> @location(0) vec4<f32> {
    // The direction this pixel is looking, in world space: the far
    // plane point the rasterizer handed over, less the eye. See
    // `SkyOut` for why neither the matrix nor the near plane is here.
    // Both of these are measured from the point the frame is drawn
    // around, and both are therefore small. **They used to be absolute
    // world coordinates**, and the subtraction of two seven-digit
    // numbers whose difference is a few hundred is where most of the
    // precision in this shader went: the reconstructed direction wobbled
    // by a fraction of a degree that changed every frame, which is the
    // sky visibly trembling.
    let dir = normalize(in.far_point.xyz / in.far_point.w - globals.camera_pos.xyz);
    sky_pixel = pixel_of(dir);
    // The same grade the terrain ends on, so the horizon still meets the
    // fog exactly. See `grade`.
    return vec4<f32>(grade(sky_in(dir)), 1.0);
}

// **The sky's upper half, for the water to mirror** (`engine::reflection`):
// the size of the picture `fs_sky_dome` fills, which `reflection::DOME_SIZE`
// is held to by a test. Wide for the clouds along the horizon, where a lake
// looked along mirrors the sky; short, because the rows are spent near the
// horizon (`fs_sky_dome`) and the zenith is one colour.
const DOME_SIZE: vec2<f32> = vec2<f32>(512.0, 128.0);

// **The sky in every direction over the horizon**, one picture a frame, for
// the water's Sky step and above (`water::Reflections`): the column is the
// compass and the row is the height, with the height spent where a lake
// mirrors it -- the sine of the elevation is the square of the distance up
// from the bottom row, so a third of the rows lie in the first two degrees
// over the horizon. `reflection_dome_uv` in shader.wgsl is the inverse.
//
// **The sky's own shader in another direction, and not a copy of it**: the
// clouds, the sun's disc and the stars the player sees are the ones the
// water shows. Ungraded, because the terrain shader grades the water it is
// mixed into -- graded here as well, the reflection was the sky's grade
// twice over and a shade darker and greyer than the sky over it.
//
// Rejected: the screen's own sky (`sky target`) *instead of* this. It holds
// only what the camera looks at, and a lake looked down into mirrors the
// sky behind and above the camera, which no pixel of the frame has drawn.
// The Full step reads it *before* this, where it has the direction
// (`water_frame_sky` in shader.wgsl): `sky_in` is the flat deck, and under
// a marched sky the clouds in the water were other, softer clouds.
// The dome's own vertex stage: the target covered, and nothing handed on --
// `fs_sky_dome` works its direction out of the pixel, and a vertex output no
// stage reads is a pipeline wgpu refuses.
@vertex
fn vs_sky_dome(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let x = f32((index << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(index & 2u) * 2.0 - 1.0;
    return vec4<f32>(x, y, 0.0, 1.0);
}

@fragment
fn fs_sky_dome(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = at.xy / DOME_SIZE;
    let up = 1.0 - uv.y;
    let rise = up * up;
    let around = (uv.x - 0.5) * 6.2831853;
    let level = sqrt(max(1.0 - rise * rise, 0.0));
    let dir = vec3<f32>(cos(around) * level, rise, sin(around) * level);
    sky_pixel = pixel_of(dir);
    return vec4<f32>(sky_in(dir), 1.0);
}

// **The sky in one direction with no cloud in it**: the colour, the stars,
// the moon and the sun. What the deck (`sky_in`) and the volume
// (`fs_sky_volume`) are both laid over -- the stars come back out separately
// because a cloud hides them and not the sky's own colour.
struct ClearSky {
    colour: vec3<f32>,
    stars: vec3<f32>,
    // The sun's glow toward `dir`, and what the weather leaves of it: the
    // deck's bright rim is made of these.
    glow: f32,
    glow_through: f32,
};

fn clear_sky(dir: vec3<f32>) -> ClearSky {
    let daylight = globals.sun.w;
    // The sun's *position*, which is the opposite of the direction its
    // light travels.
    let to_sun = -globals.sun.xyz;

    // How far the weather has come in, 0..1, eased on the CPU -- see
    // `Sky::overcast`. Read once here because four separate things in
    // this function want it: the stars go out behind cloud, the sun and
    // moon stop being discs, the deck spreads, and its colour drops
    // toward slate.
    let overcast = clamp(globals.sky_params.w, 0.0, 1.0);
    // What is left of a body in the sky once there is weather in front
    // of it. Not zero at the top: even a storm has a bright patch where
    // the sun is, and taking it to nothing makes a storm sky perfectly
    // flat -- which is the one thing an actual storm sky never is.
    let through_cloud = 1.0 - overcast * 0.88;

    // ---- the sky colour ----
    //
    // **One colour, not a gradient.** It used to run from the fog colour
    // at the horizon to a deeper blue at the zenith along `pow(up,
    // 0.65)`, so the sky's tint changed with how high in it you looked
    // -- and the player asked for that to stop: a sky that is one shade
    // above the horizon, the way the rest of this world is flat colour
    // with hard edges. What is kept is the band at the horizon, where
    // the sky still becomes the fog colour exactly, because that is what
    // the terrain fades into: any difference between the two shows up
    // as a visible line where the world ends. The band is narrow --
    // about seven degrees -- so it reads as haze on the horizon rather
    // than as the gradient coming back.
    let height = clamp(dir.y, -1.0, 1.0);
    let up = clamp(height, 0.0, 1.0);
    // **Deeper with the grade, by exactly what the horizon lost.** The fog
    // is a greyer, paler colour with it (`Fog::horizon_haze`) and the sky
    // overhead is drawn from the fog; at the old ratio the noon overhead
    // went the milky blue of the horizon and the whole sky read as haze.
    // These put the noon zenith back where it was -- (0.35, 0.59, 0.95)
    // before the grade -- so the haze is a band at the horizon, as in the
    // references, and not the sky.
    let overhead = select(vec3<f32>(0.62, 0.74, 1.06), vec3<f32>(0.57, 0.72, 1.10), GRADE);
    let sky_blue = globals.fog_color.rgb * overhead;
    var colour = mix(globals.fog_color.rgb, sky_blue, smoothstep(0.0, 0.12, up));
    // **The one gradient this sky has, and only while the sun is low.**
    // The flat colour above is what the player asked for and it is what
    // noon still is; the glow is zero there (`Sky::horizon_glow`). Under
    // a low sun it rises out of the horizon toward the sun's bearing and
    // is gone forty degrees up, so what reads is a sunset rather than the
    // old zenith gradient come back. At the horizon `colour` is exactly
    // the fog colour, so this is exactly what the terrain fades into.
    colour = glow_over(colour, dir);

    // Below the horizon there is no sky, only the haze the ground fades
    // into -- otherwise flying up and looking down shows a second sun.
    let above = smoothstep(-0.06, 0.02, height);

    // ---- stars ----
    //
    // **This world's stars, from its seed** (`engine::stars`): a picture of
    // the whole sphere painted once when the world is joined, read here one
    // texel a pixel. They used to be a hash of the cell a direction fell
    // in, so every world had one sky.
    //
    // The direction is turned into the sky's frame by three rows the CPU
    // works out once a frame (`stars::sky_frame`): the stars turn with the
    // sun about the pole, gain a turn a year on it, and the pole stands as
    // high as the player's latitude. Zero rows -- a tool that never heard of
    // them -- are the world's own frame.
    var to_sky = dir;
    if (dot(globals.star_x.xyz, globals.star_x.xyz) > 0.5) {
        to_sky = vec3<f32>(
            dot(globals.star_x.xyz, dir),
            dot(globals.star_y.xyz, dir),
            dot(globals.star_z.xyz, dir),
        );
    }
    // Only at night, and never below the horizon.
    let night = clamp(1.0 - daylight * 2.2, 0.0, 1.0);
    // Cloud is what a starless night actually is. The deck below is
    // drawn *over* the stars, but only where it is thick enough to
    // survive the threshold, so without this a storm night is a field
    // of stars with holes punched in it.
    let star_seen = night * above * through_cloud;
    var stars = vec3<f32>(0.0);
    // **The fetch is skipped by day**, which is a branch every pixel of the
    // frame takes the same way, and below the horizon, which is a branch
    // whole regions of the screen take together.
    if (star_seen > 0.0) {
        // **A star is a round point at its own place, not its cell.** The
        // cell used to be the star, hard-edged; toward a cube face's corner
        // the cells are squeezed and sheared, so the stars there were
        // slanted parallelograms in rows running together -- the skybox's
        // corner, drawn in stars, "прям угол скайбокса". The texel now says
        // where inside it its star is (`stars::paint`), and the star is a
        // disc of so many pixels round that exact direction, measured as an
        // angle on the sphere: the same round point at a face's middle, on
        // an edge and in a corner.
        let moonlight = clamp(globals.star_x.w, 0.0, 1.0);
        let on_face = star_face(to_sky);
        let face = i32(on_face.z);
        let g = on_face.xy * STAR_GRID;
        let cell = floor(g + 0.5);
        let texel_at = clamp(vec2<i32>(cell) + vec2<i32>(i32(STAR_GRID)), vec2<i32>(0), vec2<i32>(2 * i32(STAR_GRID)));
        let reach = star_reach(on_face.xy);
        let pixel = max(sky_pixel, 1e-6);
        var star = vec3<f32>(0.0);
        // Two stars a cell (`stars::paint`): the second only looked for
        // where there is a first, which is one pixel in eight or so.
        for (var slot = 0; slot < 2; slot = slot + 1) {
            let texel = textureLoad(star_texture, texel_at, face + 12 * slot, 0);
            let brightest = max(texel.r, max(texel.g, texel.b));
            if (brightest == 0.0) {
                break;
            }
            // The moonlight takes the faint ones first.
            if (brightest < STAR_WASH * moonlight) {
                continue;
            }
            let place = textureLoad(star_texture, texel_at, face + 6 + 12 * slot, 0);
            let star_uv = (cell + (place.rg * 2.0 - 1.0) * STAR_SPREAD) / STAR_GRID;
            let star_dir = normalize(star_face_point(face, star_uv));
            // A chord, which is the angle to well under a part in a
            // thousand at a star's few pixels.
            let apart = length(to_sky - star_dir);
            let tag = u32(round(texel.a * 255.0));
            let size = STAR_SIZE.x + STAR_SIZE.y * brightest + select(0.0, STAR_SIZE.z, tag >= 128u);
            let radius = max(min(size * pixel, reach - 0.5 * pixel), 0.0);
            let cover = clamp((radius - apart) / pixel + 0.5, 0.0, 1.0);
            // Twinkles on the world clock, so everyone sees the same sky,
            // by the star's own phase (`stars::paint`), so the nine cells
            // one star is painted into twinkle as one.
            let twinkle = select(0.75, 1.0, sin(globals.sky_params.x * 900.0 + f32(tag & 127u) * 0.47) > -0.5);
            star = star + texel.rgb * (STAR_GAIN * twinkle * cover);
        }
        // Under twilight and moonlight the band goes first and wholly: it
        // used to keep a seventh of itself under a full moon, the one sky
        // a real band is never seen in. Not fetched at all when it is gone,
        // which is a branch the whole frame takes one way.
        let moon_left = clamp(1.0 - moonlight * 3.0, 0.0, 1.0);
        let band_dark = smoothstep(BAND_NIGHT.x, BAND_NIGHT.y, night) * moon_left * moon_left;
        var band = vec3<f32>(0.0);
        if (band_dark > 0.0) {
            // Filtered, a texel's half from the face's border so the
            // sampler's wrap never reaches the far side of the face.
            let side = 2.0 * STAR_GRID + 1.0;
            let band_uv = clamp((g + STAR_GRID + 0.5) / side, vec2<f32>(0.5 / side), vec2<f32>(1.0 - 0.5 / side));
            let glow = textureSampleLevel(star_texture, cloud_sampler, band_uv, face + 6, 0.0);
            band = mix(BAND_LIGHT, BAND_WARM, glow.b) * glow.a * band_dark;
        }
        // **Through the air they cross** (`AIR_PER_AIRMASS`): a star at the
        // zenith comes through whole, one a few degrees up has crossed ten
        // times as much air, and loses its blue first. Without it the
        // stars and the band ran undimmed to the very edge of the world and
        // the horizon read as a painted backdrop pasted on the dark.
        stars = (star + band) * air_passes(dir.y) * star_seen;
    }

    // ---- the moon ----
    //
    // **Where the moon really is, lit from where the sun really is.** It used
    // to stand opposite the sun every night with its "phase" a second disc
    // swung across it on the hour. It is placed by its month now
    // (`Sky::moon_direction`, `primitive_shared::moon`): full opposite the
    // sun, new beside it, rising later every night.
    //
    // **And it is a picture now** (`engine::moon_face`): sixteen pixels
    // across, its seas on it, each pixel lit as the point of a sphere under
    // its middle -- so the terminator falls on pixel edges and a crescent
    // points at the sun that lights it. It used to be a smooth disc with a
    // smoothstep for a terminator, the one airbrushed thing in a sky of
    // square stars. The night side keeps the earthshine, which is brighter
    // the thinner the moon (the Earth is near its full then), so a crescent
    // is a whole ashen disc against the stars and hides the ones behind it.
    var to_moon = -globals.moon.xyz;
    if (dot(to_moon, to_moon) < 0.5) {
        // A tool that filled the globals itself has no moon: opposite the
        // sun, where it always was.
        to_moon = globals.sun.xyz;
    }
    // Lit from the month's angle and not the sun's own direction: see
    // `Sky::moon_light` for the sliver of dark a full moon had otherwise.
    var lit_from = globals.moon_light.xyz;
    if (dot(lit_from, lit_from) < 0.5) {
        lit_from = to_sun;
    }
    // Faint by day rather than gone: a moon in the afternoon sky is the
    // first quarter where it should be, and is how a player sees that the
    // moon keeps its own hours.
    let moon_seen = clamp(1.25 - daylight * 1.5, 0.15, 1.0) * above * through_cloud;
    let moon_cos = dot(dir, to_moon);
    if (moon_cos > 0.995) {
        let across = normalize(cross(to_moon, vec3<f32>(0.0, 1.0, 0.0)));
        let upward = cross(across, to_moon);
        let offset = (dir - to_moon * moon_cos) / MOON_RADIUS;
        let u = dot(offset, across);
        let v = dot(offset, upward);
        // The pixel of the face this fragment is in, and its middle.
        let px = clamp(floor((u + 1.0) * 8.0), 0.0, 15.0);
        let py = clamp(floor((1.0 - v) * 8.0), 0.0, 15.0);
        let cu = (px + 0.5) * 0.125 - 1.0;
        let cv = 1.0 - (py + 0.5) * 0.125;
        let r2 = cu * cu + cv * cv;
        if (r2 <= 1.0 && abs(u) < 1.0 && abs(v) < 1.0) {
            let surface = across * cu + upward * cv - to_moon * sqrt(1.0 - r2);
            let sunward = dot(surface, lit_from);
            let lit = select(select(0.0, MOON_EDGE, sunward > 0.0), 1.0, sunward > MOON_TERMINATOR);
            let tone = (MOON_ROWS[u32(py)] >> (u32(px) * 2u)) & 3u;
            let albedo = 0.43 + f32(tone) * 0.19;
            // How much of the moon is lit, 0 new to 1 full -- the month's
            // own number, from the same angle the face is lit by.
            let fullness = 0.5 - 0.5 * dot(to_moon, lit_from);
            // Only in the dark: by day the sky in front of the moon is far
            // brighter than the Earth's light on it, and a new moon next to
            // the sun drew a faint ring where nothing should be seen.
            let earthshine = (0.035 + 0.075 * (1.0 - fullness)) * night;
            let light = MOON_COLOUR * albedo * lit + EARTHSHINE_COLOUR * albedo * earthshine * (1.0 - lit);
            // The disc is in front of the stars and the band.
            stars = stars * (1.0 - moon_seen);
            colour = colour + light * moon_seen;
        }
    }
    // ---- a shooting star ----
    //
    // After the moon, because it burns in the air in front of it; into
    // `stars`, because a cloud hides it as it hides them. A branch every
    // pixel of the frame takes the same way, and nought on all but a
    // second or two of a night (`Sky::meteor`).
    if (globals.star_y.w > 0.0 && star_seen > 0.0) {
        stars = stars + meteor_light(dir, globals.star_y.w, globals.star_z.w) * star_seen;
    }
    // ---- airglow and the moon's halo ----
    //
    // Both go into `stars` and not into `colour`, for the reason the stars
    // do: the deck is drawn over `stars` and takes them out from behind
    // itself (`sky_in`), so a cloud that hides the stars hides these too,
    // and `star_seen` has already taken the day, the ground and the weather
    // out of them.
    if (star_seen > 0.0) {
        // The sky's own faint light, low down and gone under a moon, which
        // outshines it long before it outshines the stars.
        let glow_moon = clamp(1.0 - clamp(globals.star_x.w, 0.0, 1.0) * 3.0, 0.0, 1.0);
        stars = stars + airglow(dir.y) * (glow_moon * glow_moon * star_seen);

        // The halo is the sun's (`glow_over`) in the same make: powers of
        // the cosine to the moon, a tight bright core and two wider skirts
        // from squarings alone. It is the moon's *lit* share that scatters,
        // so a crescent has a fraction of a full moon's, and a moon near
        // the horizon, seen through more air, a lesser and a hazier one.
        if (moon_cos > 0.2) {
            let c = clamp(moon_cos, 0.0, 1.0);
            let c2 = c * c;
            let c4 = c2 * c2;
            let c8 = c4 * c4;
            let c16 = c8 * c8;
            let c32 = c16 * c16;
            let c64 = c32 * c32;
            let c128 = c64 * c64;
            let c256 = c128 * c128;
            let lit_share = 0.5 - 0.5 * dot(to_moon, lit_from);
            let moon_up = smoothstep(-0.12, 0.10, to_moon.y) * mix(0.55, 1.0, smoothstep(0.0, 0.6, to_moon.y));
            // Squared: the weather takes a halo from its edge inward, and
            // a storm's thin patch where the moon is has none of it.
            let weather = through_cloud * through_cloud;
            let halo = c256 * MOON_HALO.x + c64 * MOON_HALO.y + c8 * MOON_HALO.z;
            stars = stars + MOON_HALO_COLOUR * (halo * lit_share * moon_up * weather * star_seen);
        }
    }
    colour = colour + stars;

    // ---- the sun ----
    //
    // A disc with a glow around it. The glow is what sells a sunset:
    // without it the sun is a sticker, and with it the whole quarter of
    // the sky it is in warms up.
    let sun_cos = dot(dir, to_sun);
    let glow = pow(clamp(sun_cos, 0.0, 1.0), 220.0);
    // The glow keeps rather more of itself than the disc does, because
    // that is what a sun behind weather looks like: no edge to it at
    // all, and a wide bright smear where it stands.
    let glow_through = 1.0 - overcast * 0.55;
    colour = colour + vec3<f32>(1.0, 0.72, 0.42) * glow * daylight * 0.8 * above * glow_through;
    if (sun_cos > 0.9975) {
        let d = acos(clamp(sun_cos, -1.0, 1.0));
        let disc = smoothstep(0.042, 0.032, d);
        colour = colour + vec3<f32>(1.0, 0.96, 0.86) * disc * above * through_cloud;
    }

    var clear: ClearSky;
    clear.colour = colour;
    clear.stars = stars;
    clear.glow = glow;
    clear.glow_through = glow_through;
    return clear;
}

// **The sky in one direction**, ungraded, with the flat deck in it: the
// body of `fs_sky`, which is what the screen's sky draws where the volume
// is not (`engine::clouds`) and what the water's picture of the sky is made
// of everywhere.
fn sky_in(dir: vec3<f32>) -> vec3<f32> {
    let clear = clear_sky(dir);
    let overcast = clamp(globals.sky_params.w, 0.0, 1.0);
    let to_sun = -globals.sun.xyz;
    var colour = clear.colour;

    // ---- cloud ----
    //
    // A layer at a fixed height, sampled where the view ray crosses it,
    // in *world* height and world x/z (`deck_at`), which is what the
    // origin is added back for: a cloud belongs to the sky over a place,
    // and a deck that was measured from a moving origin would slide across
    // the world every time the origin caught up with the player. It drifts
    // on a clock that only counts up (the world clock wraps, and every
    // midnight the sky used to snap back), and it is a plane in the world
    // rather than a dome over the eye, so climbing a mountain brings it
    // closer and from above it you look down on to it.
    let deck = deck_at(dir, overcast);
    let toward = deck.toward;
    if (toward > 0.015) {
        let amount = deck.amount;

        // Self-shadowing: the field again, a step toward the sun. More
        // cloud that way means this part is in the shade of it.
        //
        // Skipped where there is no cloud to shade, which is most of the
        // sky most of the time: the second fetch is a fetch for a colour
        // that is about to be multiplied by an `amount` of zero. The branch
        // is on a value the whole neighbourhood agrees about almost
        // everywhere -- clouds are large -- so it costs nothing where it
        // does not save anything.
        //
        // **Continuous, not three tones.** It was rounded to thirds, which
        // across a smooth field is three contour lines through every cloud
        // -- the patchwork inside the stair-stepped outline.
        var shadow = 0.0;
        if (amount > 0.001) {
            let sun_step = normalize(vec2<f32>(to_sun.x, to_sun.z) + vec2<f32>(1e-4, 0.0)) * CLOUD_SHADE_STEP;
            let toward_sun = cloud_field(deck.sample_at + sun_step).r;
            shadow = clamp((toward_sun - deck.density) * 2.6, 0.0, 1.0);
        }
        let tones = cloud_tones(overcast);
        // **Seen from under it, a cloud is darkest where it is thickest**:
        // the grey belly is the depth of cloud the light has had to cross,
        // and the bright edge is where there is little of it. From above,
        // the thick part is the lit top, and only the shadow counts.
        let belly = deck.thick * deck.from_below;
        // Flatter under weather: the self-shadow is a sun that is no
        // longer getting through.
        let relief = clamp(shadow * 0.6 + belly * 0.7, 0.0, 1.0) * mix(0.85, 0.45, overcast);
        var cloud = mix(tones.sunlit, tones.shaded, relief);
        // The bright rim where the sun stands behind the deck: the thin
        // edge of a cloud lets the light through and scatters it on toward
        // the eye. Fades with the weather along with the glow it comes
        // from -- a storm has no sunlit edges.
        cloud = cloud + vec3<f32>(0.35, 0.16, 0.06) * clear.glow * (1.0 - shadow) * (1.0 - deck.thick) * clear.glow_through;
        cloud = cloud_in_air(cloud, dir, deck.travel, 0.9);

        // The geometric fade: near the horizon the layer is edge-on and a
        // long way off, so it thins out instead of ending in a line. (The
        // other fade, the air's, is in `cloud_in_air`.)
        let edge_on = smoothstep(0.015, 0.30, toward);
        // The stars are taken out from behind the deck first. The 0.96 lets
        // a twenty-fifth of the sky through even a thick cloud, which was
        // nothing while a night cloud was five times the sky -- and once it
        // is lit by the night it hangs in (`cloud_in_air`), a twenty-fifth
        // of a star is a speck on a cloud as dark as the sky: every thick
        // bank was dotted with the stars behind it.
        let stars = clear.stars;
        colour = mix(colour - stars * (amount * edge_on), cloud, amount * edge_on * 0.96);
    }

    // Under water the sky is not the sky: it is the surface seen from
    // below, and the terrain shader already tints everything toward the
    // water colour. Matching it here keeps the two from disagreeing at
    // the waterline -- and it is the fog colour *exactly*, because that is
    // what the terrain finishes on at the fog's end. At 55% of it, which is
    // what this was, everything past eighteen blocks was brighter than the
    // sky behind it and a swimmer saw the far bed and the lid in bands.
    // `fog::UNDERWATER` holds the old 55% now.
    if (globals.extra.z > 0.5) {
        colour = globals.fog_color.rgb;
    }
    return colour;
}

// ---- the volume's two entry points ----
//
// The march draws the volume into its small picture, before the frame
// (`engine::clouds::CloudVolume::march`), the sky's own vertex stage
// covering it. The sky then draws the clear sky and lays the picture over
// it, stretched back up by the sampler -- the one place the small picture
// is read.

@fragment
fn fs_cloud_march(in: SkyOut) -> @location(0) vec4<f32> {
    // Gathered, the ray is not the texel's centre but one of the full-size
    // pixels under it, a different one each frame (`clouds::ray_offset`):
    // the far point is affine across the screen, so its step to the next
    // small pixel is the same everywhere and the ray's own point is the
    // centre's plus a fraction of that step.
    let off = cloud_frame.offset.xy;
    let far = in.far_point + dpdx(in.far_point) * off.x + dpdy(in.far_point) * off.y;
    let dir = normalize(far.xyz / far.w - globals.camera_pos.xyz);
    // **The offset along the ray is the full-size pixel's, gathered**: the
    // four pixels of a two-by-two block then hold four depths a quarter of a
    // step apart, as the tent the sky reads them through wants
    // (`ray_jitter`) -- and a still picture becomes exactly the full-size
    // march, which is what it is tested against. Stretched, it is the small
    // pixel's, as it was.
    var pixel = in.clip_position.xy;
    if (cloud_frame.offset.w > 0.5) {
        pixel = (in.clip_position.xy + off) * cloud_frame.sizes.zw / cloud_frame.sizes.xy;
    }
    return cloud_march(dir, pixel);
}

// How far past what the small picture holds round a pixel the history may
// stand before it is pulled back: a share of the spread, and a floor. Not
// none, because the full-size pixel was marched at another point and depth
// than any of the nine small texels this frame, and a converged picture
// clamped hard to them flickers once a cycle where it pokes out. Not much,
// because the slack is what a ghost is made of: a cloud gone from round a
// pixel leaves at most two hundredths of it, which no eye finds.
const CLOUD_HISTORY_SLACK: f32 = 0.15;
const CLOUD_HISTORY_FLOOR: f32 = 0.02;

// The small picture through the tent `fs_sky_volume` reads it with: what a
// pixel no frame has marched yet is given.
fn cloud_stretched(uv: vec2<f32>) -> vec4<f32> {
    let half_texel = 0.5 / vec2<f32>(textureDimensions(cloud_picture));
    return 0.25 * (textureSampleLevel(cloud_picture, cloud_picture_sampler, uv + half_texel, 0.0)
        + textureSampleLevel(cloud_picture, cloud_picture_sampler, uv - half_texel, 0.0)
        + textureSampleLevel(cloud_picture, cloud_picture_sampler, uv + vec2<f32>(half_texel.x, -half_texel.y), 0.0)
        + textureSampleLevel(cloud_picture, cloud_picture_sampler, uv - vec2<f32>(half_texel.x, -half_texel.y), 0.0));
}

// **The gather** (`engine::clouds::History`): the frame's size, one pixel a
// pixel, into the picture the sky reads.
//
// * The pixel this frame's ray was marched for takes the ray, whole. Not a
//   blend toward it: sixteen frames still and every pixel has had its own
//   ray, and the picture is the full-size march, not an average that still
//   remembers the stretch it started from.
// * Every other pixel takes the last picture, read where its direction
//   stood a frame ago -- a direction, not a point (w = 0), because a cloud
//   two hundred blocks up does not move on the screen as a player walks
//   under it, and the matrix's translation would only add the render
//   origin's jumps.
// * **That history is held inside the nine small texels round the pixel**,
//   a little slack aside. Where the sky behind a cloud has been uncovered --
//   the wind took it on, the camera turned, the weather cleared -- the small
//   picture says "clear" all round, and the old cloud is clamped to a
//   wisp of two hundredths: the ghost a gathered picture is otherwise
//   made of. A cloud that has newly come is let in the same way, from
//   underneath.
// * Where the direction was off the last frame's screen, or there is no
//   last frame, the small picture stretched, as the sky drew it before.
@fragment
fn fs_cloud_resolve(in: SkyOut) -> @location(0) vec4<f32> {
    let small = cloud_frame.sizes.xy;
    let last = vec2<i32>(small) - vec2<i32>(1);
    let cell = clamp(vec2<i32>(floor(in.screen_uv * small)), vec2<i32>(0), last);
    let fresh = textureLoad(cloud_picture, cell, 0);
    let ray_at = (vec2<f32>(cell) + 0.5 + cloud_frame.offset.xy) * cloud_frame.sizes.zw / small;
    if (all(abs(ray_at - in.clip_position.xy) < vec2<f32>(0.5))) {
        return fresh;
    }
    let dir = normalize(in.far_point.xyz / in.far_point.w - globals.camera_pos.xyz);
    let then = cloud_frame.last_view_proj * vec4<f32>(dir, 0.0);
    let ndc = then.xy / max(then.w, 1e-6);
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    let seen = then.w > 1e-6 && all(uv >= vec2<f32>(0.0)) && all(uv <= vec2<f32>(1.0));
    if (cloud_frame.offset.z < 0.5 || !seen) {
        return cloud_stretched(in.screen_uv);
    }
    var lo = fresh;
    var hi = fresh;
    for (var dy = -1; dy <= 1; dy = dy + 1) {
        for (var dx = -1; dx <= 1; dx = dx + 1) {
            let v = textureLoad(cloud_picture, clamp(cell + vec2<i32>(dx, dy), vec2<i32>(0), last), 0);
            lo = min(lo, v);
            hi = max(hi, v);
        }
    }
    let slack = (hi - lo) * CLOUD_HISTORY_SLACK + vec4<f32>(CLOUD_HISTORY_FLOOR);
    let past = textureSampleLevel(cloud_history, cloud_picture_sampler, uv, 0.0);
    return clamp(past, max(lo - slack, vec4<f32>(0.0)), hi + slack);
}

// How much the cloud's edge is steepened against the blur around it.
// **0.3, down from 0.6**, once the march itself drew a hard edge
// (`CLOUD_FILL`) and Высоко marched finer: steepening an edge that is
// already steep pushed it to a step a small texel long, a saw along the
// rim, and there is less blur round it to win back.
const CLOUD_EDGE_SHARPEN: f32 = 0.3;

// **The edge of a cloud, steepened back** after the stretch from a quarter
// of the frame and the tent blurred it over a dozen screen pixels: how much
// sky the cloud hides is pushed away from the average of a wider ring
// (three small texels out), an unsharp mask on the coverage alone. The
// cloud's own colour (light over coverage) is kept, so a rim is neither
// brighter nor darker than the cloud it belongs to, only harder.
//
// What was weighed, on a GTX 1050 Ti at 1920x1080 (`what_the_clouds_cost`,
// the horizon, thirty degrees up and overhead):
//
// * **this**: four more fetches a sky pixel, 0.08-0.16 ms on the sky
//   pass, the march unchanged (0.23 / 0.50 / 0.55 ms);
// * **marching at a half**: crisp as the frame, and the march 1.00 /
//   1.56 / 1.92 ms -- three times the volume's whole budget;
// * **at a third**: 0.36 / 0.79 / 0.72 ms, the edge a third less soft;
// * **a sharper stretch** (one bilinear tap, or Catmull-Rom): as hard as
//   this, and it shows the march's jitter as the 4x4 pattern it is -- the
//   jitter needs the tent (`ray_jitter`), so the edge is sharpened after it;
// * **a temporal pass** (a different jitter each frame, the last frames'
//   picture turned with the camera and blended in): the right answer, and
//   a history texture, a reprojection and a rule for when to throw the
//   history away. Not built at first, for want of a still picture to show
//   it in; built since (`fs_cloud_resolve`, `clouds::History`), when the
//   owner called the noon clouds blurred and low-quality at Высоко. Where
//   it runs, this reads the gathered picture at the frame's size, and the
//   ring is a pixel and a half -- a hair of crispness, not a dozen pixels
//   of it.
//
// 1.2 was tried as well: a white lip round every fair-weather cloud,
// where the coverage overshoots the ring and the cloud's white with it.
fn cloud_edge_sharpened(cloud: vec4<f32>, uv: vec2<f32>, half_texel: vec2<f32>) -> vec4<f32> {
    let ring = 3.0 * half_texel;
    let wide = 0.25 * (textureSampleLevel(cloud_picture, cloud_picture_sampler, uv + ring, 0.0).a
        + textureSampleLevel(cloud_picture, cloud_picture_sampler, uv - ring, 0.0).a
        + textureSampleLevel(cloud_picture, cloud_picture_sampler, uv + vec2<f32>(ring.x, -ring.y), 0.0).a
        + textureSampleLevel(cloud_picture, cloud_picture_sampler, uv - vec2<f32>(ring.x, -ring.y), 0.0).a);
    // The 0.96 the march caps a bank at (`cloud_march`), kept.
    let steep = clamp(cloud.a + CLOUD_EDGE_SHARPEN * (cloud.a - wide), 0.0, 0.96);
    // No more than twice the coverage: a wisp of a few hundredths beside a
    // bank would otherwise be scaled into a solid fleck.
    let keep = select(0.0, min(steep / max(cloud.a, 1e-4), 2.0), cloud.a > 0.004);
    return cloud * keep;
}

// **The rim of a cloud, marched again at the frame's own size**, at Высоко
// (`fs_sky_volume`). The owner, twice: «края облаков размыты», «облака на
// краях размыты и в низком качестве» -- and the water mirrors the frame's
// sky now (`water_frame_sky`), so every lake showed the same soft rims.
//
// **The mechanism.** The march is a third of the frame each way and the
// sky reads it through a tent two small texels wide (it has to: the tent
// is what averages the march's 2x2 jitter, `ray_jitter`). A rim that is a
// pixel thin in the volume reaches the screen as a ramp of coverage about
// four small texels across -- a dozen pixels at Высоко, sixteen at the
// quarter -- and `cloud_edge_sharpened` steepens the ramp but cannot put
// back the rim's own shape: every edge was a smooth wave a texel coarse.
//
// **The fix.** Where the four taps of the tent disagree about the coverage
// -- the rim, and nowhere else -- the pixel marches its own ray at the
// frame's size and takes *its* coverage, with the colour the small picture
// has there (`cloud_coverage_from`: the same steps, refinement, fill and
// cap as the march, without the light). The rest of the sky is the stretch
// it was. Priced on the GTX 1050 Ti at 1920x1080 (`what_the_clouds_cost`,
// the horizon / thirty degrees up / overhead, 2026-11-06, two other builds
// on the machine; see the CHANGELOG for the numbers of the final run):
// the sky pass 0.45 / 0.58 / 0.07 ms more, the march unchanged.
//
// What was weighed:
//
// * **the full march per rim pixel, lit** (one ray at the pixel's own
//   jitter): sharp, and the 2x2 jitter the tent used to average showed as
//   a stipple of sky and cloud along every rim; 0.9-1.3 ms;
// * **two lit rays a pixel, jitters half a step apart**: half the stipple,
//   2.1-2.7 ms;
// * **one lit ray at the middle of its step**: no stipple, the rims as
//   sharp as the full-size march, 0.9-1.2 ms -- the light is three taps
//   toward the sun every step inside a cloud, and a rim is inside one.
//   This, without the light, is what was kept: the colour of a rim is the
//   cloud's, which the small picture holds well; only its outline was lost;
// * **a wider band** (from a spread of 0.15 rather than 0.25): the wisps a
//   little sharper too, 0.53 / 0.69 / 0.11 ms, and a comb of one-pixel
//   streaks wherever a wisp is thinner than a step, which the fixed middle
//   of the step cannot dither away;
// * **a march at a half for Высоко**: 0.7-1.5 ms more for the march, and
//   the edge still a ramp eight pixels across -- softer than this and
//   dearer;
// * **the gather over sixteen frames** (`clouds::History`,
//   `PRIMITIVE_OPT_CLOUD_TEMPORAL`): off for its own reasons, which still
//   hold -- a 0.69-0.89 ms pass, a ghost a frame long where the sky
//   clears, a picture sharp only while the camera is still, and the
//   quarter's texels only;
// * **at Средне (the quarter)**: the same rim costs 0.47-0.54 ms there,
//   which is the step that promises the game's old price; it keeps the
//   stretch. A phone draws the deck and never reaches this.
//
// The band: the spread of the tent's four coverages, from a quarter to a
// half of the sky hidden -- the outline, not the wisps inside it (see the
// wider band above).
const CLOUD_RIM_STEP: u32 = 2u;
const CLOUD_RIM_FROM: f32 = 0.25;
const CLOUD_RIM_TO: f32 = 0.5;

@fragment
fn fs_sky_volume(in: SkyOut) -> @location(0) vec4<f32> {
    let dir = normalize(in.far_point.xyz / in.far_point.w - globals.camera_pos.xyz);
    sky_pixel = pixel_of(dir);
    let clear = clear_sky(dir);
    // Four bilinear taps half a small texel apart: a tent two texels wide.
    // One tap stretched the march's per-pixel jitter into a checker of
    // squares four screen pixels across; the tent averages the four rays
    // under it, which is the jitter doing its job (`ray_jitter`).
    let picture = vec2<f32>(textureDimensions(cloud_picture));
    let half_texel = 0.5 / picture;
    let a = textureSampleLevel(cloud_picture, cloud_picture_sampler, in.screen_uv + half_texel, 0.0);
    let b = textureSampleLevel(cloud_picture, cloud_picture_sampler, in.screen_uv - half_texel, 0.0);
    let c = textureSampleLevel(cloud_picture, cloud_picture_sampler, in.screen_uv + vec2<f32>(half_texel.x, -half_texel.y), 0.0);
    let d = textureSampleLevel(cloud_picture, cloud_picture_sampler, in.screen_uv - vec2<f32>(half_texel.x, -half_texel.y), 0.0);
    let cloud = 0.25 * (a + b + c + d);
    var sharp = cloud_edge_sharpened(cloud, in.screen_uv, half_texel);
    // Small texels a screen pixel: under one wherever the march is smaller
    // than the frame, and not where `PRIMITIVE_OPT_CLOUD_SCALE=1` marched
    // it whole already. Taken here, in uniform control flow.
    let shrink = abs(dpdx(in.screen_uv.x)) * picture.x;
    if (LIGHTING >= CLOUD_RIM_STEP && shrink < 0.75) {
        let spread = max(max(a.a, b.a), max(c.a, d.a)) - min(min(a.a, b.a), min(c.a, d.a));
        let rim = smoothstep(CLOUD_RIM_FROM, CLOUD_RIM_TO, spread);
        if (rim > 0.0) {
            // The colour is the tent's, coverage-weighted; where it holds
            // almost nothing, the thickest tap's, so a rim the stretch had
            // smeared to a few hundredths is not divided by nothing.
            let thickest = select(select(d, c, c.a > d.a), select(b, a, a.a > b.a), max(a.a, b.a) > max(c.a, d.a));
            let tone = select(thickest.rgb / max(thickest.a, 1e-4), cloud.rgb / cloud.a, cloud.a > 0.02);
            // **The middle of the step, not the pixel's jitter**: one ray
            // with the jitter is a stipple the tent is no longer there to
            // average (see `CLOUD_RIM_STEP`).
            sharp = mix(sharp, vec4<f32>(tone, 1.0) * cloud_coverage_from(dir, 0.5), rim);
        }
    }
    // Premultiplied: what the cloud hides of the sky, its stars first, and
    // its own light on top.
    var colour = (clear.colour - clear.stars * sharp.a) * (1.0 - sharp.a) + sharp.rgb;
    // Under water, the lid: see the same line in `sky_in`.
    if (globals.extra.z > 0.5) {
        colour = globals.fog_color.rgb;
    }
    return vec4<f32>(grade(colour), 1.0);
}

// ---- the sun in the eye: glare and flare ----
//
// Not the sky: drawn after the world and over all of it, as light in the
// eye rather than in the air (`engine::sun_fx`). In this file for the one
// function only the sky has -- `deck_at` -- so the ghosts go out behind
// exactly the cloud the player sees in front of the sun. `fs_sky` reads
// none of this, so a pipeline built for the sky alone never binds group 2.

// The block `engine::sun_fx::SunUniform` writes. `sun_rays.wgsl` declares
// the same, and `the_two_shaders_read_the_same_sun_block` compares them.
struct SunFx {
    // xy: the light on the screen in clip space; z: width over height;
    // w: the frame's height in pixels
    screen: vec4<f32>,
    // rgb: the glare's colour times its strength; w: the ghosts' strength
    glare: vec4<f32>,
    // xyz: toward the light; w: its disc's radius in radians
    toward: vec4<f32>,
    // x: the glare's reach in screen heights; yzw: the shafts' colour
    // times their strength
    shape: vec4<f32>,
};

@group(2) @binding(0)
var<uniform> sun_fx: SunFx;

// `engine::sun_fx::GHOSTS`.
const SUN_GHOSTS: u32 = 6u;

// Each ghost: where it sits on the line from the sun through the middle of
// the screen (0 the sun, 1 the middle, 2 as far again past it), how big it
// is in screen heights, and how bright. Small and bright near the sun, one
// large pale one far across -- the order a real lens throws them in, and
// the thing that makes a row of circles read as a flare rather than as
// decoration.
var<private> GHOST_PLACE: array<f32, 6> = array<f32, 6>(0.38, 0.66, 1.10, 1.34, 1.62, 2.05);
var<private> GHOST_SIZE: array<f32, 6> = array<f32, 6>(0.026, 0.055, 0.034, 0.095, 0.045, 0.150);
// **In linear light, added**: 0.05 over a lake in the shade of evening is
// already a ghost the eye finds. The first numbers were three times these,
// and the largest ghost came out a pale hexagon a seventh of the frame wide
// standing on the water -- a sticker, which is the one thing a flare must
// not read as.
var<private> GHOST_GAIN: array<f32, 6> = array<f32, 6>(0.055, 0.032, 0.045, 0.020, 0.036, 0.016);
// The colours a coated lens throws: amber, a green-teal and a pale violet --
// never a saturated colour the scene does not already have.
var<private> GHOST_TINT: array<vec3<f32>, 3> = array<vec3<f32>, 3>(
    vec3<f32>(1.00, 0.72, 0.40),
    vec3<f32>(0.50, 0.90, 0.78),
    vec3<f32>(0.78, 0.62, 1.00),
);
var<private> SUN_QUAD: array<vec2<f32>, 6> = array<vec2<f32>, 6>(
    vec2<f32>(-1.0, -1.0),
    vec2<f32>(1.0, -1.0),
    vec2<f32>(1.0, 1.0),
    vec2<f32>(-1.0, -1.0),
    vec2<f32>(1.0, 1.0),
    vec2<f32>(-1.0, 1.0),
);

// How many screen pixels one square of a ghost is. The clouds, the stars
// and the moon are all drawn on a grid of squares; a smooth vector circle
// sliding over them would be the one thing in the frame not drawn in the
// game's own hand. **A size in pixels, not a count across**: seven squares
// across every ghost made the large one a crude blob of seven-pixel-wide
// steps and the small one a smooth disc.
const GHOST_PIXEL: f32 = 4.0;

struct SunFxOut {
    @builtin(position) clip_position: vec4<f32>,
    // -1..1 across the quad.
    @location(0) local: vec2<f32>,
    @location(1) colour: vec3<f32>,
    // 0 the glare, 1 a hexagonal ghost, 2 a round one.
    @location(2) @interpolate(flat) kind: u32,
    // How many squares from the middle of a ghost to its rim.
    @location(3) @interpolate(flat) cells: f32,
};

// How much cloud stands in direction `dir`, 0..1: the cloud the player
// sees. Where the volume is drawn that is the volume, marched again along
// this one ray (`volume_cover`, through the same `cloud_density`); where
// the deck is, the deck's own amount, thinned edge-on as `fs_sky` thins
// it. Asked of the wrong one, the flare shone through the edge of every
// tower the deck does not have.
fn cloud_cover(dir: vec3<f32>) -> f32 {
    if (CLOUD_VOLUME == 1u) {
        return volume_cover(dir);
    }
    let deck = deck_at(dir, clamp(globals.sky_params.w, 0.0, 1.0));
    return deck.amount * smoothstep(0.015, 0.30, deck.toward) * 0.96;
}

// One quad an instance: the glare at the sun, then the ghosts along the
// line through the middle of the screen.
//
// **The cloud is asked here, per corner, and not per pixel**: five points
// over the disc, the same answer at every corner of every quad. Per pixel
// it would be ten fetches on every fragment of a glare a third of the
// screen wide; per corner it is a few hundred a frame.
@vertex
fn vs_sun_fx(@builtin(vertex_index) index: u32, @builtin(instance_index) instance: u32) -> SunFxOut {
    var out: SunFxOut;
    let toward = normalize(sun_fx.toward.xyz);
    let side = normalize(cross(toward, vec3<f32>(0.0, 1.0, 0.0)) + vec3<f32>(1e-5, 0.0, 0.0));
    let up = cross(side, toward);
    let rim = sun_fx.toward.w * 0.8;
    let covered = (cloud_cover(toward)
        + cloud_cover(toward + side * rim)
        + cloud_cover(toward - side * rim)
        + cloud_cover(toward + up * rim)
        + cloud_cover(toward - up * rim)) * 0.2;
    let sun = sun_fx.screen.xy;
    let aspect = sun_fx.screen.z;
    let corner = SUN_QUAD[index % 6u];
    var centre = sun;
    // A screen height is two units of clip space.
    var size = sun_fx.shape.x * 2.0;
    // The glare keeps a quarter of itself behind cloud, as the sky's own
    // glow does (`glow_through`): a sun behind a thin deck is still a
    // bright patch, only not a disc.
    var colour = sun_fx.glare.rgb * (1.0 - covered * 0.75);
    var kind = 0u;
    if (instance > 0u) {
        let ghost = min(instance - 1u, SUN_GHOSTS - 1u);
        centre = sun * (1.0 - GHOST_PLACE[ghost]);
        size = GHOST_SIZE[ghost] * 2.0;
        // ...and the ghosts none: they are pictures of the disc itself.
        let clear = 1.0 - covered;
        colour = GHOST_TINT[ghost % 3u] * (GHOST_GAIN[ghost] * sun_fx.glare.w * clear * clear);
        kind = 1u + (ghost & 1u);
    }
    out.cells = max(size * 0.5 * sun_fx.screen.w / GHOST_PIXEL, 3.0);
    out.clip_position = vec4<f32>(centre + corner * vec2<f32>(size / aspect, size), 0.0, 1.0);
    out.local = corner;
    out.colour = colour;
    out.kind = kind;
    return out;
}

@fragment
fn fs_sun_fx(in: SunFxOut) -> @location(0) vec4<f32> {
    if (in.kind == 0u) {
        // A tight core over the disc and a wide skirt, the two lobes the
        // sky's own halo has (`glow_over`), taken to nothing at the rim of
        // the quad so no edge of it is ever seen.
        let r2 = dot(in.local, in.local);
        let r = sqrt(r2);
        //
        // **Mostly core**: it is added in linear light, where a tenth is
        // already a strong veil over a dark ridge. The first shape was
        // four tenths skirt, and a sunset came out a white blot a third
        // of the frame wide; now the skirt is an eighth and falls as a
        // cube, so the bloom eats a few pixels into the leaves against the
        // disc and is a faint warmth a quarter of the screen out.
        let core = 0.8 / (1.0 + 400.0 * r2);
        let skirt = max(1.0 - r, 0.0);
        let shape = (core + skirt * skirt * skirt * 0.12) * max(1.0 - r2, 0.0);
        return vec4<f32>(in.colour * shape, 0.0);
    }
    // On the ghost's own grid of squares, so it slides over the frame as a
    // picture and does not crawl.
    let cell = (floor(in.local * in.cells) + 0.5) / in.cells;
    let a = abs(cell);
    var d = length(cell);
    if (in.kind == 1u) {
        // Six sides, flat at the top and bottom: the aperture of a lens
        // with six blades.
        d = max(a.y, a.x * 0.8660254 + a.y * 0.5);
    }
    // A faint body and a brighter rim: a ghost is a reflection of the
    // aperture's edge more than of its middle.
    let body = select(0.0, 0.45 + 0.55 * smoothstep(0.5, 0.9, d), d <= 1.0);
    return vec4<f32>(in.colour * body, 0.0);
}
