use super::*;

#[test]
fn the_client_and_server_no_longer_share_a_filename() {
    // Regression: both binaries used "settings.toml" in the working
    // directory, so running them from the same folder meant each
    // overwrote the other's config with its own defaults.
    assert_ne!(SETTINGS_PATH, "settings.toml");
    assert_eq!(SETTINGS_PATH, "client_settings.toml");
}

#[test]
fn an_old_settings_file_still_parses() {
    // Migration path: the legacy file is read with the same parser,
    // so an upgrading player keeps their tweaks.
    let legacy = "server_addr = \"10.0.0.5:7878\"\nfov_degrees = 95.0\n";
    let parsed = ClientSettings::parse(legacy, LEGACY_SETTINGS_PATH);
    assert_eq!(parsed.server_addr, "10.0.0.5:7878");
    assert_eq!(parsed.fov_degrees, 95.0);
}

#[test]
fn a_broken_file_falls_back_instead_of_refusing_to_start() {
    let parsed = ClientSettings::parse("this is not toml {{{", SETTINGS_PATH);
    assert_eq!(parsed.server_addr, ClientSettings::default().server_addr);
}

#[test]
fn a_file_written_before_a_setting_existed_keeps_the_old_look() {
    // Every setting added later needs a `serde` default, and the
    // default has to be what the game did before it existed --
    // otherwise upgrading silently changes the picture. Leaves are
    // the case in hand: they have always been see-through.
    let old = "server_addr = \"127.0.0.1:7878\"
";
    let mut parsed = ClientSettings::parse(old, SETTINGS_PATH);
    parsed.clamp();
    assert!(
        parsed.transparent_leaves_chunks > 0,
        "upgrading turned the canopy solid"
    );
    assert!(parsed.relief_chunks > 0, "upgrading laid every stone flat");
}

#[test]
fn a_player_who_turned_the_canopy_solid_keeps_it_solid_after_the_switch_became_a_distance() {
    // `transparent_leaves = false` is what the old switch wrote. Read
    // as a default it would quietly make a weak machine's canopy
    // see-through again -- the frames it was turned off to win.
    let mut off = ClientSettings::parse("transparent_leaves = false\n", SETTINGS_PATH);
    off.clamp();
    assert_eq!(off.transparent_leaves_chunks, 0);
    let mut on = ClientSettings::parse("transparent_leaves = true\n", SETTINGS_PATH);
    on.clamp();
    assert_eq!(on.transparent_leaves_chunks, default_transparent_leaves_chunks());
    // ...and it is never written back, so it is read once.
    let text = toml::to_string_pretty(&off).expect("settings should serialise");
    assert!(!text.contains("transparent_leaves ="), "the old switch was written back:\n{text}");
}

#[test]
fn a_hand_edited_leaf_or_stone_distance_lands_on_a_stop_the_row_can_show() {
    let mut odd = ClientSettings::parse("transparent_leaves_chunks = 7\nrelief_chunks = -3\n", SETTINGS_PATH);
    odd.clamp();
    assert!(TRANSPARENT_LEAVES_STOPS.contains(&odd.transparent_leaves_chunks));
    assert_eq!(odd.relief_chunks, 0);
    let mut far = ClientSettings::parse("transparent_leaves_chunks = 2147483647\nrelief_chunks = 40\n", SETTINGS_PATH);
    far.clamp();
    // ...and no limit, which there was once and a saved file may still say, is eight.
    assert_eq!(far.transparent_leaves_chunks, 8);
    assert_eq!(far.relief_chunks, 8);
}

#[test]
// Written field by field on purpose: the point of the test is that
// *each* one round-trips, and a struct literal would silently keep
// passing when a new field is added.
#[allow(clippy::field_reassign_with_default)]
fn every_setting_survives_being_written_and_read_back() {
    // The screen edits these and the file stores them; a setting
    // that does not round-trip is one that resets itself whenever
    // the player restarts.
    // Written field by field on purpose: the point of the test is
    // that *each* one round-trips, and a struct literal would
    // silently keep passing when a new field is added.
    let mut settings = ClientSettings::default();
    settings.transparent_leaves_chunks = 3;
    settings.relief_chunks = 0;
    settings.shadows = crate::engine::shadow::Mode::Hard;
    settings.lighting = crate::engine::lighting::Quality::High;
    settings.shadow_resolution = 4096;
    settings.anisotropy = 8;
    settings.msaa = 2;
    settings.render_distance_chunks = 12;
    settings.sky_scale = 2;

    let text = toml::to_string_pretty(&settings).expect("settings should serialise");
    let parsed = ClientSettings::parse(&text, SETTINGS_PATH);
    assert_eq!(parsed.transparent_leaves_chunks, 3, "the see-through leaf distance reset itself");
    assert_eq!(parsed.relief_chunks, 0, "flat stones came back with a thickness");
    assert_eq!(parsed.shadows, crate::engine::shadow::Mode::Hard, "hard shadows came back as something else");
    assert_eq!(parsed.lighting, crate::engine::lighting::Quality::High, "the lighting step reset itself");
    assert_eq!(parsed.shadow_resolution, 4096, "the shadow resolution reset itself");
    assert_eq!(parsed.anisotropy, 8);
    assert_eq!(parsed.msaa, 2);
    assert_eq!(parsed.render_distance_chunks, 12);
    assert_eq!(parsed.sky_scale, 2);
}

/// **A settings file for each step, so a step can be measured.**
///
/// ```text
/// PRESET_FILES=C:/absolute/dir cargo test -p primitive_client --lib \
///     the_preset_files_for_measuring -- --ignored --nocapture
/// ```
///
/// The steps are a table in this file and the benchmark is a whole game
/// reading `client_settings.toml`, and the way those two meet without
/// anybody typing nineteen numbers five times is for the table to write
/// the file. Copy one over `client_settings.toml` and run
/// `PRIMITIVE_AUTOSTART=night PRIMITIVE_BENCH=60 PRIMITIVE_VSYNC=0`.
///
/// A tool rather than an assertion: what it writes is checked by
/// `every_step_survives_being_written_down_and_read_back`, which is the
/// same round trip without the disk.
#[test]
#[ignore = "a tool: writes a settings file per preset to PRESET_FILES"]
fn the_preset_files_for_measuring() {
    let out = std::env::var("PRESET_FILES").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    for preset in Preset::CHOOSABLE {
        let mut settings = ClientSettings::default();
        settings.set_graphics(preset.graphics());
        // The conditions the measurement is taken under, and the same
        // for every step: the frame rate uncapped and the console line
        // printing. See CLAUDE.md, "vsync = true caps the frame rate
        // and hides everything".
        settings.window_width = 1920;
        settings.window_height = 1080;
        settings.vsync = false;
        settings.fullscreen = false;
        settings.debug_overlay_on_start = true;
        settings.sanitize();
        assert_eq!(Preset::of(&settings), preset, "the file would not be the step it claims to be");
        let name = format!("{out}/client_settings.{preset:?}.toml").to_lowercase();
        std::fs::write(&name, toml::to_string_pretty(&settings).expect("serialise")).expect("write");
        println!("{name}");
    }
}

/// **The row must be invisible on the day it ships.**
///
/// A preset that named no step for the settings a player already has
/// would greet every one of them with СВОЙ -- which is true, and useless,
/// and looks like the row is broken. So the two middle steps are the two
/// defaults the game ships, field for field: MEDIUM on a desktop, LOW on
/// a phone. Read `Preset::graphics` if this goes red; it is the table
/// that has drifted from `ClientSettings::default`, or the default that
/// has moved without the table.
#[test]
fn the_two_middle_steps_are_the_defaults_this_machine_already_had() {
    let shipped = Preset::of(&ClientSettings::default());
    assert_ne!(shipped, Preset::Custom, "a fresh install is on no named set at all");
    let wanted = if cfg!(target_os = "android") { Preset::Low } else { Preset::Medium };
    assert_eq!(shipped, wanted, "this machine's defaults are not the step they are meant to be");
    assert_eq!(Preset::shipped(), shipped, "the row would step out of СВОЙ onto a different set from the one that shipped");
    // ...and the *other* middle step is the other platform's, which is
    // the half of the claim this machine cannot check by running: the
    // five fields below are every one the two defaults differ in, so if
    // one of them stops differing the two steps have quietly become one.
    let (low, medium) = (Preset::Low.graphics(), Preset::Medium.graphics());
    assert_eq!(
        (low.resolution_scale.is_none(), low.msaa, low.anisotropy, low.block_shade),
        (true, 1, 1, false),
        "LOW is no longer the phone's default"
    );
    assert_eq!((medium.resolution_scale, medium.msaa, medium.anisotropy, medium.block_shade), (Some(1.0), 4, 4, true), "MEDIUM is no longer the desktop's default");
}

#[test]
fn every_step_is_a_different_picture_from_the_one_beside_it() {
    // Named lists are cheap to write and easy to write twice over; two
    // steps that differ in nothing are a menu offering the player a
    // choice that does nothing.
    for (at, preset) in Preset::CHOOSABLE.iter().enumerate() {
        for other in &Preset::CHOOSABLE[at + 1..] {
            assert_ne!(preset.graphics(), other.graphics(), "{preset:?} and {other:?} are the same set of settings");
        }
    }
    // And the order is the order the row walks: pressing right never
    // asks for less world or a coarser sky.
    for pair in Preset::CHOOSABLE.windows(2) {
        let (cheap, dear) = (pair[0].graphics(), pair[1].graphics());
        assert!(cheap.render_distance_chunks <= dear.render_distance_chunks, "{:?} draws more world than {:?}", pair[0], pair[1]);
        assert!(cheap.sky_scale >= dear.sky_scale, "{:?} draws a finer sky than {:?}", pair[0], pair[1]);
        assert!(cheap.detail_distance <= dear.detail_distance, "{:?} draws tufts further than {:?}", pair[0], pair[1]);
        assert!(
            cheap.grass_reach.fade_line() <= dear.grass_reach.fade_line(),
            "{:?} draws a thicker meadow than {:?}",
            pair[0],
            pair[1]
        );
    }
}

#[test]
#[allow(clippy::field_reassign_with_default)]
fn a_set_writes_every_graphics_row_and_touches_nothing_else() {
    // A screen the player has already arranged to their taste: none of
    // these is about how well the world is drawn, and a preset that
    // muted the music or unlocked the frame rate would be a row nobody
    // dares press twice. See `settings::Graphics` for the list.
    let mut arranged = ClientSettings::default();
    arranged.username = "ingvar".to_string();
    arranged.language = crate::ui::lang::Language::Russian;
    arranged.vsync = false;
    arranged.ui_scale = 1.35;
    arranged.fov_degrees = 95.0;
    arranged.mouse_sensitivity = 0.004;
    arranged.master_volume = 0.15;
    arranged.music_volume = 0.0;
    arranged.menu_background = false;
    arranged.view_bob = 0.3;
    arranged.sanitize();
    for preset in Preset::CHOOSABLE {
        let mut trial = arranged.clone();
        trial.set_graphics(preset.graphics());
        trial.sanitize();
        assert_eq!(trial.graphics(), preset.graphics(), "{preset:?} did not survive the clamp a hand-edited file goes through");
        assert_eq!(Preset::of(&trial), preset, "{preset:?} does not read back as itself");
        assert_eq!(trial.username, arranged.username, "{preset:?} renamed the player");
        assert_eq!(trial.language, arranged.language, "{preset:?} changed the language");
        assert_eq!(trial.vsync, arranged.vsync, "{preset:?} touched vsync");
        assert_eq!(trial.ui_scale, arranged.ui_scale, "{preset:?} resized the interface");
        assert_eq!(trial.fov_degrees, arranged.fov_degrees, "{preset:?} moved the field of view");
        assert_eq!(trial.mouse_sensitivity, arranged.mouse_sensitivity, "{preset:?} changed how the view turns");
        assert_eq!((trial.master_volume, trial.music_volume), (arranged.master_volume, arranged.music_volume), "{preset:?} changed the volume");
        assert_eq!(trial.menu_background, arranged.menu_background, "{preset:?} turned the menu backdrop about");
        assert_eq!(trial.view_bob, arranged.view_bob, "{preset:?} changed how the view bobs");
        // `Keybinds` has no `PartialEq` and does not need one for this:
        // what it is written to the file as is the whole of what it is.
        assert_eq!(
            toml::to_string(&trial.keybinds).expect("keys serialise"),
            toml::to_string(&arranged.keybinds).expect("keys serialise"),
            "{preset:?} rebound a key"
        );
    }
}

#[test]
fn every_step_survives_being_written_down_and_read_back() {
    // The row is derived from the fields rather than stored, so a value
    // the file rounds or the clamp moves is a set that reads as СВОЙ the
    // next time the game opens -- with nothing at all to say why.
    for preset in Preset::CHOOSABLE {
        let mut settings = ClientSettings::default();
        settings.set_graphics(preset.graphics());
        settings.sanitize();
        let text = toml::to_string_pretty(&settings).expect("settings should serialise");
        let parsed = ClientSettings::parse(&text, SETTINGS_PATH);
        assert_eq!(Preset::of(&parsed), preset, "{preset:?} came back from the file as something else");
    }
}

#[test]
fn the_lowest_step_is_still_a_game_a_person_can_play() {
    // "наибольшее число кадров при играбельной картинке": the world is
    // visible, the water is visible, the night is still night. The first
    // two are the render distance and the fog; the third is
    // `ambient_light`, which is not a graphics field at all and which no
    // preset may therefore reach -- that is the property being pinned
    // here, because "make it cheap" and "make it bright enough to see"
    // are exactly the two things that get confused.
    let potato = Preset::Potato.graphics();
    assert!(potato.render_distance_chunks >= 3, "the world ends inside the player's own build");
    assert!(potato.resolution_scale.is_some_and(|scale| scale >= RESOLUTION_SCALES[0]), "the lowest step draws fewer pixels than the row can step back to");
    let mut trial = ClientSettings::default();
    let (night, boost) = (trial.ambient_light, trial.block_light_boost);
    trial.set_graphics(potato);
    assert_eq!((trial.ambient_light, trial.block_light_boost), (night, boost), "the lowest step turned the lights up");
}

#[test]
fn shadows_are_off_until_the_player_asks_for_them() {
    // Both roads to a settings struct: a fresh install, and a file
    // from before the line existed. Either one arriving with shadows
    // on would hand every player a second terrain pass they did not
    // choose.
    assert!(!ClientSettings::default().shadows.is_on(), "a fresh install has shadows on");
    let old = "server_addr = \"127.0.0.1:7878\"\nfov_degrees = 80.0\n";
    let parsed = ClientSettings::parse(old, SETTINGS_PATH);
    assert!(!parsed.shadows.is_on(), "a file written before the setting opened with shadows on");
}

#[test]
fn a_file_from_when_shadows_were_a_switch_opens_with_the_shadows_it_had() {
    // `shadows = true` was the soft shadows, the only ones there were.
    // Read as anything but a step, it would be a parse error -- and a
    // parse error is every setting in the file back at its default.
    use crate::engine::shadow::Mode;
    let base = "server_addr = \"127.0.0.1:7878\"\nfov_degrees = 83.0\n";
    for (line, mode) in [("shadows = true", Mode::Soft), ("shadows = false", Mode::Off), ("shadows = \"hard\"", Mode::Hard)] {
        let parsed = ClientSettings::parse(&format!("{base}{line}\n"), SETTINGS_PATH);
        assert_eq!(parsed.shadows, mode, "`{line}` opened as {:?}", parsed.shadows);
        assert_eq!(parsed.fov_degrees, 83.0, "`{line}` threw the rest of the file away");
    }
}

#[test]
fn the_light_stays_as_it_was_until_the_player_asks_for_more() {
    // Both roads, as for the shadows: a fresh install and a file from
    // before the row. The warmer steps cost measurable frame time
    // (see `lighting::default_quality`), so neither road may arrive
    // on one.
    use crate::engine::lighting::Quality;
    assert_eq!(ClientSettings::default().lighting, Quality::Simple, "a fresh install has the warm light on");
    let parsed = ClientSettings::parse("server_addr = \"127.0.0.1:7878\"\n", SETTINGS_PATH);
    assert_eq!(parsed.lighting, Quality::Simple, "a file written before the row opened on a dearer step");
}

#[test]
fn a_file_without_a_sample_count_gets_the_platform_default() {
    // The line is new; every settings file in the world lacks it.
    let parsed = ClientSettings::parse("server_addr = \"127.0.0.1:7878\"\n", SETTINGS_PATH);
    assert_eq!(parsed.msaa, default_msaa());
    assert_eq!(parsed.msaa, if cfg!(target_os = "android") { 1 } else { 4 });
}

#[test]
fn a_phone_with_three_million_pixels_opens_drawing_about_half_of_them() {
    // The device this was measured against: 1220x2712, 3.3 Mpx.
    // The whole claim of the automatic choice is that a screen
    // nobody chose does not get to decide the frame rate.
    let scale = auto_resolution_scale(1220 * 2712);
    assert_eq!(scale, 0.7, "a 3.3 Mpx phone opened at {scale}");
    let drawn = (1220.0 * scale).floor() * (2712.0 * scale).floor();
    assert!(
        drawn / (1220.0 * 2712.0) < 0.55,
        "drawing {drawn} of 3.3 million is not half of them",
    );
}

#[test]
fn a_screen_no_bigger_than_the_game_was_developed_on_is_drawn_whole() {
    // 720p and 800p phones, and the 1280x720 this game's frame
    // times were all measured at. Scaling one of these would be
    // paying for a phone that does not need it in blur that
    // everybody sees.
    for pixels in [1280 * 720, 1280 * 800, 1600 * 900] {
        assert_eq!(auto_resolution_scale(pixels), 1.0, "at {pixels} pixels");
    }
    // A 1080p screen is a fifth over the target and is nudged by
    // about that much -- not left alone, and nowhere near the
    // bottom of the row either.
    assert_eq!(auto_resolution_scale(1920 * 1080), 0.9);
}

#[test]
fn the_automatic_choice_never_goes_below_the_lowest_step_the_row_can_show() {
    // A 4K phone, a tablet, and the absurd: the row is what a
    // player uses to undo this, and a value it cannot display is a
    // value they cannot step away from.
    for pixels in [3840 * 2160, 2960 * 1440, u32::MAX] {
        let scale = auto_resolution_scale(pixels);
        assert!(
            RESOLUTION_SCALES.contains(&scale),
            "{pixels} pixels chose {scale}, which is not a step on the row",
        );
    }
    // And a window of nothing at all, which Android reports
    // mid-rotation, is not a division by zero.
    assert_eq!(auto_resolution_scale(0), 1.0);
}

#[test]
fn a_settings_file_from_before_the_resolution_row_leaves_a_desktop_at_full_size() {
    // The row is new; every settings file in the world lacks it.
    // On a desktop the missing line has to mean "all of them" --
    // a player who upgrades must not find their monitor being
    // second-guessed.
    let parsed = ClientSettings::parse("server_addr = \"127.0.0.1:7878\"\n", SETTINGS_PATH);
    assert_eq!(parsed.resolution_scale, default_resolution_scale());
    #[cfg(not(target_os = "android"))]
    assert_eq!(parsed.resolution_scale, Some(1.0));
    #[cfg(target_os = "android")]
    assert_eq!(parsed.resolution_scale, None, "a phone decides for itself");
}

#[test]
fn the_automatic_resolution_is_written_down_and_comes_back() {
    // **The step below sixty per cent is a step the row can be put on**,
    // and serde writes an absent `Option` as an absent key -- which is
    // the same file a player who has never touched the row has, and
    // therefore reads back as the platform's default. A desktop player
    // who chose AUTO got 100% back on every restart.
    let settings = ClientSettings { resolution_scale: None, ..ClientSettings::default() };
    let text = toml::to_string_pretty(&settings).expect("settings should serialise");
    assert!(text.contains("resolution_scale = \"auto\""), "the automatic choice was not written down: {text}");
    assert_eq!(ClientSettings::parse(&text, SETTINGS_PATH).resolution_scale, None, "the automatic choice did not come back");
    // ...and a number still round-trips as a number.
    let settings = ClientSettings { resolution_scale: Some(0.75), ..ClientSettings::default() };
    let text = toml::to_string_pretty(&settings).expect("settings should serialise");
    assert_eq!(ClientSettings::parse(&text, SETTINGS_PATH).resolution_scale, Some(0.75));
    // A file from before the word, and one with a whole number or a
    // typo in it: the first two are what they say, the third is the
    // platform's own answer rather than a parse error that would throw
    // the whole file away.
    assert_eq!(ClientSettings::parse("fov_degrees = 81.0\n", SETTINGS_PATH).resolution_scale, default_resolution_scale());
    assert_eq!(ClientSettings::parse("resolution_scale = 1\n", SETTINGS_PATH).resolution_scale, Some(1.0));
    let typo = ClientSettings::parse("resolution_scale = \"atuo\"\nfov_degrees = 81.0\n", SETTINGS_PATH);
    assert_eq!(typo.resolution_scale, default_resolution_scale());
    assert_eq!(typo.fov_degrees, 81.0, "a typo in one row threw the rest of the file away");
}

#[test]
fn a_hand_edited_resolution_that_is_not_a_number_does_not_reach_the_swapchain() {
    // This one multiplies a window size and the product configures
    // a swapchain: NaN pixels is a validation panic before the
    // first frame, and 5000% is a phone trying to allocate a
    // framebuffer the size of a wall.
    for (asked, got) in [("nan", 1.0), ("0.0", 0.6), ("-3.0", 0.6), ("50.0", 1.0), ("0.8", 0.8)] {
        let mut parsed =
            ClientSettings::parse(&format!("resolution_scale = {asked}\n"), SETTINGS_PATH);
        parsed.sanitize();
        assert_eq!(parsed.resolution_scale, Some(got), "resolution_scale = {asked}");
    }
}

#[test]
fn the_environment_can_ask_a_phone_for_full_resolution_or_auto_and_vsync_off() {
    let env = |pairs: &'static [(&'static str, &'static str)]| {
        move |key: &str| {
            pairs.iter().find(|(k, _)| *k == key).map(|(_, v)| v.to_string())
        }
    };
    let mut settings = ClientSettings { resolution_scale: None, vsync: true, ..Default::default() };
    settings.apply_measurement_overrides(env(&[("PRIMITIVE_RESOLUTION", "100"), ("PRIMITIVE_VSYNC", "0")]));
    assert_eq!(settings.resolution_scale, Some(1.0));
    assert!(!settings.vsync);
    settings.apply_measurement_overrides(env(&[("PRIMITIVE_RESOLUTION", "auto")]));
    assert_eq!(settings.resolution_scale, None);
    // Out of range is clamped like a hand-edited file; nonsense is
    // left alone rather than read as some number.
    settings.apply_measurement_overrides(env(&[("PRIMITIVE_RESOLUTION", "30%")]));
    assert_eq!(settings.resolution_scale, Some(0.6));
    settings.apply_measurement_overrides(env(&[("PRIMITIVE_RESOLUTION", "big"), ("PRIMITIVE_VSYNC", "yes")]));
    assert_eq!(settings.resolution_scale, Some(0.6));
    assert!(!settings.vsync);
}

#[test]
fn a_sample_count_can_be_asked_for_without_a_menu_and_is_clamped_like_the_file() {
    // The four runs that answer "what does anti-aliasing cost here"
    // have to differ in one number and nothing else -- not in a
    // settings screen having been opened between them -- and on a
    // phone the settings screen is taps nobody can send.
    let env = |value: &'static str| {
        move |key: &str| (key == "PRIMITIVE_MSAA").then(|| value.to_string())
    };
    let mut settings = ClientSettings::default();
    for (asked, got) in [("1", 1), ("2", 2), ("4", 4), ("8", 8), ("16", 8), ("3", 2)] {
        settings.apply_measurement_overrides(env(asked));
        assert_eq!(settings.msaa, got, "PRIMITIVE_MSAA={asked}");
    }
    // Nonsense is ignored rather than read as some number, the way
    // an unparseable resolution is.
    settings.apply_measurement_overrides(env("lots"));
    assert_eq!(settings.msaa, 2);
}

#[test]
fn a_sample_count_wgpu_has_no_flag_for_is_rounded_down_to_one_it_has() {
    // Only 1, 2, 4 and 8 exist as pipeline states; anything else
    // from a hand-edited file would be a validation panic before
    // the first frame.
    for (asked, got) in [(0, 1), (1, 1), (3, 2), (5, 4), (7, 4), (16, 8), (1000, 8)] {
        let mut parsed = ClientSettings::parse(&format!("msaa = {asked}\n"), SETTINGS_PATH);
        parsed.sanitize();
        assert_eq!(parsed.msaa, got, "msaa = {asked}");
    }
}
