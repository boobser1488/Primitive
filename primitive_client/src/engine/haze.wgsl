// Heat haze: the world's finished picture read back a few pixels off where
// it was drawn, the offset wandering upward, over hot ground at the horizon
// and in a column over each fire. See `engine/haze.rs` for where and why.
//
// No atlas here and none wanted: this samples the frame, not the blocks, so
// `AtlasSplit` has nothing to rewrite and a phone's split arrays are never
// bound to it.

@group(0) @binding(0)
var world_texture: texture_2d<f32>;
@group(0) @binding(1)
var world_sampler: sampler;

struct Haze {
    // x: ground heat 0..1, y: horizon v, z: seconds, w: ground shift
    ground: vec4<f32>,
    // x: aspect, y: plume count, z: plume shift, w: spare
    screen: vec4<f32>,
    // xy: base uv, z: half width (heights), w: height (heights)
    plumes: array<vec4<f32>, 8>,
    plume_strength: array<vec4<f32>, 2>,
};

@group(1) @binding(0)
var<uniform> haze: Haze;

struct HazeOut {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

// The blit's three-point triangle, at the near plane: the pass it is drawn
// in has a fresh depth buffer and nothing in it to be tested against.
@vertex
fn vs_haze(@builtin(vertex_index) index: u32) -> HazeOut {
    var out: HazeOut;
    let x = f32((index << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(index & 2u) * 2.0 - 1.0;
    out.clip_position = vec4<f32>(x, y, 0.0, 1.0);
    out.uv = vec2<f32>(x * 0.5 + 0.5, 0.5 - y * 0.5);
    return out;
}

// How the air bends, -1..1 on each axis: two waves running across each
// other, each wobbled by the other, both rising. Sines rather than a noise
// texture: there is no texture to bind, and the eye reads shimmer by its
// motion, not by the shape of any one ripple.
fn ripple(p: vec2<f32>, t: f32) -> vec2<f32> {
    let rising = p.y + t * 0.09;
    let a = sin(rising * 170.0 + sin(p.x * 61.0 + t * 1.7) * 2.2);
    let b = sin(p.x * 123.0 + sin(rising * 97.0 - t * 2.3) * 2.0 + t * 0.8);
    return vec2<f32>(b, a);
}

@fragment
fn fs_haze(in: HazeOut) -> @location(0) vec4<f32> {
    let uv = in.uv;
    let aspect = haze.screen.x;
    // The band: a few per cent of the screen under the horizon, the far
    // ground at a grazing angle, falling away fast into the sky above it
    // and more slowly toward the feet.
    let below = uv.y - haze.ground.y;
    let spread = select(0.0015, 0.015, below > 0.0);
    var shift = haze.ground.x * exp(-(below * below) / spread) * haze.ground.w;
    // Each fire's column: widest and strongest a little over the flame,
    // thinning to nothing at its top.
    let count = u32(haze.screen.y);
    for (var i = 0u; i < count; i = i + 1u) {
        let plume = haze.plumes[i];
        let across = (uv.x - plume.x) * aspect / plume.z;
        let up = (plume.y - uv.y) / plume.w;
        let body = max(0.0, 1.0 - across * across) * smoothstep(-0.05, 0.15, up) * (1.0 - smoothstep(0.55, 1.0, up));
        shift = shift + body * haze.plume_strength[i / 4u][i % 4u] * haze.screen.z;
    }
    let bend = ripple(vec2<f32>(uv.x * aspect, uv.y), haze.ground.z) * shift;
    // Mostly up and down, as rising air is seen: the horizontal half is
    // what makes it a shimmer rather than a wave.
    let at = uv + vec2<f32>(bend.x * 0.6 / aspect, bend.y);
    return textureSampleLevel(world_texture, world_sampler, at, 0.0);
}
