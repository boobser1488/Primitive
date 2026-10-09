use super::*;

/// The substitution is a text match, and a rename in the shader that
/// left this behind would silently draw at the stock mip level while
/// the log said otherwise.
#[test]
fn the_shader_still_carries_every_line_a_switch_replaces() {
    let source = include_str!("shader.wgsl");
    for line in SWITCH_LINES {
        assert_eq!(
            source.matches(line).count(),
            1,
            "shader.wgsl must carry {line:?} exactly once for engine::opt::specialise"
        );
    }
}

/// Every ablation has to produce a shader that compiles, and only a
/// build with the switch set would ever find out -- on a phone, which
/// is the one place nobody can attach a debugger to. So each one is
/// substituted, parsed and validated here, whole and split.
#[test]
fn every_ablation_still_compiles() {
    use naga::valid::{Capabilities, ValidationFlags, Validator};
    let source = include_str!("shader.wgsl");
    for line in SWITCH_LINES {
        // A switch that is on in the file (`GROUND_LOOK`, a setting
        // that ships on) flips the other way.
        let flipped = if line.contains("bool = true") {
            line.replace("bool = true", "bool = false")
        } else {
            line.replace("bool = false", "bool = true")
                .replace("f32 = 1.0", "f32 = 32.0")
                .replace("f32 = 0.0", "f32 = -0.5")
                .replace("u32 = 2u", "u32 = 1u")
        };
        assert_ne!(flipped, line, "{line:?} has no other value to take");
        let text = source.replacen(line, &flipped, 1);
        for arrays in [1u32, 4] {
            let split = crate::engine::texture::AtlasSplit {
                per_array: crate::engine::texture::MIN_PER_ARRAY,
                arrays,
            };
            let text = split.specialise(std::borrow::Cow::Borrowed(text.as_str()));
            let module = naga::front::wgsl::parse_str(&text).unwrap_or_else(|e| {
                panic!("{flipped} in {arrays} array(s) failed to parse:\n{}", e.emit_to_string(&text))
            });
            Validator::new(ValidationFlags::all(), Capabilities::all())
                .validate(&module)
                .unwrap_or_else(|e| panic!("{flipped} in {arrays} array(s) failed validation: {e:?}"));
        }
    }
}

/// **The biased shader has to compile, and only a build with the
/// switch on would ever find out.** The bias turns one `textureSample`
/// into a `textureSampleBias`, which the atlas split then has to
/// rewrite as well (`texture::AtlasSplit::specialise`) -- and the
/// device that splits is a GLES phone, which is the one place nobody
/// can attach a debugger to. So the substituted source is parsed and
/// validated here, whole and split, at a bias the process was not
/// started with.
#[test]
fn the_shader_still_compiles_with_a_mip_bias_in_it() {
    use naga::valid::{Capabilities, ValidationFlags, Validator};
    let source = include_str!("shader.wgsl");
    for arrays in [1u32, 4] {
        let split = crate::engine::texture::AtlasSplit {
            per_array: crate::engine::texture::MIN_PER_ARRAY,
            arrays,
        };
        let text = split.specialise(specialise_at(-0.5, std::borrow::Cow::Borrowed(source)));
        assert!(text.contains("-0.5"), "the bias was not written in");
        let module = naga::front::wgsl::parse_str(&text).unwrap_or_else(|e| {
            panic!("a biased shader in {arrays} array(s) failed to parse:
{}", e.emit_to_string(&text))
        });
        Validator::new(ValidationFlags::all(), Capabilities::all())
            .validate(&module)
            .unwrap_or_else(|e| panic!("a biased shader in {arrays} array(s) failed validation: {e:?}"));
    }
}

/// **Nothing here changes what a desktop draws.**
///
/// Every switch in this module is off, or at its default, unless
/// somebody says otherwise -- and on a machine that is not a phone the
/// blocks' shade is on, which is what the game did before any of this
/// existed. So `specialise` must hand the source straight back,
/// borrowed and unrewritten. A `Cow::Owned` here means some switch has
/// acquired a default that rewrites the shader, and the first anybody
/// would know of it is a screenshot that no longer matches.
#[test]
fn a_machine_nobody_is_measuring_compiles_the_shader_as_written() {
    if cfg!(target_os = "android") {
        return; // there the shade is off by default, and on purpose
    }
    let source = include_str!("shader.wgsl");
    let out = specialise(std::borrow::Cow::Borrowed(source));
    // Which line moved, rather than "they differ": the shader is
    // three thousand lines and the answer is one of seven.
    let moved: Vec<&str> = SWITCH_LINES
        .iter()
        .copied()
        .filter(|line| !out.contains(line))
        .collect();
    assert!(
        moved.is_empty(),
        "a switch now rewrites the shader by default: {moved:?}"
    );
    assert!(
        matches!(out, std::borrow::Cow::Borrowed(_)),
        "the shader was copied without being changed"
    );
}

#[test]
fn the_section_cull_is_on_by_default_only_where_the_terrain_is_one_multi_draw() {
    assert!(section_cull_given(None, true), "a desktop with multi-draw culls by default");
    assert!(!section_cull_given(None, false), "a device that loops its draws does not, until measured");
    assert!(section_cull_given(Some(true), false), "the environment turns it on anywhere");
    assert!(!section_cull_given(Some(false), true), "the environment turns it off anywhere");
}

/// `{:?}` is what makes `-0.5` come out as `-0.5` and `-1` as `-1.0`;
/// WGSL reads the second as an integer and refuses to assign it to an
/// `f32`, which would be a shader that fails to compile on a phone
/// and nowhere else.
#[test]
fn a_whole_number_of_mip_levels_is_written_as_a_float() {
    let written = format!("const MIP_BIAS: f32 = {:?};", -1.0f32);
    assert_eq!(written, "const MIP_BIAS: f32 = -1.0;");
}
