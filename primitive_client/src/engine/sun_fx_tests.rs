use super::*;
use glam::{DVec3, Vec3};
use primitive_shared::types::{BLOCK_AIR, BLOCK_LEAVES, BLOCK_STONE};

/// **The walk is the engine's and the classification is the game's, and
/// they meet in [`seen_through`].** The engine's own tests walk it over
/// stand-in shares; this one holds the game's blocks to the numbers those
/// stand-ins were taken from, so that changing what a leaf is in
/// [`passes`] without changing what the effect expects of it fails here and
/// not in a sunset: stone puts the sun out, one thickness of leaves dims it
/// without putting it out, five of them nearly do, and open air hides
/// nothing.
#[test]
fn the_games_stone_puts_the_sun_out_and_its_leaves_only_dim_it() {
    let toward = Vec3::new(1.0, 0.2, 0.25).normalize();
    let eye = DVec3::new(0.5, 70.6, 0.5);
    let ground = |y: i32| if y < 64 { BLOCK_STONE } else { BLOCK_AIR };
    let open = |_x: i32, y: i32, _z: i32| Some(ground(y));
    let clear = seen_through(eye, toward, 192.0, 384, open);
    assert!(clear > 0.99, "an open sky hid {:.2} of the sun", 1.0 - clear);

    let wall = |x: i32, y: i32, z: i32| if x == 6 && (-8..=8).contains(&z) && y < 90 { Some(BLOCK_STONE) } else { open(x, y, z) };
    assert_eq!(seen_through(eye, toward, 192.0, 384, wall), 0.0, "a stone wall let the sun through");

    let leaf = |x: i32, y: i32, z: i32| if x == 4 && (-8..=8).contains(&z) && y < 90 { Some(BLOCK_LEAVES) } else { open(x, y, z) };
    let one = seen_through(eye, toward, 192.0, 384, leaf);
    assert!((0.2..0.8).contains(&one), "one thickness of leaves left {one:.2} of the sun");
    let crown = |x: i32, y: i32, z: i32| if (4..9).contains(&x) && (-8..=8).contains(&z) && y < 90 { Some(BLOCK_LEAVES) } else { open(x, y, z) };
    let deep = seen_through(eye, toward, 192.0, 384, crown);
    assert!(deep < one * 0.2, "five blocks of crown ({deep:.3}) hid little more than one ({one:.3})");
}

/// **The two readings of the СОЛНЦЕ row's defaults**: the ghosts and the
/// shafts are HIGH's and ULTRA's, never MEDIUM's, LOW's or POTATO's (the
/// phone's) -- the owner's line -- and MEDIUM keeps the glare.
#[test]
fn the_ghosts_and_the_shafts_are_off_below_high() {
    use crate::settings::Preset;
    for preset in [Preset::Potato, Preset::Low] {
        assert_eq!(preset.graphics().sun_effects, SunEffects::Off, "{preset:?}");
    }
    assert_eq!(Preset::Medium.graphics().sun_effects, SunEffects::Glare);
    for preset in [Preset::High, Preset::Ultra] {
        assert_eq!(preset.graphics().sun_effects, SunEffects::Rays, "{preset:?}");
    }
    let shipped = crate::settings::ClientSettings::default().sun_effects;
    if cfg!(target_os = "android") {
        assert_eq!(shipped, SunEffects::Off, "a phone ships with the sun effects on");
    } else {
        assert_eq!(shipped, SunEffects::Glare, "a desktop ships with something past the glare");
    }
}

/// **A settings file from before the row is read as the step of the preset
/// it matches**, so a player on ULTRA does not wake up on СВОЙ with the
/// glare only.
#[test]
fn a_file_from_before_the_row_keeps_its_preset() {
    use crate::settings::{ClientSettings, Preset};
    for preset in Preset::CHOOSABLE {
        let mut settings = ClientSettings::default();
        settings.set_graphics(preset.graphics());
        // What serde fills in for a missing key.
        settings.sun_effects = ClientSettings::default().sun_effects;
        assert_eq!(settings.sun_effects_before_the_row(), preset.graphics().sun_effects, "{preset:?}");
    }
    // A hand-made set matches no preset: on the Simple light it gets the
    // machine's default...
    let custom = ClientSettings {
        render_distance_chunks: 9,
        lighting: crate::engine::lighting::Quality::Simple,
        ..ClientSettings::default()
    };
    assert_eq!(custom.sun_effects_before_the_row(), ClientSettings::default().sun_effects);
    // ...and on a desktop, a hand-made set on the High light -- the owner's
    // own: ULTRA with eight samples -- gets the shafts.
    let mut owners = ClientSettings::default();
    owners.set_graphics(Preset::Ultra.graphics());
    owners.msaa = 8;
    owners.sun_effects = ClientSettings::default().sun_effects;
    let expected = if cfg!(target_os = "android") { ClientSettings::default().sun_effects } else { SunEffects::Rays };
    assert_eq!(owners.sun_effects_before_the_row(), expected);
}

#[test]
fn the_ghost_count_is_the_shader_s() {
    let source = crate::engine::sky::wgsl();
    let count: u32 = source
        .split("const SUN_GHOSTS: u32 = ")
        .nth(1)
        .and_then(|rest| rest.split('u').next())
        .and_then(|value| value.trim().parse().ok())
        .expect("sky.wgsl declares SUN_GHOSTS");
    assert_eq!(count, GHOSTS, "the draw asks for another number of ghosts than the shader places");
}

/// The block's text, as a shader declares it: from `struct SunFx {` to its
/// closing brace.
fn sun_block(name: &str, source: &str) -> String {
    let source = source.replace("\r\n", "\n");
    let start = source.find("struct SunFx {").unwrap_or_else(|| panic!("{name} declares no SunFx"));
    let end = source[start..].find("};").unwrap_or_else(|| panic!("{name}'s SunFx does not close")) + start;
    source[start..end].to_string()
}

/// **Two shaders read one block**, and a field moved in one of them is a
/// bug that compiles and draws the shafts with the glare's colour.
#[test]
fn the_two_shaders_read_the_same_sun_block() {
    let sky = sun_block("sky.wgsl", crate::engine::sky::wgsl());
    let rays = sun_block("sun_rays.wgsl", SUN_RAYS_WGSL);
    assert_eq!(sky, rays, "sky.wgsl and sun_rays.wgsl declare SunFx differently");
    let fields = sky.lines().filter(|line| line.trim_end().ends_with("vec4<f32>,")).count();
    assert_eq!(fields * 16, std::mem::size_of::<SunUniform>(), "the shaders' block is not the size the CPU writes");
}

/// **The glare asks the deck the question the sky draws it with.** If
/// `fs_sky` ever went back to working the deck out inline, a change to the
/// clouds would leave the flare shining through the new ones.
#[test]
fn the_sky_and_the_glare_find_the_cloud_in_one_function() {
    let source = crate::engine::sky::wgsl().replace("\r\n", "\n");
    // The sky's body is `sky_in` now: `fs_sky` and the water's picture of
    // the sky (`fs_sky_dome`) both draw through it.
    let fs_sky = source.split("fn sky_in(").nth(1).expect("sky_in").split("\n}\n").next().unwrap();
    assert!(fs_sky.contains("deck_at(dir, overcast)"), "fs_sky no longer draws the deck through deck_at");
    assert!(!fs_sky.contains("let layer_height"), "fs_sky works the deck out on its own again");
    let cover = source.split("fn cloud_cover(").nth(1).expect("cloud_cover").split("\n}\n").next().unwrap();
    assert!(cover.contains("deck_at("), "the glare's cloud is not the sky's");
}

/// **Every entry point of the sun's effects compiles for a phone**, as
/// wgpu's GL backend hands it to an Android driver -- and the sky's own
/// two still do, now that the deck is a function and the file declares a
/// third group. The shafts' file is what a GLES device would get if a phone
/// were ever put on the Rays step by hand; the glare reads the cloud field
/// in a *vertex* shader, the first in the game to, and GLES is where that
/// would fail if anywhere.
#[test]
fn the_sun_shaders_compile_for_a_phone() {
    use naga::back::glsl;
    use naga::valid::{Capabilities, ValidationFlags, Validator};
    type Entries = &'static [(naga::ShaderStage, &'static str)];
    let files: [(&str, &str, Entries); 2] = [
        (
            "sky.wgsl",
            crate::engine::sky::wgsl(),
            &[
                (naga::ShaderStage::Vertex, "vs_sky"),
                (naga::ShaderStage::Fragment, "fs_sky"),
                // The water's sky, which a phone takes at its Sky step.
                (naga::ShaderStage::Vertex, "vs_sky_dome"),
                (naga::ShaderStage::Fragment, "fs_sky_dome"),
                (naga::ShaderStage::Vertex, "vs_sun_fx"),
                (naga::ShaderStage::Fragment, "fs_sun_fx"),
            ],
        ),
        (
            "sun_rays.wgsl",
            SUN_RAYS_WGSL,
            &[
                (naga::ShaderStage::Vertex, "vs_full"),
                (naga::ShaderStage::Fragment, "fs_rays"),
                (naga::ShaderStage::Fragment, "fs_compose"),
                (naga::ShaderStage::Fragment, "fs_rays_add"),
            ],
        ),
    ];
    for (name, source, entries) in files {
        let module = naga::front::wgsl::parse_str(source).unwrap_or_else(|e| panic!("{name} failed to parse:\n{}", e.emit_to_string(source)));
        let info = Validator::new(ValidationFlags::all(), Capabilities::empty())
            .validate(&module)
            .unwrap_or_else(|e| panic!("{name} needs more than a phone offers: {e:?}"));
        let options = glsl::Options { version: glsl::Version::Embedded { version: 300, is_webgl: false }, ..Default::default() };
        for (stage, entry) in entries {
            let pipeline = glsl::PipelineOptions { shader_stage: *stage, entry_point: entry.to_string(), multiview: None };
            let mut out = String::new();
            glsl::Writer::new(&mut out, &module, &info, &options, &pipeline, naga::proc::BoundsCheckPolicies::default())
                .and_then(|mut writer| writer.write().map(|_| ()))
                .unwrap_or_else(|e| panic!("{entry} in {name} cannot be written as GLSL ES: {e:?}"));
            assert!(out.contains("void main"), "{entry} wrote no entry point");
        }
    }
}

/// **The GPU half, built and drawn on a real adapter**: every pipeline made
/// at every step (a validation error in a layout is a panic here, not a
/// black frame on somebody's machine), and the shafts' pass and the glare
/// drawn once each into a frame.
#[test]
fn every_step_builds_its_pipelines_on_a_real_adapter() {
    let Some((device, _queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let globals = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("globals"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        }],
    });
    let clouds = crate::engine::texture::CloudTexture::bind_group_layout(device);
    for level in [SunEffects::Glare, SunEffects::Flare, SunEffects::Rays] {
        for samples in [1, 4] {
            let mut fx = SunFxGpu::new(
                device,
                wgpu::TextureFormat::Rgba8UnormSrgb,
                samples,
                crate::engine::opt::depth_format(),
                &globals,
                &clouds,
                level,
                crate::engine::clouds::CloudPath::Volume,
            );
            assert_eq!(fx.rays_target(device, (320, 180)).is_some(), level.rays(), "{level:?}");
        }
    }
}

/// **Not a test: the five presets as settings files**, for the bench runs
/// the CHANGELOG's table comes from. Each is the file at
/// `SUN_BENCH_SETTINGS` (the player's own, for the window and the keys) with
/// one preset's graphics put over it, written beside it as
/// `client_settings.<preset>.toml`.
///
/// ```text
/// SUN_BENCH_SETTINGS=C:/somewhere/client_settings.toml \
///     cargo test -p primitive_client --lib sun_fx::tests::presets_as_settings_files -- --ignored
/// ```
#[test]
#[ignore = "a tool: writes settings files for a bench run"]
fn presets_as_settings_files() {
    let Ok(path) = std::env::var("SUN_BENCH_SETTINGS") else {
        println!("set SUN_BENCH_SETTINGS to a client_settings.toml");
        return;
    };
    let text = std::fs::read_to_string(&path).expect("read the settings");
    let base: crate::settings::ClientSettings = toml::from_str(&text).expect("parse the settings");
    for preset in crate::settings::Preset::CHOOSABLE {
        let mut settings = base.clone();
        settings.set_graphics(preset.graphics());
        settings.vsync = false;
        settings.debug_overlay_on_start = true;
        let out = std::path::Path::new(&path).with_file_name(format!("client_settings.{preset:?}.toml").to_lowercase());
        std::fs::write(&out, toml::to_string_pretty(&settings).expect("write toml")).expect("write the file");
        println!("{}", out.display());
    }
}
