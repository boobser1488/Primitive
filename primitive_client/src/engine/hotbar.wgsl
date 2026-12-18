// Hotbar shader.
//
// Screen-space quads that sample the same block texture array the world
// uses, so a hotbar slot shows the actual texture of the block it will
// place -- no separate icon atlas to keep in sync.
//
// Vertices arrive in normalised device coordinates; x is divided by the
// viewport aspect so slots stay square on any window shape. Depth
// testing is off, so the bar always sits on top of the world.
//
// `tint` doubles as the selection highlight and as the frame colour: a
// vertex with texture layer 0xFFFFFFFF draws as flat colour instead of
// sampling, which lets the frames and the selection box share this one
// pipeline.

struct Globals {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    sun: vec4<f32>,
    fog_color: vec4<f32>,
    // w carries the viewport aspect
    fog_params: vec4<f32>,
    extra: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> globals: Globals;

@group(1) @binding(0)
var block_textures: texture_2d_array<f32>;
@group(1) @binding(1)
var block_sampler: sampler;

const UNTEXTURED: u32 = 4294967295u;

// The map's own array (`engine::map_paper`): layer 0 the paper, 1 the
// sheet of marks, the rest the tiles `ui::map_sketch` draws. A vertex
// asks for it with a layer at or above MAP_BASE (`map_sketch::MAP_BASE`,
// 0xFFF00000) -- far above the atlas and the font, below UNTEXTURED.
// The tiles are sampled clamped so an edge never borrows the opposite
// edge; the paper repeats, because it is laid under the page at whatever
// offset the land has been dragged to.
@group(2) @binding(0)
var map_textures: texture_2d_array<f32>;
@group(2) @binding(1)
var map_clamped: sampler;
@group(2) @binding(2)
var map_repeated: sampler;

const MAP_BASE: u32 = 4293918720u;

// Where the font starts in the texture array (`texture::FontAtlas::base`).
// Every layer from here on is a glyph, and nothing else in the interface
// samples one. The renderer writes the real number over this line
// (`renderer::ui_shader_source`); as it stands -- the same value as
// UNTEXTURED -- no layer is text, which is what a harness that draws only
// the skin through this file wants.
const FONT_BASE: u32 = 4294967295u;

struct VertexInput {
    @location(0) position: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) tex_layer: u32,
    @location(3) tint: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) tex_layer: u32,
    @location(2) tint: vec4<f32>,
};

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    let aspect = max(globals.fog_params.w, 0.0001);
    out.clip_position = vec4<f32>(in.position.x / aspect, in.position.y, 0.0, 1.0);
    out.uv = in.uv;
    out.tex_layer = in.tex_layer;
    out.tint = in.tint;
    return out;
}

// A glyph, read four times a pixel.
//
// **Why text is not sampled the way a picture is.** The font went from six
// by nine to sixteen by sixteen at the same size on the screen, so a font
// pixel is three fifths of what it was -- and at the note size on a 720-line
// window that is 0.8 of a screen pixel. One nearest-texel read a pixel then
// steps *over* a fifth of the font's rows and columns, and a font of
// one-pixel strokes loses whole strokes: the bar of an `e`, the foot of an
// `n`, a different one every time the line moves. Four reads at the corners
// of the middle of the pixel cannot all miss a stroke a texel wide while a
// texel is wider than half a pixel, and the share of them that hit is the
// share of the pixel the stroke covers -- a grey stroke rather than a
// missing one. Magnified, the same four reads give a letter whose every
// pixel is the same width on the screen, where one read gave columns of
// two widths at any size that is not a whole multiple.
//
// Level 0, always: the mip chain is for the world. A glyph's mip is the
// average of a letter and the gap beside it, which is a smudge.
//
// The derivatives arrive from the caller, worked out before anything
// branches on the layer: a derivative is only defined where every pixel of
// the quad around it is still running the same code.
fn glyph_coverage(uv: vec2<f32>, layer: i32, dx: vec2<f32>, dy: vec2<f32>) -> f32 {
    let a = textureSampleLevel(block_textures, block_sampler, uv - dx - dy, layer, 0.0).a;
    let b = textureSampleLevel(block_textures, block_sampler, uv + dx - dy, layer, 0.0).a;
    let c = textureSampleLevel(block_textures, block_sampler, uv - dx + dy, layer, 0.0).a;
    let d = textureSampleLevel(block_textures, block_sampler, uv + dx + dy, layer, 0.0).a;
    return (a + b + c + d) * 0.25;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    // A quarter of this pixel's step across the texture, either way.
    let dx = dpdx(in.uv) * 0.25;
    let dy = dpdy(in.uv) * 0.25;
    if (in.tex_layer == UNTEXTURED) {
        return in.tint;
    }
    if (in.tex_layer >= MAP_BASE) {
        // Level 0 and nothing else: the array has no mips, and an
        // implicit-derivative sample under a branch on a varying is not
        // something every backend agrees to.
        let layer = i32(in.tex_layer - MAP_BASE);
        var drawn: vec4<f32>;
        if (layer == 0) {
            drawn = textureSampleLevel(map_textures, map_repeated, in.uv, layer, 0.0);
        } else {
            drawn = textureSampleLevel(map_textures, map_clamped, in.uv, layer, 0.0);
        }
        return vec4<f32>(drawn.rgb * in.tint.rgb, drawn.a * in.tint.a);
    }
    if (in.tex_layer >= FONT_BASE) {
        // Ink is white on nothing, so the tint is the colour and the
        // coverage is all the texture has to say.
        return vec4<f32>(in.tint.rgb, glyph_coverage(in.uv, i32(in.tex_layer), dx, dy) * in.tint.a);
    }
    let sampled = textureSample(block_textures, block_sampler, in.uv, i32(in.tex_layer));
    return vec4<f32>(sampled.rgb * in.tint.rgb, sampled.a * in.tint.a);
}
