use super::*;
use naga::valid::{Capabilities, ValidationFlags, Validator};

/// **A layer comes back from its array and slot**, at every edge an
/// array has. A slip of one here is not a crash: it is the last
/// picture of one array drawn where the first of the next belongs --
/// one block in the world in somebody else's texture, on phones only.
#[test]
fn a_layer_comes_back_from_its_array_and_slot_at_every_array_boundary() {
    let layers = MAX_LAYERS;
    for ceiling in [MIN_PER_ARRAY, 300, 512, 1000, 1024] {
        let split = AtlasSplit::new(layers, ceiling);
        assert!(split.addresses(layers), "{ceiling}: {split:?} cannot address {layers}");
        let depths: u32 = (0..split.arrays).map(|a| split.depth(a, layers)).sum();
        assert_eq!(depths, layers, "{ceiling}: the arrays do not hold the atlas exactly");
        let mut edges = vec![0, layers - 1];
        for array in 1..split.arrays {
            let first = array * split.per_array;
            edges.extend([first - 1, first, first + 1]);
        }
        for layer in edges {
            let (array, slot) = split.locate(layer);
            assert!(array < split.arrays, "{ceiling}: layer {layer} in array {array}");
            assert!(
                slot < split.depth(array, layers),
                "{ceiling}: layer {layer} is slot {slot} of an array {} deep",
                split.depth(array, layers)
            );
            assert_eq!(split.layer(array, slot), layer, "{ceiling}: layer {layer} did not come back");
        }
        assert_eq!(split.locate(split.per_array - 1), (0, split.per_array - 1));
        assert_eq!(split.locate(split.per_array), (1, 0));
    }
}

/// **A shader split across arrays still compiles, and reads no array by
/// name**, held here on a stand-in that fetches the atlas every way a
/// shader can -- so the rewrite is checked by the engine on its own and
/// not only by a game's shaders. A fetch the rewrite missed compiles
/// perfectly (it reads `block_textures`, which exists) and on a phone draws
/// the first array's picture of that slot.
#[test]
fn a_shader_split_across_arrays_compiles_and_reads_no_array_by_name() {
    let source = "
@group(1) @binding(0) var block_textures: texture_2d_array<f32>;
@group(1) @binding(1) var block_sampler: sampler;

@fragment
fn fs(@location(0) uv: vec2<f32>, @location(1) @interpolate(flat) layer: i32) -> @location(0) vec4<f32> {
    let a = textureSample(block_textures, block_sampler, uv, layer);
    let b = textureSampleGrad(block_textures, block_sampler, uv, layer, dpdx(uv), dpdy(uv));
    let c = textureSampleLevel(block_textures, block_sampler, uv, layer, 0.0);
    let d = textureSampleBias(block_textures, block_sampler, uv, layer, -0.5);
    let e = textureLoad(
        block_textures,
        vec2<i32>(0, 0),
        layer,
        0
    );
    return a + b + c + d + e;
}
";
    let whole = AtlasSplit::new(500, MAX_PER_ARRAY).specialise(std::borrow::Cow::Borrowed(source));
    assert!(matches!(whole, std::borrow::Cow::Borrowed(_)), "one array rewrote the shader");
    for arrays in [2, 3, MAX_ARRAYS] {
        let split = AtlasSplit { per_array: MIN_PER_ARRAY, arrays };
        let text = split.specialise(std::borrow::Cow::Borrowed(source));
        let module = naga::front::wgsl::parse_str(&text)
            .unwrap_or_else(|e| panic!("{arrays} arrays failed to parse:
{}", e.emit_to_string(&text)));
        Validator::new(ValidationFlags::all(), Capabilities::all())
            .validate(&module)
            .unwrap_or_else(|e| panic!("{arrays} arrays failed validation: {e:?}"));
        let rewritten = &text[..text.find("// ---- the atlas in").expect("the dispatch was appended")];
        for call in ["textureSample(", "textureSampleGrad(", "textureSampleLevel(", "textureSampleBias(", "textureLoad("] {
            assert_eq!(rewrite_calls(rewritten, call, "missed("), rewritten, "a {call}block_textures, ..) was left");
        }
        assert_eq!(split.layout_entries().len() as u32, arrays + 1, "{arrays} arrays and a sampler");
    }
}
