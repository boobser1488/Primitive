// Stretches the small sky over the screen.
//
// The sky is the most expensive thing in the frame -- with the horizon
// in view it measured 0.68 ms of a 1.25 ms frame -- and every attempt
// to make its shader cheaper has failed on measurement. Its arithmetic
// is dense and its one sine turned out to be faster than the fifteen
// operations proposed to replace it.
//
// So it gets fewer pixels instead. Drawn into a texture at a fraction
// of the width and height, then pulled back up here: a quarter of the
// pixels at half scale, a ninth at a third, and the shader is untouched.
// This is the one saving on a fill-bound pass that cannot fail to work,
// because it is not an optimisation of the work -- it is less of it.
//
// What it costs is detail the sky has very little of. The gradient and
// the clouds survive it almost exactly: the clouds are soft, and the
// volume's own picture is smaller still (`engine::clouds`). Stars, and the
// rims of the sun and the moon, are the things that soften -- which is why
// this is a setting rather than a decision.

@group(0) @binding(0)
var sky_texture: texture_2d<f32>;
@group(0) @binding(1)
var sky_sampler: sampler;

struct BlitOut {
    @builtin(position) clip_position: vec4<f32>,
    // In the small texture's texels, less half of one, so a texel's centre
    // is a whole number: the coordinate `fs_blit` sharpens. Worked out here
    // because it is linear across the triangle and so costs nothing to
    // interpolate, where per fragment it was a size query, a multiply and a
    // subtract on every pixel of sky.
    @location(0) texel: vec2<f32>,
    @location(1) @interpolate(flat) inverse_size: vec2<f32>,
};

// The same three-point triangle the sky itself uses, with texture
// coordinates instead of a ray.
@vertex
fn vs_blit(@builtin(vertex_index) index: u32) -> BlitOut {
    var out: BlitOut;
    let x = f32((index << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(index & 2u) * 2.0 - 1.0;
    // z = 1: the far plane, so the depth test keeps this only where no
    // terrain was drawn -- exactly as the sky pass it replaces did.
    out.clip_position = vec4<f32>(x, y, 1.0, 1.0);
    // Clip space has y up and texture space has y down.
    let uv = vec2<f32>(x * 0.5 + 0.5, 0.5 - y * 0.5);
    let size = vec2<f32>(textureDimensions(sky_texture));
    out.texel = uv * size - 0.5;
    out.inverse_size = 1.0 / size;
    return out;
}

@fragment
fn fs_blit(in: BlitOut) -> @location(0) vec4<f32> {
    // **Sharp, not smeared: each small pixel a flat square, with one
    // screen pixel of blend at its edge.**
    //
    // This was the bare linear fetch, and a linear stretch of a third is a
    // ramp three screen pixels wide across every edge in the small picture.
    // The clouds were drawn on a hard grid in three flat tones then --
    // pixel art, like every texture in the game -- and stretched that way
    // at MEDIUM, the desktop default, every cloud's outline and every step
    // of its shading came out as a soft staircase: the deck was the one
    // blurred thing in a frame of sharp texels ("мыло"). The clouds are
    // soft now (`engine::clouds`), and a soft edge enlarged this way is a
    // run of plateaus a small pixel wide; the stars and the moon are why
    // the squares stay. Nearest
    // would keep the squares and crawl at their edges as the view turns;
    // this is the usual way pixel art is enlarged by a fraction -- the
    // coordinate is held on the middle of its texel everywhere but the
    // one screen pixel on the edge between two, and the linear sampler
    // blends only that pixel. Same one fetch, a handful of arithmetic.
    //
    // The scene blit (`resolution_scale`) is the same entry point and gets
    // the same treatment: at 90% the ramp is already about one pixel and
    // nothing changes; at POTATO's 60% the blocks' own texels stop
    // smearing into each other by the two-thirds of a pixel they did.
    //
    // `fwidth` of a coordinate that is linear across the whole triangle is
    // one constant -- texels per screen pixel -- and is taken before the
    // fetch, in uniform control flow.
    let texel = in.texel;
    let enlarged = max(1.0 / max(fwidth(texel), vec2<f32>(1e-6)), vec2<f32>(1.0));
    let inside = clamp((fract(texel) - 0.5) * enlarged + 0.5, vec2<f32>(0.0), vec2<f32>(1.0));
    return textureSample(sky_texture, sky_sampler, (floor(texel) + inside + 0.5) * in.inverse_size);
}
