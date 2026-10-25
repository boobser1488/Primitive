use super::*;
use crate::ui::widgets::Rect;

/// **The game's tests draw in the engine's sheet, so it has to be the
/// game's.** Nothing hands `DEFAULT_SHEET` over in a test binary -- that
/// is `start`'s first line, and a test never reaches it -- so every screen
/// a test lays out or a golden frame pictures is drawn with the sheet Bad
/// Engine carries (`engine/bad_engine_ui/src/style.toml`). A change to the
/// look made in `assets/ui/style.toml` and not there would leave the suite
/// checking a different game from the one that ships; this is where that
/// goes red.
#[test]
fn the_engine_draws_the_tests_in_the_sheet_the_game_ships() {
    let ours = Style::parse(DEFAULT_SHEET).expect("the game's sheet parses");
    let engines = Style::parse(ENGINE_SHEET).expect("the engine's sheet parses");
    assert_eq!(
        ours, engines,
        "assets/ui/style.toml and engine/bad_engine_ui/src/style.toml say different things: \
         the game draws with the first and its tests with the second -- change both"
    );
}

#[test]
fn the_world_constant_is_the_material_the_sheet_ships() {
    // `widgets::WORLD` stands in for the sheet where a colour is needed
    // as a constant; a sheet moved to another material without it is a
    // belt of one material under screens of another.
    let shipped = Style::parse(DEFAULT_SHEET).expect("the sheet").material(Surface::World).theme();
    assert_eq!(shipped.panel, crate::ui::widgets::WORLD.panel);
    assert_eq!(shipped.well, crate::ui::widgets::WELL);
    assert_eq!(shipped.tray, crate::ui::widgets::TRAY);
}

#[test]
fn every_screen_but_a_page_to_read_is_drawn_in_one_material() {
    // The owner's ask was one interface, not a menu in one material, the
    // pack in another and the settings in a third.
    let sheet = Style::parse(DEFAULT_SHEET).expect("the sheet");
    for surface in [Surface::Menu, Surface::Bag, Surface::System] {
        assert_eq!(sheet.material(surface), sheet.material(Surface::World), "{surface:?}");
    }
}

#[test]
fn the_built_in_sheet_parses_and_names_every_role() {
    let sheet = Style::parse(DEFAULT_SHEET).expect("parses");
    assert!(sheet.size(Text::Title) > sheet.size(Text::Body), "a title is bigger than body text");
    assert!(sheet.size(Text::Body) > sheet.size(Text::Note), "body text is bigger than a note");
}

#[test]
fn a_sheet_missing_a_role_is_refused_rather_than_filled_in() {
    let without = DEFAULT_SHEET.replace("heading =", "# heading =");
    assert!(Style::parse(&without).is_err());
}

#[test]
fn a_colour_survives_the_trip_through_hex() {
    for byte in [0u8, 1, 40, 128, 200, 255] {
        let text = format!("#{byte:02x}{byte:02x}{byte:02x}");
        assert_eq!(to_hex(parse_hex(&text).unwrap()), text);
    }
    assert_eq!(parse_hex("#ff000080").unwrap()[3], 128.0 / 255.0);
    assert!(parse_hex("red").is_none());
}

#[test]
fn an_action_spells_a_stable_element_id() {
    assert_eq!(slug("OpenWorlds"), "open_worlds");
    assert_eq!(slug("SetLanguage(Russian)"), "set_language_russian");
    assert_eq!(slug("SelectWorld(3)"), "select_world_3");
    assert_eq!(slug("Tweak(Language, -1)"), "tweak_language_m1");
    assert_ne!(slug("Tweak(Language, -1)"), slug("Tweak(Language, 1)"), "a < and a > on one row are one id");
}

fn fixture_worlds() -> crate::logic::worlds::Worlds {
    crate::logic::worlds::Worlds::load(std::env::temp_dir().join("primitive-style-tests-no-such-folder"))
}

fn main_menu(sheet: Style, cursor: Option<(f32, f32)>) -> Option<crate::ui::menu::Action> {
    use crate::ui::menu::{Backdrop, Menu, MenuContext, Screen, ServerList};
    with_style(sheet, || {
        let settings = crate::settings::ClientSettings::default();
        let worlds = fixture_worlds();
        let ctx = MenuContext {
            version: "test",
            font: crate::engine::texture::FontAtlas::for_test(),
            settings: &settings,
            worlds: &worlds,
            background: Backdrop::Bare,
            layout: crate::ui::widgets::Layout::desktop(),
        };
        let mut menu = Menu::new(ServerList::default());
        menu.screen = Screen::Main;
        let _ = menu.build(&ctx);
        menu.set_cursor(cursor);
        menu.click()
    })
}

/// Where the main menu's first button is with no override, found by
/// sweeping the cursor across the screen.
///
/// **Across, not down the middle**: the column stands at the left now
/// (`menu::MenuColumn`), and a sweep down x = 0 found no button at all.
/// Swept rather than asked, so the test does not take the menu's word
/// for where its button is.
fn first_button_centre() -> (f32, f32) {
    let sheet = Style::parse(DEFAULT_SHEET).unwrap();
    let hits: Vec<(f32, f32)> = (0..36)
        .flat_map(|i| (0..90).map(move |j| (-1.75 + i as f32 * 0.1, 0.9 - j as f32 * 0.02)))
        .filter(|&at| main_menu(sheet.clone(), Some(at)) == Some(crate::ui::menu::Action::OpenWorlds))
        .collect();
    assert!(!hits.is_empty(), "the main menu has a button that opens the worlds");
    let (xs, ys): (Vec<f32>, Vec<f32>) = hits.into_iter().unzip();
    let middle = |v: &[f32]| (v.iter().copied().fold(f32::MAX, f32::min) + v.iter().copied().fold(f32::MIN, f32::max)) / 2.0;
    (middle(&xs), middle(&ys))
}

#[test]
fn a_button_the_sheet_moves_is_pressed_where_it_is_drawn_and_not_where_it_was() {
    let (x, y) = first_button_centre();
    let mut moved = Style::parse(DEFAULT_SHEET).unwrap();
    moved.element.insert(
        "main.open_worlds".into(),
        Override { offset: Some([0.9, 0.0]), ..Override::default() },
    );
    assert_eq!(
        main_menu(moved.clone(), Some((x + 0.9, y))),
        Some(crate::ui::menu::Action::OpenWorlds),
        "the moved button does not answer where it was moved to"
    );
    assert_eq!(main_menu(moved, Some((x, y))), None, "the moved button still answers where it used to be");

    let mut hidden = Style::parse(DEFAULT_SHEET).unwrap();
    hidden.element.insert("main.open_worlds".into(), Override { hidden: true, ..Override::default() });
    assert_eq!(main_menu(hidden, Some((x, y))), None, "a hidden button can still be pressed");
}

#[test]
fn every_surface_writes_in_the_sheets_inks() {
    for surface in [Surface::Menu, Surface::World, Surface::Reading, Surface::Bag, Surface::System] {
        let theme = theme(surface);
        let light = theme.is_light();
        assert_eq!(theme.ink, ink_on(Ink::Text, light), "{surface:?} writes body text in its own colour");
        assert_eq!(theme.ink_dim, ink_on(Ink::Faded, light), "{surface:?} has its own quiet ink");
        assert_eq!(theme.accent, ink_on(Ink::Accent, light), "{surface:?} has its own accent");
    }
}

/// **Body text at 4.5:1 on every surface of every material**, and the
/// warnings with it -- the owner asked for paper, leather and metal,
/// and a material that cannot carry its writing is a texture, not an
/// interface.
#[test]
fn every_material_carries_its_writing_at_body_contrast() {
    use crate::ui::widgets::contrast;
    for material in [Material::Paper, Material::Charcoal] {
        let theme = material.theme();
        let light = theme.is_light();
        for (role, floor) in [(Ink::Text, 4.5), (Ink::Faded, 3.0), (Ink::Accent, 4.5), (Ink::Danger, 4.5), (Ink::Good, 4.5)] {
            let ink = ink_on(role, light);
            for (name, on) in [
                ("panel", theme.panel),
                ("well", theme.well),
                ("row", theme.row),
                ("tray", theme.tray),
                ("field", theme.field),
                ("button", theme.button),
            ] {
                // A quiet line and a coloured one are never written on a
                // pressed or a hovered button: `ink` is.
                if role != Ink::Text && name.starts_with("button") {
                    continue;
                }
                let ratio = contrast(ink, on);
                assert!(ratio >= floor, "{material:?}: {role:?} on {name} is {ratio:.2}:1, under {floor}:1");
            }
        }
    }
}

#[test]
fn a_painter_on_paper_writes_body_text_dark_and_the_next_screen_starts_afresh() {
    use crate::ui::widgets::{Painter, Theme};
    let font = crate::engine::texture::FontAtlas::for_test();
    let paper = Painter::onto_themed(font, Vec::new(), Theme::PAPER);
    assert_eq!(crate::ui::widgets::ink::text(), ink_on(Ink::Text, true));
    drop(paper);
    let _hud = Painter::onto(font, Vec::new());
    assert_eq!(crate::ui::widgets::ink::text(), ink_on(Ink::Text, false), "the paper's ink leaked into the next screen");
}

/// The biggest text on a screen, which on a panel is its title.
fn largest(written: &[crate::ui::widgets::Written]) -> f32 {
    written.iter().map(|w| w.scale).fold(0.0, f32::max)
}

#[test]
fn a_panel_names_itself_in_the_one_title_size_on_the_pack_a_chest_and_a_station() {
    use crate::engine::texture::{FaceLayers, FontAtlas};
    use crate::ui::lang::Language;
    use crate::ui::widgets::while_recording_text;
    let font = FontAtlas::for_test();
    let layers = FaceLayers::empty_for_test();
    let pack = primitive_shared::inventory::Inventory::new();
    let title = size(Text::Title);

    let (_, written) = while_recording_text(|| {
        let mut screen = crate::ui::inventory_screen::InventoryScreen::new();
        screen.open = true;
        screen.sync(&pack);
        screen.build(font, &layers, &pack, 1.0, Language::English)
    });
    assert_eq!(largest(&written), title, "the pack");

    let (_, written) = while_recording_text(|| {
        let mut chest = crate::ui::chest_screen::ChestScreen::new();
        chest.show(
            (0, 0, 0),
            primitive_shared::inventory::Inventory::chest(),
            Some(primitive_shared::types::BLOCK_CHEST),
            primitive_shared::protocol::ContainerKind::Chest,
            None,
            None,
        );
        chest.build(font, &layers, &pack, Language::English)
    });
    assert_eq!(largest(&written), title, "a chest");

    let (_, written) = while_recording_text(|| {
        use primitive_shared::minigame::{tolerance, Game};
        let mut station = crate::ui::station_screen::StationScreen::new();
        station.asked_to_open();
        station.show(Game::Anvil, tolerance(None));
        let mut v = Vec::new();
        station.build_into(font, &layers, Language::English, &mut v);
        v
    });
    assert_eq!(largest(&written), title, "the anvil");
}

#[test]
fn a_title_stands_the_same_height_over_its_rule_on_every_panel() {
    use crate::ui::widgets::{title_band, while_recording_text, Painter};
    let mut gaps = Vec::new();
    for panel in [Rect::new(-0.9, -0.5, 0.9, 0.6), Rect::new(-0.3, -0.2, 0.5, 0.8), Rect::new(0.1, -0.9, 1.4, 0.1)] {
        let (floor, written) = while_recording_text(|| {
            let mut p = Painter::new(crate::engine::texture::FontAtlas::for_test());
            p.panel_header(panel, "TITLE", title_band(), 0.0)
        });
        gaps.push(written[0].rect.y1 - floor);
    }
    for gap in &gaps {
        assert!((gap - gaps[0]).abs() < 1e-5, "title heights over the rule: {gaps:?}");
    }
}

#[test]
fn a_buttons_label_is_centred_within_a_pixel_at_every_window_size() {
    use crate::engine::font::CAP_HEIGHT;
    use crate::ui::widgets::{Layout, Painter, PIXEL};
    for (width, height) in [(1920.0_f32, 1080.0_f32), (1280.0, 720.0), (2400.0, 1080.0)] {
        let layout = Layout::for_screen(width / height, 1.0);
        let screen_px = height / 2.0;
        for label in ["PLAY", "ОДИНОЧНАЯ ИГРА", "Settings", "OK"] {
            let rect = Rect::centred(0.13, -0.27, layout.at(0.9), layout.at(0.105));
            let mut p = Painter::new(crate::engine::texture::FontAtlas::for_test()).with_content(layout.content());
            p.button(rect, label, false, true);
            let ink = p.theme().ink;
            let scale = crate::ui::widgets::button_label_scale(rect, label, layout.content());
            let glyphs: Vec<_> = p.into_vertices().into_iter().filter(|v| v.tint == ink).collect();
            assert!(!glyphs.is_empty(), "{label} was not written");
            let x0 = glyphs.iter().map(|v| v.position[0]).fold(f32::MAX, f32::min);
            let x1 = glyphs.iter().map(|v| v.position[0]).fold(f32::MIN, f32::max) - PIXEL * scale;
            // A glyph's quad reaches the two rows of capital marks over
            // the cap line (`font::ABOVE`); the cap line is under them.
            let top = glyphs.iter().map(|v| v.position[1]).fold(f32::MIN, f32::max)
                - PIXEL * scale * crate::engine::font::ABOVE as f32;
            let cap_centre = top - PIXEL * scale * CAP_HEIGHT as f32 / 2.0;
            let off_x = ((x0 + x1) / 2.0 - rect.centre_x()).abs() * screen_px;
            let off_y = (cap_centre - rect.centre_y()).abs() * screen_px;
            assert!(off_x < 1.0 && off_y < 1.0, "{label} at {width}x{height} is {off_x:.2} px, {off_y:.2} px off centre");
        }
    }
}

#[test]
fn a_hidden_element_is_neither_drawn_nor_placed_and_a_moved_one_moves_whole() {
    let mut sheet = Style::parse(DEFAULT_SHEET).unwrap();
    sheet.element.insert("s.gone".into(), Override { hidden: true, ..Override::default() });
    sheet.element.insert(
        "s.moved".into(),
        Override { offset: Some([0.1, -0.2]), size: Some([0.2, 0.0]), ..Override::default() },
    );
    with_style(sheet, || {
        set_scope("s");
        let rect = Rect::new(0.0, 0.0, 1.0, 0.5);
        assert_eq!(place("gone", rect), None);
        assert_eq!(place("moved", rect), Some(Rect::new(0.0, -0.2, 1.2, 0.3)));
        assert_eq!(place("other", rect), Some(rect));
        set_scope("");
    });
}
