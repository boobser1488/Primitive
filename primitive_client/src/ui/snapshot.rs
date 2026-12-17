#![cfg(test)]
//! Draws the interface into a PNG, without a graphics card.
//!
//! ## Why this exists
//!
//! Every screen in this game is built by a pure function: it takes an
//! inventory and a language and answers a list of coloured, textured
//! quads. Nothing about that needs a GPU -- the GPU is only what puts
//! them on a monitor.
//!
//! So the layout can be *looked at* from a terminal, which is the whole
//! point. An interface that can only be reviewed by launching the game,
//! walking to a chest and taking a photograph is an interface that gets
//! reviewed once; one that renders to a file in two seconds is one
//! anybody can put side by side with the last version and argue about.
//!
//! ```text
//! UI_SNAPSHOT_DIR=shots cargo test -p primitive_client --lib \
//!     ui_snapshot -- --ignored --nocapture
//! ```
//!
//! ## What it is not
//!
//! It is not the renderer. Block icons are drawn as flat plates rather
//! than as their textures, because the texture array is built on the
//! graphics card and the thing being reviewed is *the layout*: where
//! the panels are, how much room the text has, what lines up with what.
//! Text is real -- it comes off the same bitmap font the game draws --
//! because most layout mistakes are text mistakes.

use crate::engine::texture::{FaceLayers, FontAtlas};
use crate::ui::chest_screen::ChestScreen;
use crate::ui::hotbar::HotbarVertex;
use crate::ui::inventory_screen::InventoryScreen;
use crate::ui::lang::Language;
use primitive_shared::hearth;
use primitive_shared::inventory::{Inventory, Stack};
use primitive_shared::protocol::{ContainerKind, HearthState, RackState};
use primitive_shared::types::{
    BLOCK_CLAY, BLOCK_COAL, BLOCK_COBBLESTONE, BLOCK_COPPER_ORE, BLOCK_FLINT, BLOCK_STONE_AXE,
    BLOCK_STONE_PICKAXE, BLOCK_LOG, BLOCK_MOULD, BLOCK_PLANKS, BLOCK_RAW_MEAT, BLOCK_STICK,
    BLOCK_VESSEL,
};

/// How big the picture is, and what aspect the game is assumed to be at.
///
/// A 16:9 desktop window unless told otherwise. **Told otherwise is the
/// point**: the layout that had to be fixed is the one on a 2712x1220
/// phone, and the whole value of this harness is being able to look at
/// that shape from a desktop rather than flashing a build to a device
/// and photographing it.
///
/// ```text
/// UI_SNAPSHOT_SIZE=2712x1220 UI_SNAPSHOT_SCALE=1.5 PRIMITIVE_TOUCH_UI=1 \
///   UI_SNAPSHOT_DIR=shots cargo test -p primitive_client --lib \
///   ui_snapshot -- --ignored --nocapture
/// ```
fn size() -> (u32, u32) {
    static SIZE: std::sync::OnceLock<(u32, u32)> = std::sync::OnceLock::new();
    *SIZE.get_or_init(|| {
        let Ok(text) = std::env::var("UI_SNAPSHOT_SIZE") else {
            return (1280, 720);
        };
        let (w, h) = text.split_once('x').expect("a size like 2712x1220");
        (
            w.trim().parse().expect("a width"),
            h.trim().parse().expect("a height"),
        )
    })
}

fn width() -> u32 {
    size().0
}

fn height() -> u32 {
    size().1
}

/// What INTERFACE SIZE is set to for the picture.
fn ui_scale() -> f32 {
    static SCALE: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    *SCALE.get_or_init(|| {
        std::env::var("UI_SNAPSHOT_SCALE")
            .ok()
            .and_then(|text| text.parse().ok())
            .unwrap_or(1.0)
    })
}

/// The layout the screens are built against, which is the whole of what
/// this harness varies.
fn snapshot_layout() -> crate::ui::widgets::Layout {
    crate::ui::widgets::Layout::for_screen(width() as f32 / height() as f32, ui_scale())
}

/// Where the interface's own pictures sit in the fixture atlas.
///
/// **The pictures are the point of these PNGs now.** The screens are
/// drawn out of a skin (`widgets::Piece`), and a harness that left the
/// skin off would take a picture of a screen the game does not draw --
/// the one thing this tool must not produce. The numbers are
/// `FaceLayers::empty_for_test`'s own, which start at one and stop well
/// short of the font's base of a thousand, so nothing here can be
/// mistaken for a glyph.
fn snapshot_skin() -> u32 {
    FaceLayers::empty_for_test().extra(crate::engine::texture::EXTRA_UI_SKIN)
}

/// The same, with the skin left off: what these screens looked like
/// before they were drawn out of pictures.
///
/// `UI_SNAPSHOT_SKIN=0` is the "before" of a before-and-after taken in
/// one binary, which is the only kind whose difference is the change --
/// the same argument `PRIMITIVE_GRAIN=0` carries for the ground.
fn wear_the_skin() {
    // ...and lay the pack out for the window the picture is of, which is
    // what the frame loop does before it draws one: the pack's rail is
    // worded or bare by the window's shape (`inventory_screen::Rail`), and
    // a picture of a 1024x1024 window drawn with a 1920x1080 window's rail
    // would be a picture of a screen nobody sees. Every tool here starts
    // with this call, which is why it rides on it.
    //
    // ...and says what points at the screens, which the game says at the
    // top of `start` and a test binary never reaches: `PRIMITIVE_TOUCH_UI=1`
    // lays these pictures out for a phone, as it always did.
    crate::ui::widgets::publish_primary_hand(crate::ui::widgets::Hand::from_touch(crate::ui::lang::touch_primary()));
    // ...and what a dp is on the glass the picture is of, which the game
    // publishes from the platform (`widgets::publish_display`):
    // `UI_SNAPSHOT_DENSITY=3.0` is the owner's phone, pixels a dp. Without
    // it the picture is of a glass that never said, which is every
    // picture this harness took before a phone was laid out in dp.
    if let Some(density) = std::env::var("UI_SNAPSHOT_DENSITY").ok().and_then(|text| text.parse::<f32>().ok()) {
        crate::ui::widgets::pretend_display(density, height());
    }
    crate::ui::inventory_screen::lay_out_for(snapshot_layout());
    if std::env::var("UI_SNAPSHOT_SKIN").as_deref() == Ok("0") {
        return;
    }
    crate::ui::widgets::use_skin(snapshot_skin());
}

/// Writes the three screens as PNGs.
///
/// Ignored by default -- it is a tool rather than a check. Point it
/// somewhere with `UI_SNAPSHOT_DIR` and run:
///
/// ```text
/// cargo test -p primitive_client --lib ui_snapshot -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a tool: writes PNGs of the interface for a person to look at"]
fn ui_snapshot() {
    wear_the_skin();
    let out = std::env::var("UI_SNAPSHOT_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");

    // The pack's own resolution, so the picture is packed the way the
    // game packs it. See `blocks.toml`.
    let font = FontAtlas::for_size(32, 1_000);
    let layers = FaceLayers::empty_for_test();
    let pack = a_playing_pack();

    // The hearth, mid-batch: the screen this pass is about.
    let mut hearth_screen = ChestScreen::new();
    hearth_screen.show(
        (0, 0, 0),
        a_working_kiln(),
        Some(primitive_shared::types::BLOCK_KILN_LIT),
        ContainerKind::Hearth(hearth::Kind::Kiln),
        // Climbing through yellow towards the heat a pour needs, so the
        // picture shows the gauge, its line and the colour word at once.
        Some(HearthState {
            fuel_left: 74.0,
            progress: 0.42,
            degrees: 1180.0,
            needs: hearth::COPPER_MELTS_C,
            wet: false,
        }),
        None,
    );
    hearth_screen.set_cursor(Some({
        let slot = crate::ui::chest_screen::hearth_slot_rect(0).expect("an input slot");
        (slot.centre_x(), slot.centre_y())
    }));
    write_grown(
        &format!("{out}/hearth.png"),
        &hearth_screen.build(font, &layers, &pack, Language::English),
        font,
        hearth_screen.grow_by(snapshot_layout()),
    );

    // A chest, for comparison: the screen the hearth is drawn beside.
    let mut chest = ChestScreen::new();
    chest.show(
        (0, 0, 0),
        a_full_chest(),
        Some(primitive_shared::types::BLOCK_CHEST),
        ContainerKind::Chest,
        None,
        None,
    );
    write_grown(
        &format!("{out}/chest.png"),
        &chest.build(font, &layers, &pack, Language::English),
        font,
        chest.grow_by(snapshot_layout()),
    );

    // A dead player's body with a rucksack's compartment, on each of its
    // two pages: the tabs are the only thing a chest does not have.
    for (name, rucksack) in [("corpse", false), ("corpse_rucksack", true)] {
        let mut contents = primitive_shared::inventory::Inventory::body(true);
        for (square, stack) in a_full_chest().slots().iter().enumerate() {
            if let Some(stack) = *stack {
                contents.put_in_slot(square, stack);
            }
        }
        for offset in [0, 3, 11, 19] {
            contents.put_in_slot(
                primitive_shared::inventory::CORPSE_COMPARTMENT.start + offset,
                Stack::new(primitive_shared::types::BLOCK_STONE, 20 + offset as u32),
            );
        }
        let mut body = ChestScreen::new();
        body.show((0, 0, 0), contents, Some(primitive_shared::types::BLOCK_CORPSE), ContainerKind::Chest, None, None);
        if rucksack {
            let tab = crate::ui::chest_screen::page_tab_rect(true);
            body.set_cursor(Some((tab.centre_x(), tab.centre_y())));
            let _ = body.click(&pack, crate::ui::inventory_screen::Button::Left, false, false);
        }
        write_grown(
            &format!("{out}/{name}.png"),
            &body.build(font, &layers, &pack, Language::English),
            font,
            body.grow_by(snapshot_layout()),
        );
    }

    // The rack, part way through a skin. Drawn in the two states worth
    // arguing about: working, and stopped by weather -- the second being
    // the whole reason the screen exists.
    for (name, weather) in [
        (
            "rack",
            RackState { progress: 0.38, rate: 0.85, wet: false, near_fire: false },
        ),
        (
            "rack_rained_off",
            RackState { progress: 0.38, rate: 0.0, wet: true, near_fire: false },
        ),
    ] {
        let mut rack = ChestScreen::new();
        rack.show(
            (0, 0, 0),
            a_loaded_rack(),
            Some(primitive_shared::types::BLOCK_DRYING_RACK),
            ContainerKind::Rack,
            None,
            Some(weather),
        );
        // The hover only on the second one: the note it raises is drawn
        // over the reading above the arrow, and both are worth seeing
        // once.
        if name != "rack" {
            rack.set_cursor(Some({
                let slot = crate::ui::chest_screen::rack_slot_rect(
                    primitive_shared::rack::HIDE_SLOT,
                )
                .expect("a frame");
                (slot.centre_x(), slot.centre_y())
            }));
        }
        // Grown, like the hearth and the chest: a rack drawn at its authored
        // size is a picture of a screen the game never shows anywhere but a
        // desktop at 1.0.
        write_grown(
            &format!("{out}/{name}.png"),
            &rack.build(font, &layers, &pack, Language::English),
            font,
            rack.grow_by(snapshot_layout()),
        );
        // ...and the stopped one in Russian as well. The longest text on
        // any screen in this game is that red line, and a test that
        // measures it against the panel answers "it fits" while a
        // picture answers "it reads".
        if name != "rack" {
            write_grown(
                &format!("{out}/{name}_ru.png"),
                &rack.build(font, &layers, &pack, Language::Russian),
                font,
                rack.grow_by(snapshot_layout()),
            );
        }
    }

    // A jug, looked into in the hand, part full -- and in Russian, whose
    // "what may go in" line is the longest either language has for it.
    // Opened the way the game opens one: from a pack slot, with nothing
    // asked of a server.
    {
        let mut jugged = pack.clone();
        jugged.take_slot(9);
        jugged.put_in_slot(9, primitive_shared::inventory::filled_jug(primitive_shared::types::BLOCK_SEEDS, 11));
        for (name, language) in [("jug", Language::English), ("jug_ru", Language::Russian)] {
            let mut jug = ChestScreen::new();
            jug.show_held_vessel(9, &jugged);
            write_grown(
                &format!("{out}/{name}.png"),
                &jug.build(font, &layers, &jugged, language),
                font,
                jug.grow_by(snapshot_layout()),
            );
        }
    }

    // The gauges, over a stand-in for the bar they sit on.
    //
    // **The hotbar itself is a box here and not the real thing**: its
    // slots draw block icons, which need the texture array, which needs
    // a graphics card. What is being looked at is the *clearance* --
    // whether the strips under the health gauge sit above the bar or on
    // it -- and for that the bar's own outline is the whole of what
    // matters. See `hotbar::TOP`, which is the line they must clear.
    {
        let mut vertices = belt_stand_in(font, 0);
        let mut belt = Inventory::new();
        belt.put_in_slot(0, Stack::new(BLOCK_COBBLESTONE, 41));
        belt.put_in_slot(3, Stack::new(BLOCK_COAL, 7));
        vertices.extend(crate::ui::hud::build(
            font,
            0.55,
            false,
            0.42,
            0.35,
            crate::ui::hud::BodyGauges {
                // A player who has started to get cold but whom the
                // server has not yet called Cold: the drift, which is
                // the state the temperature gauge exists to show and
                // the one that used to draw nothing at all.
                //
                // Derived rather than written down beside the degrees,
                // because the pair used to disagree -- 21 degrees
                // labelled Comfortable is a body the game cannot
                // produce, and a fixture that cannot happen is a
                // picture of nothing.
                temperature_c: 24.0,
                comfort: primitive_shared::body::Comfort::of(24.0),
                hydration: 0.45,
                // Tired enough that the gauge is drawn in the
                // state that matters: past `body::TIRED_AT`,
                // which is where it starts costing something.
                fatigue: 0.82,
                // A cut still bleeding and a leg in a splint: both marks
                // beside the health bar, which is the one place they are
                // drawn and so the one picture that can show whether they
                // collide with anything.
                injuries: snapshot_wounds(),
                // Half soaked and fairly filthy, with the recovery those
                // two cost: the HUD draws none of the three, so what
                // they are for here is the pack screen's health page --
                // and a page of zeroes is a picture that cannot show
                // whether a bad reading is legible.
                wetness: 0.5,
                grime: 0.65,
                recovery: 0.72,
                diet_groups: 2,
                // A cold hut of boards, smoky, with its door in the wind
                // and a smoke hole: every line the place can put on the
                // health page at once, under the wounds, so the picture
                // shows whether they all fit above its floor.
                shelter: primitive_shared::shelter::Reading { air_c: 4.0, indoors: true, draught: 0.5, keeps_out: 0.55, roof_open: true },
                smoke: 0.3,
                downed: None,
                red: crate::ui::downed::Red::default(),
            },
            &belt,
            // **A refusal, drawn.** The notice was never in this
            // picture, and that is how its plate came to be printed
            // across the temperature scale: it is placed above the
            // gauges and it was the one piece of the HUD nobody could
            // look at. See `hud::NOTICE_Y`.
            Some(("moved back: too far from the world", 1.0)),
        ));
        write(&format!("{out}/hud.png"), &vertices, font);

        // ...and the same HUD with the first two minutes' line over the
        // belt (`hud::first_step_line`), in Russian, which is the longest
        // of the three wordings. **The clearance is the whole point of the
        // picture**: the line sits between the bar and the gauges of the
        // body, and a plate that overlapped either would be exactly the
        // notice's old mistake one row down.
        {
            let mut p = crate::ui::widgets::Painter::onto(font, vertices.clone());
            crate::ui::hud::first_minute_line(
                &mut p,
                Language::Russian.text(crate::ui::lang::Msg::StepStone),
            );
            write(&format!("{out}/hud_first_minute.png"), &p.into_vertices(), font);
        }
        // ...and what the same plate says once a stone is held: where the
        // recipe book is (`ui::hints::first_minutes`), by its key and by
        // its button on the glass -- the Russian touch wording is the
        // longest line the plate is ever asked to carry.
        for (touch, tag) in [(false, "key"), (true, "touch")] {
            let mut journal = crate::ui::journal::Journal::new();
            journal.set_discovered(primitive_shared::discovery::Discovered::from_kinds([primitive_shared::types::BLOCK_PEBBLE]));
            let mut pack = Inventory::new();
            pack.add(primitive_shared::types::BLOCK_PEBBLE, 1);
            let line = crate::ui::hints::first_minutes(&journal, &pack, Language::Russian, &crate::ui::keybinds::Keybinds::default(), touch)
                .expect("a player holding one stone is told where the book is");
            let mut p = crate::ui::widgets::Painter::onto(font, vertices.clone());
            crate::ui::hud::first_minute_line(&mut p, &line);
            write(&format!("{out}/hud_first_book_{tag}.png"), &p.into_vertices(), font);
        }
    }

    // The death notice, settled, grown the way the frame loop grows it.
    //
    // **The one screen every player meets that this harness never drew.**
    // It was drawn in a palette of its own -- a plate of hairlines where
    // every other screen is a bevelled slab -- and that kind of drift is
    // invisible from inside one file and obvious the moment the screens
    // are laid side by side, which is the only thing this tool is for.
    // In Russian as well, because `ВЫ ПОГИБЛИ` is the widest title the
    // plate carries.
    for (name, language) in [("death", Language::English), ("death_ru", Language::Russian)] {
        let mut death = crate::ui::death::DeathScreen::new();
        death.open("fell from a great height".to_string());
        for _ in 0..40 {
            death.tick(0.05);
        }
        write_grown(
            &format!("{out}/{name}.png"),
            &death.build(font, language),
            font,
            crate::ui::death::grow_by(snapshot_layout()),
        );
    }

    // The thumb controls on their own: the whole interface a phone
    // has.
    //
    // Worth its own picture now that there is no screen for arranging
    // them. While the editor existed this was visible inside it, which
    // meant the only way to look at the controls was to open the thing
    // that moved them around; with that gone this is the one place the
    // phone's interface can be seen without a phone. See
    // `hud::touch_controls`.
    //
    // **Twice: shut and open.** The three buttons that take a player
    // out of the world live inside the wheel now, and a picture of the
    // glass with it shut does not show them at all -- which is the
    // whole point of the wheel and exactly why it needs its own
    // picture. `touch_controls_wheel.png` is where the arc is checked
    // for reaching off the glass or into the hotbar.
    for wheel_open in [false, true] {
        let mut painter = crate::ui::widgets::Painter::new(font);
        let controls = crate::platform::touch::Layout::for_size(
            crate::platform::Size::new(width(), height()),
            crate::settings::TouchLayout::default(),
            1.5,
            wheel_open,
        );
        // Half of them drawn as held, so a picture shows both faces a
        // button has -- the pale pressed one is where the label had to
        // change colour. See `a_thumb_button_can_be_read_against_the_world_behind_it`.
        crate::ui::hud::touch_controls(&mut painter, &controls, |slot| slot % 2 == 1, None, Language::English);
        let mut vertices = painter.into_vertices();

        // ...and the hotbar beneath them, **grown the way the game
        // grows it**, because that relationship is the one that was
        // wrong: the bar answers to INTERFACE SIZE and the buttons do
        // not, so a picture of the buttons alone says nothing about
        // whether a slot is reachable. Drawn as outlines rather than
        // slots -- what is being looked at is the clearance.
        {
            let mut bar = belt_stand_in(font, 0);
            crate::ui::widgets::scale_about(
                &mut bar,
                crate::ui::widgets::anchor::BOTTOM(width() as f32 / height() as f32),
                ui_scale(),
            );
            vertices.extend(bar);
        }
        let name = if wheel_open {
            "touch_controls_wheel"
        } else {
            "touch_controls"
        };
        write(&format!("{out}/{name}.png"), &vertices, font);
    }

    // ---- every page of the pack, in both languages, with the worst
    // content it can be asked to hold ----
    //
    // **Three tabs and only one of them had ever been drawn here.** The
    // body page and the rucksack page are the two the player reported
    // text running over things on, and neither was in this folder: the
    // pack page was rendered twice, in two languages, and the other two
    // not at all. A harness that draws one of three pages is a harness
    // that says nothing about the screen.
    //
    // `a_stuffed_pack` is the content that breaks layouts rather than
    // the content a tidy player has: every square full, counts in three
    // digits, and the longest item names either language owns
    // ("Кирпичная кладка на растворе" is twenty-eight characters, and
    // the slot it sits in is about four wide).
    {
        use crate::ui::inventory_screen::Tab;
        let stuffed = a_stuffed_pack();
        let equipment = a_dressed_body();
        let vitals = snapshot_vitals();
        let scale = crate::ui::inventory_screen::grow_by(snapshot_layout());
        // A player part way up: the copper age reached, bronze next, so
        // the path page has lit rungs, dim rungs and a rung that wants
        // something the player has never held -- which is every state a
        // rung can be in, in one picture.
        let knows = primitive_shared::discovery::Discovered::from_kinds([
            primitive_shared::types::BLOCK_PEBBLE,
            primitive_shared::types::BLOCK_FLINT_FLAKE,
            primitive_shared::types::BLOCK_CAMPFIRE,
            primitive_shared::types::BLOCK_KILN,
            primitive_shared::types::BLOCK_COPPER_INGOT,
            primitive_shared::types::BLOCK_VESSEL,
        ]);
        let keys = crate::ui::keybinds::Keybinds::default();
        let learning = crate::ui::ladder_screen::Learning { discovered: &knows, keys: &keys };
        for (tab, stem) in [
            (Tab::Health, "pack_body"),
            (Tab::Pack, "pack_things"),
            (Tab::Backpack, "pack_rucksack"),
            (Tab::Learn, "pack_path"),
        ] {
            // **All four languages, not two.** The pack's furniture is
            // fixed and its words are not: a tab rail that holds
            // `ЗДОРОВЬЕ` holds `ZDROWIE` with room to spare and
            // `EKWIPUNEK` not at all, and the only way to know which is
            // to look. Two of four was how `SPRZĄTNIJ` came to be
            // lettered a size nobody chose.
            for (language, tag) in [
                (Language::English, ""),
                (Language::Russian, "_ru"),
                (Language::SimpleEnglish, "_simple"),
                (Language::Polish, "_pl"),
            ] {
                let mut screen = InventoryScreen::new();
                screen.open = true;
                screen.sync(&stuffed);
                screen.set_tab(tab);
                let mut vertices = Vec::new();
                screen.build_into(
                    font,
                    &layers,
                    &stuffed,
                    &equipment,
                    &snapshot_wounds(),
                    &vitals,
                    learning,
                    language,
                    &mut vertices,
                );
                write_grown(&format!("{out}/{stem}{tag}.png"), &vertices, font, scale);
            }
        }
        // ...and a step further up, bronze held and iron next: the path
        // page's other long how-to (`ladder_screen::how_to`), the one that
        // names the copper pick, the bog iron and the bloomery.
        let smith = primitive_shared::discovery::Discovered::from_kinds([
            primitive_shared::types::BLOCK_PEBBLE,
            primitive_shared::types::BLOCK_COPPER_INGOT,
            primitive_shared::types::BLOCK_BRONZE_INGOT,
            primitive_shared::types::BLOCK_VESSEL,
        ]);
        for (language, tag) in [(Language::English, ""), (Language::Russian, "_ru")] {
            let mut screen = InventoryScreen::new();
            screen.open = true;
            screen.sync(&stuffed);
            screen.set_tab(Tab::Learn);
            let mut vertices = Vec::new();
            let learning = crate::ui::ladder_screen::Learning { discovered: &smith, keys: &keys };
            screen.build_into(font, &layers, &stuffed, &equipment, &snapshot_wounds(), &vitals, learning, language, &mut vertices);
            write_grown(&format!("{out}/pack_path_iron{tag}.png"), &vertices, font, scale);
        }
    }

    // ...and the pack, which is the screen a player is in most.
    let mut inventory = InventoryScreen::new();
    inventory.open = true;
    inventory.sync(&pack);
    let pack_scale = crate::ui::inventory_screen::grow_by(snapshot_layout());
    write_grown(
        &format!("{out}/inventory.png"),
        &inventory.build(font, &layers, &pack, 0.72, Language::English),
        font,
        pack_scale,
    );

    // ...and the pack in Russian, which is where the longest words in
    // the game are: a recipe row is a name, a status and a count on one
    // line, and "нужно" is half again as long as "need".
    let mut russian = InventoryScreen::new();
    russian.open = true;
    russian.sync(&pack);
    write_grown(
        &format!("{out}/inventory_ru.png"),
        &russian.build(font, &layers, &pack, 0.72, Language::Russian),
        font,
        pack_scale,
    );

    // ...and the making page with a recipe under the pointer, its card
    // reading that recipe out.
    let mut hovered = InventoryScreen::new();
    hovered.open = true;
    hovered.sync(&pack);
    hovered.set_tab(crate::ui::inventory_screen::Tab::Make);
    let cell = hovered.cell_rect(0, &pack);
    hovered.set_cursor(Some((cell.centre_x(), cell.centre_y())));
    write_grown(
        &format!("{out}/inventory_tooltip.png"),
        &hovered.build(font, &layers, &pack, 0.72, Language::English),
        font,
        pack_scale,
    );

    // The two station screens: the anvil at rest with its list of jobs, and
    // the wheel mid-run, so the bar, the sweet spot, the marker and the pips
    // are all in one picture. Mid-run at a moment picked so the marker is not
    // sitting at either end of the bar -- a marker at zero is a screenshot of
    // a screen that has not started.
    {
        use crate::ui::station_screen::{jobs_of, StationScreen};
        use primitive_shared::minigame::{tolerance, Game};
        let mut anvil = StationScreen::new();
        anvil.asked_to_open();
        anvil.show(Game::Anvil, tolerance(Some(primitive_shared::types::BLOCK_STONE_HAMMER)));
        // Hovering the first row, so the button's lit state is in the picture.
        let row = crate::ui::station_screen::Panel::for_game(Game::Anvil).row(0);
        anvil.set_cursor(Some((row.centre_x(), row.centre_y())));
        let mut out_v = Vec::new();
        anvil.build_into(font, &layers, Language::English, &mut out_v);
        write_grown(&format!("{out}/anvil.png"), &out_v, font, anvil.grow_by(snapshot_layout()));

        // ...and the wheel's list in Russian, whose longest name has to clear
        // the picture beside it.
        let mut wheel_jobs = StationScreen::new();
        wheel_jobs.asked_to_open();
        wheel_jobs.show(Game::Wheel, tolerance(None));
        let mut out_v = Vec::new();
        wheel_jobs.build_into(font, &layers, Language::Russian, &mut out_v);
        write_grown(&format!("{out}/wheel.png"), &out_v, font, wheel_jobs.grow_by(snapshot_layout()));

        let job = jobs_of(Game::Wheel)[0];
        let wheel = StationScreen::mid_run(Game::Wheel, tolerance(None), job, 0x5EED, 900);
        let mut out_v = Vec::new();
        wheel.build_into(font, &layers, Language::Russian, &mut out_v);
        write_grown(&format!("{out}/wheel_run.png"), &out_v, font, wheel.grow_by(snapshot_layout()));
    }

    // ...and a body that has been in a fight: a cut still bleeding, a leg
    // already splinted, a bruise and a light burn -- every colour and every
    // mark the figure has. Twice: with a bandage in hand over the bleeding
    // arm, so the parts it would help are lit; and with empty hands on the
    // same arm, so the tooltip says what it needs. In Russian, because the
    // wound lines are the longest text a tooltip on this screen carries.
    let mut dressing = pack.clone();
    dressing.add(primitive_shared::types::BLOCK_BANDAGE, 3);
    let bandage = (0..primitive_shared::inventory::SLOTS)
        .find(|&s| dressing.block_in(s) == Some(primitive_shared::types::BLOCK_BANDAGE))
        .expect("the bandage went in");
    let arm = crate::ui::mannequin::part_rect(
        crate::ui::inventory_screen::mannequin_rect(),
        primitive_shared::injury::Part::LeftArm,
    );
    for (name, carrying) in [("inventory_wounds_dressing", true), ("inventory_wounds", false)] {
        let mut wounded = InventoryScreen::new();
        wounded.open = true;
        wounded.sync(&dressing);
        if carrying {
            let slot = crate::ui::inventory_screen::slot_rect(bandage);
            wounded.set_cursor(Some((slot.centre_x(), slot.centre_y())));
            let _ = wounded.click(&dressing, crate::ui::inventory_screen::Button::Left, false);
        }
        wounded.set_cursor(Some((arm.centre_x(), arm.centre_y())));
        write_grown(
            &format!("{out}/{name}.png"),
            &wounded.build_wounded(font, &layers, &dressing, &snapshot_wounds(), Language::Russian, 0.72),
            font,
            pack_scale,
        );
    }

    // ...and the menu's own screens, which wear the other skin.
    //
    // **In every language**, and the settings screen most of all: it is
    // the one with a label and a reading on the same line, and Russian
    // and Polish spell both of them longer than English does. A screen
    // that has only ever been looked at in English is a screen whose
    // layout has only ever been checked against the shortest words it
    // will ever hold.
    let mut settings = crate::settings::ClientSettings::default();
    // `UI_SNAPSHOT_NO_SCENE=1`: the menus as a player with the backdrop
    // switched off has them (`menu_background`), which is another layout
    // of the same screens and was never photographed -- "если выключить
    // фон, то будет какой-то старый интерфейс с ошибками".
    if std::env::var("UI_SNAPSHOT_NO_SCENE").as_deref() == Ok("1") {
        settings.menu_background = false;
    }
    // **Worlds made for the picture, not whatever is in `saves/`.** This
    // read the developer's own folder, so the picture of the screen
    // everybody touches was empty on a fresh checkout and different on
    // every machine -- and the row is now four facts wide (a date, a
    // day, a season, a size), none of which can be looked at in a list
    // that has nothing in it.
    let (saves, worlds) = a_few_worlds();
    let mut menu = crate::ui::menu::Menu::new(crate::ui::menu::ServerList::default());
    // The extensions screen is empty on a client that has not asked a
    // server anything, and empty is exactly the state that needs no
    // checking. Seeded with a list a small server would really answer --
    // one plugin, two mods, one of them stopped -- because what has to
    // be looked at is a long description beside a short name, settings
    // under it, and whether any of it runs off the pane.
    menu.set_extensions(a_servers_extensions());
    for language in Language::ALL.iter().copied() {
        settings.language = language;
        let tag = match language {
            Language::English => "",
            Language::SimpleEnglish => "_simple",
            Language::Russian => "_ru",
            Language::Polish => "_pl",
        };
        for (screen, name) in [
            (crate::ui::menu::Screen::Main, "menu_main"),
            (crate::ui::menu::Screen::Worlds, "menu_worlds"),
            (crate::ui::menu::Screen::Settings, "menu_settings"),
            (crate::ui::menu::Screen::CreatingWorld, "menu_new_world"),
            (crate::ui::menu::Screen::RenamingWorld(0), "menu_rename_world"),
            (crate::ui::menu::Screen::Servers, "menu_servers"),
            (crate::ui::menu::Screen::Paused, "menu_paused"),
            (crate::ui::menu::Screen::Editing(None), "menu_server_form"),
            (crate::ui::menu::Screen::Credits, "menu_credits"),
            (crate::ui::menu::Screen::Extensions, "menu_extensions"),
        ] {
            // Only the settings screen in the other three: it is the one
            // whose rows can collide, and four times four pictures is a
            // folder nobody looks through.
            if !tag.is_empty() && screen != crate::ui::menu::Screen::Settings {
                continue;
            }
            menu.screen = screen;
            let context = crate::ui::menu::MenuContext {
                version: "1.5.0",
                font,
                settings: &settings,
                worlds: &worlds,
                background: backdrop(),
                layout: snapshot_layout(),
            };
            let mut vertices = Vec::new();
            menu.build_into(&context, &mut vertices);
            write(&format!("{out}/{name}{tag}.png"), &vertices, font);
        }

        // **The screen that arranges the thumb controls, which nobody
        // had looked at either.** It is a phone screen, so it is drawn
        // at whatever `UI_SNAPSHOT_SIZE` says and is worth nothing at
        // 1280x720 -- and it is exactly the screen where a rule meant
        // for play (an open wheel taking the button under it off the
        // glass) deleted PACK and MAP from the editor. A picture of it
        // says that in one look; the code does not.
        menu.set_screen_size(width(), height());
        menu.begin_arranging(crate::settings::TouchLayout::default());
        menu.screen = crate::ui::menu::Screen::TouchControls;
        let context = crate::ui::menu::MenuContext {
            version: "1.5.0",
            font,
            settings: &settings,
            worlds: &worlds,
            background: backdrop(),
            layout: snapshot_layout(),
        };
        let mut vertices = Vec::new();
        menu.build_into(&context, &mut vertices);
        write(&format!("{out}/menu_touch_controls{tag}.png"), &vertices, font);

        // **The extensions screen with nothing on it, which is the one
        // an Android player gets and the one nobody had looked at.**
        // The phone build asks for no native loader and no scripting
        // engine -- see `Menu::this_build_loads_mods` -- so this screen
        // is a panel and one sentence, and that sentence is longer than
        // the one a desktop reads. Whether it wraps inside the panel is
        // a question about a picture, not about a string length.
        menu.set_extensions(primitive_shared::protocol::ExtensionList {
            native_api: None,
            scripts_supported: false,
            items: Vec::new(),
        });
        menu.screen = crate::ui::menu::Screen::Extensions;
        let context = crate::ui::menu::MenuContext {
            version: "1.5.0",
            font,
            settings: &settings,
            worlds: &worlds,
            background: backdrop(),
            layout: snapshot_layout(),
        };
        let mut vertices = Vec::new();
        menu.build_into(&context, &mut vertices);
        write(&format!("{out}/menu_extensions_none{tag}.png"), &vertices, font);
        menu.set_extensions(a_servers_extensions());
    }

    let _ = std::fs::remove_dir_all(&saves);
    println!("wrote the screens to {out}");
}

/// A saves folder with a handful of worlds in it, for the pictures of
/// the screen that lists them.
///
/// Every row is a different *kind* of row, because the only thing a
/// picture of a list can answer is whether the rows read: one played
/// minutes ago, one a season in, one left in the middle of a winter, one
/// never opened at all, and a name long enough to be truncated. The
/// caller removes the folder.
fn a_few_worlds() -> (std::path::PathBuf, crate::logic::worlds::Worlds) {
    use crate::logic::worlds::{unix_now, Worlds, FROZEN_NOW};
    use primitive_shared::worldgen::{Preset, Zone};
    // Noon UTC on 25 October 2026, the day `golden.txt` first held these
    // screens; noon, so "three minutes ago" is the same date in every
    // timezone the row could be read in. Left set for the rest of the
    // thread, which is the test that draws the screen.
    FROZEN_NOW.with(|now| now.set(Some(1_792_929_600)));
    let root = std::env::temp_dir().join(format!("primitive-snapshot-worlds-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("a saves folder");
    let mut worlds = Worlds::load(&root);
    // (name, seed, days of world time, minutes since it was played, bytes)
    let made = [
        ("Дом у реки", 1_209_552_189u32, Some(93.4f32), Some(3u64), 3_300_000usize),
        ("Highland camp", 77, Some(14.2), Some(2 * 24 * 60), 840_000),
        ("A very long name for one world", 42, Some(212.7), Some(9 * 24 * 60), 21_000_000),
        ("Fresh start", 5, None, None, 0),
    ];
    for (name, seed, days, ago, bytes) in made {
        let index = worlds
            .create_in(name, seed, Preset::Normal, Zone::Temperate)
            .expect("a world");
        let directory = worlds.list()[index].directory.clone();
        if let Some(days) = days {
            std::fs::write(directory.join("clock.txt"), format!("{days}\n")).expect("a clock");
        }
        if bytes > 0 {
            std::fs::write(directory.join("edits.bin"), vec![0u8; bytes]).expect("some edits");
        }
        if let Some(ago) = ago {
            // Straight into the metadata, because `mark_played` can only
            // say "now" and what a row is read for is the difference
            // between "just now" and "nine days ago".
            let meta = directory.join("world.toml");
            let text = std::fs::read_to_string(&meta).expect("the metadata");
            let when = unix_now().saturating_sub(ago * 60);
            let text = text.replace("last_played = 0", &format!("last_played = {when}"));
            std::fs::write(&meta, text).expect("the metadata");
        }
    }
    let worlds = Worlds::load(&root);
    (root, worlds)
}

/// What a small server with a few things installed would answer.
///
/// Written out here rather than loaded, because the point of a snapshot
/// is a picture that is the same every time it is taken -- a list read
/// off whatever is in a `mods/` folder would make this a picture of the
/// machine it was rendered on.
fn a_servers_extensions() -> primitive_shared::protocol::ExtensionList {
    use primitive_shared::protocol::{ExtensionInfo, ExtensionKind, ExtensionList};
    let entry = |kind, name: &str, version: &str, description: &str, authors: &[&str]| {
        ExtensionInfo {
            kind,
            name: name.to_string(),
            version: version.to_string(),
            description: description.to_string(),
            authors: authors.iter().map(|a| a.to_string()).collect(),
            enabled: true,
            reason: String::new(),
            built_for: matches!(kind, ExtensionKind::Native).then_some((2, 1)),
            settings: Vec::new(),
        }
    };
    ExtensionList {
        native_api: Some((2, 1)),
        scripts_supported: true,
        items: vec![
            entry(
                ExtensionKind::Script,
                "greeter",
                "0.2.0",
                "Says something to everyone who joins, and remembers who has been here before.",
                &["someone"],
            ),
            ExtensionInfo {
                settings: vec![
                    ("tunnel_width".to_string(), "0.09".to_string()),
                    ("rooms".to_string(), "true".to_string()),
                    ("seeded".to_string(), "false".to_string()),
                ],
                ..entry(
                    ExtensionKind::Native,
                    "bigger_caves",
                    "1.2.0",
                    "Wider tunnels and more of them, with rooms where three meet.",
                    &["someone", "somebody else"],
                )
            },
            ExtensionInfo {
                enabled: false,
                reason: "stopped after 32 error(s)".to_string(),
                ..entry(
                    ExtensionKind::Native,
                    "flight",
                    "0.1.0",
                    "Grants flight to operators.",
                    &["Anthropic"],
                )
            },
        ],
    }
}

/// What somebody who has been playing for an hour is carrying.
fn a_playing_pack() -> Inventory {
    let mut pack = Inventory::new();
    pack.put_in_slot(0, Stack::worn(BLOCK_STONE_PICKAXE, 1, 61));
    pack.put_in_slot(1, Stack::worn(BLOCK_STONE_AXE, 1, 12));
    pack.put_in_slot(2, Stack::new(BLOCK_COBBLESTONE, 41));
    pack.put_in_slot(3, Stack::new(BLOCK_LOG, 6));
    pack.put_in_slot(4, Stack::new(BLOCK_COAL, 12));
    pack.put_in_slot(6, Stack::new(BLOCK_RAW_MEAT, 3));
    pack.put_in_slot(9, Stack::new(BLOCK_FLINT, 2));
    pack.put_in_slot(10, Stack::new(BLOCK_PLANKS, 128));
    pack.put_in_slot(11, Stack::new(BLOCK_STICK, 9));
    pack.put_in_slot(14, Stack::new(BLOCK_CLAY, 7));
    pack.put_in_slot(23, Stack::new(BLOCK_COPPER_ORE, 18));
    pack
}

/// The pack that breaks layouts: every square full, three-digit counts,
/// a worn rucksack with things in it, and the longest names either
/// language has.
///
/// **Deliberately worse than a real pack.** The tidy fixture above is
/// what an hour of play looks like and it is exactly the content a
/// layout mistake hides behind: eleven full squares out of forty, no
/// count over 128, and every name short. The player's complaint was
/// about text running over things, and text only runs over things when
/// there is text.
fn a_stuffed_pack() -> Inventory {
    use primitive_shared::types::*;
    let mut pack = a_playing_pack();
    // Long names first, in the belt, where the tooltip has the panel's
    // own floor under it and the least room to open downwards.
    pack.put_in_slot(5, Stack::new(BLOCK_BRICK_COURSES, 999));
    pack.put_in_slot(7, Stack::new(BLOCK_PEGGED_BIRCH_PLANKS, 640));
    pack.put_in_slot(8, Stack::worn(BLOCK_COPPER_PICKAXE, 1, 3));
    // ...then everything else, so no square is empty: an empty square
    // draws no count and no wear bar, and the squares that draw
    // nothing are the ones a layout mistake hides in.
    let filler = [
        BLOCK_COBBLESTONE, BLOCK_LOG, BLOCK_PLANKS, BLOCK_COAL, BLOCK_CLAY,
        BLOCK_FLINT, BLOCK_STICK, BLOCK_COPPER_ORE, BLOCK_SAND, BLOCK_VESSEL,
    ];
    for slot in 0..primitive_shared::inventory::SLOTS {
        if pack.slots()[slot].is_none() {
            let block = filler[slot % filler.len()];
            pack.put_in_slot(slot, Stack::new(block, 100 + (slot as u32 * 37) % 800));
        }
    }
    // The rucksack's squares, opened the way the server opens them, so
    // the third tab has something on it.
    pack.open_backpack();
    for square in 0..primitive_shared::inventory::BACKPACK_SLOTS {
        pack.put_in_slot(
            primitive_shared::inventory::SLOTS + square,
            Stack::new(filler[square % filler.len()], 7 + square as u32 * 61),
        );
    }
    pack
}

/// A body with something on every square, for the pictures of the worn
/// row: four ghosts is a picture of the empty case, which the tidy
/// fixture already covers.
fn a_dressed_body() -> primitive_shared::inventory::Equipment {
    use primitive_shared::types::*;
    let mut worn = primitive_shared::inventory::Equipment::new();
    for block in [BLOCK_WOOL_TUNIC, BLOCK_RUCKSACK] {
        worn.wear(Stack::new(block, 1));
    }
    worn
}

/// **Clothing under armour on the pack's worn squares**: a cap under a
/// helm, a shirt under a cuirass, trousers alone, wraps inside boots and a
/// rucksack -- once as it is, and once with the chest square opened into its
/// two layers the way a finger opens it.
///
/// ```text
/// UI_SNAPSHOT_DIR=C:/Users/Admin/Downloads/flatcraft/target/clothing cargo test \
///     -p primitive_client --lib clothing_layers_snapshot -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a tool: writes PNGs of the worn squares with two layers"]
fn clothing_layers_snapshot() {
    use crate::ui::inventory_screen::Tab;
    use primitive_shared::types::*;
    wear_the_skin();
    let out = std::env::var("UI_SNAPSHOT_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let font = FontAtlas::for_size(32, 1_000);
    let layers = FaceLayers::empty_for_test();
    let pack = a_playing_pack();
    let mut worn = primitive_shared::inventory::Equipment::new();
    for block in [
        BLOCK_LEATHER_CAP,
        BLOCK_BRONZE_HELM,
        BLOCK_CLOTH_TUNIC,
        BLOCK_BRONZE_CUIRASS,
        BLOCK_WOOL_LEGGINGS,
        BLOCK_CLOTH_WRAPS,
        BLOCK_LEATHER_BOOTS,
        BLOCK_RUCKSACK,
        BLOCK_WOOL_CLOAK,
        BLOCK_FUR_MITTENS,
    ] {
        worn.wear(Stack::new(block, 1));
    }
    let scale = crate::ui::inventory_screen::grow_by(snapshot_layout());
    let keys = crate::ui::keybinds::Keybinds::default();
    let knows = primitive_shared::discovery::Discovered::from_kinds([BLOCK_PEBBLE]);
    let learning = crate::ui::ladder_screen::Learning { discovered: &knows, keys: &keys };
    let tag = std::env::var("CLOTHING_TAG").unwrap_or_else(|_| "desktop".to_string());
    for (language, lang) in [(Language::Russian, "ru"), (Language::English, "en")] {
        for unfold in [None, Some(primitive_shared::equipment::Slot::Chest.index())] {
            let mut screen = InventoryScreen::new();
            screen.open = true;
            screen.sync(&pack);
            screen.set_tab(Tab::Pack);
            screen.unfolded = unfold;
            let mut vertices = Vec::new();
            screen.build_into(font, &layers, &pack, &worn, &snapshot_wounds(), &snapshot_vitals(), learning, language, &mut vertices);
            let name = if unfold.is_some() { "unfolded" } else { "worn" };
            write_grown(&format!("{out}/pack_{name}_{tag}_{lang}.png"), &vertices, font, scale);
        }
    }
    println!("wrote the worn squares to {out}");
}

/// A body in the state the health page exists to describe: hurt, thirsty,
/// tired, soaked, filthy, in a cold draughty hut with a hole in the roof.
///
/// Every row of the page reading something other than 100%, because a
/// page of green hundreds is a picture in which no number is wide.
fn snapshot_vitals() -> crate::ui::inventory_screen::Vitals {
    crate::ui::inventory_screen::Vitals {
        detailed: false,
        health: 0.34,
        nourishment: 0.22,
        stamina: 0.61,
        body: crate::ui::hud::BodyGauges {
            temperature_c: 24.0,
            comfort: primitive_shared::body::Comfort::of(24.0),
            hydration: 0.45,
            fatigue: 0.82,
            injuries: snapshot_wounds(),
            wetness: 0.5,
            grime: 0.65,
            recovery: 0.72,
            diet_groups: 2,
            shelter: primitive_shared::shelter::Reading {
                air_c: 4.0,
                indoors: true,
                draught: 0.5,
                keeps_out: 0.55,
                roof_open: true,
            },
            smoke: 0.3,
            downed: None,
            red: crate::ui::downed::Red::default(),
        },
    }
}

/// A kiln part way through a pour.
fn a_working_kiln() -> Inventory {
    let mut fire = Inventory::new();
    fire.put_in_slot(0, Stack::new(BLOCK_COPPER_ORE, 6));
    fire.put_in_slot(1, Stack::new(BLOCK_COAL, 3));
    fire.put_in_slot(2, Stack::new(BLOCK_VESSEL, 1));
    fire.put_in_slot(3, Stack::new(BLOCK_MOULD, 1));
    fire.put_in_slot(hearth::FUEL_SLOT, Stack::new(BLOCK_COAL, 8));
    fire.put_in_slot(
        hearth::OUTPUT_SLOTS.start,
        Stack::new(primitive_shared::types::BLOCK_COPPER_INGOT, 2),
    );
    fire
}

/// A rack with skins on the frame and a piece already cured.
fn a_loaded_rack() -> Inventory {
    let mut rack = Inventory::new();
    rack.put_in_slot(
        primitive_shared::rack::HIDE_SLOT,
        Stack::new(primitive_shared::types::BLOCK_HIDE, 3),
    );
    rack.put_in_slot(
        primitive_shared::rack::LEATHER_SLOT,
        Stack::new(primitive_shared::types::BLOCK_LEATHER, 1),
    );
    rack
}

fn a_full_chest() -> Inventory {
    let mut chest = Inventory::new();
    for (slot, block) in [
        BLOCK_COBBLESTONE,
        BLOCK_LOG,
        BLOCK_PLANKS,
        BLOCK_COAL,
        BLOCK_CLAY,
    ]
    .into_iter()
    .enumerate()
    {
        chest.put_in_slot(slot, Stack::new(block, 64));
        chest.put_in_slot(slot + 12, Stack::new(block, 7));
    }
    chest
}

/// What the menu screens are drawn over.
///
/// **A still, and only for looking at the interface.** What the player
/// sees behind the menu is a live scene: real chunk meshes, redrawn
/// every frame by the same pipeline that draws the world, under a
/// camera that slowly turns -- see `logic::menu_scene` and the menu
/// branch of the frame. Nothing in the game shows a PNG. This is a
/// still of that scene, stood under the interface so that a layout
/// argument can be settled from a terminal.
///
/// **This harness cannot render a world, and it should not learn how.**
/// It exists because every screen in the game is a pure function from
/// state to quads, and that needs no graphics card; a world is the one
/// thing in the game that genuinely does. So the two halves are done by
/// the two tools that can do them, and joined here:
///
/// ```text
/// GPU_REPRO_DIR=shots cargo test -p primitive_client --lib \
///     the_menu_backdrop_through_the_real_shader -- --ignored --nocapture
/// UI_SNAPSHOT_WORLD=shots/menu_backdrop_shore.png \
/// UI_SNAPSHOT_SIZE=1280x720 UI_SNAPSHOT_DIR=shots \
///     cargo test -p primitive_client --lib ui_snapshot -- --ignored --nocapture
/// ```
///
/// The result is the real interface over the real backdrop, veil and
/// all -- which is the only picture that answers "can this be read",
/// because the veil is *in* the menu's own quads and the thing it is
/// veiling is in the PNG. Without the variable nothing changes: the
/// screens are drawn over the flat ground they always were.
fn backdrop() -> crate::ui::menu::Backdrop {
    match std::env::var("UI_SNAPSHOT_WORLD") {
        // Which place it is decides which veil the menu draws, and the
        // file the picture came from is named after it -- so the name
        // is where it is read from rather than being a second variable
        // that can disagree with the first.
        Ok(path) if path.contains("cave") => {
            crate::ui::menu::Backdrop::Scene(crate::logic::menu_scene::Place::Cave)
        }
        Ok(_) => crate::ui::menu::Backdrop::Scene(crate::logic::menu_scene::Place::Shore),
        Err(_) => crate::ui::menu::Backdrop::Bare,
    }
}

/// One pixel of the canvas: **linear light**, not a colour byte.
///
/// See [`ground`] for why. The fourth channel is carried so the buffer
/// is shaped like the image it becomes; nothing reads it.
type Pixel = [f32; 4];

/// The transfer curve the card undoes on the way out of a texture and
/// redoes on the way into the surface. Byte in, linear light out.
///
/// The exact sRGB piecewise curve rather than a plain 2.2 power, because
/// that is what `Rgba8UnormSrgb` and `Bgra8UnormSrgb` are defined as and
/// a gamma that is nearly right is a picture that is nearly the game.
fn from_srgb(byte: u8) -> f32 {
    let c = byte as f32 / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Linear light back to the byte a PNG holds.
fn to_srgb(value: f32) -> u8 {
    let c = value.clamp(0.0, 1.0);
    let encoded = if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (encoded * 255.0).round().clamp(0.0, 255.0) as u8
}

/// The pixels a screen starts from: a rendered world if one was named,
/// and otherwise the flat grey this harness has always used.
///
/// Scaled to the picture's size with nearest-neighbour, so a backdrop
/// rendered at one shape can still be looked at under a menu laid out
/// for another -- a phone's, for instance, which is the shape the
/// layout arguments are usually about.
///
/// ## Why the canvas is linear light
///
/// **This harness used to lie about every colour on every screen, and
/// the lie was one missing line.** The interface is drawn into an sRGB
/// surface, so the numbers a `Theme` holds are already linear light --
/// `widgets::contrast` says so, and it is right. The card takes
/// `Theme::STONE.panel`'s 0.144, blends in linear, and the surface
/// *encodes* on the way out: the pixel a player sees is 106. This tool
/// wrote `0.144 * 255` and saved 37. Every panel, button, well and
/// letter in every picture came out roughly half as bright as the game
/// draws it -- so the pictures the layout is argued from showed a
/// different game, and "the colour is not what the snapshot draws" is
/// exactly the report that followed.
///
/// So the canvas holds linear light from end to end, blends in it the
/// way the card blends into an sRGB target, and encodes once in
/// [`save_png`]. A backdrop loaded from a PNG is a *shown* picture and
/// is decoded on the way in; the flat grey is written as the byte a
/// person would name and decoded the same way. See
/// `the_snapshot_paints_what_the_real_pipeline_paints`.
fn ground() -> Vec<Pixel> {
    // A mid-grey ground, so a panel that is nearly the same colour as
    // the background shows up as the problem it is. Named in bytes,
    // because that is the grey somebody picked by looking at it.
    let flat = || {
        let grey = [70u8, 78, 92, 255];
        vec![
            [from_srgb(grey[0]), from_srgb(grey[1]), from_srgb(grey[2]), 1.0];
            (width() * height()) as usize
        ]
    };
    let Ok(path) = std::env::var("UI_SNAPSHOT_WORLD") else {
        return flat();
    };
    let Ok(image) = image::open(&path) else {
        println!("could not read {path}; the screens are over the flat ground");
        return flat();
    };
    let image = image.to_rgba8();
    let (w, h) = (image.width().max(1), image.height().max(1));
    (0..height())
        .flat_map(|y| {
            (0..width()).map(move |x| {
                let sx = (x as u64 * w as u64 / width() as u64).min(w as u64 - 1) as u32;
                let sy = (y as u64 * h as u64 / height() as u64).min(h as u64 - 1) as u32;
                (sx, sy)
            })
        })
        .map(|(sx, sy)| {
            let p = image.get_pixel(sx, sy).0;
            [from_srgb(p[0]), from_srgb(p[1]), from_srgb(p[2]), 1.0]
        })
        .collect()
}

// ---- the rasteriser ----

/// A body that has been in a fight, for the pictures that show wounds:
/// one of each kind, one of them dressed, so every colour and mark the
/// figure and the HUD have is in a picture somewhere.
fn snapshot_wounds() -> primitive_shared::injury::Injuries {
    use primitive_shared::injury::{Injuries, Kind, Part};
    let mut body = Injuries::default();
    body.inflict(Part::LeftArm, Kind::Cut, 0.7);
    body.inflict(Part::RightLeg, Kind::Fracture, 0.8);
    let _ = body.treat(Part::RightLeg, primitive_shared::types::BLOCK_SPLINT);
    body.inflict(Part::Torso, Kind::Bruise, 0.5);
    body.inflict(Part::LeftLeg, Kind::Burn, 0.25);
    body
}

/// The same, for a screen the frame loop grows before drawing.
///
/// The pack, a chest and the death notice are built at their authored
/// size and multiplied about the middle of the window -- see
/// `inventory_screen::grow_by`. A picture of one that skipped that step
/// would be a picture of a screen the game does not draw, which is the
/// one thing this harness must not produce.
fn write_grown(path: &str, vertices: &[HotbarVertex], font: FontAtlas, scale: f32) {
    let mut grown = vertices.to_vec();
    crate::ui::widgets::scale_about(&mut grown, (0.0, 0.0), scale);
    write(path, &grown, font);
}

/// The belt, without the block icons that need a graphics card.
///
/// **The real backdrop and the real cells**, out of the same pictures
/// `hotbar::build_into` draws them from, and the chosen square marked
/// the way it marks it. Three pictures in this file drew a stand-in of
/// their own for the bar -- a flat plate and ten flat squares -- and all
/// three therefore showed a belt the game has not drawn since the skin
/// arrived. A stand-in for the *icons* is honest, because a block's
/// texture lives on the card; a stand-in for the furniture is a picture
/// of a different program.
fn belt_stand_in(font: FontAtlas, selected: usize) -> Vec<HotbarVertex> {
    use crate::ui::hotbar::{BOTTOM, GAP, MAX_SLOTS, PAD, SELECTED_RING, SLOT, TOP};
    use crate::ui::widgets::{Painter, Rect};
    let mut p = Painter::onto(font, Vec::new());
    let total = (SLOT + GAP) * MAX_SLOTS as f32 - GAP;
    let board = Rect::new(-total / 2.0 - PAD, BOTTOM - PAD, total / 2.0 + PAD, TOP);
    p.slab(board, crate::ui::hotbar::backdrop());
    for slot in 0..MAX_SLOTS {
        let centre = crate::ui::hotbar::slot_centre(slot, MAX_SLOTS);
        let cell = Rect::new(centre - SLOT / 2.0, BOTTOM, centre + SLOT / 2.0, BOTTOM + SLOT);
        p.cell(cell, p.theme().well);
        if slot == selected {
            p.cell_ring(cell, SELECTED_RING);
        }
    }
    p.into_vertices()
}

/// Turns the quads into pixels.
///
/// Two triangles a quad, and every quad in these screens is
/// axis-aligned, so this fills rectangles rather than rasterising
/// triangles: the corners of each six-vertex run are its bounds.
fn write(path: &str, vertices: &[HotbarVertex], font: FontAtlas) {
    save_png(path, &paint(vertices, font));
}

/// The rasteriser itself, without the file.
///
/// Its own function so the pictures can be *checked* rather than only
/// looked at: `the_snapshot_paints_what_the_real_pipeline_paints` draws
/// one screen through this and the same screen through the real hotbar
/// pipeline on a real card, and holds the two to each other. A harness
/// whose only output is a PNG on disk is a harness whose agreement with
/// the game is a matter of somebody's memory.
fn paint(vertices: &[HotbarVertex], font: FontAtlas) -> Vec<Pixel> {
    // The rasteriser lives in `ui::preview`, which other test tools paint
    // the game's screens with too.
    let mut canvas = crate::ui::preview::Canvas { width: width(), height: height(), pixels: ground() };
    canvas.paint(vertices, font, &crate::ui::preview::Game::pictures());
    canvas.pixels
}

/// Draws the open map's tiles and hands them to the stand-in for the card,
/// as a frame of the game does before it lays the page out: no budget,
/// because a picture has all the time it wants.
fn sketched(journal: &mut crate::ui::journal::Journal, player: crate::ui::map_screen::PlayerMark, aspect: f32) {
    journal.set_pixels_per_unit(height() as f32 / 2.0);
    journal.prepare_map(player, aspect, std::time::Duration::from_secs(3600));
    crate::ui::map_sketch::held_for_pictures::upload(&journal.take_map_uploads());
}

/// Draws the journal -- the map and the recipe book.
///
/// Over real terrain: the generator's own chunks, surveyed exactly the
/// way the game surveys the chunks a server streams, because a map of a
/// made-up checkerboard answers nothing about whether a coast reads as a
/// coast.
///
/// ```text
/// UI_SNAPSHOT_DIR=shots cargo test -p primitive_client --lib \
///     journal_snapshot -- --ignored --nocapture
/// UI_SNAPSHOT_SIZE=2712x1220 PRIMITIVE_TOUCH_UI=1 UI_SNAPSHOT_DIR=shots \
///     cargo test -p primitive_client --lib journal_snapshot -- --ignored --nocapture
/// ```
/// Pictures of finding the way: the compass and the sky's line on the
/// view, the chat box asking a cairn's name over a phone's keyboard, and
/// the map with named cairns on it.
///
/// ```text
/// UI_SNAPSHOT_SIZE=2712x1220 UI_SNAPSHOT_SCALE=1.5 PRIMITIVE_TOUCH_UI=1 \
///   UI_SNAPSHOT_DIR=shots/nav cargo test -p primitive_client --lib nav_snapshot -- --ignored
/// ```
#[test]
#[ignore = "a tool: writes PNGs of the way-finding pieces for a person to look at"]
fn nav_snapshot() {
    wear_the_skin();
    use crate::logic::map::{Ground, Tile};
    use crate::ui::journal::{Journal, Tab};
    use crate::ui::lang::Msg;
    use crate::ui::map_screen::PlayerMark;
    use crate::ui::widgets::{anchor, scale_about, Painter};
    use primitive_shared::trail::{Mark, MarkKind};
    use primitive_shared::types::ChunkPos;

    let out = std::env::var("UI_SNAPSHOT_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let touch = crate::ui::widgets::touch_layout();
    let tag = if touch { "_touch" } else { "" };
    let font = FontAtlas::for_size(32, 1_000);
    let aspect = width() as f32 / height() as f32;
    let layout = snapshot_layout();

    // The top of the view: a compass in the hand, facing east, and the sky
    // read off the dawn sun -- both at once, which is the crowded case.
    for (language, lang) in [(Language::English, ""), (Language::Russian, "_ru"), (Language::Polish, "_pl")] {
        let mut p = Painter::onto(font, Vec::new());
        crate::ui::hud::compass_dial(&mut p, crate::logic::bearing::needle(0.0), 0.0);
        let hint = format!("{}: {}", language.text(Msg::SkyBySun), language.text(Msg::NorthLeft));
        crate::ui::hud::sky_hint(&mut p, &hint, 1.0);
        let mut vertices = p.into_vertices();
        scale_about(&mut vertices, anchor::TOP(aspect), ui_scale());
        write(&format!("{out}/nav_compass_and_sky{lang}{tag}.png"), &vertices, font);
    }

    // **The first minute**: the one line that sits over the belt for a
    // player who has nothing at all (`hud::first_minute_line`). One
    // picture a language, because the thing to look at is the *length* --
    // the Russian and Polish wordings are half as long again as the
    // English, and a line wider than the belt would be a line running out
    // over the world on a phone.
    //
    // **It was three pictures of three lines.** The other two are on the
    // pack's path tab now and the prompt is one sentence; see
    // `hud::first_minute_line` for why the other two stopped being shown
    // over the belt at all.
    for (language, lang) in [(Language::English, ""), (Language::Russian, "_ru"), (Language::Polish, "_pl")] {
        let mut p = Painter::onto(font, Vec::new());
        crate::ui::hud::first_minute_line(&mut p, language.text(crate::ui::lang::Msg::StepStone));
        let mut vertices = p.into_vertices();
        scale_about(&mut vertices, anchor::BOTTOM(aspect), ui_scale());
        write(&format!("{out}/nav_first_minute{lang}{tag}.png").to_lowercase(), &vertices, font);
    }

    // The chat box asking a cairn's name, lifted over the keyboard the way
    // the frame lifts it.
    {
        let mut chat = crate::ui::chat::Chat::new();
        chat.open_naming((10, 64, 10), "", std::time::Instant::now());
        chat.set_typed_text("Брод у ивы");
        for (language, lang) in [(Language::English, ""), (Language::Russian, "_ru")] {
            let mut vertices = Vec::new();
            chat.build_into(font, aspect, touch, language, std::time::Instant::now(), &mut vertices);
            let grown = layout.fit_from_corner(crate::ui::chat::EXTENT);
            scale_about(&mut vertices, anchor::BOTTOM_LEFT(aspect), grown);
            crate::ui::widgets::lift(&mut vertices, crate::ui::chat::keyboard_lift(touch, true, grown));
            write(&format!("{out}/nav_name_cairn{lang}{tag}.png"), &vertices, font);
        }
    }

    // The map with three cairns on it, two named -- one name long enough
    // to be cut at the frame.
    {
        let mut journal = Journal::new();
        for cx in -6..6 {
            for cz in -4..4 {
                let ground = if (cx + cz) % 3 == 0 { Ground::Forest } else { Ground::Grass };
                journal.explored.insert(ChunkPos::new(cx, cz), Tile::uniform(ground, 64));
            }
        }
        journal.explored.insert(ChunkPos::new(1, 0), Tile::uniform(Ground::Rock, 70));
        journal.explored.insert(ChunkPos::new(-2, 1), Tile::uniform(Ground::Grass, 64));
        journal.explored.insert(ChunkPos::new(2, -2), Tile::uniform(Ground::Sand, 62));
        // The walk, and what was written down on it: two named cairns and
        // a blaze, which is what the legend along the bottom names.
        let mark = |at: (i32, i32, i32), kind: MarkKind, name: &str| Mark { at, kind, name: name.to_string() };
        journal.explored.pretend_walked(vec![
            mark((20, 71, 4), MarkKind::Cairn, "Медь в холмах"),
            mark((-24, 65, 24), MarkKind::Cairn, "A spring under the big willow by the ford"),
            mark((34, 63, -23), MarkKind::Blaze, ""),
        ]);
        // A map in the pack, because without one there is no map page --
        // and the player is standing at their own cairn, which is what
        // puts the arrow on the paper (`Journal::placed`).
        journal.set_carries_map(true);
        let player = PlayerMark { x: 20.0, z: 4.0, yaw: -0.4, known: true };
        journal.toggle(Tab::Map);
        let layers = FaceLayers::empty_for_test();
        sketched(&mut journal, player, aspect);
        for (language, lang) in [(Language::English, ""), (Language::Russian, "_ru")] {
            let mut vertices = Vec::new();
            journal.build_into(font, &layers, &a_playing_pack(), player, aspect, language, &mut vertices);
            write(&format!("{out}/nav_map{lang}{tag}.png"), &vertices, font);
        }
    }
}

#[test]
#[ignore = "a tool: writes PNGs of the journal for a person to look at"]
fn journal_snapshot() {
    wear_the_skin();
    use crate::logic::map::{survey, Landmarks};
    use crate::ui::journal::{body_rect, Journal, Tab};
    use crate::ui::map_screen::PlayerMark;
    use primitive_shared::discovery::Discovered;
    use primitive_shared::packed::PackedChunk;
    use primitive_shared::types::{ChunkPos, BLOCK_COPPER_INGOT, BLOCK_NATIVE_COPPER};
    use primitive_shared::worldgen::{Preset, WorldGen};

    let out = std::env::var("UI_SNAPSHOT_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let touch = if crate::ui::widgets::touch_layout() { "_touch" } else { "" };
    let font = FontAtlas::for_size(32, 1_000);
    let layers = FaceLayers::empty_for_test();
    let pack = a_playing_pack();
    let aspect = width() as f32 / height() as f32;

    let mut journal = Journal::new();
    let generator = WorldGen::with_preset(4242, Preset::Normal);
    let started = std::time::Instant::now();
    for cx in -10..10 {
        for cz in -6..6 {
            let pos = ChunkPos::new(cx, cz);
            journal.explored.insert(pos, survey(&PackedChunk::pack(&generator.generate_chunk(pos))));
        }
    }
    println!("[journal] surveyed {} chunks in {:?}", journal.explored.surveyed(), started.elapsed());
    journal.landmarks = Landmarks {
        spawn: Some((8, 70, 8)),
        bags: vec![(-96, 64, 52), (400, 64, -300)],
    };
    let knowledge = Discovered::from_kinds(
        pack.slots()
            .iter()
            .flatten()
            .map(|stack| stack.block)
            .chain([BLOCK_COPPER_INGOT, BLOCK_NATIVE_COPPER, BLOCK_VESSEL, BLOCK_MOULD]),
    );
    journal.set_discovered(knowledge.clone());
    // **The book with no map in the pack first**, which is how every game
    // starts and the picture this harness never took: the row of tabs as
    // a player without a map sees it. It is where the hole a hidden map
    // tab left was ("место под её кнопку осталось").
    {
        let player = PlayerMark { x: 30.0, z: -12.0, yaw: 0.6, known: true };
        journal.toggle(Tab::Recipes);
        for (language, tag) in [(Language::English, ""), (Language::Russian, "_ru")] {
            let mut vertices = Vec::new();
            journal.build_into(font, &layers, &pack, player, aspect, language, &mut vertices);
            write(&format!("{out}/journal_without_a_map{tag}{touch}.png"), &vertices, font);
        }
        journal.close();
    }
    // A map in the pack and a walk to go with it, or there is no map page
    // to draw (`Journal::reachable`) and nothing on it if there were.
    journal.set_carries_map(true);
    journal.explored.pretend_walked(Vec::new());
    let player = PlayerMark { x: 30.0, z: -12.0, yaw: 0.6, known: true };

    journal.toggle(Tab::Map);
    sketched(&mut journal, player, aspect);
    for (language, tag) in [(Language::English, ""), (Language::Russian, "_ru")] {
        let mut vertices = Vec::new();
        journal.build_into(font, &layers, &pack, player, aspect, language, &mut vertices);
        write(&format!("{out}/journal_map{tag}{touch}.png"), &vertices, font);
    }

    // ...and the same land after a pinch, because a gesture is the one
    // thing a still picture cannot show: two fingers spreading from the
    // middle of the page, fed in exactly as the touch arm feeds them.
    // The pair of files is the before and after of the change that gave
    // the map a pinch at all -- before it, the second finger was dropped
    // and this picture was the one above.
    {
        use crate::platform::TouchPhase;
        let body = body_rect(aspect);
        let middle = (body.centre_x(), body.centre_y());
        let apart = |span: f32| {
            [
                (middle.0 - span, middle.1 - span * 0.5),
                (middle.0 + span, middle.1 + span * 0.5),
            ]
        };
        let (from, to) = (apart(0.15), apart(0.55));
        journal.touch(1, TouchPhase::Started, from[0], aspect, player);
        journal.touch(2, TouchPhase::Started, from[1], aspect, player);
        journal.touch(1, TouchPhase::Moved, to[0], aspect, player);
        journal.touch(2, TouchPhase::Moved, to[1], aspect, player);
        journal.touch(1, TouchPhase::Ended, to[0], aspect, player);
        journal.touch(2, TouchPhase::Ended, to[1], aspect, player);
        sketched(&mut journal, player, aspect);
        let mut vertices = Vec::new();
        journal.build_into(font, &layers, &pack, player, aspect, Language::English, &mut vertices);
        write(&format!("{out}/journal_map_pinched{touch}.png"), &vertices, font);
    }

    // **The ladder page is not here any more**: it is the pack's `ПУТЬ`
    // tab, and it is drawn with the rest of the pack's pages above. See
    // `ui::ladder_screen` for the argument that moved it.

    journal.toggle(Tab::Recipes);
    let row = crate::ui::recipe_book::row_rect(3, body_rect(aspect));
    journal.set_cursor(Some((row.centre_x(), row.centre_y())), aspect, player);
    journal.press(aspect, player);
    for (language, tag) in [(Language::English, ""), (Language::Russian, "_ru")] {
        let mut vertices = Vec::new();
        journal.build_into(font, &layers, &pack, player, aspect, language, &mut vertices);
        write(&format!("{out}/journal_recipes{tag}{touch}.png"), &vertices, font);
    }

    // ...and a row this pack *cannot* make, which is the half of the pane
    // that was added for the player who could not see the ladder: how hot
    // the fire has to be, and everything still missing, by name. A hand row
    // with everything in the pack shows neither.
    {
        let smelting = crate::ui::recipe_book::entries(&knowledge, Default::default(), "")
            .iter()
            .position(|e| primitive_shared::crafting::RECIPES[e.index].station == primitive_shared::crafting::Station::Forge)
            .unwrap_or(0);
        let size = crate::ui::recipe_book::visible_rows(body_rect(aspect));
        for _ in 0..smelting / size {
            journal.wheel(-1.0, aspect, player);
        }
        let row = crate::ui::recipe_book::row_rect(smelting % size, body_rect(aspect));
        journal.set_cursor(Some((row.centre_x(), row.centre_y())), aspect, player);
        journal.press(aspect, player);
        for (language, tag) in [(Language::English, ""), (Language::Russian, "_ru")] {
            let mut vertices = Vec::new();
            journal.build_into(font, &layers, &Inventory::new(), player, aspect, language, &mut vertices);
            write(&format!("{out}/journal_recipes_refused{tag}{touch}.png"), &vertices, font);
        }
    }

    // The give menu, in the three states worth looking at.
    //
    // **The refusal is one of them, and it is the one that had to be
    // looked at.** A test can say the sentence fits; only a picture says
    // whether a player who is not an operator can read, at a glance, that
    // the menu is refusing them rather than broken. In Russian too,
    // because that line is the longest either language has on this page
    // -- and the bar it sits in is the width of the window.
    {
        use crate::ui::give_screen;
        // The page exists only for an operator (`Journal::set_operator`),
        // and this is a picture of the page.
        journal.set_operator(true);
        journal.toggle(Tab::Give);
        let body = body_rect(aspect);
        // Something under the pointer, so the lit cell is in the picture:
        // the second row, which is also where a cell's name has the
        // least room beside its icon.
        let cell = give_screen::cell_rect(give_screen::columns(body) + 1, body);
        journal.set_cursor(Some((cell.centre_x(), cell.centre_y())), aspect, player);
        for (language, tag) in [(Language::English, ""), (Language::Russian, "_ru")] {
            let mut vertices = Vec::new();
            journal.build_into(font, &layers, &pack, player, aspect, language, &mut vertices);
            write(&format!("{out}/journal_give{tag}{touch}.png"), &vertices, font);
        }

        // Asked for, and refused. Driven the way the game drives it --
        // a press on a cell, then the server's own sentence -- rather
        // than by setting the state, so the picture is of a state the
        // game can actually be in.
        journal.press(aspect, player);
        let _ = journal.take_command().expect("a press on a thing asks for it");
        assert!(journal.take_server_note("'give' is operator-only"));
        for (language, tag) in [(Language::English, ""), (Language::Russian, "_ru")] {
            let mut vertices = Vec::new();
            journal.build_into(font, &layers, &pack, player, aspect, language, &mut vertices);
            write(&format!("{out}/journal_give_denied{tag}{touch}.png"), &vertices, font);
        }

        // ...and a search narrowing the grid, which is the other half of
        // what makes two hundred and fifty things usable. Only on a
        // desktop: the field is drawn where there are keys to type into
        // it with (see `give_screen::GiveScreen::paint`), so on a phone
        // this would be the picture above with fewer things in it.
        if !crate::ui::widgets::touch_layout() {
            for c in "copper".chars() {
                journal.type_char(c);
            }
            let mut vertices = Vec::new();
            journal.build_into(font, &layers, &pack, player, aspect, Language::English, &mut vertices);
            write(&format!("{out}/journal_give_search.png"), &vertices, font);
        }
    }

    println!("wrote the journal to {out}");
}

/// Draws the thumb controls over the ground, idle and with the modifier
/// held down.
///
/// **The only way to look at the glass without a phone in your hand.**
/// The arrangement is arithmetic on the window size, and the one thing
/// arithmetic cannot answer is whether the result is somewhere a thumb
/// would go: SHIFT above the stick, the pair of tones on both states,
/// nothing standing on the hotbar.
///
/// ```text
/// UI_SNAPSHOT_SIZE=2712x1220 UI_SNAPSHOT_SCALE=1.5 PRIMITIVE_TOUCH_UI=1 ///   UI_SNAPSHOT_DIR=shots cargo test -p primitive_client --lib ///   thumb_controls_snapshot -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a tool: writes PNGs of the thumb controls for a person to look at"]
fn thumb_controls_snapshot() {
    wear_the_skin();
    use crate::platform::Size;
    use crate::settings::{Emits, TouchLayout};

    let out = std::env::var("UI_SNAPSHOT_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let font = FontAtlas::for_size(32, 1_000);
    let arrangement = TouchLayout::default();
    let layout = crate::platform::touch::Layout::for_size(
        Size::new(width(), height()),
        arrangement,
        ui_scale(),
        false,
    );
    let modifier = (0..TouchLayout::BUTTONS).find(|slot| {
        matches!(
            arrangement.buttons[*slot].emits,
            Emits::Key(crate::platform::Key::ShiftLeft)
        )
    });
    // Both states, because a press *lightens* a frame and a word, and
    // the thing that can go wrong is the state that hides what it is
    // confirming. See the note over `hud::EDGE_PRESSED`.
    for (held, tag) in [(None, "idle"), (modifier, "shift_held")] {
        let mut painter =
            crate::ui::widgets::Painter::onto(font, Vec::new());
        crate::ui::hud::touch_controls(&mut painter, &layout, |slot| Some(slot) == held, None, Language::English);
        write(
            &format!("{out}/thumb_controls_{tag}.png"),
            &painter.into_vertices(),
            font,
        );
    }
    println!("wrote the thumb controls to {out}");
}

/// Paints what a thumb landing on each point of the glass turns into:
/// the bar, a button, the stick or the camera.
///
/// **Asked of the game, not drawn from the rule.** Every cell is a fresh
/// [`crate::platform::touch::Touch`] handed a real landing and a real push,
/// and coloured by what came out -- so the picture is of the hit-testing
/// as it stands, whatever the rule in the code says it is. The bar is
/// asked first, through the growth it is drawn with, because that is the
/// order the frame asks in (`frame::events::touch_to_event`).
///
/// Green is the stick, blue the camera, orange a button, yellow the bar.
/// `UI_SNAPSHOT_TAG` names the file, so a before and an after can sit in
/// one folder.
///
/// ```text
/// UI_SNAPSHOT_SIZE=2712x1220 UI_SNAPSHOT_SCALE=1.5 UI_SNAPSHOT_TAG=after ///   UI_SNAPSHOT_DIR=shots cargo test -p primitive_client --lib ///   touch_zones_snapshot -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a tool: writes a PNG of where each kind of touch lands"]
fn touch_zones_snapshot() {
    wear_the_skin();
    use crate::platform::touch::{Hit, Touch};
    use crate::platform::{Size, TouchPhase};
    use crate::settings::TouchLayout;
    use crate::ui::widgets::{Painter, Rect};

    let out = std::env::var("UI_SNAPSHOT_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("UI_SNAPSHOT_TAG").unwrap_or_else(|_| "now".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let font = FontAtlas::for_size(32, 1_000);
    let size = Size::new(width(), height());
    let (w, h) = (width() as f32, height() as f32);
    let aspect = w / h;
    let scale = ui_scale();
    let now = std::time::Instant::now();
    let to_ui = |x: f32, y: f32| {
        crate::ui::widgets::cursor_to_ui((x as f64, y as f64), (width(), height()), 1.0)
    };

    const STICK: [f32; 4] = [0.20, 0.85, 0.30, 0.45];
    const LOOK: [f32; 4] = [0.20, 0.45, 0.95, 0.40];
    const BUTTON: [f32; 4] = [0.98, 0.55, 0.10, 0.55];
    const BAR: [f32; 4] = [0.98, 0.90, 0.15, 0.55];
    const NOTHING: [f32; 4] = [0.0, 0.0, 0.0, 0.0];

    // The belt underneath and the zones over it, translucent, so the
    // slots show through the colour that says the bar has them.
    let mut belt = belt_stand_in(font, 0);
    crate::ui::widgets::scale_about(
        &mut belt,
        crate::ui::widgets::anchor::BOTTOM(aspect),
        crate::ui::hud::belt_growth(aspect, scale, true),
    );
    let mut painter = Painter::onto(font, belt);
    let step = (h / 120.0).max(4.0);
    let mut y = 0.0;
    while y < h {
        let mut x = 0.0;
        while x < w {
            let (cx, cy) = (x + step / 2.0, y + step / 2.0);
            let authored = crate::ui::widgets::unscale_about(
                to_ui(cx, cy),
                crate::ui::widgets::anchor::BOTTOM(aspect),
                crate::ui::hud::belt_growth(aspect, scale, true),
            );
            let colour = if crate::ui::hotbar::slot_at(
                authored.0,
                authored.1,
                crate::logic::inventory::HOTBAR_SLOTS,
            )
            .is_some()
            {
                BAR
            } else {
                let mut touch = Touch::default();
                touch.resize(size, TouchLayout::default(), scale);
                if let Hit::Pressed(_) = touch.handle(1, TouchPhase::Started, cx, cy, now) {
                    BUTTON
                } else {
                    // A push the length of the ring, sideways: the stick
                    // answers it and the camera turns by it, so the two
                    // are told apart by which of them heard it.
                    let push = touch.layout().stick.radius();
                    touch.handle(1, TouchPhase::Moved, cx + push, cy, now);
                    if touch.stick() != (0.0, 0.0) {
                        STICK
                    } else if touch.take_look_delta() != (0.0, 0.0) {
                        LOOK
                    } else {
                        NOTHING
                    }
                }
            };
            if colour[3] > 0.0 {
                let (x0, y1) = to_ui(x, y);
                let (x1, y0) = to_ui(x + step, y + step);
                painter.quad(Rect::new(x0, y0, x1, y1), colour);
            }
            x += step;
        }
        y += step;
    }
    let zones = painter.into_vertices();
    // The controls as the game lays them out with nothing in the hands --
    // SHIELD and the act button are off the glass then -- idle, and once
    // more with a thumb walking from the middle of the zone.
    let mut glass = Touch::default();
    glass.resize(size, TouchLayout::default(), scale);
    let mut thumbs = Painter::onto(font, zones.clone());
    crate::ui::hud::touch_controls(&mut thumbs, glass.layout(), |_| false, None, Language::English);
    write(&format!("{out}/touch_zones_{tag}.png"), &thumbs.into_vertices(), font);
    let landed = (w * 0.30, h * 0.62);
    glass.handle(1, TouchPhase::Started, landed.0, landed.1, now);
    glass.handle(1, TouchPhase::Moved, landed.0 + h * 0.08, landed.1 - h * 0.10, now);
    let mut walking = Painter::onto(font, zones);
    crate::ui::hud::touch_controls(&mut walking, glass.layout(), |_| false, glass.stick_thumb(), Language::English);
    write(&format!("{out}/touch_zones_{tag}_walking.png"), &walking.into_vertices(), font);
    println!("wrote the touch zones to {out}");
}

use crate::ui::preview::skin_picture;

/// The one place linear light becomes a colour byte -- the surface's own
/// job in the real frame. See `ground`.
fn save_png(path: &str, pixels: &[Pixel]) {
    let mut flat = Vec::with_capacity(pixels.len() * 4);
    for pixel in pixels {
        flat.extend_from_slice(&[
            to_srgb(pixel[0]),
            to_srgb(pixel[1]),
            to_srgb(pixel[2]),
            255,
        ]);
    }
    let image: image::RgbaImage =
        image::ImageBuffer::from_raw(width(), height(), flat).expect("the buffer is the right size");
    image.save(path).expect("write png");
}

// ---- block models ----
//
// **The blocks that are not boxes.** A drying rack is five poles and a
// skin (see `mesh::rack_block`), and there is no way to judge five poles
// from the numbers: the question is whether it reads as a frame with a
// hide stretched in it from a few paces away, and the only way to answer
// that is to look.
//
// Drawn through the mesher's own emitter, so what is on the picture is
// what the game builds -- the same reason the view model has a tool.

/// Draws the drying rack, loaded and empty, into PNGs.
///
/// ```text
/// BLOCK_MODEL_DIR=shots cargo test -p primitive_client --lib \
///     block_models -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a tool: draws a block model for a person to look at"]
fn block_models() {
    use primitive_shared::types::{faced, rack_with_hide, Facing, BLOCK_DRYING_RACK, BLOCK_LOG};

    let out = std::env::var("BLOCK_MODEL_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");

    let layers = FaceLayers::numbered_for_test();
    // Which file each layer the model uses is a picture of. The model
    // asks for three; anything else it grew would show up as magenta.
    //
    // **Masked to eight bits**, which is all a terrain vertex carries
    // for a layer (see `Vertex::tinted`): the numbered fixture hands out
    // bigger numbers than that, and comparing the untruncated one
    // silently drops every quad wearing it.
    let pole = layers.layer_for_face(BLOCK_LOG, 2);
    let bar = layers.layer_for_face(primitive_shared::types::BLOCK_STRIPPED_LOG, 2);
    let hide = layers.stretched_hide();
    let sheets = [
        (pole & 0xFF, sprite("terrain/log_side.png")),
        (bar & 0xFF, sprite("terrain/log_top.png")),
        (hide & 0xFF, sprite("hide/stretched_hide.png")),
    ];

    for (name, block) in [
        ("rack_loaded", rack_with_hide(faced(BLOCK_DRYING_RACK, Facing::East), true)),
        ("rack_empty", faced(BLOCK_DRYING_RACK, Facing::East)),
    ] {
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        crate::engine::mesh::rack_block(
            [0.0, 0.0, 0.0],
            block,
            crate::engine::mesh::RackColumns::Lone,
            &layers,
            0xFF,
            &mut vertices,
            &mut indices,
        );
        draw_block_model(&format!("{out}/{name}.png"), &vertices, &sheets);
    }
    println!("wrote the block models to {out}");
}

/// The meshed rack with every face painted by its face index, for
/// hunting geometry that stands where no face should be.
///
/// ```text
/// BLOCK_MODEL_DIR=shots cargo test -p primitive_client --lib \
///     rack_face_debug -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a tool: paints the meshed rack's faces by index for a person to look at"]
fn rack_face_debug() {
    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{
        faced, Chunk, ChunkPos, Facing, BLOCK_AIR, BLOCK_DRYING_RACK, BLOCK_GRASS,
        CHUNK_SIZE_X, CHUNK_SIZE_Z, CHUNK_VOLUME,
    };

    let out = std::env::var("BLOCK_MODEL_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");

    let pos = ChunkPos::new(0, 0);
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    for z in 0..CHUNK_SIZE_Z {
        for x in 0..CHUNK_SIZE_X {
            blocks[Chunk::index(x, 0, z)] = BLOCK_GRASS;
        }
    }
    // **Loaded**, because the skin is geometry too and the artefact
    // being hunted showed on a loaded frame.
    blocks[Chunk::index(4, 1, 8)] = primitive_shared::types::rack_with_hide(
        faced(BLOCK_DRYING_RACK, Facing::South),
        true,
    );
    let mut chunks = ChunkManager::new(4);
    chunks.insert(Chunk { pos, blocks });
    let mut light = LightMap::new();
    light.load_chunk(&chunks, pos);
    let mut cache = crate::engine::mesh::Neighbourhood::default();
    cache.fill(pos, &chunks, &light);
    let mut mesh = crate::engine::mesh::MeshBuffers::default();
    crate::engine::mesh::build_mesh(
        pos,
        &cache,
        &FaceLayers::empty_for_test(),
        &primitive_shared::worldgen::WorldGen::new(0),
        &mut mesh,
    );

    // The rack's own quads, moved to the origin, wearing their face
    // index as their layer -- so the flat sheets below become the key.
    let mut vertices = Vec::new();
    for quad in mesh.vertices.chunks_exact(4) {
        // Everything standing in the rack's cell, its floor included --
        // an earlier cut of this filter demanded every corner be
        // *above* the floor, which quietly threw away the uprights'
        // side faces, the very quads a blade would hide in.
        let near = quad.iter().all(|v| {
            (3.5..=5.5).contains(&v.position[0])
                && (1.0 - 1e-3..=2.0 + 1e-3).contains(&v.position[1])
                && (7.5..=9.5).contains(&v.position[2])
        });
        // ...but not the ground it stands on: a grass face spans the
        // whole cell, and nothing in this model does.
        let full_cell = quad
            .iter()
            .map(|v| v.position[0])
            .fold(f32::MIN, f32::max)
            - quad.iter().map(|v| v.position[0]).fold(f32::MAX, f32::min)
            > 0.99;
        if !near || full_cell {
            continue;
        }
        for v in quad {
            let face = (v.light() >> 10) & 7;
            vertices.push(crate::engine::mesh::Vertex::new(
                [v.position[0] - 4.0, v.position[1] - 1.0, v.position[2] - 8.0],
                v.uv(),
                face,
                v.light(),
            ));
        }
    }

    let key = [
        [220u8, 40, 40],   // 0 +Y red
        [40, 60, 220],     // 1 -Y blue
        [40, 200, 60],     // 2 +X green
        [230, 220, 40],    // 3 -X yellow
        [40, 210, 210],    // 4 +Z cyan
        [220, 60, 220],    // 5 -Z magenta
    ];
    let sheets: Vec<(u32, image::RgbaImage)> = key
        .iter()
        .enumerate()
        .map(|(face, colour)| {
            let mut img = image::RgbaImage::new(2, 2);
            for p in img.pixels_mut() {
                *p = image::Rgba([colour[0], colour[1], colour[2], 255]);
            }
            (face as u32, img)
        })
        .collect();
    // The numbers, because a picture of a thin blade cannot say which
    // box grew it. One line per quad: which way it faces, and the box
    // it spans in sixteenths of the cell.
    const FACE_NAMES: [&str; 6] = ["+Y top", "-Y bottom", "+X east", "-X west", "+Z south", "-Z north"];
    println!("{} quads:", vertices.len() / 4);
    for quad in vertices.chunks_exact(4) {
        let span = |axis: usize| {
            let lo = quad.iter().map(|v| v.position[axis]).fold(f32::MAX, f32::min) * 16.0;
            let hi = quad.iter().map(|v| v.position[axis]).fold(f32::MIN, f32::max) * 16.0;
            (lo, hi)
        };
        let (x0, x1) = span(0);
        let (y0, y1) = span(1);
        let (z0, z1) = span(2);
        let face = quad[0].tex_layer() as usize;
        println!(
            "  {:<10} x {:5.1}..{:5.1}  y {:5.1}..{:5.1}  z {:5.1}..{:5.1}",
            FACE_NAMES.get(face).copied().unwrap_or("?"),
            x0, x1, y0, y1, z0, z1
        );
    }

    // Two seats. The three-quarter one is how a model is judged; the
    // close, wide-angle one is where the blades were photographed, and
    // an artefact that only shows from one seat is exactly the kind
    // this tool exists to name.
    draw_block_model_from(
        &format!("{out}/rack_faces.png"),
        &vertices,
        &sheets,
        glam::Vec3::new(2.3, 1.9, 2.6),
        glam::Vec3::new(0.5, 0.55, 0.5),
        40.0,
    );
    draw_block_model_from(
        &format!("{out}/rack_faces_near.png"),
        &vertices,
        &sheets,
        glam::Vec3::new(0.5, 0.7, 1.35),
        glam::Vec3::new(0.5, 0.55, 0.5),
        95.0,
    );
    println!("wrote the face-debug model to {out}");
}

/// One of the game's own textures, decoded.
fn sprite(name: &str) -> image::RgbaImage {
    let bytes = crate::embedded::texture(name).expect("a texture this build ships");
    image::load_from_memory(bytes).expect("a PNG").to_rgba8()
}

/// Rasterises a model's quads from a three-quarter view.
///
/// Painter's algorithm on the far corner of each quad, which for a
/// handful of boxes standing in one cell is the same answer a depth
/// buffer would give and a tenth of the code.
fn draw_block_model(
    path: &str,
    vertices: &[crate::engine::mesh::Vertex],
    sheets: &[(u32, image::RgbaImage)],
) {
    // Looking down at the cell from off one corner, which is how the
    // reference for this model was drawn and roughly how a player meets
    // one.
    draw_block_model_from(
        path,
        vertices,
        sheets,
        glam::Vec3::new(2.3, 1.9, 2.6),
        glam::Vec3::new(0.5, 0.55, 0.5),
        40.0,
    );
}

/// The same, from a seat the caller picks.
///
/// **A model has to be judged from more than one chair.** Three
/// separate artefacts in this file's history were invisible from the
/// three-quarter view above and obvious from a pace away with a wide
/// lens, which is where a player actually stands.
fn draw_block_model_from(
    path: &str,
    vertices: &[crate::engine::mesh::Vertex],
    sheets: &[(u32, image::RgbaImage)],
    eye: glam::Vec3,
    at: glam::Vec3,
    fov_degrees: f32,
) {
    let mut pixels: Vec<Pixel> =
        vec![[from_srgb(58), from_srgb(62), from_srgb(70), 1.0]; (width() * height()) as usize];

    let view = glam::Mat4::look_at_rh(eye, at, glam::Vec3::Y);
    let projection = glam::Mat4::perspective_rh(
        fov_degrees * std::f32::consts::PI / 180.0,
        width() as f32 / height() as f32,
        0.05,
        20.0,
    );
    let clip = projection * view;

    let mut quads: Vec<&[crate::engine::mesh::Vertex]> = vertices.chunks_exact(4).collect();
    quads.sort_by(|a, b| {
        let depth = |quad: &&[crate::engine::mesh::Vertex]| {
            quad.iter()
                .map(|v| (glam::Vec3::from_array(v.position) - eye).length())
                .fold(0.0f32, f32::max)
        };
        depth(b).partial_cmp(&depth(a)).unwrap_or(std::cmp::Ordering::Equal)
    });

    for quad in quads {
        let Some((_, sheet)) = sheets.iter().find(|(layer, _)| *layer == quad[0].tex_layer())
        else {
            continue;
        };
        let screen: Vec<(f32, f32)> = quad
            .iter()
            .map(|v| {
                let point = clip * glam::Vec3::from_array(v.position).extend(1.0);
                let ndc = point.truncate() / point.w.max(1e-6);
                (
                    (ndc.x * 0.5 + 0.5) * width() as f32,
                    (1.0 - (ndc.y * 0.5 + 0.5)) * height() as f32,
                )
            })
            .collect();
        // The light word the mesher packed, read back as the shade the
        // shader would give this face -- so a picture of a pole has the
        // same four sides the game draws.
        let face = (quad[0].packed >> 10) & 0b111;
        let lit = match face {
            0 => 1.0,
            1 => 0.55,
            2 | 3 => 0.80,
            _ => 0.68,
        };
        // In pictures, as the shader reads them: `uv()` decodes a fine
        // coordinate the way `terrain_vertex` does, so a cut model face
        // is drawn here as the game draws it -- see `mesh::FINE_UV_BIT`.
        let uvs: Vec<(f32, f32)> = quad.iter().map(|v| (v.uv()[0], v.uv()[1])).collect();
        for triangle in [[0usize, 1, 2], [0, 2, 3]] {
            fill_triangle(
                &mut pixels,
                [screen[triangle[0]], screen[triangle[1]], screen[triangle[2]]],
                [uvs[triangle[0]], uvs[triangle[1]], uvs[triangle[2]]],
                sheet,
                lit,
            );
        }
    }
    save_png(path, &pixels);
}

// ---- the view model ----
//
// **The one thing on screen that is not a flat panel.** The grip a tool
// is held in is four angles -- a centre, a scale, a yaw and a roll --
// that mean nothing apart from each other, and the only honest way to
// tune one is to look at the result. Doing that in the game means
// building, launching, finding a tree and taking a photograph; doing it
// here means running one test.
//
// It draws the same transform the game does (`hand::item_transform`)
// through the same projection (`HAND_FOV_Y`, 70 degrees), so a pose that
// reads here reads in the frame.

/// Draws whatever is in the hand into a PNG, from the eye's own seat.
///
/// ```text
/// HAND_POSE_DIR=shots cargo test -p primitive_client --lib \
///     hand_pose -- --ignored --nocapture
/// ```
///
/// `--lib`, not `--bin primitive_client`: every runbook line in this
/// crate said the binary, `main.rs` carries no tests, and the filter
/// therefore matched nothing and printed "running 0 tests" -- a tool
/// that looks like it ran and writes no picture.
#[test]
#[ignore = "a tool: draws the grip a tool is held in for a person to look at"]
fn hand_pose() {
    let out = std::env::var("HAND_POSE_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    // Tools *and* materials, because they are held differently and the
    // difference is the whole point of `hand::held_scale`. Holding a
    // lump of native copper in the grip of an axe is what this tool
    // would have caught: it covered the bottom-right quarter of the
    // frame, and nothing here drew anything but a tool.
    for (texture, block) in [
        ("tools/stone_axe.png", "stone_axe"),
        ("tools/stone_pickaxe.png", "stone_pickaxe"),
        ("tools/flint_knife.png", "flint_knife"),
        ("metal/native_copper.png", "native_copper"),
        ("tools/flint.png", "flint"),
        ("plants/stick.png", "stick"),
        ("plants/fiber.png", "fiber"),
        // The torch, alight: the one held thing with something drawn
        // *over* it. The flame is a separate quad and its own light, so
        // a grip that looked right for an axe can still be wrong here.
        ("tools/torch_lit.png", "torch_lit"),
        ("tools/torch.png", "torch"),
        // The spear, which is the one thing here held by its *ends*
        // rather than by a pair of angles -- pointing down the line of
        // sight, so what this draws is mostly foreshortening. See
        // `hand::spear_transform`; a painter with no depth buffer is
        // the wrong tool for judging a plate seen at an angle, so this
        // is a sanity check and the photograph in the game is the
        // proof.
        ("tools/flint_spear.png", "flint_spear"),
    ] {
        let name = texture.rsplit('/').next().unwrap_or(texture);
        draw_held(&format!("{out}/hand_{name}"), texture, block);
    }
    println!("wrote the view model to {out}");
}

/// One thing, in the hand, at rest.
fn draw_held(path: &str, texture: &str, block_name: &str) {
    use crate::engine::item_model::{ItemModel, ItemVertex};

    let bytes = crate::embedded::texture(texture).expect("a picture this build ships");
    let sprite = image::load_from_memory(bytes).expect("a PNG").to_rgba8();
    let model = ItemModel::from_image(&sprite);
    let block = primitive_shared::types::ALL_BLOCK_IDS
        .iter()
        .find(|(_, name)| *name == block_name)
        .map(|&(id, _)| id)
        .expect("a block this build knows");

    let mut vertices: Vec<ItemVertex> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    model.append_transformed(
        &mut vertices,
        &mut indices,
        // The whole transform the game uses, slide and all -- see
        // `hand::held_transform`. Taking only the grip would draw a
        // torch a fifth of its own length away from where the player
        // sees it, which is the one thing this tool exists not to do.
        crate::logic::hand::held_transform(glam::Mat4::IDENTITY, block, &model),
        0,
        15,
        0,
    );

    // The world behind the hand, so the pose is judged against
    // something: a horizon and the crosshair the tool is meant to be
    // pointing past.
    let mut pixels: Vec<Pixel> =
        vec![[from_srgb(104), from_srgb(138), from_srgb(176), 1.0]; (width() * height()) as usize];
    for y in height() / 2..height() {
        for x in 0..width() {
            pixels[(y * width() + x) as usize] =
                [from_srgb(92), from_srgb(116), from_srgb(78), 1.0];
        }
    }

    let projection = glam::Mat4::perspective_rh(
        70.0 * std::f32::consts::PI / 180.0,
        width() as f32 / height() as f32,
        0.01,
        4.0,
    );

    // Painter's algorithm, back to front. A depth buffer would be more
    // correct and this is a picture of forty quads: the far plate is
    // drawn, then the rim, then the near plate, and the order is what
    // the eye would see anyway.
    let mut quads: Vec<[ItemVertex; 4]> = vertices
        .chunks_exact(4)
        .map(|quad| [quad[0], quad[1], quad[2], quad[3]])
        .collect();
    quads.sort_by(|a, b| {
        let depth = |quad: &[ItemVertex; 4]| {
            quad.iter().map(|v| v.position[2]).sum::<f32>() / 4.0
        };
        depth(a).partial_cmp(&depth(b)).unwrap_or(std::cmp::Ordering::Equal)
    });

    for quad in &quads {
        let corners: Vec<glam::Vec3> = quad
            .iter()
            .map(|v| glam::Vec3::from_array(v.position))
            .collect();
        // Flat shading off the winding, exactly the way the hand's own
        // vertices take their light -- see `hand::push_quad`.
        let normal = (corners[1] - corners[0])
            .cross(corners[2] - corners[1])
            .normalize_or_zero();
        let lit = 0.55 + 0.45 * normal.dot(glam::Vec3::new(-0.3, 0.8, 0.5).normalize()).max(0.0);
        let screen: Vec<(f32, f32)> = corners
            .iter()
            .map(|&point| {
                let clip = projection * point.extend(1.0);
                let ndc = clip.truncate() / clip.w.max(1e-6);
                (
                    (ndc.x * 0.5 + 0.5) * width() as f32,
                    (1.0 - (ndc.y * 0.5 + 0.5)) * height() as f32,
                )
            })
            .collect();
        let uvs: Vec<(f32, f32)> = quad.iter().map(|v| (v.uv[0], v.uv[1])).collect();
        for triangle in [[0usize, 1, 2], [0, 2, 3]] {
            fill_triangle(
                &mut pixels,
                [screen[triangle[0]], screen[triangle[1]], screen[triangle[2]]],
                [uvs[triangle[0]], uvs[triangle[1]], uvs[triangle[2]]],
                &sprite,
                lit,
            );
        }
    }

    // The crosshair, last and over everything: what the tool is supposed
    // to be aimed past.
    for offset in -10i32..=10 {
        for (x, y) in [
            (width() as i32 / 2 + offset, height() as i32 / 2),
            (width() as i32 / 2, height() as i32 / 2 + offset),
        ] {
            pixels[(y as u32 * width() + x as u32) as usize] =
                [from_srgb(250), from_srgb(250), from_srgb(250), 1.0];
        }
    }
    save_png(path, &pixels);
}

/// One textured triangle, nearest-sampled, with alpha as a cutout.
fn fill_triangle(
    pixels: &mut [Pixel],
    points: [(f32, f32); 3],
    uvs: [(f32, f32); 3],
    sprite: &image::RgbaImage,
    lit: f32,
) {
    let min_x = points.iter().map(|p| p.0).fold(f32::MAX, f32::min).floor().max(0.0) as u32;
    let max_x = (points.iter().map(|p| p.0).fold(f32::MIN, f32::max).ceil() as i64)
        .clamp(0, width() as i64) as u32;
    let min_y = points.iter().map(|p| p.1).fold(f32::MAX, f32::min).floor().max(0.0) as u32;
    let max_y = (points.iter().map(|p| p.1).fold(f32::MIN, f32::max).ceil() as i64)
        .clamp(0, height() as i64) as u32;
    let area = edge(points[0], points[1], points[2]);
    if area.abs() < 1e-6 {
        return;
    }
    for y in min_y..max_y {
        for x in min_x..max_x {
            let at = (x as f32 + 0.5, y as f32 + 0.5);
            let w0 = edge(points[1], points[2], at) / area;
            let w1 = edge(points[2], points[0], at) / area;
            let w2 = edge(points[0], points[1], at) / area;
            if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                continue;
            }
            let u = w0 * uvs[0].0 + w1 * uvs[1].0 + w2 * uvs[2].0;
            let v = w0 * uvs[0].1 + w1 * uvs[1].1 + w2 * uvs[2].1;
            // Wrapped rather than clamped: a block model maps its
            // texture by *size* and a pole two metres long asks for the
            // picture twice, exactly as the game's sampler repeats it.
            let sx = ((u * sprite.width() as f32) as i32).rem_euclid(sprite.width() as i32) as u32;
            let sy = ((v * sprite.height() as f32) as i32).rem_euclid(sprite.height() as i32) as u32;
            let texel = sprite.get_pixel(sx, sy).0;
            if texel[3] < 128 {
                continue;
            }
            let at = (y * width() + x) as usize;
            for channel in 0..3 {
                // **Shaded on the byte and then decoded**, which keeps
                // these model pictures exactly what they were: `lit` was
                // chosen by looking at them, and moving the shading into
                // linear light would darken every one of them by the
                // amount that argument was settled with. The UI's colours
                // are the thing this pass was about; a block model
                // preview is not drawn by `hotbar.wgsl` at all.
                pixels[at][channel] =
                    from_srgb((texel[channel] as f32 * lit).clamp(0.0, 255.0) as u8);
            }
        }
    }
}

fn edge(a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> f32 {
    (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)
}

/// Every screen a player can open, in English and in Russian, at whatever
/// size `UI_SNAPSHOT_SIZE` says -- the audit's before-and-after.
///
/// **One test for all of them, because the argument is between them.** The
/// tools above were each written beside one screen by whoever was building
/// it, and each answers "does this screen look right"; none of them answers
/// "do these screens look like one game", which is the question a folder of
/// them side by side is for. Run once a size:
///
/// ```text
/// UI_SNAPSHOT_SIZE=2712x1220 UI_SNAPSHOT_SCALE=1.5 PRIMITIVE_TOUCH_UI=1 \
///   UI_SNAPSHOT_DIR=shots/ui_audit/after/phone cargo test -p primitive_client \
///   --lib ui_audit_snapshot -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a tool: writes PNGs of every screen for a person to look at"]
fn ui_audit_snapshot() {
    wear_the_skin();
    use crate::ui::inventory_screen::Vitals;
    use crate::ui::station_screen::{jobs_of, StationScreen};
    use primitive_shared::minigame::{tolerance, Game};
    use primitive_shared::quality::Quality;
    use primitive_shared::tools::with_edge;
    use primitive_shared::types::{BLOCK_BRONZE_AXE, BLOCK_COOKED_MEAT, BLOCK_COPPER_SAW};

    let out = std::env::var("UI_SNAPSHOT_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let font = FontAtlas::for_size(32, 1_000);
    let layers = FaceLayers::empty_for_test();
    let aspect = width() as f32 / height() as f32;
    let touch = crate::ui::widgets::touch_layout();

    // A pack whose belt carries every mark a slot can wear, side by side:
    // fine and poor, dull and blunt, worn, a jug with grain in it, and one
    // tool that is all of dull, worn and fine at once -- the slot where the
    // corners would fight if they were going to.
    let mut pack = a_playing_pack();
    pack.open_backpack();
    for (slot, stack) in [
        (0, Stack::new(BLOCK_COOKED_MEAT, 5).with_quality(Quality::from_fraction(0.97))),
        (1, Stack::new(BLOCK_COOKED_MEAT, 2).with_quality(Quality::from_fraction(0.05))),
        (2, Stack::new(with_edge(BLOCK_COPPER_SAW, 2), 1)),
        (3, Stack::new(with_edge(BLOCK_BRONZE_AXE, 3), 1)),
        (4, Stack::worn(with_edge(BLOCK_BRONZE_AXE, 2), 1, 400).with_quality(Quality::from_fraction(0.97))),
        (5, primitive_shared::inventory::filled_jug(primitive_shared::types::BLOCK_SEEDS, 11)),
    ] {
        pack.take_slot(slot);
        pack.put_in_slot(slot, stack);
    }
    for square in [0, 3, 7] {
        pack.put_in_slot(primitive_shared::inventory::SLOTS + square, Stack::new(BLOCK_CLAY, 9 + square as u32));
    }
    let pack_scale = crate::ui::inventory_screen::grow_by(snapshot_layout());
    let poorly = Vitals {
        detailed: false,
        health: 0.35,
        nourishment: 0.2,
        stamina: 0.5,
        body: crate::ui::hud::BodyGauges {
            // Cold -- past `CHILLED`, short of freezing -- so the HUD's
            // thermometer is on the picture: at 33 degrees, which this
            // was, the body is comfortable and the gauge hides, and
            // "every gauge in a bad state" had one gauge missing.
            temperature_c: 15.0,
            comfort: primitive_shared::body::Comfort::of(15.0),
            hydration: 0.15,
            fatigue: 0.8,
            injuries: snapshot_wounds(),
            wetness: 0.6,
            grime: 0.5,
            recovery: 0.6,
            diet_groups: 1,
            ..crate::ui::hud::BodyGauges::default()
        },
    };

    for (language, lang) in [(Language::English, "en"), (Language::Russian, "ru")] {
        let shot = |name: &str, vertices: &[HotbarVertex], grown: f32| {
            write_grown(&format!("{out}/{name}_{lang}.png"), vertices, font, grown);
        };

        // The pack's three pages, and a slot tooltip over the marked belt.
        for (tab, name) in [
            (crate::ui::inventory_screen::Tab::Health, "inv_health"),
            (crate::ui::inventory_screen::Tab::Pack, "inv_pack"),
            (crate::ui::inventory_screen::Tab::Backpack, "inv_rucksack"),
            // A page of its own on both shapes now (`ui::craft_menu`).
            (crate::ui::inventory_screen::Tab::Make, "inv_make"),
            (crate::ui::inventory_screen::Tab::Learn, "inv_path"),
        ] {
            let mut screen = InventoryScreen::new();
            screen.open = true;
            screen.sync(&pack);
            screen.set_tab(tab);
            let hover = crate::ui::inventory_screen::slot_rect(4);
            screen.set_cursor(Some((hover.centre_x(), hover.centre_y())));
            if tab == crate::ui::inventory_screen::Tab::Make {
                // What a player a day in knows: the pack's kinds and the
                // leather of a first hide, so the grid has pictures in grey
                // after the bright ones -- and the card a tunic short of
                // leather, written in red, under the pointer.
                screen.set_known(primitive_shared::discovery::Discovered::from_kinds(
                    pack.slots().iter().flatten().map(|s| s.block).chain([primitive_shared::types::BLOCK_LEATHER, primitive_shared::types::BLOCK_FIBER]),
                ));
                let list = screen.shown(&pack);
                let tunic = primitive_shared::crafting::RECIPES.iter().position(|r| r.name == "hide tunic");
                if let Some(place) = list.iter().position(|&i| Some(i) == tunic) {
                    while !crate::ui::craft_menu::on_screen(list.len(), screen.recipe_scroll(), crate::ui::inventory_screen::make_band()).contains(&place) {
                        screen.scroll_recipes(1, &pack);
                    }
                    let cell = screen.cell_rect(place, &pack);
                    screen.set_cursor(Some((cell.centre_x(), cell.centre_y())));
                }
            }
            let mut v = Vec::new();
            // Part way up the ladder, so the path page has lit rungs,
            // dim ones and a rung wanting something never held.
            let seen = primitive_shared::discovery::Discovered::from_kinds([
                primitive_shared::types::BLOCK_PEBBLE,
                primitive_shared::types::BLOCK_FLINT_FLAKE,
                primitive_shared::types::BLOCK_CAMPFIRE,
                primitive_shared::types::BLOCK_KILN,
                primitive_shared::types::BLOCK_COPPER_INGOT,
            ]);
            let keys = crate::ui::keybinds::Keybinds::default();
            screen.build_into(font, &layers, &pack, &primitive_shared::inventory::Equipment::new(), &snapshot_wounds(), &poorly, crate::ui::ladder_screen::Learning { discovered: &seen, keys: &keys }, language, &mut v);
            shot(name, &v, pack_scale);
        }
        // The making page with the pointer on a picture the pack can make,
        // so its card is the hovered one (the name is the old note's, kept
        // so a golden frame names the same thing it always did: the screen
        // with a recipe under the pointer).
        {
            let mut screen = InventoryScreen::new();
            screen.open = true;
            screen.sync(&pack);
            screen.set_tab(crate::ui::inventory_screen::Tab::Make);
            let cell = screen.cell_rect(0, &pack);
            screen.set_cursor(Some((cell.centre_x(), cell.centre_y())));
            shot("inv_recipe_tip", &screen.build(font, &layers, &pack, 0.7, language), pack_scale);
        }

        // Containers: chest, body with its rucksack page, bags, hearth, rack.
        let container = |kind: ContainerKind, contents: Inventory, block, name: &str, hover: Option<(f32, f32)>| {
            let mut screen = ChestScreen::new();
            screen.show((0, 0, 0), contents, Some(block), kind, None, None);
            screen.set_cursor(hover);
            shot(name, &screen.build(font, &layers, &pack, language), screen.grow_by(snapshot_layout()));
        };
        let chest_hover = crate::ui::chest_screen::slot_rect(primitive_shared::protocol::Side::Chest, 1);
        container(ContainerKind::Chest, a_full_chest(), primitive_shared::types::BLOCK_CHEST, "chest", Some((chest_hover.centre_x(), chest_hover.centre_y())));
        container(ContainerKind::Saddlebags, a_full_chest(), primitive_shared::types::BLOCK_SADDLEBAGS, "bags", None);
        {
            let mut contents = Inventory::body(true);
            for offset in [0, 3, 11] {
                contents.put_in_slot(primitive_shared::inventory::CORPSE_COMPARTMENT.start + offset, Stack::new(BLOCK_FLINT, 3));
            }
            let mut body = ChestScreen::new();
            body.show((0, 0, 0), contents, Some(primitive_shared::types::BLOCK_CORPSE), ContainerKind::Chest, None, None);
            let tab = crate::ui::chest_screen::page_tab_rect(true);
            body.set_cursor(Some((tab.centre_x(), tab.centre_y())));
            let _ = body.click(&pack, crate::ui::inventory_screen::Button::Left, false, false);
            shot("corpse_rucksack", &body.build(font, &layers, &pack, language), body.grow_by(snapshot_layout()));
        }
        {
            let mut kiln = ChestScreen::new();
            kiln.show(
                (0, 0, 0),
                a_working_kiln(),
                Some(primitive_shared::types::BLOCK_KILN_LIT),
                ContainerKind::Hearth(hearth::Kind::Kiln),
                Some(HearthState { fuel_left: 74.0, progress: 0.42, degrees: 1180.0, needs: hearth::COPPER_MELTS_C, wet: false }),
                None,
            );
            shot("hearth", &kiln.build(font, &layers, &pack, language), kiln.grow_by(snapshot_layout()));
            let mut rack = ChestScreen::new();
            rack.show(
                (0, 0, 0),
                a_loaded_rack(),
                Some(primitive_shared::types::BLOCK_DRYING_RACK),
                ContainerKind::Rack,
                None,
                Some(RackState { progress: 0.38, rate: 0.0, wet: true, near_fire: false }),
            );
            shot("rack", &rack.build(font, &layers, &pack, language), rack.grow_by(snapshot_layout()));
        }

        // The four stations, at rest and mid-run.
        for (game, name) in [(Game::Anvil, "anvil"), (Game::Wheel, "wheel"), (Game::Whet, "whet"), (Game::Saw, "saw")] {
            let mut list = StationScreen::new();
            list.asked_to_open();
            list.show(game, tolerance(None));
            let row = crate::ui::station_screen::Panel::for_game(game).row(0);
            list.set_cursor(Some((row.centre_x(), row.centre_y())));
            let mut v = Vec::new();
            list.build_into(font, &layers, language, &mut v);
            shot(&format!("{name}_list"), &v, list.grow_by(snapshot_layout()));
            if let Some(&job) = jobs_of(game).first() {
                let run = StationScreen::mid_run(game, tolerance(None), job, 0x5EED, 900);
                let mut v = Vec::new();
                run.build_into(font, &layers, language, &mut v);
                shot(&format!("{name}_run"), &v, run.grow_by(snapshot_layout()));
            }
        }

        // The death notice.
        {
            let mut death = crate::ui::death::DeathScreen::new();
            death.open(crate::ui::names::death_cause("fell from a great height", language).into_owned());
            for _ in 0..40 {
                death.tick(0.05);
            }
            shot("death", &death.build(font, language), crate::ui::death::grow_by(snapshot_layout()));
        }

        // The whole HUD at once: every gauge in a bad state, a refusal, the
        // line, the sail with the compass beside it, the sky's word and --
        // on a phone -- the thumbs. Nobody plays with all of it up, and that
        // is the point: anything that can collide does so here.
        {
            use crate::ui::widgets::{anchor, scale_about, Painter};
            let mut v = belt_stand_in(font, 0);
            let refusal = match language {
                Language::Russian => "возвращён: слишком далеко от мира",
                _ => "moved back: too far from the world",
            };
            // Grown as `frame::interface` grows it: the belt about the
            // bottom, the gauges' panel about its own corner.
            let gauges = crate::ui::hud::build_into(
                font,
                0.2,
                false,
                0.4,
                0.15,
                poorly.body,
                &pack,
                pack.total_weight(),
                language,
                Some((refusal, 1.0)),
                &mut crate::ui::hud::Attention::default(),
                std::time::Instant::now(),
                aspect,
                &mut v,
            );
            let belt = crate::ui::hud::belt_growth(aspect, ui_scale(), touch);
            scale_about(&mut v[..gauges.range.start], anchor::BOTTOM(aspect), belt);
            scale_about(&mut v[gauges.range.clone()], gauges.anchor, gauges.growth(ui_scale()));

            let mut line = Painter::onto(font, Vec::new());
            crate::ui::hud::line_gauge(&mut line, crate::ui::hud::LineGauge::reading(Some(0.6), None, None, Some(0.8)));
            let mut line = line.into_vertices();
            scale_about(&mut line, anchor::CENTRE(aspect), ui_scale());
            v.extend(line);

            let mut top = Painter::onto(font, Vec::new());
            crate::ui::hud::sail_gauge(&mut top, 0.7, 0.3, 0.8, false);
            crate::ui::hud::compass_dial(&mut top, crate::logic::bearing::needle(0.4), crate::ui::hud::COMPASS_BESIDE_SAIL);
            let hint = format!("{}: {}", language.text(crate::ui::lang::Msg::SkyByStars), language.text(crate::ui::lang::Msg::NorthBehind));
            crate::ui::hud::sky_hint(&mut top, &hint, 1.0);
            let mut top = top.into_vertices();
            scale_about(&mut top, anchor::TOP(aspect), ui_scale());
            v.extend(top);

            if touch {
                let mut thumbs = Painter::onto(font, Vec::new());
                // Through `Touch`, told what a player who has made nothing
                // yet holds -- no shield, no bow, no map -- because that is
                // what decides which buttons are on the glass, and a bare
                // `Layout` draws every one of them.
                let mut glass = crate::platform::touch::Touch::default();
                glass.resize(crate::platform::Size::new(width(), height()), crate::settings::TouchLayout::default(), ui_scale());
                glass.set_holding(crate::platform::touch::Holding::default());
                crate::ui::hud::touch_controls(&mut thumbs, glass.layout(), |_| false, None, language);
                v.extend(thumbs.into_vertices());
            }
            write(&format!("{out}/hud_{lang}.png"), &v, font);
        }
    }
    println!("wrote the audit to {out}");
}

/// **The HUD's gauges in the states a player meets them**, beside the belt
/// stand-in and grown as the frame grows them, in English and Russian: the
/// before-and-after of the column (`hud::GaugeRow`).
///
/// * `calm` -- a little hungry and thirsty, nothing else: the three meters
///   that are always up and nothing more;
/// * `poorly` -- every meter with something to say, and a wounded body;
/// * `statuses` -- bleeding, a broken bone and a staggering load at once,
///   every status row there can be together;
/// * `bruised` -- one mild wound and nothing else;
/// * `alarm` -- out of water, so the water's row is flashing (drawn at the
///   top of the flash).
///
/// ```text
/// UI_SNAPSHOT_SIZE=1920x1080 UI_SNAPSHOT_DIR=shots cargo test -p primitive_client --lib \
///   hud_rows_snapshot -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a tool: writes PNGs of the HUD's gauges in five states"]
fn hud_rows_snapshot() {
    wear_the_skin();
    use crate::ui::hud::{Attention, BodyGauges};
    use crate::ui::widgets::{anchor, scale_about};
    use primitive_shared::injury::{Injuries, Kind, Part};
    let out = std::env::var("UI_SNAPSHOT_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let font = FontAtlas::for_size(32, 1_000);
    let aspect = width() as f32 / height() as f32;
    let touch = crate::ui::widgets::touch_layout();
    let pack = a_playing_pack();
    let cold = |c: f32| BodyGauges { temperature_c: c, comfort: primitive_shared::body::Comfort::of(c), ..BodyGauges::default() };
    let mut bleeding_and_broken = Injuries::default();
    bleeding_and_broken.inflict(Part::LeftArm, Kind::Cut, 0.9);
    bleeding_and_broken.inflict(Part::RightLeg, Kind::Fracture, 0.8);
    let mut bruised = Injuries::default();
    bruised.inflict(Part::Torso, Kind::Bruise, 0.4);
    // (name, stamina, breath, nourishment, body, kilograms carried)
    let states: [(&str, f32, f32, f32, BodyGauges, f32); 5] = [
        ("calm", 1.0, 1.0, 0.62, BodyGauges { hydration: 0.48, ..BodyGauges::default() }, 18.0),
        ("poorly", 0.2, 0.4, 0.15, BodyGauges { hydration: 0.15, fatigue: 0.8, injuries: snapshot_wounds(), ..cold(15.0) }, 30.0),
        ("statuses", 0.7, 1.0, 0.55, BodyGauges { hydration: 0.6, injuries: bleeding_and_broken, ..BodyGauges::default() }, 85.0),
        ("bruised", 1.0, 1.0, 0.8, BodyGauges { hydration: 0.9, injuries: bruised, ..BodyGauges::default() }, 12.0),
        ("alarm", 0.6, 1.0, 0.4, BodyGauges { hydration: 0.0, ..BodyGauges::default() }, 12.0),
    ];
    for (language, lang) in [(Language::English, "en"), (Language::Russian, "ru")] {
        for (name, stamina, breath, nourishment, body, kilograms) in states {
            let start = std::time::Instant::now();
            let mut v = Vec::new();
            let mut gauges = None;
            // Twice: the alarm's clock starts on the first frame it is
            // drawn, and a quarter of a second on is the top of its flash.
            for at in [start, start + std::time::Duration::from_millis(250)] {
                v = belt_stand_in(font, 0);
                gauges = Some(crate::ui::hud::build_into(
                    font, stamina, false, breath, nourishment, body, &pack, kilograms, language, None, &mut Attention::default(), at, aspect, &mut v,
                ));
            }
            let gauges = gauges.expect("drawn");
            let belt = crate::ui::hud::belt_growth(aspect, ui_scale(), touch);
            scale_about(&mut v[..gauges.range.start], anchor::BOTTOM(aspect), belt);
            scale_about(&mut v[gauges.range.clone()], gauges.anchor, gauges.growth(ui_scale()));
            write(&format!("{out}/hudrows_{name}_{lang}.png"), &v, font);
        }
    }
    println!("wrote the HUD's rows to {out}");
}

// ---- is this harness telling the truth about colour ----

/// The same screen, drawn by this harness and by the card, must be the
/// same colour.
///
/// ## Why this test exists
///
/// Because the harness was wrong for its whole life and nothing said so.
/// The interface is drawn into an sRGB surface, so a `Theme`'s numbers
/// are linear light and the surface encodes them on the way out: a panel
/// of 0.144 reaches the glass as the byte 106. This tool multiplied by
/// 255 and wrote 37. Every picture the layout has ever been argued from
/// showed panels, buttons, wells and letters at roughly half the
/// brightness the game draws them, and the report that finally caught it
/// was "the colour in the game is not what `ui/snapshot.rs` draws".
///
/// A comment saying "the canvas is linear now" would be worth nothing --
/// the old one *also* claimed to convert ("sRGB out of the byte and back
/// in at the end") while doing only half of it. So the two are put side
/// by side: the real `hotbar.wgsl`, the real blend state and vertex
/// layout, a real sRGB target on a real card, against `paint`.
///
/// ## What is compared, and what is not
///
/// Panels, trays, wells, cells and flat quads -- the surfaces the skin is
/// drawn on and the colours the theme names. **Not** text and **not**
/// block icons: those are deliberately stand-ins here (a glyph is drawn
/// from the font's own bitmap rather than sampled, an icon is a plate
/// standing for a picture that lives on the card), so holding them to the
/// card would be holding a stand-in to the thing it stands in for.
///
/// Skipped where there is no GPU, which is a CI runner -- see
/// `engine::test_gpu`.
#[test]
fn the_snapshot_paints_what_the_real_pipeline_paints() {
    use crate::ui::widgets::{Painter, Piece, Rect, Theme};

    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no graphics card: the snapshot's colours were not checked against one");
        return;
    };

    // The skin at a base of its own, so `Skin::piece_of` and the array
    // layers below agree by construction rather than by luck.
    const BASE: u32 = 1;
    crate::ui::widgets::use_skin(BASE);

    // Every kind of surface the interface is made of, and one of each at
    // a size big enough that a wrong gamma cannot hide in an edge.
    let theme = Theme::CHARCOAL;
    let mut p = Painter::onto_themed(FontAtlas::for_test(), Vec::new(), theme);
    p.panel(Rect::new(-1.1, -0.5, 0.0, 0.7));
    p.well(Rect::new(-1.0, -0.3, -0.3, 0.2), theme.well);
    p.well(Rect::new(-1.0, 0.25, -0.3, 0.6), theme.tray);
    p.cell(Rect::new(-0.25, 0.0, -0.05, 0.2), theme.well);
    p.quad(Rect::new(0.1, -0.5, 0.6, 0.0), theme.accent);
    // ...including one that is see-through, because the blend is half
    // the question: the card mixes in linear light and this harness had
    // better do the same.
    p.quad(Rect::new(0.2, 0.1, 1.1, 0.6), theme.panel);
    // ...and one of the marks, which are the pictures left.
    let drew = p.mark(Rect::new(0.65, -0.45, 1.05, -0.05), Piece::Heart);
    assert!(drew, "the skin was not on, so this checked nothing");
    let vertices = p.into_vertices();

    let mine = paint(&vertices, FontAtlas::for_test());
    let theirs = through_the_card(device, queue, &vertices, BASE);

    // ## How the two are held to each other
    //
    // Pixel for pixel, with two bytes of slack a channel -- but matched
    // against the card's *neighbourhood* rather than against the one
    // pixel underneath. The reason is not gamma and not a fudge: this
    // harness fills a rectangle by rounding its corners to whole pixels,
    // and a card rasterises by pixel-centre coverage, so an edge or a
    // tiling seam can land one column to the left here and one to the
    // right there. That is a one-pixel disagreement about *where* a seam
    // is, and it is the kind of difference a layout tool is allowed to
    // have; a missing transfer curve is a seventy-byte disagreement about
    // what colour everything is, over the whole screen, and no
    // neighbourhood hides that.
    //
    // So: every pixel has to be the colour of *something the card drew
    // within one pixel of it*, and the count that cannot manage even
    // that has to be zero.
    let at = |x: u32, y: u32| (y * width() + x) as usize;
    let mut worst = 0i32;
    let mut worst_at = (0u32, 0u32);
    for y in 0..height() {
        for x in 0..width() {
            let here = mine[at(x, y)];
            let mut best = i32::MAX;
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                    if nx < 0 || ny < 0 || nx >= width() as i32 || ny >= height() as i32 {
                        continue;
                    }
                    let there = theirs[at(nx as u32, ny as u32)];
                    let gap = (0..3)
                        .map(|c| (to_srgb(here[c]) as i32 - there[c] as i32).abs())
                        .max()
                        .unwrap_or(0);
                    best = best.min(gap);
                }
            }
            if best > worst {
                worst = best;
                worst_at = (x, y);
            }
        }
    }
    assert!(
        worst <= 2,
        "the snapshot and the card disagree by {worst}/255 at {worst_at:?} --          the harness is drawing a screen the game does not draw"
    );
}

/// Draws interface vertices through the real interface pipeline and
/// reads the pixels back.
///
/// The shader is `hotbar.wgsl` itself, by `include_str!`, so a change to
/// the fragment maths breaks the test above rather than quietly making
/// the pictures wrong again. The blend state and the vertex layout are
/// the renderer's own (`HOTBAR_ATTRS`).
///
/// **No depth attachment**, unlike the real pipeline, and that is the one
/// deliberate difference: the interface pass compares `Always` and writes
/// nothing, so the depth buffer cannot change a single pixel of colour --
/// and a test that had to build one would be a test with a second thing
/// in it to get wrong.
#[cfg(test)]
fn through_the_card(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    vertices: &[HotbarVertex],
    base: u32,
) -> Vec<[u8; 4]> {
    use wgpu::util::DeviceExt;
    const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
    let (w, h) = (width(), height());

    // The skin's own pictures in an array laid out the way the atlas
    // lays them: `base + piece as u32`. Layer 0 is a spare, so the base
    // is not zero and an off-by-one would show.
    let pieces = crate::ui::widgets::Piece::ALL;
    let side = 32u32;
    let layers = base + pieces.len() as u32;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("the skin, for the colour check"),
        size: wgpu::Extent3d { width: side, height: side, depth_or_array_layers: layers },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        // The same format the atlas is, which is the whole point: the
        // card decodes the transfer curve on every fetch.
        format: FORMAT,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for (index, piece) in pieces.iter().enumerate() {
        // The marks are drawn on sixteen texels where a surface is drawn on
        // thirty-two, and the atlas doubles them the way it doubles a
        // block's picture (`texture::resize_to`, nearest); so does this.
        let picture = &image::imageops::resize(skin_picture(*piece), side, side, image::imageops::FilterType::Nearest);
        assert_eq!(picture.width(), side, "{piece:?} is not the skin's resolution");
        queue.write_texture(
            wgpu::ImageCopyTexture {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d { x: 0, y: 0, z: base + index as u32 },
                aspect: wgpu::TextureAspect::All,
            },
            picture.as_raw(),
            wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(side * 4),
                rows_per_image: Some(side),
            },
            wgpu::Extent3d { width: side, height: side, depth_or_array_layers: 1 },
        );
    }
    let view = texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    });
    let sampler = crate::engine::texture::build_ui_sampler(device);

    // `Globals`, of which this shader reads one number: the aspect, in
    // `fog_params.w`. A mat4 and four vec4s ahead of it, and the aspect
    // is the last float of that fifth vec4.
    let mut globals = [0f32; 4 * 4 + 4 * 5];
    globals[4 * 4 + 4 * 4 - 1] = w as f32 / h as f32;
    let globals = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("globals"),
        contents: bytemuck::cast_slice(&globals),
        usage: wgpu::BufferUsages::UNIFORM,
    });

    let globals_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: None,
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    });
    let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: None,
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2Array,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    });
    let globals_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &globals_layout,
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: globals.as_entire_binding() }],
    });
    let texture_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &texture_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&sampler),
            },
        ],
    });

    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("hotbar shader"),
        source: wgpu::ShaderSource::Wgsl(include_str!("../engine/hotbar.wgsl").into()),
    });
    // The map's array, which the shader declares whether or not anything
    // on this screen samples it.
    let map_paper = crate::engine::map_paper::paper(device, queue);
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &[&globals_layout, &texture_layout, &map_paper.layout],
        push_constant_ranges: &[],
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("hotbar pipeline"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: "vs_main",
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<HotbarVertex>() as wgpu::BufferAddress,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &crate::engine::renderer::HOTBAR_ATTRS,
            }],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: "fs_main",
            targets: &[Some(wgpu::ColorTargetState {
                format: FORMAT,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
    });

    let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("the screen"),
        contents: bytemuck::cast_slice(vertices),
        usage: wgpu::BufferUsages::VERTEX,
    });

    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("the glass"),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let target_view = target.create_view(&Default::default());

    // The clear is the harness's own ground, and a clear value for an
    // sRGB target is linear light -- which is what `ground` holds.
    let sky = ground()[0];
    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("the interface"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: sky[0] as f64,
                        g: sky[1] as f64,
                        b: sky[2] as f64,
                        a: 1.0,
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &globals_group, &[]);
        pass.set_bind_group(1, &texture_group, &[]);
        pass.set_bind_group(2, &map_paper.bind_group, &[]);
        pass.set_vertex_buffer(0, buffer.slice(..));
        pass.draw(0..vertices.len() as u32, 0..1);
    }

    // Read back. A copy out of a texture wants its rows padded to 256
    // bytes, so the readback is unpacked rather than used flat.
    let row = w * 4;
    let padded = row.div_ceil(256) * 256;
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("readback"),
        size: (padded * h) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        wgpu::ImageCopyTexture {
            texture: &target,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::ImageCopyBuffer {
            buffer: &readback,
            layout: wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(padded),
                rows_per_image: Some(h),
            },
        },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
    queue.submit([encoder.finish()]);

    let slice = readback.slice(..);
    let (sender, receiver) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |result| {
        let _ = sender.send(result);
    });
    device.poll(wgpu::Maintain::Wait);
    receiver.recv().expect("the map").expect("the readback");
    let data = slice.get_mapped_range();
    let mut out = vec![[0u8; 4]; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            let from = (y * padded + x * 4) as usize;
            out[(y * w + x) as usize] =
                [data[from], data[from + 1], data[from + 2], data[from + 3]];
        }
    }
    drop(data);
    readback.unmap();
    out
}

/// The pack and a chest as a finger sees them with a stack in hand: the
/// bar the stack comes with (`ui::split_bar`), from a square in the middle
/// of the pack, from one against its edge, from the belt, from a jug, and
/// at a chest from either side.
///
/// ```text
/// UI_SNAPSHOT_SIZE=2712x1220 UI_SNAPSHOT_SCALE=1.5 PRIMITIVE_TOUCH_UI=1 \
///   UI_SNAPSHOT_DIR=shots/touch cargo test -p primitive_client --lib \
///   touch_inventory_snapshot -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a tool: writes PNGs of a finger's bar for a person to look at"]
fn touch_inventory_snapshot() {
    use crate::ui::inventory_screen::{slot_rect, Button};
    use crate::ui::split_bar::Choice;
    wear_the_skin();
    let out = std::env::var("UI_SNAPSHOT_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let font = FontAtlas::for_size(32, 1_000);
    let layers = FaceLayers::empty_for_test();
    let language = match std::env::var("UI_SNAPSHOT_LANG").as_deref() {
        Ok("en") => Language::English,
        _ => Language::Russian,
    };
    let mut pack = a_playing_pack();
    pack.put_in_slot(29, Stack::new(BLOCK_CLAY, 64));
    pack.put_in_slot(5, primitive_shared::inventory::filled_jug(primitive_shared::types::BLOCK_SEEDS, 11));
    let pack_scale = crate::ui::inventory_screen::grow_by(snapshot_layout());
    let centre = |r: crate::ui::widgets::Rect| (r.centre_x(), r.centre_y());
    // The middle of the pack with a half chosen; the right-hand edge with
    // one chosen; the belt, where the bar goes over the squares above; and
    // a jug, whose bar can tip it out.
    for (name, slot, choice) in [
        ("pack_middle_half", 23, Some(Choice::Half)),
        ("pack_edge_one", 29, Some(Choice::One)),
        ("pack_belt", 2, None),
        ("pack_jug", 5, None),
    ] {
        let mut screen = InventoryScreen::new();
        screen.set_touch(true);
        screen.open = true;
        screen.sync(&pack);
        screen.set_cursor(Some(centre(slot_rect(slot))));
        screen.click(&pack, Button::Left, false);
        if let Some(button) = choice.and_then(|choice| screen.split_bar_button(&pack, choice)) {
            screen.set_cursor(Some(centre(button)));
            screen.click(&pack, Button::Left, false);
        }
        let v = screen.build(font, &layers, &pack, 0.7, language);
        write_grown(&format!("{out}/{name}.png"), &v, font, pack_scale);
    }

    // A chest: a stack picked up off the pack, and one out of the chest's
    // right-hand edge, a half chosen of each.
    for (name, from) in [
        ("chest_from_pack", (primitive_shared::protocol::Side::Pack, 10)),
        ("chest_from_chest_edge", (primitive_shared::protocol::Side::Chest, 0)),
    ] {
        let mut chest = ChestScreen::new();
        chest.show((0, 0, 0), a_full_chest(), Some(primitive_shared::types::BLOCK_CHEST), ContainerKind::Chest, None, None);
        chest.set_touch(true);
        chest.set_cursor(Some(centre(crate::ui::chest_screen::slot_rect(from.0, from.1))));
        let _ = chest.click(&pack, Button::Left, false, false);
        if let Some(half) = chest.split_bar_button(&pack, Choice::Half) {
            chest.set_cursor(Some(centre(half)));
            let _ = chest.click(&pack, Button::Left, false, false);
        }
        let v = chest.build(font, &layers, &pack, language);
        write_grown(&format!("{out}/{name}.png"), &v, font, chest.grow_by(snapshot_layout()));
    }
    println!("wrote the finger's bar to {out}");
}

/// **The view from orbit**: a planet forming, then formed with nothing
/// picked, then a place picked on land and one at sea, in every language
/// for the picked one. At whatever size `UI_SNAPSHOT_SIZE` says, so a phone
/// and a desktop are two runs:
///
/// ```text
/// UI_SNAPSHOT_SIZE=2400x1080 UI_SNAPSHOT_SCALE=1.5 PRIMITIVE_TOUCH_UI=1 \
///   UI_SNAPSHOT_DIR=shots cargo test -p primitive_client --lib orbit_snapshot -- --ignored --nocapture
/// ```
///
/// `ORBIT_SNAPSHOT_SEED` picks the planet (1337 by default).
#[test]
#[ignore = "a tool: writes PNGs of the view from orbit"]
fn orbit_snapshot() {
    use crate::ui::orbit::{Orbit, View, COLUMNS, ROWS};
    use primitive_shared::worldgen::{PlanetSize, Preset, Scale, WorldGen, Zone};
    wear_the_skin();
    let out = std::env::var("UI_SNAPSHOT_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let font = FontAtlas::for_size(32, 1_000);
    let seed = std::env::var("ORBIT_SNAPSHOT_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(1337u32);
    let size = PlanetSize::Medium;
    let map = WorldGen::with_planet(seed, Preset::Normal, Zone::Temperate, Scale::Planet, size)
        .planet_overview(COLUMNS, ROWS)
        .expect("a planet");
    let (saves, worlds) = a_few_worlds();
    let mut settings = crate::settings::ClientSettings::default();
    let touch = if crate::ui::widgets::touch_layout() { "_touch" } else { "" };
    let tag = format!("{}x{}{touch}", width(), height());
    // A place on land, found off the map rather than written in: the land
    // nearest the middle of the view.
    let view = View { longitude: 20.0, latitude: 25.0, zoom: 1.0 };
    let from_middle = |c: &primitive_shared::worldgen::PlanetCell| {
        primitive_shared::placenames::arc_degrees((c.latitude, c.longitude), (view.latitude, view.longitude))
    };
    let land = map
        .cells
        .iter()
        .filter(|c| c.land && c.biome != primitive_shared::worldgen::Biome::IceSheet)
        .min_by(|a, b| from_middle(a).total_cmp(&from_middle(b)))
        .copied()
        .expect("some land");
    let sea = map
        .cells
        .iter()
        .filter(|c| !c.land && from_middle(c) < 50.0)
        .min_by(|a, b| from_middle(a).total_cmp(&from_middle(b)))
        .copied();
    let formed = |picked: Option<(f32, f32)>, zoom: f32| {
        let mut o = Orbit::from_map(0, seed, size, &map);
        o.view = View { zoom, ..view };
        o.picked = picked;
        o
    };
    let shots: Vec<(&str, Orbit)> = vec![
        ("forming", {
            let mut o = Orbit::part_formed(0, size, &map, ROWS / 5);
            o.view = view;
            o.clock = 9.0;
            o
        }),
        ("formed", formed(None, 1.0)),
        ("picked", formed(Some((land.latitude, land.longitude)), 1.0)),
        ("sea", formed(sea.map(|c| (c.latitude, c.longitude)), 1.0)),
        ("closer", formed(Some((land.latitude, land.longitude)), 2.5)),
    ];
    let mut menu = crate::ui::menu::Menu::new(crate::ui::menu::ServerList::default());
    menu.screen = crate::ui::menu::Screen::Orbit;
    for (name, orbit) in shots {
        let languages: &[Language] = if name == "picked" { Language::ALL } else { &[Language::English] };
        menu.orbit = Some(orbit);
        for &language in languages {
            settings.language = language;
            let lang = match language {
                Language::English => "",
                Language::SimpleEnglish => "_simple",
                Language::Russian => "_ru",
                Language::Polish => "_pl",
            };
            let context = crate::ui::menu::MenuContext {
                version: "1.5.0",
                font,
                settings: &settings,
                worlds: &worlds,
                background: backdrop(),
                layout: snapshot_layout(),
            };
            let mut vertices = Vec::new();
            menu.build_into(&context, &mut vertices);
            let path = format!("{out}/orbit_{name}_{tag}{lang}.png");
            write(&path, &vertices, font);
            println!("[orbit] {path} ({} quads)", vertices.len() / 6);
        }
    }
    // **The forming, stage by stage**, for a small planet and the Earth:
    // nothing read, the first pass of `reveal_order` (a sixteenth of the
    // rows), an eighth, a quarter, a half and all of it. The
    // owner's "a brown ball, then a mess" was the first two of these.
    for (size_name, forming_size) in [("small", PlanetSize::Small), ("earth", PlanetSize::Earth)] {
        let planet = WorldGen::with_planet(seed, Preset::Normal, Zone::Temperate, Scale::Planet, forming_size)
            .planet_overview(COLUMNS, ROWS)
            .expect("a planet");
        for rows in [0, ROWS / 16, ROWS / 8, ROWS / 4, ROWS / 2, ROWS] {
            let mut o = Orbit::part_formed(0, forming_size, &planet, rows);
            o.view = view;
            o.clock = 9.0;
            menu.orbit = Some(o);
            menu.screen = crate::ui::menu::Screen::Orbit;
            settings.language = Language::English;
            let context = crate::ui::menu::MenuContext {
                version: "1.5.0",
                font,
                settings: &settings,
                worlds: &worlds,
                background: backdrop(),
                layout: snapshot_layout(),
            };
            let mut vertices = Vec::new();
            menu.build_into(&context, &mut vertices);
            let path = format!("{out}/orbit_forming_{size_name}_{rows:03}rows_{tag}.png");
            write(&path, &vertices, font);
            println!("[orbit] {path}");
        }
    }
    // **The load after the landing**: the planet still turning behind the
    // connecting screen, half formed, with a tip under it -- and the same
    // screen for a world with no planet to show, which is a tip under the
    // button.
    for (name, orbit) in [
        ("loading_planet", Some(Orbit::part_formed(0, size, &map, ROWS * 2 / 3))),
        ("loading_plain", None),
    ] {
        menu.orbit = orbit.map(|mut o| {
            o.picked = Some((land.latitude, land.longitude));
            o.clock = 4.0;
            o
        });
        menu.screen = crate::ui::menu::Screen::Connecting { label: "Ilmara Torkun".to_string() };
        for &language in &[Language::English, Language::Russian] {
            settings.language = language;
            let context = crate::ui::menu::MenuContext {
                version: "1.5.0",
                font,
                settings: &settings,
                worlds: &worlds,
                background: backdrop(),
                layout: snapshot_layout(),
            };
            let mut vertices = Vec::new();
            menu.build_into(&context, &mut vertices);
            let lang = if language == Language::Russian { "_ru" } else { "" };
            let path = format!("{out}/{name}_{tag}{lang}.png");
            write(&path, &vertices, font);
            println!("[orbit] {path}");
        }
    }
    let _ = std::fs::remove_dir_all(&saves);
}

/// **A new world being made**: the connecting screen with the making's
/// line and bar under the name (`Menu::paint_making`), at each of the
/// server's four stages, over a planet turning and over the plain
/// backdrop, in English and Russian. A phone and a desktop are two runs,
/// as `orbit_snapshot`'s are:
///
/// ```text
/// UI_SNAPSHOT_SIZE=2400x1080 UI_SNAPSHOT_SCALE=1.5 PRIMITIVE_TOUCH_UI=1 \
///   UI_SNAPSHOT_DIR=shots cargo test -p primitive_client --lib making_snapshot -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a tool: writes PNGs of the making of a new world"]
fn making_snapshot() {
    use crate::ui::orbit::{Orbit, COLUMNS, ROWS};
    use primitive_shared::worldgen::making::Stage;
    use primitive_shared::worldgen::{PlanetSize, Preset, Scale, WorldGen, Zone};
    wear_the_skin();
    let out = std::env::var("UI_SNAPSHOT_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let font = FontAtlas::for_size(32, 1_000);
    let size = PlanetSize::Small;
    let map = WorldGen::with_planet(1337, Preset::Normal, Zone::Temperate, Scale::Planet, size)
        .planet_overview(COLUMNS, ROWS)
        .expect("a planet");
    let (saves, worlds) = a_few_worlds();
    let mut settings = crate::settings::ClientSettings::default();
    let touch = if crate::ui::widgets::touch_layout() { "_touch" } else { "" };
    let tag = format!("{}x{}{touch}", width(), height());
    let mut menu = crate::ui::menu::Menu::new(Default::default());
    menu.screen = crate::ui::menu::Screen::Connecting { label: "Ilmara Torkun".to_string() };
    for (backdrop_name, planet) in [("planet", true), ("plain", false)] {
        for (stage, share) in [(Stage::Landing, 0.3), (Stage::Seam, 0.45), (Stage::Rivers, 0.0), (Stage::Spawn, 0.6)] {
            menu.orbit = planet.then(|| {
                let mut o = Orbit::part_formed(0, size, &map, ROWS);
                o.clock = 4.0;
                o
            });
            menu.making = Some((stage, share));
            for &language in &[Language::English, Language::Russian] {
                settings.language = language;
                let context = crate::ui::menu::MenuContext {
                    version: "1.5.0",
                    font,
                    settings: &settings,
                    worlds: &worlds,
                    background: backdrop(),
                    layout: snapshot_layout(),
                };
                let mut vertices = Vec::new();
                menu.build_into(&context, &mut vertices);
                let lang = if language == Language::Russian { "_ru" } else { "_en" };
                let path = format!("{out}/making_{backdrop_name}_{}_{tag}{lang}.png", stage.name().replace(' ', "_").replace('\'', ""));
                write(&path, &vertices, font);
                println!("[making] {path}");
            }
        }
    }
    let _ = std::fs::remove_dir_all(&saves);
}

/// **The four ways of drawing the planet, side by side**: one seed, one
/// view, each style by day and at dusk, and the honeycomb with a hexagon
/// under the pointer and another picked -- the pictures the owner chooses
/// between (`orbit::PlanetStyle`).
///
/// ```text
/// UI_SNAPSHOT_DIR=shots/planet cargo test -p primitive_client --lib ///     orbit_styles_snapshot -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a tool: writes PNGs of the planet in each of its styles"]
fn orbit_styles_snapshot() {
    use crate::ui::orbit::{hex, Orbit, PlanetStyle, View, COLUMNS, ROWS};
    use primitive_shared::worldgen::{PlanetSize, Preset, WorldGen, Zone};
    wear_the_skin();
    let out = std::env::var("UI_SNAPSHOT_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let font = FontAtlas::for_size(32, 1_000);
    let seed = std::env::var("ORBIT_SNAPSHOT_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(1337u32);
    let size = PlanetSize::Medium;
    let map = WorldGen::planet_only(seed, Preset::Normal, Zone::Temperate, size)
        .planet_overview(COLUMNS, ROWS)
        .expect("a planet");
    let (saves, worlds) = a_few_worlds();
    let mut settings = crate::settings::ClientSettings::default();
    let tag = format!("{}x{}", width(), height());
    let view = View { longitude: 20.0, latitude: 25.0, zoom: 1.0 };
    let from_middle = |c: &primitive_shared::worldgen::PlanetCell| {
        primitive_shared::placenames::arc_degrees((c.latitude, c.longitude), (view.latitude, view.longitude))
    };
    let land = map
        .cells
        .iter()
        .filter(|c| c.land && c.biome != primitive_shared::worldgen::Biome::IceSheet)
        .min_by(|a, b| from_middle(a).total_cmp(&from_middle(b)))
        .copied()
        .expect("some land");
    let mut menu = crate::ui::menu::Menu::new(crate::ui::menu::ServerList::default());
    menu.screen = crate::ui::menu::Screen::Orbit;
    for style in PlanetStyle::ALL {
        settings.planet_style = style;
        let name = format!("{style:?}").to_lowercase();
        let mut shots: Vec<(String, Orbit)> = Vec::new();
        for (when, sun) in [("day", None), ("dusk", Some(100.0))] {
            let mut o = Orbit::from_map(0, seed, size, &map).with_rivers(seed);
            o.view = view;
            o.sun = sun;
            shots.push((when.to_string(), o));
        }
        {
            let mut o = Orbit::from_map(0, seed, size, &map).with_rivers(seed);
            o.view = view;
            o.style = style;
            o.picked = Some((land.latitude, land.longitude));
            if style == PlanetStyle::Hexes {
                // The hexagon picked is the one the land is in; the one under
                // the pointer two cells east of it.
                let g = hex::grid();
                let picked = g.cell_of(land.latitude, land.longitude);
                let east = g.place_of(picked);
                o.hover_place = Some((east.0, east.1 + 13.0));
                o.pick_place(land.latitude, land.longitude);
            }
            shots.push(("picked".to_string(), o));
        }
        for (when, orbit) in shots {
            menu.orbit = Some(orbit);
            let context = crate::ui::menu::MenuContext {
                version: "1.5.0",
                font,
                settings: &settings,
                worlds: &worlds,
                background: backdrop(),
                layout: snapshot_layout(),
            };
            let mut vertices = Vec::new();
            menu.build_into(&context, &mut vertices);
            let path = format!("{out}/planet_{name}_{when}_{tag}.png");
            write(&path, &vertices, font);
            println!("[planet] {path} ({} triangles)", vertices.len() / 3);
        }
    }
    let _ = std::fs::remove_dir_all(&saves);
}

/// **Every screen the style sheet governs, one picture each, at the size
/// `UI_SNAPSHOT_SIZE` names, in English and Russian** -- the set the
/// sheet's audit was taken from (`ui/style.rs`), and the "before" and
/// "after" of anything that changes it.
///
/// One tool rather than a walk through the five above, because the
/// question it answers is not "does this screen lay out" but "do these
/// screens agree with each other", and that is only answerable with all
/// of them in one folder under one name scheme. `tools/checks/ui_audit.sh` runs
/// it at the three window shapes the owner plays on.
/// The HUD's thermometer at six temperatures, one under another, three
/// times its size: what a glance at the corner of the screen gets across
/// the whole scale, freezing to scalding.
///
/// ```text
/// UI_SNAPSHOT_DIR=shots cargo test -p primitive_client --lib ///     thermometer_snapshot -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a tool: writes a PNG of the thermometer across its scale"]
fn thermometer_snapshot() {
    use crate::ui::hud::{temperature_gauge, BodyGauges};
    use crate::ui::widgets::{Painter, Rect, Theme};
    use primitive_shared::body::Comfort;
    let out = std::env::var("UI_SNAPSHOT_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let font = FontAtlas::for_size(32, 1_000);
    let aspect = width() as f32 / height() as f32;
    let mut all = Vec::new();
    let temperatures = [10.0, 17.0, 24.0, 30.0, 36.0, 41.0, 46.0];
    for (row, celsius) in temperatures.into_iter().enumerate() {
        let mut p = Painter::onto(font, Vec::new());
        temperature_gauge(&mut p, crate::ui::hud::row_rect(0, crate::ui::widgets::touch_layout()), BodyGauges { temperature_c: celsius, comfort: Comfort::of(celsius), ..BodyGauges::default() });
        let mut v = p.into_vertices();
        let (x0, y1) = v.iter().fold((f32::MAX, f32::MIN), |(x, y), q| (x.min(q.position[0]), y.max(q.position[1])));
        // Left of the glass, a row a strip apart, then three times the size.
        let (to_x, to_y) = (-aspect + 0.15, 0.85 - row as f32 * 0.24);
        for q in &mut v {
            q.position[0] += to_x - x0;
            q.position[1] += to_y - y1;
        }
        crate::ui::widgets::scale_about(&mut v, (to_x, to_y), 3.0);
        let mut label = Painter::onto(font, Vec::new());
        label.text(&format!("{celsius:.0}°C  {:?}", Comfort::of(celsius)), to_x, to_y - 0.11, 0.8, [0.9, 0.9, 0.9, 1.0]);
        all.extend(v);
        all.extend(label.into_vertices());
    }
    // The gauge panel's own dark under all of it, so the glass is seen on
    // what it is seen on.
    let mut ground = Painter::onto(font, Vec::new());
    ground.quad(Rect::new(-aspect, -1.0, aspect, 1.0), Theme::CHARCOAL.well);
    let mut v = ground.into_vertices();
    v.extend(all);
    write(&format!("{out}/thermometer.png"), &v, font);
}

#[test]
#[ignore = "a tool: writes PNGs of every screen for the style audit"]
fn style_audit_snapshot() {
    wear_the_skin();
    use crate::ui::menu::{Menu, MenuContext, Screen, ServerList};
    let out = std::env::var("UI_SNAPSHOT_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let font = FontAtlas::for_size(32, 1_000);
    let layers = FaceLayers::empty_for_test();
    let aspect = width() as f32 / height() as f32;
    let touch = crate::ui::widgets::touch_layout();
    let pack = a_playing_pack();
    let (saves, worlds) = a_few_worlds();
    let mut settings = crate::settings::ClientSettings::default();

    for (language, lang) in [(Language::English, "en"), (Language::Russian, "ru")] {
        settings.language = language;
        let mut menu = Menu::new(ServerList::default());
        menu.set_screen_size(width(), height());
        let menu_shot = |menu: &mut Menu, name: &str| {
            let context = MenuContext {
                version: "1.5.2",
                font,
                settings: &settings,
                worlds: &worlds,
                background: backdrop(),
                layout: snapshot_layout(),
            };
            let mut vertices = Vec::new();
            menu.build_into(&context, &mut vertices);
            write(&format!("{out}/{name}_{lang}.png"), &vertices, font);
        };
        for (screen, name) in [
            (Screen::Main, "01_main"),
            (Screen::Worlds, "02_worlds"),
            (Screen::CreatingWorld, "03_new_world"),
            (Screen::Settings, "04_settings"),
            (Screen::Paused, "06_pause"),
            (Screen::Servers, "10_servers"),
            (Screen::Editing(None), "11_server_form"),
        ] {
            menu.screen = screen;
            menu_shot(&mut menu, name);
        }
        menu.begin_arranging(crate::settings::TouchLayout::default());
        menu.screen = Screen::TouchControls;
        menu_shot(&mut menu, "05_touch_layout");
        menu.begin_connecting("play.example.org".to_string());
        menu_shot(&mut menu, "14_connecting");
        menu.screen = Screen::Main;
        menu.receive_form(&primitive_shared::protocol::ServerMessage::OpenForm {
            id: "rules".into(),
            title: "Rules".into(),
            elements: vec![
                primitive_shared::form::FormElement::Text("Be kind. No griefing near the plaza.".into()),
                primitive_shared::form::FormElement::Input {
                    label: "Name".into(),
                    kind: primitive_shared::form::InputKind::Plain,
                    value: String::new(),
                    max_chars: 16,
                },
                primitive_shared::form::FormElement::Checkbox { label: "I agree".into(), checked: true },
                primitive_shared::form::FormElement::Button { label: "Enter".into() },
            ],
        });
        menu_shot(&mut menu, "12_server_window");

        // The pack.
        {
            let mut screen = InventoryScreen::new();
            screen.open = true;
            screen.sync(&pack);
            let pack_scale = crate::ui::inventory_screen::grow_by(snapshot_layout());
            write_grown(
                &format!("{out}/07_inventory_{lang}.png"),
                &screen.build(font, &layers, &pack, 0.7, language),
                font,
                pack_scale,
            );
        }
        // A station.
        {
            use crate::ui::station_screen::StationScreen;
            use primitive_shared::minigame::{tolerance, Game};
            let mut list = StationScreen::new();
            list.asked_to_open();
            list.show(Game::Anvil, tolerance(None));
            let mut v = Vec::new();
            list.build_into(font, &layers, language, &mut v);
            write_grown(&format!("{out}/08_station_{lang}.png"), &v, font, list.grow_by(snapshot_layout()));
        }
        // The chat: a conversation, notices, and the box open with a word in it.
        {
            let now = std::time::Instant::now();
            let mut chat = crate::ui::chat::Chat::new();
            chat.note("Ada joined the game", now);
            chat.said("Ada", false, "the copper is in the hills past the lake", now);
            chat.said("me", true, "on my way, bringing the flint", now);
            chat.note("The server will restart in five minutes", now);
            chat.said("Borys", false, "anyone seen a boar near the tannery? it chased me twice and I lost my spear", now);
            chat.open(now);
            for c in "hello".chars() {
                chat.type_char(c);
            }
            let mut v = belt_stand_in(font, 0);
            crate::ui::widgets::scale_about(&mut v, crate::ui::widgets::anchor::BOTTOM(aspect), ui_scale());
            chat.build_into(font, aspect, touch, language, now, &mut v);
            write(&format!("{out}/09_chat_{lang}.png"), &v, font);
        }
        // Death.
        {
            let mut death = crate::ui::death::DeathScreen::new();
            death.open(crate::ui::names::death_cause("fell from a great height", language).into_owned());
            for _ in 0..40 {
                death.tick(0.05);
            }
            write_grown(
                &format!("{out}/13_death_{lang}.png"),
                &death.build(font, language),
                font,
                crate::ui::death::grow_by(snapshot_layout()),
            );
        }
    }
    let _ = std::fs::remove_dir_all(&saves);
    println!("wrote the style audit to {out}");
}

/// **The way from the pack to the recipe book and the map**: the pack with
/// no map in it, the pack with one, and the book as the pack opens it --
/// in English and in Russian, at whatever size `UI_SNAPSHOT_SIZE` says, so
/// a desktop and each phone are a run apiece.
///
/// ```text
/// UI_SNAPSHOT_SIZE=2400x1080 UI_SNAPSHOT_SCALE=1.5 PRIMITIVE_TOUCH_UI=1 \
///   UI_SNAPSHOT_DIR=shots/invmenu cargo test -p primitive_client --lib \
///   inventory_menu_snapshot -- --ignored --nocapture
/// ```
///
/// `UI_SNAPSHOT_TAG` goes on the front of every name, so a "before" and an
/// "after" can share a directory.
#[test]
#[ignore = "a tool: writes PNGs of the pack's way to the book and the map"]
fn inventory_menu_snapshot() {
    use crate::ui::journal::Journal;
    use crate::ui::map_screen::PlayerMark;
    wear_the_skin();
    let out = std::env::var("UI_SNAPSHOT_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let tag = std::env::var("UI_SNAPSHOT_TAG").unwrap_or_default();
    let touch = if crate::ui::widgets::touch_layout() { "_touch" } else { "" };
    let shape = format!("{}x{}{touch}", width(), height());
    let font = FontAtlas::for_size(32, 1_000);
    let layers = FaceLayers::empty_for_test();
    let aspect = width() as f32 / height() as f32;
    let player = PlayerMark { x: 0.0, z: 0.0, yaw: 0.0, known: true };
    for (language, lang) in [(Language::English, "en"), (Language::Russian, "ru")] {
        for map in [false, true] {
            let mut pack = a_playing_pack();
            if map {
                pack.put_in_slot(7, Stack::new(primitive_shared::types::BLOCK_MAP, 1));
            }
            let mut screen = InventoryScreen::new();
            screen.set_touch(crate::ui::widgets::touch_layout());
            screen.open = true;
            screen.sync(&pack);
            let v = screen.build(font, &layers, &pack, 0.7, language);
            let which = if map { "with_map" } else { "no_map" };
            write_grown(
                &format!("{out}/{tag}pack_{which}_{shape}_{lang}.png"),
                &v,
                font,
                crate::ui::inventory_screen::grow_by(snapshot_layout()),
            );
        }
        let pack = a_playing_pack();
        let mut journal = Journal::new();
        journal.set_discovered(primitive_shared::discovery::Discovered::from_kinds(
            pack.slots().iter().flatten().map(|stack| stack.block),
        ));
        // Through the pack's own RECIPES, as a player opens it -- which is
        // what puts the way back to the pack on the page.
        let mut screen = InventoryScreen::new();
        screen.open = true;
        // RECIPES is on the making page, on both shapes (`ui::craft_menu`).
        screen.set_tab(crate::ui::inventory_screen::Tab::Make);
        let rect = crate::ui::inventory_screen::journal_button_rect(crate::ui::journal::Tab::Recipes, false)
            .expect("the pack offers RECIPES");
        screen.set_cursor(Some((rect.centre_x(), rect.centre_y())));
        let Some(crate::ui::inventory_screen::Intent::Journal(page)) = screen.click(&pack, crate::ui::inventory_screen::Button::Left, false) else {
            panic!("RECIPES did not ask for the book");
        };
        crate::ui::journal::open_from_the_pack(&mut journal, &mut screen, page);
        // Grown as the frame grows it (`Journal::set_growth`).
        journal.set_growth(crate::ui::journal::growth_for(snapshot_layout()));
        let mut v = Vec::new();
        journal.build_into(font, &layers, &pack, player, aspect, language, &mut v);
        write(&format!("{out}/{tag}book_{shape}_{lang}.png"), &v, font);
    }
    println!("wrote the pack's way to the book to {out}");
}

/// **The menu pass's before-and-after**: the main menu, every page of the
/// settings and the pause screen, in English and in Russian, at whatever
/// `UI_SNAPSHOT_SIZE` says -- so a desktop and each phone are a run apiece,
/// and a "before" and an "after" (`UI_SNAPSHOT_TAG`) share a directory.
///
/// ```text
/// UI_SNAPSHOT_SIZE=2400x1080 UI_SNAPSHOT_SCALE=1.5 PRIMITIVE_TOUCH_UI=1 \
///   UI_SNAPSHOT_WORLD=<a picture of the shore> UI_SNAPSHOT_DIR=shots/menu \
///   cargo test -p primitive_client --lib menu_pass_snapshot -- --ignored --nocapture
/// ```
///
/// Over a picture of the world when `UI_SNAPSHOT_WORLD` names one, because
/// the main menu is drawn over a live scene and "is the scene still seen"
/// is half of what its layout is for.
#[test]
#[ignore = "a tool: writes PNGs of the main menu, the settings and the pause screen"]
fn menu_pass_snapshot() {
    wear_the_skin();
    let out = std::env::var("UI_SNAPSHOT_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let tag = std::env::var("UI_SNAPSHOT_TAG").unwrap_or_default();
    let touch = if crate::ui::widgets::touch_layout() { "_touch" } else { "" };
    let shape = format!("{}x{}{touch}", width(), height());
    let font = FontAtlas::for_size(32, 1_000);
    let (saves, worlds) = a_few_worlds();
    let mut settings = crate::settings::ClientSettings { ui_scale: ui_scale(), ..Default::default() };
    for (language, lang) in [(Language::English, "en"), (Language::Russian, "ru")] {
        settings.language = language;
        let mut menu = crate::ui::menu::Menu::new(crate::ui::menu::ServerList::default());
        menu.set_screen_size(width(), height());
        let mut pages: Vec<(crate::ui::menu::Screen, String)> = vec![
            (crate::ui::menu::Screen::Main, "main".to_string()),
            (crate::ui::menu::Screen::Paused, "paused".to_string()),
        ];
        pages.extend(menu_pass_settings_pages());
        for (screen, name) in pages {
            menu.screen = screen;
            menu_pass_page(&mut menu, &name);
            let context = crate::ui::menu::MenuContext {
                version: "1.5.0",
                font,
                settings: &settings,
                worlds: &worlds,
                background: backdrop(),
                layout: snapshot_layout(),
            };
            let mut vertices = Vec::new();
            menu.build_into(&context, &mut vertices);
            write(&format!("{out}/{tag}{name}_{shape}_{lang}.png"), &vertices, font);
        }
    }
    let _ = std::fs::remove_dir_all(&saves);
    println!("wrote the menu pass to {out}");
}

/// The settings screen's pages, by the name each picture is written under:
/// `settings` is the first page, which is the screen as it opens, and
/// the rest are `settings_<page>`.
fn menu_pass_settings_pages() -> Vec<(crate::ui::menu::Screen, String)> {
    crate::ui::menu::SettingsTab::ALL
        .iter()
        .map(|tab| {
            let name = if *tab == crate::ui::menu::SettingsTab::Game {
                "settings".to_string()
            } else {
                format!("settings_{}", format!("{tab:?}").to_lowercase())
            };
            (crate::ui::menu::Screen::Settings, name)
        })
        .collect()
}

/// Turns the menu to the page a picture is named for.
fn menu_pass_page(menu: &mut crate::ui::menu::Menu, name: &str) {
    if let Some(tab) = crate::ui::menu::SettingsTab::ALL.into_iter().find(|tab| {
        name == "settings" && *tab == crate::ui::menu::SettingsTab::Game
            || name.strip_prefix("settings_") == Some(format!("{tab:?}").to_lowercase().as_str())
    }) {
        menu.show_settings_tab(tab);
    }
}

/// **A pebble wound back on the drop key, frame by frame, as the interface
/// lets it be seen**: the real `Arms` stepped at sixty frames a second, and
/// the overlay laid out again only on the frames whose [`crate::UiKey`]
/// differs from the last one's -- the gate `frame::interface::build` keeps
/// -- so each picture is what was on the screen on that frame, not what
/// the gauge would have said had it been asked. Full breath, as a player
/// who has not just run has.
///
/// ```text
/// UI_SNAPSHOT_DIR=D:/primitive-night/bar BAR_TAG=before \
///   cargo test -p primitive_client --lib a_throw_wound_back_frame_by_frame -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a tool: writes PNGs of a throw wound back, frame by frame, as the rebuild key lets them be drawn"]
fn a_throw_wound_back_frame_by_frame() {
    use crate::logic::arms::{Arms, Wants};
    use crate::ui::widgets::{anchor, scale_about, Painter};
    wear_the_skin();
    let out = std::env::var("UI_SNAPSHOT_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("BAR_TAG").unwrap_or_else(|_| "now".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let font = FontAtlas::for_size(32, 1_000);
    let aspect = width() as f32 / height() as f32;
    let dt = 1.0 / 60.0;
    let start = std::time::Instant::now();
    let mut arms = Arms::default();
    let mut stamina = crate::logic::stamina::Stamina::new();
    let wants = |held: bool| Wants {
        throwable: Some(primitive_shared::types::BLOCK_PEBBLE),
        holding: true,
        drop_held: held,
        ..Wants::default()
    };
    let mut key: Option<crate::UiKey> = None;
    let mut shown: Vec<HotbarVertex> = Vec::new();
    let mut rebuilt = 0;
    // Held for 66 frames -- a whole throw and a little -- then let go.
    for frame in 1..=72usize {
        let now = start + std::time::Duration::from_secs_f32(frame as f32 * dt);
        arms.step(dt, now, wants(frame <= 66), &mut stamina);
        if arms.is_charging() {
            stamina.hold_breath();
        }
        let charge = arms.throw_charge();
        let gauge = crate::ui::hud::LineGauge::reading(None, arms.draw_power(), charge, None);
        // The fields of the key a throw can move, filled as
        // `frame::interface::build` fills them.
        let this = crate::UiKey {
            in_game: true,
            aspect: aspect.to_bits(),
            stamina: stamina.fraction().to_bits(),
            exhausted: stamina.is_exhausted(),
            line_gauge: gauge,
            ..crate::UiKey::default()
        };
        if key.as_ref() != Some(&this) {
            key = Some(this);
            rebuilt += 1;
            shown = belt_stand_in(font, 0);
            if gauge.is_drawn() {
                let mut painter = Painter::onto(font, Vec::new());
                crate::ui::hud::line_gauge(&mut painter, gauge);
                let mut gauge = painter.into_vertices();
                scale_about(&mut gauge, anchor::CENTRE(aspect), ui_scale());
                shown.extend(gauge);
            }
        }
        if [1, 3, 6, 9, 12, 18, 24, 30, 36, 42, 48, 54, 60, 66, 67, 72].contains(&frame) {
            println!("[bar {tag}] frame {frame}: charge {charge:?}");
            write(&format!("{out}/throw_{frame:02}_{tag}.png"), &shown, font);
        }
    }
    println!("[bar {tag}] the overlay was laid out on {rebuilt} of 72 frames");
}

/// **«E — поднять» under the crosshair** (`hud::pick_up_hint`), in every
/// language, alone and under a drawn bow's gauge -- the crowded case, an
/// arrow in a tree looked at with the bow up -- over the belt, with a
/// stand-in for the crosshair the overlay's shader draws.
///
/// Not among the golden frames (`tools/checks/golden_frames.ps1`): when the line
/// is up is held by a scenario
/// (`looking_at_a_thing_lying_says_which_key_takes_it_...`), and this is a
/// tool to look at how it reads.
///
/// ```text
/// UI_SNAPSHOT_DIR=shots/pick_up cargo test -p primitive_client --lib pick_up_hint_snapshot -- --ignored
/// ```
#[test]
#[ignore = "a tool: writes PNGs of the pick-up line for a person to look at"]
fn pick_up_hint_snapshot() {
    use crate::ui::widgets::{anchor, scale_about, Painter, Rect, Screen};
    wear_the_skin();
    let out = std::env::var("UI_SNAPSHOT_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let font = FontAtlas::for_size(32, 1_000);
    let aspect = width() as f32 / height() as f32;
    let keys = crate::ui::keybinds::Keybinds::default();
    let key = crate::ui::keybinds::key_name(keys.key(crate::ui::keybinds::Action::PickUp).expect("pick-up is bound"));
    for (language, lang) in [(Language::English, "en"), (Language::SimpleEnglish, "simple"), (Language::Russian, "ru"), (Language::Polish, "pl")] {
        let line = language.text(crate::ui::lang::Msg::PickUpHint).replace("{key}", key);
        for (gauge, when) in [(None, "alone"), (Some(crate::ui::hud::LineGauge::reading(None, Some(0.7), None, None)), "under_a_bow")] {
            let mut v = belt_stand_in(font, 0);
            let mut p = Painter::onto(font, Vec::new()).on_screen(Screen::new(width(), height()).grown_by(ui_scale()));
            p.quad(Rect::centred(0.0, 0.0, 0.004, 0.03), [1.0, 1.0, 1.0, 0.8]);
            p.quad(Rect::centred(0.0, 0.0, 0.03, 0.004), [1.0, 1.0, 1.0, 0.8]);
            if let Some(gauge) = gauge {
                crate::ui::hud::line_gauge(&mut p, gauge);
            }
            crate::ui::hud::pick_up_hint(&mut p, &line);
            let mut at_the_crosshair = p.into_vertices();
            scale_about(&mut at_the_crosshair, anchor::CENTRE(aspect), ui_scale());
            v.extend(at_the_crosshair);
            write(&format!("{out}/pick_up_{lang}_{when}.png"), &v, font);
        }
    }
    println!("wrote the pick-up line to {out}");
}

/// **The chat and a body, at whatever size the run says** -- the pictures
/// the second chat pass and the body's leather were checked by: the pack
/// beside a body's two pages, and the chat shut and fading, open with a
/// long line wrapped, scrolled back through its history, and with a line
/// typed past the end of its box.
///
/// ```text
/// UI_SNAPSHOT_SIZE=1920x1080 UI_SNAPSHOT_DIR=shots/chat \
///   cargo test -p primitive_client --lib chat_and_body_snapshot -- --ignored --nocapture
/// UI_SNAPSHOT_SIZE=2400x1080 UI_SNAPSHOT_SCALE=1.5 PRIMITIVE_TOUCH_UI=1 UI_SNAPSHOT_DIR=shots/chat \
///   cargo test -p primitive_client --lib chat_and_body_snapshot -- --ignored --nocapture
/// ```
///
/// The chat is grown about its corner and lifted over a phone's keyboard
/// exactly as `frame::interface` does it, over the belt it stands above.
#[test]
#[ignore = "a tool: writes PNGs of the chat and of a body beside the pack"]
fn chat_and_body_snapshot() {
    wear_the_skin();
    let out = std::env::var("UI_SNAPSHOT_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let touch = crate::ui::widgets::touch_layout();
    let shape = format!("{}x{}{}", width(), height(), if touch { "_touch" } else { "" });
    let font = FontAtlas::for_size(32, 1_000);
    let layers = FaceLayers::empty_for_test();
    let aspect = width() as f32 / height() as f32;
    let layout = snapshot_layout();
    let language = Language::Russian;
    let pack = a_playing_pack();

    // The pack, and a body with the same things in it, on its rucksack page.
    {
        let mut screen = InventoryScreen::new();
        screen.set_touch(touch);
        screen.open = true;
        screen.sync(&pack);
        let v = screen.build(font, &layers, &pack, 0.7, language);
        write_grown(&format!("{out}/body_0_pack_{shape}.png"), &v, font, crate::ui::inventory_screen::grow_by(layout));

        let mut contents = Inventory::body(true);
        for (square, stack) in pack.slots().iter().enumerate().take(primitive_shared::inventory::SLOTS) {
            if let Some(stack) = stack {
                contents.put_in_slot(square, *stack);
            }
        }
        for offset in [0, 3, 11] {
            contents.put_in_slot(primitive_shared::inventory::CORPSE_COMPARTMENT.start + offset, Stack::new(BLOCK_FLINT, 3));
        }
        let mut body = ChestScreen::new();
        body.show((0, 0, 0), contents, Some(primitive_shared::types::BLOCK_CORPSE), ContainerKind::Chest, None, None);
        write_grown(&format!("{out}/body_1_corpse_{shape}.png"), &body.build(font, &layers, &pack, language), font, body.grow_by(layout));
        let tab = crate::ui::chest_screen::page_tab_rect(true);
        body.set_cursor(Some((tab.centre_x(), tab.centre_y())));
        let _ = body.click(&pack, crate::ui::inventory_screen::Button::Left, false, false);
        write_grown(&format!("{out}/body_2_corpse_rucksack_{shape}.png"), &body.build(font, &layers, &pack, language), font, body.grow_by(layout));
    }

    // The chat, drawn the way the frame draws it.
    let shoot = |chat: &crate::ui::chat::Chat, now: std::time::Instant, name: &str| {
        let mut v = belt_stand_in(font, 2);
        crate::ui::widgets::scale_about(&mut v, crate::ui::widgets::anchor::BOTTOM(aspect), ui_scale());
        let from = v.len();
        chat.build_into(font, aspect, touch, language, now, &mut v);
        let grown = layout.fit_from_corner(crate::ui::chat::EXTENT);
        crate::ui::widgets::scale_about(&mut v[from..], crate::ui::widgets::anchor::BOTTOM_LEFT(aspect), grown);
        crate::ui::widgets::lift(&mut v[from..], crate::ui::chat::keyboard_lift(touch, chat.is_typing(), grown));
        write(&format!("{out}/{name}_{shape}.png"), &v, font);
    };
    let start = std::time::Instant::now();
    let conversation = |chat: &mut crate::ui::chat::Chat| {
        let at = |seconds: u64| start + std::time::Duration::from_secs(seconds);
        chat.note("Ада вошла в игру", at(0));
        for i in 0..14 {
            chat.said("Борис", false, &format!("строка {i}: кто видел кабана у дубильни?"), at(1));
        }
        chat.said("Ада", false, "медь в холмах за озером, возьми кремень и две верёвки, а лучше три -- там обрыв, и спускаться придётся долго, а солнце уже садится", at(2));
        chat.note("Сервер перезапустится через пять минут", at(4));
        chat.said("я", true, "иду, несу кремень", at(8));
        chat.said("Ада", false, "жду у брода", at(11));
    };

    // Shut: what was said a while ago is fading, the newest is still full.
    {
        let mut chat = crate::ui::chat::Chat::new();
        conversation(&mut chat);
        shoot(&chat, start + std::time::Duration::from_millis(11_800), "chat_1_shut_fading");
    }
    // Open: everything back, the long line wrapped, the clock on.
    {
        let mut chat = crate::ui::chat::Chat::new();
        conversation(&mut chat);
        chat.show_stamps(true);
        chat.open(start);
        shoot(&chat, start, "chat_2_open_wrapped");
        // ...scrolled back into the history, with the bar saying where.
        chat.page(true);
        shoot(&chat, start, "chat_3_scrolled");
        // ...and a line typed past the end of the box: the window follows
        // the caret, which is at the end.
        chat.page(false);
        chat.show_stamps(false);
        chat.paste("а ещё захвати смолы, она у старой сосны на западном склоне, и не забудь про факелы -- в пещере темно");
        shoot(&chat, start, "chat_4_long_input");
        // ...and an empty box, which says which keys it answers.
        let mut empty = crate::ui::chat::Chat::new();
        conversation(&mut empty);
        empty.open(start);
        shoot(&empty, start, "chat_5_empty_box");
    }
    println!("wrote the chat and the body to {out}");
}

/// Every screen the editor offers, in every language, on a desktop and on
/// a phone: the pictures of what `ui::overflow_tests` measures, for the
/// person who has to decide whether a fix that passes it also *reads*.
///
/// ```text
/// UI_SHOTS=new_world,choose_name UI_SNAPSHOT_DIR=<out> cargo test -p primitive_client \
///   --lib every_language_snapshot -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a tool: writes PNGs of every screen in every language"]
fn every_language_snapshot() {
    use crate::ui::lang::Language;
    use crate::ui::preview::{self, Shot};
    let out = std::env::var("UI_SNAPSHOT_DIR").unwrap_or_else(|_| "ui_languages".to_string());
    std::fs::create_dir_all(&out).expect("the output folder");
    let wanted = std::env::var("UI_SHOTS").ok();
    crate::ui::widgets::use_skin(snapshot_skin());
    for &shot in Shot::ALL {
        if wanted.as_deref().is_some_and(|list| !list.split(',').any(|key| key.trim() == shot.key())) {
            continue;
        }
        for language in [Language::English, Language::SimpleEnglish, Language::Russian, Language::Polish] {
            for (w, h, touch) in [(1280u32, 720u32, false), (2712, 1220, true)] {
                let built = preview::build(shot, language, w, h, 1.0, touch);
                let canvas = preview::paint(&built, w, h);
                let mut picture = image::RgbaImage::new(w, h);
                for (at, pixel) in canvas.pixels.iter().enumerate() {
                    picture.put_pixel(at as u32 % w, at as u32 / w, image::Rgba([to_srgb(pixel[0]), to_srgb(pixel[1]), to_srgb(pixel[2]), 255]));
                }
                let path = format!("{out}/{}_{:?}_{w}x{h}.png", shot.key(), language);
                picture.save(&path).expect("write png");
            }
        }
    }
    println!("wrote the screens to {out}");
}

// The three-variant comparison tool (`ui_variants_snapshot`) that drew
// hide, carved wood and stone-and-clay side by side is gone with the
// materials it compared: a sheet can no longer name them (`ui::style`,
// "Charcoal"), and `layout_sheet_snapshot` below is the before-and-after
// of what replaced them.

/// Every screen in `preview::Shot::ALL` -- the menus, the pack and its
/// pages, the book, the HUD, and the states play leaves them in -- on a
/// desktop and on a phone held sideways, in Russian, as one picture a
/// screen (`UI_SHOTS` narrows it to a few).
///
/// **Before and after in one sheet, from two runs of this tool.** Run once
/// on the build before a change with `UI_LAYOUT_PREFIX` naming the raw
/// pictures, then on the build after it with `UI_BEFORE_DIR` pointing at
/// them: each sheet is then the old screen beside the new one, the same
/// size, the same language, the same window -- the only kind of
/// comparison whose difference is the change.
///
/// ```text
/// UI_SNAPSHOT_DIR=<out> UI_LAYOUT_PREFIX=before cargo test -p primitive_client \
///   --lib layout_sheet_snapshot -- --ignored --nocapture
/// UI_SNAPSHOT_DIR=<out> UI_LAYOUT_PREFIX=after UI_BEFORE_DIR=<out> UI_BEFORE_PREFIX=before ...
/// ```
#[test]
#[ignore = "a tool: writes before-and-after sheets of the layout for a person to look at"]
fn layout_sheet_snapshot() {
    use crate::ui::preview::{self, Shot};
    let out = std::env::var("UI_SNAPSHOT_DIR").unwrap_or_else(|_| "ui_layout".to_string());
    let prefix = std::env::var("UI_LAYOUT_PREFIX").unwrap_or_else(|_| "layout".to_string());
    let before = std::env::var("UI_BEFORE_DIR").ok().map(|dir| {
        (std::path::PathBuf::from(dir), std::env::var("UI_BEFORE_PREFIX").unwrap_or_else(|_| "before".to_string()))
    });
    std::fs::create_dir_all(&out).expect("the output folder");
    crate::ui::widgets::use_skin(snapshot_skin());
    // A phone's 2712x1220 at the desktop's width: the layout answers the
    // shape and the finger, not the pixel count, and a sheet whose two
    // halves are the same width is one a person can read across.
    let windows = [(1280u32, 720u32, false), (1280, 576, true)];
    let tall: u32 = windows.iter().map(|w| w.1).sum();
    let put = |onto: &mut image::RgbaImage, canvas: &preview::Canvas, y: u32| {
        for (at, pixel) in canvas.pixels.iter().enumerate() {
            let (px, py) = (at as u32 % canvas.width, at as u32 / canvas.width);
            onto.put_pixel(px, y + py, image::Rgba([to_srgb(pixel[0]), to_srgb(pixel[1]), to_srgb(pixel[2]), 255]));
        }
    };
    // Every screen the editor knows, not the five the first layout pass
    // was about: the redesign (`ui::style`, "Charcoal") is judged on all
    // of them, and a screen left out of the sheet is a screen nobody
    // looked at. `UI_SHOTS` narrows it while working on one.
    let wanted = std::env::var("UI_SHOTS").ok();
    for &shot in Shot::ALL {
        if wanted.as_deref().is_some_and(|list| !list.split(',').any(|key| key.trim() == shot.key())) {
            continue;
        }
        // The main menu twice a window: beside a scene (the backdrop on,
        // the default) and with none (`MenuColumn::centred`).
        let scenes: &[bool] = if shot == Shot::Main { &[true, false] } else { &[true] };
        let tall = tall * scenes.len() as u32;
        let mut picture = image::RgbaImage::from_pixel(1280, tall, image::Rgba([24, 20, 17, 255]));
        let mut y = 0;
        for &scene in scenes {
            for (w, h, touch) in windows {
                let draw = || preview::build(shot, crate::ui::lang::Language::Russian, w, h, 1.0, touch);
                let built = if scene { draw() } else { preview::without_scene(draw) };
                put(&mut picture, &preview::paint(&built, w, h), y);
                y += h;
            }
        }
        let raw = format!("{out}/{prefix}_{}.png", shot.key());
        picture.save(&raw).expect("write png");
        println!("wrote {raw}");
        let Some((dir, old_prefix)) = &before else {
            continue;
        };
        // A screen new to the editor has no "before": its picture stands
        // alone under its raw name.
        let Ok(old) = image::open(dir.join(format!("{old_prefix}_{}.png", shot.key()))) else {
            continue;
        };
        let old = old.to_rgba8();
        let tall = tall.max(old.height());
        // Before on the left, after on the right, a caption over each.
        let (band, wide) = (48u32, 1280 * 2 + 16);
        let mut sheet = image::RgbaImage::from_pixel(wide, tall + band, image::Rgba([24, 20, 17, 255]));
        image::imageops::overlay(&mut sheet, &old, 0, band as i64);
        image::imageops::overlay(&mut sheet, &picture, 1280 + 16, band as i64);
        let mut strip = preview::Canvas::flat(wide, band, [24, 20, 17]);
        let aspect = wide as f32 / band as f32;
        let mut p = crate::ui::widgets::Painter::onto(preview::font(), Vec::new());
        p.text("ДО", -aspect + 0.5, 0.5, 16.0, crate::ui::widgets::ink::accent());
        p.text("ПОСЛЕ", 0.5, 0.5, 16.0, crate::ui::widgets::ink::accent());
        strip.paint(&p.into_vertices(), preview::font(), &preview::Game::pictures());
        put(&mut sheet, &strip, 0);
        let path = format!("{out}/до_после_{}.png", shot.key());
        sheet.save(&path).expect("write the sheet");
        println!("wrote {path}");
    }
}

/// **The first minute's line and the pack's tabs on a small window and a
/// big one**, as the game draws them now and as it drew them before it was
/// told the window (`widgets::Screen`): a painter with no screen is exactly
/// the old drawing, so both halves of each sheet come out of one binary.
///
/// Each picture is the window cropped round the line and blown up four
/// times, nearest-neighbour, so a pixel of the window is a square on the
/// sheet and nothing is judged through a viewer's own smoothing.
///
/// ```text
/// UI_SNAPSHOT_DIR=shots cargo test -p primitive_client --lib \
///     small_window_text_snapshot -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a tool: writes PNGs of text on a small window and a big one"]
fn small_window_text_snapshot() {
    use crate::ui::preview::Canvas;
    use crate::ui::widgets::{Painter, Screen};
    let out = std::env::var("UI_SNAPSHOT_DIR").unwrap_or_else(|_| "ui_snapshots".to_string());
    std::fs::create_dir_all(&out).expect("create the snapshot directory");
    let font = FontAtlas::for_size(32, 1_000);
    let shoot = |name: &str, (w, h): (u32, u32), told: bool, draw: &dyn Fn(&mut Painter)| {
        let mut painter = Painter::onto(font, Vec::new());
        if told {
            painter = painter.on_screen(Screen::new(w, h));
        }
        draw(&mut painter);
        let vertices = painter.into_vertices();
        let mut canvas = Canvas::flat(w, h, [96, 104, 88]);
        canvas.paint(&vertices, font, &crate::ui::preview::Game::pictures());
        // The box the drawing occupies, a few pixels wider.
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for v in &vertices {
            let (x, y) = canvas.to_pixel((v.position[0], v.position[1]));
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
        }
        let pad = 6.0;
        let (cx0, cy0) = ((x0 - pad).max(0.0) as u32, (y0 - pad).max(0.0) as u32);
        let (cx1, cy1) = ((x1 + pad).min(w as f32) as u32, (y1 + pad).min(h as f32) as u32);
        const ZOOM: u32 = 4;
        let mut image = image::RgbaImage::new((cx1 - cx0) * ZOOM, (cy1 - cy0) * ZOOM);
        for (x, y, pixel) in image.enumerate_pixels_mut() {
            let p = canvas.pixels[((cy0 + y / ZOOM) * w + cx0 + x / ZOOM) as usize];
            *pixel = image::Rgba([to_srgb(p[0]), to_srgb(p[1]), to_srgb(p[2]), 255]);
        }
        let path = format!("{out}/{name}.png");
        image.save(&path).expect("write png");
        println!("wrote {path}");
    };
    for (w, h) in [(640, 360), (1920, 1080)] {
        for (language, code) in [(Language::English, "en"), (Language::Russian, "ru")] {
            let line = language.text(crate::ui::lang::Msg::StepStone);
            for (told, when) in [(false, "before"), (true, "after")] {
                shoot(
                    &format!("first_minute_{w}x{h}_{code}_{when}"),
                    (w, h),
                    told,
                    &|p| crate::ui::hud::first_minute_line(p, line),
                );
            }
        }
        // The pack's tabs are panel text, which is not floored: what changed
        // for them is the `Ю` itself, so there is one picture a size.
        shoot(&format!("tabs_{w}x{h}_ru"), (w, h), true, &|p| {
            let scale = crate::ui::widgets::size::body();
            p.text("ПОЖИТКИ  РЮКЗАК  ЮГ юла", -0.6, 0.0, scale, crate::ui::widgets::ink::text());
            p.text("ПОЖИТКИ  РЮКЗАК  ЮГ юла", -0.6, -0.1, scale * 1.6, crate::ui::widgets::ink::text());
        });
    }
}

/// The map over five kinds of country -- a coast, mountains, a wood, a
/// river, and a long walk -- each a real place in a generated world,
/// found by its biome on a coarse sweep and surveyed the way the game
/// surveys what a server streams. The pictures the sketch is argued from:
/// the same five places drawn before a change and after it.
///
/// ```text
/// UI_SNAPSHOT_DIR=shots cargo test -p primitive_client --lib \
///     map_places_snapshot -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a tool: writes PNGs of the map over five kinds of country"]
fn map_places_snapshot() {
    wear_the_skin();
    use crate::logic::map::survey;
    use crate::ui::journal::{Journal, Tab};
    use crate::ui::map_screen::PlayerMark;
    use primitive_shared::packed::PackedChunk;
    use primitive_shared::trail::{Mark, MarkKind};
    use primitive_shared::types::ChunkPos;
    use primitive_shared::worldgen::{Biome, Preset, WorldGen, SEA_LEVEL};

    let out = std::env::var("UI_SNAPSHOT_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let font = FontAtlas::for_size(32, 1_000);
    let layers = FaceLayers::empty_for_test();
    let pack = a_playing_pack();
    let aspect = width() as f32 / height() as f32;
    let generator = WorldGen::with_preset(4242, Preset::Normal);

    // The nearest column to the origin, on a sweep 48 blocks apart, that
    // passes `wanted`. Nearest first, so the places are the same every run.
    let mut sweep: Vec<(i32, i32)> = (-100..=100).flat_map(|zi| (-100..=100).map(move |xi| (xi, zi))).collect();
    sweep.sort_by_key(|&(xi, zi)| (xi * xi + zi * zi, zi, xi));
    let find = |wanted: &dyn Fn(i32, i32) -> bool| -> (i32, i32) {
        sweep
            .iter()
            .map(|&(xi, zi)| (xi * 48, zi * 48))
            .find(|&(x, z)| wanted(x, z))
            .expect("a place like that within five kilometres")
    };
    let wet = |x: i32, z: i32| generator.height_at(x, z) < SEA_LEVEL - 2;
    let coast = find(&|x, z| {
        generator.biome_at(x, z) == Biome::Beach && {
            let ring: Vec<bool> = (0..16)
                .map(|i| {
                    let a = i as f32 * std::f32::consts::TAU / 16.0;
                    wet(x + (a.cos() * 70.0) as i32, z + (a.sin() * 70.0) as i32)
                })
                .collect();
            let n = ring.iter().filter(|w| **w).count();
            (5..=11).contains(&n)
        }
    });
    let mountains = find(&|x, z| {
        matches!(generator.biome_at(x, z), Biome::Mountains | Biome::SnowyPeaks) && generator.height_at(x, z) > 150
    });
    let wood = find(&|x, z| {
        matches!(generator.biome_at(x, z), Biome::Forest | Biome::BirchForest | Biome::Taiga)
            && [(-60, 0), (60, 0), (0, -60), (0, 60)].iter().all(|(dx, dz)| !wet(x + dx, z + dz))
    });
    let river = find(&|x, z| {
        generator.biome_at(x, z) == Biome::River
            && [(-80, 0), (80, 0), (0, -80), (0, 80)].iter().filter(|(dx, dz)| !wet(x + dx, z + dz)).count() >= 3
    });
    println!("[places] coast {coast:?} mountains {mountains:?} wood {wood:?} river {river:?}");

    for (name, (x, z), zoom_outs) in [
        ("coast", coast, 0),
        ("mountains", mountains, 0),
        ("wood", wood, 0),
        ("river", river, 0),
        ("walk", coast, 2),
    ] {
        let mut journal = Journal::new();
        let (cx, cz) = (x.div_euclid(16), z.div_euclid(16));
        let reach = if zoom_outs > 0 { (20, 12) } else { (11, 7) };
        let started = std::time::Instant::now();
        for dz in -reach.1..=reach.1 {
            for dx in -reach.0..=reach.0 {
                let pos = ChunkPos::new(cx + dx, cz + dz);
                journal.explored.insert(pos, survey(&PackedChunk::pack(&generator.generate_chunk(pos))));
            }
        }
        println!("[places] {name}: {} chunks in {:?}", journal.explored.surveyed(), started.elapsed());
        // A cairn where the player stands, so the arrow is on the paper.
        let y = generator.height_at(x, z) + 1;
        journal.explored.pretend_walked(vec![Mark { at: (x, y, z), kind: MarkKind::Cairn, name: String::new() }]);
        journal.set_carries_map(true);
        journal.toggle(Tab::Map);
        let player = PlayerMark { x: x as f32 + 0.5, z: z as f32 + 0.5, yaw: -0.6, known: true };
        // Zoomed out the way a player does it: the minus button, pressed.
        let minus = crate::ui::map_screen::control_rect(crate::ui::map_screen::Control::ZoomOut, crate::ui::journal::body_rect(aspect));
        for _ in 0..zoom_outs {
            journal.set_cursor(Some((minus.centre_x(), minus.centre_y())), aspect, player);
            let _ = journal.press(aspect, player);
            journal.release();
        }
        journal.set_cursor(None, aspect, player);
        // A walk through the place: a step of three blocks at a time, the
        // heading wandering a little each step, from the cairn outwards and
        // round. Fed through `walked_to`, as the frame feeds it.
        let mut seed = 0x2545_f491_u32 ^ (x as u32).wrapping_mul(31) ^ (z as u32);
        let mut random = move || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as f32 / u32::MAX as f32
        };
        let (mut wx, mut wz, mut heading) = (x as f32, z as f32, random() * std::f32::consts::TAU);
        let steps = if zoom_outs > 0 { 260 } else { 90 };
        for _ in 0..steps {
            heading += (random() - 0.5) * 0.7;
            wx += heading.cos() * 3.0;
            wz += heading.sin() * 3.0;
            journal.explored.walked_to(wx.floor() as i32, wz.floor() as i32);
        }
        sketched(&mut journal, player, aspect);
        let mut vertices = Vec::new();
        journal.build_into(font, &layers, &pack, player, aspect, Language::English, &mut vertices);
        write(&format!("{out}/map_{name}.png"), &vertices, font);
    }
}

/// The thumb controls through a press of `...`, a press of MENU, the pause
/// menu shut again, `...` again and a jump -- drawn the way the frame
/// draws them, **out of a picture that is laid out again only when the
/// interface's key changes** (`UiKey`). Twice: `before` keyed as it was,
/// on everything but the glass, with the jump changing the stamina the key
/// does carry; `after` keyed on the glass as well (`Touch::ui_key`).
///
/// ```text
/// UI_SNAPSHOT_SIZE=2400x1080 UI_SNAPSHOT_DIR=shots cargo test -p primitive_client --lib \
///     glass_after_the_menu_snapshot -- --ignored
/// ```
#[test]
#[ignore = "a tool: writes PNGs of the thumb controls through the menu and back"]
fn glass_after_the_menu_snapshot() {
    use crate::platform::touch::Touch;
    use crate::platform::TouchPhase;
    use crate::settings::{Emits, TouchLayout};
    use crate::ui::widgets::Painter;
    let out = std::env::var("UI_SNAPSHOT_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let font = FontAtlas::for_size(32, 1_000);
    let size = crate::platform::Size::new(width(), height());
    let slot_of = |emits: Emits| (0..TouchLayout::BUTTONS).find(|&s| TouchLayout::default().buttons[s].emits == emits).expect("on the glass");
    let (hub, menu, jump) = (slot_of(Emits::More), slot_of(Emits::Key(crate::platform::Key::Escape)), slot_of(Emits::Key(crate::platform::Key::Space)));

    for (version, keyed_on_the_glass) in [("before", false), ("after", true)] {
        let mut touch = Touch::default();
        touch.resize(size, TouchLayout::default(), 1.5);
        let mut cached: Option<(u64, Vec<HotbarVertex>)> = None;
        let (mut paused, mut stamina) = (false, 0u32);
        let now = std::time::Instant::now();
        let press = |touch: &mut Touch, finger: u64, slot: usize, phase: TouchPhase| {
            let (x, y) = touch.layout().buttons[slot].centre;
            touch.handle(finger, phase, x, y, now);
        };
        // A step of the sequence: the glass, whether the pause menu is up,
        // and the stamina the key does carry.
        type Step<'a> = &'a dyn Fn(&mut Touch, &mut bool, &mut u32);
        let steps: [(&str, Step); 6] = [
            ("1_idle", &|_, _, _| {}),
            ("2_wheel_tapped", &|t, _, _| {
                press(t, 1, hub, TouchPhase::Started);
                press(t, 1, hub, TouchPhase::Ended);
            }),
            ("3_menu_tapped", &|t, p, _| {
                press(t, 2, menu, TouchPhase::Started);
                *p = true;
                t.release_all();
            }),
            ("4_menu_closed", &|_, p, _| *p = false),
            ("5_wheel_tapped_again", &|t, _, _| {
                press(t, 3, hub, TouchPhase::Started);
                press(t, 3, hub, TouchPhase::Ended);
            }),
            ("6_jump", &|t, _, s| {
                press(t, 4, jump, TouchPhase::Started);
                press(t, 4, jump, TouchPhase::Ended);
                *s += 1;
            }),
        ];
        for (name, step) in steps {
            step(&mut touch, &mut paused, &mut stamina);
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (paused, stamina).hash(&mut h);
            if keyed_on_the_glass {
                touch.ui_key().hash(&mut h);
            }
            let key = h.finish();
            if cached.as_ref().is_none_or(|(k, _)| *k != key) {
                let mut painter = Painter::new(font);
                if paused {
                    painter.text_centred("[ the pause menu ]", 0.0, 0.05, 3.0, [1.0; 4]);
                } else {
                    crate::ui::hud::touch_controls(&mut painter, touch.layout(), |slot| touch.is_held(slot), touch.stick_thumb(), Language::English);
                }
                cached = Some((key, painter.into_vertices()));
            }
            let mut vertices = cached.as_ref().expect("laid out").1.clone();
            // What is true on the glass, written over the picture: the
            // wheel's members answer to a finger whether drawn or not.
            let mut caption = Painter::new(font);
            let live = if touch.layout().buttons[menu].shown { "wheel open: MENU, CHAT, F3 answer a tap" } else { "wheel shut" };
            caption.text(&format!("{version} / {name} / {live}"), -1.9, 0.95, 2.0, [1.0, 0.9, 0.3, 1.0]);
            vertices.extend(caption.into_vertices());
            write(&format!("{out}/glass_{version}_{name}.png"), &vertices, font);
        }
    }
}

/// A map of generated country with nobody's mark on it, open, for the
/// map pictures below: the player stands at `(30, -12)` facing a little
/// south of east.
fn a_country_with_no_marks() -> (crate::ui::journal::Journal, crate::ui::map_screen::PlayerMark) {
    use crate::logic::map::survey;
    use crate::ui::journal::{Journal, Tab};
    use primitive_shared::packed::PackedChunk;
    use primitive_shared::types::ChunkPos;
    use primitive_shared::worldgen::{Preset, WorldGen};
    let generator = WorldGen::with_preset(4242, Preset::Normal);
    let mut journal = Journal::new();
    for cx in -14..14 {
        for cz in -9..9 {
            let pos = ChunkPos::new(cx, cz);
            journal.explored.insert(pos, survey(&PackedChunk::pack(&generator.generate_chunk(pos))));
        }
    }
    journal.explored.pretend_walked(Vec::new());
    for i in 0..80 {
        let t = i as f32 * 0.08;
        journal.explored.walked_to((-60.0 + t * 20.0) as i32, (20.0 * (t * 1.3).sin() - 12.0) as i32);
    }
    journal.set_carries_map(true);
    journal.toggle(Tab::Map);
    (journal, crate::ui::map_screen::PlayerMark { x: 30.5, z: -11.5, yaw: 0.6, known: true })
}

/// Presses one of the map's buttons the way a mouse does.
fn press_map(journal: &mut crate::ui::journal::Journal, control: crate::ui::map_screen::Control, player: crate::ui::map_screen::PlayerMark, aspect: f32) {
    let rect = crate::ui::map_screen::control_rect(control, crate::ui::journal::body_rect(aspect));
    journal.set_cursor(Some((rect.centre_x(), rect.centre_y())), aspect, player);
    let _ = journal.press(aspect, player);
    journal.release();
    journal.set_cursor(None, aspect, player);
}

/// The map at three zooms -- as it opens, two steps in, and all the way in
/// -- each page whole. The before and after of the finer levels: the
/// closest zoom was eight texels a block stretched to forty-three pixels.
///
/// ```text
/// UI_SNAPSHOT_SIZE=1920x1080 UI_SNAPSHOT_DIR=shots cargo test -p primitive_client --lib \
///     map_zoom_snapshot -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a tool: writes PNGs of the map at three zooms"]
fn map_zoom_snapshot() {
    wear_the_skin();
    use crate::ui::map_screen::Control;
    let out = std::env::var("UI_SNAPSHOT_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let font = FontAtlas::for_size(32, 1_000);
    let layers = FaceLayers::empty_for_test();
    let pack = a_playing_pack();
    let aspect = width() as f32 / height() as f32;
    let (mut journal, player) = a_country_with_no_marks();
    for (name, presses) in [("1_open", 0), ("2_two_steps_in", 2), ("3_all_the_way_in", 3)] {
        for _ in 0..presses {
            press_map(&mut journal, Control::ZoomIn, player, aspect);
        }
        let started = std::time::Instant::now();
        sketched(&mut journal, player, aspect);
        println!("[zoom] {name}: page drawn in {:?}", started.elapsed());
        let mut vertices = Vec::new();
        journal.build_into(font, &layers, &pack, player, aspect, Language::English, &mut vertices);
        write(&format!("{out}/map_zoom_{name}.png"), &vertices, font);
    }
}

/// A zoom in and out, a frame at a time, with the frame's own ration for
/// drawing tiles (4 ms, `MAP_TILE_BUDGET`): `map_clip_NNN.png`, for a clip
/// of what a player sees while the new page is drawn.
///
/// ```text
/// UI_SNAPSHOT_SIZE=1920x1080 UI_SNAPSHOT_DIR=shots/clip cargo test -p primitive_client --lib \
///     map_zoom_clip_snapshot -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a tool: writes a PNG a frame of the map through a zoom in and out"]
fn map_zoom_clip_snapshot() {
    wear_the_skin();
    use crate::ui::map_screen::Control;
    let out = std::env::var("UI_SNAPSHOT_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let font = FontAtlas::for_size(32, 1_000);
    let layers = FaceLayers::empty_for_test();
    let pack = a_playing_pack();
    let aspect = width() as f32 / height() as f32;
    let (mut journal, player) = a_country_with_no_marks();
    sketched(&mut journal, player, aspect);
    let script = [
        (None, 6),
        (Some(Control::ZoomIn), 14),
        (Some(Control::ZoomIn), 14),
        (Some(Control::ZoomIn), 14),
        (Some(Control::ZoomOut), 14),
        (Some(Control::ZoomOut), 14),
        (Some(Control::ZoomOut), 14),
        (Some(Control::ZoomOut), 14),
    ];
    let mut frame = 0;
    for (control, frames) in script {
        if let Some(control) = control {
            press_map(&mut journal, control, player, aspect);
        }
        for _ in 0..frames {
            journal.set_pixels_per_unit(height() as f32 / 2.0);
            journal.prepare_map(player, aspect, std::time::Duration::from_millis(4));
            crate::ui::map_sketch::held_for_pictures::upload(&journal.take_map_uploads());
            let mut vertices = Vec::new();
            journal.build_into(font, &layers, &pack, player, aspect, Language::English, &mut vertices);
            write(&format!("{out}/map_clip_{frame:03}.png"), &vertices, font);
            frame += 1;
        }
    }
    println!("[clip] {frame} frames");
}

/// Pictures of the developer console: shut, open over a log, a command being
/// typed with what Tab offers under it, and a script's error with its file
/// and line. Named for the window's size, so the 1280x720 and 2560x1440 sets
/// can sit side by side.
///
/// ```text
/// UI_SNAPSHOT_SIZE=2560x1440 UI_SNAPSHOT_DIR=shots/console \
///     cargo test -p primitive_client --lib console_snapshot -- --ignored
/// ```
#[test]
#[ignore = "a tool: writes PNGs of the developer console for a person to look at"]
fn console_snapshot() {
    use crate::console::commands::{self, Game};
    use crate::console::{Console, Kind};
    use crate::platform::Key;

    /// Settings and nothing else: the commands' own replies, no world.
    struct Desk {
        settings: crate::settings::ClientSettings,
        cfg: std::path::PathBuf,
    }
    impl Game for Desk {
        fn settings(&mut self) -> &mut crate::settings::ClientSettings {
            &mut self.settings
        }
        fn settings_changed(&mut self) {}
        fn send_command(&mut self, line: &str) -> Result<(), String> {
            println!("[chat] <server> sent {line}");
            Ok(())
        }
        fn cfg_dir(&self) -> std::path::PathBuf {
            self.cfg.clone()
        }
    }

    wear_the_skin();
    let out = std::env::var("UI_SNAPSHOT_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let size = format!("{}x{}", width(), height());
    let font = FontAtlas::for_size(32, 1_000);
    let layout = snapshot_layout();
    let now = std::time::Instant::now();
    let cfg = std::env::temp_dir().join(format!("primitive-console-snapshot-{}", std::process::id()));
    std::fs::create_dir_all(&cfg).expect("a cfg folder");
    std::fs::write(cfg.join("night.cfg"), "// the night bench\nvsync 0\nveiw 12\nbench 30\n").expect("a cfg");
    let mut desk = Desk { settings: crate::settings::ClientSettings::default(), cfg: cfg.clone() };

    let paint = |console: &Console, language: Language, name: &str| {
        let mut vertices = belt_stand_in(font, 0);
        crate::ui::widgets::scale_about(&mut vertices, crate::ui::widgets::anchor::BOTTOM(width() as f32 / height() as f32), ui_scale());
        crate::console::draw::build_into(console, font, layout, language, now, &mut vertices);
        write(&format!("{out}/console_{name}_{size}.png"), &vertices, font);
    };

    // Shut: nothing of it on the screen.
    let mut console = Console::new();
    paint(&console, Language::English, "closed");

    // Open over a log: what the process printed, and commands answering.
    for line in [
        "gpu: NVIDIA GeForce GTX 1050 Ti (DiscreteGpu, Vulkan) texture array layers: 2048",
        "[opt] PRIMITIVE_OPT_LOD=4",
        "[season] PRIMITIVE_SEASON_DAY=25: the world's clock moved 6 day(s) on, to day 25 of the year (autumn)",
        "[F3] fps=144 frame(avg/p95/p99)=6.9/8.1/9.4ms still=0% | chunks loaded=1257 pending=0 mesh_queue=0 arrivals=0 lighting=0 | meshed/s=0 mesh_time/s=0.0ms | integrated/s=0 chunk_time/s=0.0ms upload/s=0.0ms | players=0 entities=6 prints=0 draws=212 tris=255k/170k cut=31k culled=402",
        "[chat] <server> time of day set to 0.500",
    ] {
        console.state.say(Kind::Printed, line);
    }
    console.open(now);
    for line in ["view 12", "get msaa", "echo $view chunks, $msaa samples"] {
        console.state.say(Kind::Typed, format!("> {line}"));
        console.run(line, "console");
        commands::step(&mut console, &mut desk, 1.0 / 60.0);
    }
    paint(&console, Language::English, "open_log");
    paint(&console, Language::Russian, "open_log_ru");

    // Typing, with Tab's candidates hanging under the line.
    let typing = |console: &mut Console, typed: &str, tab: bool| {
        for c in typed.chars() {
            let text: crate::platform::Text = std::iter::once(c).collect();
            console.key(true, None, text, true, false, false, false, false, now);
        }
        if tab {
            console.key(true, Some(Key::Tab), crate::platform::Text::default(), true, false, false, false, false, now);
        }
    };
    typing(&mut console, "sha", true);
    paint(&console, Language::English, "typing_completion");

    // A script's error, named by its file and line.
    let mut console = Console::new();
    console.open(now);
    console.state.say(Kind::Typed, "> exec night");
    console.run("exec night", "console");
    for _ in 0..3 {
        commands::step(&mut console, &mut desk, 1.0 / 60.0);
    }
    typing(&mut console, "exec ../client_settings.toml", false);
    console.submit();
    for _ in 0..3 {
        commands::step(&mut console, &mut desk, 1.0 / 60.0);
    }
    paint(&console, Language::English, "script_error");
    let _ = std::fs::remove_dir_all(cfg);
}

/// **The globe on the client** (`docs/world/sphere_plan.md`, step 5): the
/// view from orbit of one seed as a cylinder and as a ball, the new-world
/// form with the size row explained in both editions, and the map open
/// over a globe's ground -- on a coast off home, and across the range edge
/// half a ring away, where each row closes round its own ring. In English
/// and Russian, at whatever size `UI_SNAPSHOT_SIZE` says, so a phone and a
/// desktop are two runs:
///
/// ```text
/// UI_SNAPSHOT_SIZE=1920x1080 UI_SNAPSHOT_DIR=target/globe/step5 \
///   cargo test -p primitive_client --lib globe_snapshot -- --ignored --nocapture
/// UI_SNAPSHOT_SIZE=2712x1220 UI_SNAPSHOT_SCALE=1.5 PRIMITIVE_TOUCH_UI=1 \
///   UI_SNAPSHOT_DIR=target/globe/step5 cargo test ... globe_snapshot ...
/// ```
///
/// `GLOBE_SNAPSHOT_PARTS=orbit,form,map` draws only some of them; the map
/// generates a few hundred chunks of a globe and is the slow one.
#[test]
#[ignore = "a tool: writes PNGs of the globe's orbit, form and map"]
fn globe_snapshot() {
    use crate::ui::orbit::{Orbit, View, COLUMNS, ROWS};
    use primitive_shared::worldgen::{Edition, PlanetSize, Preset, WorldGen, Zone};
    wear_the_skin();
    let out = std::env::var("UI_SNAPSHOT_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let parts = std::env::var("GLOBE_SNAPSHOT_PARTS").unwrap_or_else(|_| "orbit,form,map".to_string());
    let font = FontAtlas::for_size(32, 1_000);
    let (saves, worlds) = a_few_worlds();
    let mut settings = crate::settings::ClientSettings::default();
    let touch = if crate::ui::widgets::touch_layout() { "_touch" } else { "" };
    let tag = format!("{}x{}{touch}", width(), height());
    let seed = 1u32;
    let size = PlanetSize::Small;
    let lang_tag = |language: Language| if language == Language::Russian { "_ru" } else { "" };
    let mut menu = crate::ui::menu::Menu::new(crate::ui::menu::ServerList::default());
    let paint_menu = |menu: &mut crate::ui::menu::Menu, settings: &crate::settings::ClientSettings, path: String| {
        let context = crate::ui::menu::MenuContext {
            version: "1.5.0",
            font,
            settings,
            worlds: &worlds,
            background: backdrop(),
            layout: snapshot_layout(),
        };
        let mut vertices = Vec::new();
        menu.build_into(&context, &mut vertices);
        write(&path, &vertices, font);
        println!("[globe] {path}");
    };
    if parts.contains("orbit") {
        // What the orbit draws for each: a cylinder is read in the first
        // edition whatever its own (`Orbit::new`), a globe as a globe.
        for (name, edition) in [("cylinder", Edition::Waves), ("globe", Edition::Globe)] {
            let map = WorldGen::planet_only(seed, Preset::Normal, Zone::Temperate, size)
                .in_edition(edition)
                .planet_overview(COLUMNS, ROWS)
                .expect("a planet");
            for (look, view) in [("tropics", View { longitude: 20.0, latitude: 15.0, zoom: 1.0 }), ("north", View { longitude: 20.0, latitude: 60.0, zoom: 1.0 })] {
                let mut orbit = Orbit::from_map(0, seed, size, &map);
                orbit.view = view;
                orbit.hold_still();
                menu.orbit = Some(orbit);
                menu.screen = crate::ui::menu::Screen::Orbit;
                settings.language = Language::English;
                paint_menu(&mut menu, &settings, format!("{out}/orbit_{name}_{look}_seed{seed}_{tag}.png"));
            }
        }
    }
    if parts.contains("form") {
        for (name, edition) in [("catchments", Edition::Catchments), ("globe", Edition::Globe)] {
            for language in [Language::English, Language::Russian] {
                settings.language = language;
                menu.apply(crate::ui::menu::Action::NewWorld);
                menu.new_world_edition = edition;
                // From the Earth's size to the smallest, which explains
                // the size row.
                for _ in 0..3 {
                    menu.apply(crate::ui::menu::Action::StepScale(1));
                }
                paint_menu(&mut menu, &settings, format!("{out}/form_{name}_{tag}{}.png", lang_tag(language)));
                menu.apply(crate::ui::menu::Action::Cancel);
            }
        }
    }
    if parts.contains("map") {
        use crate::logic::map::survey;
        use crate::ui::journal::{Journal, Tab};
        use primitive_shared::packed::PackedChunk;
        use primitive_shared::types::ChunkPos;
        use primitive_shared::wrap::Row;
        let layers = FaceLayers::empty_for_test();
        let pack = a_playing_pack();
        let aspect = width() as f32 / height() as f32;
        let generator = WorldGen::planet_only(seed, Preset::Normal, Zone::Temperate, size).in_edition(Edition::Globe);
        let wrap = generator.wrap();
        // A coast, found off the globe's own overview (the land nearest
        // fifty degrees north that has sea beside it), and the west end of
        // the range of home's row: half a ring from home, where every row
        // closes round its own ring and the picture is in the player's
        // frame across the line.
        let overview = generator.planet_overview(COLUMNS, ROWS).expect("a planet");
        let coast = (0..COLUMNS * ROWS)
            .filter(|&i| {
                let (c, r) = (i % COLUMNS, i / COLUMNS);
                let cell = overview.at(c, r);
                cell.land && cell.biome != primitive_shared::worldgen::Biome::IceSheet && !overview.at((c + 1) % COLUMNS, r).land
            })
            .map(|i| overview.at(i % COLUMNS, i / COLUMNS))
            .min_by(|a, b| (a.latitude - 50.0).abs().total_cmp(&(b.latitude - 50.0).abs()))
            .expect("a coast");
        let coast = generator.world_column_at(f64::from(coast.latitude), f64::from(coast.longitude)).expect("a planet");
        for (place, (x, z)) in [("coast", coast), ("range_edge", (wrap.west(Row(0)) + 8, 0))] {
            let mut journal = Journal::new();
            journal.explored.set_wrap(wrap);
            let (cx0, cz0, started) = (x.div_euclid(16), z.div_euclid(16), std::time::Instant::now());
            for cx in cx0 - 12..cx0 + 12 {
                for cz in cz0 - 8..cz0 + 8 {
                    let pos = ChunkPos::new(cx, cz);
                    journal.explored.insert(pos, survey(&PackedChunk::pack(&generator.generate_chunk(pos))));
                }
            }
            println!("[globe] {place} at {x},{z}: {} chunks in {:?}", 24 * 16, started.elapsed());
            journal.explored.pretend_walked(Vec::new());
            for i in 0..80 {
                let t = i as f32 * 0.08;
                journal.explored.walked_to(x - 60 + (t * 20.0) as i32, z + (20.0 * (t * 1.3).sin()) as i32);
            }
            journal.set_carries_map(true);
            journal.toggle(Tab::Map);
            let player = crate::ui::map_screen::PlayerMark { x: x as f32 + 0.5, z: z as f32 + 0.5, yaw: 0.6, known: true };
            sketched(&mut journal, player, aspect);
            for language in [Language::English, Language::Russian] {
                let mut vertices = Vec::new();
                journal.build_into(font, &layers, &pack, player, aspect, language, &mut vertices);
                let path = format!("{out}/map_globe_{place}_{tag}{}.png", lang_tag(language));
                write(&path, &vertices, font);
                println!("[globe] {path}");
            }
        }
    }
    let _ = std::fs::remove_dir_all(saves);
}
/// **The player's own buttons, in pictures**: the arrangement screen with
/// the list a new button's binding is chosen from, the screen with two of
/// them added (the last one chosen, so REMOVE is up and it is drawn
/// pressed), and the glass in play with the two among the shipped ones.
/// In English and Russian, each added the way a tap on the list adds it.
///
/// ```text
/// UI_SNAPSHOT_SIZE=2400x1080 UI_SNAPSHOT_SCALE=1.5 PRIMITIVE_TOUCH_UI=1 \
///   UI_SNAPSHOT_DIR=shots cargo test -p primitive_client --lib \
///   players_own_buttons_snapshot -- --ignored
/// ```
#[test]
#[ignore = "a tool: writes PNGs of the player's own buttons for a person to look at"]
fn players_own_buttons_snapshot() {
    use crate::platform::touch::Touch;
    use crate::ui::keybinds::Action as Bind;
    use crate::ui::menu::{Action, Menu, MenuContext, Screen, ServerList};
    use crate::ui::widgets::Painter;
    wear_the_skin();
    let out = std::env::var("UI_SNAPSHOT_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let font = FontAtlas::for_size(32, 1_000);
    let (_saves, worlds) = a_few_worlds();
    let mut settings = crate::settings::ClientSettings { ui_scale: ui_scale(), ..Default::default() };
    for (language, lang) in [(Language::English, "en"), (Language::Russian, "ru")] {
        settings.language = language;
        let mut menu = Menu::new(ServerList::default());
        menu.set_screen_size(width(), height());
        menu.begin_arranging(crate::settings::TouchLayout::default());
        menu.screen = Screen::TouchControls;
        let shot = |menu: &mut Menu, name: &str| {
            let context = MenuContext { version: "1.5.2", font, settings: &settings, worlds: &worlds, background: backdrop(), layout: snapshot_layout() };
            let mut vertices = Vec::new();
            menu.build_into(&context, &mut vertices);
            write(&format!("{out}/{name}_{lang}.png"), &vertices, font);
        };
        shot(&mut menu, "own_1_editor_before");
        menu.apply(Action::OpenTouchKeyPicker);
        shot(&mut menu, "own_2_picker");
        menu.apply(Action::AddTouchButton(Bind::Eat));
        menu.apply(Action::OpenTouchKeyPicker);
        menu.apply(Action::AddTouchButton(Bind::Rein));
        shot(&mut menu, "own_3_editor_two_added");

        let mut touch = Touch::default();
        touch.resize(crate::platform::Size::new(width(), height()), menu.arrangement(), ui_scale());
        touch.set_holding(Default::default());
        let mut painter = Painter::new(font);
        crate::ui::hud::touch_controls(&mut painter, touch.layout(), |slot| touch.is_held(slot), None, language);
        write(&format!("{out}/own_4_glass_{lang}.png"), &painter.into_vertices(), font);
    }
}

/// **A phone player's four asks, in pictures**: the HUD -- belt, gauges and
/// the glass -- at INTERFACE SIZE 1.5, 1.0 and 0.5 (the bottom of it shrinks
/// a phone now, `widgets::phone_share`), with the centre dot on in the last;
/// the arrangement screen with JUMP made two steps bigger and chosen (so
/// SMALLER and BIGGER are up), the gauges' panel dragged down beside the
/// stick, and the buttons at 60% transparency; the glass in play from that
/// arrangement; and the GRAPHICS and CONTROLS pages with their new rows.
///
/// ```text
/// UI_SNAPSHOT_SIZE=2712x1220 UI_SNAPSHOT_DENSITY=3.0 PRIMITIVE_TOUCH_UI=1 \
///   UI_SNAPSHOT_TAG=after UI_SNAPSHOT_DIR=shots cargo test -p primitive_client --lib \
///   phone_ui_snapshot -- --ignored
/// ```
#[test]
#[ignore = "a tool: writes PNGs of the phone's HUD sizes, the centre dot and the arranged glass"]
fn phone_ui_snapshot() {
    use crate::platform::touch::Touch;
    use crate::ui::hud::{Attention, BodyGauges};
    use crate::ui::menu::{Action, Menu, MenuContext, Screen, ServerList, SettingsTab};
    use crate::ui::widgets::{anchor, scale_about, Painter};
    wear_the_skin();
    let out = std::env::var("UI_SNAPSHOT_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("UI_SNAPSHOT_TAG").unwrap_or_else(|_| "now".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let font = FontAtlas::for_size(32, 1_000);
    let size = crate::platform::Size::new(width(), height());
    let aspect = width() as f32 / height() as f32;
    let touch_ui = crate::ui::widgets::touch_layout();
    let pack = a_playing_pack();
    let body = BodyGauges { hydration: 0.4, fatigue: 0.6, ..BodyGauges::default() };

    // The HUD at three sizes, the glass over it, the dot on at the bottom.
    let hud = |scale: f32, arrangement: crate::settings::TouchLayout, opacity: f32, dot: bool| {
        crate::ui::hud::publish_arrangement(arrangement);
        let mut v = belt_stand_in(font, 2);
        let gauges = crate::ui::hud::build_into(
            font, 0.7, false, 1.0, 0.45, body, &pack, 18.0, Language::English, None, &mut Attention::default(), std::time::Instant::now(), aspect, &mut v,
        );
        let belt = crate::ui::hud::belt_growth(aspect, scale, touch_ui);
        scale_about(&mut v[..gauges.range.start], anchor::BOTTOM(aspect), belt);
        scale_about(&mut v[gauges.range.clone()], gauges.anchor, gauges.growth(scale));
        let mut touch = Touch::default();
        touch.resize(size, arrangement, scale);
        touch.set_holding(Default::default());
        let mut painter = Painter::onto(font, v);
        if touch_ui {
            crate::ui::hud::touch_controls_faded(&mut painter, touch.layout(), |_| false, None, Language::English, opacity);
        }
        if dot {
            let layout = crate::ui::widgets::Layout::for_screen(aspect, scale);
            crate::ui::hud::centre_dot(&mut painter, layout.physical());
        }
        let mut caption = Painter::new(font);
        caption.text(&format!("{tag}: INTERFACE SIZE {scale:.2}"), -aspect + 0.6, 0.97, 1.6, [1.0, 0.9, 0.3, 1.0]);
        let mut v = painter.into_vertices();
        v.extend(caption.into_vertices());
        v
    };
    let shipped = crate::settings::TouchLayout::default();
    for scale in [1.5, 1.0, 0.5] {
        write(&format!("{out}/phone_hud_{tag}_{:03}.png", (scale * 100.0) as u32), &hud(scale, shipped, 1.0, scale < 0.75), font);
    }

    // The arrangement screen: JUMP two steps bigger, chosen; the panel
    // dragged down beside the stick; the glass at 60% transparency.
    let (_saves, worlds) = a_few_worlds();
    let scale = ui_scale();
    let settings = crate::settings::ClientSettings { ui_scale: scale, button_opacity: 0.4, centre_dot: true, ..Default::default() };
    let mut menu = Menu::new(ServerList::default());
    menu.set_screen_size(width(), height());
    menu.begin_arranging(shipped);
    menu.screen = Screen::TouchControls;
    fn context<'a>(font: FontAtlas, settings: &'a crate::settings::ClientSettings, worlds: &'a crate::logic::worlds::Worlds) -> MenuContext<'a> {
        MenuContext { version: "1.5.2", font, settings, worlds, background: backdrop(), layout: snapshot_layout() }
    }
    {
        let mut v = Vec::new();
        menu.build_into(&context(font, &settings, &worlds), &mut v);
    }
    let on_glass = |px: (f32, f32)| crate::ui::widgets::cursor_to_ui((px.0 as f64, px.1 as f64), (width(), height()), 1.0);
    let laid = crate::platform::touch::Layout::for_arranging(size, shipped, scale);
    let jump = (0..crate::settings::TouchLayout::BUTTONS)
        .find(|&s| shipped.buttons[s].emits == crate::settings::Emits::Key(crate::platform::Key::Space))
        .expect("JUMP");
    let at = laid.buttons[jump].centre;
    menu.arranging_touch(1, crate::platform::TouchPhase::Started, on_glass(at), scale);
    menu.arranging_touch(1, crate::platform::TouchPhase::Ended, on_glass(at), scale);
    menu.apply(Action::TouchButtonBigger);
    menu.apply(Action::TouchButtonBigger);
    // The panel: from its corner to the left-hand side, over the stick.
    let panel_from = crate::ui::hud::gauges_block_on_glass_in(aspect, scale, &menu.arrangement()).expect("a panel");
    let panel_px = crate::ui::widgets::ui_to_cursor((panel_from.centre_x(), panel_from.centre_y()), (width(), height()), 1.0);
    let to = (width() as f32 * 0.42, height() as f32 * 0.62);
    menu.arranging_touch(2, crate::platform::TouchPhase::Started, on_glass(panel_px), scale);
    // A little a frame, as a finger carries it: the panel slides until it
    // meets a control and stays clear of it (`Menu::drag_control`).
    for step in 1..=40 {
        let t = step as f32 / 40.0;
        let at = (panel_px.0 + (to.0 - panel_px.0) * t, panel_px.1 + (to.1 - panel_px.1) * t);
        menu.arranging_touch(2, crate::platform::TouchPhase::Moved, on_glass(at), scale);
        // ...drawn every frame, as the game draws it, so the band the
        // block keeps off is the band as it stands.
        let mut v = Vec::new();
        menu.build_into(&context(font, &settings, &worlds), &mut v);
    }
    menu.arranging_touch(2, crate::platform::TouchPhase::Ended, on_glass(to), scale);
    // ...and JUMP chosen again, so the picture shows the size row.
    let at = crate::platform::touch::Layout::for_arranging(size, menu.arrangement(), scale).buttons[jump].centre;
    menu.arranging_touch(3, crate::platform::TouchPhase::Started, on_glass(at), scale);
    menu.arranging_touch(3, crate::platform::TouchPhase::Ended, on_glass(at), scale);
    for (language, lang) in [(Language::English, "en"), (Language::Russian, "ru")] {
        let settings = crate::settings::ClientSettings { language, ..settings.clone() };
        let mut v = Vec::new();
        menu.build_into(&context(font, &settings, &worlds), &mut v);
        write(&format!("{out}/phone_editor_{tag}_{lang}.png"), &v, font);
    }
    // The glass in play from that arrangement, the dot on.
    write(&format!("{out}/phone_glass_{tag}.png"), &hud(scale, menu.arrangement(), settings.button_opacity, true), font);
    crate::ui::hud::publish_arrangement(shipped);

    // The two pages with the new rows.
    for (language, lang) in [(Language::English, "en"), (Language::Russian, "ru")] {
        let settings = crate::settings::ClientSettings { language, ..settings.clone() };
        for (tab, name) in [(SettingsTab::Graphics, "graphics"), (SettingsTab::Controls, "controls")] {
            let mut menu = Menu::new(ServerList::default());
            menu.set_screen_size(width(), height());
            menu.screen = Screen::Settings;
            menu.show_settings_tab(tab);
            let mut v = Vec::new();
            menu.build_into(&context(font, &settings, &worlds), &mut v);
            write(&format!("{out}/phone_settings_{name}_{tag}_{lang}.png"), &v, font);
        }
    }
    println!("wrote the phone's pictures to {out}");
}
/// The hide on its frame, mid-work: the back scraped clean, a flank cut
/// thin, a hole in the belly, the rest furred, a cell under the knife --
/// every state a cell can be drawn in, in one picture. In English and in
/// Russian, at whatever `UI_SNAPSHOT_SIZE` says, and the pelt's smaller
/// screen beside them.
///
/// ```text
/// UI_SNAPSHOT_SIZE=2712x1220 UI_SNAPSHOT_SCALE=1.5 PRIMITIVE_TOUCH_UI=1 \
///   UI_SNAPSHOT_DIR=shots cargo test -p primitive_client --lib \
///   scrape_snapshot -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a tool: writes PNGs of the hide's screen for a person to look at"]
fn scrape_snapshot() {
    use crate::ui::scrape_screen::ScrapeScreen;
    use primitive_shared::types::{BLOCK_HIDE, BLOCK_PELT};
    wear_the_skin();
    let out = std::env::var("UI_SNAPSHOT_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let font = FontAtlas::for_size(32, 1_000);
    let tag = std::env::var("UI_SNAPSHOT_TAG").unwrap_or_else(|_| format!("{}x{}", width(), height()));
    // Taps, each a stroke one cell long: the knife laid on and lifted.
    let tap = |screen: &mut ScrapeScreen, x: u8, y: u8| {
        let rect = screen.panel().cell(x, y);
        screen.set_cursor(Some((rect.centre_x(), rect.centre_y())));
        let _ = screen.press();
        screen.release();
    };
    let mut hide = ScrapeScreen::opened_ago(0x5EED, BLOCK_HIDE, 0.0, 41_000);
    for x in 1..7 {
        for _ in 0..4 {
            tap(&mut hide, x, 2);
        }
        tap(&mut hide, x, 3);
    }
    // A flank one pass past clean, and a belly cell torn through.
    for _ in 0..4 {
        tap(&mut hide, 3, 1);
    }
    for _ in 0..3 {
        tap(&mut hide, 0, 0);
    }
    // ...and the knife on a cell, held there.
    let rect = hide.panel().cell(5, 4);
    hide.set_cursor(Some((rect.centre_x(), rect.centre_y())));
    let _ = hide.press();
    let layout = snapshot_layout();
    let grow = layout.no_more_than(crate::ui::widgets::screen_growth(layout), hide.extent());
    for (language, name) in [(Language::English, "en"), (Language::Russian, "ru")] {
        let mut v = Vec::new();
        hide.build_into(font, language, &mut v);
        write_grown(&format!("{out}/scrape_{tag}_{name}.png"), &v, font, grow);
    }
    // The pelt: smaller, judged, the one button left.
    let mut pelt = ScrapeScreen::opened_ago(7, BLOCK_PELT, 0.0, 9_000);
    for x in 1..5 {
        tap(&mut pelt, x, 1);
        tap(&mut pelt, x, 2);
    }
    pelt.judged(primitive_shared::scraping::Ending::Scraped {
        quality: primitive_shared::quality::Quality::from_fraction(0.75),
        leather: 2,
    });
    let grow = layout.no_more_than(crate::ui::widgets::screen_growth(layout), pelt.extent());
    let mut v = Vec::new();
    pelt.build_into(font, Language::English, &mut v);
    write_grown(&format!("{out}/scrape_{tag}_pelt_judged.png"), &v, font, grow);
    println!("wrote the hide's screens to {out}");
}
