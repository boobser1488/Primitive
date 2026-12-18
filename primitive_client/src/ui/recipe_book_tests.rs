use super::*;
use primitive_shared::types::{BLOCK_BRONZE_INGOT, BLOCK_COPPER_INGOT, BLOCK_LOG, BLOCK_TIN_INGOT};

fn body(aspect: f32) -> Rect {
    crate::ui::journal::body_rect(aspect)
}

fn index_making(output: BlockId) -> usize {
    RECIPES.iter().position(|r| r.output.0 == output).expect("a recipe")
}

fn holding(kinds: &[BlockId]) -> Discovered {
    Discovered::from_kinds(kinds.iter().copied())
}

/// Everything bronze asks for except the tin.
fn one_find_from_bronze() -> Discovered {
    let bronze = &RECIPES[index_making(BLOCK_BRONZE_INGOT)];
    holding(
        &bronze
            .inputs
            .iter()
            .map(|&(block, _)| block_kind(block))
            .filter(|&kind| kind != BLOCK_TIN_INGOT)
            .collect::<Vec<_>>(),
    )
}

#[test]
fn a_player_who_has_held_nothing_has_an_empty_book() {
    assert!(entries(&Discovered::new(), Filter::All, "").is_empty());
}

#[test]
fn a_log_and_an_axe_in_the_pack_put_planks_in_the_book() {
    let rows = entries(&holding(&[BLOCK_LOG, primitive_shared::types::BLOCK_STONE_AXE]), Filter::All, "");
    let planks = RECIPES.iter().position(|r| r.name == "planks").expect("planks");
    assert!(rows.contains(&Entry { index: planks, knowledge: Knowledge::Known }), "{rows:?}");
}

#[test]
fn what_is_known_is_listed_before_what_is_only_a_lead() {
    let rows = entries(&one_find_from_bronze(), Filter::All, "");
    let first_lead = rows.iter().position(|e| matches!(e.knowledge, Knowledge::Lead { .. }));
    if let Some(first_lead) = first_lead {
        assert!(
            rows[first_lead..].iter().all(|e| matches!(e.knowledge, Knowledge::Lead { .. })),
            "a known recipe was listed among the leads"
        );
    }
}

#[test]
fn the_search_finds_a_recipe_by_what_it_makes_and_never_by_what_is_missing() {
    let hands = one_find_from_bronze();
    assert!(hands.has_held(BLOCK_COPPER_INGOT));
    let bronze = index_making(BLOCK_BRONZE_INGOT);
    let found = |query: &str| entries(&hands, Filter::All, query).iter().any(|e| e.index == bronze);
    assert!(found("bronze"), "bronze could not be found by name");
    assert!(!found("tin"), "the search gave away what bronze is missing");
}

#[test]
fn a_filter_lists_only_its_own_station() {
    let everything = Discovered::from_kinds(RECIPES.iter().flat_map(|r| r.inputs.iter().map(|&(b, _)| b)));
    for (filter, station) in [
        (Filter::Hands, Station::Hands),
        (Filter::Fire, Station::Heat),
        (Filter::Kiln, Station::Forge),
        (Filter::Bloomery, Station::Bloomery),
    ] {
        let rows = entries(&everything, filter, "");
        assert!(!rows.is_empty(), "{filter:?} lists nothing");
        assert!(rows.iter().all(|e| RECIPES[e.index].station == station), "{filter:?} let another station in");
    }
    let workshops = entries(&everything, Filter::Workshops, "");
    for station in Station::WORKSHOPS {
        assert!(workshops.iter().any(|e| RECIPES[e.index].station == station), "the workshop chip hides {station:?}");
    }
    assert!(
        workshops.iter().all(|e| Station::WORKSHOPS.contains(&RECIPES[e.index].station)),
        "the workshop chip let a hand or a fire row in"
    );
    // Every row but the retired ones, which nobody is meant to see.
    let live = RECIPES.iter().filter(|r| !primitive_shared::crafting::is_retired(r)).count();
    assert_eq!(entries(&everything, Filter::All, "").len(), live);
}

#[test]
fn every_row_and_every_filter_is_pressed_where_it_is_drawn() {
    for aspect in [1.0, 4.0 / 3.0, 16.0 / 9.0, 2712.0 / 1220.0] {
        let body = body(aspect);
        for filter in FILTERS {
            let rect = filter_rect(filter, body);
            assert_eq!(filter_at((rect.centre_x(), rect.centre_y()), body), Some(filter), "aspect {aspect}");
            assert!(rect.x1 <= body.x1 + 1e-4, "{filter:?} ran off a window of aspect {aspect}");
        }
        for place in 0..visible_rows(body) {
            let rect = row_rect(place, body);
            assert_eq!(row_at((rect.centre_x(), rect.centre_y()), body), Some(place), "aspect {aspect}");
            assert!(rect.y0 >= body.y0 - 1e-4, "row {place} fell out of the book at aspect {aspect}");
            assert!(rect.y1 <= filter_rect(Filter::All, body).y0, "row {place} is under the filters");
        }
    }
}

#[test]
fn a_phone_gets_rows_and_filters_a_finger_tall() {
    widgets::as_a_phone(|| {
        assert!(row_height() >= widgets::FINGER_SIDE - 1e-5);
        assert!(filter_rect(Filter::All, body(2712.0 / 1220.0)).height() >= widgets::FINGER_SIDE - 1e-5);
    });
}

#[test]
fn clicking_a_row_reads_that_recipe_out() {
    let hands = holding(&[BLOCK_LOG]);
    let mut book = RecipeBook::default();
    let body = body(16.0 / 9.0);
    let rect = row_rect(0, body);
    book.click((rect.centre_x(), rect.centre_y()), &hands, body);
    assert_eq!(book.selected, entries(&hands, Filter::All, "").first().map(|e| e.index));
}

/// **A refusal is never a blank line**, in any language, for any row.
/// The point of naming what is missing is lost the moment one of the
/// answers comes out empty, and the one that used to was the worst of
/// them: a row short of a *tool* has no missing ingredient at all and
/// the pack's list answered it with the word "no".
#[test]
fn every_way_a_recipe_can_be_refused_says_something_in_every_language() {
    let empty = Inventory::new();
    for &language in Language::ALL {
        for recipe in RECIPES {
            let short = primitive_shared::crafting::shortfall(&empty, recipe, primitive_shared::crafting::Heat::NONE);
            assert!(!short.is_empty(), "{} refuses silently", recipe.name);
            for item in short {
                let said = shortfall_text(item, language);
                assert!(!said.trim().is_empty(), "{} said nothing about {item:?} in {language:?}", recipe.name);
            }
        }
    }
}

/// The detail pane, drawn for the one player it was written for: hands
/// that have held everything and a pack that holds nothing, so every
/// section is on the page at once -- what it takes, where, how hot,
/// what is missing, and what the thing is then good for.
#[test]
fn a_recipe_a_player_cannot_make_is_still_read_out_in_full() {
    let everything = Discovered::from_kinds(RECIPES.iter().flat_map(|r| r.inputs.iter().map(|&(b, _)| b)));
    let smelt = index_making(BLOCK_COPPER_INGOT);
    let book = RecipeBook { selected: Some(smelt), ..Default::default() };
    for aspect in [1.0, 16.0 / 9.0, 2712.0 / 1220.0] {
        let mut p = Painter::onto_themed(
            crate::engine::texture::FontAtlas::for_test(),
            Vec::new(),
            widgets::Theme::CHARCOAL,
        );
        book.paint(
            &mut p,
            &FaceLayers::empty_for_test(),
            &Inventory::new(),
            &everything,
            body(aspect),
            None,
            Language::Russian,
        );
        assert!(!p.into_vertices().is_empty(), "the book drew nothing at aspect {aspect}");
    }
}

#[test]
fn the_salt_page_counts_only_seawater() {
    use primitive_shared::{body::Water, inventory::Stack, types::jug_of};
    let recipe = RECIPES.iter().find(|r| r.name == "boil salt").unwrap();
    let mut pack = Inventory::new();
    pack.put_in_slot(0, Stack::new(jug_of(Water::Fresh), 1));
    for (slot, expected) in [(0, "0/1"), (1, "1/1")] {
        if slot == 1 {
            pack.put_in_slot(1, Stack::new(jug_of(Water::Salt), 1));
        }
        let mut p = Painter::onto_themed(crate::engine::texture::FontAtlas::for_test(), Vec::new(), widgets::Theme::CHARCOAL);
        let (_, lines) = widgets::while_recording_text(|| {
            read_out(&mut p, &FaceLayers::empty_for_test(), &pack, &Discovered::new(), recipe,
                Knowledge::Known, detail_rect(body(1.8)), Language::Russian, false);
        });
        assert!(lines.iter().any(|line| line.text == expected), "expected {expected}");
    }
}

#[test]
fn page_steps_and_buttons_stay_clear_of_the_last_row() {
    let known = Discovered::from_kinds(RECIPES.iter().flat_map(|r| r.inputs.iter().map(|&(b, _)| b)));
    let body = body(1.1);
    let mut book = RecipeBook::default();
    book.scroll_by(3, &known, body);
    assert_eq!(book.scroll, 3);
    book.scroll_by(-2, &known, body);
    assert_eq!(book.scroll, 1);
    for next in [true, false] {
        let button = turn_rect(body, next);
        assert!(button.y1 <= row_rect(visible_rows(body) - 1, body).y0);
    }
}

#[test]
fn scrolling_stops_at_both_ends_of_the_list() {
    let everything = Discovered::from_kinds(RECIPES.iter().flat_map(|r| r.inputs.iter().map(|&(b, _)| b)));
    let body = body(16.0 / 9.0);
    let mut book = RecipeBook::default();
    book.scroll_by(-5, &everything, body);
    assert_eq!(book.scroll, 0);
    let live = RECIPES.iter().filter(|r| !primitive_shared::crafting::is_retired(r)).count();
    let pages = live.div_ceil(visible_rows(body));
    let next = turn_rect(body, true);
    for _ in 0..pages {
        book.click((next.centre_x(), next.centre_y()), &everything, body);
    }
    assert_eq!(book.scroll, pages - 1);
    let first = row_rect(0, body);
    book.click((first.centre_x(), first.centre_y()), &everything, body);
    assert_eq!(book.selected, Some(entries(&everything, Filter::All, "")[(pages - 1) * visible_rows(body)].index));
}
