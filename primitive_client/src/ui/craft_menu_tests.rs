use super::*;
use crate::engine::texture::{FaceLayers, FontAtlas};
use crate::ui::inventory_screen::{self as pack, Button, Intent, InventoryScreen, Nav, Tab, CRAFT_MANY};
use crate::ui::split_bar::Choice;
use crate::ui::widgets::{Furniture, Layout};
use primitive_shared::crafting::Heat;
use primitive_shared::types::*;

fn recipe_named(name: &str) -> usize {
    RECIPES.iter().position(|r| r.name == name).unwrap_or_else(|| panic!("no recipe called {name}"))
}

/// A pack that makes a good many things and knows more: the stone age's
/// first day and a half, enough that every section has something in it and
/// the grid scrolls.
fn a_busy_pack() -> Inventory {
    let mut inventory = Inventory::new();
    for (block, count) in [
        (BLOCK_STONE_AXE, 1),
        (BLOCK_LOG, 8),
        (BLOCK_PLANKS, 32),
        (BLOCK_STICK, 32),
        (BLOCK_FLINT, 16),
        (BLOCK_COBBLESTONE, 16),
        (BLOCK_FIBER, 16),
        (BLOCK_CLAY, 8),
        (BLOCK_PEBBLE, 16),
    ] {
        inventory.add(block, count);
    }
    inventory
}

/// Every shape the pack is drawn in that a hit-test could disagree with
/// its drawing in: three interface sizes on a wide desktop, a square and a
/// 4:3 window, and the two phones at three sizes each, on glass.
fn shapes() -> Vec<(String, Layout, bool)> {
    let mut out = Vec::new();
    for (aspect, size) in [(16.0 / 9.0, 0.8), (16.0 / 9.0, 1.0), (16.0 / 9.0, 1.6), (4.0 / 3.0, 1.0), (1.0, 1.0)] {
        out.push((format!("desktop {aspect:.2} at {size}"), Layout::for_screen(aspect, size), false));
    }
    for (width, height, density) in [(2712u32, 1220u32, 3.0f32), (1600, 720, 2.0)] {
        let unit = widgets::unit_dp_of(density, height).expect("a density");
        for size in [1.0, widgets::PHONE_DEFAULT_SIZE, 2.0] {
            out.push((format!("phone {width}x{height} at {size}"), Layout::for_phone(width as f32 / height as f32, size, unit), true));
        }
    }
    out
}

/// Runs `body` laid out as `layout`, on glass or under a mouse, and puts
/// the thread back afterwards.
fn on<T>(layout: Layout, touch: bool, body: impl FnOnce(f32) -> T) -> T {
    widgets::with_touch(touch, || {
        pack::lay_out_for(layout);
        let answer = body(pack::grow_by(layout));
        pack::lay_out_for(Layout::desktop());
        answer
    })
}

/// Where a click lands that the frame loop drew at the middle of `rect`.
fn pressed(rect: Rect, layout: Layout, growth: f32) -> (f32, f32) {
    layout.hit((rect.centre_x() * growth, rect.centre_y() * growth), growth)
}

fn making(inventory: &Inventory) -> InventoryScreen {
    let mut screen = InventoryScreen::new();
    screen.open_at(None);
    screen.set_tab(Tab::Make);
    screen.set_known(Discovered::from_kinds(inventory.slots().iter().flatten().map(|s| s.block)));
    screen
}

/// What the page draws, as furniture: the cells and the buttons.
fn furniture(screen: &InventoryScreen, inventory: &Inventory) -> Vec<widgets::Placed> {
    let (_, placed) = widgets::while_recording_furniture(|| screen.build(FontAtlas::for_test(), &FaceLayers::empty_for_test(), inventory, 1.0, Language::Russian));
    placed
}

// ---- the sections ----

#[test]
fn every_recipe_the_page_can_show_is_in_exactly_one_section_and_in_all() {
    let mut counts = std::collections::HashMap::new();
    for recipe in RECIPES.iter().filter(|r| !r.station.is_hearth() && !is_retired(r)) {
        let holding: Vec<_> = SECTIONS.iter().filter(|s| **s != Section::All && s.holds(recipe)).collect();
        assert_eq!(holding.len(), 1, "{} is in {holding:?}", recipe.name);
        assert!(Section::All.holds(recipe), "{} is not in ALL", recipe.name);
        *counts.entry(section_of(recipe)).or_insert(0) += 1;
    }
    // Every section the owner named has something in it: a tab with
    // nothing behind it for every player is a tab nobody should be shown.
    for section in SECTIONS.iter().filter(|s| **s != Section::All) {
        assert!(counts.get(section).copied().unwrap_or(0) > 0, "nothing at all is in {section:?}");
    }
}

#[test]
fn the_sections_hold_what_a_player_looks_for_in_them() {
    for (name, section) in [
        ("stone axe", Section::Tools),
        ("fishing rod", Section::Tools),
        ("flint spear", Section::Weapons),
        ("bow", Section::Weapons),
        ("campfire", Section::Fire),
        ("torch", Section::Fire),
        ("kiln", Section::Fire),
        ("door", Section::Building),
        ("chest", Section::Building),
        ("workbench", Section::Building),
        ("dough", Section::Food),
        ("clay jug", Section::Food),
        ("hide tunic", Section::Clothing),
        ("bandage", Section::Healing),
        ("planks", Section::Materials),
        ("cord", Section::Materials),
        ("sticks", Section::Materials),
    ] {
        assert_eq!(section_of(&RECIPES[recipe_named(name)]), section, "{name} is filed under the wrong section");
    }
}

#[test]
fn the_tabs_step_round_both_ends() {
    assert_eq!(Section::All.step(-1), Section::Materials);
    assert_eq!(Section::Materials.step(1), Section::All);
    assert_eq!(Section::Tools.step(1), Section::Weapons);
}

// ---- what the grid shows ----

#[test]
fn what_the_pack_can_make_comes_first_and_what_is_only_known_after_it() {
    // Leather held once, and a single piece in the pack: the hide tunic is
    // known and short; the cord the fibre makes is makeable.
    let mut inventory = Inventory::new();
    inventory.add(BLOCK_FIBER, 8);
    inventory.add(BLOCK_LEATHER, 1);
    let known = Discovered::from_kinds([BLOCK_FIBER, BLOCK_LEATHER]);
    let list = shown(&inventory, &known, Section::All);
    let tunic = recipe_named("hide tunic");
    let first_short = list.iter().position(|&i| !has_ingredients(&inventory, &RECIPES[i])).expect("something known and short");
    assert!(list[..first_short].iter().all(|&i| has_ingredients(&inventory, &RECIPES[i])), "a recipe the pack can make came after one it cannot");
    assert!(list[first_short..].iter().all(|&i| !has_ingredients(&inventory, &RECIPES[i])), "the two groups are interleaved");
    assert!(list[first_short..].contains(&tunic), "a known tunic short of leather is not on the grid: {list:?}");
    // ...and nothing the player has never had the makings of.
    assert!(!list.contains(&recipe_named("stone axe")), "a stone axe was shown to a player who has held no flint");
    // ...and the clothing tab has the tunic and not the cord.
    let clothes = shown(&inventory, &known, Section::Clothing);
    assert!(clothes.contains(&tunic) && clothes.iter().all(|&i| section_of(&RECIPES[i]) == Section::Clothing));
}

#[test]
fn a_hearths_row_a_retired_row_and_a_hone_with_nothing_to_hone_are_never_shown() {
    let inventory = a_busy_pack();
    let everything = Discovered::from_kinds((0..1024).filter(|&k| primitive_shared::types::is_known_block(k)));
    for index in shown(&inventory, &everything, Section::All) {
        let recipe = &RECIPES[index];
        assert!(!recipe.station.is_hearth(), "{} is loaded into a fire, not made from the pack", recipe.name);
        assert!(!is_retired(recipe), "{} is retired", recipe.name);
        assert!(!is_rework(recipe) || has_ingredients(&inventory, recipe), "a hone the pack cannot run was shown");
    }
}

// ---- hit-testing: every control answers where it is drawn ----

#[test]
fn every_section_tab_is_pressed_where_it_is_drawn_at_every_size_on_a_desktop_and_on_glass() {
    let inventory = a_busy_pack();
    for (name, layout, touch) in shapes() {
        on(layout, touch, |growth| {
            let band = pack::make_band();
            for (index, &section) in SECTIONS.iter().enumerate() {
                let mut screen = making(&inventory);
                screen.set_section(section.step(1));
                screen.set_cursor(Some(pressed(section_rect(index, band), layout, growth)));
                assert_eq!(screen.click(&inventory, Button::Left, false), None);
                assert_eq!(screen.section(), section, "{name}: the {section:?} tab does not answer where it is drawn");
            }
            // ...and no two tabs share a point, nor a tab and a cell.
            for a in 0..SECTIONS.len() {
                for b in a + 1..SECTIONS.len() {
                    assert!(!widgets::crossing(section_rect(a, band), section_rect(b, band), 0.0), "{name}: tabs {a} and {b} overlap");
                }
                assert!(!widgets::crossing(section_rect(a, band), grid_rect(band), 0.0), "{name}: tab {a} is over the grid");
            }
        });
    }
}

#[test]
fn every_cell_drawn_chooses_the_recipe_drawn_in_it_at_every_size_on_a_desktop_and_on_glass() {
    let inventory = a_busy_pack();
    for (name, layout, touch) in shapes() {
        on(layout, touch, |growth| {
            let mut screen = making(&inventory);
            // Scrolled one row down, so a hit-test that forgot the scroll
            // answers with the row above.
            screen.scroll_recipes(1, &inventory);
            let list = screen.shown(&inventory);
            let cells: Vec<Rect> = furniture(&screen, &inventory).into_iter().filter(|p| p.what == Furniture::Cell).map(|p| p.rect).collect();
            let band = pack::make_band();
            let expected = on_screen(list.len(), screen.recipe_scroll(), band);
            assert_eq!(cells.len(), expected.len(), "{name}: {} cells drawn for {} places on screen", cells.len(), expected.len());
            for (cell, place) in cells.iter().zip(expected) {
                screen.set_cursor(Some(pressed(*cell, layout, growth)));
                assert_eq!(screen.click(&inventory, Button::Left, false), None, "{name}: a cell asked the server for something");
                assert_eq!(screen.card_recipe(&inventory), Some(list[place]), "{name}: the cell of place {place} chose something else");
                // ...and the drawn cell is the hit-tested one, exactly.
                assert_eq!(*cell, screen.cell_rect(place, &inventory), "{name}: place {place} is drawn somewhere it is not hit");
            }
        });
    }
}

#[test]
fn make_and_make_all_are_pressed_where_they_are_drawn_and_make_the_recipe_on_the_card() {
    let inventory = a_busy_pack();
    for (name, layout, touch) in shapes() {
        on(layout, touch, |growth| {
            let mut screen = making(&inventory);
            let buttons: Vec<Rect> = furniture(&screen, &inventory).into_iter().filter(|p| p.what == Furniture::Button).map(|p| p.rect).collect();
            for (choice, times) in [(Choice::One, 1), (Choice::All, CRAFT_MANY)] {
                let rect = pack::make_button_rect(choice);
                assert!(buttons.contains(&rect), "{name}: {choice:?} is not drawn where it is pressed");
                let card = screen.card_recipe(&inventory).expect("a busy pack has something on the card");
                screen.set_cursor(Some(pressed(rect, layout, growth)));
                assert_eq!(screen.click(&inventory, Button::Left, false), Some(Intent::Craft { index: card, times }), "{name}: {choice:?}");
            }
            // The card and the grid share nothing, and both are on the panel.
            let band = pack::make_band();
            assert!(!widgets::crossing(card_rect(band), grid_rect(band), 0.0), "{name}: the card is over the grid");
            assert!(!widgets::crossing(card_rect(band), foot_rect(band), 0.0), "{name}: the card is over RECIPES and MAP");
            for page in pack::JOURNAL_PAGES {
                let rect = pack::journal_button_rect(page, true).expect("a page");
                assert!(widgets::holds(foot_rect(band), rect, 1e-4), "{name}: {page:?} stands outside the strip under the grid");
            }
        });
    }
}

#[test]
fn make_is_dead_for_a_recipe_the_pack_cannot_make() {
    let mut inventory = Inventory::new();
    inventory.add(BLOCK_LEATHER, 1);
    inventory.add(BLOCK_FIBER, 1);
    let mut screen = making(&inventory);
    screen.set_section(Section::Clothing);
    let list = screen.shown(&inventory);
    let tunic = recipe_named("hide tunic");
    let place = list.iter().position(|&i| i == tunic).expect("the tunic is known");
    let cell = screen.cell_rect(place, &inventory);
    screen.set_cursor(Some((cell.centre_x(), cell.centre_y())));
    screen.click(&inventory, Button::Left, false);
    let make = pack::make_button_rect(Choice::One);
    screen.set_cursor(Some((make.centre_x(), make.centre_y())));
    assert_eq!(screen.click(&inventory, Button::Left, false), None, "MAKE asked for a tunic out of one piece of leather");
}

// ---- the card ----

#[test]
fn what_is_short_is_written_in_red_and_what_is_there_in_green() {
    let mut inventory = Inventory::new();
    inventory.add(BLOCK_LEATHER, 5);
    inventory.add(BLOCK_FIBER, 1);
    let lines = card_lines(&inventory, &RECIPES[recipe_named("hide tunic")], Heat::NONE, Language::English, false);
    let leather = lines.iter().find(|l| l.block == Some(BLOCK_LEATHER)).expect("a leather line");
    let fibre = lines.iter().find(|l| l.block == Some(BLOCK_FIBER)).expect("a fibre line");
    assert!(leather.enough && leather.words.ends_with("5/5"), "{leather:?}");
    assert!(!fibre.enough && fibre.words.ends_with("1/2"), "{fibre:?}");
    // ...and a station out of reach is a red line of its own.
    let mut boards = Inventory::new();
    boards.add(BLOCK_FRAME, 1);
    boards.add(BLOCK_PLANKS, 4);
    let door = card_lines(&boards, &RECIPES[recipe_named("door")], Heat::NONE, Language::English, false);
    assert!(door.iter().any(|l| l.block.is_none() && !l.enough), "no line says the door wants a bench: {door:?}");
    // ...and a knapping's odds.
    let knife = card_lines(&Inventory::new(), &RECIPES[recipe_named("knife head")], Heat::NONE, Language::English, true);
    assert!(knife.iter().any(|l| l.block.is_none() && l.words == "50%"), "{knife:?}");
}

// ---- scrolling and keys ----

#[test]
fn a_grid_wheeled_past_its_end_comes_back_on_the_first_notch_up() {
    // `scroll_recipes`' measurement, kept for the grid: a list wheeled
    // forty notches past its end came back only after as many notches up.
    let inventory = a_busy_pack();
    let mut screen = making(&inventory);
    let band = pack::make_band();
    let last = last_scroll(screen.shown(&inventory).len(), band);
    assert!(last >= 1, "the busy pack's grid does not scroll");
    for _ in 0..40 {
        screen.wheel_recipes(-1.0, &inventory);
    }
    assert_eq!(screen.recipe_scroll(), last);
    screen.wheel_recipes(1.0, &inventory);
    assert_eq!(screen.recipe_scroll(), last - 1, "the first notch up did not move the grid");
    // ...and a touchpad's twelfth of a line twelve times is one row.
    let mut screen = making(&inventory);
    for _ in 0..12 {
        screen.wheel_recipes(-1.0 / 12.0, &inventory);
    }
    // ...and a hair more, for the twelfths that add to a shade under one.
    screen.wheel_recipes(-1e-4, &inventory);
    assert_eq!(screen.recipe_scroll(), 1, "a line's worth of touchpad moved the grid {} rows", screen.recipe_scroll());
}

#[test]
fn a_section_tab_turns_the_grid_back_to_its_top() {
    let inventory = a_busy_pack();
    let mut screen = making(&inventory);
    screen.scroll_recipes(1, &inventory);
    assert_eq!(screen.recipe_scroll(), 1);
    let tab = pack::section_rect(1);
    screen.set_cursor(Some((tab.centre_x(), tab.centre_y())));
    screen.click(&inventory, Button::Left, false);
    assert_eq!((screen.section(), screen.recipe_scroll()), (Section::Tools, 0));
}

#[test]
fn the_arrows_walk_the_grid_the_page_keys_turn_the_section_and_enter_makes_the_card() {
    let inventory = a_busy_pack();
    let mut screen = making(&inventory);
    let list = screen.shown(&inventory);
    let columns = columns(pack::make_band());
    assert_eq!(screen.card_recipe(&inventory), Some(list[0]));
    assert_eq!(screen.navigate(Nav::Right, &inventory), None);
    assert_eq!(screen.card_recipe(&inventory), Some(list[1]));
    screen.navigate(Nav::Down, &inventory);
    assert_eq!(screen.card_recipe(&inventory), Some(list[1 + columns]));
    screen.navigate(Nav::Left, &inventory);
    screen.navigate(Nav::Up, &inventory);
    assert_eq!(screen.card_recipe(&inventory), Some(list[0]));
    // Down past the window scrolls it, by as little as shows the cell.
    let rows = rows(pack::make_band());
    for _ in 0..rows {
        screen.navigate(Nav::Down, &inventory);
    }
    assert_eq!(screen.recipe_scroll(), 1, "the grid did not follow the chosen cell off its foot");
    // Enter makes what the card shows, when it can be made, and is dead
    // when it cannot -- MAKE's own rule.
    screen.navigate(Nav::Up, &inventory);
    let card = screen.card_recipe(&inventory).unwrap();
    let ready = primitive_shared::crafting::feasibility(&inventory, &RECIPES[card], Heat::NONE).is_ready();
    assert_eq!(screen.navigate(Nav::Make, &inventory), ready.then_some(Intent::Craft { index: card, times: 1 }));
    screen.navigate(Nav::Left, &inventory);
    screen.navigate(Nav::Up, &inventory);
    screen.navigate(Nav::Up, &inventory);
    screen.navigate(Nav::Up, &inventory);
    assert_eq!(screen.card_recipe(&inventory), Some(list[0]), "the arrows did not walk back to the first cell");
    assert_eq!(screen.navigate(Nav::Make, &inventory), Some(Intent::Craft { index: list[0], times: 1 }));
    screen.navigate(Nav::NextSection, &inventory);
    assert_eq!(screen.section(), Section::Tools);
    screen.navigate(Nav::PrevSection, &inventory);
    screen.navigate(Nav::PrevSection, &inventory);
    assert_eq!(screen.section(), Section::Materials);
}

/// **Pebbles of any rock are pebbles on the card**, for every row that takes
/// them. A friend of the owner's with a pack of limestone pebbles read the
/// stone axe's and the pick's heads as short of stones -- "не показывает,
/// что у тебя хватает камушков на каменный топор и кирку (да и вообще все
/// крафты с ними)". A row naming the common pebble takes any rock's
/// (`ground::stands_in_for`), so the card has to count them all, and the
/// grid has to offer the row.
#[test]
fn a_pack_of_limestone_pebbles_is_enough_on_the_card_for_every_row_that_takes_pebbles() {
    use primitive_shared::types::{BLOCK_LIMESTONE_PEBBLE, BLOCK_PEBBLE};
    let mut inventory = Inventory::new();
    inventory.add(BLOCK_LIMESTONE_PEBBLE, 40);
    inventory.add(BLOCK_STICK, 10);
    inventory.add(BLOCK_FIBER, 10);
    // The rows the grid shows that take pebbles: a retired row (`knapped
    // stone`) and a row that makes rubble take only the stone they name, by
    // design (`crafting::other_ground`).
    let known = Discovered::from_kinds(inventory.slots().iter().flatten().map(|s| s.block));
    let offered = shown(&inventory, &known, Section::All);
    for name in ["axe head", "pick head"] {
        assert!(offered.contains(&recipe_named(name)), "the grid does not offer \"{name}\" to a pack of limestone pebbles");
    }
    for recipe in offered.iter().map(|&i| &RECIPES[i]) {
        let Some(&(_, need)) = recipe.inputs.iter().find(|&&(b, _)| b == BLOCK_PEBBLE) else { continue };
        let lines = card_lines(&inventory, recipe, Heat::NONE, Language::English, false);
        let pebbles = lines.iter().find(|l| l.block == Some(BLOCK_PEBBLE)).expect("a pebble line");
        assert!(pebbles.enough, "\"{}\" reads limestone pebbles as short: {pebbles:?}", recipe.name);
        assert!(pebbles.words.ends_with(&format!("40/{need}")), "\"{}\" counts {:?}", recipe.name, pebbles.words);
    }
}
