//! **Snow in layers, played**: a meadow snowed on to every depth with a yard
//! of things standing in it, and a walk off bare ground up into deep snow.
//! See `primitive_shared::dig::snow_eighths` for the layers,
//! `server logic::snowfall` for how they come and go, and `engine::mesh`'s
//! `snowed_under` for the ground under a thing standing in them.

use super::*;
use crate::ui::keybinds::Action;
use primitive_shared::dig::{snow_eighths, snow_layer};
use primitive_shared::types as t;

fn no_corrections(s: &Scenario) {
    assert!(s.corrections.is_empty(), "the server corrected the player: {:#?}", s.corrections);
}

/// A picture of `at` from `from`, the player left where they stand.
fn photograph_from(s: &mut Scenario, at: DVec3, from: DVec3, name: &str) {
    let kept = (s.camera.position, s.camera.yaw, s.camera.pitch);
    let dir = (at - from).as_vec3().normalize();
    s.camera.position = from;
    s.camera.yaw = dir.z.atan2(dir.x);
    s.camera.pitch = dir.y.asin();
    s.shot(name);
    (s.camera.position, s.camera.yaw, s.camera.pitch) = kept;
}

/// `cells` laid a row of `z` at a time, as `tracks_tests::lay` does and for
/// its reason: one edit of a few hundred cells is more block messages than a
/// client's queue holds.
type Laid = ((i32, i32, i32), t::BlockId);

fn lay(s: &mut Scenario, cells: &[Laid]) {
    let mut rows: std::collections::BTreeMap<i32, Vec<Laid>> = Default::default();
    for &cell in cells {
        rows.entry(cell.0 .2).or_default().push(cell);
    }
    for row in rows.values() {
        s.build(row);
    }
}

/// How fast the feet cross the ground over `seconds` of holding forward.
fn pace_over(s: &mut Scenario, seconds: f32) -> f64 {
    let from = s.feet();
    s.seconds(seconds);
    let to = s.feet();
    ((to.x - from.x).powi(2) + (to.z - from.z).powi(2)).sqrt() / f64::from(seconds)
}

/// **Walking into deep snow**: off a bare meadow, up a drift that rises a
/// quarter of a block at a time -- two eighths, four, then a field six deep
/// -- holding nothing but forward. The walker climbs it without a jump (each
/// step is under `PLAYER_STEP_HEIGHT`), stands on its top and not in it, is
/// slowed by it (`types::snow_drag`) and leaves prints in it, at its top; the
/// server agrees with every stride.
#[test]
fn walking_into_deep_snow_slows_the_walker_and_leaves_prints_on_its_top() {
    let mut s = Scenario::new();
    let (x0, z0) = FIELD;
    // Rain holds the snowfall's thaw off (it waits for a dry sky), and the
    // field is warm, so none falls either: the snow is what is laid here.
    s.server().console_command("/weather rain");
    let mut cells = Vec::new();
    for dx in 4..=24 {
        for dz in -3..=3 {
            let eighths = match dx {
                4 => 2,
                5 => 4,
                _ => 6,
            };
            cells.push(((x0 + dx, GROUND + 1, z0 + dz), snow_layer(eighths)));
        }
    }
    s.stand_at(feet_on(x0 - 10, z0));
    s.face(0.0);
    s.seconds(0.5);
    lay(&mut s, &cells);
    photograph_from(
        &mut s,
        DVec3::new((x0 + 8) as f64, (GROUND + 1) as f64, z0 as f64 + 0.5),
        DVec3::new((x0 - 3) as f64, (GROUND + 3) as f64, z0 as f64 + 3.5),
        "snow_walk_1_the_drift_ahead",
    );

    s.hold(Action::Forward);
    s.seconds(0.6);
    let bare = pace_over(&mut s, 1.0);
    let into = s.until(6.0, |s| s.feet().x > f64::from(x0 + 12));
    assert!(into, "the walker never got up into the drift: feet at {:?}", s.feet());
    let deep = pace_over(&mut s, 1.5);
    let feet = s.feet();
    s.release(Action::Forward);
    s.seconds(0.4);
    s.shot("snow_walk_2_in_deep_snow");

    let top = f64::from(GROUND + 1) + 0.75;
    println!("[snow walk] bare {bare:.2} b/s, six eighths deep {deep:.2} b/s, feet at {:.3} (the drift's top {top})", feet.y);
    assert!((feet.y - top).abs() < 0.05, "the walker stood at {:.3} in a drift whose top is {top}", feet.y);
    assert!(deep < bare * 0.85, "six eighths of snow left the walker {deep:.2} b/s of a bare {bare:.2}");
    assert!(deep > bare * 0.5, "six eighths of snow all but stopped the walker: {deep:.2} of {bare:.2}");

    // The prints, on the drift's top.
    let in_drift: Vec<_> = s
        .sim
        .tracks
        .all()
        .filter(|(print, _)| print.y == GROUND + 1 && print.x > x0 + 6 && print.x <= x0 + 24)
        .collect();
    assert!(in_drift.len() >= 3, "{} prints in eighteen blocks of deep snow", in_drift.len());
    let cell = (in_drift[0].0.x, in_drift[0].0.y, in_drift[0].0.z);
    assert_eq!(s.block(cell).and_then(snow_eighths), Some(6), "a print lies on {:?}", s.block(cell));
    photograph_from(
        &mut s,
        DVec3::new(feet.x - 4.0, top, feet.z),
        DVec3::new(feet.x + 1.5, top + 2.2, feet.z + 1.2),
        "snow_walk_3_the_prints_behind",
    );
    no_corrections(&s);
}

/// **A meadow and a yard at every depth**: the snow held at nought, two,
/// four and eight eighths round the player (`Server::hold_snow_depth`, the
/// scenario's `PRIMITIVE_SNOW_LAYERS`), with a stool, a table, a chest, a
/// torch and a stalk of wheat standing in it -- and at each depth every open
/// cell of the field holds exactly that much, and the things stand where
/// they stood. What the frames show is the picture: no green under any of
/// them (`engine::mesh`'s `snowed_under`).
#[test]
fn a_meadow_held_at_every_depth_of_snow_holds_it_round_the_things_standing_in_it() {
    let mut s = Scenario::new();
    let (x0, z0) = FIELD;
    let yard = [
        ((x0 + 6, GROUND + 1, z0), t::BLOCK_STOOL),
        ((x0 + 7, GROUND + 1, z0 + 2), t::BLOCK_TABLE),
        ((x0 + 9, GROUND + 1, z0 - 1), t::BLOCK_CHEST),
        ((x0 + 8, GROUND + 1, z0 - 3), t::BLOCK_STANDING_TORCH_LIT),
        ((x0 + 10, GROUND + 1, z0 + 1), t::BLOCK_WHEAT),
    ];
    s.stand_at(feet_on(x0, z0));
    s.face(0.0);
    s.seconds(0.5);
    s.build(&yard);
    let open = [(x0 + 5, z0), (x0 + 12, z0 + 4), (x0 + 3, z0 - 5), (x0 + 8, z0 + 1)];
    for depth in [0u8, 2, 4, 8] {
        s.server().hold_snow_depth(Some(depth));
        let want = if depth == 0 { Some(t::BLOCK_AIR) } else { Some(snow_layer(depth)) };
        let laid = s.until(10.0, |s| open.iter().all(|&(x, z)| s.block((x, GROUND + 1, z)) == want));
        let got: Vec<_> = open.iter().map(|&(x, z)| s.block((x, GROUND + 1, z))).collect();
        assert!(laid, "the field never came to {depth} eighths: {got:?}");
        for &(cell, thing) in &yard {
            assert_eq!(s.block(cell), Some(thing), "{} eighths of snow took the {}", depth, t::block_name(thing));
        }
        s.seconds(0.5);
        photograph_from(
            &mut s,
            DVec3::new((x0 + 8) as f64, (GROUND + 1) as f64, z0 as f64 + 0.5),
            DVec3::new((x0 + 2) as f64, (GROUND + 4) as f64, z0 as f64 + 5.5),
            &format!("snow_yard_{depth}_eighths"),
        );
    }
    s.server().hold_snow_depth(None);
}

/// **Bushes and grass in a meadow under four eighths** -- "снег светлеет у
/// кустов и травы", "сбоку снег, а сверху нет": a bush two cells tall and a
/// one-cell bush beside it, tall grass round them and against a rise of turf,
/// snowed on and held at four eighths. The client, from the blocks it was
/// sent, finds snow under each bush shallower than the field (`drift::
/// UNDER_A_CROWN`) and a cap on each bush's top (`drift::cap_on`), and walks
/// across the grass on the snow's top. The frames are the picture: no bush
/// in a pit, no pale square under a tuft by the rise.
#[test]
fn bushes_and_grass_in_a_snowed_meadow_stand_in_its_snow_and_the_bushes_carry_caps() {
    use primitive_shared::drift::{cap_on, drift_in, ON_A_CROWN};
    let mut s = Scenario::new();
    let (x0, z0) = FIELD;
    let bush = ((x0 + 7, GROUND + 1, z0), t::BLOCK_BUSH_LEAVES);
    let crown = ((x0 + 7, GROUND + 2, z0), t::BLOCK_BUSH_LEAVES);
    let low_bush = ((x0 + 7, GROUND + 1, z0 + 1), t::BLOCK_BUSH_LEAVES);
    let mut meadow = vec![bush, crown, low_bush];
    for (dx, dz) in [(5, -1), (5, 1), (6, 2), (8, -2), (9, 0), (9, 2), (10, -1), (11, 1)] {
        meadow.push(((x0 + dx, GROUND + 1, z0 + dz), t::BLOCK_TALL_GRASS));
    }
    // A rise of turf two blocks high beside two of the tufts: the corners of
    // the snow at its foot are occluded, and the snow in the tufts' cells
    // has to be too.
    for dz in -1..=1 {
        meadow.push(((x0 + 12, GROUND + 1, z0 + dz), t::BLOCK_DIRT));
        meadow.push(((x0 + 12, GROUND + 2, z0 + dz), t::BLOCK_GRASS));
    }
    s.stand_at(feet_on(x0, z0));
    s.face(0.0);
    s.seconds(0.5);
    s.build(&meadow);
    s.server().hold_snow_depth(Some(4));
    let open = [(x0 + 6, z0), (x0 + 8, z0), (x0 + 3, z0 + 2)];
    assert!(
        s.until(10.0, |s| open.iter().all(|&(x, z)| s.block((x, GROUND + 1, z)) == Some(snow_layer(4)))),
        "the meadow never came to four eighths"
    );
    s.seconds(0.5);
    for &(cell, id) in &meadow {
        assert_eq!(s.block(cell), Some(id), "four eighths of snow took the {}", t::block_name(id));
    }
    let near = |s: &Scenario, (x, y, z): (i32, i32, i32)| {
        let around: Vec<_> = (-5..=5)
            .flat_map(|dx| (-2..=2).flat_map(move |dy| (-5..=5).map(move |dz| (dx, dy, dz))))
            .map(|(dx, dy, dz)| ((dx, dy, dz), s.block((x + dx, y + dy, z + dz)).unwrap_or(t::BLOCK_AIR)))
            .collect();
        move |dx: i32, dy: i32, dz: i32| {
            around.iter().find(|&&(at, _)| at == (dx, dy, dz)).map_or(t::BLOCK_AIR, |&(_, id)| id)
        }
    };
    for (foot, top) in [(bush.0, crown.0), (low_bush.0, low_bush.0)] {
        let under = drift_in(t::BLOCK_BUSH_LEAVES, near(&s, foot));
        assert!((1..4).contains(&under), "the snow under a bush at {foot:?} is {under} eighths, the field's four");
        assert_eq!(cap_on(t::BLOCK_BUSH_LEAVES, near(&s, top)), Some(ON_A_CROWN), "no cap on the bush at {top:?}");
    }
    photograph_from(
        &mut s,
        DVec3::new((x0 + 8) as f64, (GROUND + 1) as f64, z0 as f64 + 0.5),
        DVec3::new((x0 + 3) as f64, (GROUND + 4) as f64, z0 as f64 + 5.5),
        "snow_bushes_1_the_meadow_at_four_eighths",
    );
    photograph_from(
        &mut s,
        DVec3::new((x0 + 7) as f64 + 0.5, (GROUND + 2) as f64, z0 as f64 + 0.5),
        DVec3::new((x0 + 5) as f64, (GROUND + 4) as f64, z0 as f64 - 1.5),
        "snow_bushes_2_a_bush_near",
    );
    // Straight down onto the tuft at the rise's foot: its cell's snow beside
    // the layers' (`PRIMITIVE_OPT_DRIFT_LIT=0` is the before).
    photograph_from(
        &mut s,
        DVec3::new((x0 + 11) as f64 + 0.5, (GROUND + 1) as f64 + 0.5, z0 as f64 + 1.5),
        DVec3::new((x0 + 11) as f64 + 0.45, (GROUND + 4) as f64, z0 as f64 + 1.5),
        "snow_bushes_3_a_tuft_by_the_rise_from_above",
    );

    // Across the grass, past the bushes, on the snow's top.
    s.stand_at(feet_on(x0 + 4, z0 - 1));
    s.face(0.0);
    s.seconds(0.5);
    s.hold(Action::Forward);
    let mut lowest = f64::MAX;
    let crossed = s.until(6.0, |s| {
        let feet = s.feet();
        if (f64::from(x0 + 5)..f64::from(x0 + 11)).contains(&feet.x) {
            lowest = lowest.min(feet.y);
        }
        feet.x > f64::from(x0 + 11)
    });
    s.release(Action::Forward);
    assert!(crossed, "the walker never crossed the meadow: feet at {:?}", s.feet());
    let snow_top = f64::from(GROUND + 1) + 0.5;
    assert!(lowest > snow_top - 0.05, "the walker went down to {lowest:.3} in a meadow whose snow is at {snow_top}");
    no_corrections(&s);
    s.server().hold_snow_depth(None);
}

/// **A yard and a hillside under deep snow, walked over** (`drift`): four
/// eighths held over a row of things -- a stool, a table, a stalk of wheat,
/// a second stool -- and the walker crosses them holding forward and never
/// drops into a pit round one; then up a hillside of lips under eight
/// eighths, a quarter a column, which under snow that lay only on the whole
/// tops was a staircase of steps a block and a quarter high. Last, the
/// second stool is broken out of the snow and leaves the snow level where
/// it stood (`drift::left_behind`). The server agrees with every stride.
#[test]
fn a_yard_and_a_hillside_buried_in_snow_are_walked_over_without_a_pit_or_a_step() {
    let mut s = Scenario::new();
    let (x0, z0) = FIELD;
    s.server().console_command("/weather rain");
    let things = [
        ((x0 + 6, GROUND + 1, z0), t::BLOCK_STOOL),
        ((x0 + 8, GROUND + 1, z0), t::BLOCK_TABLE),
        ((x0 + 10, GROUND + 1, z0), t::BLOCK_WHEAT),
        ((x0 + 12, GROUND + 1, z0), t::BLOCK_STOOL),
    ];
    // The hillside past the yard: a quarter of a block a column along x,
    // whole turf under a lip of turf, as the generator lays a slope.
    let mut hill = Vec::new();
    for dx in 0..12 {
        let quarters = dx + 1;
        let whole = quarters / 4;
        for dz in -2..=2 {
            for dy in 1..=whole {
                hill.push(((x0 + 18 + dx, GROUND + dy, z0 + dz), t::BLOCK_GRASS));
            }
            if quarters % 4 != 0 {
                let lip = primitive_shared::dig::lowered(t::BLOCK_GRASS, (quarters % 4) as u8);
                hill.push(((x0 + 18 + dx, GROUND + whole + 1, z0 + dz), lip));
            }
        }
    }
    s.stand_at(feet_on(x0, z0));
    s.face(0.0);
    s.seconds(0.5);
    s.build(&things);
    lay(&mut s, &hill);
    s.server().hold_snow_depth(Some(4));
    let open = [(x0 + 7, z0), (x0 + 9, z0), (x0 + 3, z0 + 2)];
    assert!(
        s.until(10.0, |s| open.iter().all(|&(x, z)| s.block((x, GROUND + 1, z)) == Some(snow_layer(4)))),
        "the yard never came to four eighths"
    );
    s.seconds(0.5);
    photograph_from(
        &mut s,
        DVec3::new((x0 + 9) as f64, (GROUND + 1) as f64, z0 as f64 + 0.5),
        DVec3::new((x0 + 4) as f64, (GROUND + 3) as f64, z0 as f64 + 4.5),
        "snow_buried_1_the_yard_at_four_eighths",
    );

    // Across the yard: never lower than the snow's top.
    s.hold(Action::Forward);
    let mut lowest = f64::MAX;
    let crossed = s.until(8.0, |s| {
        let feet = s.feet();
        if (f64::from(x0 + 5)..f64::from(x0 + 14)).contains(&feet.x) {
            lowest = lowest.min(feet.y);
        }
        feet.x > f64::from(x0 + 15)
    });
    s.release(Action::Forward);
    assert!(crossed, "the walker never crossed the yard: feet at {:?}", s.feet());
    let snow_top = f64::from(GROUND + 1) + 0.5;
    assert!(lowest > snow_top - 0.05, "the walker went down to {lowest:.3} in a yard whose snow is at {snow_top}: a pit");

    no_corrections(&s);

    // The second stool, broken out of four eighths of snow.
    let stool = things[3].0;
    s.stand_at(feet_on(x0 + 14, z0 + 2));
    s.seconds(0.5);
    s.give(t::BLOCK_STONE_AXE, 1);
    s.select(t::BLOCK_STONE_AXE);
    let field_now = s.block((x0 + 13, GROUND + 1, z0));
    // At the seat, under the cell's top: the snow is half the cell, the
    // stool a little less.
    s.look_at(DVec3::new(f64::from(stool.0) + 0.5, f64::from(stool.1) + 0.4, f64::from(stool.2) + 0.5));
    s.input.breaking = true;
    let out = s.until(15.0, |s| s.block(stool).is_some_and(|b| t::block_kind(b) != t::BLOCK_STOOL));
    s.input.breaking = false;
    assert!(out, "the stool never came out of the snow: {:?}, aimed {:?}", s.block(stool), s.aimed());
    s.seconds(0.5);
    assert_eq!(s.block(stool), field_now, "a stool broken out of the snow did not leave the field's snow");
    s.stand_at(feet_on(x0 + 15, z0));
    s.face(0.0);
    s.seconds(0.5);

    // Up the hillside under a block of snow, holding forward, no jump. The
    // snow rises round the standing walker first, which lifts them out of
    // it -- that is not a stride, and it is not what this asks about.
    s.server().hold_snow_depth(Some(8));
    let hill_top = (x0 + 29, z0);
    assert!(
        s.until(10.0, |s| s.block((hill_top.0, GROUND + 4, hill_top.1)) == Some(snow_layer(8))),
        "the hillside never came to eight eighths: {:?}",
        s.block((hill_top.0, GROUND + 4, hill_top.1))
    );
    s.seconds(1.0);
    s.corrections.clear();
    photograph_from(
        &mut s,
        DVec3::new((x0 + 24) as f64, (GROUND + 3) as f64, z0 as f64 + 0.5),
        DVec3::new((x0 + 15) as f64, (GROUND + 6) as f64, z0 as f64 + 6.5),
        "snow_buried_2_the_hillside_at_eight_eighths",
    );
    s.hold(Action::Forward);
    let climbed = s.until(10.0, |s| s.feet().x > f64::from(x0 + 29));
    let feet = s.feet();
    s.release(Action::Forward);
    assert!(climbed, "the walker stuck on the snowed hillside at {feet:?}");
    // The top of the hill is whole turf three blocks up under a block of snow.
    let top = f64::from(GROUND + 5);
    assert!((feet.y - top).abs() < 0.3, "the walker is at {:.3} on a hill of snow topped at {top}", feet.y);
    no_corrections(&s);
    s.server().hold_snow_depth(None);
}
