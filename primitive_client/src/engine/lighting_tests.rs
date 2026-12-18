use super::*;

#[test]
fn simple_compiles_the_shader_it_always_compiled() {
    // Not a copy that happens to match: the same borrowed text, so
    // there is nothing a later edit to `specialise` could make differ.
    let source = include_str!("shader.wgsl");
    assert!(matches!(Quality::Simple.specialise(source), Cow::Borrowed(s) if std::ptr::eq(s, source)));
}

/// The rewrite is a text match. A shader edit that reformats the line
/// would leave every step compiling as Simple with nothing failing --
/// the setting would still move, and nothing would change.
#[test]
fn every_shader_carries_the_lighting_switch_exactly_once() {
    for (name, source) in [("shader.wgsl", include_str!("shader.wgsl")), ("sky.wgsl", crate::engine::sky::wgsl())] {
        assert_eq!(source.matches(SWITCH).count(), 1, "{name} does not carry `{SWITCH}` exactly once");
        for quality in [Quality::Balanced, Quality::Vivid, Quality::High] {
            let compiled = quality.specialise(source);
            assert!(!compiled.contains(SWITCH), "{name} at {quality:?} still says Simple");
            let wanted = format!("const LIGHTING: u32 = {}u;", quality.level());
            assert_eq!(compiled.matches(wanted.as_str()).count(), 1, "{name} at {quality:?}");
            // Vivid also turns `false` into `true`, one letter shorter.
            let vivid = if quality.is_vivid() && source.contains(VIVID_SWITCH) { VIVID_SWITCH.len() - VIVID_ON.len() } else { 0 };
            assert_eq!(compiled.len() + vivid, source.len(), "{name} at {quality:?} changed more than its switches");
        }
    }
}

/// The terrain fades into the horizon the sky draws, so the two
/// shaders must work the horizon out identically -- in every
/// direction, sunset included -- or the edge of the world is a line.
#[test]
fn the_sky_and_the_terrain_draw_the_same_horizon() {
    const FROM: &str = "// ---- the horizon, shared with sky.wgsl ----";
    const TO: &str = "// ---- end of the shared horizon ----";
    let block = |name: &str, source: &str| -> String {
        let start = source.find(FROM).unwrap_or_else(|| panic!("{name} has no shared horizon"));
        let end = source[start..].find(TO).unwrap_or_else(|| panic!("{name}'s shared horizon never ends")) + start;
        source[start..end].replace("\r\n", "\n")
    };
    let terrain = block("shader.wgsl", include_str!("shader.wgsl"));
    let sky = block("sky.wgsl", crate::engine::sky::wgsl());
    assert!(terrain.contains("fn glow_over("), "the shared block lost its function");
    assert_eq!(terrain, sky, "the sky and the terrain disagree about the horizon");
}

/// **Every face takes its share of the sun through `half_lambert`**,
/// because that function is where the night takes the beam's direction
/// away. A lambert worked out raw from the sun's direction anywhere else
/// in the terrain shader lights the world from a sun under it: after
/// sunset the walls facing where it went down were as bright as the open
/// ground, and in a forest more than twice as bright as the floor under
/// the crowns, every block edge between the two a hard line.
#[test]
fn every_face_takes_its_share_of_the_sun_through_the_one_function_that_knows_it_has_set() {
    let source = include_str!("shader.wgsl");
    let raw = "dot(normal, -globals.sun.xyz)";
    assert_eq!(source.matches(raw).count(), 1, "the sun's direction is dotted with a face normal outside `half_lambert`");
    let start = source.find("fn half_lambert(").expect("shader.wgsl has no `half_lambert`");
    let end = source[start..].find("\n}").expect("`half_lambert` never ends") + start;
    let body = &source[start..end];
    assert!(body.contains(raw), "`half_lambert` does not work out the lambert itself");
    assert!(body.contains("globals.sun.y"), "`half_lambert` no longer asks whether the sun is under the world");
}

/// **The blocks' own shade is never taken at a size it cannot be seen
/// at.**
///
/// `mottled_shade` is a hash of the cell under the fragment with no mip
/// chain: at two pixels a block it is a texture, and under one pixel a
/// block it is noise that redraws itself the moment the eye moves --
/// "при прыжке на дистанции в плоскости видны искажения", a far plain
/// boiling as a jump lifts the eye. The cure is a fade over the last
/// sizes at which it reads (`MOTTLE_FADE_FROM`), and the way to lose it
/// again is to add a second call to the hash that does not go through
/// the fade.
///
/// Stated on the text of the shader because that is where the property
/// lives: there is no CPU copy of this to test, and a picture of a
/// plain that happens not to boil is a picture and not a rule.
#[test]
fn the_blocks_own_shade_is_only_taken_where_a_block_is_bigger_than_a_pixel() {
    let source = include_str!("shader.wgsl").replace("\r\n", "\n");
    let calls: Vec<&str> = source.lines().filter(|line| line.contains("mottled_shade(") && !line.contains("fn ")).collect();
    assert_eq!(calls.len(), 1, "the blocks' own shade is worked out in more than one place: {calls:?}");
    assert!(
        calls[0].contains("mix(vec3<f32>(1.0), mottled_shade(in.shade_cell), mottle_seen)"),
        "the hash no longer fades out with the cell's size: {}",
        calls[0]
    );
    assert!(
        source.contains("let mottle_seen = 1.0 - smoothstep(MOTTLE_FADE_FROM, MOTTLE_FADE_TO, cell_px);"),
        "the fade is no longer worked out from the fragment's footprint"
    );
    // Faded out before a block is down to one pixel, and not before it
    // is down to two -- the first is where there is nothing left to
    // alias and the second is where there is still something to see.
    let value = |name: &str| {
        let at = source.find(&format!("const {name}: f32 = ")).unwrap_or_else(|| panic!("shader.wgsl has no {name}"));
        let rest = &source[at + format!("const {name}: f32 = ").len()..];
        rest[..rest.find(';').expect("a constant ends")].parse::<f32>().expect("a number")
    };
    let (from, to) = (value("MOTTLE_FADE_FROM"), value("MOTTLE_FADE_TO"));
    assert!((0.4..=0.6).contains(&from), "the fade starts at {from} blocks a pixel, not at about two pixels a block");
    assert!(to > from && to <= 2.0, "the fade ends at {to} blocks a pixel");
}

#[test]
fn the_steps_run_worst_to_best_and_each_is_its_own_number() {
    let levels: Vec<u32> = Quality::ALL.iter().map(|q| q.level()).collect();
    assert_eq!(levels, vec![0, 1, 1, 2]);
}

/// Vivid is Balanced's level and its own constant on top; a reformatted
/// `VIVID` line would compile HIGH's light as MEDIUM's with nothing red.
#[test]
fn only_the_vivid_step_compiles_the_vivid_touches_and_only_the_terrain_carries_them() {
    let terrain = include_str!("shader.wgsl");
    assert_eq!(terrain.matches(VIVID_SWITCH).count(), 1, "shader.wgsl does not carry `{VIVID_SWITCH}` exactly once");
    for quality in Quality::ALL {
        let compiled = quality.specialise(terrain);
        assert_eq!(compiled.contains(VIVID_ON), quality.is_vivid(), "{quality:?}");
    }
    assert!(!crate::engine::sky::wgsl().contains("const VIVID"), "the sky draws Vivid as Balanced");
    let sky = Quality::Vivid.specialise(crate::engine::sky::wgsl());
    assert!(sky.contains("const LIGHTING: u32 = 1u;"));
}

#[test]
fn a_step_is_written_to_the_file_by_name_and_read_back() {
    #[derive(serde::Serialize, serde::Deserialize)]
    struct Row {
        lighting: Quality,
    }
    for quality in Quality::ALL {
        let text = toml::to_string(&Row { lighting: quality }).expect("serialise");
        assert!(!text.contains(char::is_numeric), "the file says a number rather than a name: {text}");
        let back: Row = toml::from_str(&text).expect("parse");
        assert_eq!(back.lighting, quality);
    }
}

/// The owner asked for Miniature's look on HIGH and for ULTRA to stay as
/// it is: the two presets' light rows say so.
#[test]
fn the_high_preset_takes_the_vivid_light_and_ultra_keeps_its_own() {
    use crate::settings::Preset;
    assert_eq!(Preset::High.graphics().lighting, Quality::Vivid);
    assert_eq!(Preset::Ultra.graphics().lighting, Quality::High);
    for preset in [Preset::Potato, Preset::Low, Preset::Medium] {
        assert_eq!(preset.graphics().lighting, Quality::Simple, "{preset:?}");
    }
}
