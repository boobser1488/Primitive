use super::*;
use crate::engine::texture::AtlasSplit;
use naga::valid::{Capabilities, ValidationFlags, Validator};

fn pass(wgsl: &str) -> ModPass {
    ModPass { owner: "tests".to_string(), name: "test pass".to_string(), wgsl: wgsl.to_string() }
}

pub(crate) fn validates(text: &str) -> Result<(), String> {
    let module = naga::front::wgsl::parse_str(text).map_err(|e| e.emit_to_string(text))?;
    Validator::new(ValidationFlags::all(), Capabilities::all())
        .validate(&module)
        .map(|_| ())
        .map_err(|e| format!("{e:?}"))
}

/// The prelude and a mod's function make one valid module, whole.
#[test]
fn a_pass_that_only_reads_the_frame_is_a_valid_shader() {
    let text = source(&pass("fn mod_pass(colour: vec4<f32>, uv: vec2<f32>) -> vec4<f32> { return colour.bgra; }"));
    validates(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
}

/// **A pass that samples the atlas, on a phone that splits it**: the text
/// goes through `AtlasSplit::specialise` as the terrain's does, and what
/// comes out is a shader that picks the array by the layer -- not one that
/// reads layer 600 out of an array of 256 and draws the wrong block.
#[test]
fn a_pass_that_samples_the_atlas_compiles_split_across_arrays_as_on_a_phone() {
    let wgsl = "fn mod_pass(colour: vec4<f32>, uv: vec2<f32>) -> vec4<f32> {
        return colour * textureSampleLevel(block_textures, block_sampler, uv, 600, 0.0);
    }";
    let split = AtlasSplit::new(700, 256);
    assert!(split.arrays > 1, "the test is about a split atlas");
    let text = split.specialise(source(&pass(wgsl)).into());
    assert!(text.contains("atlas_sample_level("), "the atlas fetch was not specialised:\n{text}");
    validates(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
    // ...and whole, it is the text as written.
    let whole = AtlasSplit::new(700, 2048).specialise(source(&pass(wgsl)).into());
    assert!(!whole.contains("atlas_sample_level("));
    validates(&whole).unwrap_or_else(|e| panic!("{e}\n{whole}"));
}
