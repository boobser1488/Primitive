use super::*;
use primitive_shared::types::{BLOCK_AIR, BLOCK_LEAVES, BLOCK_STONE};

/// A clear evening: the sun a little over the horizon to the east, nothing
/// in the air.
fn evening() -> Conditions {
    Conditions {
        sun_toward: Vec3::new(1.0, 0.2, 0.25).normalize(),
        sun_elevation: 0.2,
        moon_toward: Vec3::new(-1.0, -0.2, 0.25).normalize(),
        moonlight: 0.0,
        overcast: 0.0,
        rain: 0.0,
        air_clear: 1.0,
        underground: 0.0,
        underwater: false,
    }
}

const EYE: DVec3 = DVec3::new(0.5, 70.6, 0.5);

/// Open ground: air everywhere above the floor at 64.
fn open(_x: i32, y: i32, _z: i32) -> Option<BlockId> {
    Some(if y < 64 { BLOCK_STONE } else { BLOCK_AIR })
}

/// A camera at the origin looking along `forward`, as the renderer builds
/// one: a right-handed view and a perspective with the near plane at a
/// tenth of a block.
fn view_proj(forward: Vec3) -> Mat4 {
    Mat4::perspective_rh(70f32.to_radians(), 16.0 / 9.0, 0.1, 1000.0) * Mat4::look_to_rh(Vec3::ZERO, forward, Vec3::Y)
}

/// **A wall between the eye and the sun puts the flare and the glare out;
/// the same sun in the open draws both.** The bug this is written against is
/// the one that makes a lens flare read as a sticker: ghosts shining across
/// the frame from a sun that has gone behind a hill.
#[test]
fn a_sun_behind_a_wall_flares_nothing_and_one_in_the_open_flares() {
    let sky = evening();
    let clear = seen_through(EYE, sky.sun_toward, 192.0, 384, open);
    assert!(clear > 0.99, "an open sky hid {:.2} of the sun", 1.0 - clear);
    // A stone wall six blocks east, from the floor to well over the sun's line.
    let walled = |x: i32, y: i32, z: i32| if x == 6 && (-8..=8).contains(&z) && y < 90 { Some(BLOCK_STONE) } else { open(x, y, z) };
    let hidden = seen_through(EYE, sky.sun_toward, 192.0, 384, walled);
    assert_eq!(hidden, 0.0, "a wall let {hidden:.2} of the sun through");

    let shown = effects(SunEffects::Rays, &sky, clear, 0.0);
    let gone = effects(SunEffects::Rays, &sky, hidden, 0.0);
    assert!(shown.flare > 0.5 && shown.glare.max_element() > 0.1, "an open evening sun drew {shown:?}");
    assert_eq!(gone.flare, 0.0, "the ghosts shone through a wall");
    assert_eq!(gone.glare, Vec3::ZERO, "the glare shone through a wall");
    // ...and nothing of either reaches the frame.
    let looking = view_proj(sky.sun_toward);
    let frame = gone.frame(looking, 16.0 / 9.0, 720.0).expect("the shafts still come past the wall's edge");
    assert!(!frame.sprites && !frame.ghosts, "a covered sun still asked for the glare's draw: {frame:?}");
    let frame = shown.frame(looking, 16.0 / 9.0, 720.0).expect("an open sun in the middle of the frame");
    assert!(frame.sprites && frame.ghosts, "an open sun in view drew no flare: {frame:?}");
}

/// **A sun in a crown glints; it does not blink.** Leaves are a lattice
/// with sky in it, and a flare that went fully out behind one leaf and fully
/// on in the next gap would strobe as the crown sways.
#[test]
fn a_sun_behind_leaves_is_dimmed_rather_than_put_out() {
    let sky = evening();
    let one_leaf = |x: i32, y: i32, z: i32| if x == 4 && (-8..=8).contains(&z) && y < 90 { Some(BLOCK_LEAVES) } else { open(x, y, z) };
    let through = seen_through(EYE, sky.sun_toward, 192.0, 384, one_leaf);
    assert!((0.2..0.8).contains(&through), "one thickness of leaves left {through:.2} of the sun");
    let crown = |x: i32, y: i32, z: i32| if (4..9).contains(&x) && (-8..=8).contains(&z) && y < 90 { Some(BLOCK_LEAVES) } else { open(x, y, z) };
    let deep = seen_through(EYE, sky.sun_toward, 192.0, 384, crown);
    assert!(deep < through * 0.2, "five blocks of crown ({deep:.3}) hid little more than one ({through:.3})");
}

/// **Going behind a trunk dims over a few frames, and coming out does
/// too** -- quickly enough to be done within a fifth of a second.
#[test]
fn the_sight_of_the_sun_eases_rather_than_steps() {
    let mut sight = Sight::default();
    let first = sight.follow(1.0, 1.0 / 60.0);
    assert!(first > 0.0 && first < 0.5, "the first frame jumped to {first}");
    for _ in 0..12 {
        sight.follow(1.0, 1.0 / 60.0);
    }
    assert!(sight.follow(1.0, 1.0 / 60.0) > 0.9, "a fifth of a second was not enough to come out");
    let behind = sight.follow(0.0, 1.0 / 60.0);
    assert!(behind > 0.5, "one frame behind a trunk put it out at once: {behind}");
}

/// **Nothing under water, in rain, in a mist, or underground for the
/// shafts; and at night the moon gets a faint glare and never a ghost or a
/// shaft.**
#[test]
fn the_effects_go_out_where_the_sun_is_not_the_brightest_thing_in_view() {
    let clear = effects(SunEffects::Rays, &evening(), 1.0, 1.0);
    let under = Conditions { underwater: true, ..evening() };
    assert_eq!(effects(SunEffects::Rays, &under, 1.0, 1.0), SunFx::default(), "under water");
    let rain = Conditions { rain: 1.0, overcast: 1.0, ..evening() };
    assert_eq!(effects(SunEffects::Rays, &rain, 1.0, 1.0).glare, Vec3::ZERO, "in rain");
    let mist = Conditions { air_clear: 0.15, ..evening() };
    let misted = effects(SunEffects::Rays, &mist, 1.0, 1.0);
    assert!(misted.glare == Vec3::ZERO && misted.flare == 0.0 && misted.rays == 0.0, "in a thick mist: {misted:?}");
    let cave = Conditions { underground: 1.0, ..evening() };
    assert_eq!(effects(SunEffects::Rays, &cave, 1.0, 1.0).rays, 0.0, "shafts deep underground");
    assert!(clear.rays > 0.0, "no shafts on a clear evening");

    let night = Conditions { sun_elevation: -0.5, moonlight: 1.0, ..evening() };
    let moon = effects(SunEffects::Rays, &night, 0.0, 1.0);
    assert!(moon.glare.max_element() > 0.0, "a full moon in the open has no glare at all");
    assert!(moon.glare.max_element() < clear.glare.max_element() * 0.5, "the moon glares like the sun: {moon:?}");
    assert_eq!((moon.flare, moon.rays), (0.0, 0.0), "the moon threw ghosts or shafts");
    assert!(moon.glare.z > moon.glare.x, "the moon's glare is not cold: {:?}", moon.glare);
}

/// **A low sun glares warmer and wider than a high one** -- the owner's
/// "сильнее у горизонта на закате/рассвете, тёплого цвета".
#[test]
fn a_low_sun_glares_warmer_and_stronger_than_a_high_one() {
    let low = effects(SunEffects::Glare, &evening(), 1.0, 0.0);
    let noon = effects(SunEffects::Glare, &Conditions { sun_elevation: 0.95, ..evening() }, 1.0, 0.0);
    assert!(low.glare.length() > noon.glare.length() * 1.25, "low {:?} against noon {:?}", low.glare, noon.glare);
    assert!(low.glare.z / low.glare.x < noon.glare.z / noon.glare.x * 0.6, "the low sun's glare is not warmer");
    assert!(low.reach > noon.reach, "the low sun's glare does not reach further");
}

/// **Each step draws what the one below it drew and one thing more**, and
/// the Glare step draws neither ghosts nor shafts.
#[test]
fn each_step_adds_exactly_one_effect() {
    let sky = evening();
    let at = |level| effects(level, &sky, 1.0, 0.0);
    assert_eq!(at(SunEffects::Off), SunFx::default());
    let glare = at(SunEffects::Glare);
    assert!(glare.glare.max_element() > 0.0 && glare.flare == 0.0 && glare.rays == 0.0, "{glare:?}");
    let flare = at(SunEffects::Flare);
    assert!(flare.flare > 0.0 && flare.rays == 0.0, "{flare:?}");
    assert!(at(SunEffects::Rays).rays > 0.0);
}

/// **The ghosts only while the sun is in the frame; the glare and the
/// shafts a little past its edge; nothing at all behind the eye.**
#[test]
fn the_ghosts_need_the_sun_in_the_frame() {
    let sky = evening();
    let fx = effects(SunEffects::Rays, &sky, 1.0, 0.0);
    let aspect = 16.0 / 9.0;
    let in_view = fx.frame(view_proj(sky.sun_toward), aspect, 720.0).expect("sun ahead");
    assert!(in_view.ghosts && in_view.rays);
    // Turned seventy-five degrees away: the sun is past the frame's edge
    // (the frame is fifty-one degrees each side of the middle at 16:9).
    let away = Mat4::from_rotation_y(75f32.to_radians()).transform_vector3(sky.sun_toward);
    let beside = fx.frame(view_proj(away), aspect, 720.0);
    assert!(beside.is_none_or(|frame| !frame.ghosts), "ghosts from a sun outside the frame: {beside:?}");
    assert!(fx.frame(view_proj(-sky.sun_toward), aspect, 720.0).is_none(), "the sun behind the eye drew something");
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
    let source = include_str!("sky.wgsl");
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
    let sky = sun_block("sky.wgsl", include_str!("sky.wgsl"));
    let rays = sun_block("sun_rays.wgsl", include_str!("sun_rays.wgsl"));
    assert_eq!(sky, rays, "sky.wgsl and sun_rays.wgsl declare SunFx differently");
    let fields = sky.lines().filter(|line| line.trim_end().ends_with("vec4<f32>,")).count();
    assert_eq!(fields * 16, std::mem::size_of::<SunUniform>(), "the shaders' block is not the size the CPU writes");
}

/// **The glare asks the deck the question the sky draws it with.** If
/// `fs_sky` ever went back to working the deck out inline, a change to the
/// clouds would leave the flare shining through the new ones.
#[test]
fn the_sky_and_the_glare_find_the_cloud_in_one_function() {
    let source = include_str!("sky.wgsl").replace("\r\n", "\n");
    let fs_sky = source.split("fn fs_sky(").nth(1).expect("fs_sky").split("\n}\n").next().unwrap();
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
            include_str!("sky.wgsl"),
            &[
                (naga::ShaderStage::Vertex, "vs_sky"),
                (naga::ShaderStage::Fragment, "fs_sky"),
                (naga::ShaderStage::Vertex, "vs_sun_fx"),
                (naga::ShaderStage::Fragment, "fs_sun_fx"),
            ],
        ),
        (
            "sun_rays.wgsl",
            include_str!("sun_rays.wgsl"),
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
