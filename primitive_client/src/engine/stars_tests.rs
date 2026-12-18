use super::*;
use glam::Vec3;

// The engine's tests of the field are in `bad_engine_render`. These three
// hold the game's side of the sky to it: its sun turns the way the stars do,
// and its shader (still the game's `sky.wgsl`) reads the grid the engine
// paints and compiles for a phone.

#[test]
fn the_stars_turn_the_way_the_sun_does() {
    // The axis a star on the sky's equator turns about between two
    // close hours, seen from the equator, against the sun's. The sun's
    // circle is tilted a quarter toward the south, so its axis is
    // fourteen degrees off the true one; the sense is what this holds,
    // and the old shader had it backwards.
    let star = Vec3::X;
    let at = |hour: f32| to_world(sky_frame(hour, 3.0 + hour, 0.0), star);
    let axis = at(0.25).cross(at(0.26)).normalize();
    let sun_axis = sun_dir(0.25).cross(sun_dir(0.26)).normalize();
    assert!(axis.dot(sun_axis) > 0.9, "the stars turn about {axis}, the sun about {sun_axis}");
}

fn sun_dir(hour: f32) -> Vec3 {
    -crate::engine::sky::Sky::new(hour, 1200.0).sun_direction()
}

/// **The sky has to compile for a phone, and only a phone would find
/// out that it does not.** The seeded sky brought the shader its first
/// `textureLoad` with no sampler beside it and its first private array
/// indexed by a run-time number (the moon's rows), and GLES is where
/// both of those are rewritten the most. So the sky's fragment stage is
/// written out as GLSL ES 3.0, as wgpu's GL backend hands it to an
/// Android driver, at every lighting step.
#[test]
fn the_sky_shader_compiles_for_a_phone() {
    use naga::back::glsl;
    use naga::valid::{Capabilities, ValidationFlags, Validator};
    let source = crate::engine::sky::wgsl();
    for step in 0..3u32 {
        let text = source.replacen("const LIGHTING: u32 = 0u;", &format!("const LIGHTING: u32 = {step}u;"), 1);
        let module = naga::front::wgsl::parse_str(&text).unwrap_or_else(|e| panic!("sky.wgsl failed to parse:
{}", e.emit_to_string(&text)));
        let info = Validator::new(ValidationFlags::all(), Capabilities::empty())
            .validate(&module)
            .unwrap_or_else(|e| panic!("sky.wgsl at step {step} needs more than a phone offers: {e:?}"));
        let options = glsl::Options { version: glsl::Version::Embedded { version: 300, is_webgl: false }, ..Default::default() };
        for (stage, entry) in [(naga::ShaderStage::Vertex, "vs_sky"), (naga::ShaderStage::Fragment, "fs_sky")] {
            let pipeline = glsl::PipelineOptions { shader_stage: stage, entry_point: entry.to_string(), multiview: None };
            let mut out = String::new();
            glsl::Writer::new(&mut out, &module, &info, &options, &pipeline, naga::proc::BoundsCheckPolicies::default())
                .and_then(|mut writer| writer.write().map(|_| ()))
                .unwrap_or_else(|e| panic!("{entry} at step {step} cannot be written as GLSL ES: {e:?}"));
            assert!(out.contains("void main"), "{entry} wrote no entry point");
        }
    }
}

#[test]
fn the_star_grid_is_the_shader_s_grid() {
    let source = crate::engine::sky::wgsl();
    let grid: f32 = source
        .split("const STAR_GRID: f32 = ")
        .nth(1)
        .and_then(|rest| rest.split(';').next())
        .and_then(|value| value.trim().parse().ok())
        .expect("sky.wgsl declares STAR_GRID");
    assert_eq!(grid, STAR_GRID as f32, "the picture is painted on another grid than the shader reads");
}
