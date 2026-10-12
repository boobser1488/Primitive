// Shafts of sunlight: the bright sky in the frame smeared toward the sun,
// at a quarter of the size, and added back over the world. See
// `engine/sun_fx.rs` for when and why.
//
// No atlas here and none wanted: this samples the frame, not the blocks, so
// `AtlasSplit` has nothing to rewrite and a phone's split arrays are never
// bound to it.

// The block `engine::sun_fx::SunUniform` writes, as `sky.wgsl` declares
// it. `the_two_shaders_read_the_same_sun_block` compares the two.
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

// The world, resolved: the main pass's picture before the hand and the
// interface go on.
@group(0) @binding(0)
var frame_texture: texture_2d<f32>;
@group(0) @binding(1)
var frame_sampler: sampler;

@group(1) @binding(0)
var<uniform> sun_fx: SunFx;

// The shafts, a quarter of the size: read back by `fs_compose` and
// `fs_rays_add`, written by `fs_rays`.
@group(2) @binding(0)
var rays_texture: texture_2d<f32>;
@group(2) @binding(1)
var rays_sampler: sampler;

// How many taps a pixel takes on its way toward the sun. Twenty-eight at a
// quarter of the size is about two taps a frame pixel; fewer and the
// shafts break into steps the jitter below can no longer hide.
const RAY_TAPS: i32 = 28;
// How far toward the sun a pixel looks, as a share of the way there. Not
// all of it: the last stretch is the disc and its glare, which the glare
// draw already puts over the frame.
const RAY_REACH: f32 = 0.88;
// How much each tap counts for less than the one before it. A shaft fades
// with its distance from what lets it through, not from the sun.
const RAY_DECAY: f32 = 0.955;
// The bright pass, in linear light: a pixel darker than this lets no light
// through. Sky near the sun is far above it at any hour the shafts are
// drawn; backlit leaves, bark and ground -- everything that faces away from
// a sun the eye is looking into -- are below it.
const RAY_FLOOR: f32 = 0.42;
// How tightly the light that makes shafts gathers round the sun, against
// the square of the distance from it in screen heights: a bright patch of
// sky across the screen from the sun is not where shafts come from.
const RAY_GATHER: f32 = 9.0;
const RAY_LUMA: vec3<f32> = vec3<f32>(0.2126, 0.7152, 0.0722);

struct FullOut {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

// The blit's three-point triangle, at the near plane.
@vertex
fn vs_full(@builtin(vertex_index) index: u32) -> FullOut {
    var out: FullOut;
    let x = f32((index << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(index & 2u) * 2.0 - 1.0;
    out.clip_position = vec4<f32>(x, y, 0.0, 1.0);
    out.uv = vec2<f32>(x * 0.5 + 0.5, 0.5 - y * 0.5);
    return out;
}

@fragment
fn fs_rays(in: FullOut) -> @location(0) vec4<f32> {
    let aspect = sun_fx.screen.z;
    let sun = vec2<f32>(sun_fx.screen.x * 0.5 + 0.5, 0.5 - sun_fx.screen.y * 0.5);
    let step = (sun - in.uv) * (RAY_REACH / f32(RAY_TAPS));
    // Each pixel starts a different fraction of a step along (interleaved
    // gradient noise), so twenty-eight taps read as a smooth shaft rather
    // than as twenty-eight copies of the crown stacked toward the sun.
    let jitter = fract(52.9829189 * fract(dot(in.clip_position.xy, vec2<f32>(0.06711056, 0.00583715))));
    var at = in.uv + step * jitter;
    var sum = vec3<f32>(0.0);
    var weight = 1.0;
    for (var i = 0; i < RAY_TAPS; i = i + 1) {
        let colour = textureSampleLevel(frame_texture, frame_sampler, at, 0.0).rgb;
        let bright = max(dot(colour, RAY_LUMA) - RAY_FLOOR, 0.0) / (1.0 - RAY_FLOOR);
        let off = (at - sun) * vec2<f32>(aspect, 1.0);
        let gather = 1.0 / (1.0 + RAY_GATHER * dot(off, off));
        sum = sum + colour * (bright * gather * weight);
        weight = weight * RAY_DECAY;
        at = at + step;
    }
    return vec4<f32>(sum * (1.0 / f32(RAY_TAPS)), 1.0);
}

// How bright the shafts are added, over the colour and strength the CPU
// worked out (`SunFx::rays`, warmer and stronger toward the horizon).
// At 1.6, where this started, a clear sunset was a white blot a third of
// the frame wide; at 0.45 the sunset was right and the shafts through a
// crown were gone. Neither number was the fault: the smear was being added
// over the open sky it was smeared *from*. See `over_what`.
const RAY_GAIN: f32 = 1.1;

// How much of a shaft is seen over a pixel of the finished frame: all of it
// over the dark of leaves, bark and ground, none of it over bright sky.
// **A shaft is light scattered in front of something dark** -- seen against
// the sky it comes from it is only more sky, and adding it there is what
// turned a clear sunset into a white blot.
fn over_what(world: vec3<f32>) -> f32 {
    return 1.0 - smoothstep(0.25, 0.7, dot(world, RAY_LUMA));
}

fn shafts(uv: vec2<f32>) -> vec3<f32> {
    return textureSampleLevel(rays_texture, rays_sampler, uv, 0.0).rgb * (sun_fx.shape.yzw * RAY_GAIN);
}

// The world put back with the shafts in it: the second pass's first draw on
// a frame with shafts and no haze.
@fragment
fn fs_compose(in: FullOut) -> @location(0) vec4<f32> {
    let world = textureSampleLevel(frame_texture, frame_sampler, in.uv, 0.0);
    return vec4<f32>(world.rgb + shafts(in.uv) * over_what(world.rgb), world.a);
}

// The shafts alone, added over a world the heat haze has already put back.
// The frame read for `over_what` is the world before it was bent, which is
// the same picture a few pixels off where the air shimmers.
@fragment
fn fs_rays_add(in: FullOut) -> @location(0) vec4<f32> {
    let world = textureSampleLevel(frame_texture, frame_sampler, in.uv, 0.0).rgb;
    return vec4<f32>(shafts(in.uv) * over_what(world), 0.0);
}
