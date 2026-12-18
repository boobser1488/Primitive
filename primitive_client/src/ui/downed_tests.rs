use super::*;

/// The red a screen settles on for `down`: wholly in while on the ground,
/// gone on their feet.
fn settled(down: Option<Down>) -> Red {
    down.map_or(Red::default(), |down| Red::settled(1.0 - down.fraction_left()))
}

fn drawn(down: Option<Down>) -> Vec<HotbarVertex> {
    let mut out = Vec::new();
    build_into(FontAtlas::for_test(), down, settled(down), Language::English, 16.0 / 9.0, 1.5, &mut out);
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
            build_into(FontAtlas::for_test(), Some(down), settled(Some(down)), Language::Russian, aspect, ui_scale, &mut out);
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
            build_into(FontAtlas::for_test(), Some(down), settled(Some(down)), Language::English, 16.0 / 9.0, 1.0, &mut out);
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

/// The red at the edge and the dim over the middle as drawn: the strongest
/// alpha of the edge's colour, and the scrim's. Nought for a screen with none.
fn edge_and_dim(red: Red, down: Option<Down>) -> (f32, f32) {
    let mut out = Vec::new();
    build_into(FontAtlas::for_test(), down, red, Language::English, 16.0 / 9.0, 1.0, &mut out);
    let edge = out.iter().filter(|v| v.tint[..3] == EDGE_RED[..3]).map(|v| v.tint[3]).fold(0.0, f32::max);
    (edge, out.first().map_or(0.0, |v| v.tint[3]))
}

/// The edge as the heartbeat drew it, before [`Red`]: `cos³` at a rate that
/// quickened with the clock, and nothing the frame the death came in.
fn edge_before(since: f32, down: Option<Down>) -> f32 {
    let Some(down) = down else { return 0.0 };
    let spent = 1.0 - down.fraction_left();
    let hz = 1.0 + 1.4 * spent;
    let beat = (0.5 + 0.5 * (since * hz * std::f32::consts::TAU).cos()).powf(3.0);
    EDGE_RED[3] * (0.55 + 0.45 * beat)
}

/// How many times a curve turns from rising to falling or back, ignoring
/// steps too small to see.
fn turns(curve: &[f32]) -> usize {
    let mut last = 0.0f32;
    let mut count = 0;
    for pair in curve.windows(2) {
        let step = pair[1] - pair[0];
        if step.abs() < 1e-5 {
            continue;
        }
        if last != 0.0 && step.signum() != last.signum() {
            count += 1;
        }
        last = step;
    }
    count
}

/// **Bleeding out and dying is one steady close of the red, never a blink**
/// ("когда стекаешь кровью и при смерти экран моргает красным"): played at
/// sixty frames a second through a bar that bleeds and heals at once, ten
/// seconds on the ground, a death and a respawn, the edge rises once, holds
/// through the death, and falls once; no frame moves it by more than an ease
/// can; and the vignette drifts rather than jumps. The heartbeat it replaced
/// turned dozens of times in the same ten seconds.
#[test]
fn bleeding_out_and_dying_close_the_red_in_steadily_and_it_never_blinks() {
    const DT: f32 = 1.0 / 60.0;
    let mut red = Red::default();
    let mut health = 0.6f32;
    let mut down: Option<Down> = None;
    // (edge, dim, vignette, the heartbeat's edge) a frame.
    let mut samples: Vec<(f32, f32, f32, f32)> = Vec::new();
    let record = |samples: &mut Vec<(f32, f32, f32, f32)>, red: Red, down: Option<Down>, since: f32| {
        let (edge, dim) = edge_and_dim(red, down);
        samples.push((edge, dim, red.hurt, edge_before(since, down)));
    };
    let frames = |seconds: f32| (seconds / DT).round() as usize;
    let mut since = 0.0;
    // Bleeding on the feet: a crumb off the bar every quarter second and a
    // smaller one back on the eighth between, down to nothing.
    for frame in 0..frames(3.0) {
        if frame % 15 == 0 {
            health = (health - 0.05).max(0.0);
        } else if frame % 15 == 7 {
            health = (health + 0.02).min(1.0);
        }
        red.step(down, false, crate::hurt_from(health), DT);
        since += DT;
        record(&mut samples, red, down, since);
    }
    let on_feet = samples.len();
    // Down, with the clock running.
    down = Down::new(Cause::Bleeding);
    for _ in 0..frames(10.0) {
        if let Some(down) = down.as_mut() {
            down.tick(DT);
        }
        red.step(down, false, crate::hurt_from(0.0), DT);
        since += DT;
        record(&mut samples, red, down, since);
    }
    let fell = samples.len();
    // Dead: the clock is cleared and the death screen is up.
    down = None;
    for _ in 0..frames(2.0) {
        red.step(down, true, crate::hurt_from(0.0), DT);
        since += DT;
        record(&mut samples, red, down, since);
    }
    let rose = samples.len();
    // Back, whole.
    for _ in 0..frames(5.0) {
        red.step(down, false, crate::hurt_from(1.0), DT);
        since += DT;
        record(&mut samples, red, down, since);
    }

    let edges: Vec<f32> = samples.iter().map(|s| s.0).collect();
    let dims: Vec<f32> = samples.iter().map(|s| s.1).collect();
    let hurts: Vec<f32> = samples.iter().map(|s| s.2).collect();
    let before: Vec<f32> = samples.iter().map(|s| s.3).collect();
    assert!(edges[..on_feet].iter().all(|&e| e == 0.0), "the edge went red on a player still on their feet");
    assert!(edges[on_feet..fell].windows(2).all(|w| w[1] >= w[0] - 1e-6), "the red beat while the player was down");
    assert!(dims[on_feet..fell].windows(2).all(|w| w[1] >= w[0] - 1e-6), "the dim beat while the player was down");
    let at_death = edges[fell - 1];
    assert!(at_death > 0.5, "the red never came in: {at_death}");
    assert!(edges[fell..rose].iter().all(|&e| e == at_death), "the red moved while the death screen came up");
    assert!(edges[rose..].windows(2).all(|w| w[1] <= w[0] + 1e-6), "the red came back while it was going");
    assert_eq!(*edges.last().unwrap(), 0.0, "the red never went");
    assert_eq!(turns(&edges), 1, "the red turned more than once: in, then out");
    let biggest = edges.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
    assert!(biggest < 0.06, "one frame moved the red by {biggest}");
    let jolt = hurts.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
    assert!(jolt < 0.07, "one frame moved the vignette by {jolt}");
    assert!(turns(&before[on_feet..fell]) > 20, "the heartbeat this replaced is not what it was");

    // The picture: the edge before (grey) and after (red), and the vignette
    // (dark), over the whole run.
    if let Some(dir) = std::env::var_os("PRIMITIVE_SCENARIO_SHOTS") {
        let (w, h) = (edges.len() as u32, 220u32);
        let mut picture = image::RgbImage::from_pixel(w, h, image::Rgb([246, 244, 238]));
        for x in [on_feet, fell, rose] {
            for y in 0..h {
                picture.put_pixel(x as u32, y, image::Rgb([200, 200, 200]));
            }
        }
        for (curve, colour) in [(&before, [150, 150, 150]), (&hurts, [40, 30, 30]), (&edges, [200, 20, 20])] {
            for (x, value) in curve.iter().enumerate() {
                let y = h - 10 - (value.clamp(0.0, 1.0) * (h - 20) as f32) as u32;
                for dy in 0..2 {
                    picture.put_pixel(x as u32, (y + dy).min(h - 1), image::Rgb(colour));
                }
            }
        }
        let path = std::path::Path::new(&dir).join("red_over_time.png");
        let _ = std::fs::create_dir_all(&dir);
        picture.save(&path).expect("could not write the curve");
    }
}
