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

/// A fir as the generator lays one, `height` tall over `at`: a cone of
/// needles round its trunk from a quarter of the way up, its corners open.
fn fir_at(at: (i32, i32, i32), height: i32) -> Vec<Laid> {
    let (x, ground, z) = at;
    let top = ground + height;
    let mut cells = Vec::new();
    for y in (ground + 1 + height / 4)..=top {
        let radius = (1 + (top - y) / 2).min(2);
        for dz in -radius..=radius {
            for dx in -radius..=radius {
                if (dx.abs() == radius && dz.abs() == radius && radius > 1) || (dx, dz) == (0, 0) {
                    continue;
                }
                cells.push(((x + dx, y, z + dz), t::BLOCK_FIR_NEEDLES));
            }
        }
    }
    cells.push(((x, top + 1, z), t::BLOCK_FIR_NEEDLES));
    for y in ground + 1..=top {
        cells.push(((x, y, z), t::BLOCK_FIR_LOG));
    }
    cells
}

/// The columns round `(x, z)` with a crown over the ground and air at the
/// ground's own cell: where the snow under a tree lies.
fn under_crown(s: &Scenario, (x, z): (i32, i32)) -> Vec<(i32, i32)> {
    let mut under = Vec::new();
    for cx in x - 4..=x + 4 {
        for cz in z - 4..=z + 4 {
            let foot = s.block((cx, GROUND + 1, cz)).unwrap_or(t::BLOCK_AIR);
            if t::is_leafy(foot) || t::is_branch(foot) || primitive_shared::wood::is_log(foot) {
                continue;
            }
            if (GROUND + 2..GROUND + 14).any(|y| s.block((cx, y, cz)).is_some_and(t::is_leafy)) {
                under.push((cx, cz));
            }
        }
    }
    under
}

/// The snow at the ground's cell as a rank: nought bare, one the cover, then
/// one more an eighth.
fn snow_rank(s: &Scenario, (x, z): (i32, i32)) -> u8 {
    match s.block((x, GROUND + 1, z)).and_then(primitive_shared::dig::fallen_snow) {
        None => 0,
        Some(eighths) => eighths + 1,
    }
}

/// **A small oak and a fir in a meadow held at four eighths of snow**, in
/// midwinter: the ground under the oak's bare crown nearly as white and as
/// deep as the field, under the fir thinly, and no column under either more
/// than `drift::SLUMP` eighths below the snow beside it -- "ямы под низкими
/// кронами", which the snowfall's walk stopping at the first leaf dug under
/// every small tree. The first frame of each tree is that "before" (the
/// snow taken off the ground under the crowns, which is all the old walk
/// ever left there), the second the snow as it lies now.
#[test]
fn a_small_oak_and_a_fir_in_a_snowed_meadow_stand_in_its_snow_without_a_pit_under_either() {
    let mut s = Scenario::new();
    let (x0, z0) = FIELD;
    let midwinter = (primitive_shared::season::MIDWINTER_DAY_OF_YEAR - primitive_shared::season::WORLD_OPENS_ON_DAY).floor();
    s.server().set_world_days(midwinter + 0.45);
    // A frost over the whole field, so nothing thaws while the hold is off
    // for the "before".
    s.server().hold_climate(Some((0.1, 0.5)));
    s.server().console_command("/weather clear");
    let oak_at = (x0 + 8, z0 - 4);
    let fir_at_ = (x0 + 8, z0 + 5);
    let oak: Vec<Laid> = primitive_shared::worldgen::tree_stage_cells(2, 11, t::BLOCK_LEAVES, |_, _| 0)
        .expect("a young oak")
        .into_iter()
        .map(|((dx, dy, dz), b)| ((oak_at.0 + dx, GROUND + dy, oak_at.1 + dz), b))
        .collect();
    let fir = fir_at((fir_at_.0, GROUND, fir_at_.1), 8);
    s.stand_at(feet_on(x0, z0));
    s.face(0.0);
    s.seconds(0.5);
    // Leaves first and wood over them, as `branches::in_bark` writes a tree.
    let is_wood = |b: t::BlockId| t::is_branch(b) || primitive_shared::wood::is_log(b);
    let wood: Vec<Laid> = oak.iter().chain(&fir).copied().filter(|&(_, b)| is_wood(b)).collect();
    let mut trees: Vec<Laid> = oak
        .iter()
        .chain(&fir)
        .copied()
        .filter(|&(c, b)| !is_wood(b) && !wood.iter().any(|&(w, _)| w == c))
        .collect();
    trees.sort_by_key(|&(c, _)| c);
    trees.dedup_by_key(|&mut (c, _)| c);
    trees.extend(wood);
    lay(&mut s, &trees);
    s.seconds(0.5);
    let under_oak = under_crown(&s, oak_at);
    let under_fir = under_crown(&s, fir_at_);
    assert!(under_oak.len() >= 4 && under_fir.len() >= 4, "the crowns cover {} and {} columns", under_oak.len(), under_fir.len());

    s.server().hold_snow_depth(Some(4));
    let open = [(x0 + 3, z0), (x0 + 14, z0), (x0 + 3, z0 + 9)];
    assert!(
        s.until(10.0, |s| open.iter().all(|&(x, z)| s.block((x, GROUND + 1, z)) == Some(snow_layer(4)))),
        "the meadow never came to four eighths"
    );
    s.seconds(3.0);
    let ranks = |s: &Scenario, under: &[(i32, i32)]| under.iter().map(|&c| snow_rank(s, c)).collect::<Vec<_>>();
    let (oak_ranks, fir_ranks) = (ranks(&s, &under_oak), ranks(&s, &under_fir));
    println!("[crowns] under the oak {oak_ranks:?}; under the fir {fir_ranks:?} (the field's is 5)");
    let mean = |r: &[u8]| r.iter().map(|&x| f32::from(x)).sum::<f32>() / r.len() as f32;
    assert!(mean(&oak_ranks) >= 3.5, "the ground under a bare oak holds {:.2} of the field's 5: a pit", mean(&oak_ranks));
    assert!(mean(&fir_ranks) <= mean(&oak_ranks), "a fir let more snow through than a bare oak");
    assert!(fir_ranks.iter().all(|&r| r >= 1), "bare turf under the fir: {fir_ranks:?}");
    for &(x, z) in under_oak.iter().chain(&under_fir) {
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let beside = (x + dx, z + dz);
            let solid = s.block((beside.0, GROUND + 1, beside.1)).is_some_and(|b| t::is_leafy(b) || is_wood(b));
            assert!(
                solid || snow_rank(&s, beside) <= snow_rank(&s, (x, z)) + primitive_shared::drift::SLUMP,
                "a wall of snow at {beside:?} over {:?}: {} against {}",
                (x, z),
                snow_rank(&s, beside),
                snow_rank(&s, (x, z))
            );
        }
    }
    let look = |s: &mut Scenario, (x, z): (i32, i32), name: &str| {
        photograph_from(
            s,
            DVec3::new(f64::from(x) + 0.5, f64::from(GROUND + 2), f64::from(z) + 0.5),
            DVec3::new(f64::from(x) - 6.5, f64::from(GROUND + 5), f64::from(z) + 3.5),
            name,
        );
    };
    look(&mut s, oak_at, "snow_crowns_oak_2_after");
    look(&mut s, fir_at_, "snow_crowns_fir_2_after");

    // The "before": the ground under the crowns as the old walk left it.
    s.server().hold_snow_depth(None);
    s.seconds(0.5);
    let bare: Vec<Laid> = under_oak.iter().chain(&under_fir).map(|&(x, z)| ((x, GROUND + 1, z), t::BLOCK_AIR)).collect();
    s.build(&bare);
    s.seconds(0.5);
    look(&mut s, oak_at, "snow_crowns_oak_1_before");
    look(&mut s, fir_at_, "snow_crowns_fir_1_before");
    s.server().hold_climate(None);
}

/// **Three minutes in a snowfall at eight below, and wet snow by a fire**
/// -- "снегопад мочит как дождь": a hungry player in the owner's world went
/// down from the cold a minute or so into a snowfall, soaked through as rain
/// soaks. Standing out in dry snow at a hard frost for three minutes leaves
/// the player dry and on their feet; by a fire, where the air is over
/// freezing and the flakes melt as they land, the snow wets them -- slower
/// than rain does.
#[test]
fn three_minutes_in_dry_snow_at_eight_below_leave_a_player_dry_and_wet_snow_by_a_fire_soaks_them_slower_than_rain() {
    let mut s = Scenario::new();
    let (x0, z0) = FIELD;
    let name = s.name.clone();
    let midwinter = (primitive_shared::season::MIDWINTER_DAY_OF_YEAR - primitive_shared::season::WORLD_OPENS_ON_DAY).floor();
    s.server().set_world_days(midwinter + 0.45);
    let season = primitive_shared::season::ambient_offset_c(midwinter + 0.5);
    let field_for = |air_c: f32| (air_c - season + 12.0) / primitive_shared::season::CLIMATE_SPAN_C;
    s.server().hold_climate(Some((field_for(-8.0), 0.5)));
    s.server().console_command("/weather rain");
    s.stand_at(feet_on(x0, z0));
    s.seconds(1.0);
    let air = s.server().player_ambient().expect("a player");
    assert!((-12.0..-4.0).contains(&air), "the frost stood in is {air:.1} degrees");
    s.seconds(180.0);
    let wetness = s.server().wetness_of(&name).expect("a player");
    let air = s.server().player_ambient().expect("a player");
    println!("[dry snow] three minutes at {air:.1} degrees: wetness {wetness:.3}");
    assert!(wetness < 0.25, "three minutes of dry snow at {air:.1} degrees left the player {wetness:.2} wet");
    assert!(s.downed().is_none(), "three minutes in dry snow put the player down");

    // By a fire, in a milder frost: out from it to where the air is a degree
    // or two over freezing.
    s.server().hold_climate(Some((field_for(-3.0), 0.5)));
    let fire = (x0 + 10, GROUND + 1, z0);
    s.server().place_block(fire.0, fire.1, fire.2, t::BLOCK_CAMPFIRE_LIT);
    s.seconds(0.5);
    let mut by_the_fire = None;
    let mut felt = Vec::new();
    // In from the edge of the fire's reach, a fifth of a block a step.
    for step in 0..20 {
        let at = (f64::from(fire.0) + 0.5, f64::from(GROUND + 1), f64::from(fire.2) + 5.3 - f64::from(step) * 0.2);
        s.stand_at(at);
        s.seconds(1.2);
        let air = s.server().player_ambient().expect("a player");
        felt.push(air);
        if (0.5..3.5).contains(&air) {
            by_the_fire = Some(air);
            break;
        }
    }
    let air = by_the_fire.unwrap_or_else(|| panic!("nowhere by the fire was the air just over freezing: {felt:?}"));
    let from = s.server().wetness_of(&name).expect("a player");
    let started = s.server().ticks();
    assert!(s.until(120.0, |s| s.server().wetness_of(&name).unwrap_or(0.0) >= 0.8), "wet snow by a fire at {air:.1} degrees never soaked the player");
    let snow_ticks = s.server().ticks() - started;

    // Dried by the same fire under a clear sky, then rain over a mild field.
    s.server().console_command("/weather clear");
    assert!(s.until(120.0, |s| s.server().wetness_of(&name).unwrap_or(1.0) <= from), "the fire never dried the player");
    s.server().hold_climate(Some((0.6, 0.5)));
    s.stand_at(feet_on(x0, z0));
    s.server().console_command("/weather rain");
    let started = s.server().ticks();
    assert!(s.until(60.0, |s| s.server().wetness_of(&name).unwrap_or(0.0) >= 0.8), "rain never soaked the player");
    let rain_ticks = s.server().ticks() - started;
    println!("[wet snow] at {air:.1} degrees by a fire: soaked in {snow_ticks} ticks from {from:.2}; rain from the same: {rain_ticks}");
    assert!(snow_ticks > rain_ticks, "wet snow soaked the player in {snow_ticks} ticks, rain in {rain_ticks}");
    s.server().hold_climate(None);
}


/// **A meadow under snow is walked without the server objecting**: «при
/// попытке зайти на слой снега всё дёргается и меня кикает». The snow in a
/// tuft's cell is not in the cell's id -- it is read off the snow round it
/// (`drift::drift_in`) -- and a body walks on it on both sides of the wire
/// (`geometry::for_each_block_box`). The flight check asked the cell's id
/// alone (`anticheat::ground_under`), saw a tuft of grass, and called every
/// step up onto such snow "ground contact while ascending over air": a
/// rubber band a step, eleven in half a minute on the owner's hill meadow,
/// where seven cells in ten hold a plant. Here: off bare ground, over tufts
/// at the snow's edge that stand in half the field's depth, and on across a
/// field with tufts in it.
#[test]
fn a_meadow_of_tufts_under_snow_is_walked_without_the_server_objecting() {
    let mut s = Scenario::new();
    let (x0, z0) = FIELD;
    s.server().console_command("/weather rain");
    s.stand_at(feet_on(x0, z0));
    s.face(0.0);
    s.seconds(0.5);
    let mut cells = Vec::new();
    for dx in 3..=14 {
        for dz in -3..=3 {
            // Tufts along the snow's edge and scattered through the field.
            let tuft = dx == 3 || dx == 4 || (dx + dz + 9) % 3 == 0;
            let depth = if dx < 8 { 3 } else { 4 };
            cells.push(((x0 + dx, GROUND + 1, z0 + dz), if tuft { t::BLOCK_TALL_GRASS } else { snow_layer(depth) }));
        }
    }
    lay(&mut s, &cells);
    s.hold(Action::Forward);
    let crossed = s.until(8.0, |s| s.feet().x > f64::from(x0 + 12));
    s.release(Action::Forward);
    let rose = s.feet().y - f64::from(GROUND + 1);
    println!("[meadow] crossed {crossed}, feet {rose:.3} over the turf, corrections {}", s.corrections.len());
    assert!(crossed, "the walker never crossed the snowed meadow: feet at {:?}, corrections {:#?}", s.feet(), s.corrections);
    assert!(rose > 0.2, "the walker is not standing on the snow: {rose:.3} over the turf");
    no_corrections(&s);
}