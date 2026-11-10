use super::*;

#[test]
fn a_new_player_is_asked_their_name_and_one_who_has_given_it_is_not() {
    assert!(ClientSettings::default().needs_a_name());
    let chosen = ClientSettings { username_chosen: true, ..ClientSettings::default() };
    assert!(!chosen.needs_a_name(), "asked again after answering");
    // A file from before the screen: no flag, but a name typed into the
    // settings row is an answer already.
    let old: ClientSettings = toml::from_str("username = \"Ada\"").expect("an old settings file");
    assert!(!old.needs_a_name(), "a player with a name is asked for one");
    // ...and somebody who picked `player` on purpose is not asked forever.
    let picked: ClientSettings = toml::from_str("username = \"player\"\nusername_chosen = true").expect("a settings file");
    assert!(!picked.needs_a_name());
}

/// The mods folder is looked for where the game is, not where the
/// game happens to have been started from.
///
/// A bare `mods` is read against the working directory, and a game
/// launched from a shortcut, a file manager or a store client has
/// whatever working directory the launcher felt like -- usually not
/// the folder holding the executable. The symptom is the worst kind
/// there is: a mod installed correctly, in the right folder, that
/// the game never mentions and cannot be told about.
#[test]
fn the_mods_folder_is_found_beside_the_game_rather_than_beside_the_shortcut() {
    let found = resolve_mods_dir();
    assert!(
        found.is_absolute() || found == std::path::Path::new("mods"),
        "either a real location or the honest fallback, not something in between: {}",
        found.display()
    );
    // Running the tests, the repository's own `mods/` is there, so
    // this must have resolved to a real folder rather than to the
    // fallback.
    assert!(
        found.is_dir(),
        "the repository has a mods folder and this did not find it: {}",
        found.display()
    );
}

/// A moved button is still moved after the game is shut.
///
/// **The half that was missing.** `TouchLayout` had a `Default`
/// written out so RESET had somewhere to go back to, and a
/// `same_as` so a screen could tell a changed arrangement from an
/// untouched one -- and nothing ever stored one. The frame loop
/// asked for `TouchLayout::default()` outright, so the arrangement
/// could not be changed, and could not have been given a screen to
/// change it on, because there was nowhere for the answer to live.
///
/// Round-tripped through the file rather than compared in memory:
/// what broke here would break in `serde`, not in the struct.
#[test]
fn a_moved_thumb_control_survives_being_written_down() {
    let mut settings = ClientSettings::default();
    let shipped = settings.touch_layout;
    settings.touch_layout.buttons[0].inset = (0.31, 0.29);
    settings.touch_layout.buttons[0].corner = Corner::TopLeft;
    settings.touch_layout.stick.width = 0.21;

    let written = toml::to_string(&settings).expect("settings must serialise");
    let read: ClientSettings = toml::from_str(&written).expect("and parse back");

    assert!(
        !read.touch_layout.same_as(&shipped),
        "the arrangement came back as the one that shipped",
    );
    assert!(
        read.touch_layout.same_as(&settings.touch_layout),
        "the arrangement did not survive the file",
    );
}

/// A file written before any of this opens, and opens on the
/// arrangement the game shipped with.
///
/// Every player's settings file is one of these, so this is not a
/// corner case -- it is the first launch after the update.
#[test]
fn a_settings_file_with_no_arrangement_in_it_gets_the_one_that_shipped() {
    let read: ClientSettings =
        toml::from_str("username = \"кто-то\"
").expect("an old file must still parse");
    assert_eq!(read.username, "кто-то");
    assert!(
        read.touch_layout.same_as(&TouchLayout::default()),
        "an old file came back with an arrangement nobody chose",
    );
}

/// The word on the modifier is one a phone player can read.
///
/// `key_name` calls it `L SHIFT`, which names a key that glass does
/// not have a second of. See [`Emits::label`].
#[test]
fn the_modifier_button_is_labelled_for_the_glass_and_not_for_a_keyboard() {
    assert_eq!(Emits::Key(crate::platform::Key::ShiftLeft).label(), "SHIFT");
}

/// A phone in Russian names its places in Russian, and every word on
/// the glass in every language is one the font can draw. The key names
/// stay what the key is called. See [`Emits::label_in`].
#[test]
fn a_thumb_button_names_its_place_in_the_players_language() {
    use crate::platform::Key;
    use crate::ui::lang::Language;
    assert_eq!(Emits::Key(Key::KeyM).label_in(Language::Russian), "КАРТА");
    assert_eq!(Emits::Key(Key::KeyB).label_in(Language::Russian), "РЕЦЕПТЫ");
    assert_eq!(Emits::Key(Key::KeyI).label_in(Language::English), Emits::Key(Key::KeyI).label());
    assert_eq!(Emits::Key(Key::ShiftLeft).label_in(Language::Russian), "SHIFT");
    for language in Language::ALL.iter().copied() {
        for emits in [Emits::Mine, Emits::Place, Emits::More, Emits::Act, Emits::Guard]
            .into_iter()
            .chain([Key::Escape, Key::Enter, Key::Space, Key::KeyI, Key::KeyM, Key::KeyB, Key::ShiftLeft].map(Emits::Key))
        {
            use crate::platform::touch::ActOnGlass;
            for act in [ActOnGlass::Either, ActOnGlass::Bow, ActOnGlass::Uproot] {
                let word = emits.label_as(act, language);
                assert!(!word.is_empty(), "{emits:?} as {act:?} says nothing in {language:?}");
                for c in word.chars() {
                    assert!(crate::engine::texture::GLYPHS.contains(c), "{c:?} of {word:?} is not in the font");
                }
            }
        }
    }
}

#[test]
fn the_background_scene_is_stored_by_name_and_survives_sanitising() {
    // The value goes on the settings screen as well as into the
    // file, so it has to be a word in both places -- an earlier
    // version of this row held a block *id* stringified, and a
    // fresh install showed a numeral where a word goes.
    let fresh = ClientSettings::default();
    assert_eq!(fresh.menu_background_scene, MENU_SCENE_ANY);
    assert_eq!(fresh.menu_background_place(), None, "random is not a place");
    // Sanitising leaves a good value alone rather than rewriting it.
    let mut same = fresh.clone();
    same.sanitize();
    assert_eq!(same.menu_background_scene, fresh.menu_background_scene);
    for place in Place::ALL {
        let mut chosen = ClientSettings {
            menu_background_scene: place.name().to_string(),
            ..Default::default()
        };
        chosen.sanitize();
        assert_eq!(chosen.menu_background_place(), Some(place));
    }
}

#[test]
fn fog_scales_with_render_distance() {
    let s = ClientSettings::default();
    let (near_start, near_end) = s.fog_range(4);
    let (far_start, far_end) = s.fog_range(12);
    assert!(far_start > near_start && far_end > near_end);
    assert!(near_start < near_end, "fog must start before it ends");
}

#[test]
fn a_nonsense_config_is_clamped_not_obeyed() {
    let mut s = ClientSettings {
        render_distance_chunks: 9999,
        fov_degrees: 0.0,
        fog_start_share: 5.0,
        mesh_budget_ms: -3.0,
        ..Default::default()
    };
    s.clamp();
    assert!(s.render_distance_chunks <= 24);
    assert!(s.fov_degrees >= 30.0);
    assert!(s.fog_start_share < 1.0, "a fog that begins where the world ends is a wall");
    let mut nan = ClientSettings { fog_start_share: f32::NAN, ..Default::default() };
    nan.clamp();
    assert!(nan.fog_start_share.is_finite());
    assert!(s.mesh_budget_ms > 0.0);
}

#[test]
fn a_settings_file_saved_before_the_last_button_still_loads_and_gains_it() {
    // The seventh thumb button arrived with the journal and the
    // eighth with the modifier that stands in for shift, and this is
    // the first launch after either: a file written with one fewer
    // must keep what the player set and grow the new one where it
    // ships -- the alternative is the whole file replaced by
    // defaults, language and keys included.
    //
    // **Against the arrangement rather than against a named key**,
    // which is what it used to do: the assertion said the last
    // button is `M`, so the day an eighth was appended a test about
    // old files went red for a reason that had nothing to do with
    // old files.
    let mut settings = ClientSettings {
        username: "old hand".to_string(),
        ..ClientSettings::default()
    };
    settings.touch_layout.buttons[0].inset = (0.3, 0.4);
    let mut value = toml::Value::try_from(&settings).expect("a value");
    value
        .get_mut("touch_layout")
        .and_then(|layout| layout.get_mut("buttons"))
        .and_then(|buttons| buttons.as_array_mut())
        .expect("the buttons are a list")
        .pop();
    let text = toml::to_string(&value).expect("written");
    let read: ClientSettings = toml::from_str(&text).expect("a six-button file must still parse");
    assert_eq!(read.username, "old hand", "the rest of the file was thrown away");
    assert_eq!(read.touch_layout.buttons[0].inset, (0.3, 0.4), "the player's arrangement was lost");
    let last = TouchLayout::BUTTONS - 1;
    assert!(
        read.touch_layout.buttons[last].same_as(&TouchLayout::default().buttons[last]),
        "the new button did not arrive where it ships"
    );
}

/// The arrangements players have on disk from the days the bow and the
/// careful dig were two buttons: nine (the dig's appended after the
/// eight), ten (the bow's and the shield's appended instead) and eleven
/// (both). Each must come out with the act button where the player put
/// it and nothing else moved -- and by position, the ten-button file
/// used to hand the shield's place to whatever sat ninth.
#[test]
fn an_arrangement_saved_with_a_bow_button_or_a_dig_up_button_or_both_reads_into_the_one_act_button() {
    let shipped = TouchLayout::default();
    let slot = |emits: Emits| shipped.buttons.iter().position(|b| b.emits == emits).expect("shipped");
    let (act, guard) = (slot(Emits::Act), slot(Emits::Guard));
    // The eight that every one of these files begins with, the first
    // moved so a positional mix-up would show: the seven that still
    // ship, and MAP where it stood, after F3 -- every file from those
    // days has it, and none of them may come out with it.
    // RECIPES is not among them: it shipped after all of these files were
    // written, and each must gain it where it ships. Nor is CROUCH, for
    // the same reason, later still.
    let book = Emits::Key(crate::platform::Key::KeyB);
    let mut seven: Vec<Placement> = shipped
        .buttons
        .iter()
        .copied()
        .filter(|b| !matches!(b.emits, Emits::Act | Emits::Guard | Emits::Crouch) && b.emits != book)
        .collect();
    assert_eq!(seven.len(), 7);
    seven[0].inset = (0.31, 0.29);
    let map = Placement { corner: Corner::TopRight, inset: (0.43, 0.13), emits: Emits::Key(crate::platform::Key::KeyM), ..shipped.buttons[0] };
    let mut eight = seven.clone();
    eight.insert(6, map);
    let dig = Placement { corner: Corner::TopRight, inset: (0.11, 0.21), emits: Emits::Act, ..shipped.buttons[act] };
    let bow = Placement { inset: (0.17, 0.13), ..shipped.buttons[act] };
    let shield = Placement { inset: (0.23, 0.19), ..shipped.buttons[guard] };
    let file = |tail: &[(Placement, &str)]| {
        let mut buttons = Vec::new();
        for (placement, name) in eight.iter().map(|b| (*b, "")).chain(tail.iter().copied()) {
            let mut entry = toml::Value::try_from(placement).expect("a placement writes");
            // Written as the old names were, not as the new one.
            if !name.is_empty() {
                entry.as_table_mut().expect("a table").insert("emits".into(), toml::Value::String(name.into()));
            }
            buttons.push(entry);
        }
        let mut value = toml::Value::try_from(ClientSettings::default()).expect("a value");
        *value.get_mut("touch_layout").and_then(|layout| layout.get_mut("buttons")).expect("the buttons") = toml::Value::Array(buttons);
        let text = toml::to_string(&value).expect("written");
        let read: ClientSettings = toml::from_str(&text).unwrap_or_else(|e| panic!("an old arrangement did not parse: {e}
{text}"));
        read.touch_layout
    };
    let everyone_else_kept = |read: &TouchLayout, which: &str| {
        assert!(read.buttons.iter().all(|b| b.emits != map.emits), "{which}: the retired MAP came back on the glass");
        for placement in &seven {
            let at = read.buttons.iter().position(|b| b.emits == placement.emits).expect("kept");
            assert!(read.buttons[at].same_as(placement), "{which}: {:?} lost its place", placement.emits);
        }
        assert_eq!(read.buttons.iter().filter(|b| b.emits == Emits::Act).count(), 1, "{which}: other than one act button");
        let at = read.buttons.iter().position(|b| b.emits == book).unwrap_or_else(|| panic!("{which}: RECIPES did not arrive"));
        assert!(read.buttons[at].same_as(&shipped.buttons[slot(book)]), "{which}: RECIPES did not arrive where it ships");
        let at = read.buttons.iter().position(|b| b.emits == Emits::Crouch).unwrap_or_else(|| panic!("{which}: CROUCH did not arrive"));
        assert!(read.buttons[at].same_as(&shipped.buttons[slot(Emits::Crouch)]), "{which}: CROUCH did not arrive where it ships");
    };

    let nine = file(&[(dig, "Uproot")]);
    everyone_else_kept(&nine, "nine");
    assert!(nine.buttons[act].same_as(&dig), "nine: the dig's place was lost");
    assert!(nine.buttons[guard].same_as(&shipped.buttons[guard]), "nine: SHIELD did not arrive where it ships");

    let ten = file(&[(bow, "Draw"), (shield, "")]);
    everyone_else_kept(&ten, "ten");
    assert!(ten.buttons[act].same_as(&bow), "ten: the bow's place was lost");
    assert!(ten.buttons[guard].same_as(&shield), "ten: the shield's place was lost");

    let eleven = file(&[(dig, "Uproot"), (bow, "Draw"), (shield, "")]);
    everyone_else_kept(&eleven, "eleven");
    assert!(eleven.buttons[act].same_as(&bow), "eleven: the act button did not keep the bow's place");
    assert!(eleven.buttons[guard].same_as(&shield), "eleven: the shield's place was lost");

    // ...and what this build writes, it reads back as it was.
    let mut now = shipped;
    now.buttons[act].inset = (0.19, 0.17);
    let settings = ClientSettings { touch_layout: now, ..ClientSettings::default() };
    let read: ClientSettings = toml::from_str(&toml::to_string(&settings).expect("written")).expect("read");
    assert!(read.touch_layout.same_as(&now));
}

#[test]
fn partial_config_keeps_defaults() {
    let parsed: ClientSettings = toml::from_str("username = \"shamkhan\"").unwrap();
    assert_eq!(parsed.username, "shamkhan");
    assert_eq!(parsed.shadow_resolution, crate::engine::shadow::RESOLUTION);
}

#[test]
fn a_settings_file_that_turned_the_fog_off_still_loads_and_the_fog_is_on_anyway() {
    // The switch went in 1.5 (the fog is always on: see `ClientSettings`,
    // under "fog"). A file written by any build before that carries the
    // key, and a file that refused to load over it would take every other
    // setting the player had with it.
    let parsed = ClientSettings::parse("fog_enabled = false\nusername = \"kept\"\n", "settings.toml");
    assert_eq!(parsed.username, "kept", "a file with the old fog key lost the rest of itself");
    let text = toml::to_string_pretty(&parsed).expect("settings should serialise");
    assert!(!text.contains("fog_enabled"), "the old key is written back out");
}

#[test]
fn every_preset_names_a_shadow_resolution_the_row_can_show() {
    for preset in crate::settings::Preset::CHOOSABLE {
        let graphics = preset.graphics();
        assert!(
            crate::settings::SHADOW_RESOLUTIONS.contains(&graphics.shadow_resolution),
            "{preset:?} asks for a {}-texel shadow map",
            graphics.shadow_resolution
        );
    }
}

/// **The shine is ULTRA's, and never a phone's** (`engine::shine`): the
/// owner's line, and a file from before the row is the frame it drew.
#[test]
fn only_ultra_turns_the_block_shine_on_and_a_phone_never_does() {
    use crate::settings::Preset;
    for preset in Preset::CHOOSABLE {
        let expected = preset == Preset::Ultra && !cfg!(target_os = "android");
        assert_eq!(preset.graphics().block_shine, expected, "{preset:?}");
    }
    assert!(!ClientSettings::default().block_shine, "a fresh file shines");
    let old: ClientSettings = toml::from_str("username = \"Ada\"").expect("a settings file from before the row");
    assert!(!old.block_shine, "a file from before the row shines");
}

fn test_world() -> crate::logic::worlds::World {
    crate::logic::worlds::World {
        name: "Test".to_string(),
        seed: Some(77),
        preset: primitive_shared::worldgen::Preset::Normal,
        zone: primitive_shared::worldgen::Zone::Temperate,
        scale: primitive_shared::worldgen::Scale::Earth,
        planet: primitive_shared::worldgen::PlanetSize::default(),
        ground_events: primitive_shared::upheaval::Frequency::Rare,
        grass: primitive_shared::meadow::Density::default(),
        commands: true,
        pages: Default::default(),
        landing: None,
        world_time: None,
        bytes: 0,
        directory: std::path::PathBuf::from("saves/test"),
        last_played: 0,
    }
}

#[test]
fn a_singleplayer_world_is_not_reachable_from_the_network() {
    // Binding 0.0.0.0 would quietly turn "playing alone" into
    // "hosting a public server".
    let server = ClientSettings::default().singleplayer_server(&test_world());
    assert!(
        server.bind_addr.starts_with("127.0.0.1:"),
        "bound to {}",
        server.bind_addr
    );
    assert!(
        server.bind_addr.ends_with(":0"),
        "should let the OS pick the port so two copies can run at once"
    );
}

#[test]
fn in_singleplayer_the_render_distance_row_is_the_distance_drawn() {
    // **A render distance of 24 that looked like ten.** The local
    // server had a view distance of its own -- LOCAL WORLD DISTANCE,
    // ten by default -- and the client draws the smaller of what it
    // asks for and what `Welcome` says is streamed. So the row read 24
    // and ten chunks were drawn. Stated as that same `min` over every
    // value the row can hold, so no second number can come back in
    // under it.
    for wanted in 1..=MAX_RENDER_DISTANCE {
        let settings = ClientSettings {
            render_distance_chunks: wanted,
            ..ClientSettings::default()
        };
        let cap = settings.singleplayer_server(&test_world()).view_distance_chunks;
        assert_eq!(
            settings.render_distance_chunks.min(cap.max(1)),
            wanted,
            "the row says {wanted} and the local server streams {cap}"
        );
    }
}

#[test]
fn a_file_with_the_old_local_world_distance_still_draws_what_its_row_says() {
    // The player's own file: 24 in the row and a leftover local
    // distance. It has to open, and the leftover has to mean nothing.
    let mut parsed: ClientSettings = toml::from_str(
        "render_distance_chunks = 24\nsingleplayer_view_distance_chunks = 10\n",
    )
    .expect("a file from before the row went must still parse");
    parsed.sanitize();
    let cap = parsed.singleplayer_server(&test_world()).view_distance_chunks;
    assert_eq!(parsed.render_distance_chunks.min(cap), 24);
}

#[test]
fn a_singleplayer_world_runs_no_plugins_and_no_anticheat() {
    let server = ClientSettings::default().singleplayer_server(&test_world());
    assert!(server.plugin_dir.is_empty());
    assert!(!server.anticheat.enabled);
}

#[test]
fn the_world_supplies_its_own_seed_and_folder() {
    // Not the client config: two worlds must keep their own terrain.
    let server = ClientSettings::default().singleplayer_server(&test_world());
    assert_eq!(server.world_seed, 77);
    assert!(server.world_dir.contains("test"));
    assert_eq!(server.server_name, "Test");
}

#[test]
fn the_world_supplies_its_own_type_as_well_as_its_seed() {
    // The other half of what a world is. A test world whose preset
    // did not reach the server is a test world that generates
    // ordinary terrain and drops the player wherever the noise puts
    // them, with a `world.toml` that still says "test".
    use primitive_shared::worldgen::Preset;
    let showcase = crate::logic::worlds::World {
        preset: Preset::Test,
        ..test_world()
    };
    let server = ClientSettings::default().singleplayer_server(&showcase);
    assert_eq!(server.world_preset, Preset::Test);
    assert_eq!(
        ClientSettings::default()
            .singleplayer_server(&test_world())
            .world_preset,
        Preset::Normal
    );
}

#[test]
fn a_world_with_no_recorded_seed_falls_back_to_the_configured_one() {
    // The layout from before worlds had metadata genuinely didn't
    // record a seed, and that default is what generated it.
    let client = ClientSettings {
        singleplayer_seed: 4242,
        ..Default::default()
    };
    let legacy = crate::logic::worlds::World {
        seed: None,
        ..test_world()
    };
    assert_eq!(client.singleplayer_server(&legacy).world_seed, 4242);
}

#[test]
fn worlds_are_saved_somewhere_of_their_own() {
    // The standalone server defaults to `world/` in the working
    // directory, and the client is normally run from the same one.
    let client = ClientSettings::default();
    let server_default = primitive_server::settings::ServerSettings::default();
    assert_ne!(client.singleplayer_world_dir, server_default.world_dir);
    assert!(!client.singleplayer_world_dir.is_empty());
}

#[test]
fn an_unknown_background_scene_falls_back_instead_of_failing() {
    // The name comes from a file a person can edit. A typo should
    // give some place or other, not an empty screen.
    let mut s = ClientSettings {
        menu_background_scene: "cheese".to_string(),
        ..Default::default()
    };
    assert_eq!(s.menu_background_place(), None);
    s.sanitize();
    assert_eq!(
        s.menu_background_scene, MENU_SCENE_ANY,
        "the file should be corrected"
    );
}

#[test]
fn a_settings_file_from_before_the_menu_had_a_world_behind_it_still_opens() {
    // **The upgrade path, and the reason this test exists.** Every
    // installed copy of the game has `menu_background_block` in its
    // file, and that row is gone: it chose which block to tile, and
    // there is no tiling any more. A file naming one has to load,
    // keep every other setting in it, and quietly land on `random`
    // -- not fail to parse and hand the player back the defaults,
    // which would silently reset their language and their key
    // bindings along with it.
    let old = r#"
username = "somebody"
menu_background = true
menu_background_block = "cobblestone"
fov_degrees = 95.0
"#;
    let mut parsed: ClientSettings = toml::from_str(old).expect("an old file must parse");
    parsed.sanitize();
    assert_eq!(parsed.username, "somebody");
    assert_eq!(parsed.fov_degrees, 95.0);
    assert!(parsed.menu_background);
    assert_eq!(parsed.menu_background_scene, MENU_SCENE_ANY);
}

#[test]
fn the_menu_opens_on_a_world_unless_the_player_turns_it_off() {
    // The switch is what a weak phone needs, and the default is
    // what the game says about itself on the first screen. It was
    // off while the backdrop was tiled wallpaper -- a legibility
    // cost that bought nothing. See `logic::menu_scene`.
    assert!(ClientSettings::default().menu_background);
}

#[test]
fn settings_edited_in_game_are_clamped_the_same_way_a_file_is() {
    // The settings screen writes these fields directly, so nonsense
    // typed into it has to be caught by the same limits.
    let mut s = ClientSettings {
        render_distance_chunks: 999,
        fov_degrees: 5.0,
        mouse_sensitivity: 100.0,
        ..Default::default()
    };
    s.sanitize();
    assert!(s.render_distance_chunks <= 24);
    assert!(s.fov_degrees >= 30.0);
    assert!(s.mouse_sensitivity <= 0.05);
}

/// The owner chose the old chart for the landing screen's planet. A new
/// player gets it; a file written before the choice says `pixels` only
/// because the field was always written out, and opens on the chart too;
/// a style somebody picked with the button is theirs and stays.
#[test]
fn the_chart_is_the_planets_default_and_an_old_file_that_never_chose_opens_on_it() {
    use crate::ui::orbit::PlanetStyle;
    assert_eq!(ClientSettings::default().planet_style, PlanetStyle::Chart, "a new player's planet is not the chart");
    let never_chose = ClientSettings::parse("planet_style = \"pixels\"", "test");
    assert_eq!(never_chose.planet_style, PlanetStyle::Chart, "a file from before the choice kept the pixels");
    let no_row_at_all = ClientSettings::parse("username = \"Ada\"", "test");
    assert_eq!(no_row_at_all.planet_style, PlanetStyle::Chart);
    let picked_hexes = ClientSettings::parse("planet_style = \"hexes\"", "test");
    assert_eq!(picked_hexes.planet_style, PlanetStyle::Hexes, "a style somebody picked was thrown away");
    let chose_pixels = ClientSettings::parse("planet_style = \"pixels\"\nplanet_style_chosen = true", "test");
    assert_eq!(chose_pixels.planet_style, PlanetStyle::Pixels, "pixels chosen with the button was overruled");
    // Written out and read back, the chart a new file got is still the chart.
    let written = toml::to_string_pretty(&never_chose).expect("settings write");
    assert_eq!(ClientSettings::parse(&written, "test").planet_style, PlanetStyle::Chart);
}

/// **Every water reflection step comes back out of the file it was written
/// to**, through the whole settings round trip -- and a file written before
/// there were four steps keeps its meaning: its `full` was the desktop's
/// default and is read as the desktop's default now (`Reflections::Screen`),
/// not as the step that draws the world twice.
#[test]
fn every_water_reflection_step_survives_the_settings_file_and_an_old_full_is_the_screen() {
    use crate::engine::water::Reflections;
    for step in Reflections::ALL {
        let settings = ClientSettings { water_reflections: step, ..ClientSettings::default() };
        let written = toml::to_string(&settings).expect("settings must serialise");
        let mut read: ClientSettings = toml::from_str(&written).expect("settings must parse");
        read.sanitize();
        let wanted = step.offered_or_below(cfg!(target_os = "android"));
        assert_eq!(read.water_reflections, wanted, "{step:?} came back as {:?}:\n{written}", read.water_reflections);
    }
    for (old, now) in [("off", Reflections::Off), ("sky", Reflections::Sky), ("full", Reflections::Screen)] {
        let read: ClientSettings = toml::from_str(&format!("water_reflections = \"{old}\"")).expect("an old file");
        assert_eq!(read.water_reflections, now, "an old file's {old:?}");
    }
    let unset: ClientSettings = toml::from_str("username = \"Ada\"").expect("a file without the row");
    assert_eq!(unset.water_reflections, Reflections::default_on(cfg!(target_os = "android")));
}

/// **The sky on a phone and the screen on a desktop**, the owner's two; a
/// phone offered nothing that breaks its pass, and every walk of the row on
/// either kind of device landing on a step that device offers -- for every
/// step a file could hold and every push of the arrows, which is the whole
/// of the row's domain.
#[test]
fn a_phone_defaults_to_the_sky_and_a_desktop_to_the_screen_and_the_row_only_walks_what_each_offers() {
    use crate::engine::water::Reflections;
    assert_eq!(Reflections::default_on(true), Reflections::Sky);
    assert_eq!(Reflections::default_on(false), Reflections::Screen);
    assert_eq!(ClientSettings::default().water_reflections, Reflections::default_on(cfg!(target_os = "android")));
    assert_eq!(Reflections::offered_on(true), &[Reflections::Off, Reflections::Sky]);
    assert_eq!(Reflections::offered_on(false), &Reflections::ALL);
    for phone in [true, false] {
        let offered = Reflections::offered_on(phone);
        assert!(offered.contains(&Reflections::default_on(phone)), "the default is not on the row");
        assert!(offered.iter().all(|step| !phone || !step.reads_the_screen()), "a phone is offered a broken pass");
        for step in Reflections::ALL {
            let held = step.offered_or_below(phone);
            assert!(offered.contains(&held) && held.level() <= step.level(), "{step:?} on a phone={phone} held at {held:?}");
            for delta in -5..=5 {
                let walked = step.step_on(delta, phone);
                assert!(offered.contains(&walked), "{step:?} {delta:+} walked off the row to {walked:?}");
                let from = offered.iter().position(|s| *s == held).unwrap() as i32;
                let to = offered.iter().position(|s| *s == walked).unwrap() as i32;
                assert_eq!(to, (from + delta).clamp(0, offered.len() as i32 - 1), "the row wrapped or skipped");
            }
        }
    }
    // The presets never ask this build for a step it does not offer.
    for preset in crate::settings::Preset::CHOOSABLE {
        let step = preset.graphics().water_reflections;
        assert!(Reflections::offered().contains(&step), "{preset:?} asks for {step:?}");
    }
}

/// **A settings file written before РАЗРЕШЕНИЕ ОТРАЖЕНИЙ loads, at the half
/// the mirror always was**, and every resolution comes back out of the file
/// it was written to: an old file that failed to parse would be every
/// setting a player ever chose thrown away by an update.
#[test]
fn an_old_settings_file_loads_with_the_mirror_at_half_and_every_resolution_survives_the_file() {
    use crate::engine::reflection::MirrorResolution;
    let old: ClientSettings = toml::from_str("username = \"Ada\"\nwater_reflections = \"world\"").expect("a file without the row");
    assert_eq!(old.mirror_resolution, MirrorResolution::Half);
    assert_eq!(ClientSettings::default().mirror_resolution, MirrorResolution::Half);
    for resolution in MirrorResolution::ALL {
        let settings = ClientSettings { mirror_resolution: resolution, ..ClientSettings::default() };
        let written = toml::to_string(&settings).expect("settings must serialise");
        let mut read: ClientSettings = toml::from_str(&written).expect("settings must parse");
        read.sanitize();
        assert_eq!(read.mirror_resolution, resolution, "{resolution:?} came back changed:\n{written}");
    }
}

// ---- the player's own buttons on the glass (`TouchLayout::custom`) ----

/// One of the player's own, pressing a binding, at a place of its own.
fn own(bind: crate::ui::keybinds::Action, inset: (f32, f32)) -> Placement {
    Placement {
        corner: Corner::BottomLeft,
        inset,
        width: 0.14,
        height: 0.14,
        shown: true,
        emits: Emits::Bound(bind),
        in_wheel: false,
    }
}

/// **A file from before the player's own buttons loads as it did**, with
/// none of them -- and a file written by a player who never added one has
/// no `custom` in it, so it is the file they had.
#[test]
fn an_old_settings_file_has_no_buttons_of_the_players_own_and_writing_none_adds_no_row() {
    let shipped = ClientSettings::default();
    let written = toml::to_string(&shipped).expect("settings must serialise");
    assert!(!written.contains("custom"), "a player with none of their own buttons has a `custom` row:\n{written}");
    let read: ClientSettings = toml::from_str(&written).expect("and parse back");
    assert_eq!(read.touch_layout.custom_count(), 0);
    assert!(read.touch_layout.same_as(&shipped.touch_layout), "an untouched arrangement came back changed");
    // A file written before this, moved buttons and all, says nothing of
    // its own: it comes back with the shipped list laid over and none added.
    let mut moved = ClientSettings::default();
    moved.touch_layout.buttons[0].inset = (0.3, 0.4);
    let written = toml::to_string(&moved).expect("settings must serialise");
    let read: ClientSettings = toml::from_str(&written).expect("an old file parses");
    assert_eq!(read.touch_layout.custom_count(), 0);
    assert_eq!(read.touch_layout.buttons[0].inset, (0.3, 0.4), "the old file's arrangement was lost");
}

/// **The player's own buttons come back after the game is shut, each with
/// its place and its binding** -- round-tripped through the file, because
/// what breaks here breaks in `serde`, not in the struct.
#[test]
fn the_players_own_buttons_survive_being_written_down_with_their_bindings_and_places() {
    use crate::ui::keybinds::Action as Bind;
    let mut settings = ClientSettings::default();
    let eat = settings.touch_layout.add_custom(own(Bind::Eat, (0.4, 0.5))).expect("room for one");
    let crouch = settings.touch_layout.add_custom(own(Bind::Rein, (0.6, 0.5))).expect("room for two");
    assert_eq!((eat, crouch), (TouchLayout::BUTTONS, TouchLayout::BUTTONS + 1), "not the first free slots after the shipped ones");
    let written = toml::to_string(&settings).expect("settings must serialise");
    assert!(written.contains("Bound = \"eat\""), "the binding is not written by its settings name:\n{written}");
    let read: ClientSettings = toml::from_str(&written).expect("and parse back");
    assert!(read.touch_layout.same_as(&settings.touch_layout), "the player's own buttons came back changed:\n{written}");
    assert_eq!(read.touch_layout.placement(crouch).emits, Emits::Bound(Bind::Rein));
}

/// **A button for a binding that is gone costs that button and nothing
/// else.** A settings file that does not parse is replaced by the defaults
/// whole -- the language, the keys, the arrangement -- and a binding can be
/// retired (`toggle_fog` and `throw` both were).
#[test]
fn a_button_for_a_retired_binding_is_passed_over_and_the_rest_of_the_file_kept() {
    let text = r#"
username = "Ada"

[[touch_layout.custom]]
corner = "BottomLeft"
inset = [0.4, 0.5]
width = 0.14
height = 0.14
shown = true
emits = { Bound = "toggle_fog" }

[[touch_layout.custom]]
corner = "BottomLeft"
inset = [0.6, 0.5]
width = 0.14
height = 0.14
shown = true
emits = { Bound = "whistle" }
"#;
    let read: ClientSettings = toml::from_str(text).expect("one unreadable button took the whole file down");
    assert_eq!(read.username, "Ada", "the rest of the file was lost");
    assert_eq!(read.touch_layout.custom_count(), 1, "the retired binding's button was kept, or the good one lost");
    assert_eq!(read.touch_layout.custom[0].emits, Emits::Bound(crate::ui::keybinds::Action::Whistle));
    assert_eq!(read.touch_layout.custom[0].inset, (0.6, 0.5));
}

/// **Eight and no more; a removed one frees its slot; a shipped button is
/// never removed** -- those are switched off, which keeps their place.
#[test]
fn adding_stops_at_the_cap_and_removing_frees_a_slot_but_never_takes_a_shipped_button() {
    use crate::ui::keybinds::Action as Bind;
    let mut layout = TouchLayout::default();
    for n in 0..TouchLayout::CUSTOM {
        assert!(layout.add_custom(own(Bind::ALL[n], (0.1 * n as f32, 0.5))).is_some(), "button {n} had no slot");
    }
    assert_eq!(layout.custom_count(), TouchLayout::CUSTOM);
    assert_eq!(layout.add_custom(own(Bind::Eat, (0.5, 0.5))), None, "a ninth button found a slot");
    for slot in 0..TouchLayout::BUTTONS {
        assert!(!layout.remove_custom(slot), "shipped slot {slot} was removed");
        assert!(layout.placement(slot).same_as(&TouchLayout::default().buttons[slot]), "removing touched shipped slot {slot}");
    }
    let third = TouchLayout::BUTTONS + 2;
    assert!(layout.remove_custom(third));
    assert!(!layout.is_custom(third), "a removed button is still in use");
    assert!(!layout.remove_custom(third), "a slot was removed twice");
    assert_eq!(layout.add_custom(own(Bind::Eat, (0.5, 0.5))), Some(third), "the freed slot was not reused");
    assert!(!layout.placement(third).in_wheel, "one of the player's own went into the wheel");
}

/// **A file from before the centre dot, the buttons' transparency, their
/// sizes and the movable gauges opens as the game shipped them**: no dot,
/// solid buttons, every button its shipped size, the panel in its corner --
/// and a file with all four set reads back exactly as it was written, with
/// nothing about the panel written while it has not been moved.
#[test]
fn an_old_file_opens_with_no_dot_solid_buttons_and_the_gauges_in_their_corner_and_a_new_one_reads_back() {
    let old: ClientSettings = toml::from_str("username = \"Ada\"").expect("a file from before the rows");
    assert!(!old.centre_dot, "an old file opened with the centre dot on");
    assert!((old.button_opacity - 1.0).abs() < 1e-6, "an old file opened with see-through buttons");
    assert_eq!(old.touch_layout.gauges, None, "an old file opened with the gauges moved");
    assert!(old.touch_layout.same_as(&TouchLayout::default()), "an old file opened with an arrangement it never had");
    let shipped = toml::to_string(&ClientSettings::default()).expect("written");
    assert!(!shipped.contains("gauges"), "the panel's place was written while it is where it ships:\n{shipped}");

    let mut settings = ClientSettings { centre_dot: true, button_opacity: 0.4, ..ClientSettings::default() };
    settings.touch_layout.buttons[2].width = 0.23;
    settings.touch_layout.buttons[2].height = 0.23;
    settings.touch_layout.gauges = Some(PanelAt { corner: Corner::BottomLeft, inset: (0.61, 0.52) });
    let read: ClientSettings = toml::from_str(&toml::to_string(&settings).expect("written")).expect("read");
    assert!(read.centre_dot, "the dot did not survive the file");
    assert!((read.button_opacity - 0.4).abs() < 1e-6, "the transparency read back as {}", read.button_opacity);
    assert!(read.touch_layout.same_as(&settings.touch_layout), "a size or the panel's place was lost in the file");

    // ...and a hand-edited opacity off either end is held to the range.
    let mut wild = ClientSettings { button_opacity: 0.0, ..ClientSettings::default() };
    wild.sanitize();
    assert!((wild.button_opacity - BUTTON_OPACITY_RANGE.0).abs() < 1e-6, "invisible buttons survived the clamp");
    let mut wild = ClientSettings { button_opacity: f32::NAN, ..ClientSettings::default() };
    wild.sanitize();
    assert!((wild.button_opacity - 1.0).abs() < 1e-6, "a NaN transparency was kept");
}
