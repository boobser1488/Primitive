use primitive_shared::inventory::MAX_STACK;
use super::*;
use primitive_shared::types::{BLOCK_DIRT, BLOCK_STONE};

/// How many vertices one slot holding `stack` draws.
fn drawn(stack: primitive_shared::inventory::Stack) -> Vec<crate::ui::hotbar::HotbarVertex> {
    let mut p = Painter::new(FontAtlas::for_test());
    let layers = FaceLayers::empty_for_test();
    draw_slot_stack(&mut p, Rect::new(0.0, 0.0, CELL, CELL), &layers, Some(stack), SlotEdge::Plain);
    p.vertices
}

#[test]
fn a_plant_dug_up_whole_sits_on_its_clod_in_a_slot_and_a_picked_one_does_not() {
    // "У добытых цельных растений нет корня и земли": the two were one
    // picture side by side in the pack.
    use primitive_shared::inventory::Stack;
    use primitive_shared::types::{block_kind, BLOCK_FLOWER, VARIANT_SHIFT};
    // Every picture its own number, so the flower and the clod can be told
    // apart in what was drawn.
    let layers = FaceLayers::by_kind_for_test();
    let drawn = |stack: Stack| {
        let mut p = Painter::new(FontAtlas::for_test());
        draw_slot_stack(&mut p, Rect::new(0.0, 0.0, CELL, CELL), &layers, Some(stack), SlotEdge::Plain);
        p.vertices
    };
    let clod = layers.root_clod();
    assert_ne!(clod, 0, "the clod has no picture in the atlas");
    let dug = primitive_shared::garden::rooted(BLOCK_FLOWER).unwrap();
    let picked = drawn(Stack::new(BLOCK_FLOWER, 1));
    let lifted = drawn(Stack::new(dug, 1));
    assert!(!picked.iter().any(|v| v.tex_layer == clod), "a picked flower was drawn with a root");
    assert!(lifted.iter().any(|v| v.tex_layer == clod), "a flower dug up whole was drawn with no clod under it");
    // The plant stands over its clod: its picture's foot is higher than
    // the clod's, and the clod is drawn after it, over its base.
    let flower = icon_layer(&layers, BLOCK_FLOWER);
    let foot = |layer: u32| lifted.iter().filter(|v| v.tex_layer == layer).map(|v| v.position[1]).fold(f32::MAX, f32::min);
    assert!(foot(flower) > foot(clod), "the flower is not raised over its clod");
    let first_clod = lifted.iter().position(|v| v.tex_layer == clod).unwrap();
    assert!(lifted[..first_clod].iter().any(|v| v.tex_layer == flower), "the clod is drawn under the plant, not over its base");
    // ...and the wilt yellows the flower and never the earth.
    let late = block_kind(BLOCK_FLOWER) | (primitive_shared::types::BlockId::from(primitive_shared::garden::LAST_STAGE) << VARIANT_SHIFT);
    let wilted = drawn(Stack::new(late, 1));
    let earth = wilted.iter().find(|v| v.tex_layer == clod).unwrap();
    assert_eq!(earth.tint[..3], [1.0, 1.0, 1.0], "the clod yellowed with the leaves");
    assert!(wilted.iter().any(|v| v.tex_layer == flower && v.tint[2] < 0.9), "a dying flower was drawn as green as a fresh one");
}

#[test]
fn a_poor_and_a_fine_piece_carry_a_corner_and_a_plain_one_does_not() {
    use primitive_shared::quality::Quality;
    use primitive_shared::types::BLOCK_COOKED_MEAT;
    let meat = |q: f32| primitive_shared::inventory::Stack::new(BLOCK_COOKED_MEAT, 3).with_quality(Quality::from_fraction(q));
    let unmarked = drawn(primitive_shared::inventory::Stack::new(BLOCK_COOKED_MEAT, 3)).len();
    assert_eq!(drawn(meat(0.5)).len(), unmarked, "a plain piece was marked");
    assert_eq!(drawn(meat(0.7)).len(), unmarked, "a good piece was marked");
    assert!(drawn(meat(0.1)).len() > unmarked, "a poor piece carries no corner");
    assert!(drawn(meat(0.95)).len() > unmarked, "a fine piece carries no corner");
    assert_ne!(quality_corner(meat(0.1).quality().band()), quality_corner(meat(0.95).quality().band()), "poor and fine look the same");
}

#[test]
fn a_wet_stick_carries_the_drop_and_a_dry_one_or_a_wet_axe_does_not() {
    use primitive_shared::types::{BLOCK_BRONZE_AXE, BLOCK_STICK};
    use primitive_shared::wet::wetted;
    assert_eq!(wet_corner(wetted(BLOCK_STICK)), Some(WET_DROP));
    assert_eq!(wet_corner(BLOCK_STICK), None);
    // An axe never gets wet, so the corner is the edge's alone.
    assert_eq!(wet_corner(wetted(BLOCK_BRONZE_AXE)), None);
    let dry = crate::ui::hotbar::icon_tint(BLOCK_STICK, [1.0; 4]);
    let wet = crate::ui::hotbar::icon_tint(wetted(BLOCK_STICK), [1.0; 4]);
    assert!(wet[0] < dry[0] && wet[1] < dry[1], "a wet stick is drawn as bright as a dry one");
}

#[test]
fn a_dull_and_a_blunt_tool_are_marked_and_a_sharp_or_dulled_one_is_not() {
    use primitive_shared::tools::with_edge;
    use primitive_shared::types::{BLOCK_BRONZE_AXE, BLOCK_COPPER_SAW, BLOCK_JUG};
    assert_eq!(edge_corner(BLOCK_BRONZE_AXE), None, "a sharp axe carries a mark");
    assert_eq!(edge_corner(with_edge(BLOCK_BRONZE_AXE, 1)), None, "every tool fresh off the stone is marked");
    let dull = edge_corner(with_edge(BLOCK_COPPER_SAW, 2));
    let blunt = edge_corner(with_edge(BLOCK_COPPER_SAW, 3));
    assert!(dull.is_some() && blunt.is_some() && dull != blunt, "dull and blunt do not read apart: {dull:?} {blunt:?}");
    assert_eq!(edge_corner(BLOCK_JUG), None, "a jug's corner was taken by an edge");
}

/// **No two marks share ground, and wetness has a corner to go to.** A
/// fine, blunt, half-worn axe is every mark at once: each is inside the
/// slot, the three corners are apart, and the wear bar starts right of
/// the bottom-left one -- see `Corner` for whose each corner is.
#[test]
fn every_slot_mark_keeps_to_its_own_corner_and_leaves_one_for_wetness() {
    use primitive_shared::quality::Quality;
    use primitive_shared::tools::with_edge;
    use primitive_shared::types::BLOCK_BRONZE_AXE;
    let cell = Rect::new(0.0, 0.0, CELL, CELL);
    let axe = primitive_shared::inventory::Stack::worn(with_edge(BLOCK_BRONZE_AXE, 3), 1, 400)
        .with_quality(Quality::from_fraction(1.0));
    assert!(axe.condition() < 1.0, "the fixture is not worn");
    for v in drawn(axe) {
        assert!((0.0..=CELL).contains(&v.position[0]) && (0.0..=CELL).contains(&v.position[1]), "drawn outside the slot at {:?}", v.position);
    }
    let apart = |a: Rect, b: Rect| a.x1 <= b.x0 || b.x1 <= a.x0 || a.y1 <= b.y0 || b.y1 <= a.y0;
    let corners = [Corner::TopLeft, Corner::TopRight, Corner::BottomLeft].map(|c| corner_rect(cell, c));
    for (i, a) in corners.iter().enumerate() {
        for b in &corners[i + 1..] {
            assert!(apart(*a, *b), "two corners overlap: {a:?} {b:?}");
        }
    }
    // The bar's quads are the only ones below the corners' tops and to
    // the right of the bottom-left corner; none may reach into it.
    let wet = corner_rect(cell, Corner::BottomLeft);
    let marks = drawn(axe);
    let plain = drawn(primitive_shared::inventory::Stack::new(with_edge(BLOCK_BRONZE_AXE, 0), 1));
    for v in &marks[plain.len()..] {
        let [x, y] = v.position;
        assert!(!(x > wet.x0 + 1e-6 && x < wet.x1 - 1e-6 && y > wet.y0 + 1e-6 && y < wet.y1 - 1e-6), "a mark is drawn in wetness's corner at {:?}", v.position);
    }
}

#[test]
fn the_quality_corner_stays_inside_its_slot() {
    // Drawing only: a corner that spilled over the edge would be a
    // mark on the neighbour, and the neighbour is where the click goes.
    use primitive_shared::quality::Quality;
    let fine = primitive_shared::inventory::Stack::new(primitive_shared::types::BLOCK_COOKED_MEAT, 1)
        .with_quality(Quality::from_fraction(1.0));
    for v in drawn(fine) {
        assert!((0.0..=CELL).contains(&v.position[0]) && (0.0..=CELL).contains(&v.position[1]), "drawn outside the slot at {:?}", v.position);
    }
}

/// Tapping beside the pack closes it -- unless something is held.
///
/// **The way out on a phone**, now that the `X` is gone (see
/// `Intent::Close`). The pack closes on Escape and on the inventory
/// key, and a phone has the first only as the system's Back gesture
/// and the second not at all while a screen owns the glass (see
/// `world_owns_the_glass`) -- so this tap is what a thumb has.
///
/// The exception is the chest's: a player holding a stack who taps
/// beside the panel has almost always missed a slot, and closing on
/// that would put the screen away and appear to swallow what they were
/// carrying. So the first tap puts it back and the second one leaves.
#[test]
fn tapping_beside_the_pack_closes_it_but_only_with_empty_hands() {
    let mut pack = Inventory::new();
    pack.add(BLOCK_STONE, 64);
    let mut screen = InventoryScreen::new();
    screen.open = true;
    screen.sync(&pack);

    // Well outside any panel this screen draws.
    let outside = (5.0, 5.0);

    let _ = click_slot(&mut screen, &pack, 0);
    assert!(screen.held().is_some(), "nothing was picked up to test with");
    screen.set_cursor(Some(outside));
    assert_eq!(screen.click(&pack, Button::Left, false), None);
    assert_eq!(screen.held(), None, "the stack was not put back");

    assert_eq!(screen.click(&pack, Button::Left, false), Some(Intent::Close));
}

/// The part of the figure a click lands on, for the tests below.
fn click_part(screen: &mut InventoryScreen, pack: &Inventory, part: Part) -> Option<Intent> {
    let r = crate::ui::mannequin::part_rect(mannequin_rect(), part);
    screen.set_cursor(Some((r.centre_x(), r.centre_y())));
    screen.click(pack, Button::Left, false)
}

#[test]
fn every_part_of_the_body_is_clicked_where_it_is_drawn_and_on_nothing_else() {
    // The figure is hit-tested before the squares and the pack, so a
    // part that overlapped either would take clicks meant for it.
    let panel = panel_rect();
    let tray = pack_tray();
    for part in Part::ALL {
        let r = crate::ui::mannequin::part_rect(mannequin_rect(), part);
        let centre = (r.centre_x(), r.centre_y());
        assert_eq!(body_part_at(centre), Some(part), "{part:?} misses itself");
        assert_eq!(slot_place_at(centre), None, "{part:?} is drawn on a slot");
        assert_eq!(equipment_at(centre), None, "{part:?} is drawn on a square");
        assert!(
            r.x0 >= tray.x0 && r.x1 <= tray.x1 && r.y0 >= tray.y0 && r.y1 <= tray.y1,
            "{part:?} hangs out of the tray"
        );
        assert!(r.x0 >= panel.x0 && r.y0 >= panel.y0, "{part:?} hangs off the panel");
        // Not so thin a thumb aimed at it lands beside it.
        assert!(
            r.width().min(r.height()) >= CELL * 0.6,
            "{part:?} is {:.3} across, under two thirds of a slot",
            r.width().min(r.height())
        );
    }
    for slot in 0..SLOTS {
        let s = slot_rect(slot);
        assert_eq!(body_part_at((s.centre_x(), s.centre_y())), None, "slot {slot} hits the figure");
    }
}

#[test]
fn a_bandage_dropped_on_the_body_asks_the_server_to_dress_that_part() {
    use primitive_shared::types::BLOCK_BANDAGE;
    let mut pack = Inventory::new();
    pack.put_in_slot(0, primitive_shared::inventory::Stack::new(BLOCK_BANDAGE, 3));
    let mut screen = InventoryScreen::new();
    screen.open = true;
    screen.sync(&pack);

    assert_eq!(click_slot(&mut screen, &pack, 0), None);
    assert_eq!(
        click_part(&mut screen, &pack, Part::LeftArm),
        Some(Intent::Treat { slot: 0, part: Part::LeftArm })
    );
    assert_eq!(screen.held(), None, "the bandage stayed on the pointer after the drop");
    // Empty hands on the figure ask for nothing: that is the tooltip.
    assert_eq!(click_part(&mut screen, &pack, Part::LeftArm), None);
}

#[test]
fn a_stone_dropped_on_the_body_is_put_back_and_a_tunic_is_put_on() {
    use primitive_shared::inventory::Stack;
    use primitive_shared::types::BLOCK_LEATHER_TUNIC;
    let mut pack = Inventory::new();
    pack.put_in_slot(0, Stack::new(BLOCK_STONE, 5));
    pack.put_in_slot(1, Stack::new(BLOCK_LEATHER_TUNIC, 1));
    let mut screen = InventoryScreen::new();
    screen.open = true;
    screen.sync(&pack);

    let _ = click_slot(&mut screen, &pack, 0);
    assert_eq!(click_part(&mut screen, &pack, Part::Torso), None, "a stone was sent to the body");
    assert_eq!(screen.held(), None, "the stone stayed on the pointer");

    let _ = click_slot(&mut screen, &pack, 1);
    assert_eq!(click_part(&mut screen, &pack, Part::Torso), Some(Intent::Equip(1)));
}

#[test]
fn a_wounded_body_is_drawn_differently_from_a_whole_one() {
    use primitive_shared::injury::Kind;
    let screen = {
        let mut s = InventoryScreen::new();
        s.open = true;
        s
    };
    let pack = stocked();
    let tints = |injuries: &Injuries| {
        screen
            .build_wounded(
                FontAtlas::for_test(),
                &FaceLayers::empty_for_test(),
                &pack,
                injuries,
                Language::English,
                1.0,
            )
            .iter()
            .map(|v| v.tint.map(f32::to_bits))
            .collect::<std::collections::BTreeSet<_>>()
    };
    let mut hurt = Injuries::default();
    hurt.inflict(Part::RightLeg, Kind::Fracture, 1.0);
    assert_ne!(tints(&Injuries::default()), tints(&hurt), "a broken leg drew as a whole one");
}

/// Puts the cursor in the middle of a pack square and clicks it
/// with the named button. `click_slot` below is the same thing for
/// the left one, which is what every other test wants.
fn click_slot_with(
    screen: &mut InventoryScreen,
    pack: &Inventory,
    slot: usize,
    button: Button,
) -> Option<Intent> {
    let cell = slot_rect(slot);
    screen.set_cursor(Some((cell.centre_x(), cell.centre_y())));
    screen.click(pack, button, false)
}

#[test]
fn dropping_a_handful_of_grain_on_a_jug_pours_it_in() {
    use primitive_shared::inventory::{filled_jug, Stack};
    use primitive_shared::types::{BLOCK_GRAIN, BLOCK_JUG, BLOCK_SAND};

    let mut pack = Inventory::new();
    pack.put_in_slot(0, Stack::new(BLOCK_GRAIN, 20));
    pack.put_in_slot(1, Stack::new(BLOCK_JUG, 1));
    pack.put_in_slot(2, filled_jug(BLOCK_SAND, 4));
    pack.put_in_slot(3, Stack::new(BLOCK_STONE, 9));

    // Pick the grain up, drop it on the empty jug.
    let mut screen = InventoryScreen::new();
    screen.open = true;
    assert_eq!(click_slot_with(&mut screen, &pack, 0, Button::Left), None);
    assert_eq!(
        click_slot_with(&mut screen, &pack, 1, Button::Left),
        Some(Intent::PourIntoJug { from: 0, jug: 1 })
    );

    // A jug already holding something *else* is the ordinary swap
    // it looks like -- pouring would have replaced the sand, which
    // is a quiet way of deleting it.
    let mut swapper = InventoryScreen::new();
    swapper.open = true;
    assert_eq!(click_slot_with(&mut swapper, &pack, 0, Button::Left), None);
    assert_eq!(
        click_slot_with(&mut swapper, &pack, 2, Button::Left),
        Some(Intent::Move { from: 0, to: 2 })
    );

    // ...and dropping something that does not pour on an empty jug
    // is still a swap, so the gesture cannot be used on meat.
    let mut mover = InventoryScreen::new();
    mover.open = true;
    assert_eq!(click_slot_with(&mut mover, &pack, 3, Button::Left), None);
    assert_eq!(
        click_slot_with(&mut mover, &pack, 1, Button::Left),
        Some(Intent::Move { from: 3, to: 1 })
    );
}

#[test]
fn a_full_jug_is_tipped_out_by_a_right_click_and_still_picked_up_by_a_left_one() {
    use primitive_shared::inventory::{filled_jug, Stack};
    use primitive_shared::types::BLOCK_JUG;

    let mut pack = Inventory::new();
    pack.put_in_slot(0, filled_jug(primitive_shared::types::BLOCK_ASH, 7));
    pack.put_in_slot(1, Stack::new(BLOCK_JUG, 1));

    let mut screen = InventoryScreen::new();
    screen.open = true;
    assert_eq!(
        click_slot_with(&mut screen, &pack, 0, Button::Right),
        Some(Intent::EmptyJug(0))
    );
    // An empty one has nothing to tip out, so the right click is
    // the nothing it has always been.
    assert_eq!(click_slot_with(&mut screen, &pack, 1, Button::Right), None);

    // **The half that made the right button the right button.** A
    // left click still picks the full jug up, so a jug with
    // something in it can be moved, put in a chest and thrown out
    // like anything else.
    let mut mover = InventoryScreen::new();
    mover.open = true;
    assert_eq!(click_slot_with(&mut mover, &pack, 0, Button::Left), None);
    assert_eq!(mover.held(), Some(0), "a full jug could not be picked up");
}

/// A lit kiln within reach, which counts as a fire as well -- so it
/// is "every station open", which is what these tests want when
/// they are not about stations at all.
const KILN: primitive_shared::crafting::Heat = primitive_shared::crafting::Heat {
    fire: false,
    kiln: true,
    bloomery: false,
    // ...and every workshop, for the same reason.
    workshops: u8::MAX,
};

fn stocked() -> Inventory {
    let mut inventory = Inventory::new();
    inventory.add(BLOCK_STONE, 5);
    inventory.add(BLOCK_DIRT, 3);
    inventory
}

/// A pack that can actually make something.
///
/// The grid shows only what the ingredients allow, so a fixture of
/// stone and dirt -- neither of which is an ingredient of anything
/// -- now draws an empty crafting block, and every test about
/// pointing at or clicking a recipe needs a pack with a recipe in
/// reach. Flint is the shortest such chain: a nodule knaps into
/// flakes with nothing else at all.
fn with_something_to_make() -> Inventory {
    let mut inventory = stocked();
    inventory.add(primitive_shared::types::BLOCK_FLINT, 8);
    inventory.add(primitive_shared::types::BLOCK_STICK, 4);
    inventory.add(primitive_shared::types::BLOCK_FIBER, 8);
    inventory
}

/// Where the first offered recipe is drawn, and which one it is.
fn first_offered(inventory: &Inventory) -> (usize, Rect) {
    let offered = offered(inventory);
    assert!(!offered.is_empty(), "the fixture can make nothing at all");
    (offered[0], recipe_rect(0, 0))
}

fn centre_of(slot: usize) -> (f32, f32) {
    let r = slot_rect(slot);
    (r.centre_x(), r.centre_y())
}

#[test]
fn every_slot_has_its_own_place_on_screen() {
    // Two slots sharing a rectangle would make one of them
    // unreachable by the mouse.
    for a in 0..SLOTS {
        for b in (a + 1)..SLOTS {
            assert_ne!(slot_rect(a), slot_rect(b), "slots {a} and {b} overlap");
            assert_ne!(
                slot_place_at(centre_of(a)),
                slot_place_at(centre_of(b)),
                "slots {a} and {b} hit-test the same"
            );
        }
    }
}

#[test]
fn hit_testing_agrees_with_where_things_are_drawn() {
    for slot in 0..SLOTS {
        assert_eq!(slot_place_at(centre_of(slot)), Some(slot), "slot {slot} misses itself");
    }
    assert_eq!(slot_place_at((5.0, 5.0)), None, "empty space hit a slot");
}

#[test]
fn the_hotbar_is_the_bottom_row() {
    // Moving a stack to the bottom row has to be the same gesture as
    // putting it on the hotbar, or the player has to learn that the
    // two are different things.
    let lowest_storage = (HOTBAR_SLOTS..SLOTS)
        .map(|s| slot_rect(s).y0)
        .fold(f32::MAX, f32::min);
    for slot in 0..HOTBAR_SLOTS {
        assert!(
            slot_rect(slot).y1 <= lowest_storage + 1e-4,
            "hotbar slot {slot} is not below the storage rows"
        );
    }
}

/// How many recipes there are, for the layout tests.
const RECIPES_LEN: usize = primitive_shared::crafting::RECIPES.len();

#[test]
fn the_recipe_list_scrolls_instead_of_growing_the_screen() {
    // The fourteenth recipe is what pushed this screen off the
    // bottom of a square window. The list has to be able to grow
    // without the panel growing with it, or the menu eventually
    // cannot be drawn at all.
    let mut screen = InventoryScreen::new();
    assert_eq!(screen.recipe_scroll(), 0);
    screen.scroll_recipes(-5);
    assert_eq!(screen.recipe_scroll(), 0, "scrolled above the first row");

    let last = RECIPES_LEN.saturating_sub(visible_recipes());
    screen.scroll_recipes(1000);
    assert_eq!(screen.recipe_scroll(), last, "scrolled past the last row");

    // ...and the row that is first on screen is drawn where the
    // first row goes, whatever its index.
    assert_eq!(
        recipe_rect(last, last).y1,
        recipe_rect(0, 0).y1,
        "the top of the list moved when it scrolled"
    );
}

#[test]
fn the_whole_screen_fits_a_square_window() {
    // The worst case the aspect divide produces that anybody plays in:
    // x runs -1..+1.
    //
    // **As drawn, not as authored**, and that is the rail. Authored,
    // the pack with a finger-wide rail is 2.16 across and no square
    // window holds it at its own size; so on one it gets the bare
    // rail and is drawn smaller (`grow_by`), and what has to be on
    // the glass is the product. Every interface size, because the
    // setting is what moves the pack towards the edge.
    //
    // Regression: the recipe column used to hang off the right of a
    // centred grid, putting the panel's right edge at x = 1.47. On
    // anything narrower than about 3:2 the crafting menu was off the
    // screen entirely, and on 16:9 the whole thing sat visibly to
    // one side.
    for touch in [false, true] {
        widgets::with_touch(touch, || {
            for size in [0.5, 1.0, 1.5, 2.0, 3.0, 4.0] {
                let square = widgets::Layout::for_screen(1.0, size);
                lay_out_for(square);
                assert_eq!(rail(), Rail::Bare, "a square window at {size} kept the worded rail");
                let drawn = grow_by(square);
                let (across, down) = extent();
                assert!(
                    across * drawn <= 1.0 + 1e-4 && down * drawn <= 1.0 + 1e-4,
                    "at {size} the pack is drawn {:.3} by {:.3} on a square window",
                    across * drawn,
                    down * drawn,
                );
            }
        });
    }
    // ...and everything is inside the panel it is drawn in, on both
    // rails.
    for shape in [Rail::Worded, Rail::Bare] {
        under(shape, everything_is_inside_the_panel);
    }
}

fn everything_is_inside_the_panel() {
    let panel = panel_rect();
    assert!(panel.y0 > -1.0 && panel.y1 < 1.0);

    for slot in 0..SLOTS {
        let r = slot_rect(slot);
        assert!(r.x0 >= panel.x0 && r.x1 <= panel.x1, "slot {slot} escapes the panel");
        assert!(r.y0 >= panel.y0 && r.y1 <= panel.y1, "slot {slot} escapes the panel");
    }
    // Every row, at every scroll position it can be seen at: the
    // list is longer than the window on it, and a row is only ever
    // drawn inside that window.
    for scroll in 0..=primitive_shared::crafting::RECIPES.len() {
        for index in scroll..(scroll + visible_recipes()).min(RECIPES_LEN) {
            let r = recipe_rect(index, scroll);
            assert!(r.x0 >= panel.x0 && r.x1 <= panel.x1, "recipe {index} escapes the panel");
            assert!(r.y0 >= panel.y0 && r.y1 <= panel.y1, "recipe {index} escapes the panel");
        }
    }
}

#[test]
fn the_footer_text_fits_inside_the_panel() {
    // The line this replaced was wider than the panel it sat in, so
    // it ran off the edge on every window shape.
    let panel = panel_rect();
    let room = panel.x1 - panel.x0 - 0.06;
    // The readout is the widest thing the footer can be asked to
    // draw, so it is checked at its longest -- in the wordiest
    // language, which is what actually decides the width.
    let summary = "9999 килограммов при себе   скорость 100%";
    assert!(widgets::measure(summary, 0.9) <= room, "the readout runs out of the panel");

    // ...and it has to fit *downwards* too. Every time the footer
    // loses a line the height comes down with it, and the first
    // number tried was too small and put the readout through the
    // bottom edge of the panel -- which no width check could catch.
    let under_belt = slot_rect(0).y0 - 0.052;
    let lowest = under_belt - widgets::cell_height(0.9);
    assert!(
        lowest > panel.y0,
        "the readout reaches {lowest}, below the panel floor at {}",
        panel.y0
    );
}

/// An empty body square says what it is without a word.
///
/// **The riddle this replaces**: the four were labelled `H C L F`,
/// one translated letter apiece, and `C` is a chest piece or a cape
/// or a cap depending on who is reading. A pointer could have been
/// rested on the square for a note and a phone has no pointer to
/// rest -- which is where this screen is hardest to read.
///
/// The property is not "there is a picture": it is that the picture
/// in the head square is a thing that goes on a head. A ghost drawn
/// from the wrong garment would be a *confident* lie, which is worse
/// than the letter was.
#[test]
fn an_empty_body_square_shows_the_thing_that_goes_in_it() {
    use primitive_shared::equipment::{slot_of, Slot, SLOTS as BODY_SLOTS};
    for part in 0..BODY_SLOTS {
        let ghost = ghost_garment(part).expect("every body square has a ghost");
        assert_eq!(
            slot_of(ghost),
            Slot::from_index(part),
            "the square for part {part} shows a garment that goes somewhere else",
        );
    }
    assert_eq!(ghost_garment(BODY_SLOTS), None, "a fifth body part grew a ghost");
}

/// ...and the word for it, where there is a pointer to ask with.
///
/// Four names, four different names, in each of the four languages.
/// Two squares answering the same word is the `H C L F` problem with
/// more letters in it.
#[test]
fn every_body_square_has_its_own_name_in_every_language() {
    use primitive_shared::equipment::SLOTS as BODY_SLOTS;
    for &language in Language::ALL {
        let names: Vec<&str> = (0..BODY_SLOTS)
            .map(|part| part_name(part, language).expect("a name for every part"))
            .collect();
        for (n, name) in names.iter().enumerate() {
            assert!(!name.is_empty(), "{language:?}: part {n} has no name");
            assert!(
                !names[n + 1..].contains(name),
                "{language:?}: two body squares are both called {name}",
            );
        }
        // ...and none of them is the heading over the whole column,
        // which is the collision that turned up first: `ТЕЛО` was
        // both the word for the column and the word for the chest
        // square in it.
        let heading = language.text(Msg::Worn);
        assert!(
            !names.contains(&heading),
            "{language:?}: a body square is called {heading}, which is the \
             heading over all four of them",
        );
    }
}

/// Each of the three columns is marked off from its neighbour.
///
/// The gaps could not do it -- there is no width left to widen them
/// with, see `the_whole_screen_fits_a_square_window` -- so the seam
/// with 0.030 to spend gets a tray edge and the seam with 0.012 gets
/// a line scored between them. A tray that reached into the column
/// beside it, or a line drawn across a slot, would say the opposite
/// of what both are for.
#[test]
fn the_columns_are_told_apart_by_a_tray_edge_or_a_score_line() {
    let panel = panel_rect();
    let trays = [("pack", pack_tray()), ("crafting", recipe_tray())];
    for (name, tray) in trays {
        assert!(
            tray.x0 >= panel.x0 && tray.x1 <= panel.x1 && tray.y0 >= panel.y0,
            "the {name} tray hangs off the panel",
        );
    }
    assert!(
        pack_tray().x1 <= recipe_tray().x0,
        "the pack's tray and the crafting tray share a column of the screen",
    );
    // ...and each holds everything it is the tray for.
    for slot in 0..SLOTS {
        let cell = slot_rect(slot);
        let tray = pack_tray();
        assert!(
            cell.x0 >= tray.x0 && cell.x1 <= tray.x1 && cell.y0 >= tray.y0,
            "slot {slot} hangs out of the pack's tray",
        );
    }
    for part in 0..primitive_shared::equipment::SLOTS {
        let cell = equipment_rect(part);
        let tray = pack_tray();
        assert!(
            cell.x0 >= tray.x0 && cell.x1 <= tray.x1 && cell.y0 >= tray.y0,
            "body square {part} hangs out of the tray it shares with the pack",
        );
    }
    // ...the figure too, and clear of the squares beside it.
    let figure = mannequin_rect();
    assert!(
        figure.x0 >= pack_tray().x0 && figure.y0 >= pack_tray().y0 && figure.y1 <= pack_tray().y1,
        "the figure hangs out of the tray it shares with the pack",
    );
    assert!(figure.x1 < equipment_rect(0).x0, "the figure runs into the body squares");
    // ...and the score line lies in the gap between the two of them,
    // touching neither. It is drawn *over* the tray, so a line one
    // thousandth too wide would be a line drawn across a slot.
    let line = body_divider();
    assert!(line.width() > 0.0, "the body divider has no width to be seen in");
    for part in 0..primitive_shared::equipment::SLOTS {
        assert!(equipment_rect(part).x1 <= line.x0, "the divider covers a body square");
    }
    for slot in 0..SLOTS {
        assert!(slot_rect(slot).x0 >= line.x1, "the divider covers a pack slot");
    }
    for place in 0..visible_recipes().min(RECIPES_LEN) {
        let cell = recipe_rect(place, 0);
        let tray = recipe_tray();
        assert!(
            cell.x0 >= tray.x0 && cell.x1 <= tray.x1 && cell.y0 >= tray.y0,
            "recipe cell {place} hangs out of the crafting tray",
        );
    }
}

/// The pack's own controls can be hit with a thumb.
///
/// **There is one kind of them left, and that is the measurement.**
/// It used to be TIDY PILE as well -- 52 device pixels of a 91-pixel
/// finger on the phone the complaint came from, which is why it was
/// floored to a finger and why the header band grew to a finger to
/// hold it. Both are gone: the button is gone (see the note where it
/// stood) and the band is a line of text tall again. The way out is a
/// tap off the panel, measured by
/// `a_phone_always_has_somewhere_off_the_pack_to_tap`.
#[test]
fn the_pack_screens_buttons_are_at_least_a_finger_under_a_thumb() {
    widgets::as_a_phone(|| {
        // At the size a phone starts at, at the one the complaint was
        // made at, and past both -- which is where the rail goes bare
        // and the pack is drawn under the shared growth.
        for size in [1.0, 1.5, 1.65, 2.5, 4.0] {
            let phone = widgets::Layout::for_screen(2712.0 / 1220.0, size);
            lay_out_for(phone);
            let drawn = grow_by(phone);
            const SLACK: f32 = 1e-4;
            let panel = panel_rect();
            // **The four tabs**, which are the control a phone player
            // uses on every visit. **Both ways now.** Across was not
            // checked while the tabs were a strip -- a quarter of the
            // panel is far wider than a finger -- and it is the tight
            // one in a rail: a thumb pressing a tab in a column misses
            // sideways as easily as up and down.
            let rail = rail_rect();
            for index in 0..ALL_TABS.len() {
                let tab = tab_rect(index);
                for (side, across) in [("down", tab.height()), ("across", tab.width())] {
                    assert!(
                        across >= widgets::FINGER_SIDE - SLACK
                            && across * drawn >= widgets::FINGER_SIDE - SLACK,
                        "at {size} tab {index} is {:.0} device pixels {side}, against a finger of 91",
                        across * drawn * 610.0,
                    );
                }
                assert!(
                    widgets::holds(rail, tab, SLACK) && widgets::holds(panel, rail, SLACK),
                    "at {size} tab {index} has grown out of its rail",
                );
            }
        }
    });
}

#[test]
fn the_screen_is_centred() {
    let panel = panel_rect();
    assert!(
        (panel.x0 + panel.x1).abs() < 1e-4,
        "the panel runs {} to {}, which is not centred",
        panel.x0,
        panel.x1
    );
}

#[test]
fn slots_and_recipes_never_share_a_pixel() {
    // They are hit-tested in sequence, so an overlap would make one
    // of them unreachable.
    for slot in 0..SLOTS {
        let a = slot_rect(slot);
        for index in 0..visible_recipes().min(RECIPES_LEN) {
            let b = recipe_rect(index, 0);
            let overlaps =
                a.x0 < b.x1 && a.x1 > b.x0 && a.y0 < b.y1 && a.y1 > b.y0;
            assert!(!overlaps, "slot {slot} overlaps recipe {index}");
        }
    }
}

/// A left click at the centre of a slot, which is most of what the
/// tests below do.
fn click_slot(screen: &mut InventoryScreen, inventory: &Inventory, slot: usize) -> Option<Intent> {
    screen.set_cursor(Some(centre_of(slot)));
    screen.click(inventory, Button::Left, false)
}

#[test]
fn clicking_a_slot_then_another_asks_for_a_move() {
    let mut screen = InventoryScreen::new();
    let inventory = stocked();
    screen.open = true;
    let (a, b) = (0usize, 15usize);
    assert!(inventory.block_in(a).is_some() && inventory.block_in(b).is_none());

    assert_eq!(
        click_slot(&mut screen, &inventory, a),
        None,
        "picking up is not yet a request"
    );
    assert_eq!(screen.held(), Some(a));

    assert_eq!(
        click_slot(&mut screen, &inventory, b),
        Some(Intent::Move { from: a, to: b })
    );
    assert_eq!(screen.held(), None);
}

#[test]
fn a_right_click_while_holding_asks_for_half_and_keeps_holding() {
    // Dealing a stack out across several slots is one gesture
    // repeated, not a pick-up per slot.
    let mut screen = InventoryScreen::new();
    let inventory = stocked();
    screen.open = true;
    click_slot(&mut screen, &inventory, 0);

    screen.set_cursor(Some(centre_of(15)));
    assert_eq!(
        screen.click(&inventory, Button::Right, false),
        Some(Intent::Split { from: 0, to: 15 })
    );
    assert_eq!(screen.held(), Some(0), "the split let go of the stack");
}

#[test]
fn a_right_click_with_empty_hands_asks_for_nothing() {
    let mut screen = InventoryScreen::new();
    let inventory = stocked();
    screen.open = true;
    screen.set_cursor(Some(centre_of(0)));
    assert_eq!(screen.click(&inventory, Button::Right, false), None);
    assert_eq!(screen.held(), None);
}

#[test]
fn shift_clicking_sends_a_stack_the_other_way() {
    let mut screen = InventoryScreen::new();
    let inventory = stocked();
    screen.open = true;
    screen.set_cursor(Some(centre_of(0)));
    assert_eq!(
        screen.click(&inventory, Button::Left, true),
        Some(Intent::QuickMove(0))
    );
    assert_eq!(screen.held(), None, "a quick move started a pick-up as well");
}

#[test]
fn a_snapshot_that_changes_the_held_slot_cancels_the_gesture() {
    // The bug: the pick-up is only an index, so if the server puts
    // something else in that slot -- an item walked over, a craft
    // finishing -- finishing the move would send whatever is there
    // now. That is how a player throws away something untouched.
    let mut screen = InventoryScreen::new();
    let mut inventory = stocked();
    screen.open = true;
    click_slot(&mut screen, &inventory, 0);
    assert_eq!(screen.held(), Some(0));

    inventory.take_from(0, MAX_STACK);
    inventory.add(primitive_shared::types::BLOCK_LOG, 1);
    screen.sync(&inventory);
    assert_eq!(screen.held(), None, "the pick-up survived its stack changing");
}

#[test]
fn a_snapshot_that_leaves_the_held_slot_alone_keeps_the_gesture() {
    let mut screen = InventoryScreen::new();
    let mut inventory = stocked();
    screen.open = true;
    click_slot(&mut screen, &inventory, 0);

    // More of the same block: still the stack they took hold of.
    inventory.add(BLOCK_STONE, 1);
    screen.sync(&inventory);
    assert_eq!(screen.held(), Some(0));
}

#[test]
fn the_screen_never_edits_the_inventory_itself() {
    // The server owns it. A stack moved locally would be undone by
    // the next snapshot, visibly, as it jumped back.
    let mut screen = InventoryScreen::new();
    let inventory = stocked();
    screen.open = true;
    let before: Vec<_> = (0..SLOTS).map(|s| inventory.block_in(s)).collect();

    click_slot(&mut screen, &inventory, 0);
    click_slot(&mut screen, &inventory, 15);

    let after: Vec<_> = (0..SLOTS).map(|s| inventory.block_in(s)).collect();
    assert_eq!(before, after);
}

#[test]
fn picking_up_an_empty_slot_does_nothing() {
    let mut screen = InventoryScreen::new();
    let inventory = stocked();
    screen.open = true;
    assert_eq!(click_slot(&mut screen, &inventory, SLOTS - 1), None);
    assert_eq!(screen.held(), None);
}

#[test]
fn clicking_the_same_slot_twice_cancels() {
    let mut screen = InventoryScreen::new();
    let inventory = stocked();
    screen.open = true;
    click_slot(&mut screen, &inventory, 0);
    assert_eq!(
        click_slot(&mut screen, &inventory, 0),
        None,
        "asked for a move onto itself"
    );
    assert_eq!(screen.held(), None);
}

#[test]
fn clicking_outside_the_grid_cancels_rather_than_asking_for_anything() {
    let mut screen = InventoryScreen::new();
    let inventory = stocked();
    screen.open = true;

    click_slot(&mut screen, &inventory, 0);
    screen.set_cursor(Some((5.0, 5.0)));
    assert_eq!(screen.click(&inventory, Button::Left, false), None);
    assert_eq!(screen.held(), None);
}

#[test]
fn opening_seeds_the_cursor_so_the_first_click_lands() {
    // The bug this fixes: with no starting position, no CursorMoved
    // has arrived yet and the first click after opening does
    // nothing, which reads as the inventory ignoring the mouse.
    let mut screen = InventoryScreen::new();
    let inventory = stocked();
    screen.open_at(Some(centre_of(0)));
    assert!(screen.open);
    screen.click(&inventory, Button::Left, false);
    assert_eq!(screen.held(), Some(0), "the first click after opening was dead");
}

#[test]
fn a_click_with_no_cursor_at_all_is_ignored() {
    let mut screen = InventoryScreen::new();
    let inventory = stocked();
    screen.open_at(None);
    assert_eq!(screen.click(&inventory, Button::Left, false), None);
}

#[test]
fn on_glass_the_first_tap_on_a_recipe_reads_it_and_the_second_makes_it() {
    let mut screen = InventoryScreen::new();
    screen.set_touch(true);
    let inventory = with_something_to_make();
    screen.open = true;
    let (index, row) = first_offered(&inventory);
    // The same point the drawing puts the cell at: the tap that reads
    // it has to be the one the tooltip then answers.
    screen.set_cursor(Some((row.centre_x(), row.centre_y())));
    assert_eq!(
        screen.click(&inventory, Button::Left, false),
        None,
        "the first tap on a recipe made it before its name was ever shown"
    );
    assert_eq!(
        recipe_at((row.centre_x(), row.centre_y()), 0, &inventory),
        Some(index),
        "the tooltip under the tap is not the recipe the tap chose"
    );
    assert_eq!(
        screen.click(&inventory, Button::Left, false),
        Some(Intent::Craft { index, times: 1 })
    );
    assert_eq!(
        screen.click(&inventory, Button::Left, false),
        Some(Intent::Craft { index, times: 1 }),
        "making a second one should not need reading it again"
    );

    // A tap somewhere else forgets the choice.
    screen.set_cursor(Some(centre_of(0)));
    screen.click(&inventory, Button::Left, false);
    screen.release();
    screen.set_cursor(Some((row.centre_x(), row.centre_y())));
    assert_eq!(screen.click(&inventory, Button::Left, false), None);
}

// ---- a finger's bar ----

/// Taps the middle of a rectangle.
fn tap(screen: &mut InventoryScreen, inventory: &Inventory, at: Rect) -> Option<Intent> {
    screen.set_cursor(Some((at.centre_x(), at.centre_y())));
    screen.click(inventory, Button::Left, false)
}

/// Where a button of the bar the stack in hand comes with is drawn.
fn bar_button(screen: &InventoryScreen, inventory: &Inventory, choice: crate::ui::split_bar::Choice) -> Rect {
    let bar = screen.split_bar(inventory).expect("a finger's stack came with no bar");
    bar.buttons
        .iter()
        .find(|(c, _)| *c == choice)
        .map(|(_, rect)| *rect)
        .unwrap_or_else(|| panic!("the bar has no {choice:?}"))
}

/// Taps a button of the bar.
fn press(screen: &mut InventoryScreen, inventory: &Inventory, choice: crate::ui::split_bar::Choice) -> Option<Intent> {
    let at = bar_button(screen, inventory, choice);
    tap(screen, inventory, at)
}

/// What the server does with a pack intent, for the tests that count.
fn apply(inventory: &mut Inventory, intent: Intent) {
    match intent {
        Intent::SplitSome { from, to, count } => assert!(inventory.split_some_into(from, to, count)),
        Intent::Move { from, to } => assert!(inventory.move_or_merge(from, to)),
        other => panic!("not a move: {other:?}"),
    }
}

/// **"На телефоне невозможно разделить слот на части."** A finger
/// splits one off, a half, and any number, with taps and nothing else
/// -- and the two squares always add up to what there was.
#[test]
fn a_finger_splits_off_one_a_half_and_any_number_with_taps() {
    use crate::ui::split_bar::Choice;
    widgets::with_touch(true, || {
        let mut inventory = Inventory::new();
        inventory.add(BLOCK_STONE, 12);
        let mut screen = InventoryScreen::new();
        screen.set_touch(true);
        screen.open = true;
        assert_eq!(tap(&mut screen, &inventory, slot_rect(0)), None);
        assert_eq!(screen.held(), Some(0), "the tap did not pick the stack up");

        // One.
        assert_eq!(press(&mut screen, &inventory, Choice::One), None);
        let one = tap(&mut screen, &inventory, slot_rect(15)).expect("a split of one sent nothing");
        assert_eq!(one, Intent::SplitSome { from: 0, to: 15, count: 1 });
        apply(&mut inventory, one);
        screen.sync(&inventory);
        assert_eq!(screen.held(), Some(0), "the rest did not stay in hand");
        assert_eq!((inventory.count_in(0), inventory.count_in(15)), (11, 1));

        // Half of what is left, rounded up.
        press(&mut screen, &inventory, Choice::Half);
        let half = tap(&mut screen, &inventory, slot_rect(16)).expect("a half sent nothing");
        assert_eq!(half, Intent::SplitSome { from: 0, to: 16, count: 6 });
        apply(&mut inventory, half);
        screen.sync(&inventory);
        assert_eq!((inventory.count_in(0), inventory.count_in(16)), (5, 6));

        // Any number: the whole five, down two.
        press(&mut screen, &inventory, Choice::All);
        press(&mut screen, &inventory, Choice::Less);
        press(&mut screen, &inventory, Choice::Less);
        let three = tap(&mut screen, &inventory, slot_rect(17)).expect("three sent nothing");
        assert_eq!(three, Intent::SplitSome { from: 0, to: 17, count: 3 });
        apply(&mut inventory, three);
        screen.sync(&inventory);
        assert_eq!((inventory.count_in(0), inventory.count_in(17)), (2, 3));

        // ...and `+` past the stack is the whole stack, which moves it
        // and empties the hand.
        press(&mut screen, &inventory, Choice::One);
        press(&mut screen, &inventory, Choice::More);
        press(&mut screen, &inventory, Choice::More);
        let rest = tap(&mut screen, &inventory, slot_rect(18)).expect("the rest sent nothing");
        assert_eq!(rest, Intent::Move { from: 0, to: 18 });
        apply(&mut inventory, rest);
        assert_eq!(screen.held(), None);
        assert_eq!(inventory.count(BLOCK_STONE), 12, "the taps made or lost stone");
        assert_eq!(
            [15, 16, 17, 18].map(|slot| inventory.count_in(slot)),
            [1, 6, 3, 2],
        );
    });
}

/// **A seal goes on and comes off with a finger**: the lump tapped and
/// then the jug tapped, the pour's two taps, and OPEN on the bar a sealed
/// jug comes with. No right button and no rest anywhere in it.
#[test]
fn a_finger_seals_a_jug_with_two_taps_and_opens_it_from_its_bar() {
    use crate::ui::split_bar::Choice;
    use primitive_shared::seal::{sealed_with, Seal};
    use primitive_shared::types::{jug_of, BLOCK_BEESWAX, BLOCK_CLAY, BLOCK_JUG, BLOCK_RESIN};
    widgets::with_touch(true, || {
        let mut inventory = Inventory::new();
        inventory.put_in_slot(0, primitive_shared::inventory::Stack::new(BLOCK_BEESWAX, 3));
        inventory.put_in_slot(1, primitive_shared::inventory::Stack::new(jug_of(primitive_shared::body::Water::Fresh), 1));
        inventory.put_in_slot(2, primitive_shared::inventory::Stack::new(BLOCK_JUG, 1));
        inventory.put_in_slot(3, primitive_shared::inventory::Stack::new(BLOCK_CLAY, 4));
        inventory.put_in_slot(4, primitive_shared::inventory::Stack::new(BLOCK_RESIN, 1));
        let sealed = sealed_with(&primitive_shared::inventory::filled_jug(primitive_shared::types::BLOCK_GRAIN, 9), Seal::Clay).unwrap();
        inventory.put_in_slot(5, sealed);
        let mut screen = InventoryScreen::new();
        screen.set_touch(true);
        screen.open = true;

        // Wax on the jug of water: a seal.
        tap(&mut screen, &inventory, slot_rect(0));
        assert_eq!(tap(&mut screen, &inventory, slot_rect(1)), Some(Intent::SealJug { from: 0, jug: 1 }));
        // Resin on the same jug: a seal again, whatever the lump.
        tap(&mut screen, &inventory, slot_rect(4));
        assert_eq!(tap(&mut screen, &inventory, slot_rect(1)), Some(Intent::SealJug { from: 4, jug: 1 }));
        // Clay on an empty jug is a pour, as it always was -- clay is goods
        // a jug takes -- and never a seal on nothing.
        tap(&mut screen, &inventory, slot_rect(3));
        assert_eq!(tap(&mut screen, &inventory, slot_rect(2)), Some(Intent::PourIntoJug { from: 3, jug: 2 }));
        // Wax on an empty jug is the swap it looks like: nothing to seal.
        tap(&mut screen, &inventory, slot_rect(0));
        assert_eq!(tap(&mut screen, &inventory, slot_rect(2)), Some(Intent::Move { from: 0, to: 2 }));

        // A sealed jug's bar has OPEN, and OPEN breaks the seal.
        tap(&mut screen, &inventory, slot_rect(5));
        assert_eq!(press(&mut screen, &inventory, Choice::Unseal), Some(Intent::BreakSeal(5)));
        // ...and a plain jug's bar has no such button.
        tap(&mut screen, &inventory, slot_rect(1));
        assert!(
            screen.split_bar(&inventory).is_some_and(|bar| bar.buttons.iter().all(|(c, _)| *c != Choice::Unseal)),
            "an open jug offered to break a seal it has not got"
        );
    });
    // ...and with a mouse, the right button on it.
    let mut inventory = Inventory::new();
    inventory.put_in_slot(
        7,
        sealed_with(&primitive_shared::inventory::Stack::new(jug_of(primitive_shared::body::Water::Fresh), 1), Seal::Wax).unwrap(),
    );
    let mut screen = InventoryScreen::new();
    screen.open = true;
    assert_eq!(click_slot_with(&mut screen, &inventory, 7, Button::Right), Some(Intent::BreakSeal(7)));
}

/// **Every mouse gesture on the pack has a finger's way**, made of
/// plain taps: no right button, no shift, no hover, no rest.
#[test]
fn every_mouse_gesture_on_the_pack_is_a_few_taps_on_glass() {
    use crate::ui::split_bar::Choice;
    widgets::with_touch(true, || {
        let mut inventory = Inventory::new();
        inventory.add(BLOCK_STONE, 12);
        inventory.put_in_slot(3, primitive_shared::inventory::filled_jug(primitive_shared::types::BLOCK_SEEDS, 9));
        let mut screen = InventoryScreen::new();
        screen.set_touch(true);
        screen.open = true;

        // The shift-click: across, off the belt and up.
        tap(&mut screen, &inventory, slot_rect(0));
        assert_eq!(
            press(&mut screen, &inventory, Choice::Across { up: true }),
            Some(Intent::QuickMove(0)),
        );
        assert_eq!(screen.held(), None, "a stack sent across stayed in hand");

        // The right click with empty hands: tipping a jug out. Only a
        // jug with something in it offers it.
        tap(&mut screen, &inventory, slot_rect(0));
        assert!(screen.split_bar(&inventory).is_some_and(|bar| bar.buttons.iter().all(|(c, _)| *c != Choice::Empty)));
        tap(&mut screen, &inventory, slot_rect(0));
        tap(&mut screen, &inventory, slot_rect(3));
        assert_eq!(
            press(&mut screen, &inventory, Choice::Empty),
            Some(Intent::EmptyJug(3)),
        );

        // The hover: what a stack is, said by the bar it comes with.
        tap(&mut screen, &inventory, slot_rect(0));
        let (_, lines) = widgets::while_recording_text(|| {
            let mut out = Vec::new();
            screen.build_into(
                FontAtlas::for_test(),
                &FaceLayers::empty_for_test(),
                &inventory,
                &primitive_shared::inventory::Equipment::new(),
                &Injuries::default(),
                &Vitals::default(),
                crate::ui::ladder_screen::Learning::nothing_yet(),
                Language::English,
                &mut out,
            );
        });
        let named = crate::ui::names::stack_line(BLOCK_STONE, 12, Language::English);
        assert!(lines.iter().any(|line| line.text == named), "the held stack is not named on glass");
        tap(&mut screen, &inventory, slot_rect(0));

        // The right click on a recipe: as many as can be made.
        let makeable = with_something_to_make();
        let (index, row) = first_offered(&makeable);
        assert_eq!(tap(&mut screen, &makeable, row), None, "the first tap made it");
        let bar = screen.recipe_bar(index, &makeable).expect("a read recipe came with no bar");
        let many = bar.buttons.iter().find(|(c, _)| *c == Choice::All).expect("no ALL").1;
        assert_eq!(
            tap(&mut screen, &makeable, many),
            Some(Intent::Craft { index, times: CRAFT_MANY }),
        );
        let one = bar.buttons.iter().find(|(c, _)| *c == Choice::One).expect("no 1").1;
        assert_eq!(tap(&mut screen, &makeable, one), Some(Intent::Craft { index, times: 1 }));
    });
}

/// **A mouse never sees the bar**, and moves a stack exactly as it did.
#[test]
fn a_mouse_never_sees_a_fingers_bar() {
    let mut inventory = Inventory::new();
    inventory.add(BLOCK_STONE, 12);
    let mut screen = InventoryScreen::new();
    screen.open = true;
    tap(&mut screen, &inventory, slot_rect(0));
    assert!(screen.split_bar(&inventory).is_none(), "a mouse's stack came with a finger's bar");
    assert_eq!(tap(&mut screen, &inventory, slot_rect(15)), Some(Intent::Move { from: 0, to: 15 }));
}

/// **The bar, from every square of both slot pages, in every language:
/// on the page, off its own square, a finger per button, and every
/// word inside the button it is on.**
#[test]
fn a_fingers_bar_stays_on_the_page_and_off_its_square_from_every_square() {
    widgets::with_touch(true, || {
        let (pack, worn) = a_stuffed_pack();
        for tab in [Tab::Pack, Tab::Backpack] {
            for place in 0..SLOTS {
                let Some(slot) = slot_in_place(tab, place) else { continue };
                let mut screen = InventoryScreen::new();
                screen.set_touch(true);
                screen.open = true;
                screen.sync(&pack);
                screen.set_tab(tab);
                tap(&mut screen, &pack, slot_rect(place));
                assert_eq!(screen.held(), Some(slot), "{tab:?}: square {place} did not pick up");
                let bar = screen.split_bar(&pack).expect("no bar");
                assert!(
                    widgets::holds(page_bounds(), bar.plate, 1e-4),
                    "{tab:?}: the bar from square {place} leaves the page",
                );
                assert!(
                    !widgets::crossing(bar.plate, slot_rect(place), 0.0),
                    "{tab:?}: the bar covers square {place}, the one it is about",
                );
                for (choice, rect) in &bar.buttons {
                    assert!(rect.width() >= widgets::FINGER_SIDE - 1e-5 && rect.height() >= widgets::FINGER_SIDE - 1e-5);
                    assert_eq!(bar.at((rect.centre_x(), rect.centre_y())), Some(*choice));
                }
            }
        }
        // Every word the bar writes, in every language, fits the
        // button it is on at the size the button letters it -- the
        // two words that are words, since the rest are `1`, `1/2`, a
        // sign and an arrow.
        let button = Rect::new(0.0, 0.0, crate::ui::split_bar::BUTTON_WIDE, crate::ui::split_bar::BUTTON_TALL);
        for &language in Language::ALL {
            for msg in [Msg::SplitAll, Msg::PourOut] {
                let word = language.text(msg);
                let scale = widgets::button_label_scale(button, word, 1.0);
                assert!(
                    widgets::ink_width(word, scale) <= button.width() - 6.0 * widgets::SKIN_TEXEL,
                    "{language:?}: {word:?} runs onto the lip of its button",
                );
                assert!(scale >= 0.55, "{language:?}: {word:?} is lettered at {scale}, too small to read");
            }
        }
        let _ = worn;
    });
}

#[test]
fn with_a_mouse_one_click_on_a_recipe_still_makes_it() {
    let mut screen = InventoryScreen::new();
    let inventory = with_something_to_make();
    screen.open = true;
    let (index, row) = first_offered(&inventory);
    screen.set_cursor(Some((row.centre_x(), row.centre_y())));
    assert_eq!(
        screen.click(&inventory, Button::Left, false),
        Some(Intent::Craft { index, times: 1 }),
        "the read-first rule for fingers reached the mouse"
    );
}

#[test]
fn clicking_a_recipe_asks_for_it() {
    let mut screen = InventoryScreen::new();
    let inventory = with_something_to_make();
    screen.open = true;
    // The cell that is *drawn* first, and whatever recipe is
    // standing in it -- the two are no longer the same number, and
    // the click has to ask for the recipe rather than the position.
    let (index, row) = first_offered(&inventory);
    screen.set_cursor(Some((row.centre_x(), row.centre_y())));
    assert_eq!(
        screen.click(&inventory, Button::Left, false),
        Some(Intent::Craft { index, times: 1 })
    );
    assert_eq!(
        screen.click(&inventory, Button::Right, false),
        Some(Intent::Craft {
            index,
            times: CRAFT_MANY
        }),
        "a right click on a recipe should make as many as it can"
    );
}

/// **The header band holds a title and the way to the journal, and
/// nothing in it asks the server for anything.**
///
/// What is left of `the_tidy_button_is_reachable_and_only_tidies`,
/// and it is the opposite assertion: that test said the button did
/// not cover a slot, and the property now is that no click in the
/// band reaches a slot, a recipe or a tab. The one thing pressed up
/// there is RECIPES or MAP (`journal_button_rect`), which turns to a
/// page of the journal and tells the server nothing -- and a click
/// anywhere else in the band is nothing at all.
#[test]
fn nothing_in_the_header_band_asks_the_server_for_anything() {
    let inventory = stocked();
    for touch in [false, true] {
        widgets::with_touch(touch, || {
            // The page's part of the panel: the band runs from the
            // rail to the frame, and the rail beside it is the one
            // place up there that is pressed -- on purpose, and
            // checked by `every_tab_is_clicked_where_it_is_drawn_and_on_nothing_else`.
            let panel = page_rect();
            // Inside the frame, because a point exactly on the
            // panel's edge is outside it and closes the screen --
            // which is the tap-off-the-panel gesture doing its job
            // rather than anything in the band answering.
            let band = Rect::new(
                panel.x0 + widgets::PANEL_BORDER,
                panel.y1 - header_height(),
                panel.x1 - widgets::PANEL_BORDER,
                panel.y1 - widgets::PANEL_BORDER,
            );
            // Across the whole width of it, because the button stood
            // at the right end and the title at the left, and a
            // control that comes back will come back in one of them.
            for step in 0..=20 {
                let x = band.x0 + band.width() * step as f32 / 20.0;
                let at = (x, band.centre_y());
                assert_eq!(tab_at(at), None, "a tab has climbed into the title band");
                assert_eq!(slot_place_at(at), None, "a slot is under the title");
                assert_eq!(recipe_at(at, 0, &inventory), None, "a recipe is under the title");
                let mut screen = InventoryScreen::new();
                screen.open = true;
                screen.set_cursor(Some(at));
                assert_eq!(
                    screen.click(&inventory, Button::Left, false),
                    journal_button_at(at, primitive_shared::trail::carries_map(&inventory)).map(Intent::Journal),
                    "a click at {at:?} in the title band asked for something other than a page of the journal",
                );
            }
        });
    }
}


// ---- RECIPES and MAP in the title band ----

/// The windows the journal's buttons are measured on: a desktop, and
/// the two phones the owner plays on, each with the pointer it has.
const JOURNAL_WINDOWS: [(&str, f32, bool); 3] = [
    ("1920x1080 desktop", 1920.0 / 1080.0, false),
    ("1280x720 phone", 1280.0 / 720.0, true),
    ("2400x1080 phone", 2400.0 / 1080.0, true),
];

/// Every interface size the setting offers, and past it.
const JOURNAL_SIZES: [f32; 7] = [0.75, 1.0, 1.25, 1.5, 2.0, 2.5, 4.0];

/// Runs `body` on each window and size with the pack laid out for it,
/// handing it the window's name, its layout and the pack's growth.
fn on_every_window(mut body: impl FnMut(&str, widgets::Layout, f32)) {
    for (name, aspect, touch) in JOURNAL_WINDOWS {
        widgets::pretend_touch(Some(touch));
        for size in JOURNAL_SIZES {
            let layout = widgets::Layout::for_screen(aspect, size);
            lay_out_for(layout);
            body(&format!("{name} at {size}"), layout, grow_by(layout));
        }
    }
    widgets::pretend_touch(None);
}

fn with_a_map() -> Inventory {
    let mut pack = Inventory::new();
    pack.put_in_slot(7, primitive_shared::inventory::Stack::new(primitive_shared::types::BLOCK_MAP, 1));
    pack
}

/// **RECIPES and MAP are pressed where they are drawn**, on a desktop
/// and on both phones at every interface size: the rectangle the build
/// placed (what the interface editor outlines) is the one the hit test
/// answers for, and a press at its middle -- grown onto the glass the
/// way the frame grows the pack, and read back the way the frame reads
/// a finger -- asks for that page and nothing else.
#[test]
fn the_book_and_the_map_are_pressed_where_they_are_drawn_on_every_window() {
    let font = FontAtlas::for_size(32, 1_000);
    let layers = FaceLayers::empty_for_test();
    on_every_window(|name, layout, scale| {
        for pack in [Inventory::new(), with_a_map()] {
            let carries = primitive_shared::trail::carries_map(&pack);
            let mut screen = InventoryScreen::new();
            screen.open = true;
            let (_, placed) = crate::ui::style::while_recording_places(|| screen.build(font, &layers, &pack, 1.0, Language::English));
            for page in JOURNAL_PAGES {
                let Some(rect) = journal_button_rect(page, carries) else { continue };
                let id = format!("inventory.{}", journal_button_id(page));
                let drawn = placed.iter().find(|p| p.id == id).unwrap_or_else(|| panic!("{name}: {id} was not placed by the build"));
                assert_eq!(drawn.at, Some(rect), "{name}: {id} is drawn somewhere other than where it is pressed");
                let on_glass = (rect.centre_x() * scale, rect.centre_y() * scale);
                screen.set_cursor(Some(layout.hit(on_glass, scale)));
                assert_eq!(
                    screen.click(&pack, Button::Left, false),
                    Some(Intent::Journal(page)),
                    "{name}: a press on the middle of {id} did not ask for its page",
                );
            }
        }
    });
}

/// **On glass both buttons are a finger, both ways**, at every interface
/// size, in the authored units and as drawn -- the measure the rail's
/// tabs are held to. A desktop's are the title's own height.
#[test]
fn on_glass_the_book_and_the_map_are_at_least_a_finger_both_ways() {
    const SLACK: f32 = 1e-4;
    on_every_window(|name, _, drawn| {
        if !widgets::touch_layout() {
            return;
        }
        for page in JOURNAL_PAGES {
            let Some(rect) = journal_button_rect(page, true) else { continue };
            for (side, across) in [("tall", rect.height()), ("wide", rect.width())] {
                assert!(
                    across >= widgets::FINGER_SIDE - SLACK && across * drawn >= widgets::FINGER_SIDE - SLACK,
                    "{name}: {page:?} is {across:.3} {side}, under a finger of {:.3}",
                    widgets::FINGER_SIDE,
                );
            }
        }
    });
}

/// **MAP is there only with a map in the pack, and RECIPES always** --
/// and RECIPES does not move when MAP arrives, because the one that is
/// always there is the one a thumb learns.
#[test]
fn map_is_offered_only_with_a_map_and_recipes_always_in_the_same_place() {
    use crate::ui::journal::Tab;
    on_every_window(|name, _, _| {
        assert_eq!(journal_button_rect(Tab::Map, false), None, "{name}: MAP offered with no map to open");
        let alone = journal_button_rect(Tab::Recipes, false).unwrap_or_else(|| panic!("{name}: no RECIPES without a map"));
        assert!(journal_button_rect(Tab::Map, true).is_some(), "{name}: a map in the pack and no MAP");
        assert_eq!(journal_button_rect(Tab::Recipes, true), Some(alone), "{name}: RECIPES moved when MAP arrived");
        assert_eq!(journal_button_rect(Tab::Give, true), None, "{name}: the pack offers the operator's page");
        // ...and with no map, the place MAP would stand is nothing to
        // press: it falls through to whatever is under it.
        let map_place = Rect::new(alone.x0 - 0.05, alone.y0, alone.x0 - 0.01, alone.y1);
        assert_eq!(journal_button_at((map_place.centre_x(), map_place.centre_y()), false), None, "{name}: a hidden MAP still pressed");
    });
}

/// **The buttons stand in the title band, clear of the title and of
/// each other**, in every language, on both rails: inside the page's
/// part of the panel and its frame, above the rule, and right of where
/// the longest title any language writes there ends.
#[test]
fn the_book_and_the_map_stay_in_the_title_band_clear_of_the_title() {
    use crate::ui::journal::Tab as Page;
    on_every_window(|name, _, _| {
        let page = page_rect();
        let band_floor = page.y1 - header_height() + widgets::RULE_THICKNESS;
        let recipes = journal_button_rect(Page::Recipes, true).expect("RECIPES");
        let map = journal_button_rect(Page::Map, true).expect("MAP");
        assert!(map.x1 <= recipes.x0, "{name}: MAP and RECIPES overlap");
        for rect in [recipes, map] {
            assert!(
                rect.x1 <= page.x1 - widgets::PANEL_BORDER + 1e-5
                    && rect.y1 <= page.y1 - widgets::PANEL_BORDER + 1e-5
                    && rect.y0 >= band_floor - 1e-5,
                "{name}: {rect:?} is out of the title band",
            );
        }
        let longest = Language::ALL
            .iter()
            .flat_map(|language| {
                [Msg::Inventory].into_iter().chain(ALL_TABS.map(Tab::label)).map(move |msg| language.text(msg))
            })
            .map(|text| widgets::measure(text, widgets::title_scale()))
            .fold(0.0, f32::max);
        let title_end = page.x0 + widgets::PANEL_BORDER + 0.008 + longest;
        assert!(title_end < map.x0, "{name}: the longest title ends at {title_end:.3}, over MAP at {:.3}", map.x0);
    });
}

/// **The finger-deep band costs a phone none of the pack**: on both
/// phones, at every interface size, the pack is still drawn at the
/// growth every centred screen shares -- not shrunk to fit -- and its
/// height is still not the one that growth is measured by (a chest's
/// is). If either went red, the band would be taking the room the
/// tidy button's band once took. See [`header_height`].
#[test]
fn the_journal_buttons_cost_a_phone_none_of_the_pack() {
    on_every_window(|name, layout, scale| {
        if !widgets::touch_layout() {
            return;
        }
        assert!(
            (scale - widgets::screen_growth(layout)).abs() < 1e-5,
            "{name}: the pack is drawn at {scale:.3}, under the shared {:.3}",
            widgets::screen_growth(layout),
        );
        assert!(
            content_extent().1 <= crate::ui::chest_screen::chest_extent().1,
            "{name}: the pack's height ({:.3}) is what every screen's growth is measured by now",
            content_extent().1,
        );
    });
}

/// **A press on RECIPES with a stack in hand puts the stack back**:
/// the pack shuts for the book, and a gesture whose source is on a
/// screen that is not up is a gesture that finishes somewhere unseen.
#[test]
fn pressing_recipes_with_a_stack_in_hand_puts_the_stack_back() {
    let pack = stocked();
    let mut screen = InventoryScreen::new();
    screen.open = true;
    click_slot(&mut screen, &pack, 0);
    assert!(screen.held().is_some());
    let rect = journal_button_rect(crate::ui::journal::Tab::Recipes, false).expect("RECIPES");
    screen.set_cursor(Some((rect.centre_x(), rect.centre_y())));
    assert_eq!(screen.click(&pack, Button::Left, false), Some(Intent::Journal(crate::ui::journal::Tab::Recipes)));
    assert_eq!(screen.held(), None, "the stack stayed in hand across the book");
}

#[test]
fn closing_mid_move_forgets_the_pick_up() {
    let mut screen = InventoryScreen::new();
    let inventory = stocked();
    screen.open = true;
    click_slot(&mut screen, &inventory, 0);
    screen.close();
    assert_eq!(screen.held(), None);
}

#[test]
fn a_closed_screen_draws_nothing() {
    let screen = InventoryScreen::new();
    let inventory = stocked();
    assert!(screen
        .build(
            FontAtlas::for_test(),
            &FaceLayers::empty_for_test(),
            &inventory,
            1.0,
            Language::English,
        )
        .is_empty());
}

/// Draws the screen to a PNG, for looking at.
///
/// Not a check -- it asserts nothing. It exists because the only
/// other way to see this screen is to build the client, start a
/// world and press I, and a layout is the kind of thing that has to
/// be *looked* at: text over text, a column off its grid and a
/// number in the wrong corner all pass every assertion in this file.
///
/// ```text
/// cargo test -p primitive_client --lib -- --ignored dump
/// ```
///
/// Writes `inventory_screen.png` into `target/` (or `$PRIMITIVE_UI_DUMP`).
/// Block icons have no textures here, so they come out as flat
/// squares; everything else -- panels, borders, glyphs -- is exactly
/// what the game draws.
///
/// `PRIMITIVE_UI_TAB=health|pack|rucksack` picks the page. The
/// rucksack page comes with a rucksack on, because there is no other
/// state it exists in.
#[test]
#[ignore = "diagnostic: writes a picture of the screen"]
fn dump_the_screen_to_a_png() {
    const WIDTH: u32 = 1600;
    const HEIGHT: u32 = 900;

    let mut screen = InventoryScreen::new();
    screen.open = true;
    let page = std::env::var("PRIMITIVE_UI_TAB").unwrap_or_default();
    screen.set_tab(match page.as_str() {
        "health" => Tab::Health,
        "rucksack" => Tab::Backpack,
        _ => Tab::Pack,
    });
    let mut inventory = stocked();
    inventory.add(primitive_shared::types::BLOCK_LOG, 12);
    inventory.add(primitive_shared::types::BLOCK_COBBLESTONE, MAX_STACK);
    inventory.add(primitive_shared::types::BLOCK_LEAVES, 30);
    inventory.add(primitive_shared::types::BLOCK_SAND, 7);
    // Two states, because the overlays are the parts most likely to
    // land somewhere silly: the tooltip under the pointer, and the
    // stack riding it once something has been picked up.
    let carrying = std::env::var("PRIMITIVE_UI_HELD").is_ok();
    let over_recipe = std::env::var("PRIMITIVE_UI_RECIPE").is_ok();
    screen.set_cursor(Some(centre_of(3)));
    if over_recipe {
        let row = recipe_rect(4, 0); // turf: two different ingredients
        screen.set_cursor(Some((row.centre_x(), row.centre_y())));
    }
    if carrying {
        screen.click(&inventory, Button::Left, false);
        let over = slot_rect(HOTBAR_SLOTS + 4);
        screen.set_cursor(Some((over.centre_x(), over.centre_y())));
    }
    let mut worn = primitive_shared::inventory::Equipment::new();
    if screen.tab() == Tab::Backpack {
        inventory.open_backpack();
        worn.wear(primitive_shared::inventory::Stack::new(
            primitive_shared::types::BLOCK_RUCKSACK,
            1,
        ));
        inventory.put_in_slot(
            primitive_shared::inventory::BACKPACK_RANGE.start,
            primitive_shared::inventory::Stack::new(primitive_shared::types::BLOCK_FLINT, 9),
        );
    }
    // Something wrong with the body, so the health page's right-hand
    // column has something in it -- a page of "no wounds" cannot show
    // whether a list of them fits.
    let mut hurt = Injuries::default();
    hurt.inflict(Part::LeftArm, primitive_shared::injury::Kind::Cut, 0.7);
    hurt.inflict(Part::RightLeg, primitive_shared::injury::Kind::Fracture, 0.5);
    let vitals = Vitals {
        detailed: false,
        health: 0.62,
        nourishment: 0.41,
        stamina: 0.72,
        body: crate::ui::hud::BodyGauges {
            hydration: 0.28,
            fatigue: 0.66,
            wetness: 0.5,
            grime: 0.7,
            recovery: 0.74,
            diet_groups: 2,
            ..crate::ui::hud::BodyGauges::default()
        },
    };
    let mut vertices = Vec::new();
    screen.build_into(
        FontAtlas::for_test(),
        &FaceLayers::empty_for_test(),
        &inventory,
        &worn,
        &hurt,
        &vitals,
        crate::ui::ladder_screen::Learning::nothing_yet(),
        Language::English,
        &mut vertices,
    );

    let path = std::env::var("PRIMITIVE_UI_DUMP")
        .unwrap_or_else(|_| "target/inventory_screen.png".to_string());
    widgets::dump_to_png(&vertices, WIDTH, HEIGHT, &path);
    println!("wrote {path}");
}

// ---- the three tabs ----

/// A pack with a rucksack on its back and its ten extra squares
/// open, which is the only state the third tab exists in.
fn with_a_rucksack() -> (Inventory, primitive_shared::inventory::Equipment) {
    let mut pack = stocked();
    pack.open_backpack();
    let mut worn = primitive_shared::inventory::Equipment::new();
    assert!(
        worn.wear(primitive_shared::inventory::Stack::new(
            primitive_shared::types::BLOCK_RUCKSACK,
            1
        ))
        .is_none(),
        "a rucksack would not go on"
    );
    (pack, worn)
}

/// The pack the layout guards are run against: **the content that
/// breaks layouts, not the content a tidy player has.**
///
/// Every square full, counts in three digits, the longest item names
/// either alphabet owns, a rucksack worn and its ten squares full
/// too. `stocked()` is five stones and three dirt, and every guard
/// below used to be checked against it -- so the readout under the
/// belt said `12 kg` where a real pack says `8420 кг при себе
/// скорость 15%`, and a line that runs off the panel only when the
/// pack is full is a line that runs off the panel.
///
/// Deliberately the same shape as `snapshot::a_stuffed_pack`, which
/// is what the PNGs are taken of: a guard and a picture that
/// disagree about the fixture are a guard and a picture that cannot
/// be read against each other.
fn a_stuffed_pack() -> (Inventory, primitive_shared::inventory::Equipment) {
    use primitive_shared::inventory::Stack;
    use primitive_shared::types::*;
    let (mut pack, mut worn) = with_a_rucksack();
    pack.put_in_slot(5, Stack::new(BLOCK_BRICK_COURSES, 999));
    pack.put_in_slot(7, Stack::new(BLOCK_PEGGED_BIRCH_PLANKS, 640));
    pack.put_in_slot(8, Stack::worn(BLOCK_COPPER_PICKAXE, 1, 3));
    let filler = [
        BLOCK_COBBLESTONE, BLOCK_LOG, BLOCK_PLANKS, BLOCK_COAL, BLOCK_CLAY,
        BLOCK_FLINT, BLOCK_STICK, BLOCK_COPPER_ORE, BLOCK_SAND, BLOCK_VESSEL,
    ];
    for slot in 0..SLOTS {
        if pack.slots()[slot].is_none() {
            pack.put_in_slot(
                slot,
                Stack::new(filler[slot % filler.len()], 100 + (slot as u32 * 37) % 800),
            );
        }
    }
    for square in 0..BACKPACK_SLOTS {
        pack.put_in_slot(
            SLOTS + square,
            Stack::new(filler[square % filler.len()], 7 + square as u32 * 61),
        );
    }
    // Something on every body square as well: an empty one draws a
    // ghost and no wear bar, and a square that draws nothing is a
    // square a layout mistake hides in.
    worn.wear(Stack::new(BLOCK_WOOL_TUNIC, 1));
    worn.wear(Stack::new(BLOCK_LEATHER_CAP, 1));
    (pack, worn)
}

// ---- the type scale, and text that stays out of the way ----
//
// The player's two complaints about these screens were one sentence
// -- "в инвентаре текст заходит на элементы, и то слишком крупный,
// то наоборот" -- and they are two properties: nothing is written
// over anything, and the same kind of thing is the same size
// everywhere. Both were true only as far as somebody had last
// looked at a PNG. These are the three tests that hold them.

/// One page of the pack as it was actually drawn: what was written
/// on it and what furniture was put down under it.
///
/// **A struct rather than the four-tuple this used to be**, which
/// had grown a `#[allow(clippy::type_complexity)]` over it and was
/// about to grow a fifth member. The fifth member is the one that
/// matters: the same page is a different layout under a finger, and
/// every guard below used to be checked on a desktop only.
struct Page {
    tab: Tab,
    language: Language,
    /// Whether this page was laid out for a finger.
    touch: bool,
    /// Which rail it was laid out with: every guard runs on both,
    /// because the bare rail is a different panel and a different
    /// page left edge.
    rail: Rail,
    /// **The panel as it was while this page was drawn**, and the
    /// controls with it. Not `panel_rect()` asked again at assertion
    /// time: the panel is a different height under a finger, so a
    /// guard that measured a phone's page against a desktop's panel
    /// would report the title hanging off the top of a screen it is
    /// comfortably inside -- which is exactly what the first run of
    /// `nothing_on_the_pack_is_drawn_outside_the_panel` did.
    panel: Rect,
    controls: Vec<Rect>,
    lines: Vec<crate::ui::widgets::Written>,
    furniture: Vec<crate::ui::widgets::Placed>,
}

impl Page {
    /// What a failure says it was looking at.
    fn where_(&self) -> String {
        format!(
            "{:?}/{:?}/{}/{:?}",
            self.tab,
            self.language,
            if self.touch { "phone" } else { "desktop" },
            self.rail,
        )
    }

    /// Every rule scored on this page.
    fn rules(&self) -> impl Iterator<Item = Rect> + '_ {
        self.furniture
            .iter()
            .filter(|p| p.what == crate::ui::widgets::Furniture::Rule)
            .map(|p| p.rect)
    }

    /// Every cell of every grid on it.
    fn cells(&self) -> impl Iterator<Item = Rect> + '_ {
        self.furniture
            .iter()
            .filter(|p| p.what == crate::ui::widgets::Furniture::Cell)
            .map(|p| p.rect)
    }
}

/// Every page of the pack, in every language, on both kinds of
/// pointer, with a pack that is full and named at its longest.
///
/// **Both kinds of pointer is the widening this pass is about.** The
/// pack is authored in one space and scaled, so INTERFACE SIZE
/// cannot move one thing past another -- but `widgets::tappable`
/// can, and did: the tab strip and the header band are two of the
/// three things on this screen whose height depends on what is
/// pointing at them, and on a phone the header was twice the desktop
/// one. Every guard under here now runs over `[false, true]`, which
/// is the whole of the difference between the two layouts.
fn every_page_drawn() -> Vec<Page> {
    let (pack, worn) = a_stuffed_pack();
    let mut hurt = Injuries::default();
    hurt.inflict(Part::LeftArm, primitive_shared::injury::Kind::Cut, 0.8);
    hurt.inflict(Part::RightLeg, primitive_shared::injury::Kind::Fracture, 0.9);
    let vitals = Vitals {
        detailed: false,
        health: 0.34,
        nourishment: 0.22,
        stamina: 0.61,
        body: crate::ui::hud::BodyGauges {
            hydration: 0.45,
            fatigue: 0.82,
            wetness: 0.5,
            grime: 0.65,
            recovery: 0.72,
            diet_groups: 2,
            ..crate::ui::hud::BodyGauges::default()
        },
    };
    let mut pages = Vec::new();
    for (shape, touch) in [Rail::Worded, Rail::Bare]
        .into_iter()
        .flat_map(|shape| [(shape, false), (shape, true)])
    {
        under(shape, || crate::ui::widgets::with_touch(touch, || {
            for &language in Language::ALL {
                for tab in ALL_TABS {
                    let mut screen = InventoryScreen::new();
                    screen.open = true;
                    screen.sync(&pack);
                    screen.set_tab(tab);
                    // **No cursor.** The tooltip and the stack in
                    // hand are drawn *at* the pointer and are meant
                    // to cover what is under them; a test that
                    // counted those as overlaps would be a test
                    // nobody could make pass.
                    //
                    // **With the skin on**, because the lip is the
                    // picture's and a screen drawn without one has
                    // no lip to climb.
                    let ((_, lines), furniture) =
                        crate::ui::widgets::while_recording_furniture(|| {
                            crate::ui::widgets::while_recording_text(|| {
                                crate::ui::widgets::with_skin(1, || {
                                    let mut out = Vec::new();
                                    screen.build_into(
                                        FontAtlas::for_test(),
                                        &FaceLayers::empty_for_test(),
                                        &pack,
                                        &worn,
                                        &hurt,
                                        &vitals,
                                        crate::ui::ladder_screen::Learning::nothing_yet(),
                                        language,
                                        &mut out,
                                    );
                                })
                            })
                        });
                    // A recorder that answered nothing would make
                    // every check below pass by drawing nothing,
                    // which is the one way a layout test can lie.
                    assert!(
                        !lines.is_empty(),
                        "{tab:?}/{language:?} wrote nothing at all"
                    );
                    pages.push(Page {
                        tab,
                        language,
                        touch,
                        rail: shape,
                        panel: panel_rect(),
                        controls: pack_controls(),
                        lines,
                        furniture,
                    });
                }
            }
        }));
    }
    // The same, for the furniture: only the grids have cells, so it
    // is asked across the pages rather than on each.
    assert!(
        pages.iter().any(|page| !page.furniture.is_empty()),
        "the recorder saw no cells on any page of the pack",
    );
    pages
}

/// **No reading on the body page is written through the bar beside
/// it**, in any of the four languages.
///
/// The column used to be a written-down 0.50 whose comment said it
/// had been measured against Polish. It had been, once, at a size
/// the page no longer writes at: `roznorodnosc jedzenia` is 0.68
/// across at `size::body()`, so the Polish page drew its longest label
/// straight through the bar. A number somebody measured by hand is a
/// number that goes stale silently; this is what stops it.
#[test]
fn no_reading_on_the_body_page_is_written_through_the_bar_beside_it() {
    for page in every_page_drawn() {
        if page.tab != Tab::Health {
            continue;
        }
        // The bars and the readings are drawn from the same
        // `label_width` the labels are, so the one thing worth
        // asserting is that no two lines on a row touch -- which
        // `no_two_lines_the_pack_writes_are_drawn_over_each_other`
        // already says. What this adds is the bar, which is not
        // text: every label has to end before the first bar starts.
        let bar_left = page
            .lines
            .iter()
            // A reading is a figure, or -- unless the numbers were
            // asked for -- one of the state words (`ui::words`).
            .filter(|line| {
                line.text.ends_with('%')
                    || crate::ui::words::VITAL_WORDS.iter().any(|&word| page.language.text(word) == line.text)
            })
            .map(|line| line.rect.x0)
            .fold(f32::INFINITY, f32::min);
        assert!(bar_left.is_finite(), "{}: the body page printed no readings", page.where_());
        let bar_left = bar_left - VITAL_BAR - 0.020;
        // Only the rows' own labels, which are the lines that begin
        // exactly at the column the marks leave -- the title and the
        // tabs are over this page too and neither is a row of it.
        let words_left = under(page.rail, || grid_left() - body_column_width())
            + VITAL_MARK
            + VITAL_MARK_GAP;
        for line in &page.lines {
            if (line.rect.x0 - words_left).abs() > 1e-4 {
                continue;
            }
            assert!(
                line.rect.x1 <= bar_left + 1e-4,
                "{}: {:?} reaches {} and the bars start at {bar_left}",
                page.where_(),
                line.text,
                line.rect.x1,
            );
        }
    }
}

/// **A label either sits wholly inside a slot or wholly clear of
/// every slot, and nothing straddles one.**
///
/// The two cases are the count stamped in a square's corner, which
/// belongs there, and everything else, which does not. What this
/// catches is the third case: a caption drawn across the top row of
/// the grid it names, or a heading whose last letters lie on the
/// first slot. That is what "текст заходит на элементы" is, and no
/// test the pack had could see it -- the vertex list says where a
/// glyph is, not which line it belongs to. See
/// `widgets::while_recording_text`.
#[test]
fn nothing_the_pack_writes_straddles_the_edge_of_a_slot() {
    // **Only the squares that page draws.** The body page and the
    // path page are pages of writing with no slot on them at all,
    // and measuring their text against a grid that is not there
    // would fail on `22%` sitting where a slot would have been.
    // On the rail the page was drawn with: the bare rail moves every
    // square of the pack a little to the left.
    let squares = || -> Vec<Rect> {
        (0..SLOTS)
            .map(slot_rect)
            .chain((0..primitive_shared::equipment::SLOTS).map(equipment_rect))
            .chain((0..visible_recipes()).map(|place| recipe_rect(place, 0)))
            .collect()
    };
    for page in every_page_drawn() {
        if matches!(page.tab, Tab::Health | Tab::Learn) {
            continue;
        }
        let squares = under(page.rail, squares);
        for line in &page.lines {
            for square in &squares {
                assert!(
                    !widgets::crossing(line.rect, *square, 0.0)
                        || widgets::holds(*square, line.rect, 1e-4),
                    "{}: {:?} is written across the edge of a slot \
                     ({:?} against {square:?})",
                    page.where_(),
                    line.text,
                    line.rect,
                );
            }
        }
    }
}

/// **No two lines are drawn on top of each other.**
///
/// The exception is a line drawn twice at the same place, which is a
/// shadow -- `hud::readout` and the slot counts both draw a dark
/// copy a pixel behind a bright one, and that is one line as far as
/// a reader is concerned.
///
/// This is the test that found `СОЗДАНИЕ` and `1-20 из 23` sharing a
/// row two hundredths and two sizes apart.
#[test]
fn no_two_lines_the_pack_writes_are_drawn_over_each_other() {
    for page in every_page_drawn() {
        for (i, a) in page.lines.iter().enumerate() {
            for b in &page.lines[i + 1..] {
                if a.text == b.text {
                    continue;
                }
                // A hair of tolerance: a glyph cell carries two rows
                // of descender space that most lines leave empty, so
                // two stacked lines touch by a pixel without either
                // of them being readable as over the other.
                let slack = crate::ui::widgets::PIXEL * 1.5;
                assert!(
                    !widgets::crossing(a.rect, b.rect, slack),
                    "{}: {:?} is drawn over {:?}",
                    page.where_(),
                    a.text,
                    b.text,
                );
            }
        }
    }
}

/// **Nothing the pack writes is drawn over the rule under its own
/// title.**
///
/// **The watchdog for the complaint this pass answers**, in the
/// player's words: "текст inventory не правильно лежит". It did. The
/// title band was 0.088 deep on a desktop, `panel_header` centred
/// the title in the whole of it, and the scored line along its floor
/// is four texels thick -- so the rule came up through the bottom
/// fifth of `ИНВЕНТАРЬ`, of `CHEST`, of `KILN`, of every title in
/// the game. Neither of the two guards above could see it: one
/// compares lines of text to each other and a rule is not text, and
/// the other compares text to *cells* and a rule is not a cell.
///
/// So `Painter::rule` records itself now (see
/// `widgets::Furniture::Rule`), the title is centred in the room
/// above its rule rather than in the band that contains it, and
/// `widgets::title_band()` is the depth that leaves such a room.
///
/// The ink, not the cell: a heading in capitals puts nothing in the
/// bottom two rows of its own box, and a rule two thirds of a pixel
/// into that emptiness is a rule nobody can see -- see
/// `widgets::descender_slack`.
#[test]
fn nothing_the_pack_writes_is_drawn_over_a_scored_rule() {
    let mut seen = 0;
    for page in every_page_drawn() {
        for rule in page.rules() {
            seen += 1;
            for line in &page.lines {
                let ink = Rect::new(
                    line.rect.x0,
                    line.rect.y0 + widgets::descender_slack(line.scale),
                    line.rect.x1,
                    line.rect.y1,
                );
                assert!(
                    !widgets::crossing(ink, rule, widgets::PIXEL * 0.25),
                    "{}: the rule at {rule:?} is drawn through {:?} at {:?}",
                    page.where_(),
                    line.text,
                    line.rect,
                );
            }
        }
    }
    // The pack scores exactly one rule -- the one under its title --
    // on every page, in every language, under either pointer, on
    // either rail. A
    // recorder that saw none would make the whole of the above pass
    // by looking at nothing.
    assert_eq!(
        seen,
        ALL_TABS.len() * Language::ALL.len() * 2 * 2,
        "the recorder did not see the rule under the title on every page",
    );
}

/// **Nothing on the pack is drawn outside the panel it belongs to.**
///
/// Every line of text and every control, against the panel less its
/// own stitched frame. "Не заезжало" is two failures and this is the
/// second one: a thing can be clear of everything else on the screen
/// and still be half printed on the border, which is where the tidy
/// button's top sixteen thousandths used to be and where a long word
/// in Polish is the next one to go.
///
/// The frame is [`widgets::PANEL_BORDER`] and not a margin somebody
/// picked, because the frame is what a thing is printed *on* when it
/// goes wrong.
#[test]
fn nothing_on_the_pack_is_drawn_outside_the_panel() {
    for page in every_page_drawn() {
        let panel = page.panel;
        let inside = Rect::new(
            panel.x0 + widgets::PANEL_BORDER,
            panel.y0 + widgets::PANEL_BORDER,
            panel.x1 - widgets::PANEL_BORDER,
            panel.y1 - widgets::PANEL_BORDER,
        );
        for line in &page.lines {
            // Down the page only the ink is measured, for
            // `descender_slack`'s reason; across, the box is the ink.
            let ink = Rect::new(
                line.rect.x0,
                line.rect.y0 + widgets::descender_slack(line.scale),
                line.rect.x1,
                line.rect.y1,
            );
            assert!(
                widgets::holds(inside, ink, widgets::PIXEL * 0.5),
                "{}: {:?} at {:?} is drawn outside the panel {inside:?}",
                page.where_(),
                line.text,
                line.rect,
            );
        }
        for (index, control) in page.controls.iter().enumerate() {
            assert!(
                widgets::holds(inside, *control, 1e-4),
                "{}: control {index} at {control:?} is drawn outside the panel {inside:?}",
                page.where_(),
            );
        }
        // ...and every cell of every grid, which is the furniture
        // the pages are mostly made of.
        for cell in page.cells() {
            assert!(
                widgets::holds(inside, cell, 1e-4),
                "{}: a cell at {cell:?} is drawn outside the panel {inside:?}",
                page.where_(),
            );
        }
        // **And no control stands on a scored line.** The other
        // half of the tidy button's mistake: it was a finger tall
        // in a band that held a title and a rule, so its foot came
        // down across the rule and the line stopped halfway over
        // the panel. A control that is over a boundary is a control
        // the eye reads as belonging to the wrong side of it.
        for rule in page.rules() {
            for (index, control) in page.controls.iter().enumerate() {
                assert!(
                    !widgets::crossing(*control, rule, 1e-4),
                    "{}: control {index} at {control:?} stands on the rule at {rule:?}",
                    page.where_(),
                );
            }
        }
    }
}

/// Every control the pack screen has, in one list.
///
/// Four tabs, and that is now the whole of it. The list is written
/// out rather than recorded, because a control is a thing that is
/// *hit-tested* and the rectangle that matters is the one the hit
/// test uses -- which is exactly the pair this interface's rule is
/// about (see the note over `tab_rect`).
fn pack_controls() -> Vec<Rect> {
    (0..ALL_TABS.len()).map(tab_rect).collect()
}

/// **No control on the pack stands on another, on a slot, on a
/// recipe, or in the title band.**
///
/// The generalisation of `the_tidy_button_is_reachable_and_only_tidies`,
/// which asked this of one button. Controls are hit-tested in an
/// order, so one drawn over another is one the player cannot press
/// however carefully they aim -- and the interface looks completely
/// right while it happens.
#[test]
fn no_control_on_the_pack_is_drawn_over_anything_else() {
    let pack = stocked();
    for touch in [false, true] {
        widgets::with_touch(touch, || {
            let where_ = if touch { "phone" } else { "desktop" };
            let controls = pack_controls();
            for (i, a) in controls.iter().enumerate() {
                for b in &controls[i + 1..] {
                    assert!(
                        !widgets::crossing(*a, *b, 1e-4),
                        "{where_}: two controls are drawn over each other, \
                         {a:?} and {b:?}",
                    );
                }
                for slot in 0..SLOTS {
                    assert!(
                        !widgets::crossing(*a, slot_rect(slot), 1e-4),
                        "{where_}: a control covers slot {slot}",
                    );
                }
                for part in 0..primitive_shared::equipment::SLOTS {
                    assert!(
                        !widgets::crossing(*a, equipment_rect(part), 1e-4),
                        "{where_}: a control covers body square {part}",
                    );
                }
                for place in 0..visible_recipes().min(RECIPES_LEN) {
                    assert!(
                        !widgets::crossing(*a, recipe_rect(place, 0), 1e-4),
                        "{where_}: a control covers recipe cell {place}",
                    );
                }
                // ...and it answers where it is drawn, which is the
                // other half of a control being in the right place.
                let centre = (a.centre_x(), a.centre_y());
                assert_eq!(slot_place_at(centre), None, "{where_}: a slot is under a control");
                assert_eq!(
                    recipe_at(centre, 0, &pack),
                    None,
                    "{where_}: a recipe is under a control",
                );
            }
        });
    }
}

/// **Nothing written on this screen straddles the edge of a slot.**
///
/// The watchdog for the complaint that started this pass: "the text
/// climbs onto the strips". A stack count belongs in the floor of
/// its own cell; a caption belongs beside the grid. What neither may
/// be is *half on the lip* -- a number with its last digit over the
/// raised edge of the square it is counting, which is what every
/// count in the game was doing since the cells became pictures and
/// the screens went on insetting by the old flat `BEVEL`.
///
/// The rule is deliberately about straddling rather than about
/// touching: a line inside [`widgets::cell_inner`] is where a count
/// is supposed to be, and a line entirely outside the cell is a
/// caption minding its own business. Anything else is the bug.
///
/// Checked in every language, on every tab and under either pointer,
/// because the words that overflow are never the English ones.
#[test]
fn nothing_written_on_the_pack_sits_on_the_edge_of_a_slot() {
    for page in every_page_drawn() {
        for cell in page.cells() {
            let inner = widgets::cell_inner(cell);
            for line in &page.lines {
                if !widgets::crossing(line.rect, cell, 0.0) {
                    continue;
                }
                // A tenth of a font pixel of slack, which is the
                // rounding two different ways of adding the same
                // margins come to -- not enough to hide a digit.
                // **Slack down the page is the descender rows, and
                // sideways it is a rounding.** A line's box hangs
                // the whole nine-row cell below the top it was
                // given, and the bottom two of those rows are
                // descender space a count never puts ink in. Across
                // is where the overflows were, and across it stays
                // tight. The same pair the HUD's watchdog uses.
                let down = widgets::descender_slack(line.scale);
                let across = widgets::PIXEL * 0.1;
                let inside = line.rect.x0 >= inner.x0 - across
                    && line.rect.x1 <= inner.x1 + across
                    && line.rect.y0 >= inner.y0 - down
                    && line.rect.y1 <= inner.y1 + across;
                assert!(
                    inside,
                    "{}: {:?} at {:?} is on the edge of the slot {cell:?} \
                     (its floor is {inner:?})",
                    page.where_(),
                    line.text,
                    line.rect,
                );
            }
        }
    }
}

/// **Three digits fit a slot at `size::count()`, with room for the
/// shadow.**
///
/// What holds that number down. It used to be 0.72 with "and if it
/// does not fit, multiply by 0.8", so `128` was drawn visibly
/// smaller than the `12` in the square beside it. The largest stack
/// in the game is 128 and a jug holds under a thousand units, so
/// three digits is the whole of what has to fit -- and if a future
/// stack limit needs four, this is what will say so.
#[test]
fn a_three_digit_count_fits_a_slot_without_being_shrunk() {
    // **Against the picture's own floor and through the placement
    // the drawing uses**, neither of which this used to do: it
    // measured a margin of its own against the flat bevel, so it
    // went on passing while the player was looking at a digit
    // sitting on the lip of the slot.
    let cell = Rect::new(0.0, 0.0, CELL, CELL);
    let inner = widgets::cell_inner(cell);
    // The widest three digits this font has, rather than "128":
    // every digit in it is the same width, but saying so out loud is
    // what makes the assertion mean what it says.
    let widest = "888";
    let scale = widgets::size::count();
    let (x, y) = count_origin(cell, widest);
    // Both copies: the dark one is drawn down and to the right of
    // the bright one, so it is the one that reaches the lip first.
    let ink = widgets::ink_width(widest, scale);
    let cell_h = widgets::cell_height(scale);
    assert!(
        x >= inner.x0 && x + COUNT_SHADOW + ink <= inner.x1,
        "a three-digit count no longer fits the floor of a slot at size::count(): \
         {x}..{} against {}..{}",
        x + COUNT_SHADOW + ink,
        inner.x0,
        inner.x1,
    );
    assert!(
        y - COUNT_SHADOW - cell_h >= inner.y0 && y <= inner.y1,
        "a three-digit count no longer stands on the floor of a slot",
    );
    // A relation between two constants, so it is checked where
    // constants are: at compile time. As a runtime `assert!` clippy
    // rightly calls it an assertion with a constant value.
    const _: () = assert!(
        primitive_shared::inventory::MAX_STACK < 1000,
        "a stack of four digits: size::count() has to come down, or the corner has to grow",
    );
}

#[test]
fn every_tab_is_clicked_where_it_is_drawn_and_on_nothing_else() {
    // The interface is laid out in its own space and then scaled, so
    // a hit test written independently of the drawing is a strip
    // that looks right and answers in the wrong place. `tab_rect` is
    // what draws and `tab_at` is what answers, and this is the line
    // that says they are the same rectangles -- on both rails, and
    // through the growing the frame loop does: a window that gets the
    // bare rail is a window where the pack is drawn at its own size
    // rather than the shared one, and a click divided by the shared
    // one would land a tab away.
    for (shape, window) in [(Rail::Worded, 1920.0 / 1080.0), (Rail::Bare, 1.0)] {
        let layout = widgets::Layout::for_screen(window, 1.0);
        lay_out_for(layout);
        assert_eq!(rail(), shape, "a {window:.2} window did not get the {shape:?} rail");
        let growth = grow_by(layout);
        for index in 0..ALL_TABS.len() {
            let rect = tab_rect(index);
            // Where the frame loop draws its middle, and where a click
            // there comes back to.
            let drawn = (rect.centre_x() * growth, rect.centre_y() * growth);
            assert_eq!(
                tab_at(layout.hit(drawn, growth)),
                Some(index),
                "{shape:?}: tab {index} does not answer where it is drawn",
            );
        }
        tabs_answer_where_they_are_drawn();
    }
}

fn tabs_answer_where_they_are_drawn() {
    let (pack, _) = with_a_rucksack();
    for (index, tab) in ALL_TABS.iter().copied().enumerate() {
        let rect = tab_rect(index);
        let centre = (rect.centre_x(), rect.centre_y());
        assert_eq!(tab_at(centre), Some(index), "{tab:?} misses itself");
        // ...and the four corners just inside it, which is where a
        // thumb lands when it is aiming at the tab beside this one.
        for (x, y) in [
            (rect.x0 + 0.002, rect.y0 + 0.002),
            (rect.x1 - 0.002, rect.y0 + 0.002),
            (rect.x0 + 0.002, rect.y1 - 0.002),
            (rect.x1 - 0.002, rect.y1 - 0.002),
        ] {
            assert_eq!(tab_at((x, y)), Some(index), "{tab:?} misses its own corner");
        }

        let mut screen = InventoryScreen::new();
        screen.open = true;
        screen.set_cursor(Some(centre));
        assert_eq!(screen.click(&pack, Button::Left, false), None, "a tab asked the server for something");
        assert_eq!(screen.tab(), tab, "clicking {tab:?} turned to another page");
    }
    // Between two tabs, beside the rail, and well away from it, is
    // nothing.
    for index in 1..ALL_TABS.len() {
        let gap = (tab_rect(index).centre_x(), tab_rect(index).y1 + TAB_GAP / 2.0);
        assert_eq!(tab_at(gap), None, "the gap over tab {index} is a tab");
    }
    let beside = (content_left() - RAIL_GAP / 2.0, tab_rect(1).centre_y());
    assert_eq!(tab_at(beside), None, "the air between the rail and the page is a tab");
    assert_eq!(tab_at((0.0, -0.9)), None, "the bottom of the screen is a tab");
    // ...and no tab is drawn over a slot, a recipe, the figure or the
    // title band: everything a tab could be mistaken for is right of
    // the rail, and so is the page.
    for index in 0..ALL_TABS.len() {
        let rect = tab_rect(index);
        let centre = (rect.centre_x(), rect.centre_y());
        assert_eq!(slot_place_at(centre), None, "a tab sits on a slot");
        assert_eq!(recipe_at(centre, 0, &pack), None, "a tab sits on a recipe");
        assert_eq!(body_part_at(centre), None, "a tab sits on the figure");
        assert!(
            rect.x1 <= content_left() - RAIL_GAP + 1e-4,
            "tab {index} reaches into the page",
        );
    }
}

#[test]
fn the_rucksack_page_cannot_be_opened_without_a_rucksack() {
    // The squares do not exist when nothing is worn on the back (see
    // `Inventory::open_backpack`), so a page that showed them would
    // be a page of ten holes that swallow clicks.
    let bare = stocked();
    let rucksack = tab_rect(2);
    let mut screen = InventoryScreen::new();
    screen.open = true;
    screen.set_cursor(Some((rucksack.centre_x(), rucksack.centre_y())));
    assert_eq!(screen.click(&bare, Button::Left, false), None);
    assert_eq!(screen.tab(), Tab::Pack, "the rucksack page opened with no rucksack");

    let (worn, _) = with_a_rucksack();
    assert_eq!(screen.click(&worn, Button::Left, false), None);
    assert_eq!(screen.tab(), Tab::Backpack, "a worn rucksack still would not open its page");

    // ...and taking it off while the page is open puts the screen
    // back on the pack rather than leaving it on ten squares that
    // have stopped existing.
    screen.sync(&bare);
    assert_eq!(screen.tab(), Tab::Pack, "the page outlived the rucksack");
}

#[test]
fn the_rucksacks_squares_are_clicked_where_the_storage_row_is_drawn() {
    // The two slot pages are one grid with one row swapped
    // (`slot_in_place`). The belt has to mean the belt on both --
    // it is the row a player uses during play -- and the row above
    // it has to mean the rucksack on the page that says so.
    let (pack, _) = with_a_rucksack();
    let mut screen = InventoryScreen::new();
    screen.open = true;
    screen.set_tab(Tab::Backpack);
    for place in 0..HOTBAR_SLOTS {
        assert_eq!(slot_in_place(Tab::Backpack, place), Some(place), "the belt moved");
    }
    for place in HOTBAR_SLOTS..HOTBAR_SLOTS + primitive_shared::inventory::BACKPACK_SLOTS {
        let slot = slot_in_place(Tab::Backpack, place).expect("a place on the rucksack page with no square");
        assert!(
            primitive_shared::inventory::BACKPACK_RANGE.contains(&slot),
            "grid place {place} is not a rucksack square on the rucksack page"
        );
        // ...and it is reached by clicking exactly where it is drawn.
        let rect = slot_rect(place);
        screen.set_cursor(Some((rect.centre_x(), rect.centre_y())));
        assert_eq!(screen.hovered_slot(), Some(slot), "place {place} hit-tests to the wrong slot");
    }
    // Every rucksack square is reachable and no two share a place.
    let reached: std::collections::HashSet<usize> =
        (HOTBAR_SLOTS..SLOTS).filter_map(|p| slot_in_place(Tab::Backpack, p)).collect();
    assert_eq!(reached.len(), primitive_shared::inventory::BACKPACK_SLOTS);
    // ...and on the pack page the same places are the player's own.
    for place in 0..SLOTS {
        assert_eq!(slot_in_place(Tab::Pack, place), Some(place));
    }
    let _ = pack;
}

#[test]
fn a_note_never_covers_the_tabs_or_hangs_off_the_panel() {
    // The picture that earned this: a note about a beam, taken from
    // the top row of the recipe grid, drawn straight over the word
    // RUCKSACK. A tooltip explains a control; one that hides a
    // different control has cost more than it paid.
    //
    // Every corner of the content band is tried, and with a long
    // line as well as a short one -- the failure needs a note wide
    // or tall enough to be pushed somewhere, and a one-word note
    // fits wherever it is put. On both rails: the band starts right
    // of whichever one the window has.
    for shape in [Rail::Worded, Rail::Bare] {
        under(shape, a_note_stays_in_its_band);
    }
}

fn a_note_stays_in_its_band() {
    let bounds = note_bounds();
    let long = "Bronzowy hełm (stępiony) x1   1 kg";
    for text in ["oak", long] {
        for corner in [
            (bounds.x0, bounds.y0),
            (bounds.x1, bounds.y0),
            (bounds.x0, bounds.y1),
            (bounds.x1, bounds.y1),
            (bounds.centre_x(), bounds.y1),
        ] {
            let mut p = Painter::new(FontAtlas::for_test());
            hover_note(&mut p, corner, text, bounds);
            for v in p.into_vertices() {
                assert!(
                    v.position[0] >= bounds.x0 - 1e-3
                        && v.position[0] <= bounds.x1 + 1e-3
                        && v.position[1] >= bounds.y0 - 1e-3
                        && v.position[1] <= bounds.y1 + 1e-3,
                    "a note at {corner:?} put a vertex at {:?}, outside {bounds:?}",
                    v.position,
                );
            }
        }
    }
    // ...and the band it is held to really does stay clear of every
    // tab, which is the half of the fix a coordinate test cannot see
    // on its own. Beside them now rather than below them: the rail
    // runs the panel's whole height, so it is the band's left edge
    // that keeps a note off `ТЕЛО`.
    for index in 0..ALL_TABS.len() {
        assert!(
            !widgets::crossing(bounds, tab_rect(index), 1e-4),
            "the note band reaches over tab {index}",
        );
    }
}

/// **No word on the rail leaves its tab, in any language, on either
/// pointer** -- and none is lettered at the floor it would be forced
/// down to if it did not fit.
///
/// The rail is a finger wide and four languages have to live in it:
/// `RUCKSACK` is the longest single word, Simple English's `BAG ON YOUR
/// BACK` the longest label, and Polish and Russian bring their own.
/// `rail_label` picks one size for the whole rail from what fits; this
/// is the line that says it found one for every language, measured on
/// the same rectangles and pens the drawing uses (`tab_contents`).
#[test]
fn every_word_on_the_rail_fits_its_tab_in_every_language() {
    // The worded rail: the bare one has no words to fit, and names its
    // tabs in the heading and under the pointer instead (see
    // `a_bare_tab_is_named_in_the_heading_and_under_the_pointer`).
    for touch in [false, true] {
        under(Rail::Worded, || widgets::with_touch(touch, || {
            for &language in Language::ALL {
                let (scale, words) = rail_label(language);
                assert!(
                    scale > RAIL_TEXT_FLOOR,
                    "{language:?}: the rail came down to its floor, so some word does not fit",
                );
                for (index, lines) in words.iter().enumerate() {
                    let tab = tab_rect(index);
                    let room = Rect::new(
                        tab.x0 + RAIL_TEXT_PAD,
                        tab.y0 + RAIL_PAD_Y,
                        tab.x1 - RAIL_TEXT_PAD,
                        tab.y1 - RAIL_PAD_Y,
                    );
                    assert_eq!(
                        lines.join(" "),
                        language.text(ALL_TABS[index].label()),
                        "{language:?}: tab {index} lost a word to its wrapping",
                    );
                    let (icon, pens) = tab_contents(index, scale, lines);
                    assert!(widgets::holds(room, icon, 1e-4), "{language:?}: tab {index}'s picture leaves it");
                    for (line, (x, top)) in lines.iter().zip(pens) {
                        let ink = Rect::new(
                            x,
                            top - widgets::cell_height(scale),
                            x + widgets::ink_width(line, scale),
                            top,
                        );
                        assert!(
                            widgets::holds(room, ink, 1e-4),
                            "{language:?}/{}: {line:?} at {ink:?} leaves tab {index} ({room:?})",
                            if touch { "phone" } else { "desktop" },
                        );
                        assert!(
                            !widgets::crossing(ink, icon, 0.0),
                            "{language:?}: {line:?} is written over tab {index}'s picture",
                        );
                    }
                }
            }
        }));
    }
}

/// Every window a player might hold the pack in: a square, the
/// squarest monitor, 4:3, 16:10, 16:9, a phone and wider, at every
/// interface size the setting offers, under either pointer.
fn every_window() -> Vec<(f32, f32, bool)> {
    let mut windows = Vec::new();
    for touch in [false, true] {
        for aspect in [1.0, 1.25, 4.0 / 3.0, 1.6, 16.0 / 9.0, 2.0, 2712.0 / 1220.0, 2.4] {
            for size in [0.5, 0.75, 1.0, 1.25, 1.5, 1.65, 2.0, 2.5, 3.0, 4.0] {
                windows.push((aspect, size, touch));
            }
        }
    }
    windows
}

/// **On every window the rail is worded or bare, and whichever it is,
/// nothing leaves the glass, the panel or the rail.**
///
/// The worded rail exactly where the whole pack fits at the growth
/// every other screen is drawn at, and the pack at that growth there;
/// the bare one everywhere else, with the pack at the shared growth or
/// under it and never over; and the drawn pack on the glass in both.
#[test]
fn the_rail_is_worded_or_bare_on_every_window_and_nothing_leaves_it() {
    for (aspect, size, touch) in every_window() {
        widgets::with_touch(touch, || {
            let layout = widgets::Layout::for_screen(aspect, size);
            lay_out_for(layout);
            let shared = widgets::screen_growth(layout);
            let drawn = grow_by(layout);
            let (across, down) = extent();
            let at = format!("{aspect:.2} at {size} ({})", if touch { "phone" } else { "desktop" });
            match rail() {
                Rail::Worded => assert!(
                    (drawn - shared).abs() < 1e-5,
                    "{at}: a worded rail was drawn at {drawn}, not the shared {shared}",
                ),
                Rail::Bare => assert!(
                    !layout.holds(under(Rail::Worded, extent), shared) && drawn <= shared + 1e-5,
                    "{at}: the rail went bare on a window that holds the words",
                ),
            }
            assert!(
                across * drawn <= aspect + 1e-4 && down * drawn <= 1.0 + 1e-4,
                "{at}: the pack is drawn {:.3} by {:.3}, off the glass",
                across * drawn,
                down * drawn,
            );
            let (panel, rail) = (panel_rect(), rail_rect());
            assert!(widgets::holds(panel, rail, 1e-4), "{at}: the rail leaves the panel");
            for index in 0..ALL_TABS.len() {
                assert!(
                    widgets::holds(rail, tab_rect(index), 1e-4),
                    "{at}: tab {index} leaves the rail",
                );
            }
            assert!(
                rail.x1 + RAIL_GAP <= content_left() + 1e-4,
                "{at}: the rail runs into the page",
            );
        });
    }
}

/// **Dragging a window wider changes its rail at most once, from bare
/// to worded, and never back.**
///
/// The flicker this rules out is a rail that went worded, made the pack
/// wider, found it no longer fitted and went bare again -- a frame each
/// way for as long as the window sat on the line. `rail_for` is a pure
/// function of the window and the worded rail is chosen on a set of
/// widths that only grows, and this is the sweep that says so: every
/// interface size, the window's width in steps of a two-hundredth.
#[test]
fn a_window_that_widens_changes_its_rail_at_most_once() {
    for touch in [false, true] {
        widgets::with_touch(touch, || {
            for size in [0.5, 1.0, 1.5, 1.65, 2.0, 2.5, 3.0, 4.0] {
                let mut changes = 0;
                let mut last = rail_for(widgets::Layout::for_screen(1.0, size));
                for step in 0..=300 {
                    let aspect = 1.0 + step as f32 * 0.005;
                    let now = rail_for(widgets::Layout::for_screen(aspect, size));
                    if now != last {
                        assert_eq!(
                            (last, now),
                            (Rail::Bare, Rail::Worded),
                            "at {size} the rail went back to bare at {aspect:.3}",
                        );
                        changes += 1;
                        last = now;
                    }
                }
                assert!(changes <= 1, "at {size} the rail changed {changes} times");
                // ...and the same window twice is the same rail twice.
                let window = widgets::Layout::for_screen(1.6, size);
                assert_eq!(rail_for(window), rail_for(window));
            }
        });
    }
}

/// **A touch screen never draws the pack under its authored size.**
///
/// The one screen allowed under 1.0 is the pack (`grow_by`), and it is
/// allowed there because nothing it would shrink is a finger on a
/// desktop. A finger-floored tab stays a finger only while the pack is
/// drawn at least as big as it was authored, so this holds the
/// allowance to the windows no phone or tablet is: 4:3 and wider, the
/// squarest a tablet held sideways gets, at every interface size.
#[test]
fn a_touch_screen_never_draws_the_pack_under_its_authored_size() {
    widgets::as_a_phone(|| {
        for (aspect, size, _) in every_window() {
            if aspect < 4.0 / 3.0 - 1e-4 {
                continue;
            }
            let layout = widgets::Layout::for_screen(aspect, size);
            assert!(
                grow_by(layout) >= 1.0 - 1e-5,
                "a {aspect:.2} touch screen at {size} draws the pack at {}",
                grow_by(layout),
            );
        }
    });
}

/// **The rail does not change how big any other screen is drawn.**
///
/// The eight percent this fixes: every centred screen grows by one
/// number measured against the widest of them, and while the pack was
/// measured with its rail a chest on a 4:3 monitor came out smaller for
/// tabs it does not have. The shared number is measured without the
/// rail now, so it is one number whichever rail is laid out, and it is
/// the number the pack gave before it had one -- which is what keeps a
/// chest, a hearth and every station at the size they were.
#[test]
fn the_rail_does_not_change_how_big_any_other_screen_is() {
    let worded = under(Rail::Worded, widgets::screen_extent);
    let bare = under(Rail::Bare, widgets::screen_extent);
    assert!(
        (worded.0 - bare.0).abs() < 1e-5 && (worded.1 - bare.1).abs() < 1e-5,
        "the shared extent moves with the pack's rail: {worded:?} against {bare:?}",
    );
    // The pack without a rail: three columns and their gaps, the pad
    // either side -- the panel exactly as it was before the rail.
    let (grid_width, _) = grid_size();
    let bare_pack = (body_column_width() + grid_width + COLUMN_GAP + recipe_grid_width()) / 2.0
        + PANEL_PAD;
    for shape in [Rail::Worded, Rail::Bare] {
        let (across, _) = under(shape, content_extent);
        assert!(
            (across - bare_pack).abs() < 1e-5,
            "{shape:?}: the pack is measured {across} across for the others, not {bare_pack}",
        );
    }
    for (aspect, size, touch) in every_window() {
        widgets::with_touch(touch, || {
            let layout = widgets::Layout::for_screen(aspect, size);
            let worded = under(Rail::Worded, || widgets::screen_growth(layout));
            let bare = under(Rail::Bare, || widgets::screen_growth(layout));
            assert!(
                (worded - bare).abs() < 1e-4,
                "{aspect:.2} at {size}: the shared growth is {worded} on one rail and {bare} on the other",
            );
        });
    }
}

/// **A bare tab is named twice: in the heading, for the page that is
/// showing, and under the pointer, for the tab it is over.** See
/// `InventoryScreen::title` for why both.
#[test]
fn a_bare_tab_is_named_in_the_heading_and_under_the_pointer() {
    let (pack, worn) = with_a_rucksack();
    for &language in Language::ALL {
        for (showing, over) in [(Tab::Pack, 2), (Tab::Health, 3), (Tab::Learn, 0)] {
            let lines = under(Rail::Bare, || {
                let mut screen = InventoryScreen::new();
                screen.open = true;
                screen.sync(&pack);
                screen.set_tab(showing);
                let tab = tab_rect(over);
                screen.set_cursor(Some((tab.centre_x(), tab.centre_y())));
                let (_, lines) = crate::ui::widgets::while_recording_text(|| {
                    let mut out = Vec::new();
                    screen.build_into(
                        FontAtlas::for_test(),
                        &FaceLayers::empty_for_test(),
                        &pack,
                        &worn,
                        &Injuries::default(),
                        &Vitals::default(),
                        crate::ui::ladder_screen::Learning::nothing_yet(),
                        language,
                        &mut out,
                    );
                });
                lines
            });
            let said = |msg: Msg| lines.iter().any(|line| line.text == language.text(msg));
            assert!(said(showing.label()), "{language:?}: the heading does not name {showing:?}");
            assert!(
                said(ALL_TABS[over].label()),
                "{language:?}: nothing names tab {over} under the pointer",
            );
            // Simple English calls the pack page and the whole screen
            // the same thing, WHAT YOU CARRY, and that is not the
            // heading failing to change.
            assert!(
                !said(Msg::Inventory)
                    || language.text(Msg::Inventory) == language.text(showing.label())
                    || language.text(Msg::Inventory) == language.text(ALL_TABS[over].label()),
                "{language:?}: a bare rail still says INVENTORY over a page it does not name",
            );
        }
    }
    // ...and on a worded rail the heading is what it always was, and
    // no note repeats a word the tab already carries.
    let lines = under(Rail::Worded, || {
        let mut screen = InventoryScreen::new();
        screen.open = true;
        let tab = tab_rect(3);
        screen.set_cursor(Some((tab.centre_x(), tab.centre_y())));
        crate::ui::widgets::while_recording_text(|| {
            let mut out = Vec::new();
            screen.build_into(
                FontAtlas::for_test(),
                &FaceLayers::empty_for_test(),
                &pack,
                &worn,
                &Injuries::default(),
                &Vitals::default(),
                crate::ui::ladder_screen::Learning::nothing_yet(),
                Language::Russian,
                &mut out,
            );
        })
        .1
    });
    let path = Language::Russian.text(Msg::LadderTab);
    assert!(lines.iter().any(|line| line.text == Language::Russian.text(Msg::Inventory)));
    assert_eq!(
        lines.iter().filter(|line| line.text == path).count(),
        1,
        "a worded tab's name is written twice",
    );
}

#[test]
fn the_health_page_shows_every_vital_the_server_sends() {
    // **Every one, and the test is what makes that true.** The page
    // is a table (`health_page`) and a table is easy to add a row to
    // and easy to forget one from; so each reading is nudged on its
    // own and the page has to come out different. A reading the
    // table does not name draws the same pixels twice and fails
    // here.
    let mut screen = InventoryScreen::new();
    screen.open = true;
    screen.set_tab(Tab::Health);
    let pack = stocked();
    let worn = primitive_shared::inventory::Equipment::new();
    // Compared as bytes, because a vertex is a plain-old-data
    // struct for the GPU and has no `PartialEq` -- and adding one
    // for a test would be a trait on a hot type for the sake of an
    // assertion.
    let draw = |vitals: &Vitals| {
        let mut out = Vec::new();
        screen.build_into(
            FontAtlas::for_test(),
            &FaceLayers::empty_for_test(),
            &pack,
            &worn,
            &Injuries::default(),
            vitals,
            crate::ui::ladder_screen::Learning::nothing_yet(),
            Language::English,
            &mut out,
        );
        bytemuck::cast_slice::<_, u8>(&out).to_vec()
    };
    let calm = Vitals::default();
    let base = draw(&calm);
    assert!(!base.is_empty(), "the health page drew nothing at all");

    let changed: [(&str, Vitals); 9] = [
        ("health", Vitals { health: 0.31, ..calm }),
        ("food", Vitals { nourishment: 0.31, ..calm }),
        ("breath", Vitals { stamina: 0.31, ..calm }),
        ("water", Vitals { body: crate::ui::hud::BodyGauges { hydration: 0.31, ..calm.body }, ..calm }),
        ("tiredness", Vitals { body: crate::ui::hud::BodyGauges { fatigue: 0.31, ..calm.body }, ..calm }),
        (
            "warmth",
            Vitals {
                body: crate::ui::hud::BodyGauges {
                    temperature_c: primitive_shared::body::NEUTRAL_C - 9.0,
                    // What the server says the skin reads as, which is
                    // what the word is chosen by (`ui::words::warmth`).
                    comfort: primitive_shared::body::Comfort::of(primitive_shared::body::NEUTRAL_C - 9.0),
                    ..calm.body
                },
                ..calm
            },
        ),
        ("wetness", Vitals { body: crate::ui::hud::BodyGauges { wetness: 0.31, ..calm.body }, ..calm }),
        ("dirt", Vitals { body: crate::ui::hud::BodyGauges { grime: 0.31, ..calm.body }, ..calm }),
        ("diet", Vitals { body: crate::ui::hud::BodyGauges { diet_groups: 3, ..calm.body }, ..calm }),
    ];
    for (name, vitals) in changed {
        assert_ne!(draw(&vitals), base, "'{name}' is not on the health page");
    }
    // Comfort is the tenth and it is shown as what it *does* -- the
    // multiplier on how fast breath comes back -- never as the
    // hidden score itself. See the note on `health_page`.
    let uncomfortable = Vitals { body: crate::ui::hud::BodyGauges { recovery: 0.64, ..calm.body }, ..calm };
    assert_ne!(draw(&uncomfortable), base, "comfort's effect is not on the health page");

    // ...and so are the wounds, which arrive in their own message.
    let mut hurt = Injuries::default();
    hurt.inflict(Part::LeftArm, primitive_shared::injury::Kind::Cut, 0.8);
    let mut with_wounds = Vec::new();
    screen.build_into(
        FontAtlas::for_test(),
        &FaceLayers::empty_for_test(),
        &pack,
        &worn,
        &hurt,
        &calm,
        crate::ui::ladder_screen::Learning::nothing_yet(),
        Language::English,
        &mut with_wounds,
    );
    assert_ne!(
        bytemuck::cast_slice::<_, u8>(&with_wounds).to_vec(),
        base,
        "a cut arm is not on the health page"
    );
}

#[test]
fn the_health_page_has_no_slots_and_no_recipes_under_it() {
    // It is a different screen behind the same key, and the pages
    // under it are not drawn -- so a click that fell through to them
    // would move a stack the player cannot see.
    let mut screen = InventoryScreen::new();
    screen.open = true;
    screen.set_tab(Tab::Health);
    let pack = with_something_to_make();
    for probe in [centre_of(0), centre_of(HOTBAR_SLOTS)] {
        screen.set_cursor(Some(probe));
        assert_eq!(screen.hovered_slot(), None, "the health page hovers a slot");
        assert_eq!(screen.click(&pack, Button::Left, false), None, "a click on the health page asked for something");
        assert_eq!(screen.held(), None, "a click on the health page picked something up");
    }
}

#[test]
fn every_tab_and_every_vital_has_a_word_in_every_language() {
    // Four languages, and a missing line is an English word in the
    // middle of a Russian page -- see `lang::Language::text`, which
    // falls back rather than failing.
    for msg in [
        Msg::TabHealth,
        Msg::TabPack,
        Msg::TabBackpack,
        Msg::SlotBack,
        Msg::VitalHealth,
        Msg::VitalHunger,
        Msg::VitalThirst,
        Msg::VitalStamina,
        Msg::VitalTiredness,
        Msg::VitalWarmth,
        Msg::VitalWetness,
        Msg::VitalDirt,
        Msg::VitalDiet,
        Msg::VitalRecovery,
        Msg::VitalInjuries,
        Msg::NoBackpack,
    ] {
        let mut seen: Vec<&str> = Vec::new();
        for language in Language::ALL {
            let text = language.text(msg);
            assert!(!text.trim().is_empty(), "{msg:?} is blank in {language:?}");
            seen.push(text);
        }
        // Russian and Polish are different alphabets and different
        // languages; a line that is the same in both is a line
        // somebody forgot to translate.
        assert_ne!(
            language_of(&seen, Language::Russian),
            language_of(&seen, Language::Polish),
            "{msg:?} is the same in Russian and Polish"
        );
    }
}

fn language_of<'a>(seen: &[&'a str], language: Language) -> &'a str {
    let index = Language::ALL.iter().position(|&l| l == language).expect("a language");
    seen[index]
}

#[test]
fn nothing_the_screen_draws_escapes_its_panel() {
    // The broad version of the fits-a-square-window test, and the
    // one that catches content rather than layout: a recipe name
    // wider than its row, a status string that outgrows its corner,
    // an icon row that runs past the column. All of those look like
    // text lying on the world outside the panel.
    let mut screen = InventoryScreen::new();
    screen.open = true;
    screen.set_cursor(Some(centre_of(0)));
    let mut inventory = stocked();
    // Enough of everything that every recipe row is in its longest
    // state -- counts, "x N", and the widest names.
    for block in [BLOCK_STONE, BLOCK_DIRT, primitive_shared::types::BLOCK_LOG] {
        inventory.add(block, MAX_STACK);
    }

    for held in [false, true] {
        if held {
            screen.click(&inventory, Button::Left, false);
        }
        let vertices = screen.build(
            FontAtlas::for_test(),
            &FaceLayers::empty_for_test(),
            &inventory,
            1.0,
            Language::English,
        );
        let panel = panel_rect();
        // Borders are drawn *outside* the rectangle they frame, and
        // the panel's shadow is deliberately further out still --
        // that offset is the whole of what makes it read as a shadow
        // rather than as a second border. Neither is content, and
        // this test is about content not escaping.
        let slack = 0.02;
        for v in &vertices {
            let [x, y] = v.position;
            // The scrim, which is meant to cover the whole screen.
            if x.abs() > 4.0 {
                continue;
            }
            assert!(
                x >= panel.x0 - slack && x <= panel.x1 + slack,
                "something is drawn at x={x}, outside a panel of {}..{}",
                panel.x0,
                panel.x1
            );
            assert!(
                y >= panel.y0 - slack && y <= panel.y1 + slack,
                "something is drawn at y={y}, outside a panel of {}..{}",
                panel.y0,
                panel.y1
            );
        }
    }
}

#[test]
fn the_stack_in_hand_follows_the_cursor() {
    // Click-then-click needs something on the pointer, or nothing on
    // screen says a stack is in hand except a border on a slot the
    // player has looked away from.
    let mut screen = InventoryScreen::new();
    screen.open = true;
    let inventory = stocked();
    let build = |screen: &InventoryScreen| {
        screen.build(
            FontAtlas::for_test(),
            &FaceLayers::empty_for_test(),
            &inventory,
            1.0,
            Language::English,
        )
    };
    // Measured with the pointer over nothing in particular, so the
    // difference is the stack in hand rather than a tooltip. The
    // footer is the one part of the panel that answers neither
    // `slot_at` nor `recipe_at` -- pointing at a recipe now raises a
    // tooltip of its own, which is what this used to measure by
    // mistake.
    let panel = panel_rect();
    let off_the_grid = (panel.x0 + 0.02, panel.y0 + 0.02);
    assert!(slot_place_at(off_the_grid).is_none() && recipe_at(off_the_grid, 0, &inventory).is_none());
    screen.set_cursor(Some(off_the_grid));
    let empty_handed = build(&screen);

    screen.set_cursor(Some(centre_of(0)));
    screen.click(&inventory, Button::Left, false);
    assert_eq!(screen.held(), Some(0));
    screen.set_cursor(Some(off_the_grid));
    let carrying = build(&screen);
    assert!(
        carrying.len() > empty_handed.len(),
        "the held stack drew nothing on the cursor"
    );
}

#[test]
fn crafting_is_the_same_grid_of_the_same_cells_as_the_pack() {
    // The whole of the redesign, as measurements: a recipe is a
    // cell, the cells are the pack's cells, and the two grids line
    // up with each other. A crafting column drawn to its own
    // proportions is what made the screen read as two screens.
    let pack = slot_rect(SLOTS - 1);
    let first = recipe_rect(0, 0);
    assert!(
        ((first.x1 - first.x0) - (pack.x1 - pack.x0)).abs() < 1e-5,
        "recipe cells are a different size from the pack's"
    );
    assert!(((first.y1 - first.y0) - (pack.y1 - pack.y0)).abs() < 1e-5);
    // **Level at the bottom, where it used to be level at the top.**
    // The pack hangs from the floor of the band now (`slot_rect`),
    // so the row that lines up with the recipe column is the belt
    // against the *last* recipe row rather than the pile against the
    // first. The property is the same one and it is still the point:
    // two grids of one cell size whose rows are half a cell out of
    // step is what made this read as two screens.
    let last_row = recipe_rect((RECIPE_ROWS - 1) * RECIPE_COLUMNS, 0);
    assert!((last_row.y0 - slot_rect(0).y0).abs() < 1e-5, "the grids do not line up");
    // ...and the pile above the belt is off that rhythm by exactly
    // `HOTBAR_SPLIT` and nothing else -- the gap that makes the belt
    // read as the belt.
    // The storage row *nearest* the belt, whichever slots it holds:
    // with three rows above the belt, the first storage slot is in the
    // row furthest from it.
    let nearest = (HOTBAR_SLOTS..SLOTS).map(|slot| slot_rect(slot).y0).fold(f32::MAX, f32::min);
    let split = nearest - slot_rect(0).y1;
    assert!((split - (GAP + HOTBAR_SPLIT)).abs() < 1e-5, "the belt's gap is not the belt's gap");

    // Filled across and then down, with the same gap the pack uses.
    let second = recipe_rect(1, 0);
    assert!((second.x0 - first.x1 - GAP).abs() < 1e-5, "wrong gap between recipes");
    assert!((second.y1 - first.y1).abs() < 1e-5, "the second recipe is not beside the first");
    let next_row = recipe_rect(RECIPE_COLUMNS, 0);
    assert!((next_row.x0 - first.x0).abs() < 1e-5, "the row did not wrap to the left");
    assert!(next_row.y1 < first.y0, "the second row overlaps the first");

    // The whole *table* no longer has to fit -- the grid shows only
    // what can be made, and that list is short. What still has to
    // hold is that a plausible pack fits without scrolling, because
    // a player who can make six things should see six things.
    let inventory = with_something_to_make();
    assert!(
        offered(&inventory).len() <= visible_recipes(),
        "{} offered recipes do not fit in {} cells",
        offered(&inventory).len(),
        visible_recipes()
    );
}

#[test]
fn only_what_can_be_made_is_offered() {
    use primitive_shared::crafting::{feasibility, Feasibility, RECIPES};
    use primitive_shared::types::BLOCK_FLINT;

    // An empty pack can make nothing, and shows nothing. The grid
    // used to show all of it, veiled -- a wall of grey squares that
    // says "not yet" twenty-nine times.
    let empty = Inventory::new();
    assert!(offered(&empty).is_empty(), "an empty pack was offered recipes");

    // A nodule of flint knaps into flakes with nothing else at all,
    // so exactly the recipes it can reach appear.
    let mut pack = Inventory::new();
    pack.add(BLOCK_FLINT, 4);
    let offered = offered(&pack);
    assert!(!offered.is_empty(), "flint offered nothing to do with it");
    for &index in &offered {
        assert!(
            !matches!(
                feasibility(&pack, &RECIPES[index], KILN),
                Feasibility::MissingIngredients
            ),
            "{} was offered without its ingredients",
            RECIPES[index].name
        );
    }
    // ...and nothing that needs something absent slipped in.
    for (index, recipe) in RECIPES.iter().enumerate() {
        if matches!(feasibility(&pack, recipe, KILN), Feasibility::MissingIngredients) {
            assert!(!offered.contains(&index), "{} should be hidden", recipe.name);
        }
    }
    // Table order survives filtering: two recipes never swap places.
    assert!(offered.windows(2).all(|pair| pair[0] < pair[1]));
}

#[test]
fn a_click_asks_for_the_recipe_in_the_cell_not_the_cell() {
    // The bug this guards: position and recipe id used to be the
    // same number. With the grid filtered they are not, and a click
    // that sent the position would craft whatever happened to sit at
    // that index in the table -- the wrong thing, silently.
    let mut screen = InventoryScreen::new();
    let inventory = with_something_to_make();
    screen.open = true;
    let offered = offered(&inventory);
    assert!(offered.len() > 1, "need at least two offers to tell them apart");
    // Second cell on screen.
    let cell = recipe_rect(1, 0);
    screen.set_cursor(Some((cell.centre_x(), cell.centre_y())));
    assert_eq!(
        screen.click(&inventory, Button::Left, false),
        Some(Intent::Craft { index: offered[1], times: 1 }),
        "the click asked for the cell's position rather than its recipe"
    );
}

#[test]
fn pointing_at_a_recipe_says_what_it_costs() {
    // The cost used to be drawn into every row, all the time. Now it
    // is a tooltip, so it has to actually appear -- otherwise the
    // recipe is a picture of a result with no way to find out what
    // it takes.
    let mut screen = InventoryScreen::new();
    screen.open = true;
    let inventory = with_something_to_make();
    let build = |screen: &InventoryScreen| {
        screen.build(
            FontAtlas::for_test(),
            &FaceLayers::empty_for_test(),
            &inventory,
            1.0,
            Language::Russian,
        )
    };
    let panel = panel_rect();
    screen.set_cursor(Some((panel.x0 + 0.02, panel.y0 + 0.02)));
    let idle = build(&screen).len();

    let (_, cell) = first_offered(&inventory);
    screen.set_cursor(Some((cell.centre_x(), cell.centre_y())));
    assert!(build(&screen).len() > idle, "pointing at a recipe said nothing");
}

#[test]
fn hovering_a_recipe_points_at_the_slots_it_would_spend() {
    // Without it the row says "4 cobblestone" and the player is left
    // to find the cobblestone themselves, in forty slots of icons.
    let mut screen = InventoryScreen::new();
    screen.open = true;
    let mut inventory = Inventory::new();
    inventory.add(primitive_shared::types::BLOCK_LOG, 4);

    let lit = |screen: &InventoryScreen| {
        screen
            .build(
                FontAtlas::for_test(),
                &FaceLayers::empty_for_test(),
                &inventory,
                1.0,
                Language::English,
            )
            .iter()
            // The ring inside the cell, which is what marks an
            // ingredient (`Painter::cell_ring`).
            .filter(|v| v.tint == HIGHLIGHT_INGREDIENT_RING)
            .count()
    };

    screen.set_cursor(Some(centre_of(SLOTS - 1)));
    assert_eq!(lit(&screen), 0, "a slot was lit with no recipe hovered");

    // Recipe 0 turns a log into planks, and the log is in slot 0.
    let row = recipe_rect(0, 0);
    screen.set_cursor(Some((row.centre_x(), row.centre_y())));
    assert!(lit(&screen) > 0, "the ingredient slot was not pointed out");
}

/// **Nothing is drawn outside the panel.**
///
/// The class of bug this catches is the one that keeps coming back:
/// a line of text placed by eye at a fixed offset from something
/// that later moved, whose descenders then hang over the panel's
/// bottom bevel or off its side. A vertex outside the frame is that
/// bug, whatever drew it.
///
/// The scrim is excluded by construction: it is drawn far outside
/// the visible range on purpose, and it is the first quad.
#[test]
fn nothing_is_drawn_outside_the_panel() {
    let mut screen = InventoryScreen::new();
    screen.open = true;
    let mut inventory = Inventory::new();
    inventory.add(primitive_shared::types::BLOCK_COBBLESTONE, 128);
    inventory.add(primitive_shared::types::BLOCK_LOG, 9);
    screen.sync(&inventory);

    let panel = panel_rect();
    let vertices = screen.build(
        FontAtlas::for_test(),
        &FaceLayers::empty_for_test(),
        &inventory,
        0.7,
        Language::English,
    );
    escapes_nothing(&vertices, panel);

    // ...and the other two pages, in every language, with a body in
    // a bad enough state that the health page is carrying its
    // longest lines. **This is the test the health page was written
    // against**: its tenth row fell through the panel's floor and
    // its wound lines ran off the right of the screen, and neither
    // was visible from the page that was being checked.
    let mut hurt = Injuries::default();
    for part in [Part::LeftArm, Part::RightLeg, Part::Torso, Part::Head] {
        hurt.inflict(part, primitive_shared::injury::Kind::Cut, 0.9);
        hurt.inflict(part, primitive_shared::injury::Kind::Fracture, 0.9);
    }
    let low = Vitals {
        detailed: false,
        health: 0.03,
        nourishment: 0.03,
        stamina: 0.03,
        body: crate::ui::hud::BodyGauges {
            hydration: 0.03,
            fatigue: 0.97,
            wetness: 1.0,
            grime: 1.0,
            recovery: 0.51,
            diet_groups: 4,
            temperature_c: primitive_shared::body::NEUTRAL_C - 12.0,
            ..crate::ui::hud::BodyGauges::default()
        },
    };
    let (packed, worn) = with_a_rucksack();
    for &language in Language::ALL {
        for tab in ALL_TABS {
            screen.set_tab(tab);
            let mut out = Vec::new();
            screen.build_into(
                FontAtlas::for_test(),
                &FaceLayers::empty_for_test(),
                &packed,
                &worn,
                &hurt,
                &low,
                crate::ui::ladder_screen::Learning::nothing_yet(),
                language,
                &mut out,
            );
            escapes_nothing(&out, panel);
        }
    }
}

/// Every vertex is inside the panel, bar the scrim behind it and the
/// shadow under it.
///
/// Its own function because three pages in four languages is twelve
/// calls, and a copy of the assertion per call is eleven places for
/// the slack to be written down differently.
fn escapes_nothing(vertices: &[HotbarVertex], panel: Rect) {
    // The panel's shadow is the one thing drawn outside it on
    // purpose -- down and to the right by exactly this much.
    let slack = widgets::SHADOW_OFFSET + 0.001;
    for vertex in vertices.iter().skip(6) {
        let (x, y) = (vertex.position[0], vertex.position[1]);
        assert!(
            x >= panel.x0 - 0.001
                && x <= panel.x1 + slack
                && y >= panel.y0 - slack
                && y <= panel.y1 + 0.001,
            "something is drawn at ({x:.3}, {y:.3}), outside the panel                  ({:.3}..{:.3}, {:.3}..{:.3})",
            panel.x0,
            panel.x1,
            panel.y0,
            panel.y1
        );
    }
}

#[test]
fn an_open_screen_draws_every_slot() {
    let mut screen = InventoryScreen::new();
    screen.open = true;
    let inventory = stocked();
    let vertices = screen.build(
        FontAtlas::for_test(),
        &FaceLayers::empty_for_test(),
        &inventory,
        1.0,
        Language::English,
    );
    assert!(
        vertices.len() > SLOTS * 6,
        "only {} vertices for {SLOTS} slots",
        vertices.len()
    );
}

#[test]
fn a_jug_with_something_in_it_is_drawn_differently_from_an_empty_one() {
    use primitive_shared::inventory::{filled_jug, Stack};
    use primitive_shared::types::{BLOCK_GRAIN, BLOCK_JUG};
    // **The count on a slot that stacks to one is suppressed**, and
    // a jug now stacks to one -- so the number that says how much
    // grain is in it goes down the one path that was written to
    // print nothing here. Two packs, drawn: if they come out the
    // same length, a full jug looks exactly like an empty one and
    // the player has no way at all to tell which is which.
    let draw = |pack: &Inventory| {
        let mut screen = InventoryScreen::new();
        screen.open = true;
        screen
            .build(
                FontAtlas::for_test(),
                &FaceLayers::empty_for_test(),
                pack,
                1.0,
                Language::English,
            )
            .len()
    };

    let mut empty = Inventory::new();
    empty.put_in_slot(0, Stack::new(BLOCK_JUG, 1));
    let mut full = Inventory::new();
    full.put_in_slot(0, filled_jug(BLOCK_GRAIN, 12));

    assert!(
        draw(&full) > draw(&empty),
        "a jug of grain drew the same as an empty jug"
    );
}

#[test]
fn every_tab_of_the_pack_wears_a_mark_of_its_own_and_draws_it_on_its_tab() {
    // Four marks for four tabs (`tab_mark`): two tabs in one picture would
    // be a rail a player has to read. And with a skin on, each is drawn
    // inside its own tab -- the rail's words are under it, not over it.
    let marks: Vec<_> = ALL_TABS.iter().map(|&tab| tab_mark(tab)).collect();
    for (n, a) in marks.iter().enumerate() {
        assert!(!marks[n + 1..].contains(a), "{a:?} is on two tabs");
    }
    // Well past the test font's layers: with the surface pictures gone
    // the marks start at the base, and at 100 the body's mark landed on a
    // glyph's layer and was counted twice.
    let base = 900;
    let mut p = widgets::with_skin(base, || Painter::new(crate::engine::texture::FontAtlas::for_test()));
    tab_rail(&mut p, &FaceLayers::empty_for_test(), Tab::Pack, None, false, Language::Russian);
    let vertices = p.into_vertices();
    for (index, &tab) in ALL_TABS.iter().enumerate() {
        let layer = widgets::Skin::at(base).layer(tab_mark(tab)).expect("a skin");
        let quad: Vec<_> = vertices.iter().filter(|v| v.tex_layer == layer).collect();
        assert_eq!(quad.len(), 6, "{tab:?}'s mark is not drawn once");
        let tab_rect = tab_rect(index);
        assert!(quad.iter().all(|v| tab_rect.contains(v.position[0], v.position[1])), "{tab:?}'s mark is outside its tab");
    }
}
