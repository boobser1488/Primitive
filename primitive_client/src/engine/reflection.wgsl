// **The world as it was before the water, for the water to mirror**
// (`engine::reflection`): one full-screen triangle between the opaque world
// and the water, reading the colour that pass resolved and the depth it
// stored, and writing what the screen's ray in `shader.wgsl` (`water_screen`)
// marches through -- the colour, and in the alpha how far that pixel is from
// the eye, in blocks.
//
// **A distance and not the depth buffer itself**, so the ray reads one
// texture a step and not two, and compares blocks with blocks: the depth
// buffer is a hyperbola of the distance that the ray would have to undo at
// every step, and on a multisampled frame it cannot be filtered or even
// declared the same way. The sky, where the depth is the far plane, is
// written as `SKY_DISTANCE`, which nothing on the screen is as far as.
//
// Two entry points for the two frames: a multisampled one has already
// resolved its colour into `resolved` and keeps its own samples for the
// water to be drawn over (`fs_copy`); a frame of one sample drew the world
// into `resolved` itself, and this puts it back on the frame as it copies
// (`fs_copy_back`), which costs the same full-screen write a copy would.
// The multisampled depth is `texture_depth_multisampled_2d`, and
// `reflection::copy_source` rewrites the one line that says which.

// A prefix of the terrain's `Globals`: a uniform block is an offset table,
// so the fields this does not read are declared and left alone.
struct Globals {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    sun: vec4<f32>,
    fog_color: vec4<f32>,
    fog_params: vec4<f32>,
    extra: vec4<f32>,
    texture_params: vec4<f32>,
    inv_view_proj: mat4x4<f32>,
};

@group(0) @binding(0)
var<uniform> globals: Globals;

@group(1) @binding(0)
var resolved: texture_2d<f32>;
@group(1) @binding(1)
var depth: texture_depth_2d;

// `reflection::SKY_DISTANCE`, held to it by a test.
const SKY_DISTANCE: f32 = 60000.0;

@vertex
fn vs_copy(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let x = f32((index << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(index & 2u) * 2.0 - 1.0;
    return vec4<f32>(x, y, 0.0, 1.0);
}

fn seen_at(at: vec4<f32>) -> vec4<f32> {
    let pixel = vec2<i32>(at.xy);
    let colour = textureLoad(resolved, pixel, 0);
    // Sample nought on a multisampled frame: the edge of a face is half one
    // thing and half another, and the ray needs one distance to compare.
    let z = textureLoad(depth, pixel, 0);
    if (z >= 1.0) {
        return vec4<f32>(colour.rgb, SKY_DISTANCE);
    }
    let size = vec2<f32>(textureDimensions(resolved));
    let ndc = vec2<f32>(at.x / size.x * 2.0 - 1.0, 1.0 - at.y / size.y * 2.0);
    let point = globals.inv_view_proj * vec4<f32>(ndc, z, 1.0);
    return vec4<f32>(colour.rgb, distance(point.xyz / point.w, globals.camera_pos.xyz));
}

@fragment
fn fs_copy(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    return seen_at(at);
}

struct CopyBack {
    @location(0) frame: vec4<f32>,
    @location(1) scene: vec4<f32>,
};

@fragment
fn fs_copy_back(@builtin(position) at: vec4<f32>) -> CopyBack {
    var out: CopyBack;
    let seen = seen_at(at);
    out.frame = vec4<f32>(seen.rgb, 1.0);
    out.scene = seen;
    return out;
}
