use super::*;

fn drawn(down: Option<Down>) -> Vec<HotbarVertex> {
    let mut out = Vec::new();
    build_into(FontAtlas::for_test(), down, Language::English, 16.0 / 9.0, 1.5, std::time::Instant::now(), &mut out);
    out
}

#[test]
fn a_player_on_their_feet_sees_no_red_and_one_on_the_ground_is_told_what_gets_them_up() {
    assert!(drawn(None).is_empty(), "a standing player's screen went red");
    let down = Down::new(Cause::Hunger).unwrap();
    let red = drawn(Some(down));
    let quads = 1 + RINGS * 4;
    assert!(red.len() > quads * 6, "the red said nothing: {} vertices", red.len());
    let said: Vec<Msg> = lines(down).into_iter().map(|(msg, _)| msg).collect();
    assert!(said.contains(&Msg::DownedHunger) && said.contains(&Msg::SavedByFood), "{said:?}");
}

#[test]
fn every_cause_that_downs_a_body_names_itself_and_its_rescue() {
    for cause in Cause::ALL {
        let Some(down) = Down::new(cause) else { continue };
        let said = lines(down);
        assert_eq!(said.len(), 3, "{cause:?}");
        assert_ne!(said[0].0, said[1].0);
    }
}

#[test]
fn the_red_stays_at_the_edges_and_leaves_the_crosshair_clear() {
    let aspect = 16.0 / 9.0;
    let reach = RINGS as f32 * RING_DEPTH;
    for (x0, y0, x1, y1, _) in rings(aspect) {
        // Every quad is within `reach` of one edge or another.
        let near_edge = y0 >= 1.0 - reach - 1e-4
            || y1 <= -1.0 + reach + 1e-4
            || x1 <= -aspect + reach + 1e-4
            || x0 >= aspect - reach - 1e-4;
        assert!(near_edge, "a band of red reached ({x0}, {y0})..({x1}, {y1})");
    }
    assert!(reach < 0.5, "the red reaches half way to the crosshair");
}

#[test]
fn on_a_phone_the_give_up_button_is_pressed_where_it_is_drawn() {
    use crate::platform::TouchPhase;
    let aspect = 20.0 / 9.0;
    for ui_scale in [1.0, 1.5] {
        let drawn_rect = widgets::as_a_phone(|| {
            let mut out = Vec::new();
            let down = Down::new(Cause::Wound).unwrap();
            build_into(FontAtlas::for_test(), Some(down), Language::Russian, aspect, ui_scale, std::time::Instant::now(), &mut out);
            // Where the drawing put the button's corners, found by
            // growing its authored rect the way the drawing does.
            let r = give_up_rect(ui_scale);
            let (x0, y0) = (r.x0 * ui_scale, r.y0 * ui_scale);
            let (x1, y1) = (r.x1 * ui_scale, r.y1 * ui_scale);
            let near = |a: f32, b: f32| (a - b).abs() < 1e-4;
            assert!(
                out.iter().any(|v| near(v.position[0], x0) && near(v.position[1], y0))
                    && out.iter().any(|v| near(v.position[0], x1) && near(v.position[1], y1)),
                "no button drawn where give_up_rect says at scale {ui_scale}"
            );
            Rect::new(x0, y0, x1, y1)
        });
        assert!(
            drawn_rect.height() >= widgets::FINGER_SIDE - 1e-4,
            "the give-up button is {} tall on glass, under a finger",
            drawn_rect.height()
        );
        // A finger in the middle of the drawn button, taken back the
        // way the frame loop takes it back.
        let finger = (drawn_rect.centre_x(), drawn_rect.centre_y());
        let authored = widgets::unscale_about(finger, widgets::anchor::CENTRE(aspect), ui_scale);
        let mut button = GiveUpButton::default();
        assert_eq!(button.handle(7, TouchPhase::Started, authored, true, ui_scale), GiveUpTap::Held);
        assert_eq!(button.handle(7, TouchPhase::Ended, authored, true, ui_scale), GiveUpTap::GiveUp);

        // Just outside it, nothing: the look area keeps the finger.
        let outside = widgets::unscale_about(
            (drawn_rect.x1 + 0.02, drawn_rect.centre_y()),
            widgets::anchor::CENTRE(aspect),
            ui_scale,
        );
        assert_eq!(button.handle(8, TouchPhase::Started, outside, true, ui_scale), GiveUpTap::Ignored);
    }
}

#[test]
fn a_thumb_that_lands_on_give_up_and_drags_away_has_not_given_up() {
    use crate::platform::TouchPhase;
    let on = {
        let r = give_up_rect(1.5);
        (r.centre_x(), r.centre_y())
    };
    let mut button = GiveUpButton::default();
    assert_eq!(button.handle(1, TouchPhase::Started, on, true, 1.5), GiveUpTap::Held);
    assert_eq!(button.handle(1, TouchPhase::Moved, (1.2, -0.5), true, 1.5), GiveUpTap::Held);
    assert_eq!(button.handle(1, TouchPhase::Ended, (1.2, -0.5), true, 1.5), GiveUpTap::Held);
    // ...and a player on their feet has no button at all.
    assert_eq!(button.handle(2, TouchPhase::Started, on, false, 1.5), GiveUpTap::Ignored);
}

#[test]
fn a_desktop_draws_no_give_up_button_because_it_has_the_key() {
    let down = Down::new(Cause::Wound).unwrap();
    let count = |touch| {
        widgets::with_touch(touch, || {
            let mut out = Vec::new();
            build_into(FontAtlas::for_test(), Some(down), Language::English, 16.0 / 9.0, 1.0, std::time::Instant::now(), &mut out);
            out.len()
        })
    };
    assert!(count(true) > count(false), "the phone's button was not drawn");
}

#[test]
fn the_world_dims_further_as_the_clock_runs_down() {
    let mut down = Down::new(Cause::Wound).unwrap();
    let fresh = drawn(Some(down))[0].tint[3];
    down.tick(down.of * 0.9);
    let spent = drawn(Some(down))[0].tint[3];
    assert!(spent > fresh, "the dim was {fresh} fresh and {spent} nearly spent");
}
