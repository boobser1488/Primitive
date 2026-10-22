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
fn lay(s: &mut Scenario, cells: &[((i32, i32, i32), t::BlockId)]) {
    let mut rows: std::collections::BTreeMap<i32, Vec<((i32, i32, i32), t::BlockId)>> = Default::default();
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
