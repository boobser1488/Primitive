// Particles: quads with a real UV and a colour, measured from the frame's
// render origin like every other vertex in the world.
//
// **Not in world space**, and that was a bug a player photographed as
// blood in the sky. `view_proj` is built around the render origin
// (`Camera::view_proj_about`) and `camera_pos` is relative to it, so a
// world position fed in here is drawn the origin further on -- the
// player's own altitude straight up. `Particles::build_into` subtracts
// the origin before the vertex is written.
//
// ## Why they are not drawn by the terrain shader
//
// They were, and the thing that could not be expressed there is the one
// thing a chip of a broken block needs. A terrain vertex packs its UV
// into *two bits* -- block faces are quads mapped corner to corner, so
// zero and one are the only values it has ever needed, and that is what
// buys the format its sixteen bytes. A chip wearing the whole of the
// stone texture is a chip with a picture of a wall on it: at thumbnail
// size it reads as a grey square with mortar lines, four of them in
// different places, and the eye sees pattern rather than debris.
//
// What it should wear is **one texel of it** -- a single colour off the
// block that was broken -- and that is a UV of a sixteenth, which the
// terrain vertex cannot say. So particles have a vertex with two floats
// of UV in it and a pipeline of their own.
//
// What that also buys, once the vertex is no longer packed to the last
// bit: a per-particle colour, which is how a spark can be hotter than
// its texture and how everything here can fade out instead of blinking
// off.
//
// ## What it still shares
//
// The texture array, the globals, and the fog -- so a particle forty
// metres off goes the same grey as the terrain behind it, and the pass
// costs one pipeline rather than a second copy of the world's lighting.

struct Globals {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    sun: vec4<f32>,
    fog_color: vec4<f32>,
    // x: start, y: end, z: unused, w: aspect
    fog_params: vec4<f32>,
    // x: block-light boost, y: AO strength, z: underwater, w: fog on
    extra: vec4<f32>,
    texture_params: vec4<f32>,
    inv_view_proj: mat4x4<f32>,
    sky_params: vec4<f32>,
    // Declared and unread down to `weather`, which carries the horizon's
    // curve: a uniform block is an offset table, and a field left out
    // shifts every one after it (see `anim` in shader.wgsl). The block
    // used to stop at `hand_view_proj` with `render_origin` missing in
    // front of it, which was harmless only because nothing here read it.
    render_origin: vec4<f32>,
    hand_view_proj: mat4x4<f32>,
    anim: vec4<f32>,
    sun_color: vec4<f32>,
    fill_color: vec4<f32>,
    shadow_view_proj: mat4x4<f32>,
    shadow_params: vec4<f32>,
    shadow_bias: vec4<f32>,
    horizon_glow: vec4<f32>,
    sun_haze: vec4<f32>,
    glow_dir: vec4<f32>,
    moon: vec4<f32>,
    // y: the curve of a planet's horizon. See `curved` in shader.wgsl.
    weather: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> globals: Globals;

@group(1) @binding(0)
var block_textures: texture_2d_array<f32>;
@group(1) @binding(1)
var block_sampler: sampler;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<f32>,
    // Texture layer in the top half, the terrain's light word in the
    // bottom -- the same arrangement the hand and the dropped items use.
    @location(2) packed: u32,
    @location(3) tint: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) tex_layer: u32,
    @location(2) tint: vec4<f32>,
    @location(3) shade: f32,
    @location(4) view_distance: f32,
};

const LAYER_SHIFT: u32 = 16u;
const LAYER_MASK: u32 = 0xFFFFu;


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
@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    // Lowered with the ground it is over, by the terrain's own curve
    // (`curved` in shader.wgsl), or the smoke of a far fire stands in the
    // sky above the hill the fire has sunk behind.
    let away = in.position.xz - globals.camera_pos.xz;
    let lowered = vec3<f32>(in.position.x, in.position.y - globals.weather.y * dot(away, away), in.position.z);
    out.clip_position = globals.view_proj * vec4<f32>(lowered, 1.0);
    out.uv = in.uv;
    out.tex_layer = (in.packed >> LAYER_SHIFT) & LAYER_MASK;
    out.tint = in.tint;
    out.view_distance = length(in.position - globals.camera_pos.xyz);

    // Lit by the sky and by whatever the particle carries in its own
    // light word. No lambert term: a particle is a speck, it has no
    // face turned to the sun, and shading one as though it had makes a
    // shower flicker as the drops tumble.
    let light = in.packed & 0xFFu;
    let sky = f32(light & 15u) / 15.0;
    let block = f32((light >> 4u) & 15u) / 15.0;
    let daylight = max(globals.sun.w, 0.0);
    // **The terrain's night, not a night of its own.** The sky's share was
    // `0.25 + 0.75 * daylight`, which never went under a quarter: at
    // midnight a drop, a chip of stone or a leaf in the open was lit four
    // or five times as brightly as the ground it fell past, whose sky light
    // is `sun.w` and a floor (`shader.wgsl`, the `light_floor` note) -- the
    // "затемнение частиц в зависимости от света" the player asked for.
    // Now the sky lights a particle by exactly the daylight it lights the
    // ground with, and the dark floor is the terrain's own ambient
    // (`fog_params.z`), so a speck is never brighter than what it is in
    // front of unless a lamp is lighting it.
    out.shade = clamp(
        max(sky * daylight, block * (1.0 + globals.extra.x)),
        globals.fog_params.z,
        1.0,
    );
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    var colour = textureSample(block_textures, block_sampler, in.uv, i32(in.tex_layer));
    colour = colour * in.tint;
    if (colour.a < 0.05) {
        discard;
    }
    colour = vec4<f32>(colour.rgb * in.shade, colour.a);

    // The same fog the world gets, so a drop at the edge of sight is as
    // grey as the hillside behind it.
    if (globals.extra.w > 0.5) {
        let start = globals.fog_params.x;
        let end = max(globals.fog_params.y, start + 0.001);
        let fog = clamp((in.view_distance - start) / (end - start), 0.0, 1.0);
        colour = vec4<f32>(mix(colour.rgb, globals.fog_color.rgb, fog), colour.a * (1.0 - fog));
    }
    return vec4<f32>(grade(colour.rgb), colour.a);
}
