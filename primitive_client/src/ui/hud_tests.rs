use super::*;

/// [`super::build_into`], with the gauges put back where they are
/// authored (`column_panel`), carrying what the pack weighs, in English.
///
/// **Most of these tests are about the stack's own layout** -- strips
/// inside the panel, marks in their column, the notice above the belt
/// -- and were written against the authored rectangle. Where the panel
/// then stands on the glass is `gauge_panel`'s business and has tests
/// of its own; moving it into the desktop's corner must not be what
/// turns twenty layout tests red. Shadowing the glob import keeps every
/// call site as it was.
#[allow(clippy::too_many_arguments)]
fn build_into(
    font: FontAtlas,
    stamina: f32,
    exhausted: bool,
    breath: f32,
    nourishment: f32,
    body: BodyGauges,
    inventory: &Inventory,
    notice: Option<(&str, f32)>,
    attention: &mut Attention,
    now: std::time::Instant,
    aspect: f32,
    out: &mut Vec<HotbarVertex>,
) -> GaugesDrawn {
    build_carrying(
        font, stamina, exhausted, breath, nourishment, body, inventory, inventory.total_weight(), notice, attention, now, aspect, out,
    )
}

/// ...and the same, carrying `carried_kg`: the load the overloaded row is
/// read from, which a test of that row sets without filling a pack.
#[allow(clippy::too_many_arguments)]
fn build_carrying(
    font: FontAtlas,
    stamina: f32,
    exhausted: bool,
    breath: f32,
    nourishment: f32,
    body: BodyGauges,
    inventory: &Inventory,
    carried_kg: f32,
    notice: Option<(&str, f32)>,
    attention: &mut Attention,
    now: std::time::Instant,
    aspect: f32,
    out: &mut Vec<HotbarVertex>,
) -> GaugesDrawn {
    let touch = widgets::touch_layout();
    let drawn = super::build_into(
        font, stamina, exhausted, breath, nourishment, body, inventory, carried_kg, crate::ui::lang::Language::English, notice, attention, now, aspect, out,
    );
    if let (Some(at), _) = gauge_panel(aspect, touch) {
        let authored = column_panel(touch);
        let (dx, dy) = (authored.x0 - at.x0, authored.y0 - at.y0);
        for v in &mut out[drawn.range.clone()] {
            v.position[0] += dx;
            v.position[1] += dy;
        }
    }
    drawn
}
use primitive_shared::types::BLOCK_STONE;

#[test]
fn a_player_is_told_when_the_heat_turns_and_not_every_time_it_wavers() {
    use crate::ui::lang::{Language, Msg};
    use primitive_shared::body::Comfort::*;
    use std::time::{Duration, Instant};

    // The crossings that ask something, and the ones that do not.
    assert_eq!(heat_notice(Comfortable, Warm), Some(Msg::HeatRising));
    assert_eq!(heat_notice(Warm, Scorching), Some(Msg::HeatStroke));
    assert_eq!(heat_notice(Comfortable, Scorching), Some(Msg::HeatStroke));
    assert_eq!(heat_notice(Warm, Comfortable), Some(Msg::HeatEased));
    assert_eq!(heat_notice(Scorching, Comfortable), Some(Msg::HeatEased));
    assert_eq!(
        heat_notice(Scorching, Warm),
        None,
        "easing from heatstroke said 'too hot' again, which reads as worse"
    );
    assert_eq!(heat_notice(Warm, Warm), None);
    for (was, now) in [(Comfortable, Cold), (Cold, Freezing), (Freezing, Cold), (Cold, Comfortable)] {
        assert_eq!(heat_notice(was, now), None, "the cold talked: {was:?} -> {now:?}");
    }

    // A body sitting on the line at the edge of a tree's shade.
    let language = Language::English;
    let said = Instant::now();
    let showing = (language.text(Msg::HeatRising).to_string(), said);
    let moments_later = said + Duration::from_secs(5);
    let a_while_later = said + Duration::from_secs_f32(HEAT_NOTICE_QUIET_SECS + 1.0);
    assert!(
        !heat_notice_allowed(Msg::HeatEased, Some(&showing), language, moments_later),
        "a body wavering on the line made the strip chatter"
    );
    assert!(
        heat_notice_allowed(Msg::HeatStroke, Some(&showing), language, moments_later),
        "heatstroke was held back behind 'too hot'"
    );
    assert!(heat_notice_allowed(Msg::HeatEased, Some(&showing), language, a_while_later));
    // Whatever else is on the strip does not silence the heat.
    let refusal = ("you cannot reach that".to_string(), said);
    assert!(heat_notice_allowed(Msg::HeatRising, Some(&refusal), language, moments_later));
    assert!(heat_notice_allowed(Msg::HeatRising, None, language, moments_later));
}

fn painter() -> Painter {
    Painter::new(FontAtlas::for_test())
}

/// The row nearest the corner, where a test draws one meter on its own.
fn first_row() -> Rect {
    row_rect(0, widgets::touch_layout())
}

/// The yard's own vertices, as offsets from the middle of the dial.
fn yard_of(relative_wind: f32, angle: f32, strength: f32) -> Vec<(f32, f32)> {
    let mut painter = painter();
    sail_gauge(&mut painter, relative_wind, angle, strength, false);
    painter
        .vertices
        .iter()
        .filter(|v| v.tint == SAIL_DIAL_YARD)
        .map(|v| (v.position[0], v.position[1] - SAIL_DIAL_Y))
        .collect()
}

#[test]
fn the_dial_lays_the_yard_where_the_sail_is_braced_and_never_outside_its_own_plate() {
    // The dial is the only way a player can see what their own hand did
    // to the sail -- the sail itself is a rectangle of hide seen edge-on
    // half the time -- so a yard drawn at the wrong angle here is a lie
    // about the one thing this instrument exists to say.
    //
    // A square yard lies *across* the raft, and the raft always points up
    // the dial: it is wide and it is not tall.
    let square = yard_of(0.0, 0.0, 1.0);
    let widest = square.iter().map(|p| p.0.abs()).fold(0.0f32, f32::max);
    let tallest = square.iter().map(|p| p.1.abs()).fold(0.0f32, f32::max);
    assert!(widest > tallest * 5.0, "a square yard is {widest} wide and {tallest} tall");

    // ...and bracing it round turns it about the middle of the dial by
    // exactly the angle asked for. Asked as a turn of the whole yard
    // rather than as the bearing of one end, because a yard has two ends
    // and a corner of a bar is not on the line through it.
    for step in -6..=6 {
        let angle = step as f32 / 6.0 * primitive_shared::raft::SAIL_MAX_ANGLE;
        let (sin, cos) = angle.sin_cos();
        let braced = yard_of(0.0, angle, 0.6);
        assert_eq!(braced.len(), square.len(), "a braced yard is a different shape");
        for (from, to) in square.iter().zip(&braced) {
            // Clockwise from straight up, which is how everything on this
            // dial is measured: see `spoke`.
            let turned = (from.0 * cos + from.1 * sin, from.1 * cos - from.0 * sin);
            assert!(
                (turned.0 - to.0).abs() < 1e-4 && (turned.1 - to.1).abs() < 1e-4,
                "the yard braced to {angle} put a corner at {to:?} where turning it puts {turned:?}"
            );
        }
    }

    // ...and nothing on it hangs off the plate it is drawn on, at any
    // trim and in any wind: a dial whose needle leaves the face is a
    // needle over the world, and half of it is then unreadable.
    for step in 0..32 {
        let angle = (step as f32 / 31.0 * 2.0 - 1.0) * primitive_shared::raft::SAIL_MAX_ANGLE;
        let toward = step as f32 / 32.0 * std::f32::consts::TAU;
        for strength in [0.0f32, 0.5, 1.0] {
            let mut painter = painter();
            sail_gauge(&mut painter, toward, angle, strength, true);
            for vertex in &painter.vertices {
                let (x, y) = (vertex.position[0], vertex.position[1] - SAIL_DIAL_Y);
                assert!(
                    x.abs() <= SAIL_DIAL_HALF + 0.004 && y.abs() <= SAIL_DIAL_HALF + 0.004,
                    "the dial drew ({x}, {y}) outside its own {SAIL_DIAL_HALF} plate at trim {angle}, wind {toward}"
                );
            }
        }
    }
}

#[test]
fn the_dials_wind_arrow_comes_from_where_the_wind_comes_from_and_grows_with_it() {
    // The wind blows *toward* `relative_wind`, so the arrow has to start
    // from the opposite side of the dial: a player reads "it is coming at
    // me from over there", which is what decides which way to brace.
    let arrow = |toward: f32, strength: f32| {
        let mut painter = painter();
        sail_gauge(&mut painter, toward, 0.0, strength, false);
        painter
            .vertices
            .iter()
            .filter(|v| v.tint == SAIL_DIAL_WIND)
            .map(|v| (v.position[0], v.position[1] - SAIL_DIAL_Y))
            .fold((0.0f32, 0.0f32), |far, p| if p.0.hypot(p.1) > far.0.hypot(far.1) { p } else { far })
    };
    // A wind blowing toward the bow comes from astern, so the arrow is
    // drawn below the middle of the dial.
    let astern = arrow(0.0, 1.0);
    assert!(astern.1 < -0.01, "a following wind was drawn ahead of the raft: {astern:?}");
    let ahead = arrow(std::f32::consts::PI, 1.0);
    assert!(ahead.1 > 0.01, "a head wind was drawn astern: {ahead:?}");
    // ...and a squall reaches further out of the dial than a calm.
    let calm = arrow(0.0, 0.0);
    assert!(
        astern.0.hypot(astern.1) > calm.0.hypot(calm.1) + 0.01,
        "a gale's arrow is no longer than a calm's: {astern:?} against {calm:?}"
    );
}

/// Every thumb control shows an edge against any world.
///
/// **The property changed with the drawing, and the old one was the
/// weaker of the two.** The controls used to be filled slabs, and
/// what was asserted was that the fill was opaque enough to be the
/// label's own ground. They are frames now -- no fill at all, which
/// gives the player back the piece of world every button was
/// standing on -- so there is nothing to measure a label against
/// except the terrain.
///
/// What holds instead is that every line is a *pair*: a dark stroke
/// and a pale one, side by side. A single line has one brightness
/// and the world has all of them -- a pale hairline over snow is
/// 1.02:1, which is no line at all -- but two strokes at opposite
/// ends of the range cannot both vanish into a colour that lies
/// between them.
///
/// So: for every world, and for both states, at least one of the
/// two tones reaches the floor. Not both, and demanding both is
/// what would force the fill back.
#[test]
fn every_thumb_control_shows_an_edge_against_any_world() {
    use crate::ui::widgets::{contrast, over};

    /// Large marks -- a frame and letters filling a thumb-sized box
    /// -- so the same threshold `widgets` holds its quiet tier to.
    const FLOOR: f32 = 3.0;

    for (world, colour) in [
        ("cave", [0.02, 0.02, 0.025, 1.0]),
        ("grass", [0.25, 0.42, 0.16, 1.0]),
        ("sand", [0.76, 0.70, 0.50, 1.0]),
        ("snow", [0.85, 0.87, 0.90, 1.0]),
        ("sky", [0.45, 0.62, 0.90, 1.0]),
        // The two ends, so the sweep is not only of colours that
        // happen to be in the game today.
        ("black", [0.0, 0.0, 0.0, 1.0]),
        ("white", [1.0, 1.0, 1.0, 1.0]),
    ] {
        let dark = contrast(over(EDGE_DARK, colour), colour);
        for (state, pale) in [("resting", EDGE_IDLE), ("pressed", EDGE_PRESSED)] {
            let light = contrast(over(pale, colour), colour);
            assert!(
                dark.max(light) >= FLOOR,
                "{world}, {state}: neither stroke shows -- dark {dark:.2}:1,                      pale {light:.2}:1",
            );
        }
    }
}

/// A pressed control looks different from a resting one.
///
/// With the fill gone, brightness is the only thing left to say it
/// with, so it has to say it loudly enough to be seen against the
/// world rather than only in a palette.
#[test]
fn a_pressed_control_is_told_apart_from_a_resting_one() {
    use crate::ui::widgets::{contrast, over};

    for (world, colour) in [
        ("cave", [0.02, 0.02, 0.025, 1.0]),
        ("grass", [0.25, 0.42, 0.16, 1.0]),
        ("snow", [0.85, 0.87, 0.90, 1.0]),
    ] {
        let resting = over(EDGE_IDLE, colour);
        let pressed = over(EDGE_PRESSED, colour);
        let change = contrast(resting, pressed);
        assert!(
            change >= 1.5,
            "{world}: pressing changes the line by {change:.2}:1, which is not a change",
        );
    }
}

/// The y extent of everything drawn, so tests can check the HUD
/// stays where it belongs.
fn horizontal_extent(vertices: &[HotbarVertex]) -> (f32, f32) {
    vertices.iter().fold((f32::MAX, f32::MIN), |(lo, hi), v| {
        (lo.min(v.position[0]), hi.max(v.position[0]))
    })
}

fn vertical_extent(vertices: &[HotbarVertex]) -> (f32, f32) {
    vertices.iter().fold((f32::MAX, f32::MIN), |(lo, hi), v| {
        (lo.min(v.position[1]), hi.max(v.position[1]))
    })
}

#[test]
fn only_the_meter_that_is_taking_health_flashes() {
    // "игрок не понимает от чего умирает": the empty one says so.
    let calm = BodyGauges::default();
    assert!(hurting(0.5, 1.0, calm).is_empty(), "a flash with nothing hurting");
    assert!(hurting(0.05, 1.0, calm).is_empty(), "a low meter is a warning, not an alarm");
    assert_eq!(hurting(0.0, 1.0, calm).len(), 1, "starving did not flash");
    let parched = BodyGauges { hydration: 0.0, ..calm };
    assert_eq!(hurting(0.0, 1.0, parched).len(), 2, "starving and parched are two alarms");
    let frozen = BodyGauges { temperature_c: primitive_shared::body::FREEZING - 1.0, ..calm };
    assert_eq!(hurting(1.0, 1.0, frozen).len(), 1, "freezing did not flash");
    assert_eq!(hurting(1.0, 0.0, calm).len(), 1, "drowning did not flash");
}

/// The gauge arrives when the drift starts, not when it bites.
///
/// **It used to arrive a third of the way along.** Whether it was
/// drawn was decided by `Comfort`, which turns Cold at 22 degrees,
/// and how full it was drawn was measured from `COMFORT_LOW` at 26
/// -- two different pairs of thresholds, four degrees apart. So the
/// bar popped onto the screen already 29% filled and the four
/// degrees before that, which are the ones a player can still do
/// something about, showed nothing at all.
#[test]
fn the_temperature_gauge_appears_where_it_starts_filling() {
    use primitive_shared::body;

    assert!(
        !temperature_is_worth_showing(body::NEUTRAL_C),
        "a comfortable player is being shown a gauge that says so",
    );
    assert!(
        !temperature_is_worth_showing(body::COMFORT_LOW)
            && !temperature_is_worth_showing(body::COMFORT_HIGH),
        "the edges of the band are still inside it",
    );
    assert!(
        temperature_is_worth_showing(body::COMFORT_LOW - 0.1)
            && temperature_is_worth_showing(body::COMFORT_HIGH + 0.1),
        "the drift out of the band drew nothing, which is the warning missed",
    );

    // ...and it arrives at its own edge rather than part-filled:
    // the run drawn is measured from the same degree that decides
    // whether to draw at all.
    let on_arrival =
        temperature_at(body::COMFORT_LOW) - temperature_at(body::COMFORT_LOW - 0.1);
    assert!(
        on_arrival < 0.02,
        "the gauge appears {:.0}% along its own track",
        on_arrival * 100.0,
    );
}

/// A degree is drawn where it falls on the scale.
///
/// The point of an absolute track: the marker's position answers
/// "how much further before this hurts", which is the question a
/// bar measured from the middle could not be asked.
#[test]
fn a_degree_is_drawn_where_it_falls_on_the_scale() {
    use primitive_shared::body;

    assert_eq!(temperature_at(body::FREEZING), 0.0);
    assert_eq!(temperature_at(body::SCALDING), 1.0);
    // Past either end reads as the end, not as a marker off the bar.
    assert_eq!(temperature_at(-40.0), 0.0);
    assert_eq!(temperature_at(200.0), 1.0);
    // The comfortable band straddles the middle, which is what makes
    // "which way am I drifting" readable without a legend.
    let neutral = temperature_at(body::NEUTRAL_C);
    assert!(
        (0.4..0.7).contains(&neutral),
        "the comfortable middle sits at {neutral} of the track",
    );
    // Monotone, or the marker would walk backwards as it got colder.
    let mut previous = -1.0;
    let mut c = body::FREEZING;
    while c <= body::SCALDING {
        let here = temperature_at(c);
        assert!(here >= previous, "the scale doubles back at {c}");
        previous = here;
        c += 0.5;
    }
}

/// The gauge is hidden when it has nothing to say, and drawn when it
/// has.
#[test]
fn a_comfortable_player_is_shown_no_temperature_gauge() {
    use primitive_shared::body::{self, Comfort};

    let mut comfortable = painter();
    temperature_gauge(&mut comfortable, first_row(), BodyGauges::default());
    assert!(
        comfortable.vertices.is_empty(),
        "a comfortable player got a gauge telling them so",
    );

    let mut drifting = painter();
    temperature_gauge(
        &mut drifting,
        first_row(),
        BodyGauges {
            temperature_c: body::COMFORT_LOW - 1.0,
            // Still `Comfortable` at this temperature -- the server
            // does not name it until `CHILLED`. Drawing it anyway is
            // the whole change.
            comfort: Comfort::Comfortable,
            ..Default::default()
        },
    );
    assert!(
        !drifting.vertices.is_empty(),
        "a player already leaving the band was shown nothing",
    );
}

/// The thermometer is as long as the fills it is stacked with, and
/// no longer.
///
/// A tube past their right end would be the one meter running into the
/// column of readings. Drawn, not reasoned about: at `SCALDING` the
/// mercury is as long as it gets. The degrees written after it are text,
/// and are left out of the measure -- they are the reading, at the end
/// of the row where every reading is.
#[test]
fn the_thermometer_is_as_long_as_the_strips_under_it() {
    let mut p = painter();
    temperature_gauge(
        &mut p,
        first_row(),
        BodyGauges {
            temperature_c: primitive_shared::body::SCALDING,
            comfort: primitive_shared::body::Comfort::of(primitive_shared::body::SCALDING),
            ..Default::default()
        },
    );
    let right = p
        .vertices
        .chunks(6)
        .filter(|q| q[0].tex_layer == crate::ui::hotbar::UNTEXTURED && q[0].tint != ROW_PLATE)
        .flatten()
        .map(|v| v.position[0])
        .fold(f32::MIN, f32::max);
    let strips_end = fill_track(first_row(), DESKTOP_ROW).x1;
    assert!(
        (right - strips_end).abs() < 1e-5,
        "the thermometer ends at {right}, the strips at {strips_end}",
    );
}

/// The mercury climbs as the body warms, and is the colour of where
/// it is.
#[test]
fn the_mercury_climbs_with_the_temperature_and_says_which_way() {
    use primitive_shared::body::{self, Comfort};
    let level = |c: f32| {
        let mut p = painter();
        temperature_gauge(&mut p, first_row(), BodyGauges { temperature_c: c, comfort: Comfort::of(c), ..Default::default() });
        let fill = mercury(c, Comfort::of(c));
        // The mercury in the tube: the quad of its colour that is
        // longer than the bulb is wide.
        p.vertices
            .chunks(6)
            .filter(|q| q[0].tint == fill)
            .map(|q| q.iter().fold(f32::MIN, |m, v| m.max(v.position[0])))
            .fold(f32::MIN, f32::max)
    };
    let mut previous = f32::MIN;
    for c in [body::FREEZING, body::CHILLED, body::COMFORT_LOW - 0.5, body::COMFORT_HIGH + 0.5, body::OVERHEATED, body::SCALDING] {
        let here = level(c);
        assert!(here > previous, "at {c} degrees the mercury stands at {here}, not above {previous}");
        previous = here;
    }
    // Cold is blue and hot is not, and the alarm states are the loud ends.
    let blue = |c: [f32; 4]| c[2] > c[0];
    assert!(blue(mercury(body::FREEZING - 1.0, Comfort::Freezing)) && blue(mercury(body::COMFORT_LOW - 0.5, Comfort::Comfortable)));
    assert!(!blue(mercury(body::SCALDING + 1.0, Comfort::Scorching)) && !blue(mercury(body::COMFORT_HIGH + 0.5, Comfort::Comfortable)));
    assert_ne!(mercury(body::FREEZING, Comfort::Freezing), mercury(body::CHILLED, Comfort::Cold), "freezing looks like merely cold");
}

/// The bulb is a round thing with a middle, and its middle five rows
/// are the tube's: one piece of glass, not a disc with a pipe stuck on.
#[test]
fn the_bulb_is_round_and_the_tube_leaves_it_from_the_middle() {
    assert!(BULB.iter().all(|row| row.len() == BULB_CELLS));
    // Glass all the way round: every row starts and ends in glass.
    for row in BULB {
        let ink = row.trim_matches('.');
        assert!(ink.starts_with('#') && ink.ends_with('#'), "the bulb's rim is broken on {row:?}");
    }
    // Widest across the middle rows, which are where the tube attaches.
    let width = |row: &str| row.trim_matches('.').len();
    let middle = BULB_CELLS / 2;
    let tube = (middle - TUBE_CELLS / 2)..=(middle + TUBE_CELLS / 2);
    const { assert!(BULB_CELLS % 2 == 1 && TUBE_CELLS % 2 == 1, "a tube on an even grid has no middle row to leave from") };
    assert!(tube.clone().all(|r| width(BULB[r]) >= width(BULB[0]) + 2), "the tube leaves the bulb where it is narrow");
}

/// Hunger and thirst are marked with the stomach and the drop wherever
/// the pictures are on, in the HUD and in the pause screen's key alike,
/// and with their five cells where they are not.
#[test]
fn hunger_and_thirst_are_marked_with_a_stomach_and_a_drop() {
    const SKIN: u32 = 300;
    let skin = widgets::Skin::at(SKIN);
    let layers = |draw: &dyn Fn(&mut Painter)| {
        let mut p = widgets::with_skin(SKIN, painter);
        draw(&mut p);
        p.into_vertices().iter().filter_map(|v| widgets::piece_of(skin, v.tex_layer)).collect::<Vec<_>>()
    };
    assert!(layers(&|p| nourishment_bar(p, first_row(), 0.5)).contains(&Piece::Stomach), "hunger's strip has no stomach");
    assert!(layers(&|p| hydration_bar(p, first_row(), 0.5)).contains(&Piece::Drop), "thirst's strip has no drop");
    let key: Vec<_> = GAUGE_LEGEND.iter().filter_map(|g| g.picture).collect();
    assert_eq!(
        key,
        vec![Piece::Warmth, Piece::Rest, Piece::Air, Piece::Drop, Piece::Stamina, Piece::Stomach],
        "the key draws other pictures than the strips"
    );
    // ...and every strip beside a meter draws its own picture.
    assert!(layers(&|p| stamina_bar(p, first_row(), 0.5, false)).contains(&Piece::Stamina), "stamina's strip has no bolt");
    // Without the skin, the cells: a mark is never simply missing.
    let mut bare = painter();
    nourishment_bar(&mut bare, first_row(), 0.5);
    // In the mark's own place at the left of the row: the reading at the
    // other end is letters, and letters are textured.
    let mark_right = mark_centre(first_row(), DESKTOP_ROW).0 + DESKTOP_ROW.mark;
    assert!(bare.into_vertices().iter().filter(|v| v.position[0] <= mark_right).all(|v| v.tex_layer == crate::ui::hotbar::UNTEXTURED));
}

/// The gauges' panel stands beside the belt, on its floor, and on the
/// screen.
///
/// It replaces `the_gauges_are_centred_on_the_hotbar`, which held the
/// meters to the bar they hung over: "полоски характеристик перенеси
/// вправо и сделай для них отдельный блок". A panel that touched the
/// belt would read as the belt grown a wing; one off its floor as a
/// thing floating. And it has to be on a 4:3 window at INTERFACE SIZE
/// 1, the narrowest a desktop gets -- authored in a space whose width
/// is the aspect, and grown about the bottom middle with the belt.
#[test]
fn the_gauge_panel_stands_in_the_right_corner_on_the_belt_s_floor_clear_of_it() {
    use crate::ui::hotbar;
    let sizes = [1.0f32, 1.25, 1.5, 1.65];
    for aspect in [4.0f32 / 3.0, 16.0 / 9.0, 21.0 / 9.0] {
        let (at, anchor) = gauge_panel(aspect, false);
        let at = at.expect("the shipped sheet shows the gauges");
        assert!((at.x1 - (aspect - DESKTOP_CORNER)).abs() < 1e-6, "not in the corner at {aspect}: {at:?}");
        assert!((at.y0 - (hotbar::BOTTOM - hotbar::PAD)).abs() < 1e-6, "off the belt's floor at {aspect}");
        assert_eq!(anchor, (aspect, -1.0), "grown about somewhere other than its corner");
        // Clear of the belt by more than a hairline even on the
        // narrowest desktop, at the largest INTERFACE SIZE -- the belt
        // grows about the bottom middle, the panel about its corner.
        let drawn = GaugesDrawn { range: 0..0, anchor, left: Some(at.x0), aspect };
        for &scale in &sizes {
            // The belt by what it is grown by, which gives way with the
            // panel on a narrow window (`belt_growth`).
            let belt_right = hotbar::RIGHT * belt_growth(aspect, scale, false);
            let panel_left = aspect + (at.x0 - aspect) * drawn.growth(scale);
            assert!(panel_left >= belt_right + PANEL_GAP - 1e-5, "the panel is on the belt at {aspect}, size {scale}");
            assert!(drawn.growth(scale) <= scale, "the panel grew past everything else");
        }
    }
}

/// **On a phone the panel is clear of every thumb control**, the stick
/// and the belt, and on the glass -- at both phones the game is
/// checked on, at the sizes they are played at, with the wheel shut and
/// open. The bottom right of a phone is the thumbs', which is why the
/// panel is not there on one (`gauge_panel`); this is what says the
/// corner it went to instead is free.
#[test]
fn the_gauge_panel_is_clear_of_every_thumb_button_on_both_phones() {
    use crate::platform::touch::Layout;
    use crate::platform::Size;
    use crate::ui::hotbar;
    for (w, h) in [(1280u32, 720u32), (2400, 1080)] {
        for scale in [1.0f32, 1.25, 1.5, 1.65] {
            let panel = gauge_panel_pixels(w, h, scale, true).expect("the shipped sheet shows the gauges");
            assert!(
                panel.x0 >= 0.0 && panel.y0 >= 0.0 && panel.x1 <= w as f32 && panel.y1 <= h as f32,
                "{w}x{h} at {scale}: the panel {panel:?} is off the glass"
            );
            // The belt, grown about the bottom middle as the frame grows it.
            let per_unit = h as f32 / 2.0;
            let half = hotbar::RIGHT * scale * per_unit;
            let top = (1.0 - (-1.0 + (hotbar::TOP + 1.0) * scale)) * per_unit;
            let belt = Rect::new(w as f32 / 2.0 - half, top, w as f32 / 2.0 + half, h as f32);
            let clear = |a: &Rect, b: &Rect| a.x1 <= b.x0 || b.x1 <= a.x0 || a.y1 <= b.y0 || b.y1 <= a.y0;
            assert!(clear(&panel, &belt), "{w}x{h} at {scale}: the panel {panel:?} is on the belt {belt:?}");
            for wheel_open in [false, true] {
                let layout = Layout::for_size(Size::new(w, h), crate::settings::TouchLayout::default(), scale, wheel_open);
                for (name, placed) in layout
                    .buttons
                    .iter()
                    .filter(|b| b.shown)
                    .map(|b| (format!("{:?}", b.emits), b))
                    .chain([("stick".to_string(), &layout.stick)])
                {
                    // The frame is drawn a little outside the box it is
                    // pressed in (`frame_overhang`), so the drawn box.
                    let over = frame_overhang(placed.half.0.min(placed.half.1));
                    let drawn = Rect::new(
                        placed.centre.0 - placed.half.0 - over,
                        placed.centre.1 - placed.half.1 - over,
                        placed.centre.0 + placed.half.0 + over,
                        placed.centre.1 + placed.half.1 + over,
                    );
                    assert!(
                        clear(&panel, &drawn),
                        "{w}x{h} at {scale}, wheel open {wheel_open}: the gauges' panel {panel:?} is under {name} {drawn:?}"
                    );
                }
            }
        }
    }
}

/// **The thermometer stands inside its own row's plate**, bulb and all.
///
/// The bulb is a mark tall and the tube is thinner than a fill, and the
/// old column was placed against how far the bulb stood proud of its
/// strip (`STACK_TOP`). A row is the mark and its plate round it, so the
/// property now is simpler and stricter: nothing the temperature draws
/// leaves its row, at either end of the scale, on either shape.
#[test]
fn the_thermometer_stands_inside_its_own_row() {
    for touch in [false, true] {
        on_shape(touch, || {
            for celsius in [primitive_shared::body::FREEZING, primitive_shared::body::SCALDING] {
                let mut p = painter();
                let row = first_row();
                temperature_gauge(&mut p, row, BodyGauges { temperature_c: celsius, comfort: primitive_shared::body::Comfort::of(celsius), ..Default::default() });
                let (low, high) = vertical_extent(&p.vertices);
                let (left, right) = horizontal_extent(&p.vertices);
                assert!(
                    low >= row.y0 - 1e-6 && high <= row.y1 + 1e-6 && left >= row.x0 - 1e-6 && right <= row.x1 + 1e-6,
                    "touch {touch}, {celsius} degrees: the thermometer is drawn {left}..{right} x {low}..{high}, its row is {row:?}",
                );
            }
        });
    }
}

/// A moment `ms` after an arbitrary start.
///
/// The clock is handed to `build_into` rather than read inside it
/// so that a rule about seconds can be tested without spending
/// them: a fade that can only be checked by waiting is a fade that
/// gets checked once.
fn moment(ms: u64) -> std::time::Instant {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    *START.get_or_init(std::time::Instant::now) + std::time::Duration::from_millis(ms)
}

/// The gauges, drawn at one instant, with everything as it is.
#[allow(clippy::too_many_arguments)]
fn stack_at(
    attention: &mut Attention,
    now: std::time::Instant,
    stamina: f32,
    breath: f32,
    nourishment: f32,
    body: BodyGauges,
) -> Vec<HotbarVertex> {
    let mut vertices = Vec::new();
    build_into(
        FontAtlas::for_test(),
        stamina,
        false,
        breath,
        nourishment,
        body,
        &Inventory::new(),
        None,
        attention,
        now,
        16.0 / 9.0,
        &mut vertices,
    );
    vertices
}


/// **Nothing the HUD writes lies across the edge of a groove or a
/// slot.**
///
/// The second half of the watchdog the pack got, on the surface the
/// player never closes. Two things are drawn *in* something here --
/// the reading in its well, the stack count in its square -- and both
/// are only legible while they are wholly inside it. A figure half on
/// the gauge is the complaint that started this pass, photographed on
/// a phone: `20/20` with the green of the bar showing through it.
///
/// The rule is about straddling rather than touching, for the pack's
/// reason: a reading is *supposed* to be inside its well, and the
/// well is itself inside the bar's groove, so "inside everything it
/// overlaps" is the property, not "overlaps nothing".
///
/// The belt is checked at every stack width the game can produce --
/// one digit, two, three -- because the number that overflows is
/// never the short one.
#[test]
fn nothing_the_hud_writes_sits_on_the_edge_of_a_groove_or_a_slot() {
    use crate::ui::widgets::Furniture;
    // One digit, two and three: the number that overflows a slot is
    // never the short one. `add` fills the belt from the first slot,
    // and a stone stacks to more than a hundred.
    let mut belt = Inventory::new();
    belt.add(primitive_shared::types::BLOCK_STONE, 128);
    belt.add(primitive_shared::types::BLOCK_FLINT, 42);
    belt.add(primitive_shared::types::BLOCK_STICK, 9);
    belt.add(primitive_shared::types::BLOCK_CLAY, 1);
    // Part-full gauges and a wounded body, so every strip, mark and
    // reading the HUD has is on the screen at once.
    let body = BodyGauges {
        hydration: 0.4,
        fatigue: 0.7,
        ..all_well()
    };
    let mut attention = Attention::default();
    let ((_, lines), placed) = crate::ui::widgets::while_recording_furniture(|| {
        crate::ui::widgets::while_recording_text(|| {
            crate::ui::widgets::with_skin(1, || {
                let mut out = Vec::new();
                build_into(
                    FontAtlas::for_test(),
                    0.55,
                    false,
                    0.8,
                    0.45,
                    body,
                    &belt,
                    None,
                    &mut attention,
                    moment(0),
                    16.0 / 9.0,
                    &mut out,
                );
            })
        })
    });

    assert!(!lines.is_empty(), "the HUD wrote nothing, so this checked nothing");
    assert!(
        placed.iter().any(|p| p.what == Furniture::Track),
        "the gauges drew no grooves, so the readings were not checked",
    );
    // **The belt's squares are not in this list**, and that is not an
    // oversight: they are drawn by `hotbar::build_into`, which needs
    // a texture manager and therefore a graphics card. The counts on
    // them are drawn from here, so they are checked from here too --
    // see `a_stack_count_on_the_belt_stands_in_the_floor_of_its_slot`.

    for piece in &placed {
        // A cell's floor is the room its picture leaves; a groove is
        // its own rectangle, because its lip is a texel and a
        // reading is meant to sit against it.
        // A rule is a boundary rather than a place to put a reading
        // in, and the HUD scores none: skipped rather than matched,
        // so that if one ever appears here it appears in the list
        // above instead of being silently treated as a well.
        let inner = match piece.what {
            Furniture::Cell => crate::ui::widgets::cell_inner(piece.rect),
            Furniture::Track => piece.rect,
            // The containers a line is meant to be *in* are the
            // all-screens overflow guard's business (`ui::overflow_tests`).
            Furniture::Rule | Furniture::Button | Furniture::Field | Furniture::Panel => continue,
        };
        for line in &lines {
            let touches = line.rect.x0 < piece.rect.x1
                && line.rect.x1 > piece.rect.x0
                && line.rect.y0 < piece.rect.y1
                && line.rect.y1 > piece.rect.y0;
            if !touches {
                continue;
            }
            // **Slack down the page is the descender rows, and
            // sideways it is a rounding.** A line's box hangs the
            // whole nine-row cell below the top it was given, and
            // the bottom two of those rows are descender space that
            // a figure or a count never puts ink in -- so a reading
            // sitting squarely in the middle of its well still
            // reports a box two rows past the bottom of it. Across
            // is where the overflows were, and across it stays
            // tight.
            let down = crate::ui::widgets::PIXEL
                * line.scale
                * (crate::engine::font::GLYPH_HEIGHT - crate::engine::font::CAP_HEIGHT) as f32;
            let across = crate::ui::widgets::PIXEL * 0.1;
            let inside = line.rect.x0 >= inner.x0 - across
                && line.rect.x1 <= inner.x1 + across
                && line.rect.y0 >= inner.y0 - down
                && line.rect.y1 <= inner.y1 + across;
            assert!(
                inside,
                "{:?} at {:?} lies across the edge of a {:?} at {:?} (its floor is {inner:?})",
                line.text, line.rect, piece.what, piece.rect,
            );
        }
    }
}


/// **A stack count on the belt stands in the floor of its own
/// square, not on the lip.**
///
/// The belt's half of the pack's watchdog. It is written out rather
/// than folded into
/// `nothing_the_hud_writes_sits_on_the_edge_of_a_groove_or_a_slot`
/// because the squares themselves are drawn on the other side of a
/// graphics card (`hotbar::build_into` takes a texture manager) --
/// so the rectangle is taken from `belt_slot`, which is the very
/// function that draws them.
///
/// One digit, two and three, because the number that overflows is
/// never the short one: `128` used to hang its `8` over the edge.
#[test]
fn a_stack_count_on_the_belt_stands_in_the_floor_of_its_slot() {
    let mut belt = Inventory::new();
    belt.add(primitive_shared::types::BLOCK_STONE, 128);
    belt.add(primitive_shared::types::BLOCK_FLINT, 42);
    belt.add(primitive_shared::types::BLOCK_STICK, 9);
    let (_, lines) = crate::ui::widgets::while_recording_text(|| {
        let mut painter = Painter::new(FontAtlas::for_test());
        stack_counts(&mut painter, &belt);
    });
    assert_eq!(lines.len(), 6, "three counts, each drawn twice for its shadow");

    let floors: Vec<Rect> = (0..crate::ui::hotbar::MAX_SLOTS)
        .map(|index| {
            crate::ui::widgets::cell_inner(belt_slot(index, crate::ui::hotbar::MAX_SLOTS))
        })
        .collect();
    for line in &lines {
        let home = floors.iter().find(|floor| {
            line.rect.x0 >= floor.x0 - 1e-5 && line.rect.x1 <= floor.x1 + 1e-5
        });
        assert!(
            home.is_some(),
            "{:?} at {:?} is not inside the floor of any belt square",
            line.text,
            line.rect,
        );
        let floor = home.unwrap();
        assert!(
            line.rect.y0 >= floor.y0 - 1e-5 && line.rect.y1 <= floor.y1 + 1e-5,
            "{:?} at {:?} stands on the lip of its square, whose floor is {floor:?}",
            line.text,
            line.rect,
        );
    }
}

/// Everything as it is when nothing is wrong.
fn all_well() -> BodyGauges {
    BodyGauges {
        temperature_c: (primitive_shared::body::COMFORT_LOW
            + primitive_shared::body::COMFORT_HIGH)
            / 2.0,
        comfort: primitive_shared::body::Comfort::of(
            (primitive_shared::body::COMFORT_LOW + primitive_shared::body::COMFORT_HIGH) / 2.0,
        ),
        hydration: 1.0,
        fatigue: 0.0,
        injuries: primitive_shared::injury::Injuries::default(),
        // The four the health page reads and the HUD does not.
        // `..Default::default()` would have been shorter and would
        // also have stopped these tests failing the next time a
        // gauge is added -- which is the one thing they are for.
        wetness: 0.0,
        grime: 0.0,
        recovery: 1.0,
        diet_groups: 0,
        shelter: Default::default(),
        smoke: 0.0,
        downed: None,
        red: crate::ui::downed::Red::default(),
    }
}

/// The most opaque thing in a drawing, which is what "is this on
/// screen" comes down to once everything is faded together.
fn strongest(vertices: &[HotbarVertex]) -> f32 {
    vertices.iter().fold(0.0f32, |most, v| most.max(v.tint[3]))
}

/// The gauges go quiet when there is nothing wrong, and come back
/// the moment there is.
///
/// **What this buys, measured on the phone this is played on**: the
/// four strips and their figures hold a band about 900 px wide and
/// 150 tall across the bottom of the world, and for most of a game
/// every one of them is saying "full". The rule the two meters that
/// already hid themselves were written to -- a meter that is always
/// full is a meter nobody reads -- now covers the other four.
/// Draws the gauge stack, blown up, for looking at.
///
/// ```text
/// cargo test -p primitive_client --lib -- --ignored dump_the_gauges
/// ```
///
/// **At three times the size, and that is the point of it.** The
/// interface snapshot draws this stack authored, into a picture 720
/// pixels tall -- so one unit of interface space is 360 pixels there
/// and 540 on the screen it is actually played on, and everything
/// small in it looks half as legible as it is. The marks beside the
/// meters are the smallest thing this file draws; judging them from
/// a picture that under-draws them by a third is how a mark that
/// works gets thrown away.
#[test]
#[ignore = "diagnostic: writes a picture of the gauge stack"]
fn dump_the_gauges_to_a_png() {
    const WIDTH: u32 = 1600;
    const HEIGHT: u32 = 900;
    let mut vertices = Vec::new();
    build_into(
        FontAtlas::for_test(),
        0.55,
        false,
        0.4,
        0.62,
        BodyGauges {
            temperature_c: 12.0,
            comfort: primitive_shared::body::Comfort::of(12.0),
            hydration: 0.48,
            fatigue: 0.0,
            injuries: primitive_shared::injury::Injuries::default(),
            wetness: 0.0,
            grime: 0.0,
            recovery: 1.0,
            diet_groups: 0,
            shelter: Default::default(),
            smoke: 0.0,
            downed: None,
            red: crate::ui::downed::Red::default(),
        },
        &Inventory::new(),
        None,
        &mut Attention::default(),
        std::time::Instant::now(),
        16.0 / 9.0,
        &mut vertices,
    );
    // Grown about the bottom of the glass, exactly as the frame
    // loop grows it -- see the `scale_about` beside `hud::build_into`
    // in `lib.rs`. Three, which is above anything the interface size
    // offers, so that a cell of a mark is several pixels and what is
    // wrong with one is visible.
    widgets::scale_about(
        &mut vertices,
        widgets::anchor::BOTTOM(WIDTH as f32 / HEIGHT as f32),
        3.0,
    );
    let path = std::env::var("PRIMITIVE_UI_DUMP")
        .unwrap_or_else(|_| "target/gauges.png".to_string());
    widgets::dump_to_png(&vertices, WIDTH, HEIGHT, &path);
    println!("wrote {path}");
}

#[test]
fn the_gauges_go_quiet_when_nothing_is_wrong_and_come_back_when_something_is() {
    let mut attention = Attention::default();
    // A session opens with them on screen, whatever the readings:
    // a player arriving in a world should see what the game gives
    // them before it takes it away again.
    let opening = stack_at(&mut attention, moment(0), 1.0, 1.0, 1.0, all_well());
    assert_eq!(strongest(&opening), 1.0, "the stack was not there to start with");

    // A few seconds of nothing at all, and it is gone.
    let quiet = stack_at(&mut attention, moment(9_000), 1.0, 1.0, 1.0, all_well());
    assert!(
        strongest(&quiet) <= 0.0,
        "the gauges were still on screen with nothing to say: {}",
        strongest(&quiet),
    );

    // ...and one stride of a sprint brings the whole stack back at
    // once, in the same frame it happened.
    let winded = stack_at(&mut attention, moment(9_016), 0.9, 1.0, 1.0, all_well());
    assert_eq!(
        strongest(&winded),
        1.0,
        "the player was spending stamina and the stack was still fading out",
    );

}

#[test]
fn the_sky_s_line_waits_for_a_long_look_fades_in_and_goes_with_the_look() {
    let mut attention = Attention::default();
    assert_eq!(attention.sky_hint(moment(0), true), 0.0, "the line came the instant the head went up");
    assert_eq!(attention.sky_hint(moment(2_000), true), 0.0, "a two-second look already had the line");
    let coming = attention.sky_hint(moment(2_800), true);
    assert!(coming > 0.0 && coming < 1.0, "the line popped rather than faded: {coming}");
    assert_eq!(attention.sky_hint(moment(4_000), true), 1.0, "the line never finished coming in");
    assert_eq!(attention.sky_hint(moment(4_016), false), 0.0, "the line outlived the look");
    // ...and a look back starts the wait again, rather than picking up
    // where the last one left off.
    assert_eq!(attention.sky_hint(moment(4_100), true), 0.0, "a glance back brought the line straight back");
}

/// A warning is never faded out.
///
/// The brief this was built to says it in as many words: do not
/// hide what carries a warning. The two that matter are air running
/// out and a temperature outside the comfort band, and both of them
/// are *already* hidden while they are fine -- so the failure would
/// be silent, a meter that appears because a player is drowning and
/// then fades away while they still are.
///
/// It cannot happen by construction rather than by care, and this
/// says so: the same readings the gauges are drawn from decide
/// whether there is anything to say, in the same call.
#[test]
fn a_warning_is_never_faded_out_however_long_it_lasts() {
    use primitive_shared::body;
    let freezing = BodyGauges {
        temperature_c: body::FREEZING + 1.0,
        comfort: body::Comfort::of(body::FREEZING + 1.0),
        hydration: 1.0,
        fatigue: 0.0,
        injuries: primitive_shared::injury::Injuries::default(),
        // The four the health page reads and the HUD does not.
        // `..Default::default()` would have been shorter and would
        // also have stopped these tests failing the next time a
        // gauge is added -- which is the one thing they are for.
        wetness: 0.0,
        grime: 0.0,
        recovery: 1.0,
        diet_groups: 0,
        shelter: Default::default(),
        smoke: 0.0,
        downed: None,
        red: crate::ui::downed::Red::default(),
    };
    for (name, reading) in [
        ("air running out", (0.3f32, 1.0f32, all_well())),
        ("a cold player", (1.0, 1.0, freezing)),
        ("an empty stomach", (1.0, 0.2, all_well())),
    ] {
        let (breath, nourishment, body) = reading;
        let mut attention = Attention::default();
        // Long enough that anything with a timer on it has run out
        // several times over.
        for minute in 0..5u64 {
            let drawn = stack_at(
                &mut attention,
                moment(minute * 60_000),
                1.0,
                breath,
                nourishment,
                body,
            );
            assert_eq!(
                strongest(&drawn),
                1.0,
                "{name} was faded out after {minute} minutes",
            );
        }
    }
}

/// What is in a slot is not a gauge, and does not go with them.
///
/// A player who is well, fed and watered is exactly the player who
/// is about to spend what they are carrying, and a count that
/// vanished because nothing was wrong would be the auto-hiding
/// taking away the one number that is never about the player at
/// all.
#[test]
fn the_counts_on_the_hotbar_do_not_fade_with_the_gauges() {
    let mut stocked = Inventory::new();
    stocked.add(BLOCK_STONE, 42);
    let mut attention = Attention::default();
    let mut vertices = Vec::new();
    for at in [moment(0), moment(20_000)] {
        vertices.clear();
        // Carried as nothing: forty-two stones are a load past running,
        // and the overloaded row would rightly hold the gauges up -- the
        // count is what this is about, not the weight of it.
        build_carrying(
            FontAtlas::for_test(),
            1.0,
            false,
            1.0,
            1.0,
            all_well(),
            &stocked,
            0.0,
            None,
            &mut attention,
            at,
            16.0 / 9.0,
            &mut vertices,
        );
    }
    assert!(
        !vertices.is_empty() && strongest(&vertices) >= 1.0,
        "the stack count went with the gauges",
    );
    // ...and what is left really is only the count: the gauges are
    // gone rather than merely dim.
    let (lo, hi) = vertical_extent(&vertices);
    assert!(
        lo >= BOTTOM - 0.01 && hi <= BOTTOM + SLOT + 0.01,
        "something other than a stack count survived the fade: {lo}..{hi}",
    );
}

#[test]
fn an_empty_slot_shows_no_count_and_a_stocked_one_does() {
    let empty = Inventory::new();
    let mut p = painter();
    stack_counts(&mut p, &empty);
    assert!(
        p.vertices.is_empty(),
        "an empty hotbar should print no numbers at all"
    );

    let mut stocked = Inventory::new();
    stocked.add(BLOCK_STONE, 5);
    let mut p = painter();
    stack_counts(&mut p, &stocked);
    assert!(!p.vertices.is_empty(), "a stocked slot printed no count");
}

#[test]
fn counts_stay_inside_their_slots() {
    let mut inventory = Inventory::new();
    inventory.add(BLOCK_STONE, 300);
    let mut p = painter();
    stack_counts(&mut p, &inventory);
    let (lo, hi) = vertical_extent(&p.vertices);
    assert!(
        lo >= BOTTOM - 0.01 && hi <= BOTTOM + SLOT + 0.01,
        "a stack count ({lo}..{hi}) escaped its slot"
    );
}

/// **The other half of the same bug.** `no_meter_lands_on_the_hotbar`
/// checks that nothing here overlaps the bar *vertically*; nothing
/// checked horizontally, and so every strip in this file hung a
/// sixth of the screen out past the left end of the thing it is
/// drawn over for as long as it has existed.
///
/// The slack the readout used to be allowed on the right is gone
/// with the reason for it: the figures are inside the stack now,
/// and the stack is the bar. Nothing may start left of the bar and
/// nothing may end right of it.
#[test]
fn the_gauges_are_laid_out_inside_their_panel() {
    use crate::ui::hotbar;
    // That the *constants* line up is asserted at build time, beside
    // them. What this checks is that what is actually drawn stays
    // there too, which they only imply: a border is drawn outside
    // the rectangle it is given, and the overhang that produced was
    // the whole of the original bug.
    let mut vertices = Vec::new();
    build_into(
        FontAtlas::for_test(),
        1.0,
        false,
        1.0,
        1.0,
        BodyGauges::default(),
        &Inventory::new(),
        None,
        &mut Attention::default(),
        std::time::Instant::now(),
        16.0 / 9.0,
        &mut vertices,
    );
    let (lo, hi) = horizontal_extent(&vertices);
    // **The marks are the one thing outside the bar's span, and by
    // exactly the column they were given.** Everything else here is
    // still held to the hotbar's own edges -- that was the original
    // bug and it has not stopped being one. What changed is that
    // there is now a column of pictograms to the left of the
    // gauges; see `band_icon`. Written as the column rather than as
    // a slacker bound, so a mark that grew or wandered still fails.
    // In the panel now, marks and all: the panel is the stack's edge.
    let _ = hotbar::RIGHT;
    assert!(lo >= GAUGE_PANEL.x0 - 1e-6, "something is drawn at {lo}, left of the panel at {}", GAUGE_PANEL.x0);
    assert!(hi <= GAUGE_PANEL.x1 + 1e-6, "something is drawn at {hi}, past the panel's right edge at {}", GAUGE_PANEL.x1);
}

/// A phone's own aspect and interface size still put the stack on
/// the screen.
///
/// The HUD is authored as if the window were square and then grown
/// about the bottom of the screen by whatever INTERFACE SIZE says,
/// so a stack that is now as wide as the hotbar is a stack that
/// grows with it: at 1.65 the bar reaches 0.77 either side of the
/// middle, and a narrow window is where that lands off the edge.
/// The device this is played on is 2712x1220 at 1.65.
#[test]
fn the_stack_stays_on_a_phone_screen_at_the_size_it_is_played_at() {
    let mut vertices = Vec::new();
    build_into(
        FontAtlas::for_test(),
        0.5,
        false,
        0.4,
        0.4,
        BodyGauges {
            temperature_c: 12.0,
            comfort: primitive_shared::body::Comfort::of(12.0),
            hydration: 0.4,
            fatigue: 0.0,
            injuries: primitive_shared::injury::Injuries::default(),
            wetness: 0.0,
            grime: 0.0,
            recovery: 1.0,
            diet_groups: 0,
            shelter: Default::default(),
            smoke: 0.0,
            downed: None,
            red: crate::ui::downed::Red::default(),
        },
        &Inventory::new(),
        None,
        &mut Attention::default(),
        std::time::Instant::now(),
        16.0 / 9.0,
        &mut vertices,
    );
    let (aspect, scale) = (2712.0_f32 / 1220.0, 1.65_f32);
    widgets::scale_about(&mut vertices, widgets::anchor::BOTTOM(aspect), scale);
    let (lo, hi) = horizontal_extent(&vertices);
    assert!(
        lo >= -aspect && hi <= aspect,
        "at size {scale} the stack runs {lo}..{hi} across a screen {aspect} wide",
    );
    // ...and upward, where a phone has far less to spare: six
    // strips grown by two thirds is a wall of bars, and the one
    // thing it must not do is reach the crosshair.
    let (_, top) = vertical_extent(&vertices);
    assert!(top < 0.0, "at size {scale} the stack reaches {top}");
}

/// **No two rows overlap, and every row is inside the column**, on a
/// desktop and on a phone, at every place a row can be.
///
/// The bug the old bands were written to stop coming back -- a strip that
/// spelled out its own offset and landed on the hotbar -- has the same
/// shape here: a row placed anywhere but by `row_rect` would be a row that
/// can land on its neighbour or hang out of the column the belt, the chat
/// and the thumbs keep clear of.
#[test]
fn no_two_rows_overlap_and_every_row_is_inside_the_column_on_both_shapes() {
    for touch in [false, true] {
        let panel = column_panel(touch);
        let rows: Vec<Rect> = (0..MOST_ROWS).map(|i| row_rect(i, touch)).collect();
        for (i, a) in rows.iter().enumerate() {
            assert!(
                a.x0 >= panel.x0 - 1e-6 && a.x1 <= panel.x1 + 1e-6 && a.y0 >= panel.y0 - 1e-6 && a.y1 <= panel.y1 + 1e-6,
                "touch {touch}: row {i} at {a:?} is outside the column {panel:?}",
            );
            assert!(a.height() > 0.0, "touch {touch}: row {i} has no height");
            for (k, b) in rows.iter().enumerate().skip(i + 1) {
                assert!(
                    a.y1 < b.y0 || b.y1 < a.y0 || a.x1 < b.x0 || b.x1 < a.x0,
                    "touch {touch}: rows {i} and {k} touch or overlap: {a:?} and {b:?}",
                );
            }
        }
        // The first row is the corner's: on the floor of a desktop, under
        // the top of a phone.
        let corner = if touch { (rows[0].y1 - panel.y1).abs() } else { (rows[0].y0 - panel.y0).abs() };
        assert!(corner < 1e-6, "touch {touch}: the first row is not in the column's corner");
    }
}

/// Which rows have a mark at their left, by their index out from the
/// corner.
///
/// Found by looking in the place the marks are drawn rather than by
/// counting quads: a mark is several quads and the count depends on the
/// picture, which is not what any of this is about. The plate's corners
/// are at the row's ends and the groove starts past the mark, so the only
/// thing in that place is the mark -- or the thermometer's bulb and the
/// root of its tube, which are the warmth's mark.
fn marked_rows(vertices: &[HotbarVertex]) -> Vec<usize> {
    let (x, _) = mark_centre(first_row(), DESKTOP_ROW);
    let mark = DESKTOP_ROW.mark;
    let (left, right) = (x - mark / 2.0, x + mark / 2.0 + mark / ICON_GRID as f32);
    let mut marked: Vec<usize> = Vec::new();
    for v in vertices {
        if v.position[0] < left - 1e-4 || v.position[0] > right + 1e-4 {
            continue;
        }
        let Some(index) = (0..MOST_ROWS).find(|&i| {
            let row = row_rect(i, false);
            v.position[1] >= row.y0 - 1e-4 && v.position[1] <= row.y1 + 1e-4
        }) else {
            continue;
        };
        if !marked.contains(&index) {
            marked.push(index);
        }
    }
    marked.sort();
    marked
}

/// Every meter on screen carries its own mark, and a meter that is
/// not on screen carries none -- **and leaves no hole**.
///
/// The marks are found in rows 0, 1, 2... with none skipped: the column
/// shrinks to what is on screen rather than keeping a place for breath and
/// warmth while they are not there, the comb with teeth missing the old
/// bands drew.
#[test]
fn a_meter_is_marked_exactly_when_it_is_on_screen_and_leaves_no_hole_when_it_is_not() {
    // Cold, thirsty and *tired*: all six meters have something to
    // say, which is what the first half of this test is about.
    // Tiredness has to be past `REST_SHOWS_AT` for the same reason
    // the body has to be cold -- a meter with nothing to say is not
    // drawn, and a fixture that forgot that would be asserting the
    // wrong number.
    let cold = BodyGauges {
        temperature_c: 12.0,
        comfort: primitive_shared::body::Comfort::of(12.0),
        hydration: 0.5,
        fatigue: 0.6,
        injuries: primitive_shared::injury::Injuries::default(),
        // The four the health page reads and the HUD does not.
        // `..Default::default()` would have been shorter and would
        // also have stopped these tests failing the next time a
        // gauge is added -- which is the one thing they are for.
        wetness: 0.0,
        grime: 0.0,
        recovery: 1.0,
        diet_groups: 0,
        shelter: Default::default(),
        smoke: 0.0,
        downed: None,
        red: crate::ui::downed::Red::default(),
    };
    let everything = stack_at(&mut Attention::default(), std::time::Instant::now(), 0.5, 0.4, 0.5, cold);
    assert_eq!(marked_rows(&everything), (0..6).collect::<Vec<_>>(), "not every meter on screen has a mark");

    // Air full, the body comfortable and the player rested: three
    // meters gone, and their three marks with them.
    let quiet = stack_at(&mut Attention::default(), std::time::Instant::now(), 0.5, 1.0, 0.5, all_well_but_thirsty());
    assert_eq!(marked_rows(&quiet), vec![0, 1, 2], "a mark was drawn beside a meter that is not there");

    // Cold, and only cold: the thermometer is the fourth row, straight
    // above the water, not the sixth with two empty places under it.
    let only_cold = BodyGauges { fatigue: 0.0, ..cold };
    let drawn = stack_at(&mut Attention::default(), std::time::Instant::now(), 0.5, 1.0, 0.5, only_cold);
    assert_eq!(marked_rows(&drawn), vec![0, 1, 2, 3], "the column kept a hole where breath and rest are not");
    assert_eq!(column(1.0, &only_cold, 0.0)[3], GaugeRow::Warmth);
}

/// Comfortable, breathing, and short of water -- so the stack is up
/// and two of its six meters are not.
fn all_well_but_thirsty() -> BodyGauges {
    BodyGauges {
        hydration: 0.5,
        ..all_well()
    }
}

/// No two marks touch, and the lowest is on the column's floor, not
/// under it.
///
/// Asserted at build time as a relation between constants (a mark is no
/// taller than a plate), and here against what is actually drawn.
#[test]
fn the_marks_beside_the_meters_touch_neither_each_other_nor_the_belt() {
    let vertices = stack_at(
        &mut Attention::default(),
        std::time::Instant::now(),
        0.5,
        0.4,
        0.5,
        BodyGauges {
            temperature_c: 12.0,
            comfort: primitive_shared::body::Comfort::of(12.0),
            hydration: 0.5,
            fatigue: 0.0,
            injuries: primitive_shared::injury::Injuries::default(),
            wetness: 0.0,
            grime: 0.0,
            recovery: 1.0,
            diet_groups: 0,
            shelter: Default::default(),
            smoke: 0.0,
            downed: None,
            red: crate::ui::downed::Red::default(),
        },
    );
    let (x, _) = mark_centre(first_row(), DESKTOP_ROW);
    let (left, right) = (x - DESKTOP_ROW.mark / 2.0, x + DESKTOP_ROW.mark / 2.0);
    let lowest = vertices
        .iter()
        .filter(|v| v.position[0] >= left - 1e-4 && v.position[0] <= right + 1e-4)
        .fold(f32::MAX, |low, v| low.min(v.position[1]));
    assert!(lowest >= GAUGE_PANEL.y0 - 1e-6, "the lowest mark reaches {lowest}, under the column's floor at {}", GAUGE_PANEL.y0);
    // Marks at row centres, each one no taller than the pitch it is
    // stacked at -- which is what stops it touching its neighbour.
    let centres: Vec<f32> = marked_rows(&vertices).into_iter().map(|i| row_rect(i, false).centre_y()).collect();
    assert_eq!(centres.len(), 5, "five meters were up and {} were marked", centres.len());
    for pair in centres.windows(2) {
        assert!(pair[1] - pair[0] >= DESKTOP_ROW.mark, "two marks at {} and {} are closer than a mark is tall", pair[0], pair[1]);
    }
}

/// Every mark is a picture rather than a blank or a full square.
///
/// **A mark with no cells set draws nothing and a mark with all of
/// them draws a box**, and both look exactly like a bug in the
/// stack rather than like an icon. Cheap to state and it is the one
/// thing about the artwork a test can actually judge.
#[test]
fn no_mark_is_empty_and_none_is_a_solid_block() {
    for gauge in GAUGE_LEGEND {
        let (icon, msg) = (gauge.icon, gauge.name);
        let set: u32 = icon.0.iter().map(|row| row.count_ones()).sum();
        let cells = (ICON_GRID * ICON_GRID) as u32;
        assert!(
            set > 3 && set < cells - 3,
            "{msg:?} sets {set} of {cells} cells, which is a blank or a block",
        );
        for row in icon.0 {
            assert!(
                row < (1 << ICON_GRID),
                "{msg:?} has a row {row:#07b} wider than the grid",
            );
        }
    }
    // ...and no two of them are the same picture, which is the one
    // way a legend of six can be a legend of five.
    for (index, a) in GAUGE_LEGEND.iter().enumerate() {
        for b in GAUGE_LEGEND.iter().skip(index + 1) {
            assert_ne!(a.icon, b.icon, "two meters share a mark ({:?})", b.name);
        }
    }
}

/// The colour half of the same property, and it is the half that
/// actually failed.
///
/// Seven strips of identical shape, identical width and identical
/// spacing carry their whole identity in a hue. Four of them had
/// quietly become the same blue and three the same brown, each for
/// a good local reason, over the releases that took the stack from
/// three meters to seven. Nothing could catch that but laying the
/// colours side by side, which is what this does.
///
/// **Manhattan distance in straight RGB, not a perceptual space.**
/// A proper one would be better and is not worth a dependency for a
/// table of seven: what is being asked is "are these two obviously
/// different", and at a third of a unit summed across the channels
/// they always are. The number was set against the failures it has
/// to catch -- the old stamina and breath came to 0.10 between them
/// and the old food and thirst warning to 0.14.
///
/// **Two meters are left out, and it is the same reason twice:
/// neither is a plain coloured strip.** Health is notched into ten
/// segments with a figure in a well at the end of it, and warmth is
/// a zoned track with a marker and a temperature written along it.
/// Both are recognised by shape before their colour is looked at,
/// and neither *has* a colour -- health's is a reading on a
/// green-to-red ramp and warmth's is one of six points on a scale,
/// so what stands for them in [`GAUGE_LEGEND`] is the nearest
/// single thing for the key and the health page rather than a name.
/// The five this does check are strips and nothing else, which is
/// exactly where the confusion was. Leaving warmth in would have
/// meant holding the food bar away from a temperature that is
/// *supposed* to be warm-coloured, and the whole stack would have
/// been pushed around by a comparison that no eye ever makes.
#[test]
fn no_two_meters_are_drawn_in_colours_a_player_could_confuse() {
    const CONFUSABLE: f32 = 0.30;
    let apart = |a: [f32; 4], b: [f32; 4]| {
        (0..3).map(|c| (a[c] - b[c]).abs()).sum::<f32>()
    };
    let shaped = |gauge: &&Gauge| {
        matches!(gauge.name, crate::ui::lang::Msg::GaugeWarmth)
    };
    let strips = || GAUGE_LEGEND.iter().filter(|g| !shaped(g));
    assert_eq!(strips().count(), 5, "a meter arrived or left without this test being told");
    for (index, a) in strips().enumerate() {
        for b in strips().skip(index + 1) {
            let distance = apart(a.ink, b.ink);
            assert!(
                distance > CONFUSABLE,
                "{:?} and {:?} are {distance:.2} apart: {:?} against {:?}",
                a.name,
                b.name,
                a.ink,
                b.ink,
            );
        }
    }
    // The low-on-it colour of a meter is the *same* meter held
    // back, never a hue somebody else owns. Thirst running out used
    // to be drawn in the food bar's ochre, which is the worst
    // possible moment for a meter to look like its neighbour.
    for (low, full, name) in [
        (PARCHED_FILL, WATER_FILL, "thirst"),
        (HUNGRY_FILL, FED_FILL, "hunger"),
        (WEARY_FILL, RESTED_FILL, "tiredness"),
    ] {
        for other in strips().filter(|g| apart(g.ink, full) > 1e-6) {
            assert!(
                apart(low, other.ink) > apart(low, full),
                "a low {name} bar is nearer {:?} than it is to its own hue",
                other.name,
            );
        }
    }
}

#[test]
fn the_breath_meter_is_only_there_while_the_air_is_going() {
    // A gauge that is always on screen and always full is a gauge
    // nobody reads -- and this one is full for almost the whole
    // game.
    let inventory = Inventory::new();
    let hud = |breath| {
        build(
            FontAtlas::for_test(),
            1.0,
            false,
            breath,
            // how full: irrelevant to what this test asserts
            1.0,
            // ...and so are the two the world drives.
            BodyGauges::default(),
            &inventory,
            None,
        )
    };
    let dry = hud(1.0).len();
    assert!(hud(0.5).len() > dry, "no meter while the air is running out");
    assert_eq!(hud(1.0).len(), dry);
    // An empty one still draws its track: "no air left" has to look
    // different from "no meter".
    assert!(hud(0.0).len() > dry);
    // Nonsense from the wire reads as full rather than as drowning.
    assert_eq!(hud(f32::NAN).len(), dry);
}

#[test]
fn a_notice_is_drawn_while_it_lasts_and_not_after() {
    let inventory = Inventory::new();
    let hud = |notice| {
        build(
            FontAtlas::for_test(),
            1.0,
            false,
            1.0,
            // how full: irrelevant to what this test asserts
            1.0,
            BodyGauges::default(),
            &inventory,
            notice,
        )
    };
    let quiet = hud(None);
    assert!(
        hud(Some(("you are not carrying that", 1.0))).len() > quiet.len(),
        "a refusal drew nothing"
    );
    assert_eq!(
        hud(Some(("faded away", 0.0))).len(),
        quiet.len(),
        "a spent notice was still drawn"
    );
    assert_eq!(hud(Some(("", 1.0))).len(), quiet.len(), "an empty notice drew a plate");
}

/// The gauge at the crosshair, drawn the way the frame draws it, as the
/// numbers that tell one picture from another.
fn gauge_drawn(gauge: LineGauge) -> Vec<u32> {
    let mut painter = Painter::new(FontAtlas::for_test());
    line_gauge(&mut painter, gauge);
    painter.vertices.iter().flat_map(|v| [v.position[0].to_bits(), v.position[1].to_bits(), v.tint[0].to_bits()]).collect()
}

/// The gauge as the frame reads it off the arms (`frame::interface::build`).
fn arms_gauge(arms: &crate::logic::arms::Arms) -> LineGauge {
    LineGauge::reading(None, arms.draw_power(), arms.throw_charge(), None)
}

/// **"Полоска силы при замахе лагает и не всегда появляется."** A pebble
/// wound back on the drop key, played a frame at a time through the real
/// `Arms`: the gauge is on the screen from the first frame of the hold,
/// fills a step on every frame until the throw is whole -- and every frame
/// it moves is a frame whose interface key (`UiKey`) moved, which is what
/// lays the overlay out again; it was not on the key, and the gauge drawn
/// on the screen stood still or never came -- and it is gone the frame the
/// key is let go.
#[test]
fn a_throw_held_back_shows_its_gauge_from_the_first_frame_and_it_moves_every_frame() {
    use crate::logic::arms::{Arms, Wants};
    let dt = 1.0 / 60.0;
    let start = std::time::Instant::now();
    let mut arms = Arms::default();
    let mut stamina = crate::logic::stamina::Stamina::new();
    let wants = |held: bool| Wants {
        throwable: Some(primitive_shared::types::BLOCK_PEBBLE),
        holding: true,
        drop_held: held,
        ..Wants::default()
    };
    let full = (primitive_shared::throwing::FULL_CHARGE_SECONDS / dt) as usize;
    let key = |gauge: LineGauge| crate::UiKey { in_game: true, line_gauge: gauge, ..crate::UiKey::default() };
    let mut last: Option<(Vec<u32>, crate::UiKey)> = None;
    for frame in 0..full + 10 {
        let now = start + std::time::Duration::from_secs_f32(frame as f32 * dt);
        arms.step(dt, now, wants(true), &mut stamina);
        // The breath held, as `frame::arms` holds it: nothing else on the
        // key moves while a throw is wound back.
        if arms.is_charging() {
            stamina.hold_breath();
        }
        let gauge = arms_gauge(&arms);
        let drawn = gauge_drawn(gauge);
        assert!(!drawn.is_empty(), "frame {frame} of the hold drew no gauge");
        if let Some((last_drawn, last_key)) = &last {
            if frame < full - 1 {
                assert!(&drawn != last_drawn, "the gauge stood still on frame {frame} of the hold");
            }
            if &drawn != last_drawn {
                assert!(&key(gauge) != last_key, "frame {frame} drew a new gauge and kept the interface's key");
            }
        }
        last = Some((drawn, key(gauge)));
    }
    let now = start + std::time::Duration::from_secs_f32((full + 10) as f32 * dt);
    arms.step(dt, now, wants(false), &mut stamina);
    assert!(gauge_drawn(arms_gauge(&arms)).is_empty(), "the gauge outlived the throw");
}

/// **A throw's gauge says where a drop ends**: a mark on the bar at
/// `throwing::DROPS_BELOW`, there for a throw and for nothing else -- a rod
/// and a bow have no drop under them.
#[test]
fn a_throws_gauge_marks_where_a_drop_becomes_a_throw_and_a_bows_does_not() {
    let throw = gauge_drawn(LineGauge::reading(None, None, Some(0.05), None));
    let bow = gauge_drawn(LineGauge::reading(None, Some(0.05), None, None));
    let rod = gauge_drawn(LineGauge::reading(Some(0.05), None, None, None));
    assert!(throw.len() > bow.len(), "a throw's gauge has no mark on it");
    assert_eq!(bow.len(), rod.len(), "a bow's gauge is marked as if it could drop");
}

#[test]
fn the_line_gauge_is_drawn_only_while_there_is_a_line_to_read() {
    let mut painter = Painter::new(FontAtlas::for_test());
    line_gauge(&mut painter, LineGauge::default());
    assert!(painter.vertices.is_empty(), "the gauge was drawn with no rod in anybody's hand");
    line_gauge(&mut painter, LineGauge { winding: Some(0.5), ..LineGauge::default() });
    let winding = painter.vertices.len();
    assert!(winding > 0, "a rod being wound back showed nothing");
    // A fish on the line reads as strain whatever the wind-up says, and
    // the two are different colours: one bar, two readings.
    let mut fighting = Painter::new(FontAtlas::for_test());
    line_gauge(&mut fighting, LineGauge { winding: Some(0.5), strain: Some(0.5), drops_below: None });
    assert_eq!(fighting.vertices.len(), winding, "the two readings are not the same bar");
    let wind_colour = painter.vertices.last().expect("drawn").tint;
    let strain_colour = fighting.vertices.last().expect("drawn").tint;
    assert!(wind_colour != strain_colour, "the wind-up and the strain look the same");
}

#[test]
fn a_notice_sits_clear_of_the_hotbar_and_the_crosshair() {
    // Over the bar it hides the thing the message is usually about;
    // over the middle of the screen it is in the way of aiming.
    let mut p = painter();
    notice(&mut p, "no room for that", 1.0);
    let (low, high) = vertical_extent(&p.vertices);
    assert!(low > BOTTOM + SLOT, "the notice overlaps the hotbar");
    assert!(high < 0.0, "the notice reaches the crosshair");
}

/// ...and clear of the gauges, which is the half nobody checked.
///
/// **The notice was drawn across the temperature scale.** Its
/// height was a chosen offset from the health gauge, fixed when
/// there was one strip above it; there are three now, and the
/// plate's lower edge had ended up below the top of them. Both
/// bounds it did have were satisfied the whole time -- above the
/// hotbar, below the crosshair -- which is the shape of a guard
/// test that guards the wrong two things.
///
/// Measured on what is drawn rather than on the offset, because the
/// offset was the thing that was wrong.
#[test]
fn a_notice_is_not_printed_across_the_gauges() {
    let mut p = painter();
    notice(&mut p, "you are not carrying that", 1.0);
    // The gauges are beside the belt now, so "not across them" is a
    // question about both directions: the plate and the panel may
    // share a row or a column, never both.
    let (bottom, top) = vertical_extent(&p.vertices);
    let (left, right) = horizontal_extent(&p.vertices);
    let apart = bottom >= GAUGE_PANEL.y1 || top <= GAUGE_PANEL.y0 || left >= GAUGE_PANEL.x1 || right <= GAUGE_PANEL.x0;
    assert!(apart, "the notice spans {left}..{right} x {bottom}..{top}, over the gauges' panel {GAUGE_PANEL:?}");
}

/// **...and neither is the first minute's line**, which is the
/// same mistake made again one row up.
///
/// It was placed "just over the belt" -- `hotbar::TOP + 0.055` -- and
/// the HUD snapshot showed it printed straight across the stamina
/// strip and the breath gauge, because the strip nothing else uses is
/// not over the belt. Measured on what is drawn, against the notice's
/// plate as well as the gauges: the two can be up at once, and a
/// refusal while a new player is being told to pick up a stone must
/// not land on the same row.
///
/// In every language, because the plate is as wide as its words and
/// the words are not the same length twice: `there are stones lying
/// on the ground` is the English of a line Polish spells half again
/// longer, and a plate wider than the belt is a plate lying on the
/// world.
#[test]
fn the_first_minutes_line_clears_the_gauges_the_notice_and_the_belt() {
    for language in crate::ui::lang::Language::ALL.iter().copied() {
        let mut p = painter();
        first_minute_line(&mut p, language.text(crate::ui::lang::Msg::StepStone));
        let (low, high) = vertical_extent(&p.vertices);
        // The column stands in the corner beside the belt now, so "clear
        // of the gauges" is a question in both directions, on the glass:
        // the line and the column, at its tallest, may share a row or a
        // column of the screen, never both.
        let (left, right) = horizontal_extent(&p.vertices);
        for aspect in [4.0f32 / 3.0, 16.0 / 9.0, 21.0 / 9.0] {
            let column = gauges_on_glass(aspect, 1.0, false).expect("the shipped sheet shows the gauges");
            let apart = low >= column.y1 || high <= column.y0 || left >= column.x1 || right <= column.x0;
            assert!(apart, "{language:?} at {aspect}: the line spans {left}..{right} x {low}..{high}, over the column {column:?}");
        }
        assert!(
            low > NOTICE_Y + NOTICE_HALF_HEIGHT,
            "{language:?}: the line starts at {low}, on the notice's plate which reaches {}",
            NOTICE_Y + NOTICE_HALF_HEIGHT,
        );
        assert!(high < 0.0, "{language:?}: the line reaches the crosshair");
        // ...and its plate fits the window at its narrowest, which
        // is the square one -- the belt is 0.93 across and a line
        // wider than the glass is a line on the world.
        let widest = p
            .vertices
            .iter()
            .fold(0.0f32, |so_far, v| so_far.max(v.position[0].abs()));
        assert!(widest < 1.0, "{language:?}: the plate is {widest} from the middle, past a square window's edge");
    }
}

/// The glyphs of a painting, as (left, width) in screen pixels.
fn glyph_columns(vertices: &[crate::ui::hotbar::HotbarVertex], screen: crate::ui::widgets::Screen) -> Vec<(f32, f32)> {
    vertices
        .chunks_exact(6)
        .filter(|quad| quad[0].tex_layer != crate::ui::hotbar::UNTEXTURED && quad[0].uv != quad[2].uv)
        .map(|quad| {
            let xs = quad.iter().map(|v| (v.position[0] + screen.aspect) / screen.pixel());
            let (lo, hi) = xs.fold((f32::MAX, f32::MIN), |(lo, hi), x| (lo.min(x), hi.max(x)));
            (lo, hi - lo)
        })
        .collect()
}

/// **On a 640 by 360 window the first minute's line read `thsrs ars stonss
/// lying on ths grcund`**: a font pixel was 0.45 of a screen pixel, a whole
/// letter four pixels wide. Told the window, every glyph is a whole ten
/// pixels -- a font pixel to a pixel -- starting on a pixel's edge, and the
/// line still clears the gauges and the notice and fits the window.
#[test]
fn the_first_minutes_line_on_a_small_window_is_a_whole_pixel_a_font_pixel_on_the_grid() {
    let screen = crate::ui::widgets::Screen::new(640, 360);
    for language in crate::ui::lang::Language::ALL.iter().copied() {
        let mut p = painter().on_screen(screen);
        first_minute_line(&mut p, language.text(crate::ui::lang::Msg::StepStone));
        let glyphs = glyph_columns(&p.vertices, screen);
        assert!(!glyphs.is_empty(), "{language:?}: nothing was written");
        for (left, width) in glyphs {
            assert!((width - 10.0).abs() < 1e-2, "{language:?}: a glyph {width} pixels wide, not ten");
            assert!((left - left.round()).abs() < 1e-2, "{language:?}: a glyph starting {left}, between two pixels");
        }
        let (low, high) = vertical_extent(&p.vertices);
        let (left, right) = horizontal_extent(&p.vertices);
        let column = gauges_on_glass(screen.aspect, 1.0, false).expect("the shipped sheet shows the gauges");
        let apart = low >= column.y1 || high <= column.y0 || left >= column.x1 || right <= column.x0;
        assert!(apart, "{language:?}: the grown line came down onto the gauges");
        assert!(low > NOTICE_Y + NOTICE_HALF_HEIGHT, "{language:?}: the grown line came down onto the notice");
        assert!(high < 0.0, "{language:?}: the grown line reaches the crosshair");
        let widest = p.vertices.iter().fold(0.0f32, |so_far, v| so_far.max(v.position[0].abs()));
        assert!(widest < screen.aspect, "{language:?}: the grown line runs off a 640 by 360 window");
    }
}

/// ...and a window big enough to draw the face already is drawn exactly as
/// it was: telling the painter the window changes nothing there.
#[test]
fn the_first_minutes_line_on_a_big_window_is_drawn_exactly_as_before() {
    for language in crate::ui::lang::Language::ALL.iter().copied() {
        let text = language.text(crate::ui::lang::Msg::StepStone);
        let mut before = painter();
        first_minute_line(&mut before, text);
        let mut after = painter().on_screen(crate::ui::widgets::Screen::new(1920, 1080));
        first_minute_line(&mut after, text);
        let at = |p: &Painter| p.vertices.iter().map(|v| (v.position, v.uv)).collect::<Vec<_>>();
        assert_eq!(at(&before), at(&after), "{language:?}: a 1080-line window moved the line");
    }
}

/// The stick is drawn under the walking thumb, and at rest in its corner.
///
/// **It used to be drawn in its corner always**, while the stick itself
/// centred on wherever the thumb came down -- so the picture showed a
/// control that was not there, and a player read the corner as the only
/// place walking could start. Asked of the drawn quads: a face the size of
/// the ring, centred on the point the thumb landed, and a knob inside it.
#[test]
fn the_stick_is_drawn_under_the_walking_thumb_and_at_rest_in_its_corner() {
    use crate::platform::touch::{Layout, StickThumb};
    use crate::platform::Size;
    let size = (2712u32, 1220u32);
    let layout = Layout::for_size(Size::new(size.0, size.1), crate::settings::TouchLayout::default(), 1.5, false);
    let to_ui = |p: (f32, f32)| crate::ui::widgets::cursor_to_ui((p.0 as f64, p.1 as f64), size, 1.0);
    // Every flat quad's middle and width, in interface units.
    let quads = |thumb: Option<StickThumb>| -> Vec<((f32, f32), f32)> {
        let mut p = painter();
        touch_controls(&mut p, &layout, |_| false, thumb, crate::ui::lang::Language::English);
        p.vertices
            .chunks(6)
            .map(|q| {
                let xs = q.iter().map(|v| v.position[0]);
                let ys = q.iter().map(|v| v.position[1]);
                let (x0, x1) = xs.fold((f32::MAX, f32::MIN), |(a, b), x| (a.min(x), b.max(x)));
                let (y0, y1) = ys.fold((f32::MAX, f32::MIN), |(a, b), y| (a.min(y), b.max(y)));
                (((x0 + x1) / 2.0, (y0 + y1) / 2.0), x1 - x0)
            })
            .collect()
    };
    let ring_width = layout.stick.half.0 * 2.0 * 2.0 / size.1 as f32;
    let has = |quads: &[((f32, f32), f32)], at: (f32, f32), width: f32| {
        quads.iter().any(|(c, w)| (c.0 - at.0).abs() < 1e-3 && (c.1 - at.1).abs() < 1e-3 && (w - width).abs() < 1e-3)
    };

    let resting = quads(None);
    assert!(has(&resting, to_ui(layout.stick.centre), ring_width), "no ring in the corner with no thumb on it");

    let origin = (900.0, 800.0);
    let thumb = StickThumb { origin, at: (origin.0 + 2000.0, origin.1) };
    let walking = quads(Some(thumb));
    assert!(has(&walking, to_ui(origin), ring_width), "the ring is not under the thumb that is walking");
    assert!(!has(&walking, to_ui(layout.stick.centre), ring_width), "the ring stayed in the corner as well");
    // The knob is held to the rim however far the thumb went.
    let rim = (origin.0 + layout.stick.radius(), origin.1);
    assert!(
        walking.iter().any(|(c, w)| (c.0 - to_ui(rim).0).abs() < 1e-3 && *w < ring_width),
        "the knob is not on the rim in the direction of the push",
    );
}

/// Runs `body` with the layout answering as a phone's would, or as a
/// desktop's, and puts it back afterwards.
fn on_shape<T>(touch: bool, body: impl FnOnce() -> T) -> T {
    if touch {
        widgets::as_a_phone(body)
    } else {
        body()
    }
}

/// **A row on a monitor is the size the owner asked for last**: bigger
/// than the strips were -- «сделай шкалы голода воды и энергии побольше»
/// -- then thinner than Rust's own -- «сделай в стиле раст но не такими
/// толстыми» -- and then, playing on a monitor, «полоски HUD крупнее»: the
/// eighteen-pixel row grown by half. Twenty-six to twenty-eight pixels a
/// row on a 1080-line screen at INTERFACE SIZE 1, short of the
/// thirty-four a two-to-a-texel mark would have wanted, its fill and its
/// mark grown with it, and the column really drawn at that size there,
/// not shrunk to fit by the belt.
#[test]
fn a_row_on_a_1080_line_monitor_is_half_as_big_again_as_the_row_the_owner_called_thin_enough() {
    let (at, anchor) = gauge_panel(16.0 / 9.0, false);
    let drawn = GaugesDrawn { range: 0..0, anchor, left: at.map(|at| at.x0), aspect: 16.0 / 9.0 };
    let grown = drawn.growth(1.0);
    assert!((grown - 1.0).abs() < 1e-6, "the column is shrunk to {grown:.3} on a 16:9 monitor");
    let pixels = DESKTOP_ROW.height * grown * 540.0;
    assert!((26.0..=28.0).contains(&pixels), "a row is {pixels:.1} pixels tall at 1080 lines");
    let fill = DESKTOP_ROW.fill * grown * 540.0;
    assert!((16.0..=18.0).contains(&fill), "a fill is {fill:.1} pixels, not the eleven grown by half");
    // The mark a texel and a half at 1080 lines -- exactly two at 1440 --
    // and never smaller than the picture's own sixteen.
    let mark = DESKTOP_ROW.mark * grown * 540.0;
    assert!((mark - 24.0).abs() < 1e-3, "a mark is {mark:.2} pixels at 1080 lines");
    assert!((DESKTOP_ROW.mark * 720.0 - 32.0).abs() < 1e-3, "a mark is not two pixels a texel at 1440 lines");
    // ...and the words a font pixel and a half, which the four reads a
    // pixel in `hotbar.wgsl` draw evenly: the capitals fill the row the
    // way they filled the thinner one.
    let font_pixel = widgets::PIXEL * DESKTOP_ROW.words * 540.0;
    assert!((font_pixel - 1.5).abs() < 0.03, "a font pixel is {font_pixel:.2} screen pixels in a row");
}

/// **On a phone the column is no bigger on the glass than the strips'
/// panel was**, with every meter up -- the owner's «слишком массивный»
/// was about this very block -- and its fill and its marks are no smaller
/// than the strips' (`PHONE_STRIP_DP`, `ICON_SIZE`), which is the other
/// complaint, «полоски слишком маленькие».
#[test]
fn six_meters_on_a_phone_take_no_more_glass_than_the_six_strips_did() {
    // The strips' panel, in dp, as the strips were cut: six bands of 0.014
    // at a pitch of 0.032, its marks and pads -- 0.2138 by 0.428 authored,
    // grown so that 0.014 was `PHONE_STRIP_DP`.
    let dp = |authored: f32| authored / PHONE_ROW.fill * PHONE_STRIP_DP;
    let (strips_tall, strips_wide) = (0.2138 / 0.014 * 7.5, 0.428 / 0.014 * 7.5);
    let six = dp(6.0 * PHONE_ROW.pitch() - PHONE_ROW.gap);
    let wide = dp(PHONE_ROW.width);
    assert!(six <= strips_tall, "six rows are {six:.0} dp tall, the strips' panel was {strips_tall:.0}");
    assert!(wide <= strips_wide, "a row is {wide:.0} dp wide, the strips' panel was {strips_wide:.0}");
    assert!((dp(PHONE_ROW.fill) - PHONE_STRIP_DP).abs() < 1e-4, "a fill is not the strip's thickness");
    assert!(dp(PHONE_ROW.mark) >= 15.0, "a mark is {:.1} dp", dp(PHONE_ROW.mark));
}

/// **A state's row is up exactly while it is true**, and says the most
/// particular thing there is to say.
///
/// A whole body under a light load has no state; a bruise is «Ранен»; a cut
/// that bleeds is «Кровотечение» and not «Ранен» as well; a broken bone is
/// «Перелом»; and a load is a row from the line where running stops, its
/// stage carried in the row so its plate can say yellow, orange or red.
#[test]
fn a_state_row_is_up_exactly_while_it_is_true() {
    use primitive_shared::injury::{Injuries, Kind, Part};
    use primitive_shared::load::{Burden, CARRY_CAPACITY_KG, FREE_CARRY_KG, STAGGER_KG, WALK_ONLY_KG};
    let with = |injuries: Injuries| BodyGauges { injuries, ..all_well() };
    assert!(states(&all_well(), 0.0).is_empty(), "a whole body with nothing on its back has a state");
    assert!(states(&all_well(), FREE_CARRY_KG + 5.0).is_empty(), "a laden walk is called overloaded");

    let mut bruised = Injuries::default();
    bruised.inflict(Part::Torso, Kind::Bruise, 0.4);
    assert_eq!(states(&with(bruised), 0.0), vec![GaugeRow::Wounded], "a bruise is not «Ранен»");

    let mut cut = Injuries::default();
    cut.inflict(Part::LeftArm, Kind::Cut, 0.9);
    assert!(cut.is_bleeding(), "the fixture's cut does not bleed");
    assert_eq!(states(&with(cut), 0.0), vec![GaugeRow::Bleeding], "a bleeding cut is not a bleeding row alone");

    let mut broken = Injuries::default();
    broken.inflict(Part::RightLeg, Kind::Fracture, 0.8);
    assert_eq!(states(&with(broken), 0.0), vec![GaugeRow::Fracture], "a broken leg is not «Перелом» alone");

    for (kg, stage) in [
        (WALK_ONLY_KG + 1.0, Burden::Heavy),
        (STAGGER_KG + 1.0, Burden::Staggering),
        (CARRY_CAPACITY_KG + 1.0, Burden::Immovable),
    ] {
        assert_eq!(states(&all_well(), kg), vec![GaugeRow::Overloaded(stage)], "{kg} kg is not {stage:?}");
    }
    // ...each stage in its own colour.
    let plates: Vec<[f32; 4]> = [Burden::Heavy, Burden::Staggering, Burden::Immovable].map(|b| state_look(GaugeRow::Overloaded(b)).1).to_vec();
    assert_eq!(plates, vec![STATE_HEAVY, STATE_STAGGERING, STATE_IMMOVABLE]);
}

/// **The states stand on the far side of every meter**, so a meter never
/// moves because a cut started bleeding -- and they are drawn, and gone
/// again, with what they say.
#[test]
fn the_states_stand_past_the_meters_and_come_and_go_with_the_body() {
    use primitive_shared::injury::{Injuries, Kind, Part};
    let mut hurt = Injuries::default();
    hurt.inflict(Part::LeftArm, Kind::Cut, 0.9);
    hurt.inflict(Part::RightLeg, Kind::Fracture, 0.8);
    let body = BodyGauges { injuries: hurt, hydration: 0.5, ..all_well() };
    let rows = column(0.5, &body, 85.0);
    let first_state = rows.iter().position(|r| r.is_state()).expect("no state row");
    assert!(rows[first_state..].iter().all(|r| r.is_state()), "a meter stands past a state: {rows:?}");
    assert_eq!(&rows[..4], &[GaugeRow::Food, GaugeRow::Stamina, GaugeRow::Water, GaugeRow::Air], "the meters moved for the states");
    assert_eq!(rows.len(), 7, "three states were true and the column holds {rows:?}");

    // Drawn: the words are on the glass while the states are true and not after.
    let words = |body: BodyGauges, kg: f32| {
        let (_, lines) = widgets::while_recording_text(|| {
            let mut out = Vec::new();
            build_carrying(FontAtlas::for_test(), 1.0, false, 1.0, 0.8, body, &Inventory::new(), kg, None, &mut Attention::default(), moment(0), 16.0 / 9.0, &mut out);
        });
        lines.into_iter().map(|l| l.text).collect::<Vec<_>>()
    };
    let english = |msg| crate::ui::lang::Language::English.text(msg).to_string();
    let up = words(body, 85.0);
    for msg in [crate::ui::lang::Msg::HudBleeding, crate::ui::lang::Msg::HudFracture, crate::ui::lang::Msg::HudOverloaded] {
        assert!(up.contains(&english(msg)), "{msg:?} is not written while it is true: {up:?}");
    }
    let well = words(BodyGauges { hydration: 0.5, ..all_well() }, 10.0);
    for msg in [crate::ui::lang::Msg::HudBleeding, crate::ui::lang::Msg::HudFracture, crate::ui::lang::Msg::HudOverloaded, crate::ui::lang::Msg::HudWounded] {
        assert!(!well.contains(&english(msg)), "{msg:?} is written for a body it is not true of: {well:?}");
    }
}

/// **Every reading and every state's word is inside its plate, in all four
/// languages, on both shapes** -- the longest words there are, beside the
/// widest numbers: «КРОВОТЕЧЕНИЕ», «PRZECIĄŻENIE» and a hundred and ten
/// kilograms, a hundred per cent, and the degrees.
///
/// A reading that ran off its plate would be a number on the world, which
/// over snow is no number at all; a word that ran into the kilograms would
/// be one smear.
#[test]
fn every_reading_and_word_fits_inside_its_plate_in_all_four_languages() {
    use crate::ui::lang::Language;
    use primitive_shared::load::Burden;
    for touch in [false, true] {
        on_shape(touch, || {
            let shape = row_shape_for(touch);
            let row = first_row();
            for language in Language::ALL.iter().copied() {
                let mut drawings = Vec::new();
                for state in [GaugeRow::Overloaded(Burden::Immovable), GaugeRow::Wounded, GaugeRow::Fracture, GaugeRow::Bleeding] {
                    let (_, lines) = widgets::while_recording_text(|| state_row(&mut painter(), row, shape, state, 110.0, language));
                    drawings.push((format!("{state:?}"), lines));
                }
                for (name, draw) in [
                    ("a full meter", Box::new(|p: &mut Painter| nourishment_bar(p, row, 1.0)) as Box<dyn Fn(&mut Painter)>),
                    ("the warmth", Box::new(|p: &mut Painter| temperature_gauge(p, row, BodyGauges { temperature_c: 46.0, comfort: primitive_shared::body::Comfort::of(46.0), ..Default::default() }))),
                ] {
                    let (_, lines) = widgets::while_recording_text(|| draw(&mut painter()));
                    drawings.push((name.to_string(), lines));
                }
                // The descender rows hang below the capitals that are
                // centred on the plate, and a reading or a capital word
                // never puts ink in them.
                let down = widgets::PIXEL * shape.words * (crate::engine::font::GLYPH_HEIGHT - crate::engine::font::CAP_HEIGHT) as f32;
                for (name, lines) in drawings {
                    assert!(!lines.is_empty(), "{language:?}, touch {touch}: {name} wrote nothing");
                    for line in &lines {
                        let r = line.rect;
                        assert!(
                            r.x0 >= row.x0 + shape.inset - 1e-5 && r.x1 <= row.x1 - shape.inset + 1e-5 && r.y1 <= row.y1 + 1e-5 && r.y0 >= row.y0 - down,
                            "{language:?}, touch {touch}: {name}'s {:?} at {r:?} is off its plate {row:?}",
                            line.text,
                        );
                    }
                    for (i, a) in lines.iter().enumerate() {
                        for b in lines.iter().skip(i + 1) {
                            assert!(a.rect.x1 <= b.rect.x0 || b.rect.x1 <= a.rect.x0, "{language:?}, touch {touch}: {name}'s {:?} runs into {:?}", a.text, b.text);
                        }
                    }
                }
            }
        });
    }
}

/// **The alarm flashes in the row of the meter that is hurting, wherever
/// that row has gone**: the column shrinks, so the water's row is the
/// third out from the corner and the warmth's is the fourth when nothing
/// stands between them -- a flash placed by the old bands would be over
/// the wrong row or over nothing.
#[test]
fn the_alarm_flashes_inside_the_row_of_the_meter_that_is_hurting() {
    use primitive_shared::body;
    // Out of water: the third row.
    let parched = BodyGauges { hydration: 0.0, ..all_well() };
    // Freezing and nothing else: warmth is the fourth row, not the sixth.
    let freezing = BodyGauges { temperature_c: body::FREEZING - 1.0, comfort: body::Comfort::Freezing, ..all_well() };
    for (name, nourishment, gauges, index) in [("thirst", 0.5, parched, 2usize), ("the cold", 0.5, freezing, 3)] {
        let start = moment(0);
        let mut v = Vec::new();
        // The flash's clock starts the first frame it is drawn; a quarter
        // of a second on is the top of a flash.
        for at in [start, start + std::time::Duration::from_millis(250)] {
            v.clear();
            build_into(FontAtlas::for_test(), 1.0, false, 1.0, nourishment, gauges, &Inventory::new(), None, &mut Attention::default(), at, 16.0 / 9.0, &mut v);
        }
        let flash: Vec<&HotbarVertex> = v.iter().filter(|q| q.tint[..3] == ALARM_FILL[..3] && q.tint[3] > 0.0).collect();
        assert!(!flash.is_empty(), "{name}: nothing flashed at the top of the flash");
        let row = row_rect(index, false);
        assert!(
            flash.iter().all(|q| q.position[1] >= row.y0 && q.position[1] <= row.y1 && q.position[0] >= row.x0 && q.position[0] <= row.x1),
            "{name}: the flash is not inside row {index}, {row:?}",
        );
    }
}

/// **A state holds the column up for as long as it is true**: a cut that
/// goes on bleeding, or a load past running, with every meter full, is
/// still on the screen minutes later -- a state that faded with the full
/// meters would only ever be seen beside some other trouble.
#[test]
fn a_state_holds_the_column_up_however_long_it_lasts() {
    use primitive_shared::injury::{Injuries, Kind, Part};
    let mut cut = Injuries::default();
    cut.inflict(Part::LeftArm, Kind::Cut, 0.9);
    for (name, body, kg) in [("a bleeding cut", BodyGauges { injuries: cut, ..all_well() }, 0.0), ("a staggering load", all_well(), 85.0)] {
        let mut attention = Attention::default();
        for minute in 0..4u64 {
            let mut v = Vec::new();
            build_carrying(FontAtlas::for_test(), 1.0, false, 1.0, 1.0, body, &Inventory::new(), kg, None, &mut attention, moment(minute * 60_000), 16.0 / 9.0, &mut v);
            assert_eq!(strongest(&v), 1.0, "{name} was faded out after {minute} minutes");
        }
    }
}

/// **The player's own buttons are pressed where they are drawn**, at every
/// interface size and on phones of both shapes: the face `touch_controls`
/// paints for each, taken back from interface units to the glass's pixels
/// at its middle and near its four corners, is answered by
/// `Layout::button_at` with that button and no other. Asked of the drawn
/// quads, not of the layout twice: a button whose picture and whose
/// hit-test came from two sums is the interface looking right and not
/// responding where it is drawn (CLAUDE.md).
#[test]
fn a_players_own_button_is_pressed_where_it_is_drawn_at_every_interface_size() {
    use crate::platform::touch::{room_for, Layout};
    use crate::platform::Size;
    use crate::settings::{Emits, TouchLayout};
    use crate::ui::keybinds::Action as Bind;
    for (w, h) in [(1280u32, 720u32), (2400, 1080), (2712, 1220), (1080, 2400)] {
        for scale in [1.0f32, 1.25, 1.5, 2.0] {
            let size = Size::new(w, h);
            let mut arrangement = TouchLayout::default();
            for bind in [Bind::Eat, Bind::Drop] {
                let placement = room_for(&arrangement, size, scale, h as f32 / 3.0, Emits::Bound(bind)).expect("room for two");
                arrangement.add_custom(placement).expect("a slot");
            }
            let layout = Layout::for_size(size, arrangement, scale, false);
            let mut p = painter();
            touch_controls(&mut p, &layout, |_| false, None, crate::ui::lang::Language::English);
            let quads: Vec<Rect> = p
                .vertices
                .chunks(6)
                .map(|q| {
                    let (x0, x1) = q.iter().map(|v| v.position[0]).fold((f32::MAX, f32::MIN), |(a, b), x| (a.min(x), b.max(x)));
                    let (y0, y1) = q.iter().map(|v| v.position[1]).fold((f32::MAX, f32::MIN), |(a, b), y| (a.min(y), b.max(y)));
                    Rect::new(x0, y0, x1, y1)
                })
                .collect();
            let to_ui = |p: (f32, f32)| crate::ui::widgets::cursor_to_ui((p.0 as f64, p.1 as f64), (w, h), 1.0);
            let to_px = |p: (f32, f32)| crate::ui::widgets::ui_to_cursor(p, (w, h), 1.0);
            for slot in TouchLayout::BUTTONS..TouchLayout::BUTTONS + 2 {
                let placed = layout.buttons[slot];
                let said = format!("{w}x{h} at {scale}, {:?}", placed.emits);
                assert!(placed.shown, "{said}: not on the glass");
                let (cx, cy) = to_ui(placed.centre);
                let width = placed.half.0 * 4.0 / h as f32;
                let face = quads
                    .iter()
                    .find(|q| ((q.x0 + q.x1) / 2.0 - cx).abs() < 1e-4 && ((q.y0 + q.y1) / 2.0 - cy).abs() < 1e-4 && (q.width() - width).abs() < 1e-4)
                    .unwrap_or_else(|| panic!("{said}: no face drawn for it"));
                for (fx, fy) in [(0.5, 0.5), (0.05, 0.05), (0.95, 0.05), (0.05, 0.95), (0.95, 0.95)] {
                    let drawn = (face.x0 + face.width() * fx, face.y0 + face.height() * fy);
                    let (px, py) = to_px(drawn);
                    assert_eq!(layout.button_at(px, py), Some(slot), "{said}: drawn at {drawn:?} and not pressed there ({px}, {py})");
                }
            }
        }
    }
}

/// **The centre dot is a point in the middle of the view, not the cross
/// that was taken away**: two squares, one inside the other, centred on the
/// middle and a few pixels across -- on a desktop and at a phone's physical
/// size alike.
#[test]
fn the_centre_dot_is_a_small_square_in_the_middle_not_a_cross() {
    for physical in [1.0, 1.77, 2.0] {
        let mut painter = Painter::new(crate::engine::texture::FontAtlas::for_test());
        centre_dot(&mut painter, physical);
        let v = painter.into_vertices();
        assert_eq!(v.len(), 12, "the dot is more than a rim and a core: {} vertices", v.len());
        for quad in v.chunks_exact(6) {
            let xs = quad.iter().map(|v| v.position[0]);
            let ys = quad.iter().map(|v| v.position[1]);
            let (x0, x1) = (xs.clone().fold(f32::MAX, f32::min), xs.fold(f32::MIN, f32::max));
            let (y0, y1) = (ys.clone().fold(f32::MAX, f32::min), ys.fold(f32::MIN, f32::max));
            assert!((x0 + x1).abs() < 1e-6 && (y0 + y1).abs() < 1e-6, "a part of the dot is off the middle");
            assert!((x1 - x0 - (y1 - y0)).abs() < 1e-6, "a part of the dot is a bar, not a square");
            // Under an eightieth of the window's height, at every size: on
            // a 1220-line phone, rim and all, about 11 pixels -- 4 dp.
            assert!(y1 - y0 < 0.025, "the dot is {} of the window tall at {physical}", (y1 - y0) / 2.0);
        }
    }
}

/// **A see-through button is drawn fainter and pressed where it was**: the
/// whole glass at 0.3 is the same quads at three tenths of their alpha,
/// and the layout a finger is asked against is not handed the number at all.
#[test]
fn a_see_through_button_is_the_same_quads_fainter_and_pressed_where_it_was() {
    let size = crate::platform::Size::new(2712, 1220);
    let layout = crate::platform::touch::Layout::for_size(size, crate::settings::TouchLayout::default(), 1.5, false);
    let font = crate::engine::texture::FontAtlas::for_test();
    let draw = |opacity: f32| {
        let mut painter = Painter::new(font);
        touch_controls_faded(&mut painter, &layout, |_| false, None, crate::ui::lang::Language::English, opacity);
        painter.into_vertices()
    };
    let (solid, faint) = (draw(1.0), draw(0.3));
    assert_eq!(solid.len(), faint.len(), "fading changed what is drawn");
    for (a, b) in solid.iter().zip(&faint) {
        assert_eq!(a.position, b.position, "fading moved a vertex");
        assert!((b.tint[3] - a.tint[3] * 0.3).abs() < 1e-5, "a vertex at {} alpha faded to {}", a.tint[3], b.tint[3]);
    }
    // ...and solid is the drawing as it always was.
    let mut painter = Painter::new(font);
    touch_controls(&mut painter, &layout, |_| false, None, crate::ui::lang::Language::English);
    let before = painter.into_vertices();
    assert!(before.iter().zip(&solid).all(|(a, b)| a.position == b.position && a.tint == b.tint), "the glass at full strength is not the glass it was");
}

/// **A gauges' panel the player moved is drawn where it was put**, about its
/// own middle at every INTERFACE SIZE, on the glass and clear of every
/// control of the arrangement it was put in -- and written down from the
/// corner of the quarter it is in, so `panel_at` and `panel_centre` are one
/// another's inverse.
#[test]
fn a_moved_gauges_panel_stays_where_it_was_put_on_the_glass_and_clear_of_the_thumbs() {
    for (w, h) in [(2712u32, 1220u32), (1600, 720), (2400, 1080)] {
        let aspect = w as f32 / h as f32;
        for centre in [(0.0, -0.3), (-0.9, -0.2), (aspect - 0.6, 0.4), (0.4, 0.55)] {
            let at = panel_at(aspect, centre);
            let back = panel_centre(aspect, at);
            assert!((back.0 - centre.0).abs() < 1e-5 && (back.1 - centre.1).abs() < 1e-5, "{w}x{h}: {centre:?} came back as {back:?}");
            let arrangement = crate::settings::TouchLayout { gauges: Some(at), ..Default::default() };
            for scale in [0.5, 1.0, 1.5, 2.5] {
                let Some(panel) = gauges_block_on_glass_in(aspect, scale, &arrangement) else {
                    panic!("{w}x{h}: the moved panel is not drawn");
                };
                assert!((panel.centre_x() - centre.0).abs() < 1e-4 && (panel.centre_y() - centre.1).abs() < 1e-4, "{w}x{h} at {scale}: grown off its middle to {panel:?}");
                assert!(panel.x0 >= -aspect - 1e-4 && panel.x1 <= aspect + 1e-4 && panel.y0 >= -1.0 - 1e-4 && panel.y1 <= 1.0 + 1e-4, "{w}x{h} at {scale}: {panel:?} is off the glass");
                for thumb in thumbs_on_glass_of(aspect, scale, arrangement) {
                    let meet = thumb.x0 < panel.x1 && thumb.x1 > panel.x0 && thumb.y0 < panel.y1 && thumb.y1 > panel.y0;
                    assert!(!meet, "{w}x{h} at {scale}: the panel at {centre:?} is drawn over a control at {thumb:?}");
                }
            }
        }
    }
}
