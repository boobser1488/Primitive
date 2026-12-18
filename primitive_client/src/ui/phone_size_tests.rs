//! **A phone's interface, measured in dp rather than in shares of a
//! screen.** The pack, the making page, the recipe book, the belt and the
//! thumbs, on the two phones the layout was cut for, at the size a phone
//! starts at: every target a finger presses is at least
//! `widgets::MIN_TARGET_DP`, and no writing has capitals under
//! `widgets::MIN_CAP_DP`.
//!
//! **Why these exist.** The interface had no idea what a dp was until the
//! platform's density was published to it (`widgets::publish_display`),
//! so "is this big enough for a finger" had been a fraction of the glass
//! that came to 30 dp on the owner's phone -- with every test passing,
//! because every test measured fractions. The owner's words were
//! «полоски слишком маленькие и нужно вглядываться. такая же история с
//! инвентарем и рецептами». The menus are held to the same two floors in
//! `menu_tests`, where their screens are built.

use crate::engine::texture::{FaceLayers, FontAtlas};
use crate::logic::inventory::{Inventory, SLOTS};
use crate::ui::inventory_screen::{self as pack, InventoryScreen};
use crate::ui::lang::Language;
use crate::ui::widgets::{self, Layout, Rect};

/// The phones: the owner's (2712x1220 at three pixels a dp) and a small
/// one (1600x720 at two), by width, height and pixels a dp.
const PHONES: [(u32, u32, f32); 2] = [(2712, 1220, 3.0), (1600, 720, 2.0)];

/// A phone's layout at the size a phone's setting starts at -- and this
/// thread told it is that phone, as the game is: a finger is the pointer,
/// the glass has said what a dp is, and the pack is in its phone's shape.
/// The game publishes all three once; a test asks on its own thread, which
/// the harness gives every test, so nothing here reaches another test.
fn phone(width: u32, height: u32, density: f32) -> Layout {
    widgets::pretend_touch(Some(true));
    widgets::pretend_display(density, height);
    let unit = widgets::unit_dp_of(density, height).expect("a density");
    let layout = Layout::for_phone(width as f32 / height as f32, widgets::PHONE_DEFAULT_SIZE, unit);
    pack::lay_out_for(layout);
    layout
}

/// The shorter side of a rectangle drawn in interface units grown by
/// `growth`, in dp.
fn dp_side(rect: Rect, growth: f32, layout: Layout) -> f32 {
    layout.dp(rect.width().min(rect.height()) * growth).expect("a phone knows its dp")
}

fn assert_finger(what: &str, rect: Rect, growth: f32, layout: Layout, phone: (u32, u32, f32)) {
    let side = dp_side(rect, growth, layout);
    assert!(
        side + 0.5 >= widgets::MIN_TARGET_DP,
        "on a {}x{} phone at {} px/dp, {what} is {side:.1} dp across, under {} dp",
        phone.0,
        phone.1,
        phone.2,
        widgets::MIN_TARGET_DP,
    );
}

/// A pack with a map in it and enough in it that the list of what it can
/// make scrolls, so every target the pack has is on its pages.
fn a_full_pack() -> Inventory {
    use primitive_shared::inventory::Stack;
    use primitive_shared::types::{BLOCK_COBBLESTONE, BLOCK_FLINT, BLOCK_LOG, BLOCK_MAP, BLOCK_PLANKS, BLOCK_STICK, BLOCK_STONE_AXE};
    let mut inventory = Inventory::new();
    for (slot, block, count) in [
        (0, BLOCK_STONE_AXE, 1),
        (1, BLOCK_LOG, 16),
        (2, BLOCK_PLANKS, 32),
        (3, BLOCK_STICK, 32),
        (4, BLOCK_FLINT, 16),
        (5, BLOCK_COBBLESTONE, 32),
        (6, BLOCK_MAP, 1),
    ] {
        inventory.put_in_slot(slot, Stack::new(block, count));
    }
    inventory
}

#[test]
fn every_target_in_the_pack_on_a_phone_is_at_least_a_finger() {
    for phone_size in PHONES {
        let layout = phone(phone_size.0, phone_size.1, phone_size.2);
        pack::lay_out_for(layout);
        let growth = pack::grow_by(layout);
        let inventory = a_full_pack();
        for index in 0..pack::tabs().len() {
            assert_finger(&format!("tab {index}"), pack::tab_rect(index), growth, layout, phone_size);
        }
        for slot in 0..SLOTS {
            assert_finger(&format!("square {slot}"), pack::slot_rect(slot), growth, layout, phone_size);
        }
        for part in 0..primitive_shared::equipment::SLOTS {
            assert_finger(&format!("worn square {part}"), pack::equipment_rect(part), growth, layout, phone_size);
        }
        // The making page: its sections, every cell of its grid, its two
        // buttons, and the book's two.
        let mut screen = InventoryScreen::new();
        screen.set_tab(pack::Tab::Make);
        // Everything known, so the grid is long enough to scroll.
        screen.set_known(primitive_shared::discovery::Discovered::from_kinds((0..1024).filter(|&k| primitive_shared::types::is_known_block(k))));
        let shown = screen.shown(&inventory).len();
        let band = pack::make_band();
        assert!(shown > crate::ui::craft_menu::visible(band), "the grid should scroll for this to measure every cell");
        for index in 0..crate::ui::craft_menu::SECTIONS.len() {
            assert_finger(&format!("section {index}"), pack::section_rect(index), growth, layout, phone_size);
        }
        for place in 0..crate::ui::craft_menu::visible(band) {
            assert_finger(&format!("recipe cell {place}"), screen.cell_rect(place, &inventory), growth, layout, phone_size);
        }
        for choice in [crate::ui::split_bar::Choice::One, crate::ui::split_bar::Choice::All] {
            assert_finger(&format!("{choice:?}"), pack::make_button_rect(choice), growth, layout, phone_size);
        }
        for page in pack::JOURNAL_PAGES {
            let rect = pack::journal_button_rect(page, true).expect("both pages with a map in the pack");
            assert_finger(&format!("{page:?}"), rect, growth, layout, phone_size);
        }
    }
    pack::lay_out_for(Layout::desktop());
}

/// **The phone's pack fits its glass at its physical size**, with a
/// finger's width beside it to tap it shut -- the room the phone's shape
/// was cut for, and the floor `grow_by` holds it to whatever the glass
/// says. A shape that only fitted by being drawn smaller would be the
/// fraction-of-a-screen pack again.
#[test]
fn a_phones_pack_fits_its_glass_at_its_physical_size_with_a_finger_beside_it() {
    for phone_size in PHONES {
        let layout = phone(phone_size.0, phone_size.1, phone_size.2);
        pack::lay_out_for(layout);
        let growth = pack::grow_by(layout);
        let (half_w, half_h) = pack::extent();
        assert!(growth + 1e-4 >= layout.physical(), "{phone_size:?}: grown by {growth}, under {}", layout.physical());
        assert!(half_h * growth <= 1.0, "{phone_size:?}: {:.3} tall, off the glass", half_h * growth * 2.0);
        let beside = layout.aspect() - half_w * growth;
        assert!(beside + 1e-4 >= layout.finger(), "{phone_size:?}: {beside:.3} beside the pack, under a finger of {:.3}", layout.finger());
    }
    pack::lay_out_for(Layout::desktop());
}

#[test]
fn every_target_in_the_recipe_book_on_a_phone_is_at_least_a_finger() {
    let inventory = a_full_pack();
    for phone_size in PHONES {
        let layout = phone(phone_size.0, phone_size.1, phone_size.2);
        let mut journal = crate::ui::journal::Journal::new();
        journal.set_discovered(primitive_shared::discovery::Discovered::from_kinds(
            inventory.slots().iter().flatten().map(|stack| stack.block),
        ));
        journal.set_carries_map(true);
        journal.set_growth(crate::ui::journal::growth_for(layout));
        journal.toggle(crate::ui::journal::Tab::Recipes);
        let targets = journal.targets_on_glass(layout.aspect());
        assert!(targets.len() > 8, "the book offered only {} targets", targets.len());
        for (what, rect) in targets {
            // Already on the glass: grown once.
            assert_finger(&what, rect, 1.0, layout, phone_size);
        }
    }
}

/// **The belt is a finger wherever the thumbs leave room for ten of
/// them**, which is the owner's phone; on an 800x360 dp phone the default
/// stick and JUMP leave the belt 500 dp, and ten squares and their gaps at
/// 44 want a few more -- so there it is as big as the room allows, and
/// held to that, not let fall back to the 36 dp it was.
#[test]
fn every_square_of_the_belt_on_a_phone_is_a_finger_or_all_the_thumbs_leave() {
    for (phone_size, floor) in PHONES.into_iter().zip([widgets::MIN_TARGET_DP, 39.0]) {
        let layout = phone(phone_size.0, phone_size.1, phone_size.2);
        let growth = crate::ui::hud::belt_growth(layout.aspect(), widgets::PHONE_DEFAULT_SIZE, true);
        let side = layout.dp(crate::ui::hotbar::SLOT * growth).expect("dp");
        assert!(side + 0.5 >= floor, "{phone_size:?}: a square of the belt is {side:.1} dp, under {floor}");
    }
}

#[test]
fn every_thumb_control_on_a_phone_is_at_least_a_finger() {
    for phone_size in PHONES {
        let size = crate::platform::Size::new(phone_size.0, phone_size.1);
        widgets::as_a_display(phone_size.2, phone_size.1, || {
            for wheel_open in [false, true] {
                let placed = crate::platform::touch::Layout::for_size(
                    size,
                    crate::settings::TouchLayout::default(),
                    widgets::PHONE_DEFAULT_SIZE,
                    wheel_open,
                );
                for control in placed.others_than_the_stick().into_iter().chain([placed.stick]).filter(|c| c.shown) {
                    let side = control.radius() * 2.0 / phone_size.2;
                    assert!(
                        side + 0.5 >= widgets::MIN_TARGET_DP,
                        "on a {}x{} phone, {:?} is {side:.1} dp across",
                        phone_size.0,
                        phone_size.1,
                        control.emits,
                    );
                }
            }
        });
    }
}

/// **The phone's default draws the physical size, not half again over
/// it.** The setting started at 1.5 on a phone to make up for a density
/// nobody knew; now the density is known, so 1.5 has to *mean* the
/// physical size (`Layout::with_touch`) or a phone at its default is
/// drawn 1.5 times too big -- a tappable row 80 dp tall.
#[test]
fn a_phone_at_its_default_size_draws_a_tappable_thing_about_a_finger_not_half_again() {
    for phone_size in PHONES {
        let layout = phone(phone_size.0, phone_size.1, phone_size.2);
        let drawn = layout.dp(widgets::FINGER_SIDE * layout.at(1.0)).expect("dp");
        assert!(
            (widgets::MIN_TARGET_DP..=60.0).contains(&drawn),
            "{phone_size:?}: a tappable thing at the default is {drawn:.1} dp",
        );
        // ...and a step up the setting is a step bigger.
        let bigger = Layout::for_phone(layout.aspect(), 2.0, layout.unit_dp().expect("dp"));
        assert!(bigger.at(1.0) > layout.at(1.0) * 1.2, "{phone_size:?}: 2.0 draws what 1.5 does");
    }
}

/// The smallest capitals among the glyphs of a run of vertices, in dp.
///
/// A glyph is a quad on a font layer, and its quad is the font's whole
/// cell -- `font::CELL` tall, of which `font::CAP_HEIGHT` is capitals.
/// Answers where that glyph is too (its bottom-left corner, in interface
/// units), so a failure names a place on the screen.
pub(crate) fn smallest_glyph(vertices: &[crate::ui::hotbar::HotbarVertex], font: FontAtlas, layout: Layout) -> Option<(f32, (f32, f32))> {
    let cap_share = crate::ui::widgets::cap_height(1.0) / (crate::ui::widgets::PIXEL * bad_engine_ui::font::CELL as f32);
    vertices
        .chunks_exact(6)
        .filter(|quad| quad[0].tex_layer >= font.base && quad[0].tex_layer != crate::ui::hotbar::UNTEXTURED)
        .map(|quad| {
            let (lo, hi) = quad.iter().fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(v.position[1]), hi.max(v.position[1])));
            let left = quad.iter().map(|v| v.position[0]).fold(f32::MAX, f32::min);
            (layout.dp((hi - lo) * cap_share).expect("dp"), (left, lo))
        })
        .reduce(|a, b| if b.0 < a.0 { b } else { a })
}

/// What is wrong with the writing on a screen, if anything.
fn unreadable(what: &str, vertices: &[crate::ui::hotbar::HotbarVertex], font: FontAtlas, layout: Layout) -> Option<String> {
    let Some((smallest, at)) = smallest_glyph(vertices, font, layout) else {
        return Some(format!("{what} wrote nothing"));
    };
    (smallest + 0.05 < widgets::MIN_CAP_DP).then(|| {
        format!("{what}: capitals of {smallest:.2} dp ({:.2} mm) at {at:?}", smallest * 0.15875)
    })
}

#[test]
fn no_writing_in_the_pack_or_the_book_on_a_phone_is_under_the_floor() {
    let font = FontAtlas::for_size(32, 1_000);
    let layers = FaceLayers::empty_for_test();
    let inventory = a_full_pack();
    let mut wrong = Vec::new();
    for phone_size in PHONES {
        let layout = phone(phone_size.0, phone_size.1, phone_size.2);
        let growth = pack::grow_by(layout);
        for language in [Language::English, Language::Russian] {
            for tab in pack::tabs().iter().copied() {
                let mut screen = InventoryScreen::new();
                screen.open = true;
                screen.sync(&inventory);
                screen.set_tab(tab);
                let mut v = screen.build(font, &layers, &inventory, 0.7, language);
                widgets::scale_about(&mut v, (0.0, 0.0), growth);
                wrong.extend(unreadable(&format!("{phone_size:?} the pack's {tab:?} page in {language:?}"), &v, font, layout));
            }
            let mut journal = crate::ui::journal::Journal::new();
            journal.set_discovered(primitive_shared::discovery::Discovered::from_kinds(
                inventory.slots().iter().flatten().map(|stack| stack.block),
            ));
            journal.set_growth(crate::ui::journal::growth_for(layout));
            journal.toggle(crate::ui::journal::Tab::Recipes);
            let mut v = Vec::new();
            journal.build_into(font, &layers, &inventory, crate::ui::map_screen::PlayerMark::default(), layout.aspect(), language, &mut v);
            wrong.extend(unreadable(&format!("{phone_size:?} the recipe book in {language:?}"), &v, font, layout));
        }
    }
    assert!(wrong.is_empty(), "under {} dp of capitals:\n{}", widgets::MIN_CAP_DP, wrong.join("\n"));
}

/// **The meters were 4 dp hairlines with 9 dp marks** on the owner's
/// phone. They are 7.5 dp bands with 16 dp marks now -- the owner found
/// 10 and 21 "too massive" -- and held there, so neither complaint
/// comes back: not under 7 dp a strip and 15 a mark, on either phone.
#[test]
fn the_gauges_on_a_phone_are_bands_with_pictures_not_hairlines() {
    let font = FontAtlas::for_size(32, 1_000);
    for (phone_size, (thick, picture)) in PHONES.into_iter().zip([(7.0, 15.0), (7.0, 15.0)]) {
        let layout = phone(phone_size.0, phone_size.1, phone_size.2);
        let mut v = Vec::new();
        let gauges = crate::ui::hud::build_into(
            font,
            0.3,
            false,
            0.4,
            0.3,
            crate::ui::hud::BodyGauges { temperature_c: 15.0, comfort: primitive_shared::body::Comfort::of(15.0), hydration: 0.3, ..Default::default() },
            &Inventory::new(),
            0.0,
            crate::ui::lang::Language::English,
            None,
            &mut crate::ui::hud::Attention::default(),
            std::time::Instant::now(),
            layout.aspect(),
            &mut v,
        );
        let growth = gauges.growth(widgets::PHONE_DEFAULT_SIZE);
        let strip = layout.dp(crate::ui::hud::PHONE_ROW.fill * growth).expect("dp");
        let mark = layout.dp(crate::ui::hud::ICON_SIZE * growth).expect("dp");
        assert!((thick..=8.5).contains(&strip), "{phone_size:?}: a meter is {strip:.1} dp thick");
        assert!(mark >= picture, "{phone_size:?}: a meter's picture is {mark:.1} dp");
    }
}

/// **The bottom of INTERFACE SIZE draws a phone smaller than its
/// default**, which it did not: every step under 1.5 was answered as 1.5
/// (`widgets::phone_share`), and a player who found the interface too big
/// at 0.5 was looking at the default. The menus' writing and the gauges
/// shrink by about a fifth; the belt stays a finger, because that is what
/// it is pressed with (the menus' rows are held to one at 0.5 in
/// `every_menu_target_on_a_phone_is_at_least_a_finger_and_no_writing_is_under_the_floor`).
#[test]
fn the_bottom_of_interface_size_draws_a_phone_smaller_than_its_default_and_still_a_finger() {
    let font = FontAtlas::for_size(32, 1_000);
    for phone_size in PHONES {
        let default = phone(phone_size.0, phone_size.1, phone_size.2);
        let unit = default.unit_dp().expect("dp");
        let smallest = Layout::for_phone(default.aspect(), widgets::SMALLEST_SIZE, unit);
        assert!(
            smallest.at(1.0) < default.at(1.0) * 0.85,
            "{phone_size:?}: the menus at {} are drawn at {:.2} against {:.2} at the default",
            widgets::SMALLEST_SIZE,
            smallest.at(1.0),
            default.at(1.0),
        );
        // ...and every step on the way down moves them: no dead band.
        let mut last = default.at(1.0);
        for step in 1..=20 {
            let size = widgets::PHONE_DEFAULT_SIZE - step as f32 * 0.05;
            let now = Layout::for_phone(default.aspect(), size, unit).at(1.0);
            assert!(now < last, "{phone_size:?}: {size:.2} draws what {:.2} does", size + 0.05);
            last = now;
        }
        // The gauges: thinner, never a hairline.
        let gauges = |size: f32| {
            let mut v = Vec::new();
            let drawn = crate::ui::hud::build_into(
                font,
                0.3,
                false,
                0.4,
                0.3,
                crate::ui::hud::BodyGauges::default(),
                &Inventory::new(),
                0.0,
                Language::English,
                None,
                &mut crate::ui::hud::Attention::default(),
                std::time::Instant::now(),
                default.aspect(),
                &mut v,
            );
            default.dp(crate::ui::hud::PHONE_ROW.fill * drawn.growth(size)).expect("dp")
        };
        let (thick, thin) = (gauges(widgets::PHONE_DEFAULT_SIZE), gauges(widgets::SMALLEST_SIZE));
        assert!(thin < thick * 0.85, "{phone_size:?}: a meter is {thin:.1} dp at the bottom against {thick:.1}");
        assert!(thin >= 5.5, "{phone_size:?}: a meter at the bottom is a hairline, {thin:.1} dp");
        // The belt: still a finger where it was one.
        let belt = |size: f32| default.dp(crate::ui::hotbar::SLOT * crate::ui::hud::belt_growth(default.aspect(), size, true)).expect("dp");
        assert!(
            belt(widgets::SMALLEST_SIZE) + 0.5 >= belt(widgets::PHONE_DEFAULT_SIZE).min(widgets::MIN_TARGET_DP),
            "{phone_size:?}: a square of the belt at the bottom is {:.1} dp",
            belt(widgets::SMALLEST_SIZE),
        );
    }
}
