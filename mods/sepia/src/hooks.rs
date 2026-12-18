//! The sepia pass: one WGSL function.

use primitive::rustmod::ClientRegistrar;

/// What the pass does to a pixel. `colour` is the frame as the game drew
/// it, linear; `uv` runs 0..1 across the window. See
/// `primitive::engine::mod_pass` for what this is wrapped in -- including
/// the block atlas, which this pass does not need and a pass may sample.
///
/// The classic sepia matrix, then a vignette: an old photograph is darker
/// at its corners, and without that a sepia frame reads as a colour filter
/// rather than as a photograph.
pub const WGSL: &str = r#"
fn mod_pass(colour: vec4<f32>, uv: vec2<f32>) -> vec4<f32> {
    let c = colour.rgb;
    let toned = vec3<f32>(
        dot(c, vec3<f32>(0.393, 0.769, 0.189)),
        dot(c, vec3<f32>(0.349, 0.686, 0.168)),
        dot(c, vec3<f32>(0.272, 0.534, 0.131)),
    );
    let corner = distance(uv, vec2<f32>(0.5, 0.5));
    let vignette = 1.0 - smoothstep(0.45, 0.85, corner) * 0.35;
    return vec4<f32>(min(toned, vec3<f32>(1.0)) * vignette, 1.0);
}
"#;

pub fn client(registrar: &mut ClientRegistrar) {
    registrar.render_pass("sepia", WGSL);
}
