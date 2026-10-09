/// Every piece of small writing is readable on every surface it is
/// drawn on.
///
/// **4.5:1 is the number, and it is not arbitrary**: it is what the
/// accessibility guidelines ask of body text, and it is roughly
/// where a person with ordinary vision stops having to lean in.
///
/// This test was written after measuring, not before. The world's
/// own screens -- the pack, a chest -- were failing it everywhere:
/// the quiet ink on a slot came to **1.31:1**, which is not quiet
/// text but text that is very nearly not there. The four letters
/// naming the empty armour slots were drawn in exactly that, on
/// exactly that, and the whole reason they went unnoticed for so
/// long is that whoever looked at them already knew what they said.
///
/// The menus passed and were left alone.
#[test]
fn small_text_is_readable_against_everything_it_is_drawn_on() {
    /// What body text has to reach.
    const BODY: f32 = 4.5;
    /// What the quiet tier has to reach.
    ///
    /// Three, not four and a half, and the difference is a real
    /// decision rather than a concession. On a light panel the only
    /// way to make writing quieter is to make it *lighter*, and
    /// that is the same move as making it harder to read -- hold
    /// both tiers to the body threshold and they converge, and the
    /// hierarchy the screens are built out of disappears. So the
    /// quiet tier keeps the large-text threshold, and anything
    /// small that was being drawn in it moves to `ink`. The armour
    /// letters did.
    const QUIET: f32 = 3.0;

    // `tray` joined the list with the trays themselves: every
    // caption on the pack and the chest screens is now written on
    // one, so a surface nobody had measured acquired all the small
    // writing on the two screens made of slots.
    const INK_SURFACES: [&str; 5] = ["panel", "well", "button", "row", "tray"];
    const ACCENT_SURFACES: [&str; 4] = ["panel", "well", "row", "tray"];

    for (name, theme) in [("charcoal", Theme::CHARCOAL.styled())] {
        for (ink_name, ink, floor, surfaces) in [
            ("ink", theme.ink, BODY, &INK_SURFACES[..]),
            ("ink_dim", theme.ink_dim, QUIET, &INK_SURFACES[..]),
            // **The tier this test used to leave out**, and it is
            // the one that went wrong: `accent` is the colour a
            // heading is written in, and on the old stone it came
            // to 2.24:1 against the panel -- the least readable
            // thing on a screen, wearing the job of the most. Held
            // to the body threshold rather than the large-text one
            // because a full stack's count is drawn in it too, and
            // that is four small digits.
            //
            // Not measured against a button: a button carries
            // `ink`, and a surface light enough to look raised
            // cannot also hold amber at 4.5:1. Add an amber label
            // to a button and this list is what has to change.
            ("accent", theme.accent, BODY, &ACCENT_SURFACES[..]),
        ] {
            for on_name in surfaces {
                let on = match *on_name {
                    "panel" => theme.panel,
                    "well" => theme.well,
                    "button" => theme.button,
                    "tray" => theme.tray,
                    _ => theme.row,
                };
                let ratio = contrast(ink, on);
                assert!(
                    ratio >= floor,
                    "{name}: {ink_name} on {on_name} is {ratio:.2}:1, below {floor}:1"
                );
            }
        }
    }
}

/// The two status inks read wherever a status is printed.
///
/// **The test that would have caught them.** `TEXT_BAD` and
/// `TEXT_GOOD` were chosen for pale stone and outlived it by two
/// redesigns of both skins, because the readability test above held
/// `ink`, `ink_dim` and `accent` to a floor and never these -- so a
/// red at 1.6:1 carried every warning in the game. Held to the body
/// threshold, not the quiet one: "rain has stopped it" is the most
/// important line on its screen, not a footnote.
#[test]
fn a_warning_and_an_all_clear_read_on_every_surface_they_are_printed_on() {
    for (name, theme) in [("charcoal", Theme::CHARCOAL.styled())] {
        for (what, ink) in [("ink::danger()", ink::danger()), ("ink::good()", ink::good())] {
            for (on_name, on) in [
                ("panel", theme.panel),
                ("tray", theme.tray),
                ("well", theme.well),
                ("row", theme.row),
                ("field", theme.field),
            ] {
                let ratio = contrast(ink, on);
                assert!(
                    ratio >= 4.5,
                    "{name}: {what} on {on_name} is {ratio:.2}:1, below 4.5:1"
                );
            }
        }
    }
}

/// A scrollbar is there only while there is more list than window,
/// and its thumb never leaves the track.
///
/// The second half is the one a list gets wrong at its last page: a
/// thumb measured from the top by `first / count` and as long as
/// `visible / count` has to land exactly on the bottom of the track
/// when the window is at the end, or it hangs off the panel.
#[test]
fn a_scrollbar_appears_only_for_a_list_longer_than_its_window_and_stays_on_its_track() {
    let track = Rect::new(0.9, -0.5, 0.92, 0.5);
    let mut fits = Painter::onto_themed(
        crate::engine::texture::FontAtlas::for_test(),
        Vec::new(),
        Theme::DARK,
    );
    fits.scrollbar(track, 0, 11, 11);
    assert!(fits.vertices.is_empty(), "a list that fits grew a scrollbar");

    for first in [0usize, 5, 11] {
        let mut p = Painter::onto_themed(
            crate::engine::texture::FontAtlas::for_test(),
            Vec::new(),
            Theme::DARK,
        );
        p.scrollbar(track, first, 11, 22);
        let low = p.vertices.iter().map(|v| v.position[1]).fold(f32::MAX, f32::min);
        let high = p.vertices.iter().map(|v| v.position[1]).fold(f32::MIN, f32::max);
        assert!(
            low >= track.y0 - 1e-5 && high <= track.y1 + 1e-5,
            "at {first} the scrollbar reaches {low}..{high} on a track {track:?}"
        );
    }
}

/// A label fits inside its button whatever the key is called.
///
/// The failure this replaces: a scale picked as a constant, which
/// suited `G` and let `L SHIFT` run out over the world, and then a
/// scale divided by the letter count, which fitted `L SHIFT` and
/// shrank `G` to a speck. Both were guesses about a length that is
/// not known until a player picks a key.
#[test]
fn a_label_is_as_large_as_it_can_be_and_still_fit() {
    let button = Rect::centred(0.0, 0.0, 0.32, 0.32);
    for text in ["G", "F3", "MINE", "PLACE", "L SHIFT", "BACKSPACE"] {
        let scale = scale_to_fit(button, text, 0.8);
        let width = PIXEL * scale * text_width(text) as f32;
        let height = PIXEL * scale * GLYPH_HEIGHT as f32;
        assert!(
            width <= button.width() && height <= button.height(),
            "{text:?} at {scale} measured {width} x {height} in a {} box",
            button.width()
        );
        assert!(scale > 0.0, "{text:?} was given no size at all");
    }

    // ...and a longer name is never given a *larger* size than a
    // shorter one in the same box.
    let short = scale_to_fit(button, "G", 0.8);
    let long = scale_to_fit(button, "BACKSPACE", 0.8);
    assert!(long <= short);
}

/// Scaling the interface and un-scaling a tap are one operation and
/// its inverse.
///
/// The property the whole HUD hit-test rests on. `scale_about`
/// moves the picture out from under the finger; `unscale_about` is
/// how the finger finds out what it landed on. Two expressions of
/// one transform -- when they drift, the interface looks right and
/// answers in the wrong place, which is the failure this file's
/// header warns about.
#[test]
fn a_tap_is_unscaled_to_exactly_where_the_drawing_came_from() {
    for scale in [0.5, 1.0, 1.5, 2.0, 4.0] {
        for origin in [
            anchor::BOTTOM(1.78),
            anchor::CENTRE(1.78),
            anchor::BOTTOM_LEFT(1.78),
        ] {
            for authored in [(0.0, -0.94), (-1.2, 0.3), (0.7, -0.1)] {
                // Where `scale_about` would put this vertex...
                let drawn = (
                    origin.0 + (authored.0 - origin.0) * scale,
                    origin.1 + (authored.1 - origin.1) * scale,
                );
                // ...and back again.
                let (x, y) = unscale_about(drawn, origin, scale);
                assert!(
                    (x - authored.0).abs() < 1e-4 && (y - authored.1).abs() < 1e-4,
                    "at scale {scale} about {origin:?}, {authored:?} came back as {:?}",
                    (x, y)
                );
            }
        }
    }
}

use super::*;

/// **The tab you are on is lettered like the tabs you are not on.**
/// Same glyph size, same baseline: only the face and the ink change.
/// See `Painter::tab` for the strip where the chosen word was a size
/// of its own.
#[test]
fn a_showing_tab_is_lettered_exactly_like_its_neighbours() {
    let glyphs = |showing: bool| {
        let mut p = Painter::new(crate::engine::texture::FontAtlas::for_test());
        p.tab(Rect::new(-0.3, 0.0, 0.3, 0.1), "ПОЖИТКИ", showing, false, true);
        p.into_vertices()
            .into_iter()
            .filter(|v| v.tex_layer != crate::ui::hotbar::UNTEXTURED)
            .map(|v| v.position)
            .collect::<Vec<_>>()
    };
    let (chosen, other) = (glyphs(true), glyphs(false));
    assert!(!chosen.is_empty(), "the showing tab wrote nothing");
    assert_eq!(chosen, other, "the showing tab's word is drawn at another size or place");
}

#[test]
fn a_desktop_layout_leaves_every_number_exactly_as_it_was() {
    // **The hard constraint on the whole of this.** Every screen
    // that was rewritten to ask a `Layout` for its sizes has to
    // draw the identical geometry on the machine it was designed
    // on -- and the only way to know that without a golden image
    // is for each helper to be provably the identity there.
    let desktop = Layout::desktop();
    for v in [0.0f32, 0.014, 0.105, 1.15, 3.0] {
        assert_eq!(desktop.at(v), v, "at({v}) moved a desktop layout");
    }
    assert_eq!(desktop.content(), 1.0);
    assert_eq!(desktop.panel_half_width(1.15), 1.15);
    assert_eq!(desktop.finger(), 0.0, "a mouse is not a finger");
    // ...at every window shape, not only 16:9: a scale of one means
    // the interface it always had.
    for aspect in [1.0f32, 4.0 / 3.0, 16.0 / 9.0, 2712.0 / 1220.0] {
        let layout = Layout::for_screen(aspect, 1.0);
        assert_eq!(layout.at(0.105), 0.105);
    }
    // **`fit` is deliberately no longer on this list.** It asserted
    // `fit(extent) == 1.0` for three extents and at four aspects,
    // which is exactly the behaviour rule 1 at the top of this file
    // was written to end: a screen that never grows unless a player
    // finds a setting is a screen that is a postage stamp for
    // everyone who does not. What survives of the guarantee is the
    // half that was worth having -- a screen is never drawn
    // *smaller* than it was authored -- and it is checked here
    // rather than deleted.
    for extent in [(1.15f32, 0.95f32), (0.5, 0.4), (4.0, 4.0)] {
        assert!(desktop.fit(extent) >= 1.0, "{extent:?} was shrunk");
    }
    // The chat log is the one screen that still answers the old way,
    // and for a stated reason -- see `fit_from_corner`.
    assert_eq!(desktop.fit_from_corner((1.0, 0.8)), 1.0);
}

#[test]
fn a_screen_with_room_around_it_is_drawn_bigger_without_being_asked() {
    // Rule 1. The three extents are measured off the real screens:
    // the pack, the hearth and the anvil's job list, which between
    // them are the widest, the tallest and the smallest thing the
    // game centres on the glass. Every one of them was drawn at
    // 1.0 -- a quarter of a 1280x720 window -- until this changed.
    for (w, h) in [(1280.0f32, 720.0), (1920.0, 1080.0), (2712.0, 1220.0)] {
        let layout = Layout::for_screen(w / h, 1.0);
        for (extent, name) in
            [((0.99f32, 0.43f32), "the pack"), ((0.56, 0.70), "the hearth"), ((0.35, 0.26), "a job list")]
        {
            let scale = layout.fit(extent);
            assert!(
                scale > 1.2,
                "at {w}x{h} {name} still draws at {scale} with the setting untouched",
            );
        }
    }
    // ...and it is still the glass that stops it, not the cap: a
    // window with no room gives none away.
    let cramped = Layout::for_screen(1.0, 1.0);
    assert_eq!(cramped.fit((1.2, 1.1)), 1.0, "a screen already past the glass was grown");
}

#[test]
fn the_interface_size_setting_actually_changes_the_interface() {
    // **The bug this replaced.** One `fit_scale` for the whole
    // interface capped everything at `1.0 / 0.95` -- a number with
    // no screen in it -- so every device answered 1.05 to every
    // request. Moving the setting did nothing anybody could see.
    //
    // What has to hold now: each step of the setting is a step of
    // the interface, on both shapes of screen.
    for aspect in [16.0f32 / 9.0, 2712.0 / 1220.0] {
        let mut previous = 0.0;
        for requested in [1.0f32, 1.25, 1.5, 2.0, 3.0, 4.0] {
            let layout = Layout::for_screen(aspect, requested);
            let row = layout.at(0.105);
            assert!(
                row > previous * 1.05,
                "at {aspect:.2}, {requested} draws a row {row}, barely past {previous}",
            );
            previous = row;
        }
    }
}

#[test]
fn nothing_a_screen_draws_ends_up_off_the_window() {
    // The property the old global cap was protecting, kept: a
    // screen grown to `fit` its extent stays inside the window,
    // whatever is asked for and whatever shape the window is.
    for (w, h) in [(1920.0f32, 1080.0f32), (2712.0, 1220.0), (1620.0, 1080.0), (720.0, 1280.0)] {
        let aspect = w / h;
        for requested in [1.0f32, 1.5, 2.0, 4.0] {
            let layout = Layout::for_screen(aspect, requested);
            for extent in [(1.15f32, 0.95f32), (0.62, 0.50), (1.30, 0.72)] {
                let scale = layout.fit(extent);
                // The ceiling moved with rule 1: a screen takes the
                // room first and the setting multiplies that, so the
                // most it can come to is `requested * NATURAL_GROWTH`
                // -- and the glass, checked below, is what actually
                // binds on every window in this list.
                assert!(
                    scale <= requested * NATURAL_GROWTH + 1e-3,
                    "asked for {requested}, got {scale}",
                );
                assert!(scale >= 1.0, "shrank the interface to {scale}");
                // A screen already too big for the window at its
                // authored size -- the settings panel on a phone
                // held upright -- is clipped whatever happens, and
                // shrinking it would make it unreadable as well as
                // cut off. What must never happen is *growing* one
                // past the glass.
                if scale <= 1.0 {
                    continue;
                }
                assert!(
                    extent.0 * scale <= aspect + 1e-3,
                    "at {w}x{h} scale {scale} puts {} off the sides of {}",
                    extent.0 * scale * 2.0,
                    aspect * 2.0,
                );
                assert!(
                    extent.1 * scale <= 1.0 + 1e-3,
                    "at {w}x{h} scale {scale} puts {extent:?} off the top and bottom",
                );
            }
        }
    }
}

#[test]
fn a_panel_widens_into_the_room_a_phone_has_and_no_further() {
    // Width is the one thing a 22:9 screen has spare, and the
    // settings panel was a fixed box in the middle of it.
    let phone = Layout::for_screen(2712.0 / 1220.0, 1.5);
    let half = phone.panel_half_width(1.15);
    assert!(half > 1.15, "the panel did not use the width it was given");
    assert!(
        half <= phone.aspect - SCREEN_MARGIN + 1e-4,
        "the panel {half} reaches past the edge at {}",
        phone.aspect,
    );
    // ...and on a narrow window it stops at the glass rather than
    // hanging off both sides.
    let tall = Layout::for_screen(0.6, 4.0);
    assert!(tall.panel_half_width(1.15) <= 1.15 + 1e-4);
}

#[test]
fn a_click_lands_on_the_screen_that_was_grown_under_it() {
    // The invariant a per-screen scale can break silently: the
    // frame loop grows a screen about the centre by `fit`, so a
    // click has to be divided by that same number or the button is
    // drawn under the finger and answers half a screen away.
    let layout = Layout::for_screen(2712.0 / 1220.0, 2.0);
    let scale = layout.fit((0.62, 0.50));
    assert!(scale > 1.0, "a screen with room to grow did not grow");
    for point in [(0.0f32, 0.0f32), (0.4, -0.3), (-0.55, 0.45)] {
        // Where the frame loop would draw a widget authored here.
        let drawn = (point.0 * scale, point.1 * scale);
        let (back_x, back_y) = layout.hit(drawn, scale);
        assert!(
            (back_x - point.0).abs() < 1e-4 && (back_y - point.1).abs() < 1e-4,
            "{point:?} was drawn at {drawn:?} and read back as ({back_x}, {back_y})",
        );
    }
}

#[test]
fn a_finger_is_a_floor_only_where_there_is_a_finger() {
    let phone = Layout::for_screen(2712.0 / 1220.0, 1.5);
    if phone.is_touch() {
        assert!(phone.finger() > 0.14, "a finger came out at {}", phone.finger());
    } else {
        assert_eq!(phone.finger(), 0.0, "a desktop has no finger");
    }
}

#[test]
fn a_bigger_interface_is_still_clicked_where_it_is_drawn() {
    // **The one invariant a UI scale can break silently.** The
    // vertex shader multiplies every interface position by the
    // scale; this divides by it. If the two ever disagree the
    // interface still looks right and simply stops responding
    // where it is -- a button drawn under the finger that answers
    // half a screen away, which reads as "touch is broken" rather
    // than as an arithmetic error.
    //
    // Checked by round-tripping: take a point in interface space,
    // work out which pixel the shader would put it at, and ask
    // `cursor_to_ui` to name the point again.
    let size = (2712u32, 1220u32);
    let (w, h) = (size.0 as f32, size.1 as f32);
    let aspect = w / h;

    for scale in [1.0f32, 1.5, 2.0, 4.0] {
        for point in [(0.0f32, 0.0f32), (0.4, -0.7), (-0.9, 0.2)] {
            // What the shader does: scale, then squash x by the
            // aspect, giving normalised device coordinates.
            let ndc_x = point.0 * scale / aspect;
            let ndc_y = point.1 * scale;
            // ...and what the window system does with those.
            let pixel_x = ((ndc_x + 1.0) / 2.0 * w) as f64;
            let pixel_y = ((1.0 - ndc_y) / 2.0 * h) as f64;

            let (back_x, back_y) = cursor_to_ui((pixel_x, pixel_y), size, scale);
            assert!(
                (back_x - point.0).abs() < 1e-3 && (back_y - point.1).abs() < 1e-3,
                "at scale {scale}: {point:?} was drawn at ({pixel_x:.0}, {pixel_y:.0})                      and read back as ({back_x}, {back_y})",
            );
        }
    }
}

#[test]
fn a_scale_of_one_is_the_mapping_the_desktop_always_had() {
    // The desktop path has to be untouched by the existence of the
    // scale: the centre of the window is the centre of the
    // interface, the left edge is minus the aspect, and the top is
    // one. Spelled out rather than compared against itself, which
    // would pass however wrong the function became.
    let size = (1920u32, 1080u32);
    let aspect = 1920.0 / 1080.0;
    let (x, y) = cursor_to_ui((960.0, 540.0), size, 1.0);
    assert!(x.abs() < 1e-3 && y.abs() < 1e-3, "middle came out at ({x}, {y})");
    let (x, y) = cursor_to_ui((0.0, 0.0), size, 1.0);
    assert!((x + aspect).abs() < 1e-3 && (y - 1.0).abs() < 1e-3);
}

#[test]
fn the_cursor_maps_to_where_the_geometry_is_drawn() {
    // The centre of the window is the centre of UI space, whatever
    // the aspect ratio.
    for size in [(1280u32, 720u32), (800, 800), (3440, 1440)] {
        let (x, y) = cursor_to_ui((size.0 as f64 / 2.0, size.1 as f64 / 2.0), size, 1.0);
        assert!(x.abs() < 1e-5 && y.abs() < 1e-5, "{size:?} gave ({x}, {y})");
    }
}

#[test]
fn the_cursor_mapping_inverts_the_shaders_aspect_divide() {
    // A button drawn at x = 0.5 must be clickable at the pixel the
    // shader puts it at: ndc 0.5/aspect, i.e. that fraction across
    // the window.
    let size = (1600u32, 900u32);
    let aspect = 1600.0 / 900.0;
    let ndc_x = 0.5 / aspect;
    let pixel_x = ((ndc_x + 1.0) / 2.0) * 1600.0;
    let (x, _) = cursor_to_ui((pixel_x, 450.0), size, 1.0);
    assert!((x - 0.5).abs() < 1e-4, "expected 0.5, got {x}");
}

#[test]
fn the_top_left_of_the_window_is_the_top_left_of_ui_space() {
    let (x, y) = cursor_to_ui((0.0, 0.0), (1280, 720), 1.0);
    assert!(y > 0.99, "y should be at the top, got {y}");
    assert!(x < -1.7, "x should be at the left edge, got {x}");
}

#[test]
fn a_rect_contains_its_own_centre_and_not_a_point_outside() {
    let r = Rect::centred(0.0, 0.0, 1.0, 0.2);
    assert!(r.contains(0.0, 0.0));
    assert!(r.contains(0.49, 0.09));
    assert!(!r.contains(0.51, 0.0));
    assert!(!r.contains(0.0, 0.11));
}

#[test]
fn buttons_stacked_by_a_layout_do_not_overlap() {
    let first = Rect::centred(0.0, 0.3, 1.0, 0.09);
    let second = Rect::centred(0.0, 0.3 - 0.12, 1.0, 0.09);
    assert!(second.y1 < first.y0, "adjacent buttons overlap");
}

/// **The stone screens write at the five named sizes and at no
/// others**, and this reads the source to say so.
///
/// ## Why a test that parses Rust
///
/// Because the property is about what somebody types. Every other
/// way of checking it needs the scale to stop being an `f32`, and
/// making it a newtype means touching a hundred call sites in six
/// files to catch a mistake nobody makes twice a year. What this
/// costs is forty lines of bracket matching; what it buys is that
/// `p.text(..., 0.62, ...)` -- the exact line that gave one screen
/// two captions at two sizes -- cannot be committed again.
///
/// ## What it allows
///
/// A named size, a variable, or a call. `fitted_scale(word,
/// size::caption(), room, 0.7)` is *right*: the ceiling is one of the
/// five and the floor is how far a long word may come down before it
/// is left to overflow. What it refuses is a scale argument that
/// *starts* with a digit, which is the shape every one of the
/// thirteen sizes had.
///
/// ## What it does not cover
///
/// The HUD and the menu. They are different surfaces and they have
/// always had sizes of their own -- see the note on `widgets::size`.
#[test]
fn the_stone_screens_write_at_the_named_sizes_and_at_no_others() {
    // The screens the player was talking about: the pack, the
    // things that share its widgets, and the journal's pages.
    let sources: [(&str, &str); 9] = [
        ("inventory_screen.rs", include_str!("inventory_screen.rs")),
        ("chest_screen.rs", include_str!("chest_screen.rs")),
        ("station_screen.rs", include_str!("station_screen.rs")),
        ("mannequin.rs", include_str!("mannequin.rs")),
        ("ladder_screen.rs", include_str!("ladder_screen.rs")),
        ("recipe_book.rs", include_str!("recipe_book.rs")),
        ("give_screen.rs", include_str!("give_screen.rs")),
        ("map_screen.rs", include_str!("map_screen.rs")),
        ("journal.rs", include_str!("journal.rs")),
    ];
    // Which argument of each call is the size.
    let calls: [(&str, usize); 5] = [
        (".text(", 3),
        (".text_centred(", 3),
        (".label_in(", 2),
        (".label_left(", 3),
        (".label_in_two_tones(", 2),
    ];
    let mut offenders = Vec::new();
    for (name, source) in sources {
        for (call, index) in calls {
            let mut from = 0;
            while let Some(at) = source[from..].find(call) {
                let open = from + at + call.len();
                from = open;
                let Some(args) = balanced(&source[open..]) else {
                    continue;
                };
                let Some(scale) = split_top_level(args).into_iter().nth(index) else {
                    continue;
                };
                let scale = scale.trim();
                if scale.starts_with(|c: char| c.is_ascii_digit()) {
                    let line = source[..open].matches('\n').count() + 1;
                    offenders.push(format!("{name}:{line} writes at {scale}"));
                }
            }
        }
    }
    // ...and the back door: a file that writes `SCALE` at the call
    // site and defines `const SCALE: f32 = 0.62;` ten lines up has
    // named nothing. Every `*_SCALE` on these screens has to be one
    // of the five or derived from one.
    for (name, source) in sources {
        for (at, text) in source.lines().enumerate() {
            let text = text.trim();
            // The map's zoom is a scale too and it is not a text
            // one: `MIN_SCALE` is blocks to the pixel. Named here
            // rather than guessed from the identifier, because a
            // guess is how a real offender gets waved through.
            let zoom = ["MIN_SCALE", "MAX_SCALE", "DEFAULT_SCALE"]
                .iter()
                .any(|name| text.contains(name));
            let is_size = text.starts_with("const ")
                && text.contains("SCALE")
                && text.contains(": f32 =")
                && !zoom;
            if is_size && !text.contains("size::") {
                offenders.push(format!("{name}:{} defines {text}", at + 1));
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "a size nobody named -- use one of `widgets::size`:\n{}",
        offenders.join("\n"),
    );
    // ...and the scan itself has to be doing something, or a
    // refactor that renamed `text` would make this pass forever.
    assert!(
        sources.iter().any(|(_, s)| s.contains("size::caption()")),
        "the scan found no named sizes at all: has `Painter::text` been renamed?",
    );
}

/// The text of a call's arguments: everything up to the `)` that
/// closes the `(` just consumed.
#[cfg(test)]
fn balanced(after_open: &str) -> Option<&str> {
    let mut depth = 1usize;
    for (at, c) in after_open.char_indices() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&after_open[..at]);
                }
            }
            _ => {}
        }
    }
    None
}

/// Splits on the commas that are not inside a nested call.
#[cfg(test)]
fn split_top_level(args: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let (mut depth, mut start) = (0usize, 0usize);
    for (at, c) in args.char_indices() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                parts.push(&args[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    parts.push(&args[start..]);
    parts
}


#[test]
fn text_starts_where_it_is_asked_to() {
    let mut p = Painter::new(crate::engine::texture::FontAtlas::for_test());
    p.text("AB", -0.4, 0.0, 1.0, ink::text());
    let min = p.vertices.iter().map(|v| v.position[0]).fold(f32::MAX, f32::min);
    assert!((min + 0.4).abs() < 1e-6, "text drifted to {min}");
}

#[test]
fn centred_text_is_actually_centred() {
    // Each character is one quad spanning its whole cell, and the
    // last cell carries the blank spacing column on its right. The
    // drawn geometry therefore runs from -ink/2 to -ink/2 + advance,
    // and it is the *ink* that sits centred. Asserting plain
    // symmetry would be asserting that the gap after the last letter
    // is part of the word.
    for text in ["HELLO", "MM", "NUN", "i", "Server 1"] {
        let mut p = Painter::new(crate::engine::texture::FontAtlas::for_test());
        p.text_centred(text, 0.0, 0.0, 1.0, ink::text());
        let min = p.vertices.iter().map(|v| v.position[0]).fold(f32::MAX, f32::min);
        let max = p.vertices.iter().map(|v| v.position[0]).fold(f32::MIN, f32::max);

        let ink = ink_width(text, 1.0);
        assert!((min + ink / 2.0).abs() < 1e-4, "{text:?} starts at {min}");
        assert!(
            (max - (ink / 2.0 + PIXEL)).abs() < 1e-4,
            "{text:?} ends at {max}"
        );
    }
}

#[test]
fn a_character_is_one_quad_and_a_space_is_none() {
    // The whole reason the font became an atlas. It used to emit a
    // quad per lit pixel -- about twelve a character -- which made
    // the debug panel forty thousand vertices a frame.
    let mut p = Painter::new(crate::engine::texture::FontAtlas::for_test());
    p.text("AB", 0.0, 0.0, 1.0, ink::text());
    assert_eq!(p.vertices.len(), 12, "two characters is two quads");

    let mut p = Painter::new(crate::engine::texture::FontAtlas::for_test());
    p.text("A B", 0.0, 0.0, 1.0, ink::text());
    assert_eq!(p.vertices.len(), 12, "a space should draw nothing");
}

#[test]
fn a_space_still_advances_the_pen() {
    // Drawing nothing must not mean occupying nothing, or every
    // aligned column of text collapses.
    let mut p = Painter::new(crate::engine::texture::FontAtlas::for_test());
    p.text("A B", 0.0, 0.0, 1.0, ink::text());
    let max = p.vertices.iter().map(|v| v.position[0]).fold(f32::MIN, f32::max);
    assert!((max - measure("A B", 1.0)).abs() < 1e-4, "got {max}");
}

#[test]
fn every_character_samples_its_own_corner_of_the_font() {
    let atlas = crate::engine::texture::FontAtlas::for_test();
    assert_ne!(atlas.place('A'), atlas.place('B'));
    // Anything the font has no glyph for lands on the placeholder
    // layer, which is visible -- the same promise `font::glyph`
    // makes.
    assert_eq!(atlas.place('\u{2603}'), (0, 0.0, 0.0));
    assert_ne!(atlas.place(' ').0, 0, "space has a place, it is just blank");
}

#[test]
fn centring_never_drifts_by_more_than_the_grid_it_sits_on() {
    // Narrow end glyphs ('1', 'i') do not fill their cells, so the
    // ink is a little off centre even though the cells are not.
    // What must hold is that the error stays inside one cell --
    // anything more would be a layout bug, not a fixed-grid font.
    let cell = PIXEL * f32::from(GLYPH_WIDTH as u8);
    for text in ["Server 1", "i", "gyp", "127.0.0.1:7878"] {
        let mut p = Painter::new(crate::engine::texture::FontAtlas::for_test());
        p.text_centred(text, 0.0, 0.0, 1.0, ink::text());
        let min = p.vertices.iter().map(|v| v.position[0]).fold(f32::MAX, f32::min);
        let max = p.vertices.iter().map(|v| v.position[0]).fold(f32::MIN, f32::max);
        assert!(
            (min + max).abs() < cell,
            "{text:?} is {} off centre, more than one cell",
            (min + max).abs()
        );
    }
}

#[test]
fn the_ink_is_narrower_than_the_advance_by_exactly_one_column() {
    let advance = measure("AB", 1.0);
    assert!((advance - ink_width("AB", 1.0) - PIXEL).abs() < 1e-6);
    assert_eq!(ink_width("", 1.0), 0.0);
}

#[test]
fn scaling_text_scales_it() {
    assert!(measure("HELLO", 2.0) > measure("HELLO", 1.0) * 1.9);
    assert!(line_height(2.0) > line_height(1.0));
}

#[test]
fn a_field_shows_the_end_of_an_over_long_value() {
    // While typing an address, the character just entered has to be
    // visible; clipping the tail would hide it.
    let mut p = Painter::new(crate::engine::texture::FontAtlas::for_test());
    let rect = Rect::centred(0.0, 0.0, 0.4, 0.08);
    let long = "abcdefghijklmnopqrstuvwxyz0123456789";
    p.field(rect, long, true, true);
    let max = p.vertices.iter().map(|v| v.position[0]).fold(f32::MIN, f32::max);
    // The caret sits just past the last glyph, and both must be
    // inside the field.
    assert!(max <= rect.x1 + 0.01, "text overflowed the field to {max}");
}

#[test]
fn an_unfocused_field_draws_no_caret() {
    let mut focused = Painter::new(crate::engine::texture::FontAtlas::for_test());
    focused.field(Rect::centred(0.0, 0.0, 0.4, 0.08), "ab", true, true);
    let mut blurred = Painter::new(crate::engine::texture::FontAtlas::for_test());
    blurred.field(Rect::centred(0.0, 0.0, 0.4, 0.08), "ab", false, true);
    assert!(focused.vertices.len() > blurred.vertices.len());
}

#[test]
fn a_hovered_button_looks_different_from_an_idle_one() {
    let rect = Rect::centred(0.0, 0.0, 0.6, 0.09);
    let mut idle = Painter::new(crate::engine::texture::FontAtlas::for_test());
    idle.button(rect, "PLAY", false, true);
    let mut hovered = Painter::new(crate::engine::texture::FontAtlas::for_test());
    hovered.button(rect, "PLAY", true, true);
    assert_eq!(idle.vertices.len(), hovered.vertices.len());
    assert_ne!(
        idle.vertices[0].tint, hovered.vertices[0].tint,
        "hover must be visible"
    );
}

#[test]
fn the_scrim_covers_a_very_wide_window() {
    // The aspect divide shrinks x; a scrim that stopped at ±1 would
    // leave the world showing down both sides of an ultrawide.
    let mut p = Painter::new(crate::engine::texture::FontAtlas::for_test());
    p.scrim(SCRIM);
    let max = p.vertices.iter().map(|v| v.position[0]).fold(f32::MIN, f32::max);
    assert!(max >= 4.0, "scrim only reaches {max}");
}

#[test]
fn a_two_line_row_stays_inside_its_row() {
    // Regression: the name was centred in the top half of the row
    // and the detail in the bottom half, which only worked while
    // the font had no descenders. The cell is two rows taller than
    // the cap height, and the name started hanging out of the top.
    let rect = Rect::centred(0.0, 0.0, 1.8, 0.11);
    let mut p = Painter::new(crate::engine::texture::FontAtlas::for_test());
    // Deliberately full of descenders and tall capitals.
    p.row_labels(rect, 0.025, "Jumpy gqpy World", ink::text(), "seed 9   3 d ago", ink::faded(), 1.0);

    let top = p.vertices.iter().map(|v| v.position[1]).fold(f32::MIN, f32::max);
    let bottom = p.vertices.iter().map(|v| v.position[1]).fold(f32::MAX, f32::min);
    assert!(top <= rect.y1, "text hangs {} above the row", top - rect.y1);
    assert!(bottom >= rect.y0, "text hangs {} below the row", rect.y0 - bottom);
}

#[test]
fn the_two_lines_of_a_row_do_not_collide() {
    let rect = Rect::centred(0.0, 0.0, 1.8, 0.11);
    let mut p = Painter::new(crate::engine::texture::FontAtlas::for_test());
    // 'y' descends on the first line, 'd' ascends on the second.
    p.row_labels(rect, 0.025, "yyy", ink::text(), "ddd", ink::faded(), 1.0);
    let mid = rect.centre_y();
    let upper_bottom = p
        .vertices
        .iter()
        .filter(|v| v.tint == ink::text())
        .map(|v| v.position[1])
        .fold(f32::MAX, f32::min);
    let lower_top = p
        .vertices
        .iter()
        .filter(|v| v.tint == ink::faded())
        .map(|v| v.position[1])
        .fold(f32::MIN, f32::max);
    assert!(upper_bottom >= lower_top, "the descenders overlap the line below");
    let _ = mid;
}

#[test]
fn a_long_name_is_truncated_rather_than_running_out_of_the_panel() {
    let rect = Rect::centred(0.0, 0.0, 0.6, 0.11);
    let mut p = Painter::new(crate::engine::texture::FontAtlas::for_test());
    p.row_labels(rect, 0.025, &"W".repeat(80), ink::text(), &"a".repeat(80), ink::faded(), 1.0);
    let right = p.vertices.iter().map(|v| v.position[0]).fold(f32::MIN, f32::max);
    assert!(right <= rect.x1, "text runs {} past the row", right - rect.x1);
}

#[test]
fn truncation_is_visible_rather_than_a_silent_cut() {
    // A name that merely stops looks like the name, and the player
    // cannot tell that this is not the server they meant.
    let wide = measure("ABCDEFGHIJ", 1.0);
    let shortened = fit("ABCDEFGHIJKLMNOP", 1.0, wide);
    assert!(shortened.ends_with(".."), "got {shortened:?}");
    assert!(measure(&shortened, 1.0) <= wide);
    // Something that already fits is left exactly alone.
    assert_eq!(fit("ABC", 1.0, wide), "ABC");
}

#[test]
fn fitting_into_no_space_at_all_does_not_panic() {
    assert_eq!(fit("anything", 1.0, 0.0), "");
    assert_eq!(fit("", 1.0, 1.0), "");
}

#[test]
fn a_disabled_setting_row_is_visibly_greyed() {
    let rect = Rect::centred(0.0, 0.0, 1.5, 0.1);
    let mut on = Painter::new(crate::engine::texture::FontAtlas::for_test());
    on.setting_row(rect, "FOG", "ON", true, RowStyle { text: 1.0, value: 1.0, controls: CONTROL_COLUMN });
    let mut off = Painter::new(crate::engine::texture::FontAtlas::for_test());
    off.setting_row(rect, "FOG", "ON", false, RowStyle { text: 1.0, value: 1.0, controls: CONTROL_COLUMN });
    assert_eq!(on.vertices.len(), off.vertices.len());
    assert_ne!(
        on.vertices.last().unwrap().tint,
        off.vertices.last().unwrap().tint,
        "a setting that does nothing must not look active"
    );
}

#[test]
fn long_errors_wrap_instead_of_running_off_screen() {
    let long = format!("{} {} {}", "a".repeat(20), "b".repeat(20), "c".repeat(20));
    let wrapped = wrap(&long, 25);
    assert!(wrapped.len() >= 3);
    assert!(wrapped.iter().all(|line| line.chars().count() <= 25));
}

// ---- the skin ----

/// Where the skin's pictures are put in these tests.
///
/// Well past the font's stand-in, which is one layer a glyph from
/// one (`FontAtlas::for_test`): a skin laid on top of those would
/// have `dump_to_png` drawing panels as letters.
const A_SKIN: u32 = 900;

/// The box a painter's whole output occupies.
fn drawn_bounds(vertices: &[HotbarVertex]) -> (f32, f32, f32, f32) {
    vertices.iter().fold(
        (f32::MAX, f32::MAX, f32::MIN, f32::MIN),
        |(x0, y0, x1, y1), v| {
            (
                x0.min(v.position[0]),
                y0.min(v.position[1]),
                x1.max(v.position[0]),
                y1.max(v.position[1]),
            )
        },
    )
}

#[test]
fn the_skin_covers_its_rectangle_and_nothing_outside_it() {
    // Rule 7 of this file, for the pictures: a widget that drew a
    // texel past its own rectangle would be a widget whose hit test
    // is a rectangle smaller than the thing a player can see, and
    // the panel beside it would be overlapped by a frame nobody
    // asked for. Every shape, at a size that makes the frame small
    // against the field and at one that makes it larger than half
    // the widget -- which is where the corners have to be squeezed.
    for rect in [
        Rect::new(-0.62, -0.38, 0.71, 0.44),
        Rect::new(-0.04, -0.011, 0.04, 0.011),
    ] {
        for piece in Piece::ALL {
            // A textured theme: a flat one draws no pictures at all.
            let mut p = with_skin(A_SKIN, || Painter::onto_themed(crate::engine::texture::FontAtlas::for_test(), Vec::new(), Theme::STONE));
            assert!(p.nine(rect, piece, Theme::STONE.panel, Some(FIELD_TILE)));
            let vertices = p.into_vertices();
            assert!(!vertices.is_empty(), "{piece:?} drew nothing");
            let (x0, y0, x1, y1) = drawn_bounds(&vertices);
            for (drawn, asked, side) in [
                (x0, rect.x0, "left"),
                (y0, rect.y0, "bottom"),
                (x1, rect.x1, "right"),
                (y1, rect.y1, "top"),
            ] {
                assert!(
                    (drawn - asked).abs() < 1e-5,
                    "{piece:?} drew its {side} edge at {drawn}, not at {asked}",
                );
            }
        }
    }
}

#[test]
fn a_button_is_drawn_on_the_same_rectangle_with_the_skin_and_without_it() {
    // The one property the whole change rests on. Every hit test in
    // this interface is a `Rect::contains` against the rectangle the
    // widget was drawn on, so as long as the pictures fill exactly
    // what the fills and bevels filled, not one of them had to
    // move -- and this is the test that says so rather than the
    // comment claiming it.
    let rect = Rect::new(-0.31, -0.062, 0.29, 0.058);
    let draw = || {
        let mut p = Painter::default();
        p.button(rect, "GO", true, true);
        drawn_bounds(&p.into_vertices())
    };
    let plain = draw();
    let skinned = with_skin(A_SKIN, draw);
    for (a, b) in [
        (plain.0, skinned.0),
        (plain.1, skinned.1),
        (plain.2, skinned.2),
        (plain.3, skinned.3),
    ] {
        assert!((a - b).abs() < 1e-5, "the skin moved a button's edge: {a} against {b}");
    }
    assert!((plain.0 - rect.x0).abs() < 1e-5, "a button is not drawn on its own rectangle");
    assert!((plain.2 - rect.x1).abs() < 1e-5, "a button is not drawn on its own rectangle");
}

#[test]
fn a_flat_cell_is_a_fill_and_four_hairlines_inside_its_own_rectangle() {
    // Charcoal draws no pictures (`Theme::flat`): a slot is its recess
    // and an edge a hairline wide, all of it inside the rectangle the
    // pack hit-tests -- five quads, the price the picture once saved,
    // paid back for a slot that reads at a glance.
    let cell = Rect::new(-0.05, -0.05, 0.05, 0.05);
    let mut p = with_skin(A_SKIN, || Painter::onto_themed(crate::engine::texture::FontAtlas::for_test(), Vec::new(), Theme::CHARCOAL));
    p.cell(cell, WELL);
    let vertices = p.into_vertices();
    assert_eq!(vertices.len(), 30, "a flat cell is a fill and four hairlines");
    let (x0, y0, x1, y1) = drawn_bounds(&vertices);
    assert!((x0 - cell.x0).abs() < 1e-5 && (y0 - cell.y0).abs() < 1e-5);
    assert!((x1 - cell.x1).abs() < 1e-5 && (y1 - cell.y1).abs() < 1e-5);
}

#[test]
fn a_textured_cell_is_one_quad_and_it_is_the_cell() {
    // The pack draws forty of these a frame and the belt ten more,
    // so "one quad" is a cost as well as a look: it was five before
    // (a fill and four bevel edges) and the picture carries all
    // five. If this ever goes back up, the pack's vertex count goes
    // up with it.
    let cell = Rect::new(-0.05, -0.05, 0.05, 0.05);
    let mut p = with_skin(A_SKIN, || Painter::onto_themed(crate::engine::texture::FontAtlas::for_test(), Vec::new(), Theme::STONE));
    p.cell(cell, WELL);
    let vertices = p.into_vertices();
    assert_eq!(vertices.len(), 6, "a cell is one quad");
    let (x0, y0, x1, y1) = drawn_bounds(&vertices);
    assert!((x0 - cell.x0).abs() < 1e-5 && (y0 - cell.y0).abs() < 1e-5);
    assert!((x1 - cell.x1).abs() < 1e-5 && (y1 - cell.y1).abs() < 1e-5);
}

#[test]
fn a_tiled_field_ends_exactly_where_it_was_asked_to() {
    // A tile that rounded up to a whole one would hang a texel or
    // two past the panel -- see `spans`. Run over a span that is
    // not a whole number of tiles, which is every real panel.
    let runs = spans(-0.5, 0.42, 0.25, 0.75, Some(0.1));
    assert!(runs.len() > 1, "a span nine tiles long came back whole");
    assert!((runs[0].0 + 0.5).abs() < 1e-6, "the first tile does not start at the edge");
    let last = *runs.last().expect("a tile");
    assert!((last.1 - 0.42).abs() < 1e-6, "the last tile runs past the edge");
    let share = (last.1 - last.0) / 0.1;
    assert!(
        (last.3 - (0.25 + share * 0.5)).abs() < 1e-6,
        "the last tile is short and its picture is not",
    );
    for pair in runs.windows(2) {
        assert!((pair[0].1 - pair[1].0).abs() < 1e-6, "a seam between two tiles");
    }
}

#[test]
fn every_piece_of_the_skin_is_the_picture_the_atlas_loads_for_it() {
    // The lookup is arithmetic -- base plus piece number -- so the
    // two lists are one list written twice. A picture moved in
    // either draws a button where a slot belongs, at run time, on a
    // graphics card, with nothing anywhere to say so.
    use crate::engine::texture::{EXTRA_TEXTURES, EXTRA_STRETCHED_LEATHER, EXTRA_UI_SKIN, UI_SKIN_PIECES};
    assert_eq!(UI_SKIN_PIECES, Piece::ALL.len(), "the run is not as long as the skin");
    for (index, piece) in Piece::ALL.into_iter().enumerate() {
        assert_eq!(piece.file(), EXTRA_TEXTURES[EXTRA_UI_SKIN + index], "{piece:?}");
        assert!(
            crate::embedded::texture(piece.file()).is_some(),
            "{piece:?} names {} and nothing is compiled in under it",
            piece.file(),
        );
        assert_eq!(Skin::at(100).layer(piece), Some(100 + index as u32));
        assert_eq!(Skin::NONE.layer(piece), None);
    }
    // ...and the run really is at the end of the list, which is what
    // `EXTRA_STRETCHED_LEATHER` is now derived from.
    assert_eq!(EXTRA_TEXTURES[EXTRA_STRETCHED_LEATHER], "hide/stretched_leather.png");
    assert_eq!(EXTRA_UI_SKIN + UI_SKIN_PIECES, EXTRA_TEXTURES.len());
}

#[test]
fn the_skin_shades_a_surface_without_moving_the_colour_under_it() {
    // Every contrast in this file is measured against `Theme`'s own
    // numbers -- `small_text_is_readable_against_everything_it_is_drawn_on`
    // and its neighbours. Those measurements are truthful only while
    // the middle of a surface's picture leaves the theme's colour
    // where it is: a field drawn a third dark would make a panel a
    // third darker than every number in this file says it is, and
    // every one of those tests would be passing about a screen that
    // no longer exists.
    //
    // The states are deliberately not in this list. A hovered board
    // is *meant* to be lighter than its theme colour and a pressed
    // one darker -- that difference is the whole of what they say.
    let linear = |byte: u8| {
        let c = byte as f32 / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    for piece in [Piece::Panel, Piece::Tray, Piece::Well, Piece::Track, Piece::Slot, Piece::Button] {
        let bytes = crate::embedded::texture(piece.file()).expect("a skin picture");
        let picture = image::load_from_memory(bytes).expect("a png").to_rgba8();
        let middle = picture.get_pixel(picture.width() / 2, picture.height() / 2).0;
        let multiplier = linear(middle[0]) * SKIN_GAIN;
        assert!(
            (multiplier - 1.0).abs() < 0.15,
            "the middle of {} multiplies its surface by {multiplier:.2}",
            piece.file(),
        );
        assert_eq!(middle[3], 255, "{} is a surface and has to be opaque", piece.file());
    }
}

/// **A tiled surface has no blotch in it for the eye to see repeat,
/// and it is still a surface rather than a flat fill.**
///
/// The player's words were "пятна повторяющиеся": the panel's field
/// had a darker pore in it, and a field tiled a dozen times across the
/// pack drew the pore a dozen times in a grid. A repeat is seen through
/// a *feature*, so what is measured is the biggest feature -- the mean
/// of the worst four-by-four patch against the mean of the whole field.
/// The pore made that 12% on the panel; grain makes it about 1%. The
/// other half keeps the fix from being "draw nothing": the grain has to
/// be there, texel to texel, or the hide is a sheet of plastic.
#[test]
fn a_surfaces_grain_has_no_blotch_to_repeat_and_is_not_a_flat_fill() {
    let linear = |byte: u8| {
        let c = byte as f32 / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    for piece in [Piece::Panel, Piece::Tray, Piece::Well, Piece::Track] {
        let bytes = crate::embedded::texture(piece.file()).expect("a skin picture");
        let picture = image::load_from_memory(bytes).expect("a png").to_rgba8();
        let border = piece.border_texels() as u32;
        let side = picture.width() - 2 * border;
        let at = |x: u32, y: u32| linear(picture.get_pixel(border + x, border + y).0[0]) * SKIN_GAIN;
        let count = (side * side) as f32;
        let mean = (0..side).flat_map(|y| (0..side).map(move |x| (x, y))).map(|(x, y)| at(x, y)).sum::<f32>() / count;
        let spread = ((0..side)
            .flat_map(|y| (0..side).map(move |x| (x, y)))
            .map(|(x, y)| (at(x, y) - mean).powi(2))
            .sum::<f32>()
            / count)
            .sqrt()
            / mean;
        let mut blotch = 0.0f32;
        for y in 0..side - 3 {
            for x in 0..side - 3 {
                let patch = (0..4).flat_map(|j| (0..4).map(move |i| (x + i, y + j))).map(|(x, y)| at(x, y)).sum::<f32>() / 16.0;
                blotch = blotch.max((patch - mean).abs() / mean);
            }
        }
        assert!(
            blotch < 0.02,
            "{} has a patch {:.1}% off its own field: a blotch every tile",
            piece.file(),
            blotch * 100.0,
        );
        assert!(
            spread > 0.01,
            "{} varies by {:.2}% texel to texel: a flat fill, not a surface",
            piece.file(),
            spread * 100.0,
        );
    }
}

#[test]
fn a_whole_screen_of_skin_stays_inside_one_upload() {
    // Tiling a panel's field costs quads, and a number written down
    // in a doc comment is a number that stops being true. The pack
    // is the biggest panel the game draws; this is what it comes to
    // with a full grid of cells on it, and it is here so that a
    // change which makes it ten times that is a red test rather
    // than a stutter somebody notices six months later.
    let mut p = with_skin(A_SKIN, Painter::default);
    p.deep_panel(Rect::new(-1.0, -0.72, 1.0, 0.72));
    // ...and a tray as big as the pack's, which is tiled too now
    // (see `Painter::well`) and was one stretched picture before.
    p.well(Rect::new(-0.95, -0.65, 0.55, 0.05), TRAY);
    for row in 0..4 {
        for column in 0..10 {
            let (x, y) = (-0.9 + column as f32 * 0.09, -0.6 + row as f32 * 0.09);
            p.cell(Rect::new(x, y, x + 0.08, y + 0.08), WELL);
        }
    }
    let quads = p.into_vertices().len() / 6;
    assert!(
        quads < 400,
        "a panel and forty cells came to {quads} quads; the field is tiling too finely",
    );
}

