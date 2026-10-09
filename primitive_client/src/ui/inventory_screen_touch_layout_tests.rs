use super::*;
use crate::ui::widgets::Layout;

/// The phone this was cut for, held sideways.
const PHONE: f32 = 2712.0 / 1220.0;

#[test]
fn the_interface_size_setting_makes_the_pack_bigger_until_the_glass_stops_it() {
    // **The complaint this answers**, in the player's words: the
    // interface setting "affects only the HUD". It did -- every
    // centred screen was capped by one number that worked out to
    // 1.05 whatever the window was, so the hotbar moved and nothing
    // else did.
    //
    // **What changed, and why the name did.** It used to demand a
    // step of the pack for every step of the setting all the way to
    // the top of the range, and that was only satisfiable because
    // the pack started absurdly small: at 1.0 it was a quarter of a
    // 1280x720 window, so there was a great deal of unused glass for
    // the setting to walk through. Rule 1 in `widgets` spends that
    // glass on the default, and a screen that begins nearly filling
    // the window cannot be made to fill it three more times. So the
    // property is the honest one: each step is a bigger pack unless
    // the pack is already against the glass -- and a step that does
    // nothing while there is still room is still a failure.
    for aspect in [16.0f32 / 9.0, PHONE] {
        let mut previous = 0.0;
        for requested in [0.5f32, 1.0, 1.5, 2.0] {
            let layout = Layout::for_screen(aspect, requested);
            let scale = grow_by(layout);
            // The glass that stops the pack is the *shared* one: it
            // is grown by what fits it and a chest together, so a pack
            // with room of its own to spare is still against the
            // glass when the chest is. See `widgets::screen_growth`.
            // ...or against its own, now that the pack is wider than a
            // chest and gives way on its own (`grow_by`).
            let room_left = scale < layout.ceiling(widgets::screen_extent()).min(layout.ceiling(extent())) - 1e-3;
            assert!(
                scale > previous + 0.1 || !room_left,
                "at {aspect:.2}, asking for {requested} drew the pack at {scale}, \
                 barely past {previous}, with glass to spare",
            );
            previous = scale;
        }
        // ...and somewhere in that range the pack did grow, or the
        // setting is inert again by another route.
        let layout = Layout::for_screen(aspect, 2.0);
        assert!(
            grow_by(layout) > grow_by(Layout::for_screen(aspect, 0.5)) * 1.1,
            "at {aspect:.2} the whole range of the setting draws one pack",
        );
    }
}

#[test]
fn a_slot_at_the_size_a_phone_starts_at_is_near_enough_a_finger() {
    // Near enough, and *not* forced: the size a phone starts at
    // draws a slot within a few percent of a finger, and buying
    // those few percent by flooring the pack cost every setting
    // below 1.5 -- they all drew the same pack. See `grow_by`.
    let layout = Layout::for_screen(PHONE, 1.5);
    if !layout.is_touch() {
        return;
    }
    let drawn = CELL * grow_by(layout);
    assert!(
        drawn >= layout.finger() * 0.9,
        "a slot comes out {drawn} against a finger of {}",
        layout.finger(),
    );
}

#[test]
fn no_two_neighbouring_settings_draw_the_same_pack() {
    // The failure a touch floor introduced and this is here to stop
    // coming back: the setting moved between 0.5 and 1.5 and the
    // pack sat still, because the floor was above all of them.
    //
    // The pairs moved down the range with rule 1 in `widgets`. The
    // failure being guarded against is a *floor* -- several settings
    // all answering the same number because something underneath
    // them refuses to go below it -- and a floor bites at the bottom
    // of the range, which is where these now look. Above the glass
    // the settings genuinely do answer the same number, and that is
    // arithmetic rather than a bug: see the test above.
    //
    // They moved once more when the natural growth came down to 1.3:
    // below about 0.77 a setting asks for less than the size the pack
    // was authored at, and *that* floor is rule 1's and stated --
    // `Layout::fit` never draws a screen smaller than authored. So the
    // pairs start where a setting can be told apart from it.
    let layout = |r| Layout::for_screen(PHONE, r);
    for pair in [(0.8f32, 1.0f32), (1.0, 1.2), (1.2, 1.4)] {
        let (small, large) = (grow_by(layout(pair.0)), grow_by(layout(pair.1)));
        // A step that reaches the glass part way is still a step: on a
        // phone held sideways the chest's height stops every screen
        // at about 1.34, a few hundredths past what 1.0 asks for.
        let ceiling = layout(pair.1).ceiling(widgets::screen_extent());
        let room_left = large < ceiling - 1e-3;
        assert!(
            large > small * 1.02 || !room_left,
            "{} and {} both draw the pack at about {small}",
            pair.0,
            pair.1,
        );
    }
}

/// **With no `X`, a phone's way out is the glass beside the pack**, so
/// there has to be some at every interface size a player can choose.
///
/// Measured in the window's own units after the pack has grown, against
/// a finger: somewhere left, right, above or below the panel is at least
/// a finger deep, and a tap there really does close it. At the largest
/// sizes the pack runs to the sides of a phone held sideways and the
/// room is under it, which is why all four sides are asked.
#[test]
fn a_phone_always_has_somewhere_off_the_pack_to_tap() {
    widgets::as_a_phone(|| {
        for requested in [1.0f32, 1.25, 1.5, 1.65, 2.0, 3.0, 4.0] {
            let layout = Layout::for_screen(PHONE, requested);
            let scale = grow_by(layout);
            let panel = panel_rect();
            let rooms = [
                (PHONE - panel.x1 * scale, (0.5 * (PHONE + panel.x1 * scale), 0.0)),
                (1.0 - panel.y1 * scale, (0.0, 0.5 * (1.0 + panel.y1 * scale))),
                (1.0 + panel.y0 * scale, (0.0, -0.5 * (1.0 - panel.y0 * scale))),
            ];
            let (room, middle) = rooms
                .into_iter()
                .max_by(|a, b| a.0.total_cmp(&b.0))
                .expect("three sides");
            assert!(
                room >= widgets::FINGER_SIDE,
                "at interface size {requested} the widest glass beside the pack is {room:.3}, \
                 under a finger of {:.3}",
                widgets::FINGER_SIDE
            );
            // ...and a tap in the middle of it is read back as off the panel.
            let mut screen = InventoryScreen::new();
            screen.open = true;
            screen.set_cursor(Some(layout.hit(middle, scale)));
            assert_eq!(
                screen.click(&Inventory::new(), Button::Left, false),
                Some(Intent::Close),
                "at interface size {requested} a tap beside the pack did not close it"
            );
        }
    });
}

/// **A bigger interface still drops a bandage where the arm is drawn.**
///
/// The invariant `widgets::a_bigger_interface_is_still_clicked_where_it_is_drawn`
/// states, walked through the figure: every part authored here is grown
/// by the frame loop's own `scale_about`, read back through the frame
/// loop's own `Layout::hit`, and must still be the part a bandage lands
/// on. A figure whose parts answered half a slot away would look right
/// and dress the wrong arm.
#[test]
fn a_bigger_interface_still_drops_a_bandage_where_the_arm_is_drawn() {
    use primitive_shared::types::BLOCK_BANDAGE;
    let mut pack = Inventory::new();
    pack.put_in_slot(0, primitive_shared::inventory::Stack::new(BLOCK_BANDAGE, 9));
    for aspect in [16.0f32 / 9.0, PHONE] {
        for requested in [1.0f32, 1.5, 2.0, 4.0] {
            let layout = Layout::for_screen(aspect, requested);
            let scale = grow_by(layout);
            for part in Part::ALL {
                let r = crate::ui::mannequin::part_rect(mannequin_rect(), part);
                // Where the frame loop puts a point authored at the
                // middle of the part...
                let mut drawn = [HotbarVertex {
                    position: [r.centre_x(), r.centre_y()],
                    uv: [0.0, 0.0],
                    tex_layer: 0,
                    tint: [1.0; 4],
                }];
                widgets::scale_about(&mut drawn, widgets::anchor::CENTRE(aspect), scale);
                let [x, y] = drawn[0].position;
                // ...and what a click there is read back as.
                let mut screen = InventoryScreen::new();
                screen.open = true;
                screen.sync(&pack);
                let slot = slot_rect(0);
                let at = (slot.centre_x() * scale, slot.centre_y() * scale);
                screen.set_cursor(Some(layout.hit(at, scale)));
                let _ = screen.click(&pack, Button::Left, false);
                screen.set_cursor(Some(layout.hit((x, y), scale)));
                assert_eq!(
                    screen.click(&pack, Button::Left, false),
                    Some(Intent::Treat { slot: 0, part }),
                    "at {aspect:.2} and size {requested} a bandage aimed at {part:?} missed it"
                );
            }
        }
    }
}

#[test]
fn the_health_page_names_what_is_wrong_with_the_room_and_only_that() {
    use primitive_shared::shelter::Reading;
    let field = crate::ui::hud::BodyGauges {
        shelter: Reading { air_c: 12.0, ..Reading::default() },
        ..Default::default()
    };
    let said = shelter_lines(&field, Language::English);
    assert_eq!(said.len(), 1, "a field said more than its air: {said:?}");
    assert!(said[0].0.contains("12°C"), "the air is not written in degrees: {said:?}");

    let hut = crate::ui::hud::BodyGauges {
        shelter: Reading { air_c: 4.0, indoors: true, draught: 0.5, keeps_out: 0.55, roof_open: true },
        smoke: 0.6,
        ..Default::default()
    };
    for language in Language::ALL {
        let said: Vec<String> = shelter_lines(&hut, *language).into_iter().map(|(text, _)| text).collect();
        for msg in [
            Msg::ShelterSmoky,
            Msg::ShelterDraughty,
            Msg::ShelterHoleTakesHeat,
            Msg::ShelterWallsThin,
        ] {
            assert!(said.iter().any(|line| line == language.text(msg)), "{language:?} never said {msg:?}: {said:?}");
        }
    }
}

#[test]
fn the_pack_never_grows_off_the_window() {
    for aspect in [16.0f32 / 9.0, PHONE, 1.0] {
        for requested in [1.0f32, 1.5, 2.0, 4.0] {
            let layout = Layout::for_screen(aspect, requested);
            let scale = grow_by(layout);
            let (half_w, half_h) = extent();
            // A pack already too big for the window at its authored
            // size is clipped either way; what must not happen is
            // growing one past the glass.
            if scale <= 1.0 {
                continue;
            }
            assert!(
                half_w * scale <= aspect + 1e-3,
                "at {aspect:.2}x{requested} the pack is {} wide on a screen {}",
                half_w * scale * 2.0,
                aspect * 2.0,
            );
            assert!(
                half_h * scale <= 1.0 + 1e-3,
                "at {aspect:.2}x{requested} the pack hangs off the top and bottom",
            );
        }
    }
}
