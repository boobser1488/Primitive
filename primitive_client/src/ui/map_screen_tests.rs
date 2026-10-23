use super::*;
use crate::logic::map::{ExploredMap, Ground, Tile};
use crate::ui::map_sketch::MAP_BASE;

/// A 720-line window: 360 pixels an interface unit.
const PIXELS: f32 = 360.0;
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
    paint(&mut p, &MapView::default(), map, &Sketchbook::new(), player, &Landmarks::default(), body(), None, Language::English, PIXELS);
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
    let arrow = |tints: &[[f32; 4]]| tints.contains(&PLAYER);
    assert!(arrow(&painted(&map, standing_at(8.0, 8.0))), "a player who knows where they are has no arrow");
    let lost = PlayerMark { known: false, ..standing_at(8.0, 8.0) };
    assert!(!arrow(&painted(&map, lost)), "the map said you are here to somebody who could not know");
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
    assert!(
        !painted_layers(&map, &Sketchbook::new(), MapView::default()).iter().any(|&l| l >= MAP_BASE + 2),
        "a map with nothing seen drew a tile",
    );
}

/// Every map-array layer one paint of the map draws with.
fn painted_layers(map: &ExploredMap, sketch: &Sketchbook, view: MapView) -> Vec<u32> {
    painted_quads(map, sketch, view).into_iter().map(|(layer, _, _)| layer).collect()
}

/// Every quad of the map's own array one paint draws: its layer, where it
/// is on the screen, and which share of its picture it shows.
type PaintedQuad = (u32, Rect, (f32, f32, f32, f32));

fn painted_quads(map: &ExploredMap, sketch: &Sketchbook, view: MapView) -> Vec<PaintedQuad> {
    let font = crate::engine::texture::FontAtlas::for_size(32, 1_000);
    let mut p = Painter::onto_themed(font, Vec::new(), crate::ui::style::theme(crate::ui::style::Surface::Reading));
    paint(&mut p, &view, map, sketch, standing_at(8.0, 8.0), &Landmarks::default(), body(), None, Language::English, PIXELS);
    p.vertices
        .chunks_exact(6)
        .filter(|q| q[0].tex_layer != UNTEXTURED && q[0].tex_layer >= MAP_BASE)
        .map(|q| {
            let xs = q.iter().map(|v| v.position[0]);
            let ys = q.iter().map(|v| v.position[1]);
            let us = q.iter().map(|v| v.uv[0]);
            let vs = q.iter().map(|v| v.uv[1]);
            let lo = |i: &mut dyn Iterator<Item = f32>| i.fold(f32::MAX, f32::min);
            let hi = |i: &mut dyn Iterator<Item = f32>| i.fold(f32::MIN, f32::max);
            (
                q[0].tex_layer,
                Rect::new(lo(&mut xs.clone()), lo(&mut ys.clone()), hi(&mut xs.clone()), hi(&mut ys.clone())),
                (lo(&mut us.clone()), lo(&mut vs.clone()), hi(&mut us.clone()), hi(&mut vs.clone())),
            )
        })
        .collect()
}

/// **A tile is drawn where its ground is**: placed through `to_screen`,
/// the same function the drag, the wheel and every mark go through, with
/// its north edge at the top. Checked by asking, of a point a little way
/// into each drawn tile, which ground `to_world` says is under it, and
/// finding the texel of the tile that shows it is the one the tile's own
/// geometry says it should be.
#[test]
fn a_tile_is_drawn_where_its_ground_is() {
    let mut map = ExploredMap::new();
    for cx in -6..6 {
        for cz in -4..4 {
            map.insert(ChunkPos::new(cx, cz), Tile::uniform(Ground::Grass, 64));
        }
    }
    map.pretend_walked(Vec::new());
    let mut sketch = Sketchbook::new();
    let mut view = MapView::default();
    view.drag_by(0.37, -0.21, standing_at(8.0, 8.0));
    let wanted = wanted(&view, standing_at(8.0, 8.0), body(), PIXELS);
    assert!(sketch.prepare(&mut map, &wanted, std::time::Duration::from_secs(120)));
    let quads = painted_quads(&map, &sketch, view);
    let mut checked = 0;
    for key in &wanted {
        let Some(layer) = sketch.layer_of(*key) else { continue };
        let Some(&(_, rect, uv)) = quads.iter().find(|(l, _, _)| *l == map_sketch::MAP_BASE + layer) else {
            panic!("tile {key:?} is drawn and not on the page");
        };
        // A point inside the quad, and where on the ground it is.
        let at = (rect.x0 * 0.7 + rect.x1 * 0.3, rect.y0 * 0.2 + rect.y1 * 0.8);
        let ground = view.to_world(body(), standing_at(8.0, 8.0), at);
        // The share of the tile the quad says that point shows...
        let u = uv.0 + (uv.2 - uv.0) * (at.0 - rect.x0) / rect.width();
        let v = uv.1 + (uv.3 - uv.1) * (rect.y1 - at.1) / rect.height();
        // ...and the share the tile's own square of the world says.
        let (x0, z0) = key.origin();
        let b = map_sketch::blocks_across(key.level) as f32;
        let (want_u, want_v) = ((ground.0 - x0 as f32) / b, (ground.1 - z0 as f32) / b);
        assert!((u - want_u).abs() < 1e-3 && (v - want_v).abs() < 1e-3, "tile {key:?} shows {u},{v} where its ground is {want_u},{want_v}");
        checked += 1;
    }
    assert!(checked >= 2, "only {checked} tiles were drawn");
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

/// However far the map is zoomed out on however wide a window, it never
/// asks for more tiles than it keeps -- or the page would be drawing
/// tiles into slots the page itself still needs.
#[test]
fn the_map_never_wants_more_tiles_than_it_keeps() {
    let wide = Rect::new(-2.3, -0.8, 2.3, 0.7);
    for pixels in [200.0, 360.0, 540.0, 610.0, 1080.0] {
        for zoom_outs in [0, 3, 6, 20] {
            let mut view = MapView::default();
            for _ in 0..zoom_outs {
                view.press(Control::ZoomOut, wide, PlayerMark::default());
            }
            let tiles = wanted(&view, PlayerMark::default(), wide, pixels);
            assert!(tiles.len() <= map_sketch::SLOTS, "{} tiles at {pixels} pixels a unit, {zoom_outs} zooms out", tiles.len());
        }
    }
}

/// **Every zoom the map reaches is drawn about a texel a pixel**, all the
/// way in, on the journal's own page on a 1920x1080 screen and on a
/// 2400x1080 phone: never a tile stretched more than half as much again.
/// The finest level used to be eight texels a block, and the closest zoom
/// on a 1080-line window is forty-three pixels a block -- every step past
/// the third was the same tile blown up, "карта выглядит в низком
/// разрешении".
///
/// A wider page holds to a little over one and a half -- a phone's at the
/// coarse end, a 1440-line window's at the fine one -- and not for want of
/// a level: at a level boundary the finer one would be more tiles than are
/// kept (`wanted`'s three quarters of `SLOTS`), and the page takes the
/// coarser one rather than holes.
#[test]
fn every_zoom_the_map_reaches_is_drawn_about_a_texel_a_pixel() {
    let player = standing_at(0.0, 0.0);
    for (width, height, limit) in [(1920.0f32, 1080.0f32, 1.42f32), (2400.0, 1080.0, 1.55), (2560.0, 1440.0, 1.55)] {
        let page = crate::ui::journal::body_rect(width / height);
        let pixels = height / 2.0;
        let mut view = MapView::default();
        for _ in 0..30 {
            view.press(Control::ZoomOut, page, player);
        }
        loop {
            let level = wanted(&view, player, page, pixels)[0].level;
            let on_screen = view.scale() * pixels;
            let stretch = on_screen / map_sketch::texels_per_block(level);
            assert!(
                stretch <= limit,
                "{width}x{height}, {on_screen} pixels a block: level {level} is stretched {stretch} times",
            );
            let before = view.scale();
            view.press(Control::ZoomIn, page, player);
            if view.scale() == before {
                break;
            }
        }
    }
}

/// Which tiles one paint put on the page.
fn page_drawn(map: &ExploredMap, sketch: &Sketchbook, view: MapView) -> Vec<TileKey> {
    let mut keys: Vec<TileKey> = painted_quads(map, sketch, view)
        .iter()
        .filter_map(|(layer, _, _)| sketch.key_of_layer(layer - MAP_BASE))
        .collect();
    keys.sort_by_key(|k| (k.level, k.z, k.x));
    keys.dedup();
    keys
}

/// **A zoom shows the last whole page until the next one is whole**: on
/// every frame between the press and the new page being drawn, what is on
/// the paper is either the old page or the whole new one -- never the two
/// mixed, and never the new one arriving a square at a time ("при
/// приближении и отдалении она как будто подгружается кусками"). Played
/// with the frame's own kind of ration, a batch of tiles a call.
#[test]
fn a_zoom_shows_the_last_whole_page_until_the_next_one_is_whole() {
    let mut map = ExploredMap::new();
    for cx in -14..14 {
        for cz in -9..9 {
            let ground = if (cx + cz) % 3 == 0 { Ground::Forest } else { Ground::Grass };
            map.insert(ChunkPos::new(cx, cz), Tile::uniform(ground, 64));
        }
    }
    map.pretend_walked(Vec::new());
    let player = standing_at(8.0, 8.0);
    let mut sketch = Sketchbook::new();
    let mut view = MapView::default();
    assert!(sketch.prepare(&mut map, &wanted(&view, player, body(), PIXELS), std::time::Duration::from_secs(120)));
    let mut page = page_drawn(&map, &sketch, view);
    assert!(!page.is_empty(), "the first page drew nothing");

    let mut between = 0;
    for (control, presses) in [(Control::ZoomIn, 2), (Control::ZoomOut, 3), (Control::ZoomOut, 2)] {
        let level = page[0].level;
        for _ in 0..presses {
            view.press(control, body(), player);
        }
        let want = wanted(&view, player, body(), PIXELS);
        assert_ne!(want[0].level, level, "{control:?} x{presses} did not change the level, so it tests nothing");
        let mut whole = false;
        for _ in 0..400 {
            whole = sketch.prepare(&mut map, &want, std::time::Duration::from_millis(1));
            let drawn = page_drawn(&map, &sketch, view);
            if whole {
                let mut expected: Vec<TileKey> = want.iter().copied().filter(|k| sketch.shown_layer(*k).is_some()).collect();
                expected.sort_by_key(|k| (k.level, k.z, k.x));
                assert_eq!(drawn, expected, "{control:?}: the new page is not the whole of what the view wants");
                page = drawn;
                break;
            }
            between += 1;
            assert!(
                drawn.iter().all(|k| page.contains(k)),
                "{control:?}: a frame before the new page was whole showed tiles of it: {:?}",
                drawn.iter().filter(|k| !page.contains(k)).collect::<Vec<_>>(),
            );
        }
        assert!(whole, "{control:?}: the new page was never finished");
    }
    assert!(between > 0, "every zoom finished in one call, so nothing was seen between");
}
