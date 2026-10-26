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
    // The camera inverted, about the render origin: a pixel's ray.
    inverse_view_proj: mat4x4<f32>,
    // xyz: the eye, from the render origin
    eye: vec4<f32>,
    // x: the column's foot, y: its top, z: its radius (`haze::COLUMN_*`)
    column: vec4<f32>,
    // xyz: the middle of the floor of a fire's cell, w: its strength
    plumes: array<vec4<f32>, 8>,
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

// `haze::plume_weight`, line for line: how much the ray from `eye` along
// `dir` is bent by the column over the fire whose cell's floor is centred
// on `base`. Nought for a ray that meets the fire's cell or its flame --
// that pixel is the fire, or something in front of it. The column's three
// numbers come in the block (`haze::COLUMN_FOOT` and the rest), not as
// constants here, so the two copies cannot disagree.
fn plume_weight(eye: vec3<f32>, dir_in: vec3<f32>, base: vec3<f32>) -> f32 {
    let foot = haze.column.x;
    let top = haze.column.y;
    let radius = haze.column.z;
    let lo = base - vec3<f32>(0.5, 0.0, 0.5);
    let hi = base + vec3<f32>(0.5, foot, 0.5);
    let dir = select(dir_in, vec3<f32>(1e-6), abs(dir_in) < vec3<f32>(1e-6));
    let inv = vec3<f32>(1.0) / dir;
    let t0 = (lo - eye) * inv;
    let t1 = (hi - eye) * inv;
    let lows = min(t0, t1);
    let highs = max(t0, t1);
    let near = max(max(lows.x, lows.y), lows.z);
    let far = min(min(highs.x, highs.y), highs.z);
    if (near <= far && far > 0.0) {
        return 0.0;
    }
    let o = eye - base;
    let a = dir.x * dir.x + dir.z * dir.z;
    if (a < 1e-6) {
        return 0.0;
    }
    let t = -(o.x * dir.x + o.z * dir.z) / a;
    if (t <= 0.0) {
        return 0.0;
    }
    let dx = o.x + dir.x * t;
    let dz = o.z + dir.z * t;
    let across = max(1.0 - (dx * dx + dz * dz) / (radius * radius), 0.0);
    let up = (o.y + dir.y * t - foot) / (top - foot);
    return across * smoothstep(0.0, 0.35, up) * (1.0 - smoothstep(0.6, 1.0, up));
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
    // Each fire's column, followed in the world: this pixel's ray, and how
    // near it passes the air over each fire.
    let count = u32(haze.screen.y);
    if (count > 0u) {
        let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
        let far = haze.inverse_view_proj * vec4<f32>(ndc, 1.0, 1.0);
        let dir = normalize(far.xyz / far.w - haze.eye.xyz);
        for (var i = 0u; i < count; i = i + 1u) {
            let plume = haze.plumes[i];
            shift = shift + plume_weight(haze.eye.xyz, dir, plume.xyz) * plume.w * haze.screen.z;
        }
    }
    let bend = ripple(vec2<f32>(uv.x * aspect, uv.y), haze.ground.z) * shift;
    // Mostly up and down, as rising air is seen: the horizontal half is
    // what makes it a shimmer rather than a wave.
    let at = uv + vec2<f32>(bend.x * 0.6 / aspect, bend.y);
    return textureSampleLevel(world_texture, world_sampler, at, 0.0);
}
