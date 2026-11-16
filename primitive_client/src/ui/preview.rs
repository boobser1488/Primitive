//! Any interface screen, built by its own code and painted without a
//! graphics card -- for `ui::snapshot`.
//!
//! ## Why this is not inside `snapshot`
//!
//! The snapshot harness is `#[cfg(test)]`: it was a tool run from a test
//! binary, and nothing outside a test could reach its rasteriser. The
//! interface editor is a program, and it has to show a screen *exactly*
//! as the game draws it -- the same `Menu::build_into`, the same
//! `InventoryScreen::build`, the same skin pictures and font. So the two
//! things the editor needs from the harness live here, outside the test
//! gate, and the harness paints through them:
//!
//! * [`Canvas`] -- the quads-to-pixels rasteriser, in linear light, the
//!   way the card blends into an sRGB target (see `snapshot::ground`).
//!   Bad Engine's now (`bad_engine_ui::snapshot`, behind its `snapshot`
//!   feature); what this game hands it is [`Game`]: the letters of its
//!   own font, its map's layers and its skin's pictures.
//! * [`Shot`] / [`build`] -- each screen the editor offers, built by the
//!   screen's own code with the elements it placed recorded
//!   (`style::while_recording_places`).
//!
//! Rejected: a copy of the rasteriser in the editor crate. The harness's
//! pictures are held to the real pipeline by
//! `the_snapshot_paints_what_the_real_pipeline_paints`; a second copy
//! would be held to nothing, and an editor whose picture drifted from the
//! game's would be moving buttons on a screen nobody plays.

use crate::engine::texture::{FaceLayers, FontAtlas};
use crate::ui::hotbar::HotbarVertex;
use crate::ui::lang::Language;
use crate::ui::style::Placed;
use crate::ui::widgets::{Layout, Rect};

pub use bad_engine_ui::snapshot::{edge, from_srgb, Canvas, Pixel};
use bad_engine_ui::snapshot::{Pictures, Sampling};

/// What the rasteriser needs of this game: its letters, the map's layers
/// and the skin's pictures -- asked in that order, the map before the
/// skin, as the rasteriser always asked them.
pub struct Game {
    /// Taken once, when a picture is begun, the way a painter takes it.
    skin: crate::ui::widgets::Skin,
}

impl Game {
    /// The game's pictures, with the skin this thread is drawing in.
    pub fn pictures() -> Game {
        Game { skin: crate::ui::widgets::skin() }
    }
}

impl Pictures for Game {
    fn glyph(&self, c: char) -> crate::engine::font::Rows {
        crate::engine::font::glyph(c)
    }

    fn picture(&self, layer: u32, draw: &mut dyn FnMut(&image::RgbaImage, Sampling)) -> bool {
        if layer >= crate::ui::map_sketch::MAP_BASE {
            let layer = layer - crate::ui::map_sketch::MAP_BASE;
            crate::ui::map_sketch::held_for_pictures::with_layer(layer, |picture| {
                draw(picture, Sampling::Smooth { repeat: layer == crate::ui::map_sketch::PAPER_LAYER });
            });
            return true;
        }
        if let Some(piece) = crate::ui::widgets::piece_of(self.skin, layer) {
            draw(skin_picture(piece), Sampling::Nearest);
            return true;
        }
        false
    }
}

/// One of the interface's own pictures, decoded once for the process,
/// off the copy compiled into the binary (`embedded::TEXTURES`) -- the
/// same copy the atlas is built from.
pub fn skin_picture(piece: crate::ui::widgets::Piece) -> &'static image::RgbaImage {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<HashMap<&'static str, &'static image::RgbaImage>>> = OnceLock::new();
    let mut cache = CACHE.get_or_init(|| Mutex::new(HashMap::new())).lock().expect("the skin cache");
    cache.entry(piece.file()).or_insert_with(|| {
        let bytes = crate::embedded::texture(piece.file()).expect("the skin is compiled in");
        let image = image::load_from_memory(bytes).expect("a skin picture").to_rgba8();
        // Leaked: fifteen pictures of a few kilobytes, against handing
        // out a reference into a lock held for as long as a caller draws.
        let leaked: &'static image::RgbaImage = Box::leak(Box::new(image));
        leaked
    })
}

/// The layer numbers the editor draws with: the fixture atlas's, which
/// put the skin where `skin_picture` can find it by layer.
pub fn layers() -> FaceLayers {
    FaceLayers::empty_for_test()
}

/// The font the editor and the style audit draw with.
pub fn font() -> FontAtlas {
    FontAtlas::for_size(32, 1_000)
}

// ------------------------------------------------------------------ screens

/// A screen the editor can show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shot {
    Main,
    Worlds,
    NewWorld,
    /// The first launch's name screen.
    ChooseName,
    Settings,
    /// A page of the settings other than the first. Each is its own entry
    /// because the elements of a page exist only while it is on screen: a
    /// row on GRAPHICS is never placed while GAME is showing, and an
    /// element that is never placed is one the editor cannot select.
    SettingsPage(crate::ui::menu::SettingsTab),
    Controls,
    TouchLayout,
    Orbit,
    Pause,
    Servers,
    ServerForm,
    ServerWindow,
    Connecting,
    Credits,
    Inventory,
    Chest,
    Station,
    Chat,
    Death,
    /// The belt and the gauges' panel over the world, the way the frame
    /// draws them -- the panel is `hud.gauges`, and dragging it moves the
    /// meters (`hud::gauge_panel`).
    Hud,
    // ---- states, not screens ----
    //
    // Each of these is a screen above in the state a player finds it in
    // after some play, rather than on a first launch: a list with a name
    // too long for it, a page of the pack other than the first, the book
    // open. They are here because the overflow sweep
    // (`ui::overflow_tests`) and the before-and-after sheets walk this
    // list, and a screen in a state nobody built is a screen nobody
    // checked -- the owner's "text runs into the elements" was found in
    // exactly those states.
    /// The world list with four worlds in it, one of them named longer
    /// than any row is wide.
    WorldsFull,
    /// The server list with three servers, one with a long name and a
    /// long address.
    ServersFull,
    /// Renaming the first of those worlds.
    RenameWorld,
    /// "Delete this world?", naming the long one.
    Confirm,
    /// A connection that failed, with a reason a sentence long.
    Failed,
    /// The pack full: every square taken, three-digit counts, the
    /// longest names, and so the recipes it makes listed beside it.
    PackFull,
    /// The pack's other three pages.
    PackHealth,
    PackBackpack,
    PackLearn,
    /// The book: recipes, the map, and the operator's give page.
    JournalRecipes,
    JournalMap,
    JournalGive,
    /// Down and bleeding out, and falling asleep.
    Downed,
    Sleep,
}

impl Shot {
    pub const ALL: &'static [Shot] = &[
        Shot::Main,
        Shot::Worlds,
        Shot::NewWorld,
        Shot::ChooseName,
        Shot::Settings,
        Shot::SettingsPage(crate::ui::menu::SettingsTab::Graphics),
        Shot::SettingsPage(crate::ui::menu::SettingsTab::Light),
        Shot::SettingsPage(crate::ui::menu::SettingsTab::Detail),
        Shot::SettingsPage(crate::ui::menu::SettingsTab::Sound),
        Shot::SettingsPage(crate::ui::menu::SettingsTab::Controls),
        Shot::Controls,
        Shot::TouchLayout,
        Shot::Orbit,
        Shot::Pause,
        Shot::Servers,
        Shot::ServerForm,
        Shot::ServerWindow,
        Shot::Connecting,
        // Not in the unbranded build's editor: the screen is the authors'
        // names, and that build has none (`brand`).
        #[cfg(not(feature = "unbranded"))]
        Shot::Credits,
        Shot::Inventory,
        Shot::Chest,
        Shot::Station,
        Shot::Chat,
        Shot::Death,
        Shot::Hud,
        Shot::WorldsFull,
        Shot::ServersFull,
        Shot::RenameWorld,
        Shot::Confirm,
        Shot::Failed,
        Shot::PackFull,
        Shot::PackHealth,
        Shot::PackBackpack,
        Shot::PackLearn,
        Shot::JournalRecipes,
        Shot::JournalMap,
        Shot::JournalGive,
        Shot::Downed,
        Shot::Sleep,
    ];

    /// The screen's name in a file name: `<key>_<preset>_<language>.png`.
    /// ASCII and stable.
    pub fn key(self) -> &'static str {
        match self {
            Shot::Main => "main",
            Shot::Worlds => "worlds",
            Shot::NewWorld => "new_world",
            Shot::ChooseName => "choose_name",
            Shot::Settings => "settings",
            Shot::SettingsPage(tab) => match tab {
                crate::ui::menu::SettingsTab::Game => "settings",
                crate::ui::menu::SettingsTab::Graphics => "settings_graphics",
                crate::ui::menu::SettingsTab::Light => "settings_light",
                crate::ui::menu::SettingsTab::Detail => "settings_detail",
                crate::ui::menu::SettingsTab::Sound => "settings_sound",
                crate::ui::menu::SettingsTab::Controls => "settings_controls",
            },
            Shot::Controls => "controls",
            Shot::TouchLayout => "touch_layout",
            Shot::Orbit => "orbit",
            Shot::Pause => "pause",
            Shot::Servers => "servers",
            Shot::ServerForm => "server_form",
            Shot::ServerWindow => "server_window",
            Shot::Connecting => "connecting",
            Shot::Credits => "credits",
            Shot::Inventory => "inventory",
            Shot::Chest => "chest",
            Shot::Station => "station",
            Shot::Chat => "chat",
            Shot::Death => "death",
            Shot::Hud => "hud",
            Shot::WorldsFull => "worlds_full",
            Shot::ServersFull => "servers_full",
            Shot::RenameWorld => "rename_world",
            Shot::Confirm => "confirm",
            Shot::Failed => "failed",
            Shot::PackFull => "pack_full",
            Shot::PackHealth => "pack_health",
            Shot::PackBackpack => "pack_backpack",
            Shot::PackLearn => "pack_learn",
            Shot::JournalRecipes => "journal_recipes",
            Shot::JournalMap => "journal_map",
            Shot::JournalGive => "journal_give",
            Shot::Downed => "downed",
            Shot::Sleep => "sleep",
        }
    }
}

/// What the editor shows: the quads the screen drew, already grown the
/// way the frame loop grows it, and every element it placed, in the same
/// space as the quads.
pub struct Built {
    pub vertices: Vec<HotbarVertex>,
    pub places: Vec<Placed>,
    /// How much the frame loop multiplied the screen by about the middle
    /// of the window. A drag of `d` on the screen is `d / grow` in the
    /// sheet's units.
    pub grow: f32,
}

thread_local! {
    static NO_SCENE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Builds the rest of `body` with the menu's backdrop switched off in the
/// settings. It used to put the main menu in the middle of the glass on a
/// panel of its own; the menu is one menu now, at the left on its band
/// either way (`Menu::build_main`), and the layout sheets that picture
/// both hold that the two are the same picture.
pub fn without_scene<T>(body: impl FnOnce() -> T) -> T {
    let before = NO_SCENE.with(|cell| cell.replace(true));
    let answer = body();
    NO_SCENE.with(|cell| cell.set(before));
    answer
}

/// Builds `shot` the way the game does, at `width` x `height` with the
/// interface size `scale`, for a finger or a pointer.
pub fn build(shot: Shot, language: Language, width: u32, height: u32, scale: f32, touch: bool) -> Built {
    use crate::ui::menu::{Backdrop, Menu, MenuContext, Screen, ServerList};
    crate::ui::widgets::pretend_touch(Some(touch));
    let aspect = width as f32 / height as f32;
    let layout = Layout::for_screen(aspect, scale).with_touch(touch);
    crate::ui::inventory_screen::lay_out_for(layout);
    let font = font();
    let layers = layers();
    let settings = crate::settings::ClientSettings {
        language,
        menu_background: NO_SCENE.with(|cell| !cell.get()),
        ..Default::default()
    };
    let worlds = match shot {
        Shot::WorldsFull | Shot::RenameWorld => crate::logic::worlds::Worlds::load(some_worlds()),
        _ => crate::logic::worlds::Worlds::load(std::env::temp_dir().join("primitive-preview-no-such-folder")),
    };

    let mut grow = 1.0;
    // The HUD is grown in pieces about different points, as the frame
    // grows it, so it arrives here grown already. See `Shot::Hud`.
    let mut grown_already = false;
    let (vertices, places) = crate::ui::style::while_recording_places(|| {
        let menu_screen = match shot {
            Shot::Main => Some(Screen::Main),
            Shot::Worlds => Some(Screen::Worlds),
            Shot::NewWorld => Some(Screen::CreatingWorld),
            Shot::ChooseName => Some(Screen::ChoosingName),
            Shot::Settings | Shot::SettingsPage(_) => Some(Screen::Settings),
            Shot::Controls => Some(Screen::Controls),
            Shot::Orbit => Some(Screen::Orbit),
            Shot::Pause => Some(Screen::Paused),
            Shot::Servers => Some(Screen::Servers),
            Shot::ServerForm => Some(Screen::Editing(None)),
            Shot::Credits => Some(Screen::Credits),
            Shot::WorldsFull => Some(Screen::Worlds),
            Shot::ServersFull => Some(Screen::Servers),
            Shot::RenameWorld => Some(Screen::RenamingWorld(0)),
            Shot::Confirm => Some(Screen::Confirm {
                question: crate::ui::lang::Msg::Delete,
                detail: LONG_WORLD.to_string(),
                confirm_label: crate::ui::lang::Msg::Delete,
                action: Box::new(crate::ui::menu::Action::Back),
            }),
            Shot::Failed => Some(Screen::Failed {
                label: "a-rather-long-server-name.play.example.org:25565".to_string(),
                reason: "the server did not answer in time: the connection was refused by the remote host".to_string(),
            }),
            Shot::TouchLayout | Shot::ServerWindow | Shot::Connecting => Some(Screen::Main),
            _ => None,
        };
        if let Some(screen) = menu_screen {
            let servers = if shot == Shot::ServersFull { some_servers() } else { ServerList::default() };
            let mut menu = Menu::new(servers);
            menu.set_screen_size(width, height);
            menu.screen = screen;
            match shot {
                Shot::TouchLayout => {
                    menu.begin_arranging(crate::settings::TouchLayout::default());
                    menu.screen = Screen::TouchControls;
                }
                Shot::Connecting => menu.begin_connecting("play.example.org".to_string()),
                Shot::ServerWindow => menu.receive_form(&a_server_window()),
                Shot::SettingsPage(tab) => menu.show_settings_tab(tab),
                _ => {}
            }
            let context = MenuContext {
                version: env!("CARGO_PKG_VERSION"),
                font,
                settings: &settings,
                worlds: &worlds,
                background: Backdrop::Bare,
                layout,
            };
            let mut vertices = Vec::new();
            menu.build_into(&context, &mut vertices);
            return vertices;
        }
        match shot {
            Shot::Inventory | Shot::PackFull | Shot::PackHealth | Shot::PackBackpack | Shot::PackLearn => {
                // **A map in it**, or the editor could never select MAP:
                // the pack offers it only to a player carrying one
                // (`inventory_screen::journal_button_rect`), and a button
                // that is never on the editor's picture is a button nobody
                // can move.
                let mut pack = if shot == Shot::PackFull { a_full_pack() } else { primitive_shared::inventory::Inventory::new() };
                pack.put_in_slot(9, primitive_shared::inventory::Stack::new(primitive_shared::types::BLOCK_MAP, 1));
                let mut screen = crate::ui::inventory_screen::InventoryScreen::new();
                screen.open = true;
                screen.sync(&pack);
                screen.set_tab(match shot {
                    Shot::PackHealth => crate::ui::inventory_screen::Tab::Health,
                    Shot::PackBackpack => crate::ui::inventory_screen::Tab::Backpack,
                    Shot::PackLearn => crate::ui::inventory_screen::Tab::Learn,
                    _ => crate::ui::inventory_screen::Tab::Pack,
                });
                grow = crate::ui::inventory_screen::grow_by(layout);
                let mut v = Vec::new();
                screen.build_into(
                    font,
                    &layers,
                    &pack,
                    &primitive_shared::inventory::Equipment::new(),
                    &primitive_shared::injury::Injuries::default(),
                    &crate::ui::inventory_screen::Vitals::default(),
                    crate::ui::ladder_screen::Learning::nothing_yet(),
                    language,
                    &mut v,
                );
                v
            }
            Shot::Chest => {
                let pack = primitive_shared::inventory::Inventory::new();
                let mut chest = crate::ui::chest_screen::ChestScreen::new();
                chest.show(
                    (0, 0, 0),
                    primitive_shared::inventory::Inventory::chest(),
                    Some(primitive_shared::types::BLOCK_CHEST),
                    primitive_shared::protocol::ContainerKind::Chest,
                    None,
                    None,
                );
                grow = chest.grow_by(layout);
                let mut v = Vec::new();
                chest.build_into(font, &layers, &pack, language, &mut v);
                v
            }
            Shot::Station => {
                use primitive_shared::minigame::{tolerance, Game};
                let mut station = crate::ui::station_screen::StationScreen::new();
                station.asked_to_open();
                station.show(Game::Anvil, tolerance(None));
                let mut v = Vec::new();
                station.build_into(font, &layers, language, &mut v);
                grow = station.grow_by(layout);
                v
            }
            Shot::Hud => {
                grow = scale;
                grown_already = true;
                hud(font, aspect, scale)
            }
            Shot::JournalRecipes | Shot::JournalMap | Shot::JournalGive => {
                use crate::ui::journal::{Journal, Tab};
                let mut journal = Journal::new();
                journal.set_carries_map(true);
                journal.set_operator(true);
                journal.toggle(match shot {
                    Shot::JournalMap => Tab::Map,
                    Shot::JournalGive => Tab::Give,
                    _ => Tab::Recipes,
                });
                // A full pack and everything in it known, so the book has
                // a list down its left and a recipe open on its right --
                // an empty book is a picture of a placeholder line.
                let mut pack = a_full_pack();
                pack.put_in_slot(9, primitive_shared::inventory::Stack::new(primitive_shared::types::BLOCK_MAP, 1));
                journal.set_discovered(primitive_shared::discovery::Discovered::from_kinds(
                    pack.slots().iter().flatten().map(|stack| stack.block),
                ));
                let player = crate::ui::map_screen::PlayerMark { x: 0.0, z: 0.0, yaw: 0.6, known: true };
                let mut v = Vec::new();
                journal.build_into(font, &layers, &pack, player, aspect, language, &mut v);
                v
            }
            Shot::Downed => {
                use primitive_shared::downed::{Cause, Down};
                let down = Down::new(Cause::Bleeding);
                let mut red = crate::ui::downed::Red::default();
                for _ in 0..200 {
                    red.step(down, false, 0.6, 0.05);
                }
                let mut v = Vec::new();
                crate::ui::downed::build_into(font, down, red, language, aspect, 1.0, &mut v);
                v
            }
            Shot::Sleep => {
                let mut sleep = crate::logic::posture::Sleep::default();
                sleep.set_asleep(true);
                sleep.tick(1.0);
                let mut v = Vec::new();
                crate::ui::sleep::build_into(font, &sleep, language, aspect, 1.0, &mut v);
                v
            }
            Shot::Chat => {
                let now = std::time::Instant::now();
                let mut chat = crate::ui::chat::Chat::new();
                chat.note("Ada joined the game", now);
                chat.said("Ada", false, "the copper is in the hills past the lake", now);
                chat.said("me", true, "on my way, bringing the flint", now);
                chat.open(now);
                for c in "hello".chars() {
                    chat.type_char(c);
                }
                let mut v = Vec::new();
                chat.build_into(font, aspect, touch, language, now, &mut v);
                v
            }
            _ => {
                let mut death = crate::ui::death::DeathScreen::new();
                death.open(crate::ui::names::death_cause("fell from a great height", language).into_owned());
                for _ in 0..40 {
                    death.tick(0.05);
                }
                grow = crate::ui::death::grow_by(layout);
                let mut v = Vec::new();
                death.build_into(font, language, &mut v);
                v
            }
        }
    });
    let mut vertices = vertices;
    // Grown the way the frame loop grows these screens before drawing
    // them, and the elements with them, so a rectangle here is where the
    // element is on the glass.
    let places = if grown_already {
        // The gauges' panel is the HUD's one element, and it grows about
        // the corner `gauge_panel` answers -- the same point its quads
        // were grown about.
        let (_, anchor) = crate::ui::hud::gauge_panel(aspect, touch);
        places
            .into_iter()
            .map(|p| Placed { at: p.at.map(|r| grown_about(r, anchor, grow)), base: grown_about(p.base, anchor, grow), ..p })
            .collect()
    } else {
        crate::ui::widgets::scale_about(&mut vertices, (0.0, 0.0), grow);
        places
            .into_iter()
            .map(|p| Placed { at: p.at.map(|r| grown(r, grow)), base: grown(p.base, grow), ..p })
            .collect()
    };
    crate::ui::widgets::pretend_touch(None);
    Built { vertices, places, grow }
}

fn grown(r: Rect, by: f32) -> Rect {
    Rect::new(r.x0 * by, r.y0 * by, r.x1 * by, r.y1 * by)
}

fn grown_about(r: Rect, (ax, ay): (f32, f32), by: f32) -> Rect {
    Rect::new(ax + (r.x0 - ax) * by, ay + (r.y0 - ay) * by, ax + (r.x1 - ax) * by, ay + (r.y1 - ay) * by)
}

/// The belt and the gauges, grown as `frame::interface` grows them.
///
/// **The belt is the pack's squares and not the game's pictures**: the
/// editor has no card to sample block pictures from, and what it is for is
/// where things stand. The gauges are the game's own (`hud::build_into`),
/// every one of them up, as a body in trouble shows them.
fn hud(font: FontAtlas, aspect: f32, scale: f32) -> Vec<HotbarVertex> {
    use crate::ui::hotbar::{BOTTOM, GAP, MAX_SLOTS, PAD, SELECTED_RING, SLOT, TOP};
    use crate::ui::widgets::Painter;
    let mut p = Painter::onto(font, Vec::new());
    let total = (SLOT + GAP) * MAX_SLOTS as f32 - GAP;
    let board = Rect::new(-total / 2.0 - PAD, BOTTOM - PAD, total / 2.0 + PAD, TOP);
    p.slab(board, crate::ui::hotbar::backdrop());
    for slot in 0..MAX_SLOTS {
        let centre = crate::ui::hotbar::slot_centre(slot, MAX_SLOTS);
        let cell = Rect::new(centre - SLOT / 2.0, BOTTOM, centre + SLOT / 2.0, BOTTOM + SLOT);
        p.cell(cell, p.theme().well);
        if slot == 0 {
            p.cell_ring(cell, SELECTED_RING);
        }
    }
    let mut v = p.into_vertices();
    let body = crate::ui::hud::BodyGauges {
        temperature_c: 33.0,
        comfort: primitive_shared::body::Comfort::of(33.0),
        hydration: 0.15,
        fatigue: 0.8,
        ..crate::ui::hud::BodyGauges::default()
    };
    let mut attention = crate::ui::hud::Attention::default();
    let gauges = crate::ui::hud::build_into(
        font,
        0.2,
        false,
        0.4,
        0.15,
        body,
        &primitive_shared::inventory::Inventory::new(),
        0.0,
        crate::ui::lang::Language::English,
        None,
        &mut attention,
        std::time::Instant::now(),
        aspect,
        &mut v,
    );
    let bottom = crate::ui::widgets::anchor::BOTTOM(aspect);
    crate::ui::widgets::scale_about(&mut v[..gauges.range.start], bottom, scale);
    crate::ui::widgets::scale_about(&mut v[gauges.range.clone()], gauges.anchor, gauges.growth(scale));
    v
}

/// The world list's longest name: longer than any row is wide on a phone,
/// in every language, so the row has to shorten it.
const LONG_WORLD: &str = "A very long name for one world by the river under the hills";

/// A saves folder with four worlds in it, made once a process.
///
/// On disk because that is the only way into `Worlds` -- the list is
/// what the folder holds -- and in the temporary folder under the
/// process's number, so two test binaries do not write into each
/// other's.
fn some_worlds() -> std::path::PathBuf {
    use primitive_shared::worldgen::{Preset, Zone};
    static ROOT: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
    ROOT.get_or_init(|| {
        let root = std::env::temp_dir().join(format!("primitive-preview-worlds-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::create_dir_all(&root);
        let mut worlds = crate::logic::worlds::Worlds::load(&root);
        for (name, seed) in [(LONG_WORLD, 42u32), ("Дом у реки", 1_209_552_189), ("Highland camp", 77), ("Fresh start", 5)] {
            let _ = worlds.create_in(name, seed, Preset::Normal, Zone::Temperate);
        }
        root
    })
    .clone()
}

/// A pack with every square taken: what an evening of play leaves, made
/// worse on purpose -- three-digit counts and the longest names, because
/// text only runs over things when there is text.
fn a_full_pack() -> primitive_shared::inventory::Inventory {
    use primitive_shared::inventory::{Inventory, Stack, SLOTS};
    use primitive_shared::types::*;
    let mut pack = Inventory::new();
    pack.put_in_slot(0, Stack::worn(BLOCK_STONE_PICKAXE, 1, 61));
    pack.put_in_slot(1, Stack::worn(BLOCK_STONE_AXE, 1, 12));
    pack.put_in_slot(5, Stack::new(BLOCK_BRICK_COURSES, 999));
    pack.put_in_slot(7, Stack::new(BLOCK_PEGGED_BIRCH_PLANKS, 640));
    let filler = [BLOCK_COBBLESTONE, BLOCK_LOG, BLOCK_PLANKS, BLOCK_COAL, BLOCK_CLAY, BLOCK_FLINT, BLOCK_STICK, BLOCK_COPPER_ORE, BLOCK_SAND];
    for slot in 0..SLOTS {
        if pack.slots()[slot].is_none() {
            pack.put_in_slot(slot, Stack::new(filler[slot % filler.len()], 100 + (slot as u32 * 37) % 800));
        }
    }
    pack
}

/// Three servers, one named and addressed longer than a row.
fn some_servers() -> crate::ui::menu::ServerList {
    use crate::ui::menu::{ServerEntry, ServerList};
    let entry = |name: &str, address: &str| ServerEntry { name: name.to_string(), address: address.to_string() };
    ServerList {
        servers: vec![
            entry("The very long name of a small server run by friends in the north", "a-rather-long-server-name.play.example.org:25565"),
            entry("Home", "192.168.1.20"),
            entry("Сервер у озера", "lake.example.org"),
        ],
    }
}

fn a_server_window() -> primitive_shared::protocol::ServerMessage {
    use primitive_shared::form::{FormElement, InputKind};
    primitive_shared::protocol::ServerMessage::OpenForm {
        id: "rules".into(),
        title: "Rules".into(),
        elements: vec![
            FormElement::Text("Be kind. No griefing near the plaza.".into()),
            FormElement::Input { label: "Name".into(), kind: InputKind::Plain, value: String::new(), max_chars: 16 },
            FormElement::Checkbox { label: "I agree".into(), checked: true },
            FormElement::Button { label: "Enter".into() },
        ],
    }
}

/// The screen painted, over the snapshot harness's flat ground.
pub fn paint(built: &Built, width: u32, height: u32) -> Canvas {
    let mut canvas = Canvas::flat(width, height, [70, 78, 92]);
    canvas.paint(&built.vertices, font(), &Game::pictures());
    canvas
}

#[cfg(test)]
#[path = "preview_tests.rs"]
mod tests;
