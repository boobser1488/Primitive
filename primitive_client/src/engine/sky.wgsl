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
// The world's stars and its milky band, painted from its seed: six layers,
// a cube face each, one texel a star cell (`engine::stars`). Read with
// `textureLoad`, so no sampler: a star is one texel and nothing between.
@group(1) @binding(2)
var star_texture: texture_2d_array<f32>;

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
};

// One triangle rather than two, so there is no diagonal seam down the
// middle where the two halves meet and no fragment is shaded twice.
@vertex
fn vs_sky(@builtin(vertex_index) index: u32) -> SkyOut {
    var out: SkyOut;
    let x = f32((index << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(index & 2u) * 2.0 - 1.0;
    out.far_point = globals.inv_view_proj * vec4<f32>(x, y, 1.0, 1.0);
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

/// How wide one cloud pixel is, in the units the cloud layer is sampled
/// in (the layer scales world metres by 0.0022, so this is about twelve
/// blocks square). Big enough to read as a deliberate pixel from the
/// ground, small enough that a cloud is still made of several.
const CLOUD_PIXEL: f32 = 0.026;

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

/// How many squares across one face of the sky is.
///
/// **What this is worth in pixels, worked out rather than asserted.**
/// One face runs -1..1 in the projected coordinate, so it holds `2 *
/// STAR_GRID` cells; at the middle of a face a cell is `1 / STAR_GRID`
/// radians across, and toward its corner the same cell is squeezed to
/// about 0.47 of that, because a cube face is not equal-angle. A screen
/// `h` pixels tall at field of view `f` puts `(h / 2) / tan(f / 2)`
/// pixels in a radian. At 150, 1080 and 70 degrees that is a star of
/// 5.1 screen pixels in the middle of a face and 2.4 at its corner.
///
/// This comment used to claim a dozen-odd pixels, which was never true
/// of any size anybody plays at -- and the number matters, because the
/// whole reason the stars were rebuilt on cube faces was that a star
/// narrower than a pixel crawls between them when the camera turns. Two
/// pixels is the floor; `every_star_is_wide_enough_to_hold_still` in
/// `engine::renderer` does the arithmetic above and fails if a change
/// here takes a star under it.
///
/// It is a floor and not a comfortable margin. At 720p and a 95 degree
/// field of view the corner cell is 1.6 pixels and stars do crawl;
/// curing that means about 62 here, which is 2.4 times the star and a
/// fifth as many of them -- a different night sky, not a bug fix, so it
/// is written down rather than done.
const STAR_GRID: f32 = 150.0;

/// Which square of the sky a direction falls in.
///
/// **Half a cell off the plain floor**, so that the middle of a face is the
/// middle of a cell: the pole is the middle of the -z face, and a pole star
/// on the corner of four cells would be a square swinging round its corner
/// all night instead of turning in place. `engine::stars::cell_of` is this
/// function again, and paints the picture by it.
///
/// **A cube face, not a lattice.** The stars used to be indexed by
/// `floor(dir * 90)`, which cuts direction space into cubes and then
/// asks where the unit sphere crosses them -- and the sphere clips some
/// of those cubes almost tangentially, so the cells it makes are wildly
/// unequal and some of them are slivers. A sliver is a star narrower
/// than a pixel, and a star narrower than a pixel crawls between them
/// whenever the camera turns.
///
/// Projecting onto the dominant axis first is the standard fix: every
/// cell is a square on one of six faces, they are all about the same
/// size on screen, and none of them is a sliver.
///
/// Returns the cell's two coordinates and which face it is on, which
/// together are what the hash is taken of.
fn star_cell(dir: vec3<f32>, grid: f32) -> vec3<f32> {
    let a = abs(dir);
    if (a.x >= a.y && a.x >= a.z) {
        let uv = dir.yz / max(a.x, 1e-6);
        return vec3<f32>(floor(uv * grid + 0.5), select(1.0, 0.0, dir.x > 0.0));
    }
    if (a.y >= a.z) {
        let uv = dir.xz / max(a.y, 1e-6);
        return vec3<f32>(floor(uv * grid + 0.5), select(3.0, 2.0, dir.y > 0.0));
    }
    let uv = dir.xy / max(a.z, 1e-6);
    return vec3<f32>(floor(uv * grid + 0.5), select(5.0, 4.0, dir.z > 0.0));
}

// How much moonlight it takes to put a star out, as a brightness: under a
// full moon high in the sky only stars brighter than this are left, which
// is the field's two brightest steps and every figure. The real full moon
// takes the sky from thousands of stars to a few hundred, and a full-moon
// night that looked like a moonless one would make the moon a lamp and not
// a sky.
const STAR_WASH: f32 = 0.40;

// The milky band at its brightest, in linear light added to the sky, and a
// little blue of white. Faint by intent: on a moonless night it is a pale
// road across the sky, next to which the dark sky is darker; under a full
// moon it is gone (`star_x.w` takes it out), as the real one is.
//
// 0.030 was the first number, and in the first pictures the band was ten
// levels of 255 over the sky beside it: there if pointed at, and not
// something anyone would look up and see.
const BAND_LIGHT: vec3<f32> = vec3<f32>(0.042, 0.047, 0.062);

// The moon's angular radius, in radians. Six times the real moon's, which
// is the size a moon has to be on a screen to be a face rather than a dot.
const MOON_RADIUS: f32 = 0.055;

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

// ---- where a view ray meets the cloud deck ----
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
    smooth_at: vec2<f32>,
    sample_at: vec2<f32>,
    density: f32,
    // How much cloud there is, 0..1, before the layer thins edge-on.
    amount: f32,
};

fn deck_at(dir: vec3<f32>, overcast: f32) -> Deck {
    var deck: Deck;
    let eye = globals.camera_pos.xyz + globals.render_origin.xyz;
    let layer_height = 190.0;
    let below = eye.y < layer_height;
    // Toward the layer: up if it is over us, down if we have climbed
    // above it. Rays going the other way never reach it at all.
    let toward = select(-dir.y, dir.y, below);
    deck.toward = toward;
    if (toward > 0.015) {
        let travel = abs(layer_height - eye.y) / max(toward, 1e-4);
        let at = (eye.xz + dir.xz * travel) * 0.0022;
        // **Carried by the wind, not by the clock** (`Sky::blow_the_clouds`):
        // it was `seconds` times one fixed slant, so a storm deck crawled
        // toward the same corner as a fair one whatever the rain below it
        // was slanting in. The CPU integrates the world's wind into this, so
        // a gale runs the deck across the sky and a calm nearly stops it.
        // The warp takes three times the drift, so the shapes deform as they
        // move rather than sliding past as a rigid sheet.
        let drift = vec2<f32>(globals.glow_dir.y, globals.glow_dir.w);

        // The warp is **one octave**, not a stack of them.
        //
        // Its whole job is to bend the outline of a cloud so the edge
        // curls instead of running smooth, and an octave at a sixteenth
        // of the amplitude cannot be seen through a threshold at all --
        // it moves the sample by less than the cut is wide. This is the
        // sky pass, which runs for every pixel the terrain did not
        // cover, so it is the one shader in the game where six noise
        // samples are worth counting: dropping them measured as a third
        // off the cost of the pass.
        let warp = cloud_field(at * 2.1 + drift * 3.0 + 11.7).gb;
        let smooth_at = at + drift + (warp - 0.5) * 0.55;

        // ---- the cloud is drawn on a grid ----
        //
        // Everything else in this world is made of cubes a metre across,
        // and the sky was the one surface with no scale to it at all: a
        // soft airbrushed smear over a world of hard edges, which is the
        // one thing that reads as *not belonging to the game* rather
        // than as weather.
        //
        // So the field is sampled on a grid and held constant across
        // each cell. The cell is a fixed size in the same units the
        // layer is sampled in, which makes it a fixed size in *metres*
        // -- roughly a dozen blocks square, the size that reads as a
        // deliberate pixel from the ground rather than as noise.
        //
        // The drift is applied before the snap, not after, so the whole
        // grid slides across the sky a cell at a time instead of the
        // clouds sliding through a stationary grid: the pattern moves,
        // its pixels stay square.
        let sample_at = (floor(smooth_at / CLOUD_PIXEL) + 0.5) * CLOUD_PIXEL;
        let density = cloud_field(sample_at).r;

        // `cloudiness` decides where the cut is: at 0 nothing survives
        // the threshold, at 1 most of it does.
        //
        // The cut is nearly hard now. It was a wide fade, which is what
        // a smooth field wants -- but across a grid the fade only ever
        // lands *within* one cell, so all it does is make some pixels
        // half-transparent. Sharp edges are the whole point of drawing
        // this on a grid.
        //
        // Weather is the *other* half of where it lands. A player's
        // cloud setting says what a fair sky looks like; the front says
        // how far it has been overrun. So the two are combined rather
        // than one winning: rain takes a sparse sky to nearly solid, and
        // a player who turned clouds down still gets weather, because a
        // downpour out of an empty sky is worse than either setting.
        let cover = mix(globals.sky_params.y, 0.94, overcast);
        let floor_edge = 0.60 - cover * 0.40;
        let amount = smoothstep(floor_edge, floor_edge + 0.03, density);
        deck.travel = travel;
        deck.smooth_at = smooth_at;
        deck.sample_at = sample_at;
        deck.density = density;
        deck.amount = amount;
    }
    return deck;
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
// Rejected: the screen's own sky (`sky target`). It holds only what the
// camera looks at, and a lake looked down into mirrors the sky behind and
// above the camera, which no pixel of the frame has drawn.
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
    return vec4<f32>(sky_in(dir), 1.0);
}

// **The sky in one direction**, ungraded: the body of `fs_sky`, which is
// what both the screen's sky and the water's picture of it are made of.
fn sky_in(dir: vec3<f32>) -> vec3<f32> {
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
        // **The cell is the star.** It used to be a soft point a fraction
        // of a cell wide, which at any resolution is smaller than a pixel
        // -- and a sub-pixel point is the one thing on a screen that cannot
        // hold still. A star fills its square outright, hard-edged: it
        // either covers a pixel or it does not.
        let cell = star_cell(to_sky, STAR_GRID);
        let texel = textureLoad(star_texture, vec2<i32>(cell.xy) + vec2<i32>(i32(STAR_GRID)), i32(cell.z), 0);
        let moonlight = clamp(globals.star_x.w, 0.0, 1.0);
        let brightest = max(texel.r, max(texel.g, texel.b));
        // Twinkles on the world clock, so everyone sees the same sky: two
        // steps rather than a smooth fade, because a smooth fade on a
        // hard-edged square is the one place the pixel would show as an
        // accident.
        let twinkle = select(0.75, 1.0, sin(globals.sky_params.x * 900.0 + hash3(cell) * 60.0) > -0.5);
        let star = texel.rgb * twinkle * step(STAR_WASH * moonlight, brightest);
        let band = BAND_LIGHT * texel.a * (1.0 - moonlight * 0.85);
        stars = (star + band) * star_seen;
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

    // ---- cloud ----
    //
    // A layer at a fixed height, sampled where the view ray crosses it.
    // Three things about it were wrong, and each of them was visible:
    //
    // * **It drifted on the world clock**, which wraps. Every midnight
    //   the whole sky snapped back to the pattern it had at the previous
    //   one. It now drifts on a clock that only counts up.
    // * **It ignored where the camera was.** The crossing point was
    //   worked out as though the eye were always at y = 0, so the layer
    //   hung the same distance overhead whether you were in a valley or
    //   on a peak, and climbing a mountain moved you no closer to it.
    //   Now it is a plane at a height in the world, and the ray is
    //   intersected with it properly -- which also means that from above
    //   it you look *down* on to it.
    // * **It was one octave of noise through a threshold**, so the edges
    //   were the edges of the noise: a smooth grey blob, thickest where
    //   it happened to peak. Real cloud has a base that is flat and a
    //   top that is not, and reads as depth mostly through the shadow
    //   one part of it casts on another. The density is now warped by a
    //   second field (which is what gives an edge its curl) and shaded
    //   by sampling it again a little way toward the sun -- if there is
    //   more cloud between this point and the light, this point is
    //   darker.
    // In *world* height and world x/z (`deck_at`), which is what the origin
    // is added back for: a cloud belongs to the sky over a place, and a deck that
    // was measured from a moving origin would slide across the world
    // every time the origin caught up with the player.
    let deck = deck_at(dir, overcast);
    let toward = deck.toward;
    if (toward > 0.015) {
        let travel = deck.travel;
        let smooth_at = deck.smooth_at;
        let sample_at = deck.sample_at;
        let density = deck.density;
        let amount = deck.amount;

        // Self-shadowing: the same field again, a step toward the sun.
        // More cloud that way means this part is in the shade of it.
        //
        // Skipped where there is no cloud to shade, which is most of the
        // sky most of the time: the second fetch is a fetch for a colour
        // that is about to be multiplied by an `amount` of zero. The branch is on a value the whole
        // neighbourhood agrees about almost everywhere -- clouds are
        // large -- so it costs nothing where it does not save anything.
        var shadow = 0.0;
        var mottle = 0.0;
        if (amount > 0.001) {
            // A whole cell toward the sun, so the shading lands on the
            // grid as well: a pixel is lit or it is not, and the step
            // between two of them falls on a cell wall like every other
            // edge here.
            let sun_step = normalize(vec2<f32>(to_sun.x, to_sun.z) + vec2<f32>(1e-4, 0.0))
                * CLOUD_PIXEL * 2.0;
            let toward_sun = cloud_field(sample_at + sun_step).r;
            shadow = clamp((toward_sun - density) * 2.6, 0.0, 1.0);
            // Three tones rather than a gradient. Two flat greys with a
            // step between them is how a cloud is drawn in pixel art,
            // and it is also all the shape information there is at this
            // resolution.
            shadow = floor(shadow * 3.0 + 0.5) / 3.0;
            // A little per-cell variation on top, from the cell itself,
            // so a bank of cloud is mottled rather than poster-flat --
            // the same trick the block textures use, at the size of a
            // cloud pixel.
            mottle = (hash2(floor(smooth_at / CLOUD_PIXEL)) - 0.5) * 0.06;
        }
        // ---- what colour a cloud is, which is what the weather is ----
        //
        // A fair-weather cloud is a white thing with a grey underside.
        // A rain cloud is neither: it is dark all over, blue-grey rather
        // than white-grey, and it has *less* contrast across it, not
        // more -- the shape stops reading because there is no gap for
        // the light to come through. All three of those are here, and
        // together they are most of what makes rain look like rain from
        // inside it.
        let sunlit = mix(vec3<f32>(1.02, 0.99, 0.95), vec3<f32>(0.40, 0.42, 0.48), overcast);
        let shaded = mix(vec3<f32>(0.48, 0.52, 0.62), vec3<f32>(0.20, 0.21, 0.26), overcast);
        // Flatter under weather: the self-shadow is a sun that is no
        // longer getting through.
        let relief = shadow * mix(0.85, 0.45, overcast);
        var cloud = mix(sunlit, shaded, relief) + mottle;
        // Warmed by a low sun, like everything else in the sky is.
        cloud = cloud * mix(vec3<f32>(0.30, 0.33, 0.42), vec3<f32>(1.0), daylight);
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
        // **Past the Simple step, the deck catches the sunset.** Cloud on
        // the sun's side of a low sky is lit from underneath by light that
        // has crossed the most air, and that underside is the colour of
        // the glow, only brighter than the sky beside it -- which is the
        // one sight that makes a sunset worth stopping for. Its own
        // brightness is kept (the mix is toward the glow at the cloud's
        // luminance) so a grey rain cloud is not turned into a lamp.
        if (LIGHTING >= 1u) {
            let luma = dot(cloud, vec3<f32>(0.2126, 0.7152, 0.0722));
            let lit_from_below = globals.horizon_glow.rgb * luma * 1.7;
            cloud = mix(cloud, lit_from_below, clamp(glow_lobe(vec3<f32>(dir.x, 0.0, dir.z)) * 0.9, 0.0, 1.0));
        }
        // The bright rim where the sun stands behind the deck. Fades
        // with the weather along with the glow it comes from -- a storm
        // has no sunlit edges.
        cloud = cloud + vec3<f32>(0.35, 0.16, 0.06) * glow * (1.0 - shadow) * glow_through;

        // Two fades, and they are different questions. The first is
        // geometric: near the horizon the layer is edge-on and a long
        // way off, so it thins out instead of ending in a line. The
        // second is aerial perspective -- cloud thirty kilometres away
        // is the colour of the air between, and without it the layer
        // reads as a ceiling painted directly overhead.
        let edge_on = smoothstep(0.015, 0.30, toward);
        let haze = clamp(travel / 26000.0, 0.0, 0.75);
        // Toward the air's colour in *this* direction, sunset included,
        // or a distant cloud on the sun's side would fade to lavender
        // against an orange horizon.
        cloud = mix(cloud, glow_over(globals.fog_color.rgb, dir), haze);
        // The stars are taken out from behind the deck first. The 0.96 lets
        // a twenty-fifth of the sky through even a thick cloud, which was
        // nothing while a night cloud was five times the sky -- and once it
        // is lit by the night it hangs in (above), a twenty-fifth of a star
        // is a speck on a cloud as dark as the sky: every thick bank was
        // dotted with the stars behind it.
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

// How much cloud stands in direction `dir`, 0..1: the deck's own amount,
// thinned edge-on as `fs_sky` thins it.
fn cloud_cover(dir: vec3<f32>) -> f32 {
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
