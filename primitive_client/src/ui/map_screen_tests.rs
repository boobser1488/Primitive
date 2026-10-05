use super::*;
use crate::logic::map::{ExploredMap, Tile};
use primitive_shared::types::ChunkPos;

fn body() -> Rect {
    Rect::new(-1.6, -0.8, 1.6, 0.7)
}

fn standing_at(x: f32, z: f32) -> PlayerMark {
    PlayerMark { x, z, yaw: 0.0, known: true }
}

/// Every colour drawn into `body` by one paint of the map.
fn painted(map: &ExploredMap, player: PlayerMark) -> Vec<[f32; 4]> {
    let font = crate::engine::texture::FontAtlas::for_size(32, 1_000);
    let mut p = Painter::onto_themed(font, Vec::new(), crate::ui::style::theme(crate::ui::style::Surface::Reading));
    paint(&mut p, &MapView::default(), map, player, &Landmarks::default(), body(), None, Language::English);
    p.vertices.iter().map(|v| v.tint).collect()
}

#[test]
fn the_arrow_is_drawn_only_for_a_player_who_knows_where_they_are() {
    // The map has north and it has the land; what it does not have is
    // "you are here" for somebody who has written nothing down. See
    // `Journal::placed`, which is what decides `known`.
    let mut map = ExploredMap::new();
    map.insert(ChunkPos::new(0, 0), Tile::uniform(Ground::Grass, 64));
    map.pretend_walked(Vec::new());
    let yellow = |tints: &[[f32; 4]]| tints.contains(&PLAYER);
    assert!(yellow(&painted(&map, standing_at(8.0, 8.0))), "a player who knows where they are has no arrow");
    let lost = PlayerMark { known: false, ..standing_at(8.0, 8.0) };
    assert!(!yellow(&painted(&map, lost)), "the map said you are here to somebody who could not know");
}

#[test]
fn every_map_button_is_pressed_where_it_is_drawn() {
    for aspect_body in [body(), Rect::new(-0.9, -0.8, 0.9, 0.7), Rect::new(-2.3, -0.8, 2.3, 0.7)] {
        for control in CONTROLS {
            let rect = control_rect(control, aspect_body);
            assert_eq!(control_at((rect.centre_x(), rect.centre_y()), aspect_body), Some(control));
            assert!(rect.x0 > aspect_body.x0 && rect.x1 < aspect_body.x1, "{control:?} left the map");
            assert!(rect.y0 > aspect_body.y0 && rect.y1 < aspect_body.y1, "{control:?} left the map");
        }
        for (i, a) in CONTROLS.iter().enumerate() {
            for b in &CONTROLS[i + 1..] {
                let (ra, rb) = (control_rect(*a, aspect_body), control_rect(*b, aspect_body));
                assert!(ra.y1 <= rb.y0 || rb.y1 <= ra.y0, "{a:?} and {b:?} overlap");
            }
        }
    }
}

#[test]
fn the_map_buttons_are_a_finger_wide_on_a_phone() {
    widgets::as_a_phone(|| {
        for control in CONTROLS {
            let rect = control_rect(control, body());
            assert!(rect.width() >= widgets::FINGER_SIDE - 1e-5, "{control:?} is {} wide", rect.width());
        }
    });
}

#[test]
fn unexplored_land_is_drawn_as_nothing_at_all() {
    let map = ExploredMap::new();
    assert!(land_quads(&MapView::default(), &map, standing_at(0.0, 0.0), body()).is_empty());
}

#[test]
fn north_is_up_the_screen_and_east_is_to_the_right() {
    let mut map = ExploredMap::new();
    // One chunk north of a player standing in the middle of chunk
    // (0, 0), and one to the east.
    map.insert(ChunkPos::new(0, -1), Tile::uniform(Ground::Water, 60));
    map.insert(ChunkPos::new(1, 0), Tile::uniform(Ground::Snow, 90));
    map.pretend_walked(Vec::new());
    let player = standing_at(8.0, 8.0);
    let quads = land_quads(&MapView::default(), &map, player, body());
    let water = Ground::Water.colour();
    let middle = (body().centre_x(), body().centre_y());
    let (mut north, mut east) = (false, false);
    for (rect, colour) in &quads {
        if colour[..3] == water {
            assert!(rect.y0 >= middle.1 - 1e-4, "the chunk to the north was drawn below the player");
            north = true;
        } else {
            assert!(rect.x0 >= middle.0 - 1e-4, "the chunk to the east was drawn left of the player");
            east = true;
        }
    }
    assert!(north && east, "a chunk that has been seen was not drawn");
}

#[test]
fn dragging_moves_the_land_with_the_pointer() {
    let mut view = MapView::default();
    let player = standing_at(100.0, -40.0);
    let lake = (130.0, -60.0);
    let before = view.to_screen(body(), player, lake);
    view.drag_by(0.25, -0.1, player);
    let after = view.to_screen(body(), player, lake);
    assert!((after.0 - before.0 - 0.25).abs() < 1e-3, "moved {} across for a drag of 0.25", after.0 - before.0);
    assert!((after.1 - before.1 + 0.1).abs() < 1e-3, "moved {} up for a drag of -0.1", after.1 - before.1);
    assert!(!view.is_following(), "a dragged map snapped back to the player");
}

#[test]
fn zooming_keeps_the_ground_under_the_pointer_where_it_is() {
    let mut view = MapView::default();
    let player = standing_at(12.0, 7.0);
    let pointer = (0.9, -0.3);
    let under = view.to_world(body(), player, pointer);
    view.wheel(-2.0, Some(pointer), body(), player);
    let after = view.to_screen(body(), player, under);
    assert!((after.0 - pointer.0).abs() < 1e-3 && (after.1 - pointer.1).abs() < 1e-3, "{after:?}");
}

/// One notch of the wheel away from the player brings the land
/// closer, the way it does on every other map there is.
///
/// **It went the other way for as long as the map existed**, and the
/// reason was a comment rather than an event: `wheel` said "away
/// from the player is negative", while `platform::Event::MouseWheel`
/// says positive is away and the hotbar two arms up in `lib.rs`
/// reads it that way. Nothing had ever asserted the direction --
/// `zooming_keeps_the_ground_under_the_pointer_where_it_is` passes
/// whichever way round it is -- so the sign lived on a comment.
#[test]
fn pushing_the_wheel_away_from_the_player_brings_the_map_closer() {
    let player = standing_at(0.0, 0.0);
    let mut away = MapView::default();
    away.wheel(1.0, None, body(), player);
    assert!(
        away.scale() > DEFAULT_SCALE,
        "a notch away from the player zoomed out, to {}",
        away.scale(),
    );
    let mut back = MapView::default();
    back.wheel(-1.0, None, body(), player);
    assert!(
        back.scale() < DEFAULT_SCALE,
        "a notch back towards the player zoomed in, to {}",
        back.scale(),
    );
}

/// Two fingers spreading is closer in, and closing is further out.
#[test]
fn spreading_two_fingers_brings_the_land_closer_and_closing_them_takes_it_away() {
    let player = standing_at(40.0, 40.0);
    let centre = (body().centre_x(), body().centre_y());
    let apart = |span: f32| {
        Pinch::between((centre.0 - span / 2.0, centre.1), (centre.0 + span / 2.0, centre.1))
    };

    let mut view = MapView::default();
    view.pinch(apart(0.4), apart(0.8), body(), player);
    assert!(
        (view.scale() / DEFAULT_SCALE - 2.0).abs() < 1e-3,
        "fingers twice as far apart gave {} rather than twice {DEFAULT_SCALE}",
        view.scale(),
    );

    let mut closing = MapView::default();
    closing.pinch(apart(0.8), apart(0.4), body(), player);
    assert!(
        (closing.scale() / DEFAULT_SCALE - 0.5).abs() < 1e-3,
        "fingers half as far apart gave {}",
        closing.scale(),
    );
}

/// The ground half way between the fingers does not move while they
/// do, which is what makes a pinch feel like paper rather than like
/// a slider.
#[test]
fn the_ground_between_two_pinching_fingers_stays_between_them() {
    let player = standing_at(-120.0, 64.0);
    let before = Pinch::between((-0.5, -0.2), (0.3, 0.4));
    let after = Pinch::between((-0.7, -0.3), (0.9, 0.5));
    let mut view = MapView::default();
    // Already dragged somewhere, because a map that is following the
    // player has a centre it can silently fall back to.
    view.drag_by(0.3, -0.2, player);
    let under = view.to_world(body(), player, before.mid);
    view.pinch(before, after, body(), player);
    let drawn = view.to_screen(body(), player, under);
    assert!(
        (drawn.0 - after.mid.0).abs() < 1e-3 && (drawn.1 - after.mid.1).abs() < 1e-3,
        "the ground under the middle of the pinch moved from {:?} to {drawn:?}",
        after.mid,
    );
}

/// Two fingers landing on the same point do not divide by nothing.
///
/// A double tap that arrives as two touches a pixel apart used to be
/// a span of about zero, and the scale is multiplied by a ratio of
/// spans: the map's centre came out NaN and nothing was ever drawn
/// again for the rest of the session.
#[test]
fn two_fingers_in_one_place_are_not_an_infinite_zoom() {
    let player = standing_at(0.0, 0.0);
    let mut view = MapView::default();
    let pinched = Pinch::between((0.1, 0.1), (0.1, 0.1));
    view.pinch(pinched, Pinch::between((0.0, 0.0), (0.6, 0.0)), body(), player);
    assert!((view.scale() - DEFAULT_SCALE).abs() < 1e-9, "{}", view.scale());
    view.pinch(Pinch::between((0.0, 0.0), (0.6, 0.0)), pinched, body(), player);
    assert!(view.scale().is_finite() && view.centre(player).0.is_finite());
}

/// A pinch that asks for more than the map has stops where the
/// buttons stop, rather than running off to a scale nothing draws at.
#[test]
fn a_pinch_cannot_push_the_scale_past_either_end() {
    let player = standing_at(0.0, 0.0);
    let mut view = MapView::default();
    for _ in 0..20 {
        view.pinch(
            Pinch::between((-0.1, 0.0), (0.1, 0.0)),
            Pinch::between((-0.4, 0.0), (0.4, 0.0)),
            body(),
            player,
        );
    }
    assert!((view.scale() - MAX_SCALE).abs() < 1e-6, "{}", view.scale());
    for _ in 0..40 {
        view.pinch(
            Pinch::between((-0.4, 0.0), (0.4, 0.0)),
            Pinch::between((-0.1, 0.0), (0.1, 0.0)),
            body(),
            player,
        );
    }
    assert!((view.scale() - MIN_SCALE).abs() < 1e-6, "{}", view.scale());
}

#[test]
fn zooming_stops_at_both_ends() {
    let mut view = MapView::default();
    for _ in 0..40 {
        view.press(Control::ZoomIn, body(), PlayerMark::default());
    }
    assert!((view.scale() - MAX_SCALE).abs() < 1e-6);
    for _ in 0..80 {
        view.press(Control::ZoomOut, body(), PlayerMark::default());
    }
    assert!((view.scale() - MIN_SCALE).abs() < 1e-6);
}

#[test]
fn the_arrow_points_the_way_the_player_walks() {
    // The camera walks along (cos yaw, sin yaw) on the ground; on the
    // map that is x to the right and z *down* the screen.
    for yaw in [0.0f32, 0.7, 1.9, 3.1, -2.2] {
        let (sx, sy) = heading(yaw);
        let (wx, wz) = (yaw.cos(), yaw.sin());
        let player = standing_at(0.0, 0.0);
        let view = MapView::default();
        let ahead = view.to_screen(body(), player, (wx * 10.0, wz * 10.0));
        let here = view.to_screen(body(), player, (0.0, 0.0));
        let drawn = (ahead.0 - here.0, ahead.1 - here.1);
        let length = drawn.0.hypot(drawn.1);
        assert!((drawn.0 / length - sx).abs() < 1e-3 && (drawn.1 / length - sy).abs() < 1e-3, "yaw {yaw}");
    }
}

#[test]
fn following_the_player_survives_a_zoom_from_the_buttons() {
    let mut view = MapView::default();
    view.press(Control::ZoomIn, body(), standing_at(5.0, 5.0));
    assert!(view.is_following());
    view.drag_by(0.1, 0.0, standing_at(5.0, 5.0));
    view.press(Control::Centre, body(), standing_at(5.0, 5.0));
    assert!(view.is_following(), "ME did not put the map back on the player");
}

#[test]
fn drawing_a_screen_of_land_stays_a_few_thousand_quads() {
    // A bad case: every column seen, and the ground changing every
    // eight blocks along both axes so a run cannot outlast half a
    // chunk. **Not a column checkerboard**: cells are sampled at a
    // power-of-two grid, so a pattern that alternates every column
    // is sampled at one parity and draws as one colour -- which is
    // what the first version of this test did, and it measured
    // seventy-six quads.
    let mut map = ExploredMap::new();
    for cx in -60..60 {
        for cz in -40..40 {
            let mut tile = Tile::uniform(Ground::Grass, 64);
            for lx in 0..16 {
                for lz in 0..16 {
                    if (lx / 8 + lz / 8 + i32::rem_euclid(cx + cz, 2) as usize).is_multiple_of(2) {
                        tile.set(lx, lz, Ground::Rock, 70 + (lx % 3) as u8);
                    }
                }
            }
            map.insert(ChunkPos::new(cx, cz), tile);
        }
    }
    let wide = Rect::new(-2.3, -0.8, 2.3, 0.7);
    for zoom_outs in [0, 3, 6, 20] {
        let mut view = MapView::default();
        for _ in 0..zoom_outs {
            view.press(Control::ZoomOut, body(), PlayerMark::default());
        }
        let started = std::time::Instant::now();
        let quads = land_quads(&view, &map, PlayerMark::default(), wide);
        println!(
            "[map] {} quads in {:?}, {} blocks a cell",
            quads.len(),
            started.elapsed(),
            step_for(view.scale())
        );
        assert!(quads.len() as f32 <= MAX_CELLS, "{} quads", quads.len());
    }
}

#[test]
fn a_slope_facing_north_is_brighter_than_one_facing_south() {
    let up = shade(Ground::Grass, 70, 66);
    let down = shade(Ground::Grass, 66, 70);
    assert!(up[1] > down[1]);
    assert_eq!(shade(Ground::Water, 70, 60), shade(Ground::Water, 60, 70), "a lake was shaded as a hill");
}
