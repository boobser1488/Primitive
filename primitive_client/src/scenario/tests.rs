//! The scenarios themselves. Each is one thing a player does, named as
//! the sentence that should be true about it, and each asserts on what a
//! player would have seen or felt -- where they stood, what the server
//! said back, what was drawn -- rather than on the state of one part.
//!
//! Every one of them also asserts, at the end, that **the server never
//! corrected the player**: the validator is on (`scenario_settings`), and a
//! correction nobody asked for is a rubber-band in multiplayer whatever
//! else the scenario was about.

use super::*;
use primitive_shared::types as t;
use primitive_shared::types::Facing;
use primitive_shared::notice::Notice;

fn no_corrections(s: &Scenario) {
    assert!(s.corrections.is_empty(), "the server corrected the player: {:#?}", s.corrections);
}

/// Every solid-pass triangle with all three corners inside the cells from
/// `low` to `high`, as its three corners in world blocks, turned so the
/// smallest corner is first (the same triangle drawn twice compares equal;
/// its back face, wound the other way, does not).
fn triangles_in(s: &Scenario, low: (i32, i32, i32), high: (i32, i32, i32)) -> Vec<[[i32; 3]; 3]> {
    let pos = ChunkPos::from_world(low.0, low.2);
    let mesh = s.mesh(pos);
    let origin = [pos.x as f32 * 16.0, 0.0, pos.z as f32 * 16.0];
    let inside = |p: [f32; 3]| {
        (p[0] >= low.0 as f32 - 0.01 && p[0] <= high.0 as f32 + 1.0 + 0.01)
            && (p[1] >= low.1 as f32 - 0.01 && p[1] <= high.1 as f32 + 1.0 + 0.01)
            && (p[2] >= low.2 as f32 - 0.01 && p[2] <= high.2 as f32 + 1.0 + 0.01)
    };
    // In 1/1024ths, so two copies of one corner compare equal exactly.
    let key = |p: [f32; 3]| [(p[0] * 1024.0).round() as i32, (p[1] * 1024.0).round() as i32, (p[2] * 1024.0).round() as i32];
    let solid = &mesh.indices[..mesh.solid_index_count as usize];
    let mut out = Vec::new();
    for tri in solid.chunks(3) {
        let corners: Vec<[f32; 3]> = tri
            .iter()
            .map(|&i| {
                let v = mesh.vertices[i as usize].position;
                [v[0] + origin[0], v[1] + origin[1], v[2] + origin[2]]
            })
            .collect();
        if corners.iter().all(|&c| inside(c)) {
            let mut k = [key(corners[0]), key(corners[1]), key(corners[2])];
            let first = (0..3).min_by_key(|&i| k[i]).unwrap_or(0);
            k.rotate_left(first);
            out.push(k);
        }
    }
    out
}

fn duplicated(triangles: &[[[i32; 3]; 3]]) -> usize {
    let mut seen = std::collections::HashSet::new();
    triangles.iter().filter(|tri| !seen.insert(**tri)).count()
}

// ---------------------------------------------------------------- moving

#[test]
fn jumping_again_and_again_across_a_field_is_never_corrected() {
    let mut s = Scenario::new();
    s.stand_at(feet_on(FIELD.0, FIELD.1));
    s.face(0.0);
    s.hold(Action::Forward);
    for _ in 0..12 {
        s.hold(Action::Jump);
        s.frames(2);
        s.release(Action::Jump);
        let landed = s.until(2.0, |s| s.player.grounded);
        assert!(landed, "a jump never came down");
    }
    s.release_all();
    s.seconds(1.0);
    assert!(s.feet().x > FIELD.0 as f64 + 8.0, "the jumps went nowhere: {:?}", s.feet());
    no_corrections(&s);
}

#[test]
fn a_staircase_is_walked_up_half_a_block_at_a_time() {
    // The step's low side toward the climber, who comes from -x: a step
    // faced west has its upper box at the +x half (`geometry::step_boxes`).
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let g = GROUND;
    let step = t::faced(t::BLOCK_PLANK_STAIRS, Facing::West);
    let mut cells = Vec::new();
    for k in 0..4 {
        let x = x0 + 2 + k;
        for y in g + 1..g + 1 + k {
            cells.push(((x, y, z), t::BLOCK_PLANKS));
        }
        cells.push(((x, g + 1 + k, z), step));
    }
    for y in g + 1..g + 5 {
        cells.push(((x0 + 6, y, z), t::BLOCK_PLANKS));
        cells.push(((x0 + 7, y, z), t::BLOCK_PLANKS));
    }
    s.stand_at(feet_on(x0, z));
    s.build(&cells);
    s.face(0.0);
    s.shot("staircase_before");
    s.hold(Action::Forward);
    let mut rises = Vec::new();
    let mut last = s.feet().y;
    for _ in 0..(6.0 / FRAME) as usize {
        s.frame();
        let y = s.feet().y;
        if y > last + 1e-4 {
            rises.push(y - last);
        }
        last = y;
        if s.feet().x > (x0 + 7) as f64 {
            break;
        }
    }
    s.release_all();
    s.seconds(0.5);
    let top = (g + 5) as f64;
    assert!(
        (s.feet().y - top).abs() < 0.05 && s.feet().x > (x0 + 6) as f64,
        "the climb did not reach the landing: at {:?}",
        s.feet()
    );
    let biggest = rises.iter().copied().fold(0.0, f64::max);
    assert!(
        biggest <= f64::from(primitive_shared::geometry::PLAYER_STEP_HEIGHT) + 0.02,
        "one frame lifted the player {biggest:.3} of a block: {rises:?}"
    );
    no_corrections(&s);
}

/// The surface a walker stands on at the top of a generated column: the
/// top block's y and the height of its floor, if it is bare meadow turf
/// (whole or a lip) with room for a body over it.
fn meadow_top(s: &Scenario, x: i32, z: i32) -> Option<(i32, f64, BlockId)> {
    let y = (0..t::CHUNK_SIZE_Y as i32).rev().find(|&y| {
        s.block((x, y, z)).is_some_and(|b| t::is_collidable(b) || t::is_liquid(b))
    })?;
    let block = s.block((x, y, z))?;
    // **Clear as a body meets it, not as the cell's row says.** A sapling's
    // twig is air to `is_collidable` and walked into at its wood
    // (`geometry::for_each_block_box`), so a line through one read as open
    // meadow and the walk stopped against a stem a few sixteenths thick.
    let body_meets = |cell: (i32, i32, i32), b: BlockId| {
        let mut solid = false;
        primitive_shared::geometry::for_each_block_box(b, cell.0, cell.1, cell.2, |bx, by, bz| s.block((bx, by, bz)).unwrap_or(t::BLOCK_AIR), |_, _| solid = true);
        solid
    };
    let clear = (1..=2).all(|dy| {
        s.block((x, y + dy, z)).is_some_and(|b| !t::is_collidable(b) && !t::is_liquid(b) && !body_meets((x, y + dy, z), b))
    });
    (t::block_kind(block) == t::BLOCK_GRASS && clear).then(|| (y, y as f64 + f64::from(t::collision_height(block)), block))
}

/// A new world of the scale that lays lips (`worldgen::lips`).
fn landforms_world() -> Scenario {
    Scenario::with(primitive_server::settings::ServerSettings {
        world_preset: primitive_shared::worldgen::Preset::Normal,
        world_scale: primitive_shared::worldgen::Scale::Landforms,
        ..scenario_settings()
    })
}

/// How many columns a rise is walked over.
const RISE_RUN: i32 = 10;

/// Waits until every chunk this client streams round the spawn is in.
///
/// **The searches below read eighty blocks of ground, and the world is
/// ready when nine chunks are** (`is_area_ready`). A column in a chunk not
/// yet streamed reads as nothing and is passed over, so on a loaded machine
/// the search walked past the line it always took and met another --
/// one, as it happened, a set-down short enough to race the transform in
/// the socket (`anticheat::TELEPORT_FENCE`). The line walked is now the
/// same line on every machine.
fn the_ground_round_the_spawn_arrived(s: &mut Scenario) {
    let centre = ChunkPos::from_world(s.feet().x, s.feet().z);
    let reach = s.chunks.render_distance();
    let all_in = |s: &Scenario| {
        (-reach..=reach).all(|dx| (-reach..=reach).all(|dz| !s.chunks.inside(dx, dz) || s.chunks.is_loaded(ChunkPos::new(centre.x + dx, centre.z + dz))))
    };
    assert!(s.until(20.0, all_in), "the ground round the spawn never all arrived");
}

/// A straight line of meadow along +x round the spawn, [`RISE_RUN`] columns
/// long, climbing two whole blocks or more with no step taller than a body
/// takes and at least two lips on it: its first column, its z, and the
/// surface of each column.
fn gentle_rise(s: &mut Scenario) -> (i32, i32, Vec<(i32, f64, BlockId)>) {
    the_ground_round_the_spawn_arrived(s);
    let spawn = cell_of(s.feet());
    let step = f64::from(primitive_shared::geometry::PLAYER_STEP_HEIGHT);
    for z in spawn.2 - 40..spawn.2 + 40 {
        for x0 in spawn.0 - 40..spawn.0 + 40 - RISE_RUN {
            let Some(line) = (0..RISE_RUN).map(|k| meadow_top(s, x0 + k, z)).collect::<Option<Vec<_>>>() else {
                continue;
            };
            // Up and never down: a rise. Since the ramps took other shapes
            // (`lips::profile`) a line can climb two blocks and dip at its end
            // over a crest, and the walk's last reading was then taken with
            // the body still coming down onto that last column.
            let walkable = line.windows(2).all(|w| w[1].1 >= w[0].1 && w[1].1 - w[0].1 <= step);
            let lips = line.iter().filter(|c| primitive_shared::dig::is_turf_lip(c.2)).count();
            if walkable && line[RISE_RUN as usize - 1].0 - line[0].0 >= 2 && lips >= 2 {
                return (x0, z, line);
            }
        }
    }
    panic!("no gentle rise of two blocks round the spawn of a landforms world");
}

/// How many columns the walk across the country runs over.
const CROSS_RUN: i32 = 24;

/// A straight line of open meadow along +x round the spawn, [`CROSS_RUN`]
/// columns long, with room for a body over every column of it and at least
/// `shape` whole blocks between its lowest and its highest: its first
/// column, its z, and the surface of each column.
///
/// The `shape` is what makes this a line of *country* rather than a line of
/// floor. Before the landforms' ground had a grain in it
/// (`worldgen::landforms::GRAIN_HEIGHT`) a meadow line this long was
/// commonly flat from end to end -- a band of one height ran twenty-two
/// blocks on a steppe -- so a run with three blocks of shape in it is also
/// the thing the grain was added to produce.
///
/// **And every rise of it one the lips claim to ramp**: no step between two
/// columns taller than a body climbs. It had no such condition and passed
/// because the first line the search met happened to have none -- the
/// line after it, z = -7 on seed 1337, has a one-block rise onto a terrace
/// one column wide, which `worldgen::lips` leaves a stair on purpose ("a
/// terrace one wide is a slope of one"), and it was the same ground before
/// the tors existed (heights read with `PLACES_OFF` and without: the same
/// along the whole line). A tor thirty blocks from the spawn raised ground
/// in the square the search walks, which changed the line it met first; the
/// walk then hit the stair that line always had. What this claims is that the grain's rampable country is
/// walked with no wall and no correction; which lines are rampable is what
/// `a_gentle_generated_slope_has_no_whole_block_step_a_player_must_jump`
/// counts.
fn open_run(s: &mut Scenario, shape: i32) -> (i32, i32, Vec<(i32, f64, BlockId)>) {
    the_ground_round_the_spawn_arrived(s);
    let spawn = cell_of(s.feet());
    let step = f64::from(primitive_shared::geometry::PLAYER_STEP_HEIGHT);
    for z in spawn.2 - 40..spawn.2 + 40 {
        for x0 in spawn.0 - 40..spawn.0 + 40 - CROSS_RUN {
            let Some(line) = (0..CROSS_RUN).map(|k| meadow_top(s, x0 + k, z)).collect::<Option<Vec<_>>>() else {
                continue;
            };
            if !line.windows(2).all(|w| (w[1].1 - w[0].1).abs() <= step) {
                continue;
            }
            let low = line.iter().map(|c| c.0).min().expect("a line of columns");
            let high = line.iter().map(|c| c.0).max().expect("a line of columns");
            if high - low >= shape {
                return (x0, z, line);
            }
        }
    }
    panic!("no open run of {CROSS_RUN} columns with {shape} blocks of shape round the spawn of a landforms world");
}

/// Forward held up the rise from its foot, the jump never pressed: says the
/// player reached the top, and that no one frame lifted them more than a
/// step.
fn walk_up_the_rise(s: &mut Scenario, x0: i32, line: &[(i32, f64, BlockId)]) {
    let step = f64::from(primitive_shared::geometry::PLAYER_STEP_HEIGHT);
    let last_column = x0 + RISE_RUN - 1;
    s.hold(Action::Forward);
    let mut rises = Vec::new();
    let mut last = s.feet().y;
    for _ in 0..(8.0 / FRAME) as usize {
        s.frame();
        let y = s.feet().y;
        if y > last + 1e-4 {
            rises.push(y - last);
        }
        last = y;
        if s.feet().x > last_column as f64 + 0.5 {
            break;
        }
    }
    // **Where the walk ended, read where it ended.** Read after the half
    // second below, the body had coasted on from the middle of the last
    // column to its far edge, and a body at the edge stands on the column
    // beyond -- which is whatever the hill does next, half a block up in
    // one full run: the check was of the coast, not the climb.
    let (at, top) = (s.feet(), line[RISE_RUN as usize - 1].1);
    s.release_all();
    s.seconds(0.5);
    assert!(
        at.x > last_column as f64 && (at.y - top).abs() < 0.05,
        "the walk up the hill stopped at {at:?}, the top is {top} at x {last_column}; the line {:?}, over it {:?}",
        line.iter().map(|c| c.1).collect::<Vec<_>>(),
        line.iter()
            .enumerate()
            .map(|(k, c)| s.block((x0 + k as i32, c.0 + 1, cell_of(at).2)).map(t::block_name))
            .collect::<Vec<_>>(),
    );
    let biggest = rises.iter().copied().fold(0.0, f64::max);
    assert!(biggest <= step + 0.02, "one frame lifted the player {biggest:.3} of a block: {rises:?}");
}

#[test]
fn a_generated_hill_is_walked_up_without_a_jump() {
    // **The lips on a landforms slope** (`worldgen::lips`): a new world's
    // meadow, a straight line up a rise of at least two whole blocks, found
    // in the ground round the spawn, and walked with forward held and the
    // jump never pressed. Before the lips every block of that rise was a
    // step a body does not take without jumping.
    let mut s = landforms_world();
    let (x0, z, line) = gentle_rise(&mut s);
    let start = (x0 as f64 + 0.5, line[0].1, z as f64 + 0.5);
    s.stand_at(start);
    s.face(0.0);
    s.camera.pitch = -0.25;
    s.shot("smooth_after");
    walk_up_the_rise(&mut s, x0, &line);
    no_corrections(&s);

    // The same hillside with every lip in sight made whole again: the stair
    // the generator drew before, from the same place, for the eye.
    if std::env::var("PRIMITIVE_SCENARIO_SHOTS").is_ok() {
        let mut whole = Vec::new();
        for dz in -8..=8 {
            for dx in -2..RISE_RUN + 12 {
                if let Some((y, _, block)) = meadow_top(&s, x0 + dx, z + dz) {
                    if primitive_shared::dig::is_dug(block) {
                        whole.push(((x0 + dx, y, z + dz), primitive_shared::dig::whole(block)));
                    }
                }
            }
        }
        s.build(&whole);
        s.stand_at((start.0, line[0].0 as f64 + 1.0, start.2));
        s.face(0.0);
        s.camera.pitch = -0.25;
        s.shot("smooth_before");
    }
}

/// What the landforms' open country looks like from standing height, from a
/// place the environment pins so two builds can be put side by side.
///
/// ```text
/// PRIMITIVE_TEST_SPAWN=-13300,-14000 PRIMITIVE_SCENARIO_SHOTS=<dir> \
///   cargo test -p primitive_client --lib -- --ignored a_picture_of_the_open_country
/// ```
///
/// With `PRIMITIVE_GRAIN=0` in front of it the same command draws the ground
/// as it was before the country had a grain
/// (`worldgen::landforms::grain_height`), from the same spot and the same
/// bearings: the before of the before-and-after in `CHANGELOG.md`. The spawn
/// above is the steppe patch where a band of one height ran thirty-nine
/// blocks, found by `worldgen::landforms_tests::probe_banding`.
#[test]
#[ignore = "a picture, not an assertion"]
fn a_picture_of_the_open_country() {
    let mut s = landforms_world();
    // Where the world put the player, which is ground of the world's own
    // making -- `feet_on` is the test world's flat field and would leave the
    // camera inside a hill here.
    let home = (s.feet().x, s.feet().y, s.feet().z);
    // Four ways from one place: a slope reads as terraces from across it and
    // as a ramp from up it, and one picture of one bearing proves neither.
    // From standing height, and again from twenty-five blocks over the same
    // spot -- the bands of a hillside are a thing seen *across* ground, and
    // at eye height the grass in front of the camera is most of the frame.
    use std::f32::consts::{FRAC_PI_2, PI};
    for (name, yaw) in [("country_e", 0.0), ("country_n", -FRAC_PI_2), ("country_w", PI), ("country_s", FRAC_PI_2)] {
        s.stand_at(home);
        s.face(yaw);
        s.camera.pitch = -0.10;
        s.frames(2);
        s.shot(name);
        s.stand_at((home.0, home.1 + 25.0, home.2));
        s.face(yaw);
        s.camera.pitch = -0.45;
        s.shot(&format!("over_{name}"));
    }
}

#[test]
fn the_grain_of_the_open_country_is_walked_over_and_never_walked_into() {
    // **"Слои ландшафта странные и слишком гладкие."** The answer was to put
    // a grain back into the landforms' country
    // (`worldgen::landforms::GRAIN_HEIGHT`), which is a block or two of
    // relief every twenty blocks in ground that used to be a plane -- and
    // the thing a player pays for relief with is jumping. So: a straight
    // line of open meadow twenty-four columns long with three blocks of
    // shape in it, walked end to end with forward held and the jump never
    // pressed.
    //
    // What is claimed is that the grain is *walked over*. Its rises are a
    // block at most and the lips ramp them (`worldgen::lips`), so a body
    // crosses them at a walk; a wall the grain built in the middle of a
    // meadow would stop the body here and this would say where.
    let mut s = landforms_world();
    let (x0, z, line) = open_run(&mut s, 3);
    s.stand_at((x0 as f64 + 0.5, line[0].1, z as f64 + 0.5));
    s.face(0.0);
    s.camera.pitch = -0.2;
    s.shot("grain_walk");
    let step = f64::from(primitive_shared::geometry::PLAYER_STEP_HEIGHT);
    let last_column = x0 + CROSS_RUN - 1;
    s.hold(Action::Forward);
    let (mut rises, mut stalled, mut worst_stall) = (Vec::new(), 0u32, 0u32);
    let (mut last_y, mut last_x) = (s.feet().y, s.feet().x);
    for _ in 0..(20.0 / FRAME) as usize {
        s.frame();
        let (x, y) = (s.feet().x, s.feet().y);
        if y > last_y + 1e-4 {
            rises.push(y - last_y);
        }
        // A frame that carried the body less than a tenth of what a walk
        // carries it is a frame spent against something.
        stalled = if x - last_x < 0.02 { stalled + 1 } else { 0 };
        worst_stall = worst_stall.max(stalled);
        (last_y, last_x) = (y, x);
        if x > last_column as f64 + 0.5 {
            break;
        }
    }
    s.release_all();
    s.seconds(0.25);
    let at = s.feet();
    // What is in front of the body where it stopped, for the message: the
    // cells of its row and the rows either side, from the ground up.
    let around = || {
        let (cx, cy, cz) = cell_of(at);
        let mut cells = Vec::new();
        for dz in -1..=1 {
            for dx in 0..=1 {
                for dy in -1..=1 {
                    let cell = (cx + dx, cy + dy, cz + dz);
                    cells.push((cell, s.block(cell).map(t::block_name)));
                }
            }
        }
        format!("{:?}; the line {:?}", cells, line.iter().map(|c| c.1).collect::<Vec<_>>())
    };
    assert!(
        at.x > last_column as f64,
        "the walk across the country stopped at {at:?}, {:.1} columns short of the far end at {last_column}: {}",
        last_column as f64 - at.x,
        around()
    );
    // Half a second of standing still against the ground is being stuck;
    // the odd frame lost to a lip's corner is not.
    assert!(worst_stall < 30, "the body stood against the ground for {worst_stall} frames on the way across");
    let biggest = rises.iter().copied().fold(0.0, f64::max);
    assert!(biggest <= step + 0.02, "one frame lifted the player {biggest:.3} of a block: {rises:?}");
    no_corrections(&s);
}

#[test]
fn a_winter_hillside_of_lips_is_white_all_over_is_walked_up_and_is_swept_back_to_its_turf() {
    // **"Every lip of every hillside stays a green stripe in a white field."**
    // Snow wanted a whole top (`types::has_full_top`) and a lip is not one,
    // so a winter over the landforms' meadows left each rise green. It lies
    // on the lip's real top now (`types::coating_rests_at`), drawn and aimed
    // at there (`types::rest_drop`). The cover is laid here by the rule the
    // snowfall asks (`logic::snowfall`, whose own test lets it fall on a
    // field of lips); the rain keeps the thaw off it while the player works.
    let mut s = landforms_world();
    s.server().console_command("/weather rain");
    let (x0, z, line) = gentle_rise(&mut s);
    let start = (x0 as f64 + 0.5, line[0].1, z as f64 + 0.5);

    // The ground in sight, and the air over it.
    let (mut ground, mut mown) = (Vec::new(), Vec::new());
    for dz in -8..=8 {
        for dx in -2..RISE_RUN + 12 {
            let (x, z) = (x0 + dx, z + dz);
            let Some(y) = (1..t::CHUNK_SIZE_Y as i32 - 1)
                .rev()
                .find(|&y| s.block((x, y, z)).is_some_and(|b| t::is_collidable(b) || t::is_liquid(b)))
            else {
                continue;
            };
            let block = s.block((x, y, z)).expect("the column was just read");
            match s.block((x, y + 1, z)) {
                Some(t::BLOCK_AIR) => ground.push(((x, y, z), block)),
                // The tufts mown, so the picture is of the ground: snow keeps
                // off a plant on a lip as on whole turf, and a meadow in
                // leaf is green under any rule.
                Some(over) if t::is_cross(over) && !t::is_cross(s.block((x, y + 2, z)).unwrap_or(t::BLOCK_AIR)) => {
                    mown.push(((x, y + 1, z), t::BLOCK_AIR));
                    ground.push(((x, y, z), block));
                }
                _ => {}
            }
        }
    }
    let snow_where = |lies: &dyn Fn(BlockId) -> bool| -> Vec<((i32, i32, i32), BlockId)> {
        ground.iter().filter(|(_, b)| lies(*b)).map(|&((x, y, z), _)| ((x, y + 1, z), t::BLOCK_SNOW_COVER)).collect()
    };
    let look_up_the_hill = |s: &mut Scenario| {
        look_from(s, DVec3::new(start.0 - 3.0, start.1 + 5.0, start.2 - 5.0), DVec3::new(start.0 + 6.0, line[5].1, start.2));
    };

    // Before: where the old rule let snow lie, whole tops only.
    s.stand_at(start);
    s.build(&mown);
    s.build(&snow_where(&|b| t::has_full_top(b)));
    s.seconds(0.5);
    look_up_the_hill(&mut s);
    s.shot("winter_hill_before");

    // Now: every level top, lips and all.
    s.build(&snow_where(&|b| t::can_grow_on(t::BLOCK_SNOW_COVER, b)));
    s.seconds(0.5);
    look_up_the_hill(&mut s);
    s.shot("winter_hill_after");
    let lips: Vec<_> = ground.iter().filter(|(_, b)| primitive_shared::dig::is_turf_lip(*b)).collect();
    assert!(lips.len() >= 2, "no lips in sight of the rise");
    for &&((x, y, z), lip) in &lips {
        assert_eq!(s.block((x, y + 1, z)), Some(t::BLOCK_SNOW_COVER), "the lip at {x},{y},{z} stayed green");
        assert_eq!(s.block((x, y, z)), Some(lip), "the snow changed the lip under it at {x},{y},{z}");
    }

    // Up it with forward held, as up the green one: the snow is walked
    // through and the lips are still quarter steps.
    s.stand_at(start);
    s.face(0.0);
    walk_up_the_rise(&mut s, x0, &line);

    // A lip in sight, swept by hand from the ground beside it: the snow
    // comes off and the turf under it is the lip it was, at the height it
    // was. Stood on the column two to the west, looking down across the
    // edge of the lip, which is the ray that comes into the lip's own cell
    // through its side (`physics::raycast_in`).
    let floor_at = |x: i32, z: i32| {
        ground.iter().find(|((gx, _, gz), _)| (*gx, *gz) == (x, z)).map(|&((_, y, _), b)| f64::from(y) + f64::from(t::collision_height(b)))
    };
    // **A lip whose neighbour on that side stands lower**, so the ray down
    // across the edge meets this lip's snow and not the one before it. On
    // the even ramp every column climbed a quarter over the last, and any
    // lip would do; since the ramps took other shapes (`lips::profile`) the
    // column before a lip can be a tread at its own height, and the hand --
    // correctly -- reached the nearer snow.
    let (&((lx, ly, lz), lip), stand) = lips
        .iter()
        .find_map(|l| {
            let ((x, _, z), _) = **l;
            (floor_at(x - 1, z)? < floor_at(x, z)?).then_some(())?;
            Some((*l, floor_at(x - 2, z)?))
        })
        .expect("a lip with lower ground beside it");
    let snow = (lx, ly + 1, lz);
    s.stand_at((f64::from(lx) - 1.5, stand, f64::from(lz) + 0.5));
    s.look_at(DVec3::new(f64::from(lx) + 0.5, f64::from(ly) + f64::from(t::collision_height(lip)) + 0.01, f64::from(lz) + 0.5));
    // **Once the move has landed.** `stand_at` is a teleport the server has
    // to confirm and the client has to catch up with; read the aim the same
    // frame and, on a busy machine, there is nothing under the crosshair yet
    // -- `None`, which is not a place the hand reaches but the absence of a
    // hand. What is under it, when there is something, is what this asks.
    s.until(3.0, |s| s.aimed().is_some());
    assert_eq!(s.aimed(), Some((snow, t::BLOCK_SNOW_COVER)), "the snow on the lip is not where the hand reaches for it");
    s.input.breaking = true;
    let swept = s.until(8.0, |s| s.block(snow) == Some(t::BLOCK_AIR));
    s.input.breaking = false;
    assert!(swept, "the snow on the lip was never swept off");
    s.seconds(0.5);
    assert_eq!(s.block((lx, ly, lz)), Some(lip), "sweeping the snow took the lip with it");
    assert_eq!(s.server().block_at(lx, ly, lz), Some(lip), "the server's lip is not the one swept");
    s.shot("winter_hill_swept");
    no_corrections(&s);
}

/// Is the cell the foot of a tree, a boulder or a bush that a lip met
/// (`worldgen::lips`, "What stands on a lip"): the thing's own block in the
/// cell the ground's lip would have been, standing on a whole floor, with a
/// turf lip beside it at the same level and the thing going on up over it.
fn met_by_a_lip(s: &Scenario, (x, y, z): (i32, i32, i32)) -> bool {
    use primitive_shared::ground::{rock_of, Form};
    let (Some(foot), Some(over), Some(floor)) = (s.block((x, y, z)), s.block((x, y + 1, z)), s.block((x, y - 1, z))) else {
        return false;
    };
    let trunk = primitive_shared::wood::is_log(foot) && t::block_axis(foot) == t::Axis::Y && (t::is_branch(over) || primitive_shared::wood::is_log(over));
    let stone = matches!(rock_of(foot), Some((_, None | Some(Form::Cobble)))) && over == foot;
    let bush = t::block_kind(foot) == t::BLOCK_BUSH_LEAVES && t::block_kind(over) == t::BLOCK_BUSH_LEAVES;
    let beside = [(1, 0), (-1, 0), (0, 1), (0, -1)]
        .iter()
        .any(|&(dx, dz)| s.block((x + dx, y, z + dz)).is_some_and(primitive_shared::dig::is_turf_lip));
    (trunk || stone || bush) && t::has_full_top(floor) && beside
}

#[test]
fn a_wooded_hillside_is_walked_up_without_a_jump_past_trees_and_stones_rooted_in_its_lips() {
    // **"Деревья растут только на полных блоках, камни также только так
    // появляются."** The lips left a whole block under everything standing
    // on a slope, so every tree and every stone on a hillside stood on a
    // step of its own. A trunk now roots into the lip's cell, a boulder is
    // bedded in it and a pebble or a stick lies on it (`worldgen::lips`).
    // What a player has to be able to do there is what they do on a bare
    // down: walk up with forward held, never jumping, never corrected --
    // past the trees, up lips that things now lie on.
    let mut s = landforms_world();
    let spawn = cell_of(s.feet());
    let step = f64::from(primitive_shared::geometry::PLAYER_STEP_HEIGHT);
    let mut feet_in_lips = Vec::new();
    for z in spawn.2 - 44..spawn.2 + 44 {
        for x in spawn.0 - 44..spawn.0 + 44 {
            if let Some(y) = (1..t::CHUNK_SIZE_Y as i32 - 2).rev().find(|&y| s.block((x, y, z)).is_some_and(t::is_collidable)) {
                // The foot is a cell under the top of what stands on it.
                if let Some(foot) = (y - 12..y).rev().find(|&fy| met_by_a_lip(&s, (x, fy, z))) {
                    feet_in_lips.push((x, foot, z));
                }
            }
        }
    }
    // A trunk's foot first, which is the picture the player described.
    let trunk = |s: &Scenario, (x, y, z): (i32, i32, i32)| s.block((x, y, z)).is_some_and(primitive_shared::wood::is_log);
    feet_in_lips.sort_by_key(|&cell| !trunk(&s, cell));
    // A rise like `gentle_rise`'s with a tree, a stone or a bush rooted in a
    // lip within three columns of it.
    let near_a_foot = |x0: i32, z: i32| {
        feet_in_lips.iter().copied().find(|&(fx, _, fz)| (fz - z).abs() <= 3 && fx >= x0 && fx < x0 + RISE_RUN)
    };
    let mut found = None;
    'search: for z in spawn.2 - 40..spawn.2 + 40 {
        for x0 in spawn.0 - 40..spawn.0 + 40 - RISE_RUN {
            let Some(foot) = near_a_foot(x0, z) else { continue };
            let Some(line) = (0..RISE_RUN).map(|k| meadow_top(&s, x0 + k, z)).collect::<Option<Vec<_>>>() else {
                continue;
            };
            // Up and never down, as `gentle_rise` asks and for its reason.
            let walkable = line.windows(2).all(|w| w[1].1 >= w[0].1 && w[1].1 - w[0].1 <= step);
            let lips = line.iter().filter(|c| primitive_shared::dig::is_turf_lip(c.2)).count();
            if walkable && line[RISE_RUN as usize - 1].0 - line[0].0 >= 1 && lips >= 2 {
                if found.is_none() || trunk(&s, foot) {
                    found = Some((x0, z, line, foot));
                }
                if trunk(&s, foot) {
                    break 'search;
                }
            }
        }
    }
    let Some((x0, z, line, foot)) = found else {
        panic!("no wooded rise round the spawn of a landforms world: {} feet in lips", feet_in_lips.len());
    };
    let start = (x0 as f64 + 0.5, line[0].1, z as f64 + 0.5);
    println!("the rise at {x0},{z}; a {} rooted in a lip at {foot:?}", t::block_name(s.block(foot).unwrap_or(t::BLOCK_AIR)));
    let look_at_the_foot = |s: &mut Scenario| {
        let target = DVec3::new(foot.0 as f64 + 0.5, foot.1 as f64 + 0.8, foot.2 as f64 + 0.5);
        look_from(s, target + DVec3::new(-5.0, 2.2, if foot.2 >= z { -5.0 } else { 5.0 }), target);
    };
    s.stand_at(start);
    s.face(0.0);
    look_at_the_foot(&mut s);
    s.shot("lip_features_after");
    s.stand_at(start);
    s.face(0.0);
    walk_up_the_rise(&mut s, x0, &line);
    no_corrections(&s);

    // The same hillside as the lips left it before they were let under what
    // stands on it: every foot in sight turned back into the turf it stood
    // on, and every lip with a stone or a stick on it made whole -- from the
    // same place, for the eye.
    if std::env::var("PRIMITIVE_SCENARIO_SHOTS").is_ok() {
        let mut stepped: Vec<_> = feet_in_lips
            .iter()
            .filter(|&&(fx, _, fz)| (fx - foot.0).abs() <= 12 && (fz - foot.2).abs() <= 12)
            .map(|&cell| (cell, t::BLOCK_GRASS))
            .collect();
        for dz in -12..=12 {
            for dx in -12..=12 {
                let (x, z) = (foot.0 + dx, foot.2 + dz);
                for y in foot.1 - 6..foot.1 + 6 {
                    let (Some(ground), Some(on)) = (s.block((x, y, z)), s.block((x, y + 1, z))) else { continue };
                    if primitive_shared::dig::is_dug(ground) && t::is_flat(on) {
                        stepped.push(((x, y, z), primitive_shared::dig::whole(ground)));
                    }
                }
            }
        }
        s.build(&stepped);
        s.stand_at(start);
        s.seconds(0.5);
        look_at_the_foot(&mut s);
        s.shot("lip_features_before");
    }
}

/// Walks along +x at `z` from `x0` into whatever is in front, and says
/// where the front of the body stopped.
fn walk_into(s: &mut Scenario, x0: i32, z: i32) -> f64 {
    s.stand_at(feet_on(x0, z));
    s.face(0.0);
    s.hold(Action::Forward);
    let mut still = 0;
    let mut last = s.feet().x;
    for _ in 0..(6.0 / FRAME) as usize {
        s.frame();
        if (s.feet().x - last).abs() < 1e-4 {
            still += 1;
            if still > 20 {
                break;
            }
        } else {
            still = 0;
        }
        last = s.feet().x;
    }
    s.release_all();
    s.seconds(0.3);
    s.feet().x + f64::from(primitive_shared::geometry::PLAYER_HALF_WIDTH)
}

#[test]
fn walking_into_a_two_by_two_rack_stops_where_the_rack_is_drawn_and_it_is_drawn_once() {
    for facing in [Facing::North, Facing::East] {
        let mut s = Scenario::new();
        let (x0, z) = FIELD;
        let anchor = (x0 + 3, GROUND + 1, z);
        let cells = t::rack_cells(anchor, facing);
        s.stand_at(feet_on(x0, z));
        s.build(&cells);
        let (mut low, mut high) = (anchor, anchor);
        for ((x, y, z), _) in cells {
            low = (low.0.min(x), low.1.min(y), low.2.min(z));
            high = (high.0.max(x), high.1.max(y), high.2.max(z));
        }
        let triangles = triangles_in(&s, low, high);
        assert!(!triangles.is_empty(), "the {facing:?} rack is not drawn at all");
        assert_eq!(duplicated(&triangles), 0, "the {facing:?} rack is drawn more than once over itself");

        let stopped = walk_into(&mut s, x0, z);
        let (drawn_low, _) = s
            .drawn_bounds((low.0, GROUND + 1, z), (high.0, GROUND + 2, z))
            .expect("nothing drawn in the rack's cells");
        s.shot(&format!("rack_{facing:?}"));
        let front = f64::from(drawn_low[0]);
        assert!(
            (stopped - front).abs() < 0.1,
            "{facing:?}: the body stopped at x {stopped:.3} and the rack is drawn from x {front:.3}"
        );
        no_corrections(&s);
    }
}

#[test]
fn walking_into_a_hide_frame_stops_where_the_frame_is_drawn() {
    for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
        let mut s = Scenario::new();
        let (x0, z) = FIELD;
        let cell = (x0 + 3, GROUND + 1, z);
        s.stand_at(feet_on(x0, z));
        s.build(&[(cell, t::faced(t::BLOCK_HIDE_FRAME, facing))]);
        let stopped = walk_into(&mut s, x0, z);
        let (drawn_low, drawn_high) = s.drawn_bounds(cell, cell).expect("the frame is not drawn");
        let front = f64::from(drawn_low[0]);
        s.shot(&format!("hide_frame_{facing:?}"));
        if stopped > f64::from(drawn_high[0]) + 0.5 {
            // Walked past: a frame thin enough to go round is fine, one the
            // body went *through* is not -- the collider is somewhere.
            panic!("{facing:?}: walked straight through a frame drawn from x {front:.3}");
        }
        assert!(
            (stopped - front).abs() < 0.1,
            "{facing:?}: the body stopped at x {stopped:.3} and the frame is drawn from x {front:.3} -- \
             an invisible wall, or a frame walked into"
        );
        no_corrections(&s);
    }
}

#[test]
fn a_swimmer_climbs_out_onto_a_bank_one_block_up_without_a_correction() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let g = GROUND;
    s.stand_at(feet_on(x0 - 2, z));
    // A pool whose water stands one block below the field: the cells at
    // the field's own level are cut out to air over it.
    s.fill((x0, g - 3, z - 2), (x0 + 5, g - 1, z + 2), t::BLOCK_WATER);
    s.fill((x0, g, z - 2), (x0 + 5, g, z + 2), t::BLOCK_AIR);
    s.stand_at((x0 as f64 + 1.5, (g - 1) as f64, z as f64 + 0.5));
    s.face(0.0);
    s.seconds(1.0);
    assert!(s.player.in_water, "the scenario did not put the player in the water");
    s.hold(Action::Forward);
    s.hold(Action::Jump);
    let out = s.until(10.0, |s| s.player.grounded && s.feet().y >= (g + 1) as f64 - 0.01 && s.feet().x > (x0 + 6) as f64);
    s.release_all();
    s.shot("swim_out");
    assert!(out, "never climbed out: at {:?}, in water {}", s.feet(), s.player.in_water);
    s.seconds(2.0);
    no_corrections(&s);
}

/// **A swimmer lies along the water**: glides over a ledge a metre under the
/// surface that the old collider -- a man standing in the pool -- met with its
/// shins, and stands up where the water is a ford deep, onto the bed and not
/// into it. With the real server watching, so a body whose feet were under the
/// ledge, and which stood up in one frame, is one the anti-cheat lets be.
#[test]
fn a_swimmer_glides_over_a_sunk_ledge_and_stands_up_in_the_shallows() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let g = GROUND;
    s.stand_at(feet_on(x0 - 2, z));
    // A pool three cells deep, its surface at the field's level; a ledge of
    // slabs across it whose top is half a cell under the deep water's floor
    // line, and past it the shallows, one cell of water on stone.
    s.fill((x0, g - 2, z - 2), (x0 + 9, g, z + 2), t::BLOCK_WATER);
    s.fill((x0 + 4, g - 2, z - 2), (x0 + 5, g - 2, z + 2), t::BLOCK_STONE);
    s.fill((x0 + 4, g - 1, z - 2), (x0 + 5, g - 1, z + 2), t::BLOCK_TILE_SLAB);
    s.fill((x0 + 7, g - 2, z - 2), (x0 + 9, g - 1, z + 2), t::BLOCK_STONE);
    s.stand_at((x0 as f64 + 1.5, (g - 1) as f64, z as f64 + 0.5));
    s.face(0.0);
    s.seconds(1.5);
    assert!(s.player.lying_along, "a body afloat in a pool is not lying along it: feet at {:?}", s.feet());
    s.hold(Action::Forward);
    let mut stood_over_the_ledge = false;
    let over = s.until(8.0, |s| {
        stood_over_the_ledge |= s.feet().x > (x0 + 4) as f64 && s.feet().x < (x0 + 6) as f64 && !s.player.lying_along;
        s.feet().x > (x0 + 6) as f64
    });
    assert!(over, "the swimmer stopped at the ledge: at {:?}", s.feet());
    assert!(!stood_over_the_ledge, "a swimmer stood up in water a metre and more deep over the ledge");
    let stood = s.until(8.0, |s| !s.player.lying_along && s.player.grounded && s.feet().x > (x0 + 7) as f64 + 0.4);
    s.release_all();
    s.seconds(1.0);
    s.shot("swim_stood_up");
    assert!(stood, "the swimmer never stood up in the shallows: at {:?}, lying {}", s.feet(), s.player.lying_along);
    assert!((s.feet().y - g as f64).abs() < 0.05, "stood up somewhere but on the shallows' bed: feet at {:?}", s.feet());
    no_corrections(&s);
}

#[test]
fn stakes_are_waded_through_slowly_and_they_cut() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let g = GROUND;
    s.stand_at(feet_on(x0, z));
    s.fill((x0 + 4, g + 1, z - 1), (x0 + 7, g + 1, z + 1), t::BLOCK_STAKE | t::STAKE_UPRIGHT);
    s.stand_at(feet_on(x0, z));
    s.face(0.0);
    s.hold(Action::Forward);
    // The open-ground pace, over the first two blocks.
    s.seconds(0.25);
    let a = s.feet().x;
    s.seconds(0.25);
    let open = (s.feet().x - a) / 0.25;
    let reached = s.until(4.0, |s| s.feet().x > (x0 + 5) as f64);
    assert!(reached, "never got into the stakes: at {:?}", s.feet());
    let b = s.feet().x;
    s.seconds(0.25);
    let among = (s.feet().x - b) / 0.25;
    s.until(8.0, |s| s.feet().x > (x0 + 9) as f64);
    s.release_all();
    s.seconds(1.0);
    assert!(
        among < open * 0.6,
        "a body pushed through stakes at {among:.2} b/s against {open:.2} b/s in the open"
    );
    let cut = s.heard_any(|m| matches!(m, ServerMessage::Staked { .. }));
    assert!(cut, "walked through a stand of stakes and nothing cut them");
    no_corrections(&s);
}

/// **"Ставлю несколько слоёв блоков под себя -- резко дёргает вверх."** A
/// player jumps and lays a block under their own feet at every jump, four
/// times, the way a column is climbed. The block goes in as soon as the
/// feet are half a block up it (`geometry::block_overlaps_player`), the
/// physics stands them on it in that frame (`settle_onto_step`) -- and it
/// used to hand the jump on as it was, so every layer threw the player
/// half a block higher than their own jump goes. Now each jump tops out
/// where a plain jump from the same floor does, the column is four high,
/// and the server agrees with every step of it.
#[test]
fn a_player_laying_blocks_under_their_own_jump_rises_no_higher_than_the_jump() {
    let mut s = Scenario::new();
    let (x, z) = FIELD;
    s.stand_at(feet_on(x, z));
    s.give(t::BLOCK_PLANKS, 8);
    s.select(t::BLOCK_PLANKS);

    // A plain jump first: how high this body goes off a floor.
    let floor = s.feet().y;
    s.hold(Action::Jump);
    s.frame();
    s.release(Action::Jump);
    let mut plain = 0.0f64;
    for _ in 0..120 {
        s.frame();
        plain = plain.max(s.feet().y - floor);
        if s.player.grounded && s.player.velocity.y <= 0.0 {
            break;
        }
    }
    assert!(plain > 1.0, "a plain jump only rose {plain:.2}: no block could go under it");

    for layer in 0..4 {
        let floor = s.feet().y;
        let cell = (x, floor.floor() as i32, z);
        s.hold(Action::Jump);
        s.frame();
        s.release(Action::Jump);
        let mut top = 0.0f64;
        let mut placed = false;
        // Looking straight down at the floor, the click held: the block goes
        // in on the first frame the game lets it.
        for _ in 0..120 {
            if !placed {
                s.look_at_face((cell.0, cell.1 - 1, cell.2), (0, 1, 0));
                s.use_aimed();
            }
            s.frame();
            placed |= s.block(cell) == Some(t::BLOCK_PLANKS);
            top = top.max(s.feet().y - floor);
            if placed && s.player.grounded && s.player.velocity.y <= 0.0 {
                break;
            }
        }
        assert!(placed, "layer {layer}: no block went in under the jump");
        assert!(
            top <= plain + 0.02,
            "layer {layer}: the jump topped out {top:.2} over its floor against {plain:.2} for a plain one"
        );
    }
    let column = (0..4).filter(|i| s.block((x, GROUND + 1 + i, z)) == Some(t::BLOCK_PLANKS)).count();
    assert_eq!(column, 4, "the column is not four blocks");
    assert!((s.feet().y - (GROUND + 5) as f64).abs() < 0.05, "standing at {:.2}, not on the column", s.feet().y);
    no_corrections(&s);
}

// ---------------------------------------------------------------- hands

#[test]
fn a_chest_lid_rises_when_it_is_opened_and_falls_when_it_is_shut() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let chest = (x0 + 2, GROUND + 1, z);
    s.stand_at(feet_on(x0, z));
    s.build(&[(chest, t::BLOCK_CHEST)]);
    s.look_at_face(chest, (-1, 0, 0));
    assert_eq!(s.aimed().map(|(cell, _)| cell), Some(chest), "not looking at the chest");
    let shut_key = s.chest_screen.ui_key();
    s.use_aimed();
    assert!(s.until(3.0, |s| s.chest_screen.is_open()), "the chest never opened");
    assert_ne!(s.chest_screen.ui_key(), shut_key, "the open chest screen would not be redrawn");
    let swing = |s: &Scenario| s.chunks.open_lids().find(|(cell, _, _)| *cell == chest).map(|(_, _, swing)| swing);
    let risen = s.until(3.0, |s| swing(s).is_some_and(|a| a > 0.95));
    s.shot("chest_open");
    assert!(risen, "the lid never rose: {:?}", swing(&s));
    s.close_screens();
    let fallen = s.until(3.0, |s| swing(s).is_none_or(|a| a < 0.05));
    assert!(fallen, "the lid never came down: {:?}", swing(&s));
    no_corrections(&s);
}

/// **"На телефоне невозможно разделить слот на части."** A player on glass
/// opens a chest, picks up twelve stones with a tap, chooses five on the bar
/// the stack comes with -- a half and one less -- puts them in a square of
/// the chest, and sends the seven left straight across with the bar's arrow.
/// Taps and nothing else: no right button, no shift, no rested finger --
/// through the real screen, the real messages and the real server.
#[test]
fn on_glass_a_player_splits_a_stack_into_a_chest_and_sends_the_rest_across() {
    use crate::ui::split_bar::Choice;
    crate::ui::widgets::with_touch(true, || {
        let mut s = Scenario::new();
        let (x0, z) = FIELD;
        let chest = (x0 + 2, GROUND + 1, z);
        s.stand_at(feet_on(x0, z));
        s.build(&[(chest, t::BLOCK_CHEST)]);
        s.give(t::BLOCK_STONE, 12);
        s.chest_screen.set_touch(true);
        s.look_at_face(chest, (-1, 0, 0));
        s.use_aimed();
        assert!(s.until(3.0, |s| s.chest_screen.is_open()), "the chest never opened");

        let stones = pack_square(&s, t::BLOCK_STONE);
        s.chest_click(stones);
        assert!(s.chest_screen.held().is_some(), "the tap did not pick the stones up");
        for choice in [Choice::Half, Choice::Less] {
            let button = s.chest_screen.split_bar_button(&s.inventory, choice).expect("the stack came with no bar");
            s.chest_click(centre(button));
        }
        let square = crate::ui::chest_screen::slot_rect(primitive_shared::protocol::Side::Chest, 5);
        s.chest_click(centre(square));
        let five = s.until(3.0, |s| last_contents(s).count_in(5) == 5 && s.inventory.count(t::BLOCK_STONE) == 7);
        assert!(five, "five stones never reached the chest: {:?}", s.heard.iter().rev().take(3).collect::<Vec<_>>());
        assert!(s.chest_screen.held().is_some(), "the seven left did not stay in hand");

        let across = s.chest_screen.split_bar_button(&s.inventory, Choice::Across { up: true }).expect("no arrow on the bar");
        s.chest_click(centre(across));
        let all = s.until(3.0, |s| last_contents(s).count(t::BLOCK_STONE) == 12 && s.inventory.count(t::BLOCK_STONE) == 0);
        assert!(all, "the rest never went across: {} left in the pack", s.inventory.count(t::BLOCK_STONE));
        no_corrections(&s);
    });
}

#[test]
fn an_anvil_is_opened_a_run_is_played_and_the_nails_come_out_of_it() {
    use primitive_shared::minigame::{self, Job};
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let anvil = (x0 + 2, GROUND + 1, z);
    s.stand_at(feet_on(x0, z));
    s.build(&[(anvil, t::BLOCK_ANVIL)]);
    s.give(t::BLOCK_STONE_HAMMER, 1);
    s.give(t::BLOCK_IRON_INGOT, 1);
    s.select(t::BLOCK_STONE_HAMMER);
    s.look_at_face(anvil, (-1, 0, 0));
    let closed = s.station_screen.ui_key();
    s.use_aimed();
    assert!(s.until(3.0, |s| s.station_screen.is_open()), "the anvil never opened: {:?}", s.heard.last());
    let opened = s.station_screen.ui_key();
    assert_ne!(opened, closed, "the opened anvil would not be redrawn");

    s.station_begin(Job::Nails);
    assert!(
        s.until(3.0, |s| s.station_screen.is_running()),
        "the run never began: {:?}",
        s.heard.iter().rev().take(6).collect::<Vec<_>>()
    );
    let began = Instant::now();
    let seed = s
        .heard
        .iter()
        .rev()
        .find_map(|m| match m {
            ServerMessage::StationBegun { seed } => Some(*seed),
            _ => None,
        })
        .expect("no seed");
    assert_ne!(s.station_screen.ui_key(), opened, "the running bar would not be redrawn");
    let game = Job::Nails.game();
    let step = game.step_ms();
    // A blow in each sweep, when the rising marker crosses the target.
    for k in 0..game.presses() {
        let at = k as u32 * step + (minigame::target(seed, k) * step as f32 / 2.0) as u32;
        while (began.elapsed().as_millis() as u32) < at {
            s.frame();
        }
        s.station_press();
    }
    let result = s.until(4.0, |s| s.heard_any(|m| matches!(m, ServerMessage::StationResult { .. })));
    assert!(result, "the run was never judged");
    let got = s.until(3.0, |s| s.inventory.count(t::BLOCK_NAILS) > 0);
    let verdict = s.heard.iter().rev().find_map(|m| match m {
        ServerMessage::StationResult { verdict, made } => Some((*verdict, *made)),
        _ => None,
    });
    assert!(got, "the anvil made nothing: {verdict:?}");
    no_corrections(&s);
}

/// Opens the station at `cell` with what is selected, begins `job` and plays
/// every stroke on its sweet spot, then waits for the verdict. The anvil
/// scenario's run, for the stations that came after it.
fn a_run_on_the_marker(s: &mut Scenario, cell: (i32, i32, i32), job: primitive_shared::minigame::Job) -> Option<(primitive_shared::minigame::Verdict, Option<(t::BlockId, u32)>)> {
    use primitive_shared::minigame;
    s.look_at_face(cell, (-1, 0, 0));
    s.use_aimed();
    assert!(s.until(3.0, |s| s.station_screen.is_open()), "{job:?}: the station never opened: {:?}", s.heard.last());
    s.station_begin(job);
    assert!(s.until(3.0, |s| s.station_screen.is_running()), "{job:?}: the run never began: {:?}", s.heard.iter().rev().take(4).collect::<Vec<_>>());
    let began = Instant::now();
    let seed = s
        .heard
        .iter()
        .rev()
        .find_map(|m| match m {
            ServerMessage::StationBegun { seed } => Some(*seed),
            _ => None,
        })
        .expect("no seed");
    let game = job.game();
    let step = game.step_ms();
    for k in 0..game.presses() {
        let at = k as u32 * step + (minigame::target(seed, k) * step as f32 / 2.0) as u32;
        while (began.elapsed().as_millis() as u32) < at {
            s.frame();
        }
        s.station_press();
    }
    assert!(s.until(4.0, |s| s.heard_any(|m| matches!(m, ServerMessage::StationResult { .. }))), "{job:?} was never judged");
    s.frames(10);
    s.heard.iter().rev().find_map(|m| match m {
        ServerMessage::StationResult { verdict, made } => Some((*verdict, *made)),
        _ => None,
    })
}

#[test]
fn a_chair_is_cut_at_the_sawhorse_from_pine_boards_and_the_saw_pays_for_it() {
    use primitive_shared::minigame::Job;
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let horse = (x0 + 2, GROUND + 1, z);
    s.stand_at(feet_on(x0, z));
    s.build(&[(horse, t::BLOCK_SAWHORSE)]);
    // With nothing sharp in the hand the sawhorse is refused at the door.
    s.look_at_face(horse, (-1, 0, 0));
    s.use_aimed();
    s.seconds(1.0);
    assert!(!s.station_screen.is_open(), "a sawhorse opened for an empty hand");
    s.give(t::BLOCK_COPPER_SAW, 1);
    s.give(t::BLOCK_PINE_PLANKS, 2);
    s.give(t::BLOCK_FRAME, 1);
    s.give(t::BLOCK_STICK, 2);
    s.select(t::BLOCK_COPPER_SAW);
    let result = a_run_on_the_marker(&mut s, horse, Job::Chair);
    let chair = s
        .inventory
        .slots()
        .iter()
        .flatten()
        .find(|stack| t::block_kind(stack.block) == t::BLOCK_CHAIR)
        .map(|stack| stack.block);
    assert!(chair.is_some(), "the sawhorse made no chair: {result:?}");
    let pine = primitive_shared::wood::WOODS.iter().position(|w| w.planks == t::BLOCK_PINE_PLANKS).unwrap();
    assert_eq!(t::furniture_wood(chair.unwrap()), pine, "a chair of pine boards came off the sawhorse as another wood");
    assert_eq!(s.inventory.count(t::BLOCK_FRAME), 0, "the frame was not spent");
    let saw = s.inventory.slots().iter().flatten().find(|stack| t::block_kind(stack.block) == t::BLOCK_COPPER_SAW).copied();
    assert!(saw.is_some_and(|saw| saw.wear() >= 1), "the saw cut a chair for nothing: {saw:?}");
    no_corrections(&s);
}

#[test]
fn a_dull_axe_is_honed_sharp_at_the_honing_stone_for_less_than_the_whetstone_takes() {
    use primitive_shared::minigame::{Job, Verdict};
    use primitive_shared::tools::{blunt_step, edge_swings, with_edge};
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let stone = (x0 + 2, GROUND + 1, z);
    s.stand_at(feet_on(x0, z));
    s.build(&[(stone, t::BLOCK_HONING_STONE)]);
    let dull = with_edge(t::BLOCK_BRONZE_AXE, 2);
    s.give(dull, 1);
    s.select(dull);
    let result = a_run_on_the_marker(&mut s, stone, Job::Hone);
    let axe = s
        .inventory
        .slots()
        .iter()
        .flatten()
        .find(|stack| t::block_kind(stack.block) == t::BLOCK_BRONZE_AXE)
        .copied()
        .expect("the axe went missing on the stone");
    assert_eq!(blunt_step(axe.block), 0, "the axe came off the stone still dull: {result:?}");
    // A run on the marker is a fine one, and a fine hone grinds less than
    // the whetstone's (which would carry the wear to a whole edge).
    assert_eq!(result.map(|r| r.0), Some(Verdict::Fine), "a run on the marker was not fine");
    assert!(axe.wear() < edge_swings(t::BLOCK_BRONZE_AXE).unwrap(), "the stone took a whole edge: {}", axe.wear());
    no_corrections(&s);
}

#[test]
fn a_flower_picked_off_the_turf_leaves_stubble_with_no_blades_in_the_same_frame() {
    // The owner's report: «если что-то ломаю, например цветок, траву,
    // камень, на этом месте сразу возникает трава, которая ничего не даёт
    // при ломании». The blades are the mesher's (`engine::meadow`), grown
    // on any turf with air over it that is not mown -- so the turf has to
    // be mown by the time the flower's cell is air on *this* client, not a
    // message later (`turf_under_my_break`, `garden::presses_the_turf`).
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let turf = (x0 + 1, GROUND, z);
    let flower = (x0 + 1, GROUND + 1, z);
    s.stand_at(feet_on(x0, z));
    s.build(&[(turf, t::BLOCK_GRASS), (flower, t::BLOCK_FLOWER)]);
    s.frames(2);
    assert!(
        crate::engine::meadow::may_grow_on(s.block(turf).unwrap()),
        "the turf under the flower grows no blades to begin with"
    );
    s.look_at_face(flower, (0, 1, 0));
    s.input.breaking = true;
    let mut gone = false;
    for _ in 0..(10.0 / FRAME) as usize {
        s.frame();
        if s.block(flower) == Some(t::BLOCK_AIR) {
            gone = true;
            break;
        }
    }
    s.input.breaking = false;
    assert!(gone, "the flower never came off: {:?}", s.block(flower).map(t::block_name));
    let under = s.block(turf).unwrap();
    assert!(
        primitive_shared::garden::is_mown(under),
        "the flower's cell is air and the turf under it is a lawn: {}",
        t::block_name(under)
    );
    assert!(!crate::engine::meadow::may_grow_on(under), "blades grow on the turf the flower stood on");
    // ...and on the turf's own clock it is a lawn again.
    assert!(crate::engine::meadow::may_grow_on(primitive_shared::garden::regrown(under)));
}

#[test]
fn turf_is_mown_then_peels_to_earth_and_the_earth_comes_away_in_quarters() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let cell = (x0 + 1, GROUND, z);
    s.stand_at(feet_on(x0, z));
    assert_eq!(s.block(cell).map(t::block_kind), Some(t::BLOCK_GRASS), "the field is not turf here");
    s.look_at_face(cell, (0, 1, 0));
    s.input.breaking = true;
    let mut seen = vec![s.block(cell).unwrap_or(t::BLOCK_AIR)];
    let mut tops = Vec::new();
    for _ in 0..(40.0 / FRAME) as usize {
        s.frame();
        let now = s.block(cell).unwrap_or(t::BLOCK_AIR);
        if seen.last() != Some(&now) {
            // The grass is one press and the sod another (`Mining::update`):
            // the button comes up once the turf is mown, as a player's does.
            if primitive_shared::garden::is_mown(now) {
                s.input.breaking = false;
                s.frame();
                s.input.breaking = true;
            }
            seen.push(now);
            // Not once the cell is air: what is drawn in it then is the lips
            // of the turf round the hole (`mesh::TurfLip`), a sixteenth
            // proud of each new cut, and their top is the meadow's.
            if now != t::BLOCK_AIR {
                tops.push(s.drawn_bounds(cell, cell).map(|(_, hi)| hi[1]));
            }
            // Keep looking at what is left of it as it sinks.
            s.look_at(glam::DVec3::new(cell.0 as f64 + 0.5, cell.1 as f64 + 0.2, cell.2 as f64 + 0.5));
        }
        if now == t::BLOCK_AIR {
            break;
        }
    }
    s.input.breaking = false;
    let names: Vec<String> = seen.iter().map(|&b| format!("{} {b:#x}", t::block_name(b))).collect();
    assert_eq!(seen.last(), Some(&t::BLOCK_AIR), "the dig never finished: {names:?}");
    // The grass first (`garden::MOWN`), then the sod, then the earth.
    assert!(seen.get(1).is_some_and(|&b| primitive_shared::garden::is_mown(b)), "the first swing did not mow the turf: {names:?}");
    assert_eq!(seen.get(2).map(|&b| t::block_kind(b)), Some(t::BLOCK_DIRT), "the second swing did not peel the turf: {names:?}");
    let bites = seen.iter().filter(|&&b| primitive_shared::dig::is_dug(b)).count();
    assert!(bites >= 2, "the earth came away whole rather than a slice at a time: {names:?}");
    // The floor sinks as it goes: every drawn top at or below the last.
    let drawn: Vec<f32> = tops.iter().flatten().copied().collect();
    assert!(drawn.windows(2).all(|w| w[1] <= w[0] + 1e-3), "the dug floor rose: {drawn:?} for {names:?}");
    no_corrections(&s);
}

#[test]
fn a_prop_goes_against_a_wall_and_a_second_one_goes_beside_it() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let g = GROUND;
    s.stand_at(feet_on(x0, z));
    s.fill((x0 + 2, g + 1, z - 2), (x0 + 2, g + 3, z + 2), t::BLOCK_STONE);
    s.give(t::BLOCK_PROP, 4);
    s.select(t::BLOCK_PROP);
    let wall = (x0 + 2, g + 1, z);
    s.look_at_face(wall, (-1, 0, 0));
    s.use_aimed();
    let first = (x0 + 1, g + 1, z);
    assert!(
        s.until(3.0, |s| s.block(first).is_some_and(t::is_prop)),
        "the first prop never went up: {:?}",
        s.block(first).map(t::block_name)
    );
    let beside_wall = (x0 + 2, g + 1, z - 1);
    s.look_at_face(beside_wall, (-1, 0, 0));
    assert_eq!(s.aimed().map(|(c, _)| c), Some(beside_wall), "the first prop is in the way of the wall beside it");
    s.use_aimed();
    let second = (x0 + 1, g + 1, z - 1);
    assert!(
        s.until(3.0, |s| s.block(second).is_some_and(t::is_prop)),
        "the second prop never went up: {:?}",
        s.block(second).map(t::block_name)
    );
    s.shot("props");
    for cell in [first, second] {
        let block = s.block(cell).expect("prop");
        let (lo, hi) = t::prop_box(block);
        let (drawn_lo, drawn_hi) = s.drawn_bounds(cell, cell).expect("the prop is not drawn");
        let at = [cell.0 as f32, cell.1 as f32, cell.2 as f32];
        for i in [0, 2] {
            assert!(
                (drawn_lo[i] - (at[i] + lo[i])).abs() < 0.05 && (drawn_hi[i] - (at[i] + hi[i])).abs() < 0.05,
                "the prop at {cell:?} is drawn over {drawn_lo:?}..{drawn_hi:?} and stands over {lo:?}..{hi:?}"
            );
        }
        // Against the wall, both of them: the side toward x0 + 2.
        assert!(hi[0] > 0.99, "the prop at {cell:?} is not against the wall: {lo:?}..{hi:?}");
    }
    no_corrections(&s);
}

/// **A gallery driven under sand needs a post in it**, which is the whole
/// of what a pit prop is for (`types::BLOCK_PROP`, `falling::PROP_REACH`).
/// A post set on the floor of a working holds the sand three cells over a
/// player's head -- the height of a gallery you walk down -- and the cell
/// beside it with no post under it comes down at once. Take the post away
/// and what it was holding follows it.
#[test]
fn a_post_on_the_floor_of_a_gallery_holds_the_sand_over_it_and_the_cell_beside_it_caves_in() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let g = GROUND;
    s.stand_at(feet_on(x0, z));

    // The post, set the way a miner sets one: a click on the floor of the
    // working, which stands it in the middle of its cell.
    s.give(t::BLOCK_PROP, 4);
    s.select(t::BLOCK_PROP);
    let post = (x0 + 1, g + 1, z);
    s.look_at_face((x0 + 1, g, z), (0, 1, 0));
    s.use_aimed();
    let stood = s.until(3.0, |s| s.block(post).is_some_and(t::is_prop));
    assert!(stood, "the post never went up: {:?}", s.block(post).map(t::block_name));

    // The roof of the working: sand three cells over the post, which is
    // over a player's head and was exactly the case the prop used to fail.
    let roof = (x0 + 1, g + 4, z);
    let bare = (x0 + 3, g + 4, z);
    s.server().place_block(roof.0, roof.1, roof.2, t::BLOCK_SAND);
    s.server().place_block(bare.0, bare.1, bare.2, t::BLOCK_SAND);

    // The cell with nothing under it caves in...
    let fell = s.until(5.0, |s| s.block(bare) == Some(t::BLOCK_AIR));
    assert!(fell, "sand hung in the air over an open gallery: {:?}", s.block(bare).map(t::block_name));
    let landed = s.until(3.0, |s| (g..g + 4).any(|y| s.block((x0 + 3, y, z)).map(t::block_kind) == Some(t::BLOCK_SAND)));
    assert!(landed, "the sand left the roof and never reached the floor");
    // ...and the one over the post does not.
    assert_eq!(s.block(roof).map(t::block_kind), Some(t::BLOCK_SAND), "the sand came down on the post as if it were not there");
    // The picture: the post, the sand it is holding three cells over it,
    // and the heap beside it where the same sand had nothing under it.
    s.look_at(glam::DVec3::new(x0 as f64 + 3.0, g as f64 + 3.0, z as f64 + 0.5));
    s.frames(4);
    s.shot("caves/propped-gallery");

    // Break the post out and the roof follows it in the same breath, rather
    // than the next time somebody digs nearby.
    // At the post itself and not at the face of its cell: a prop stands in
    // the middle of its cell and a ray at the cell's face passes beside it.
    s.look_at(glam::DVec3::new(post.0 as f64 + 0.5, post.1 as f64 + 0.5, post.2 as f64 + 0.5));
    assert_eq!(s.aimed().map(|(c, _)| c), Some(post), "the crosshair is not on the post");
    s.input.breaking = true;
    let taken = s.until(20.0, |s| s.block(post) == Some(t::BLOCK_AIR));
    s.input.breaking = false;
    assert!(taken, "the post never came out: {:?}", s.block(post).map(t::block_name));
    let buried = s.until(5.0, |s| s.block(roof) == Some(t::BLOCK_AIR));
    assert!(buried, "the roof stayed up with nothing under it: {:?}", s.block(roof).map(t::block_name));
    no_corrections(&s);
}

/// **A cave wall in bands, and a column of dripstone standing in it.** The
/// beds are what `worldgen::bedded_rock` lays and the column what
/// `dripstone::column` shapes; what this asks is that a player meets them
/// as the shapes they are -- the column is walked into and aimed at over
/// its whole height, and the tip of it is what the crosshair finds.
#[test]
fn a_cave_wall_reads_as_beds_of_rock_and_a_column_of_dripstone_stands_in_it() {
    use primitive_shared::dripstone::{sized, SHAFT, SIZES};
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let g = GROUND;
    // A chamber cut into a wall of rock, banded the way a shaft crosses
    // the beds: granite at the foot, sandstone over it, limestone at the
    // roof. Five cells high, so a column of four has room to stand.
    let wall = x0 + 4;
    s.stand_at(feet_on(x0, z));
    // **What it was**, for the picture beside the one below: one grey rock
    // from the roof to the floor of the world, and a spike of one cell
    // hanging in it. See `worldgen::bedded_rock` and `dripstone::column`
    // for what each of the two changes is.
    s.fill((wall, g + 1, z - 3), (wall + 1, g + 6, z + 3), t::BLOCK_STONE);
    s.fill((x0, g + 6, z - 3), (wall - 1, g + 6, z + 3), t::BLOCK_STONE);
    s.build(&[
        ((wall - 1, g + 5, z), sized(t::BLOCK_STALACTITE, SIZES - 2)),
        ((wall - 1, g + 1, z), sized(t::BLOCK_STALAGMITE, 1)),
    ]);
    s.look_at(glam::DVec3::new(wall as f64 - 0.5, g as f64 + 3.5, z as f64 + 0.5));
    s.frames(4);
    s.shot("caves/wall-before");
    // Left where they are rather than taken away: the column below covers
    // both cells, and a cell of this roof emptied under it would be a hole
    // with a shelf of stone over it, which is a collapse (`falling`) in the
    // middle of a scenario about something else.

    s.fill((wall, g + 1, z - 3), (wall + 1, g + 2, z + 3), t::BLOCK_GRANITE);
    s.fill((wall, g + 3, z - 3), (wall + 1, g + 4, z + 3), t::BLOCK_SANDSTONE);
    s.fill((wall, g + 5, z - 3), (wall + 1, g + 6, z + 3), t::BLOCK_LIMESTONE);
    // ...and a roof of limestone over the floor the player stands on.
    s.fill((x0, g + 6, z - 3), (wall - 1, g + 6, z + 3), t::BLOCK_LIMESTONE);

    // A column of three rising from the floor and one hanging to meet it.
    let column = (wall - 1, z);
    s.build(&[
        ((column.0, g + 1, column.1), sized(t::BLOCK_STALAGMITE, SHAFT)),
        ((column.0, g + 2, column.1), sized(t::BLOCK_STALAGMITE, SHAFT)),
        ((column.0, g + 3, column.1), sized(t::BLOCK_STALAGMITE, SIZES - 2)),
        ((column.0, g + 5, column.1), sized(t::BLOCK_STALACTITE, SHAFT)),
        ((column.0, g + 4, column.1), sized(t::BLOCK_STALACTITE, SIZES - 2)),
    ]);
    // The same wall from the same place, for the picture beside the one
    // above: three beds and a column of three under one of two.
    s.look_at(glam::DVec3::new(wall as f64 - 0.5, g as f64 + 3.5, z as f64 + 0.5));
    s.frames(4);
    s.shot("caves/wall-after");

    // **Every cell of it is drawn where it stands**, foot to tip, and the
    // whole column reads as one spike rather than as cones on cones: the
    // shafts are all the same width and the tip is narrower.
    let width = |y: i32| {
        let cell = (column.0, y, column.1);
        let (lo, hi) = s.drawn_bounds(cell, cell).unwrap_or_else(|| panic!("nothing drawn at {cell:?}"));
        hi[0] - lo[0]
    };
    let (foot, middle, tip) = (width(g + 1), width(g + 2), width(g + 3));
    assert!((foot - middle).abs() < 0.01, "the column steps between its shafts: {foot} then {middle}");
    // The tip is as wide *at its foot* as the shaft under it -- that is
    // what makes the column one spike -- so what says it comes to a point
    // is that it is drawn in tiers where a shaft is one box.
    assert!((tip - foot).abs() < 0.01, "the tip does not carry on the shaft's stone: {foot} then {tip}");
    let boxes = |y: i32| triangles_in(&s, (column.0, y, column.1), (column.0, y, column.1)).len();
    assert_eq!(boxes(g + 1), boxes(g + 2), "the two shafts of the column are not the same shape");
    assert!(boxes(g + 3) > boxes(g + 2), "the tip is a box like the shaft: {} against {}", boxes(g + 3), boxes(g + 2));

    // The crosshair finds the cell it is looking at, and not the rock
    // behind it: a column a player cannot break is a column they cannot
    // get past.
    s.look_at_face((column.0, g + 2, column.1), (-1, 0, 0));
    assert_eq!(s.aimed().map(|(c, _)| c), Some((column.0, g + 2, column.1)), "the shaft of the column is not aimed at");

    // ...and walked into, which a spike drawn but not collided is not. A
    // column is not a full cube to the rules that ask about cells (a
    // stalactite's box is up in the air), so what says a body meets it is
    // a body meeting it: the player walks at it and stops a hand's breadth
    // into its cell, well short of the rock face two cells further on.
    s.face(0.0);
    s.hold(Action::Forward);
    s.seconds(3.0);
    s.release_all();
    s.frames(4);
    let stopped = s.player.position.x;
    assert!(
        stopped > column.0 as f64 - 0.5 && stopped < column.0 as f64 + 0.2,
        "the player walked through the column and fetched up at {stopped}"
    );

    // The wall behind it is three rocks in bands, bottom to top.
    let at = |y: i32| s.block((wall, y, z - 2)).map(t::block_kind);
    assert_eq!(at(g + 1), Some(t::BLOCK_GRANITE));
    assert_eq!(at(g + 3), Some(t::BLOCK_SANDSTONE));
    assert_eq!(at(g + 5), Some(t::BLOCK_LIMESTONE));
    no_corrections(&s);
}

/// **A cave is lime**: a gour and a sheet of flowstone on a limestone
/// floor, snapped off by hand, come up as calcite, and a piece of calcite
/// in a lit kiln comes out as three of quicklime -- one more than a block of
/// limestone gives. The whole of the reason to go into a cave before there
/// is ore in one, played: the hand, the pick-up, the kiln's squares and its
/// fire (`dripstone`'s module note).
#[test]
fn dripstone_snapped_off_by_hand_is_calcite_and_a_kiln_burns_it_to_three_of_quicklime() {
    use primitive_shared::dripstone::{formed, Form};
    use primitive_shared::hearth::{FUEL_SLOT, INPUT_SLOTS, OUTPUT_SLOTS};
    let mut s = Scenario::new();
    s.server().hold_wild_spawning();
    let (x0, z) = FIELD;
    let g = GROUND;
    s.stand_at(feet_on(x0, z));
    s.input.mouse_grabbed = true;
    // A limestone floor in front of the player with a gour and a lobe of
    // flowstone standing on it.
    let (gour, lobe) = ((x0 + 2, g + 1, z), (x0 + 2, g + 1, z + 1));
    s.fill((x0 + 1, g, z - 1), (x0 + 3, g, z + 2), t::BLOCK_LIMESTONE);
    s.build(&[(gour, formed(t::BLOCK_STALAGMITE, Form::Rimstone)), (lobe, formed(t::BLOCK_STALAGMITE, Form::Flowstone))]);
    s.frames(10);
    s.shot("caves/forms-on-the-floor");
    for cell in [gour, lobe] {
        s.look_at(DVec3::new(cell.0 as f64 + 0.5, cell.1 as f64 + 0.1, cell.2 as f64 + 0.5));
        s.frames(4);
        assert_eq!(s.aimed().map(|(at, _)| at), Some(cell), "the crosshair is not on the form at {cell:?}");
        s.input.breaking = true;
        let gone = s.until(6.0, |s| s.block(cell) == Some(t::BLOCK_AIR));
        s.input.breaking = false;
        assert!(gone, "a hand never snapped off the form at {cell:?}");
    }
    s.pick_up_round(3.5);
    assert!(
        s.until(3.0, |s| s.inventory.count(t::BLOCK_CALCITE) == 2),
        "two forms broken and {} calcite in the pack",
        s.inventory.count(t::BLOCK_CALCITE)
    );
    assert_eq!(s.inventory.count(t::BLOCK_PEBBLE), 0, "dripstone still breaks into rubble");

    // ---- the kiln: a piece of calcite and charcoal, struck alight ----
    s.give(t::BLOCK_KILN, 1);
    s.give(t::BLOCK_COAL, 6);
    s.give(t::BLOCK_FLINT, 1);
    s.give(t::BLOCK_PEBBLE, 1);
    s.seconds(0.3);
    let kiln = (x0 - 2, g + 1, z + 2);
    s.select(t::BLOCK_KILN);
    s.look_at_face((kiln.0, g, kiln.2), (0, 1, 0));
    s.use_aimed();
    assert!(s.until(3.0, |s| s.block(kiln).map(t::block_kind) == Some(t::BLOCK_KILN)), "the kiln was not set down");
    s.select(t::BLOCK_PEBBLE);
    s.look_at_face(kiln, (1, 0, 0));
    s.use_aimed();
    assert!(s.until(3.0, |s| s.chest_screen.is_open()), "the kiln never opened");
    // One piece in the tray: the recipe is one calcite, and a stack of two
    // would be two batches -- the count asked of the tray below is one's.
    let mut inputs = INPUT_SLOTS;
    load_hearth(&mut s, t::BLOCK_CALCITE, inputs.next().expect("a free input square"));
    load_hearth(&mut s, t::BLOCK_COAL, FUEL_SLOT);
    s.close_screens();
    s.select(t::BLOCK_FLINT);
    s.look_at_face(kiln, (1, 0, 0));
    s.use_aimed();
    assert!(
        s.until(3.0, |s| s.block(kiln).map(t::block_kind) == Some(t::BLOCK_KILN_LIT)),
        "flint struck on a loaded kiln did not light it: {:?}",
        s.heard.iter().rev().take(4).collect::<Vec<_>>()
    );
    s.select(t::BLOCK_PEBBLE);
    s.look_at_face(kiln, (1, 0, 0));
    s.use_aimed();
    assert!(s.until(3.0, |s| s.chest_screen.is_open()), "the lit kiln never opened");
    let lime = |s: &Scenario| {
        OUTPUT_SLOTS
            .clone()
            .filter(|&slot| last_contents(s).block_in(slot).map(t::block_kind) == Some(t::BLOCK_QUICKLIME))
            .map(|slot| last_contents(s).count_in(slot))
            .sum::<u32>()
    };
    let burnt = s.until(240.0, |s| lime(s) >= 3);
    assert!(burnt, "four minutes of a lit kiln and {} quicklime from a piece of calcite: {:?}", lime(&s), last_contents(&s));
    assert!(lime(&s) % 3 == 0, "a piece of calcite burnt to {} quicklime, not three a piece", lime(&s));
    s.shot("caves/calcite-burnt");
    no_corrections(&s);
}

#[test]
fn peat_set_down_with_shift_lies_on_the_grass_and_dries_in_the_sun() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.server().console_command("/weather clear");
    s.stand_at(feet_on(x0, z));
    s.give(t::BLOCK_PEAT, 2);
    s.select(t::BLOCK_PEAT);
    let ground = (x0 + 2, GROUND, z);
    let lying = (x0 + 2, GROUND + 1, z);
    s.look_at_face(ground, (0, 1, 0));
    s.hold(Action::Sprint);
    s.use_aimed();
    s.release(Action::Sprint);
    let laid = s.until(3.0, |s| {
        s.chunks.set_down_items().any(|(cell, _, item)| cell == lying && t::block_kind(item) == t::BLOCK_PEAT)
    });
    assert!(laid, "the sod was not set down: {:?}", s.block(lying).map(t::block_name));
    assert!(
        s.block(lying).is_some_and(t::is_set_down),
        "a sod set down with the modifier was built as a block"
    );
    // A breath short of dry; the sun does the rest on the ordinary step.
    s.server().set_peat_progress(lying, 0.999);
    let dried = s.until(8.0, |s| {
        s.chunks.set_down_items().any(|(cell, _, item)| cell == lying && t::block_kind(item) == t::BLOCK_DRIED_PEAT)
    });
    assert!(dried, "the sod never dried in the noon sun");
    no_corrections(&s);
}

#[test]
fn a_wet_pot_set_down_in_the_sun_is_drawn_wet_then_leather_hard_then_bone_dry() {
    use primitive_shared::clay::{dryness, Dryness};
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.server().console_command("/weather clear");
    s.stand_at(feet_on(x0, z));
    // Off the hands: the plain id is a wet pot.
    s.give(t::BLOCK_JUG_RAW, 1);
    s.select(t::BLOCK_JUG_RAW);
    let ground = (x0 + 2, GROUND, z);
    let lying = (x0 + 2, GROUND + 1, z);
    s.look_at_face(ground, (0, 1, 0));
    s.hold(Action::Sprint);
    s.use_aimed();
    s.release(Action::Sprint);
    let pot_is = |s: &Scenario, stage: Dryness| {
        s.chunks
            .set_down_items()
            .any(|(cell, _, item)| cell == lying && t::block_kind(item) == t::BLOCK_JUG_RAW && dryness(item) == stage)
    };
    assert!(s.until(3.0, |s| pot_is(s, Dryness::Wet)), "the wet jug was not set down: {:?}", s.block(lying).map(t::block_name));
    // A breath short of each stage; the noon sun does the rest on the
    // ordinary step, and every client near is told what is lying there.
    s.server().set_peat_progress(lying, 0.499);
    assert!(s.until(8.0, |s| pot_is(s, Dryness::LeatherHard)), "the jug never turned leather-hard in the sun");
    s.server().set_peat_progress(lying, 0.999);
    assert!(s.until(8.0, |s| pot_is(s, Dryness::BoneDry)), "the jug never dried through in the sun");
    no_corrections(&s);
}

#[test]
fn a_player_who_dies_in_a_rucksack_finds_everything_in_the_corpse() {
    use primitive_shared::inventory::SLOTS;
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    s.give(t::BLOCK_RUCKSACK, 1);
    let slot = (0..SLOTS).find(|&i| s.inventory.block_in(i) == Some(t::BLOCK_RUCKSACK)).expect("rucksack");
    s.send(ClientMessage::Equip { slot: slot as u8 });
    assert!(
        s.until(3.0, |s| s.inventory.backpack_open()),
        "the rucksack went on and opened no squares"
    );
    // More kinds than the pack has squares, so the rucksack's own squares
    // are used too.
    let kinds: Vec<t::BlockId> = t::PLACEABLE_BLOCKS
        .iter()
        .copied()
        .filter(|&b| t::block_kind(b) == b && b != t::BLOCK_AIR && !t::is_liquid(b))
        .take(SLOTS + 4)
        .collect();
    for &kind in &kinds {
        assert_eq!(s.server().give(kind, 1), 0, "{} did not fit", t::block_name(kind));
    }
    assert!(
        s.until(3.0, |s| kinds.iter().all(|&k| s.inventory.count(k) >= 1)),
        "the pack never showed everything given"
    );
    let carried: Vec<(t::BlockId, u32)> = kinds.iter().map(|&k| (k, s.inventory.count(k))).collect();

    // A fall that kills: forty blocks, the real way down.
    let fall_x = x0 + 3;
    s.stand_at((fall_x as f64 + 0.5, (GROUND + 45) as f64, z as f64 + 0.5));
    assert!(s.until(10.0, |s| s.dead.is_some()), "a forty-block fall did not kill: health {}", s.health);
    s.send(ClientMessage::Respawn);
    assert!(s.until(5.0, |s| s.dead.is_none()), "never respawned");
    s.stand_at(feet_on(x0, z));

    let corpse = (fall_x - 3..=fall_x + 3)
        .flat_map(|x| (z - 3..=z + 3).flat_map(move |z| (GROUND..GROUND + 4).map(move |y| (x, y, z))))
        .find(|&c| s.block(c).is_some_and(|b| t::block_kind(b) == t::BLOCK_CORPSE))
        .expect("no corpse near where the player fell");
    s.stand_at(feet_on(corpse.0 - 2, corpse.2));
    s.look_at_face(corpse, (-1, 0, 0));
    s.use_aimed();
    assert!(s.until(3.0, |s| s.chest_screen.is_open()), "the corpse never opened");
    let contents = s
        .heard
        .iter()
        .rev()
        .find_map(|m| match m {
            ServerMessage::ChestState { inventory, .. } => Some(inventory.clone()),
            _ => None,
        })
        .expect("no contents");
    for (kind, count) in carried {
        assert_eq!(contents.count(kind), count, "{} was lost with the body", t::block_name(kind));
    }
    assert_eq!(contents.count(t::BLOCK_RUCKSACK), 1, "the rucksack itself was lost with the body");
    no_corrections(&s);
}

// ---------------------------------------------------------------- shelter

/// The last thing the server said about the smoke at the player's eyes.
fn last_smoke(s: &Scenario) -> f32 {
    s.heard
        .iter()
        .rev()
        .find_map(|m| match m {
            ServerMessage::Smoke { thickness } => Some(*thickness),
            _ => None,
        })
        .unwrap_or(0.0)
}

/// ...and about the place they stand in.
fn last_shelter(s: &Scenario) -> Option<primitive_shared::shelter::Reading> {
    s.heard.iter().rev().find_map(|m| match m {
        ServerMessage::Shelter { reading } => Some(*reading),
        _ => None,
    })
}

/// A shut stone hut, inside `x..=x+3` by `z..=z+3` and three high, with a
/// lit campfire in the corner at `(x, z)`; with a smoke hole straight over
/// the fire if asked. Returns the fire's cell.
fn stone_hut_with_a_fire(s: &mut Scenario, x: i32, z: i32, smoke_hole: bool) -> (i32, i32, i32) {
    let floor = GROUND + 1;
    s.fill((x - 1, floor, z - 1), (x + 4, floor + 3, z + 4), t::BLOCK_STONE);
    s.fill((x, floor, z), (x + 3, floor + 2, z + 3), t::BLOCK_AIR);
    if smoke_hole {
        s.build(&[((x, floor + 3, z), t::BLOCK_AIR)]);
    }
    // Straight to the server rather than through `build`: a lit fire is
    // the fire map's from the moment it lands, and the block the client is
    // told about is not bound to be the one that was placed.
    let fire = (x, floor, z);
    s.server().place_block(fire.0, fire.1, fire.2, t::BLOCK_CAMPFIRE_LIT);
    s.seconds(0.5);
    fire
}

#[test]
fn a_hut_with_a_fire_and_no_smoke_hole_fills_with_smoke_and_with_one_it_clears_but_is_cooler() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.server().console_command("/weather clear");
    // Out in the field first, so the client has the chunks the huts go in.
    s.stand_at(feet_on(x0 - 3, z));
    let shut = stone_hut_with_a_fire(&mut s, x0, z, false);
    let holed = stone_hut_with_a_fire(&mut s, x0 + 7, z, true);
    let chokes = primitive_shared::wildfire::SMOKE_CHOKES;

    // In the shut hut, in the corner away from the fire. The smoke is set
    // a breath from full rather than waited for (`Server::set_smoke`): what
    // is under test is whether the room lets it go.
    s.stand_at(feet_on(x0 + 3, z + 3));
    s.server().set_smoke(shut, 0.95);
    s.seconds(6.0);
    let in_the_shut = last_smoke(&s);
    assert!(in_the_shut >= chokes, "a hut with no way out for the smoke held only {in_the_shut}");
    let warm = last_shelter(&s).expect("the page was never told about the place");
    assert!(warm.indoors, "a shut stone hut was not a room");
    assert!(!warm.roof_open);

    // The same hut with a hole over the hearth.
    s.stand_at(feet_on(x0 + 7 + 3, z + 3));
    s.server().set_smoke(holed, 0.95);
    let cleared = s.until(20.0, |s| last_smoke(s) < chokes);
    assert!(cleared, "the smoke hole never cleared the room: still {}", last_smoke(&s));
    s.seconds(1.0);
    let cooler = last_shelter(&s).expect("the page was never told about the second hut");
    assert!(cooler.indoors, "a smoke hole unmade the hut");
    assert!(cooler.roof_open, "the page was not told the heat goes up the hole");
    assert!(
        cooler.air_c < warm.air_c - 2.0,
        "the smoke hole cost no warmth: {} under it, {} in the shut hut",
        cooler.air_c,
        warm.air_c
    );
    no_corrections(&s);
}

#[test]
fn a_cairn_piled_on_the_meadow_asks_its_name_and_is_on_the_map_over_the_grass() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    s.give(t::BLOCK_CAIRN, 1);
    s.select(t::BLOCK_CAIRN);
    let ground = (x0 + 2, GROUND, z);
    let cairn = (x0 + 2, GROUND + 1, z);
    s.look_at_face(ground, (0, 1, 0));
    s.use_aimed();
    assert!(
        s.until(3.0, |s| s.block(cairn).is_some_and(|b| t::block_kind(b) == t::BLOCK_CAIRN)),
        "the cairn never went up: {:?}",
        s.block(cairn).map(t::block_name)
    );
    // The name is asked for once, when the server has agreed -- this is
    // what opens the chat box in the frame.
    assert_eq!(s.mining.take_piled_cairn(), Some(cairn), "the piled cairn did not ask for a name");
    assert_eq!(s.mining.take_piled_cairn(), None, "the name was asked for twice");
    // Drawn as tall as the box the feet stand on.
    let (lo, hi) = s.drawn_bounds(cairn, cairn).expect("the cairn is not drawn");
    assert!((hi[1] - lo[1] - 0.75).abs() < 0.05, "the cairn is drawn {} tall and stands 0.75", hi[1] - lo[1]);
    // The map, surveyed from the chunks this client holds, draws the
    // meadow under it rather than a patch of building -- and draws it only
    // because the player walked there, which is the trail's rule.
    let mut map = crate::logic::map::ExploredMap::default();
    map.note_edit(cairn.0, cairn.2);
    map.catch_up(&s.chunks, std::time::Duration::from_secs(1));
    assert_eq!(map.at(cairn.0, cairn.2), None, "a chunk that was streamed was drawn unwalked");
    map.pretend_walked(Vec::new());
    assert_eq!(map.at(cairn.0, cairn.2).map(|(g, _)| g), Some(crate::logic::map::Ground::Grass));
    s.shot("cairn");
    no_corrections(&s);
}

/// **A granite cairn goes up on the meadow, a second will not go up on it,
/// and the first comes apart into granite pebbles** -- the owner's «ставить
/// можно только на твердую поверхность а не на друг друга и сделай из
/// разных пород», played through the frame's own gestures, the server
/// deciding each.
#[test]
fn a_granite_cairn_stands_on_the_meadow_refuses_a_second_on_top_and_comes_apart_into_granite_pebbles() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    let granite = primitive_shared::ground::ROCKS.iter().position(|r| r.pebble == t::BLOCK_GRANITE_PEBBLE).unwrap();
    let granite_cairn = primitive_shared::campfire::in_rock(t::BLOCK_CAIRN, granite);
    s.give(granite_cairn, 2);
    s.select(granite_cairn);
    let ground = (x0 + 2, GROUND, z);
    let cairn = (x0 + 2, GROUND + 1, z);
    s.look_at_face(ground, (0, 1, 0));
    s.use_aimed();
    assert!(s.until(3.0, |s| s.block(cairn) == Some(granite_cairn)), "the granite cairn never went up: {:?}", s.block(cairn));
    let _ = s.mining.take_piled_cairn();
    // On top of it: the top face of the cairn, aimed and used.
    let over = (cairn.0, cairn.1 + 1, cairn.2);
    s.look_at_face(cairn, (0, 1, 0));
    s.use_aimed();
    s.seconds(1.5);
    assert!(s.block(over).is_none_or(|b| t::block_kind(b) != t::BLOCK_CAIRN), "a cairn went up on top of a cairn");
    assert_eq!(s.inventory.count(granite_cairn), 1, "the refused cairn left the hand");
    // Taken apart by hand: six granite pebbles in the pack, none common.
    let pebbles = |s: &Scenario| s.inventory.count(t::BLOCK_GRANITE_PEBBLE);
    // At the bottom stone: the heap is three quarters of a cell tall, and a
    // look at the cell's top goes over it.
    s.look_at(DVec3::new(cairn.0 as f64 + 0.5, cairn.1 as f64 + 0.2, cairn.2 as f64 + 0.5));
    s.input.breaking = true;
    let gone = s.until(5.0, |s| s.block(cairn).is_none_or(|b| t::block_kind(b) != t::BLOCK_CAIRN));
    s.input.breaking = false;
    assert!(gone, "the cairn would not come apart");
    s.seconds(1.0);
    let lying: Vec<_> = s
        .in_view
        .iter()
        .filter_map(|e| match e.kind {
            primitive_shared::protocol::EntityKind::Item { block, .. } => Some((block, DVec3::new(e.x, e.y, e.z))),
            _ => None,
        })
        .collect();
    println!("[cairn] lying where it stood: {:?}", lying.iter().map(|(b, _)| t::block_name(*b)).collect::<Vec<_>>());
    for (_, at) in lying {
        s.pick_up_at(at);
        s.seconds(0.3);
    }
    assert!(s.until(3.0, |s| pebbles(s) == 6), "taking the granite cairn apart gave {} granite pebbles", pebbles(&s));
    assert_eq!(s.inventory.count(t::BLOCK_PEBBLE), 0, "the granite cairn came apart into common stone");
    no_corrections(&s);
}


// ----------------------------------------------------- the road, and the map

/// Walks `blocks` east, a frame at a time, and answers where the feet ended.
fn walk_east(s: &mut Scenario, blocks: f64) -> f64 {
    let from = s.feet().x;
    s.face(0.0);
    s.hold(Action::Forward);
    let arrived = s.until(30.0, |s| s.feet().x >= from + blocks);
    s.release_all();
    s.seconds(0.2);
    assert!(arrived, "the walk stopped at {:?} short of {blocks} blocks", s.feet());
    s.feet().x
}

#[test]
fn a_map_fills_in_only_where_it_was_carried_and_stays_blank_everywhere_else() {
    // The whole of what the hide is worth. Three facts, in the order a
    // player meets them: an empty pack writes nothing down, a map in the
    // pack writes down the circle you are standing in, and the land you
    // never walked to is still blank however many chunks the client holds.
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    s.seconds(1.0);
    assert!(s.explored.surveyed() > 0, "no chunks arrived at all");
    assert!(s.explored.trail().is_empty(), "the walk was written down with no map in the pack");
    assert_eq!(s.explored.at(x0, z), None, "the map drew ground nobody had walked with a map");

    s.give(t::BLOCK_MAP, 1);
    assert!(s.until(3.0, |s| s.explored.trail().knows(x0, z)), "a map in the pack wrote nothing down");
    assert_eq!(s.explored.at(x0, z).map(|(g, _)| g), Some(crate::logic::map::Ground::Grass));
    // ...and the far side of the world is not on it, though this client
    // was certainly sent more chunks than the circle round the player.
    let far = primitive_shared::trail::SIGHT * 4;
    assert_eq!(s.explored.at(x0 + far, z), None, "a streamed chunk was drawn without being walked to");
    assert_eq!(s.explored.at(x0, z + far), None);
    no_corrections(&s);
}

#[test]
fn a_cairn_piled_with_a_map_in_the_pack_is_on_the_map_and_one_piled_without_is_not() {
    // "На карте они отмечаются, если карта в рюкзаке, когда метку
    // поставили" -- the mark follows the sheet, not the stones.
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    s.give(t::BLOCK_CAIRN, 2);
    s.select(t::BLOCK_CAIRN);

    // The first cairn, with nothing in the pack but the stones. The two
    // stand either side of the player rather than in a line: a cairn in
    // front of the next one is what the placement ray hits first, and the
    // second heap goes on top of the first.
    let bare = (x0 + 2, GROUND + 1, z + 2);
    s.look_at_face((bare.0, GROUND, bare.2), (0, 1, 0));
    s.use_aimed();
    assert!(s.until(3.0, |s| s.block(bare).is_some_and(|b| t::block_kind(b) == t::BLOCK_CAIRN)), "no cairn");
    s.seconds(0.5);
    assert!(s.explored.marks().is_empty(), "a cairn was written down by a player with no map");

    // ...and the second, with a map on them.
    s.give(t::BLOCK_MAP, 1);
    s.select(t::BLOCK_CAIRN);
    let noted = (x0 + 2, GROUND + 1, z - 2);
    s.look_at_face((noted.0, GROUND, noted.2), (0, 1, 0));
    s.use_aimed();
    assert!(s.until(3.0, |s| s.explored.marks().len() == 1), "the cairn never reached the map");
    let mark = &s.explored.marks()[0];
    assert_eq!(mark.at, noted, "the wrong cairn was written down");
    assert_eq!(mark.kind, primitive_shared::trail::MarkKind::Cairn);

    // The name the chat box asks for goes to the server and comes back.
    s.send(ClientMessage::NameMark { global_x: noted.0, global_y: noted.1, global_z: noted.2, name: "the ford".into() });
    assert!(s.until(3.0, |s| s.explored.mark_name(noted) == Some("the ford")), "the name never came back");
    no_corrections(&s);
}

#[test]
fn a_blaze_cut_into_a_trunk_holds_while_the_tree_does_and_goes_with_it() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    // A trunk of our own, two cells of it, so the mark has a tree at a
    // walker's eye height and there is something to fell.
    let trunk = (x0 + 2, GROUND + 2, z);
    s.build(&[((trunk.0, GROUND + 1, trunk.2), t::BLOCK_LOG), (trunk, t::BLOCK_LOG)]);
    s.give(t::BLOCK_FLINT_KNIFE, 1);
    s.select(t::BLOCK_FLINT_KNIFE);
    s.give(t::BLOCK_MAP, 1);
    // Through the gesture a player makes, not through the message: the
    // modifier held, a knife in hand, a right click at the trunk. Without
    // the modifier the same click taps the tree for resin instead.
    s.look_at_face(trunk, (-1, 0, 0));
    s.hold(Action::Sprint);
    s.use_aimed();
    s.release(Action::Sprint);

    let cut = (trunk.0 - 1, trunk.1, trunk.2);
    assert!(
        s.until(3.0, |s| s.block(cut).is_some_and(|b| t::block_kind(b) == t::BLOCK_BLAZE)),
        "the knife left no mark: {:?}",
        s.block(cut).map(t::block_name)
    );
    assert!(s.until(3.0, |s| s.explored.marks().iter().any(|m| m.at == cut)), "the blaze never reached the map");
    assert_eq!(s.explored.marks()[0].kind, primitive_shared::trail::MarkKind::Blaze);
    // It is drawn against the bark rather than filling its cell: a mark
    // you can walk through, on the tree's side.
    let (lo, hi) = s.drawn_bounds(cut, cut).expect("the blaze is not drawn");
    assert!(hi[0] - lo[0] < 0.2, "the blaze is {} thick and should be a shaving", hi[0] - lo[0]);
    assert!(hi[1] - lo[1] > 0.3, "the blaze is {} tall and should be a forearm", hi[1] - lo[1]);

    // The tree goes and the mark goes with it: the blaze is held by the
    // cell beside it (`types::support_at`), so felling the trunk takes it
    // down as it takes down a bracket fungus. Through a real break, not
    // the stage-setting `build`, because what is being asserted is the
    // server's collapse and `build` writes cells behind its back.
    s.give(t::BLOCK_COPPER_AXE, 1);
    s.select(t::BLOCK_COPPER_AXE);
    s.send(ClientMessage::SetBlock { global_x: trunk.0, global_y: trunk.1, global_z: trunk.2, block_id: t::BLOCK_AIR });
    assert!(
        s.until(5.0, |s| s.block(cut).is_some_and(t::is_air)),
        "the blaze outlived its tree: {:?}",
        s.block(cut).map(t::block_name)
    );
    // ...and the client, seeing the empty cell on its next survey, tells
    // the server to rub the mark off the paper.
    assert!(s.until(5.0, |s| s.explored.marks().is_empty()), "the mark outlived the blaze");
    no_corrections(&s);
}

#[test]
fn a_player_walks_out_leaves_a_cairn_comes_back_and_the_map_shows_the_way_they_went() {
    // The scenario the whole feature is for: tin is three hundred blocks
    // away and there is nowhere to write the road down. So: carry the
    // hide out, pile a cairn at the far end, walk home, and check that
    // what is on the paper is the corridor that was walked -- with the
    // mark on it, and with the land either side of it still dark.
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    s.give(t::BLOCK_MAP, 1);
    s.give(t::BLOCK_CAIRN, 1);
    s.seconds(0.5);

    let out = walk_east(&mut s, 40.0);
    let far = out.floor() as i32;
    s.select(t::BLOCK_CAIRN);
    let cairn = (far + 2, GROUND + 1, z);
    s.look_at_face((cairn.0, GROUND, cairn.2), (0, 1, 0));
    s.use_aimed();
    assert!(s.until(3.0, |s| s.explored.marks().iter().any(|m| m.at == cairn)), "the cairn is not on the map");

    // Home again, the way they came.
    s.face(std::f32::consts::PI);
    s.hold(Action::Forward);
    let home = s.until(30.0, |s| s.feet().x <= x0 as f64 + 1.0);
    s.release_all();
    s.seconds(0.5);
    assert!(home, "the walk home stopped at {:?}", s.feet());

    // **The road is on the paper, end to end.** Every eight blocks of it,
    // because eight blocks is the record's own cell (`trail::CELL`) and a
    // road with a hole in it is a road you cannot follow.
    for x in (x0..=cairn.0).step_by(primitive_shared::trail::CELL as usize) {
        assert!(s.explored.at(x, z).is_some(), "the map has a hole in the road at x={x}");
    }
    assert!(s.explored.marks().iter().any(|m| m.at == cairn), "the mark went missing on the way home");
    // ...and what was never walked to is still dark, on both sides of it.
    let aside = primitive_shared::trail::SIGHT * 3;
    assert_eq!(s.explored.at(x0 + 20, z + aside), None, "the map filled in country nobody crossed");
    assert_eq!(s.explored.at(x0 + 20, z - aside), None);
    no_corrections(&s);
}

#[test]
fn a_mark_written_down_is_still_there_when_the_player_comes_back_next_evening() {
    // A rejoin, which is what a player actually does: the trail and the
    // marks are in the profile (`profiles::Profile::trail`), so they come
    // back with the player and not with the machine they played on.
    let host = Scenario::new();
    let (x0, z) = FIELD;
    let cairn = (x0 + 2, GROUND + 1, z);
    {
        let mut walker = host.join("walker");
        walker.stand_at(feet_on(x0, z));
        walker.give(t::BLOCK_MAP, 1);
        walker.give(t::BLOCK_CAIRN, 1);
        walker.select(t::BLOCK_CAIRN);
        walker.look_at_face((cairn.0, GROUND, cairn.2), (0, 1, 0));
        walker.use_aimed();
        assert!(walker.until(3.0, |s| s.explored.marks().iter().any(|m| m.at == cairn)), "no mark to keep");
        walker.send(ClientMessage::NameMark { global_x: cairn.0, global_y: cairn.1, global_z: cairn.2, name: "camp".into() });
        assert!(walker.until(3.0, |s| s.explored.mark_name(cairn) == Some("camp")));
        no_corrections(&walker);
    }
    // ...and back the next evening, under the same name.
    let mut again = host.join("walker");
    assert!(again.until(5.0, |s| !s.explored.trail().is_empty()), "the walk did not come back");
    assert_eq!(again.explored.mark_name(cairn), Some("camp"), "the mark did not survive the rejoin");
    assert!(again.explored.trail().knows(x0, z), "the ground walked yesterday came back blank");
    no_corrections(&again);
}

// ---------------------------------------------------------------- container screens

/// The pack square holding `block`, as the screen's hit test finds it.
pub(super) fn pack_square(s: &Scenario, block: t::BlockId) -> (f32, f32) {
    let slot = (0..crate::logic::inventory::SLOTS)
        .find(|&slot| s.inventory.block_in(slot).is_some_and(|b| t::block_kind(b) == t::block_kind(block)))
        .unwrap_or_else(|| panic!("no {} in the pack", t::block_name(block)));
    let rect = crate::ui::chest_screen::slot_rect(primitive_shared::protocol::Side::Pack, slot);
    (rect.centre_x(), rect.centre_y())
}

pub(super) fn centre(rect: crate::ui::widgets::Rect) -> (f32, f32) {
    (rect.centre_x(), rect.centre_y())
}

/// What the last `ChestState` a client was sent says is in the container.
pub(super) fn last_contents(s: &Scenario) -> primitive_shared::inventory::Inventory {
    s.heard
        .iter()
        .rev()
        .find_map(|m| match m {
            ServerMessage::ChestState { inventory, .. } => Some(inventory.clone()),
            _ => None,
        })
        .expect("never told what is in the container")
}

// ---------------------------------------------------------------- building

/// Right-clicks `times` times to lay on `built`, waiting after each click
/// until the cell has changed -- one stage a click, the way a player lays a
/// wall. Aimed at the top of what stands there if anything does, and at the
/// top of `under` if nothing does: the gesture a player makes either way.
fn lay_on(s: &mut Scenario, under: (i32, i32, i32), built: (i32, i32, i32), times: usize) -> Vec<t::BlockId> {
    let mut seen = Vec::new();
    for _ in 0..times {
        let before = s.block(built);
        let top = s.drawn_bounds(built, built).map_or(0.0, |(_, hi)| f64::from(hi[1]) - built.1 as f64);
        if top > 0.0 {
            s.look_at(glam::DVec3::new(built.0 as f64 + 0.5, built.1 as f64 + top - 0.05, built.2 as f64 + 0.5));
        } else {
            s.look_at_face(under, (0, 1, 0));
        }
        s.use_aimed();
        let changed = s.until(3.0, |s| s.block(built) != before);
        assert!(changed, "a click did not lay anything on {:?}", before.map(t::block_name));
        seen.push(s.block(built).unwrap_or(t::BLOCK_AIR));
    }
    seen
}

#[test]
fn earth_dug_out_comes_as_four_handfuls_and_four_handfuls_heap_back_into_the_hole() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let cell = (x0 + 1, GROUND, z);
    s.stand_at(feet_on(x0, z));
    s.look_at_face(cell, (0, 1, 0));
    // The grass first, and that is one press (`Mining::update`); then the
    // sod and the earth under it, held.
    s.input.breaking = true;
    let mown = s.until(5.0, |s| s.block(cell).is_some_and(primitive_shared::garden::is_mown));
    assert!(mown, "the first press never mowed the turf: {:?}", s.block(cell).map(t::block_name));
    s.input.breaking = false;
    s.frame();
    s.input.breaking = true;
    let dug = s.until(40.0, |s| s.block(cell) == Some(t::BLOCK_AIR));
    s.input.breaking = false;
    assert!(dug, "the dig never finished: {:?}", s.block(cell).map(t::block_name));
    // ...and what came off it, bent down for: nothing is walked up.
    s.seconds(0.6);
    s.pick_up_round(3.5);
    let got = s.until(5.0, |s| s.inventory.count(t::BLOCK_HANDFUL_EARTH) >= 4);
    assert!(got, "a cell of earth gave {} handfuls", s.inventory.count(t::BLOCK_HANDFUL_EARTH));
    assert_eq!(s.inventory.count(t::BLOCK_DIRT), 0, "the whole block came out as well as its handfuls");

    // ...and back, a quarter a click, on the floor of the hole.
    s.select(t::BLOCK_HANDFUL_EARTH);
    let under = (cell.0, cell.1 - 1, cell.2);
    let stages = lay_on(&mut s, under, cell, 4);
    assert_eq!(stages.last().copied(), Some(t::BLOCK_DIRT), "four handfuls heaped into {stages:?}");
    assert!(primitive_shared::dig::is_dug(stages[0]), "the first handful was not a quarter of a cell");
    assert_eq!(s.inventory.count(t::BLOCK_HANDFUL_EARTH), 0);
    no_corrections(&s);
}

#[test]
fn a_brick_wall_is_laid_course_by_course_in_mortar_and_stands_as_high_as_it_is_drawn() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    s.give(t::BLOCK_BRICK, 4);
    s.give(t::BLOCK_MORTAR, 4);
    s.select(t::BLOCK_BRICK);
    let ground = (x0 + 2, GROUND, z);
    let wall = (x0 + 2, GROUND + 1, z);
    let stages = lay_on(&mut s, ground, wall, 2);
    let names: Vec<&str> = stages.iter().map(|&b| t::block_name(b)).collect();
    assert_eq!(t::block_kind(stages[1]), t::BLOCK_BRICK_COURSES, "{names:?}");
    // The top of what is drawn: a box as wide as its cell has its sides on
    // the cell's walls, which `drawn_bounds` leaves out, so its top is what
    // says how high it stands.
    let (_, hi) = s.drawn_bounds(wall, wall).expect("two courses are not drawn");
    assert!((hi[1] - wall.1 as f32 - 0.5).abs() < 0.05, "two courses are drawn {} high", hi[1] - wall.1 as f32);
    assert!(s.physics_solid(wall), "the courses are drawn and walked through");
    s.shot("brick courses");
    lay_on(&mut s, ground, wall, 2);
    assert_eq!(s.block(wall), Some(t::BLOCK_BRICKS), "four mortared courses are not brickwork");
    assert_eq!(s.inventory.count(t::BLOCK_MORTAR), 0, "a course went on without its trowel");
    assert_eq!(s.inventory.count(t::BLOCK_BRICK), 0);
    no_corrections(&s);
}

#[test]
fn a_cob_lift_is_refused_on_a_wet_one_and_the_wall_waits_as_it_was_left() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    s.give(t::BLOCK_COB, 2);
    s.select(t::BLOCK_COB);
    let ground = (x0 + 2, GROUND, z - 1);
    let wall = (x0 + 2, GROUND + 1, z - 1);
    let first = lay_on(&mut s, ground, wall, 1)[0];
    assert!(primitive_shared::build::is_wet(first), "a fresh lift of cob is not wet");
    let (_, hi) = s.drawn_bounds(wall, wall).expect("the lift is not drawn");
    assert!((hi[1] - wall.1 as f32 - 0.25).abs() < 0.05, "one lift is drawn {} high", hi[1] - wall.1 as f32);
    s.look_at(glam::DVec3::new(wall.0 as f64 + 0.5, wall.1 as f64 + 0.2, wall.2 as f64 + 0.5));
    s.use_aimed();
    let told = s.until(3.0, |s| s.heard_any(|m| matches!(m, ServerMessage::Notice { what: primitive_shared::notice::Notice::LiftStillWet })));
    assert!(told, "a lift went onto a wet one without a word");
    assert_eq!(s.block(wall), Some(first), "the wet lift changed under a refused one");
    assert_eq!(s.inventory.count(t::BLOCK_COB), 1, "the refused lump was spent");
    no_corrections(&s);
}

/// **A course is paid from the pack, not only from the square in the hand.**
/// A dry stone course takes two stones; with the last one in the hand and a
/// stack of them beside it, the server said "you are not carrying enough of
/// that" to a player carrying a hundred and twenty-nine.
#[test]
fn a_course_of_dry_stone_is_laid_with_one_stone_in_the_hand_and_the_rest_in_the_pack() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let stone = t::BLOCK_GRANITE_PEBBLE;
    s.stand_at(feet_on(x0, z));
    let ground = (x0 + 2, GROUND, z + 1);
    let wall = (x0 + 2, GROUND + 1, z + 1);
    let first = primitive_shared::build::lay(stone, stone, false, t::BLOCK_STONE, false).expect("a footing").result;
    s.build(&[(wall, first)]);
    assert!(s.until(3.0, |s| s.block(wall) == Some(first)), "the first course never arrived");
    // A full stack and one more: the one is a square of its own.
    let limit = t::stack_limit(stone);
    s.give(stone, limit + 1);
    let single = (0..crate::logic::inventory::HOTBAR_SLOTS)
        .find(|&slot| s.inventory.block_in(slot) == Some(stone) && s.inventory.count_in(slot) == 1)
        .expect("no square with a single stone");
    s.input.hotbar_slot = single;
    s.send(ClientMessage::SelectSlot { slot: single as u8 });
    s.frames(3);
    let laid = lay_on(&mut s, ground, wall, 1)[0];
    assert_eq!(primitive_shared::build::courses(laid), 2, "{}", t::block_name(laid));
    assert!(s.until(3.0, |s| s.inventory.count(stone) == limit - 1), "the course cost {} stones", limit + 1 - s.inventory.count(stone));
    no_corrections(&s);
}

// ---------------------------------------------------------------- horses

/// A broken horse with a saddle on, standing on the field two blocks along
/// from where the player stands, facing along the strip.
pub(super) fn saddled_horse(s: &mut Scenario, x: i32, z: i32, bags: bool) -> primitive_shared::protocol::EntityId {
    use primitive_shared::husbandry::Keeping;
    let at = ((x + 2) as f32 + 0.5, (GROUND + 1) as f32, z as f32 + 0.5);
    let horse = s.server().spawn_animal(primitive_shared::animals::Species::Horse, at).expect("no room for a horse");
    let keep = Keeping { trust: 1.0, tame: true, home: Some(at), hunger: 0.0, well_fed: 1.0, ..Keeping::wild() };
    let gear = primitive_shared::horse::Gear {
        saddle: true,
        bags: bags.then(primitive_shared::inventory::Inventory::new),
        rides: 0,
    };
    s.server().keep_animal(horse, keep, Some(gear));
    s.server().face_animal(horse, 0.0);
    let seen = s.until(3.0, |s| s.entities.contains_key(&horse));
    assert!(seen, "the horse never reached the client");
    horse
}

/// Where the ridden horse is and what the server said about it, for a
/// failure message.
pub(super) fn horse_story(s: &Scenario) -> String {
    format!(
        "horse at {:?} doing {:?} with {:?} wind, player at {:?}, corrections {:?}, said {:?}",
        s.horseback.as_ref().map(|h| h.feet()),
        s.horseback.as_ref().map(|h| h.body.speed()),
        s.horseback.as_ref().map(|h| h.body.wind),
        s.feet(),
        s.corrections,
        s.heard
            .iter()
            .filter(|m| matches!(m, ServerMessage::Chat { .. } | ServerMessage::Error(_) | ServerMessage::Notice { .. } | ServerMessage::Mounted { horse: None, .. }))
            .collect::<Vec<_>>()
    )
}

/// Gets on `horse` the way the click does, and waits until the client is
/// riding it.
pub(super) fn mount(s: &mut Scenario, horse: primitive_shared::protocol::EntityId) {
    s.send(ClientMessage::Mount { horse });
    let on = s.until(3.0, |s| s.horseback.as_ref().is_some_and(|h| h.horse == horse));
    assert!(on, "never got on the horse: {:?}", s.heard.iter().rev().take(4).collect::<Vec<_>>());
    // The horse turned to look along the strip, the way a rider turns it.
    s.face(0.0);
    s.seconds(0.3);
}

#[test]
fn a_rider_gallops_a_saddled_horse_past_any_sprint_and_the_anticheat_never_corrects_them() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    let horse = saddled_horse(&mut s, x0, z, false);
    mount(&mut s, horse);
    assert_eq!(s.server().player_riding(), Some(horse), "the server does not have the player on the horse");
    let start = s.feet();
    s.hold(Action::Forward);
    s.hold(Action::Sprint);
    let mut top = 0.0f32;
    for _ in 0..(6.0 / FRAME) as usize {
        s.frame();
        top = top.max(s.horseback.as_ref().expect("fell off").body.speed());
    }
    s.release_all();
    let covered = (s.feet() - start).length();
    // A sprinting player covers 6.45 a second. Six seconds of a gallop from
    // a standstill -- nearly four of them getting up to it, a gait at a time
    // (`horse::gait_acceleration`) -- is past what the same six seconds on
    // foot could be, and the pace at the end is half as fast again as the
    // sprint.
    let sprint = f64::from(primitive_shared::animals::NOMINAL_SPRINT_SPEED);
    assert!(covered > sprint * 6.0 * 1.1, "six seconds of gallop covered {covered:.1} blocks");
    assert!(f64::from(top) > sprint * 1.5, "a gallop under a rider was {top:.1} blocks a second: {}", horse_story(&s));
    // The server's horse is where the client rode it, give or take a round trip.
    s.seconds(1.5);
    let server = s.server().animal_position(horse).expect("the horse is gone");
    let client = s.horseback.as_ref().expect("fell off").feet();
    let apart = (client.x - f64::from(server.0)).hypot(client.z - f64::from(server.2));
    assert!(apart < 1.0, "the client's horse stopped {apart:.2} blocks from the server's");
    s.shot("horse_galloped");
    no_corrections(&s);
}

/// The first-person body as this frame would draw it, in world blocks.
pub(super) fn own_body_corners(s: &Scenario) -> Vec<glam::Vec3> {
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    s.own_body.build_into(glam::Vec3::ZERO, &primitive_shared::lighting::LightMap::new(), &mut vertices, &mut indices);
    vertices.iter().map(|v| glam::Vec3::from(v.position)).collect()
}

/// «Сделай так, чтобы было видно тело от первого лица». Against the real
/// server, so the posture and the clothes are the ones the snapshot tells
/// everybody else: a walker looking down has their soles on the grass under
/// them, and the same player in the saddle has a leg down each side of the
/// horse -- and never, in either, a box above the eye.
#[test]
fn looking_down_a_walker_sees_their_feet_and_a_rider_sees_a_leg_each_side_of_the_horse() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    s.camera.pitch = -1.4;
    s.seconds(0.5);
    let walker = own_body_corners(&s);
    assert!(!walker.is_empty(), "no body under the eye on foot");
    let eye = s.camera.position.as_vec3();
    let soles = walker.iter().map(|v| v.y).fold(f32::MAX, f32::min);
    assert!((soles - s.feet().y as f32).abs() < 0.05, "the walker's soles are at {soles}, their feet at {}", s.feet().y);
    assert!(walker.iter().all(|v| v.y < eye.y - 0.09), "a box of the walker's body is at the eye");

    let horse = saddled_horse(&mut s, x0, z, false);
    mount(&mut s, horse);
    s.camera.pitch = -1.4;
    s.seconds(0.6);
    let pose = s.own_body.pose().copied().expect("no body in the saddle");
    assert_eq!(pose.posture, primitive_shared::protocol::Posture::Mounted, "the snapshot never put the player in the saddle");
    let horseback = s.horseback.as_ref().expect("fell off");
    assert!((pose.yaw - horseback.body.yaw).abs() < 1e-4, "the rider faces {} on a horse facing {}", pose.yaw, horseback.body.yaw);
    // Across the horse, from its middle: a leg is a box whose lowest corner
    // hangs below the saddle, and there must be one either side.
    let middle = horseback.feet().as_vec3();
    let across = glam::Vec3::new(-horseback.body.yaw.sin(), 0.0, horseback.body.yaw.cos());
    let rider = own_body_corners(&s);
    let eye = s.camera.position.as_vec3();
    let low: Vec<f32> = rider.iter().filter(|v| v.y < eye.y - 1.0).map(|v| (*v - middle).dot(across)).collect();
    assert!(low.iter().any(|&side| side > 0.2), "no leg down the right flank: {low:?}");
    assert!(low.iter().any(|&side| side < -0.2), "no leg down the left flank: {low:?}");
    assert!(rider.iter().all(|v| v.y < eye.y - 0.09), "a box of the rider's body is at the eye");
    no_corrections(&s);
}

#[test]
fn a_horse_stops_at_a_wall_and_its_rider_gets_down_beside_it() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    // A wall three high across the strip, eight blocks on. (It was a river
    // three deep, when a horse refused deep water; it swims it now --
    // `horse_tests::a_rider_wades_a_ford_swims_a_river_...`.)
    s.fill((x0 + 10, GROUND + 1, z - 4), (x0 + 13, GROUND + 3, z + 4), t::BLOCK_COBBLESTONE);
    let horse = saddled_horse(&mut s, x0, z, false);
    mount(&mut s, horse);
    s.hold(Action::Forward);
    s.seconds(4.0);
    s.release_all();
    s.seconds(1.0);
    let feet = s.horseback.as_ref().expect("fell off").feet();
    assert!(feet.x < (x0 + 10) as f64, "the horse went through the wall: {feet:?}");
    assert!(feet.y >= (GROUND + 1) as f64 - 0.01, "the horse is in the ground: {feet:?}");
    // Down, with the rein key, standing.
    s.hold(Action::Rein);
    s.frames(2);
    s.release(Action::Rein);
    let down = s.until(3.0, |s| s.horseback.is_none() && s.server().player_riding().is_none());
    assert!(down, "the rein key did not get the rider down");
    s.seconds(1.0);
    assert!(s.player.grounded, "got down into the air");
    let from_horse = (s.feet().x - feet.x).hypot(s.feet().z - feet.z);
    assert!(from_horse > 0.6 && from_horse < 2.0, "got down {from_horse:.2} from the horse");
    no_corrections(&s);
}

/// **Getting down is one press, at any pace, and lands on the ground beside
/// the horse.** The owner found it "unclear or impossible": the rein key got
/// a rider off only with the horse already stood, so at a trot it was a walk
/// and nothing more. Asked at a trot here, with a wall along the side a rider
/// is put down on first.
#[test]
fn a_rider_who_asks_to_get_down_at_a_trot_is_stood_down_beside_the_horse_on_the_ground() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    // Two high along the horse's left, the first side `step_down_from` tries.
    s.fill((x0 - 2, GROUND + 1, z - 1), (x0 + 40, GROUND + 2, z - 1), t::BLOCK_COBBLESTONE);
    let horse = saddled_horse(&mut s, x0, z, false);
    mount(&mut s, horse);
    s.hold(Action::Forward);
    s.seconds(2.0);
    let trotting = s.horseback.as_ref().expect("fell off").body.speed();
    assert!(trotting > 4.0, "the horse is not trotting: {trotting:.2}");
    s.release(Action::Forward);
    s.hold(Action::Rein);
    s.frames(2);
    s.release(Action::Rein);
    let down = s.until(4.0, |s| s.horseback.is_none() && s.server().player_riding().is_none());
    assert!(down, "one press of the rein key at a trot did not get the rider down");
    s.seconds(1.0);
    assert!(s.player.grounded, "got down into the air");
    let (hx, _, hz) = s.server().animal_position(horse).expect("the horse is gone");
    let from_horse = (s.feet().x - f64::from(hx)).hypot(s.feet().z - f64::from(hz));
    assert!(from_horse > 0.6 && from_horse < 2.5, "got down {from_horse:.2} from the horse");
    assert!(s.feet().z > f64::from(z) + 0.5, "got down into the wall's side: {:?}", s.feet());
    no_corrections(&s);
}

#[test]
fn a_horse_walks_up_a_step_and_jumps_a_ditch_it_could_not_climb_out_of() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    // A step up a block across the strip, and past it a ditch two wide and
    // three deep: walked into, it is a pit a horse cannot step out of.
    s.fill((x0 + 8, GROUND + 1, z - 3), (x0 + 40, GROUND + 1, z + 3), t::BLOCK_COBBLESTONE);
    s.fill((x0 + 18, GROUND - 1, z - 3), (x0 + 19, GROUND + 1, z + 3), t::BLOCK_AIR);
    let horse = saddled_horse(&mut s, x0, z, false);
    mount(&mut s, horse);
    s.hold(Action::Forward);
    s.hold(Action::Sprint);
    let up = s.until(4.0, |s| s.horseback.as_ref().is_some_and(|h| h.feet().y > (GROUND + 2) as f64 - 0.01));
    assert!(up, "the horse did not walk up a step: {}", horse_story(&s));
    // At the ditch, at a gallop, the jump asked two strides out.
    let near = s.until(4.0, |s| s.horseback.as_ref().is_some_and(|h| h.feet().x > (x0 + 18) as f64 - 2.4));
    assert!(near, "never came up to the ditch: {}", horse_story(&s));
    let at_the_jump = horse_story(&s);
    s.hold(Action::Jump);
    s.frames(2);
    s.release(Action::Jump);
    let over = s.until(3.0, |s| {
        s.horseback.as_ref().is_some_and(|h| h.feet().x > (x0 + 20) as f64 + 0.5 && h.body.on_ground)
    });
    assert!(over, "the horse did not jump the ditch: {} (at the jump {at_the_jump})", horse_story(&s));
    assert!(
        s.horseback.as_ref().is_some_and(|h| h.feet().y > (GROUND + 2) as f64 - 0.01),
        "it landed in the ditch: {}",
        horse_story(&s)
    );
    s.release_all();
    s.seconds(1.0);
    no_corrections(&s);
}

#[test]
fn saddlebags_on_a_horse_take_a_load_from_beside_it_and_the_load_slows_it() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    let horse = saddled_horse(&mut s, x0, z, true);
    s.give(t::BLOCK_COPPER_ORE, 64);
    s.give(t::BLOCK_COPPER_ORE, 64);
    s.send(ClientMessage::OpenBags { horse });
    let open = s.until(3.0, |s| s.chest_screen.is_open());
    assert!(open, "the saddlebags never opened");
    assert_eq!(s.chest_screen.layout(), crate::ui::chest_screen::Layout::Bags);
    s.send(ClientMessage::ChestBulkMove { to_chest: true });
    let loaded = s.until(3.0, |s| {
        s.server().horse_gear(horse).and_then(|g| g.bags).is_some_and(|b| b.count(t::BLOCK_COPPER_ORE) == 128)
    });
    assert!(loaded, "the ore did not go into the bags: {:?}", s.server().horse_gear(horse).and_then(|g| g.bags).map(|b| b.count(t::BLOCK_COPPER_ORE)));
    // Twelve squares and no more: a thirteenth stack stays in the pack.
    let bags = s.server().horse_gear(horse).and_then(|g| g.bags).expect("bags");
    assert!(bags.slots().iter().skip(primitive_shared::horse::BAGS_SLOTS).all(Option::is_none));
    s.send(ClientMessage::CloseChest);
    s.close_screens();
    s.seconds(0.3);
    mount(&mut s, horse);
    s.hold(Action::Forward);
    s.hold(Action::Sprint);
    s.seconds(3.0);
    let laden = s.horseback.as_ref().expect("fell off").body.speed();
    s.release_all();
    assert!(
        laden < primitive_shared::horse::GALLOP * 0.9,
        "a hundred and twenty-eight ore made no difference to the gallop: {laden:.1}"
    );
    no_corrections(&s);
}

/// **A knife on a living horse takes its tack off**: the bags first, with
/// their load, into the pack; then the saddle. Before this nothing came off a
/// horse but by killing it.
#[test]
fn a_knife_unbuckles_a_horses_bags_with_their_load_and_then_its_saddle() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    let horse = saddled_horse(&mut s, x0, z, true);
    s.give(t::BLOCK_COPPER_ORE, 20);
    s.send(ClientMessage::OpenBags { horse });
    assert!(s.until(3.0, |s| s.chest_screen.is_open()), "the saddlebags never opened");
    s.send(ClientMessage::ChestBulkMove { to_chest: true });
    let loaded = s.until(3.0, |s| s.server().horse_gear(horse).and_then(|g| g.bags).is_some_and(|b| b.count(t::BLOCK_COPPER_ORE) == 20));
    assert!(loaded, "the ore did not go into the bags");
    s.send(ClientMessage::CloseChest);
    s.close_screens();
    s.give(t::BLOCK_FLINT_KNIFE, 1);
    s.select(t::BLOCK_FLINT_KNIFE);
    s.send(ClientMessage::TendAnimal { animal: horse });
    let bags_off = s.until(3.0, |s| s.server().horse_gear(horse).is_some_and(|g| g.bags.is_none()));
    assert!(bags_off, "the knife took nothing off: {}", horse_story(&s));
    let packed = s.until(3.0, |s| s.inventory.count(t::BLOCK_SADDLEBAGS) == 1 && s.inventory.count(t::BLOCK_COPPER_ORE) == 20);
    assert!(packed, "the bags and their load did not come into the pack");
    s.send(ClientMessage::TendAnimal { animal: horse });
    let saddle_off = s.until(3.0, |s| s.inventory.count(t::BLOCK_SADDLE) == 1);
    assert!(saddle_off, "the saddle stayed on: {}", horse_story(&s));
    assert_eq!(s.server().horse_gear(horse).map(|g| g.tack()), Some(0), "the horse still wears something");
    no_corrections(&s);
}

#[test]
fn a_gentled_horse_throws_its_rider_until_it_is_broken_and_then_it_is_theirs() {
    use primitive_shared::husbandry::Keeping;
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    let at = ((x0 + 2) as f32 + 0.5, (GROUND + 1) as f32, z as f32 + 0.5);
    let horse = s.server().spawn_animal(primitive_shared::animals::Species::Horse, at).expect("a horse");
    // Fed five times over two days, which a scenario does not wait for.
    s.server().keep_animal(horse, Keeping { trust: 1.0, tame: false, hunger: 0.0, ..Keeping::wild() }, None);
    assert!(s.until(3.0, |s| s.entities.contains_key(&horse)));
    let mut tries = 0;
    while s.horseback.is_none() {
        tries += 1;
        assert!(tries <= primitive_shared::husbandry::THROW_CHANCES.len(), "thrown {tries} times");
        // Back beside it, wherever it went after the last fall.
        if let Some(p) = s.server().animal_position(horse) {
            s.stand_at((f64::from(p.0) + 1.2, f64::from(p.1), f64::from(p.2)));
        }
        s.send(ClientMessage::Mount { horse });
        let answered = s.until(3.0, |s| {
            s.horseback.is_some() || s.heard.iter().any(|m| matches!(m, ServerMessage::Notice { what: Notice::HorseThrowsYou }))
        });
        assert!(answered, "a try on its back came to nothing");
        if s.horseback.is_none() {
            // Thrown: it hurt, and the next try waits for it to settle.
            s.heard.clear();
            s.seconds(primitive_shared::husbandry::SETTLE_SECONDS + 0.5);
        }
    }
    assert_eq!(s.server().player_riding(), Some(horse));
    assert!(
        s.heard.iter().any(|m| matches!(m, ServerMessage::Notice { what: Notice::HorseIsYours })),
        "breaking it was never said"
    );
}

/// **A horse broken against a wall does not throw its rider into the wall.**
/// The throw lands behind where the rider was looking, and it used to land
/// there whatever stood in the way: a player trying a gentled horse with a
/// wall at its far flank came down inside the stone.
#[test]
fn a_gentled_horse_by_a_wall_throws_its_rider_onto_open_ground_and_not_into_the_wall() {
    use primitive_shared::husbandry::Keeping;
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0 + 4, z));
    let at = ((x0 + 2) as f32 + 0.5, (GROUND + 1) as f32, z as f32 + 0.5);
    let horse = s.server().spawn_animal(primitive_shared::animals::Species::Horse, at).expect("a horse");
    s.server().keep_animal(horse, Keeping { trust: 1.0, tame: false, hunger: 0.0, ..Keeping::wild() }, None);
    assert!(s.until(3.0, |s| s.entities.contains_key(&horse)));
    // The wall on its far side, once: the throw goes over its back.
    s.fill((x0 + 1, GROUND + 1, z - 1), (x0 + 1, GROUND + 3, z + 1), t::BLOCK_STONE);
    let mut throws = 0;
    for _ in 0..3 * primitive_shared::husbandry::THROW_CHANCES.len() {
        if s.horseback.is_some() || throws >= 2 {
            break;
        }
        // Beside it on its near side, looking away from it.
        let p = s.server().animal_position(horse).expect("the horse went");
        s.stand_at((f64::from(p.0) + 1.3, f64::from(p.1), f64::from(p.2)));
        s.face(0.0);
        s.seconds(0.3);
        s.send(ClientMessage::Mount { horse });
        let answered = s.until(3.0, |s| {
            s.horseback.is_some()
                || s.heard.iter().any(|m| matches!(m, ServerMessage::Notice { what: Notice::HorseThrowsYou | Notice::TooFarAway }))
        });
        assert!(answered, "a try on its back came to nothing: {:?}", s.heard.iter().rev().take(6).collect::<Vec<_>>());
        // It shifted its feet while the player walked round: stand beside it again.
        let too_far = s.heard.iter().any(|m| matches!(m, ServerMessage::Notice { what: Notice::TooFarAway }));
        if too_far {
            s.heard.clear();
        } else if s.horseback.is_none() {
            throws += 1;
            // Where the server put the body, which is the truth: the client
            // may shove itself out of the stone afterwards, and the server's
            // copy of it is still in the wall.
            let feet = s
                .heard
                .iter()
                .find_map(|m| match m {
                    ServerMessage::PositionCorrection { x, y, z, reason } if reason == "thrown" => Some(DVec3::new(*x, *y, *z)),
                    _ => None,
                })
                .expect("thrown without being put anywhere");
            for dx in [-0.29, 0.29] {
                for dz in [-0.29, 0.29] {
                    for dy in [0.1, 1.0, 1.7] {
                        let cell = cell_of(feet + DVec3::new(dx, dy, dz));
                        assert!(!s.physics_solid(cell), "thrown into the wall: feet at {feet:?}, stone at {cell:?}");
                    }
                }
            }
            s.heard.clear();
            s.seconds(primitive_shared::husbandry::SETTLE_SECONDS + 0.5);
        }
    }
    assert!(throws > 0 || s.horseback.is_some(), "never thrown and never on");
}

/// **A rider who leaves the game comes back beside the horse, not in it.**
/// The profile was written with the body on the saddle, so the rider
/// reconnected standing in the middle of their own horse, a metre and a half
/// up, and dropped through it.
#[test]
fn a_rider_who_disconnects_in_the_saddle_comes_back_standing_beside_the_horse() {
    let mut host = Scenario::new();
    let (x0, z) = FIELD;
    host.stand_at(feet_on(x0 - 3, z + 3));
    let mut rider = host.join("rider");
    rider.stand_at(feet_on(x0, z));
    let horse = saddled_horse(&mut rider, x0, z, false);
    mount(&mut rider, horse);
    drop(rider);
    host.seconds(1.0);
    let mut back = host.join("rider");
    assert!(back.until(5.0, |s| s.world_ready), "the rider never came back");
    back.seconds(1.0);
    let feet = back.feet();
    let at = host.server().animal_position(horse).expect("the horse went");
    let apart = (feet.x - f64::from(at.0)).hypot(feet.z - f64::from(at.2));
    assert!(
        apart > f64::from(primitive_shared::horse::HALF_WIDTH),
        "came back {apart:.2} from the horse's middle, inside it: feet {feet:?}, horse {at:?}"
    );
    no_corrections(&back);
}

// ---------------------------------------------------------------- a night out, and the wet

/// Whether every cell of a lean-to is standing, as this client has them.
fn lean_to_at(s: &Scenario, cells: &[((i32, i32, i32), t::BlockId)]) -> bool {
    cells.iter().all(|&(c, want)| s.block(c) == Some(want))
}

/// **A debris hut, from the item to the heap it leaves**: put down in front
/// of the player it is fifteen cells running away from them; walked at, it
/// stops them at its mouth, because the hollow is lower than a body; lain
/// down in, it keeps the rain off; and in the morning it falls in, all of
/// it, to half its sticks and leaves.
///
/// "какого хера шалаш размером с 2 блока": it was two cells and a body
/// walked straight through its roof. This plays the hut it became.
#[test]
fn a_lean_to_keeps_its_sleeper_out_of_the_rain_and_falls_in_at_dawn() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    s.server().console_command("/weather rain");
    s.server().console_command("/time night");
    s.give(t::BLOCK_LEAN_TO, 1);
    s.select(t::BLOCK_LEAN_TO);
    s.face(0.0);
    s.look_at_face((x0 + 2, GROUND, z), (0, 1, 0));
    s.use_aimed();
    // Its mouth where it was aimed, facing the placer (who looks along +x,
    // so the hut faces west), and the rest of it running on away from them.
    let mouth = (x0 + 2, GROUND + 1, z);
    let cells = primitive_shared::lean_to::cells_from_mouth(mouth, t::Facing::West);
    assert!(
        s.until(3.0, |s| lean_to_at(s, &cells)),
        "the lean-to was not put down whole: {:?}",
        cells.map(|(c, _)| s.block(c).map(|b| format!("{b:#x}")))
    );
    assert_eq!(cells.iter().map(|&((x, _, _), _)| x).max(), Some(x0 + 4), "it is not three cells long");
    assert_eq!(s.inventory.count(t::BLOCK_LEAN_TO), 0, "one item did not go to all fifteen cells");
    s.shot("lean_to");

    // **Nobody walks in upright.** Straight at the mouth for two seconds: the
    // player's middle never passes the mouth's end.
    s.face(0.0);
    s.hold(Action::Forward);
    s.seconds(2.0);
    s.release_all();
    assert!(s.feet().x < (x0 + 2) as f64, "a standing body walked into the hut: {:?}", s.feet());
    assert!(s.feet().x > (x0 + 1) as f64 + 0.3, "the mouth stopped the player a cell short: {:?}", s.feet());
    s.shot("lean_to_mouth");

    // Caught out in it first: the rain is on the player.
    let name = s.name.clone();
    // A long ceiling, which costs nothing when the rain does its work: the
    // wetting is sampled on the server's ticks, and a server starved by a
    // full test run takes fewer of them in six seconds of frames.
    assert!(s.until(20.0, |s| s.server().wetness_of(&name).unwrap_or(0.0) > 0.1), "standing in the rain wet nobody");

    // In, and down: at the bed of leaves inside the mouth. **With the
    // night's roll rigged to spare them**: a lean-to with no fire is found
    // one night in four (`animals::FOUND_UNDER_A_ROOF`), and this is about
    // the rain and the morning, not about wolves -- a found sleeper wakes
    // before dawn and the hut never falls in.
    s.server().set_sleeper_dice(Some(0.99));
    s.look_at(DVec3::new(mouth.0 as f64 + 0.5, mouth.1 as f64 + 0.1, mouth.2 as f64 + 0.5));
    s.use_aimed();
    let down = s.until(3.0, |s| s.heard.iter().any(|m| matches!(m, ServerMessage::Asleep { asleep: true })));
    let said: Vec<&String> = s.heard.iter().filter_map(|m| match m {
        ServerMessage::Error(text) => Some(text),
        _ => None,
    }).collect();
    assert!(down, "the lean-to could not be slept in: aimed at {:?}, told {said:?}", s.aimed().map(|(c, b)| (c, t::block_name(b))));
    // ...and down *inside* it: on the bed of leaves, not on the roof over it
    // -- the cell is as tall as its thatch now -- and not outside the mouth.
    let lying = s.server().position_of(&name).expect("the sleeper is somewhere");
    assert!(
        lying.0 > (x0 + 2) as f64 && lying.0 < (x0 + 4) as f64 && (lying.2 - (z as f64 + 0.5)).abs() < 0.1,
        "the sleeper was laid down outside the hut: {lying:?}"
    );
    assert!(
        (lying.1 - (GROUND + 1) as f64 - f64::from(primitive_shared::lean_to::BED_TOP)).abs() < 0.05,
        "the sleeper was laid on the roof, not on the bed: {lying:?}"
    );
    // Every sample while the leaves are still over the sleeper: none of
    // them wetter than the one before. (The sample taken as the player lay
    // down may have been read where they stood, so it is let go.) The night
    // passes on the server's clock, so this watches until the roof is gone
    // rather than for a fixed while.
    //
    // **Everything here is timed on the server's word, and it was not.** The
    // wait for the stale sample to pass was 0.6 s of client frames, and the
    // roof was the client's copy of the lean-to -- which hears of the
    // collapse a snapshot after the server has woken the sleeper into the
    // morning's rain. On a machine running the whole suite the server fell
    // behind the frames, a sample taken in that gap counted dawn's rain
    // against the roof, and one full run went red. Now: a sample interval of
    // the server's own ticks after lying down (the climate samples every ten
    // at the default rate), and each reading kept only if the server still
    // had the sleeper under a standing roof *after* it was read.
    let roofed = |s: &Scenario| {
        s.server().asleep(&name) && cells.iter().all(|&((x, y, z), want)| s.server().block_at(x, y, z) == Some(want))
    };
    let lay_down_at = s.server().ticks();
    assert!(s.until(10.0, |s| s.server().ticks() >= lay_down_at + 12 || !roofed(s)), "the server stopped ticking");
    let mut under = vec![s.server().wetness_of(&name).unwrap_or(0.0)];
    for _ in 0..40 {
        s.seconds(0.1);
        let wetness = s.server().wetness_of(&name).unwrap_or(1.0);
        if !roofed(&s) {
            break;
        }
        under.push(wetness);
    }
    assert!(
        under.windows(2).all(|w| w[1] <= w[0] + 1e-3),
        "it rained into the lean-to: {under:?}"
    );

    // The night passes -- everybody is asleep -- and the whole hut comes
    // down with the morning, the sleeper on their feet outside its mouth.
    let gone = s.until(30.0, |s| cells.iter().all(|&(c, _)| s.block(c) == Some(t::BLOCK_AIR)));
    assert!(gone, "the lean-to stood through the morning: {:?}", cells.map(|(c, _)| s.block(c).map(t::block_name)));
    s.seconds(0.5);
    let standing = s.feet();
    assert!(standing.x < (x0 + 2) as f64 + 0.05, "the sleeper woke inside the fallen hut, not out of its mouth: {standing:?}");
    // ...beside what is left of it: half its sticks and half its leaves,
    // lying there or already in the pack.
    let heaped = |s: &Scenario, block: t::BlockId| {
        s.inventory.count(block)
            + s.entities
                .values()
                .map(|e| match e.kind {
                    primitive_shared::protocol::EntityKind::Item { block: b, count } if b == block => count,
                    _ => 0,
                })
                .sum::<u32>()
    };
    for (block, count) in t::LEAN_TO_REMAINS {
        assert!(
            s.until(5.0, |s| heaped(s, block) >= count),
            "the fallen hut left {} of {count} {}",
            heaped(&s, block),
            t::block_name(block)
        );
    }
    s.shot("lean_to_fallen");
    no_corrections(&s);
}

#[test]
fn a_swim_soaks_the_kindling_and_a_fire_dries_it_again() {
    use primitive_shared::wet::{is_wet, wetted};
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let g = GROUND;
    s.server().console_command("/weather clear");
    s.stand_at(feet_on(x0 - 3, z));
    s.give(t::BLOCK_STICK, 4);
    s.give(t::BLOCK_STONE_AXE, 1);
    // A pool four deep, its water up to the field.
    s.fill((x0, g - 4, z - 2), (x0 + 5, g, z + 2), t::BLOCK_WATER);
    s.stand_at((x0 as f64 + 2.5, (g - 3) as f64, z as f64 + 0.5));
    let soaked = s.until(4.0, |s| s.inventory.slots().iter().flatten().any(|st| st.block == wetted(t::BLOCK_STICK)));
    assert!(soaked, "a swim left the sticks dry");
    assert!(
        s.inventory.slots().iter().flatten().all(|st| !is_wet(st.block) || t::block_kind(st.block) == t::BLOCK_STICK),
        "something that does not get wet came out of the river wet"
    );

    // Out, and sat by a fire: a breath short of a minute's drying, and the
    // ordinary sample does the rest.
    let fire = (x0 - 5, g + 1, z);
    s.server().place_block(fire.0, fire.1, fire.2, t::BLOCK_CAMPFIRE_LIT);
    s.stand_at(feet_on(x0 - 4, z));
    let name = s.name.clone();
    s.server().set_pack_drying(&name, primitive_shared::wet::PACK_DRIES_SECONDS - 0.5);
    let dry = s.until(4.0, |s| s.inventory.count(t::BLOCK_STICK) == 4 && s.inventory.slots().iter().flatten().all(|st| !is_wet(st.block)));
    assert!(dry, "the sticks never dried by the fire");
    no_corrections(&s);
}

#[test]
fn a_wet_log_laid_in_the_sun_stays_wet_dries_where_it_stands_and_breaks_out_dry() {
    // A wet log laid in a wall and cut out again came back dry, which made a
    // wall and an axe a two-second drying rack.
    use primitive_shared::wet::{is_wet, wetted};
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.server().console_command("/weather clear");
    s.server().console_command("/time noon");
    s.stand_at(feet_on(x0, z));
    let log = wetted(primitive_shared::wood::green(t::BLOCK_LOG));
    s.give(log, 1);
    s.give(t::BLOCK_STONE_AXE, 1);
    // Laid on its side against a stone, the way timber goes into a wall --
    // and the way an axe takes it out in a few swings rather than felling it.
    let stone = (x0 + 3, GROUND + 1, z);
    let cell = (x0 + 2, GROUND + 1, z);
    s.build(&[(stone, t::BLOCK_STONE)]);
    let lay = |s: &mut Scenario| {
        s.select(log);
        s.look_at_face(stone, (-1, 0, 0));
        s.use_aimed();
        assert!(s.until(3.0, |s| s.block(cell).is_some_and(|b| t::block_kind(b) == t::BLOCK_LOG)), "the log did not go down");
        s.block(cell).unwrap_or(t::BLOCK_AIR)
    };
    let cut_out = |s: &mut Scenario| {
        s.select(t::BLOCK_STONE_AXE);
        s.look_at_face(cell, (0, 1, 0));
        s.input.breaking = true;
        let gone = s.until(30.0, |s| s.block(cell) == Some(t::BLOCK_AIR));
        s.input.breaking = false;
        assert!(gone, "the log never came out of the wall: {:?}, aimed {:?}, errors {:?}", s.block(cell), s.aimed(), s.heard.iter().filter(|m| matches!(m, ServerMessage::Error(_))).collect::<Vec<_>>());
    };

    let laid = lay(&mut s);
    assert!(is_wet(laid) && t::block_kind(laid) == t::BLOCK_LOG, "the log went down as {laid:#x}");
    assert!(s.server().drying_progress(cell).is_some(), "a wet log in the world is not drying");
    // Cut out at once, it comes back as wet as it went in.
    cut_out(&mut s);
    // In the pack or lying where it fell: the drop, whichever.
    let got = |s: &Scenario, block: t::BlockId| {
        s.inventory.count(block)
            + s.entities
                .values()
                .map(|e| match e.kind {
                    primitive_shared::protocol::EntityKind::Item { block: b, count } if b == block => count,
                    _ => 0,
                })
                .sum::<u32>()
    };
    assert!(s.until(5.0, |s| got(s, log) == 1), "a wet log cut out of the wall came back dry");
    s.stand_at(feet_on(x0 + 2, z));
    s.pick_up_round(3.5);
    assert!(s.until(5.0, |s| s.inventory.count(log) == 1), "the wet log was never picked up");
    s.stand_at(feet_on(x0, z));

    // Laid again, a breath from dry in the noon sun: the ordinary step
    // dries it where it stands, and it comes out a dry log.
    lay(&mut s);
    s.server().set_drying_progress(cell, 0.999);
    let dried = s.until(8.0, |s| s.block(cell).is_some_and(|b| t::block_kind(b) == t::BLOCK_LOG && !is_wet(b)));
    assert!(dried, "a wet log in the noon sun never dried: {:?}", s.server().drying_progress(cell));
    cut_out(&mut s);
    let dry = primitive_shared::wood::green(t::BLOCK_LOG);
    assert!(s.until(5.0, |s| got(s, dry) == 1), "the dried log came out of the wall wet");
    no_corrections(&s);
}

#[test]
fn a_flower_on_a_lip_stands_on_the_lip_and_not_over_it() {
    // Tufts, flowers and tall plants on the lips the generator lays up a
    // slope were drawn from the floor of their own cell: a quarter to three
    // quarters of a block over the grass they grew in, daylight under every
    // stem. Drawn now from the lip's real top (`types::stand_drop`).
    use crate::engine::mesh::PLANTS_ON_THEIR_OWN_FLOOR;
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let g = GROUND;
    s.server().console_command("/time noon");
    let fireweed = t::BLOCK_FIREWEED;
    let plants = [t::BLOCK_TALL_GRASS, t::BLOCK_FLOWER, t::BLOCK_MUSHROOM, fireweed];
    let mut stands = Vec::new();
    for (i, &plant) in plants.iter().enumerate() {
        for quarters in 1..=3u8 {
            let (x, pz) = (x0 + 3 + quarters as i32, z - 3 + 2 * i as i32);
            s.server().place_block(x, g, pz, primitive_shared::dig::lowered(t::BLOCK_GRASS, quarters));
            s.server().place_block(x, g + 1, pz, plant);
            if plant == fireweed {
                s.server().place_block(x, g + 2, pz, plant | t::PLANT_TOP);
            }
            stands.push(((x, g + 1, pz), f32::from(quarters) / 4.0));
        }
    }
    s.stand_at(feet_on(x0, z));
    s.look_at(glam::DVec3::new(f64::from(x0 + 5), f64::from(g) + 1.0, f64::from(z) + 0.5));
    assert!(s.until(5.0, |s| stands.iter().all(|&(c, _)| s.block(c).is_some_and(t::is_cross))), "the plants never arrived");

    // The lowest sprite corner over each lip is the lip's top, to a hair.
    let foot = |s: &Scenario, (x, y, pz): (i32, i32, i32)| {
        let pos = ChunkPos::from_world(x, pz);
        let mesh = s.mesh(pos);
        let origin = [pos.x as f32 * 16.0, pos.z as f32 * 16.0];
        mesh.indices[mesh.leaf_end as usize..mesh.sprite_end as usize]
            .iter()
            .map(|&i| mesh.vertices[i as usize].position)
            .filter(|p| (p[0] + origin[0]).floor() as i32 == x && (p[2] + origin[1]).floor() as i32 == pz)
            .filter(|p| p[1] >= y as f32 - 1.0 && p[1] < y as f32 + 1.0)
            .map(|p| p[1])
            .fold(f32::MAX, f32::min)
    };
    PLANTS_ON_THEIR_OWN_FLOOR.with(|c| c.set(true));
    s.shot("tufts_on_lips_before");
    PLANTS_ON_THEIR_OWN_FLOOR.with(|c| c.set(false));
    s.shot("tufts_on_lips_after");
    for &(cell, top) in &stands {
        let lip = (cell.1 - 1) as f32 + top;
        let at = foot(&s, cell);
        assert!((at - lip).abs() < 0.01, "the plant at {cell:?} stands at {at}, the lip it grows on at {lip}");
    }
    no_corrections(&s);
}

// ---------------------------------------------------------------- water

/// A pond four cells long in a stone basin, `depth` eighths deep, with a
/// bank of `bank` cells at its +x end and a dry trench past the bank.
fn a_pond_with_a_bank(s: &mut Scenario, bank: t::BlockId, depth: u8) -> (i32, i32) {
    let (x0, z) = FIELD;
    let g = GROUND;
    s.fill((x0 - 1, g - 2, z - 2), (x0 + 8, g, z + 2), t::BLOCK_STONE);
    s.fill((x0 + 4, g, z - 1), (x0 + 4, g, z + 1), bank);
    s.fill((x0 + 5, g, z - 1), (x0 + 7, g, z + 1), t::BLOCK_AIR);
    s.fill((x0, g, z - 1), (x0 + 3, g, z + 1), t::BLOCK_AIR);
    for x in x0..=x0 + 3 {
        for dz in -1..=1 {
            s.server().place_block(x, g, z + dz, primitive_shared::fluid::with_depth(depth));
        }
    }
    (x0, z)
}

/// How deep the pond of the two bank scenarios stands: five eighths, so a
/// bank dug down a quarter (its top at six) stands over the water and one
/// dug to its last quarter (its top at two) is under it.
const BANKED_POND: u8 = 5;

#[test]
fn a_trench_dug_down_beside_a_pond_is_filled_with_handfuls_and_holds_the_pond_back() {
    // The bank between a pond and a trench, dug down a quarter -- what a
    // spade leaves -- used to be washed out by the still water beside it the
    // moment it was cut, and the pond ran into the trench. Still water leaves
    // a heap; the player heaps it back up a handful at a time.
    //
    // **The bank stands over the pond's surface now, and that is the
    // decision written down, not a fixture made easier.** A cut floor holds
    // water over its top (`held::floor`): this test used to cut the bank to
    // its *last* quarter beside a pond full to the brim, and still expect it
    // to hold -- a handful a quarter high holding back a whole block of
    // water, because the cut was a wall to the flow then. Water a block deep
    // goes over a quarter of earth, and running water carries a heap off
    // (`a_bank_cut_below_a_ponds_surface_is_overtopped_and_the_pond_runs_into_the_trench`).
    // The house rule picks the real answer. What this is for stays: a bank
    // whose top is still over the water holds it, and a player can make it
    // whole again with handfuls before the water reaches it -- the same
    // decision as `a_heap_beside_still_water_holds_and_nothing_is_carried`
    // on the server.
    let mut s = Scenario::new();
    let g = GROUND;
    s.stand_at(feet_on(FIELD.0 + 5, FIELD.1 + 2));
    let (x0, z) = a_pond_with_a_bank(&mut s, primitive_shared::dig::lowered(t::BLOCK_DIRT, 3), BANKED_POND);
    s.give(t::BLOCK_HANDFUL_EARTH, 3);
    s.select(t::BLOCK_HANDFUL_EARTH);
    s.seconds(3.0);
    for dz in -1..=1 {
        let bank = (x0 + 4, g, z + dz);
        assert!(
            s.block(bank).is_some_and(primitive_shared::dig::is_dug),
            "still water took the bank at {dz}: {:?}",
            s.block(bank).map(t::block_name)
        );
        assert_eq!(
            s.server().held_water_at(bank.0, bank.1, bank.2),
            Some(0),
            "the pond came over a bank whose top stands over its surface at {dz}"
        );
    }
    for dz in -1..=1 {
        let bank = (x0 + 4, g, z + dz);
        // From the stone at the end of the bank on the cell's own side,
        // looking down on its top: from further off, the line to a cell's
        // top three quarters up meets the top of the bank cell in front of it.
        s.stand_at(feet_on(bank.0, if dz < 0 { z - 2 } else { z + 2 }));
        s.frames(3);
        let stages = lay_on(&mut s, (bank.0, g - 1, bank.2), bank, 1);
        assert_eq!(stages.last().copied(), Some(t::BLOCK_DIRT), "a handful heaped the bank at {dz} into {stages:?}");
    }
    s.seconds(3.0);
    for dz in -1..=1 {
        let trench = (x0 + 5, g, z + dz);
        assert_eq!(s.block(trench), Some(t::BLOCK_AIR), "the pond got past the bank into the trench at {dz}");
    }
    s.shot("a_trench_by_a_pond_holds");
    no_corrections(&s);
}

#[test]
fn a_bank_cut_below_a_ponds_surface_is_overtopped_and_the_pond_runs_into_the_trench() {
    // The other half of the decision above: the bank dug to its last
    // quarter, its top two eighths up beside a pond five deep. The pond
    // stands over it (`held::floor`), runs off it into the dry trench, and
    // the trench is wet -- nothing a quarter of earth could have stopped.
    let mut s = Scenario::new();
    let g = GROUND;
    s.stand_at(feet_on(FIELD.0 + 5, FIELD.1 + 2));
    let (x0, z) = a_pond_with_a_bank(&mut s, primitive_shared::dig::heaped(t::BLOCK_DIRT), BANKED_POND);
    let wet = |s: &Scenario| (-1..=1).any(|dz| s.block((x0 + 5, g, z + dz)).is_some_and(t::is_liquid));
    assert!(s.until(20.0, wet), "a pond five eighths deep stood behind a bank two eighths high and never came over it");
    no_corrections(&s);
}

#[test]
fn a_heap_in_a_running_stream_is_carried_downstream_as_its_handfuls() {
    // Running water still takes a heap -- and now what it takes goes down
    // the stream as the earth it was, rather than out of the world.
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let g = GROUND;
    s.stand_at(feet_on(x0 + 6, z + 3));
    // A channel a cell wide, sixteen long, with a pond at its head.
    s.fill((x0 - 1, g - 2, z - 1), (x0 + 16, g, z + 1), t::BLOCK_STONE);
    s.fill((x0, g, z), (x0 + 15, g, z), t::BLOCK_AIR);
    let heap = (x0 + 6, g, z);
    s.server().place_block(heap.0, heap.1, heap.2, primitive_shared::dig::heaped(t::BLOCK_DIRT));
    for x in x0..=x0 + 3 {
        s.server().place_block(x, g, z, t::BLOCK_WATER);
    }
    let washed = s.until(20.0, |s| s.block(heap).is_some_and(|b| !primitive_shared::dig::is_dug(b)));
    assert!(washed, "the stream ran round a heap in its bed");
    let carried = |s: &Scenario| {
        s.entities.values().any(|e| {
            matches!(e.kind, primitive_shared::protocol::EntityKind::Item { block, .. } if block == t::BLOCK_HANDFUL_EARTH)
                && e.x >= f64::from(heap.0)
        })
    };
    assert!(s.until(5.0, carried), "the heap went out of the world instead of down the stream");
    no_corrections(&s);
}

#[test]
fn two_pools_joined_by_a_trench_come_to_one_level() {
    // The neighbour rules alone left a wedge in the trench and the far
    // pool three quarters of a block below the near one, for ever. Played
    // through the real server's flow, levelling and broadcast, and read
    // off what this client was told.
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let g = GROUND;
    s.stand_at(feet_on(x0 - 3, z));
    s.fill((x0, g - 2, z - 2), (x0 + 12, g, z + 2), t::BLOCK_STONE);
    s.fill((x0 + 9, g, z - 1), (x0 + 11, g, z + 1), t::BLOCK_AIR);
    s.fill((x0 + 4, g, z), (x0 + 8, g, z), t::BLOCK_AIR);
    s.fill((x0 + 1, g, z - 1), (x0 + 3, g, z + 1), t::BLOCK_AIR);
    // The water straight into the world rather than through `fill`, which
    // waits to see the blocks it wrote -- and these start moving at once.
    for x in x0 + 1..=x0 + 3 {
        for dz in -1..=1 {
            s.server().place_block(x, g, z + dz, t::BLOCK_WATER);
        }
    }
    let depth = |s: &Scenario, x: i32| s.block((x, g, z)).map_or(0, primitive_shared::fluid::depth);
    let profile = |s: &Scenario| (x0 + 1..=x0 + 11).map(|x| depth(s, x)).collect::<Vec<u8>>();
    // Until two looks two seconds apart agree: it has stopped moving, and
    // it has to stop -- a pair trading an eighth for ever would never pass.
    let mut last = profile(&s);
    let mut settled = false;
    for _ in 0..30 {
        s.seconds(2.0);
        let now = profile(&s);
        if now == last && now.iter().any(|&d| d > 0) {
            settled = true;
            break;
        }
        last = now;
    }
    s.shot("two_pools_level");
    assert!(settled, "the pools were still moving after a minute: {last:?}");
    let (near, far) = (depth(&s, x0 + 2), depth(&s, x0 + 10));
    assert!(
        far >= 2 && near.abs_diff(far) <= 1 && (x0 + 4..=x0 + 8).all(|x| depth(&s, x) >= 2),
        "the two pools came to rest at different levels: {last:?}"
    );
    no_corrections(&s);
}

#[test]
fn a_swimmer_beside_a_cut_in_a_pond_is_carried_toward_it() {
    // A pond three deep, walled on the side of a deep pit; the player
    // floats in it, pressing nothing, and the wall is cut. Rivers carried
    // a swimmer already; water a player set running did not.
    //
    // **Beside the cut, not in the middle of the pond**, and that is what
    // the rule is rather than a convenience: a pond drawn on as one body
    // (`draw_on_the_body`) goes down evenly everywhere, so the only cells
    // handing water on across a difference the rules would move are the
    // ones at the lip -- which is where the water is visibly running, and
    // where a swimmer who lets it will be taken over.
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let g = GROUND;
    s.stand_at(feet_on(x0 - 3, z));
    // Dug into the field's own ground, as a player would: a pond of 360
    // eighths, and a pit beside it that holds 504.
    s.fill((x0 + 7, g - 6, z - 1), (x0 + 9, g, z + 1), t::BLOCK_AIR);
    s.fill((x0 + 1, g - 3, z - 1), (x0 + 5, g - 1, z + 1), t::BLOCK_WATER);
    s.fill((x0 + 1, g, z - 1), (x0 + 5, g, z + 1), t::BLOCK_AIR);
    s.stand_at((x0 as f64 + 5.4, (g - 1) as f64, z as f64 + 0.5));
    s.seconds(1.0);
    assert!(s.player.in_water, "the scenario did not put the player in the water");
    let still = s.feet().x;
    s.seconds(1.0);
    let drift = s.feet().x - still;
    assert!(drift.abs() < 0.15, "a still pond carried the swimmer {drift:.2} blocks");

    let before = s.feet().x;
    for y in g - 3..=g - 1 {
        s.server().place_block(x0 + 6, y, z, t::BLOCK_AIR);
    }
    // **Until it has, not for a fixed while.** Two and a half seconds of
    // wall clock was enough alone and not in a full run, where the server
    // ticks behind a busy machine and the same pour takes longer to arrive:
    // the property is that the water takes the swimmer, not how fast this
    // machine is today.
    //
    // Twenty was still not enough, and the numbers say why: a run that
    // passes takes six seconds and one that fails spends the whole budget
    // and gets a third of the way, which is a server tick being starved
    // rather than water that does not run. Measured at one in three on a
    // machine with half a dozen builds on it. The wait costs nothing when
    // the water arrives, because `until` returns the moment it does.
    let taken = s.until(60.0, |s| s.feet().x - before > 0.5);
    let carried = s.feet().x - before;
    s.shot("carried_to_the_cut");
    assert!(taken, "the pond poured out beside the swimmer and carried them {carried:.2} blocks");
    no_corrections(&s);
}

// ---------------------------------------------------------------- the larder, the trapline and the pack

/// Crafts the row called `name` once, from the pack, the way the menu does.
pub(super) fn craft(s: &mut Scenario, name: &str) {
    let index = primitive_shared::crafting::RECIPES
        .iter()
        .position(|r| r.name == name)
        .unwrap_or_else(|| panic!("no row called {name}"));
    s.send(ClientMessage::Craft { index: index as u16, times: 1 });
}

/// The pack's slot holding something of `kind`.
fn slot_of(s: &Scenario, kind: t::BlockId) -> Option<usize> {
    (0..primitive_shared::inventory::SLOTS).find(|&i| s.inventory.block_in(i).map(t::block_kind) == Some(kind))
}

#[test]
fn a_snare_in_the_long_grass_takes_a_hare_only_while_nobody_is_near_and_gives_it_up_as_a_carcass() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let cell = (x0 + 2, GROUND + 1, z);
    s.stand_at(feet_on(x0, z));
    s.give(t::BLOCK_SNARE, 1);
    s.select(t::BLOCK_SNARE);
    s.look_at_face((cell.0, GROUND, cell.2), (0, 1, 0));
    s.use_aimed();
    assert!(s.until(3.0, |s| s.block(cell) == Some(t::BLOCK_SNARE)), "the snare was not set: {:?}", s.block(cell).map(t::block_name));
    // Long grass all round it: a run a hare keeps to. The two cells toward
    // the trapper are left bare, so the snare can still be reached.
    let mut grass = Vec::new();
    for dx in -2..=2 {
        for dz in -2..=2 {
            if (dx, dz) != (0, 0) && (dx, dz) != (-2, 0) && (dx, dz) != (-1, 0) {
                grass.push(((cell.0 + dx, cell.1, cell.2 + dz), t::BLOCK_TALL_GRASS));
            }
        }
    }
    s.build(&grass);
    s.seconds(0.5);
    // A day of the clock with the trapper standing beside it: nothing comes.
    for _ in 0..8 {
        s.server().step_traps();
    }
    assert_eq!(s.block(cell), Some(t::BLOCK_SNARE), "a hare came to a snare with somebody standing over it");
    // Away across the field, out of the hare's nose, and the clock runs on.
    s.stand_at(feet_on(x0 - 20, z));
    s.seconds(0.3);
    let mut steps = 0;
    while s.block(cell).map(t::block_kind) != Some(t::BLOCK_SNARE_CAUGHT) && steps < 80 {
        s.server().step_traps();
        s.frame();
        steps += 1;
    }
    s.seconds(0.3);
    assert_eq!(s.block(cell).map(t::block_kind), Some(t::BLOCK_SNARE_CAUGHT), "no hare in {steps} steps in good cover");
    s.shot("snare_caught");
    // Back, and a hand at it: the hare lies where it hung, and the snare is
    // in the pack to be set again.
    s.stand_at(feet_on(x0, z));
    s.look_at(DVec3::new(cell.0 as f64 + 0.5, cell.1 as f64 + 0.03, cell.2 as f64 + 0.5));
    s.use_aimed();
    let hare = primitive_shared::animals::carcass_at_stage(primitive_shared::animals::Species::Hare, 0);
    assert!(s.until(3.0, |s| s.block(cell) == Some(hare)), "the hare was not laid down: {:?}", s.block(cell).map(t::block_name));
    assert!(s.until(2.0, |s| s.inventory.count(t::BLOCK_SNARE) == 1), "the snare did not come back into the pack");
    no_corrections(&s);
}

/// **A hare is carried home whole and taken apart in the pack**
/// ("собирать маленьких животных в виде тушек и разделывать их прямо в
/// инвентаре"). The fist on it lifts it where it used to destroy it, the hand
/// picks it up, and a knife dropped on it in the pack makes the cuts a knife
/// makes in the grass, one at a time and in their order -- the skin, the
/// sinew, the bone, the meat -- until nothing of it is left in the slot.
#[test]
fn a_hare_is_lifted_whole_and_taken_apart_in_the_pack_with_a_knife() {
    use primitive_shared::animals::{carcass_at_stage, Species};
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let cell = (x0 + 2, GROUND + 1, z);
    s.stand_at(feet_on(x0, z));
    s.build(&[(cell, carcass_at_stage(Species::Hare, 0))]);
    s.look_at(DVec3::new(cell.0 as f64 + 0.5, cell.1 as f64 + 0.05, cell.2 as f64 + 0.5));
    s.until(3.0, |s| s.aimed().is_some());
    s.input.breaking = true;
    let lifted = s.until(6.0, |s| s.block(cell) == Some(t::BLOCK_AIR));
    s.input.breaking = false;
    assert!(lifted, "the hare would not come up off the grass");
    // Seen lying before it is reached for, as a player does: the drop comes
    // down the wire a snapshot after the cell went.
    let lying = |s: &Scenario| s.in_view.iter().any(|e| matches!(e.kind, primitive_shared::protocol::EntityKind::Item { block, .. } if t::block_kind(block) == t::BLOCK_CARCASS_HARE));
    assert!(s.until(2.0, lying), "the hare came off the grass and was not seen lying");
    s.pick_up_round(3.5);
    assert!(s.until(2.0, |s| slot_of(s, t::BLOCK_CARCASS_HARE).is_some()), "the hare did not go into the pack");
    s.give(t::BLOCK_FLINT_KNIFE, 1);
    s.seconds(0.3);
    let knife = slot_of(&s, t::BLOCK_FLINT_KNIFE).expect("the knife is not in the pack");
    let cuts = [t::BLOCK_PELT, t::BLOCK_SINEW, t::BLOCK_BONE, t::BLOCK_HARE_MEAT];
    let counts = |s: &Scenario| cuts.map(|cut| s.inventory.count(cut));
    let mut came = Vec::new();
    for cut in 0..cuts.len() {
        let hare = slot_of(&s, t::BLOCK_CARCASS_HARE).unwrap_or_else(|| panic!("the hare was gone before cut {cut}"));
        let before = counts(&s);
        s.send(ClientMessage::ButcherInPack { carcass: hare as u8, blade: knife as u8 });
        assert!(s.until(2.0, |s| counts(s) != before), "cut {cut} gave nothing");
        let after = counts(&s);
        came.extend(cuts.iter().zip(before.iter().zip(after.iter())).filter(|(_, (b, a))| a > b).map(|(&cut, _)| cut));
    }
    assert_eq!(came, cuts.to_vec(), "the hare did not come apart skin, sinew, bone, meat");
    assert!(s.until(1.0, |s| slot_of(s, t::BLOCK_CARCASS_HARE).is_none()), "a hare cut four times is still in the pack");
    no_corrections(&s);
}

#[test]
fn a_salt_pan_of_the_sea_dries_to_salt_under_a_clear_sky_and_rain_puts_it_back() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let cell = (x0 + 2, GROUND + 1, z);
    s.server().console_command("/weather clear");
    s.server().console_command("/time noon");
    s.stand_at(feet_on(x0, z));
    s.give(t::BLOCK_SALT_PAN, 1);
    s.select(t::BLOCK_SALT_PAN);
    s.look_at_face((cell.0, GROUND, cell.2), (0, 1, 0));
    s.use_aimed();
    assert!(s.until(3.0, |s| s.block(cell) == Some(t::BLOCK_SALT_PAN)), "the pan was not laid");
    // A jug of the sea, poured in: the jug comes back empty.
    s.give(t::jug_of(primitive_shared::body::Water::Salt), 1);
    s.select(t::BLOCK_JUG_WATER);
    s.look_at(DVec3::new(cell.0 as f64 + 0.5, cell.1 as f64 + 0.2, cell.2 as f64 + 0.5));
    s.use_aimed();
    assert!(
        s.until(3.0, |s| s.block(cell).map(t::block_kind) == Some(t::BLOCK_SALT_PAN_BRINE)),
        "the sea was not poured in: {:?}",
        s.block(cell).map(t::block_name)
    );
    assert!(s.until(2.0, |s| s.inventory.count(t::BLOCK_JUG) == 1), "the jug did not come back empty");
    // Two steps of sun, then a shower: back to the beginning.
    s.server().step_traps();
    s.server().step_traps();
    s.seconds(0.2);
    let dried = s.block(cell).map(primitive_shared::saltpan::dried).unwrap_or(0);
    assert!(dried > 0, "the noon sun dried nothing (the air is {:?})", s.server().player_ambient());
    s.server().console_command("/weather rain");
    s.seconds(1.0);
    s.server().step_traps();
    s.seconds(0.2);
    assert_eq!(s.block(cell), Some(primitive_shared::saltpan::brine(0)), "the rain did not put the pan back to the sea");
    // Clear again, and it dries through.
    s.server().console_command("/weather clear");
    s.seconds(1.0);
    for _ in 0..16 {
        if s.block(cell) == Some(t::BLOCK_SALT_PAN_SALT) {
            break;
        }
        s.server().step_traps();
        s.seconds(0.1);
    }
    assert_eq!(s.block(cell), Some(t::BLOCK_SALT_PAN_SALT), "two days of sun left no crust");
    s.shot("salt_pan_salt");
    s.select(t::BLOCK_JUG);
    s.use_aimed();
    assert!(
        s.until(3.0, |s| s.inventory.count(t::BLOCK_SALT) == primitive_shared::saltpan::YIELD),
        "the crust was not scraped into the pack"
    );
    assert!(s.until(2.0, |s| s.block(cell) == Some(t::BLOCK_SALT_PAN)), "the scraped pan was not empty");
    no_corrections(&s);
}

#[test]
fn a_deer_that_steps_on_a_pit_cover_falls_in_and_stays_and_so_does_a_player() {
    use primitive_shared::animals::Species;
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    // Two pits two deep, each with a cover flush with the field.
    let deer_pit = (x0 + 8, z);
    let our_pit = (x0 + 3, z);
    s.stand_at(feet_on(x0, z));
    for (x, z) in [deer_pit, our_pit] {
        s.fill((x, GROUND - 1, z), (x, GROUND, z), t::BLOCK_AIR);
        s.server().place_block(x, GROUND + 1, z, t::BLOCK_PIT_COVER);
    }
    s.seconds(0.3);
    let deer = s
        .server()
        .spawn_animal(Species::Deer, (deer_pit.0 as f32 + 0.5, GROUND as f32 + 1.2, deer_pit.1 as f32 + 0.5))
        .expect("a deer");
    let fell = s.until(4.0, |s| s.block((deer_pit.0, GROUND + 1, deer_pit.1)) == Some(t::BLOCK_AIR));
    assert!(fell, "the cover held a deer");
    s.seconds(3.0);
    let at = s.server().animal_position(deer).expect("the deer");
    assert!(at.1 < GROUND as f32 + 0.5, "the deer is not in the pit: {at:?}");
    s.seconds(5.0);
    let later = s.server().animal_position(deer).expect("the deer");
    assert!(later.1 < GROUND as f32 + 0.5, "the deer climbed out of a pit two deep: {later:?}");
    // The cover does not know who stands on it.
    s.stand_at((our_pit.0 as f64 + 0.5, GROUND as f64 + 1.2, our_pit.1 as f64 + 0.5));
    assert!(
        s.until(3.0, |s| s.block((our_pit.0, GROUND + 1, our_pit.1)) == Some(t::BLOCK_AIR)),
        "a player walked over a pit's cover"
    );
    assert!(s.until(3.0, |s| s.feet().y < GROUND as f64 + 0.5), "the player did not fall in: {:?}", s.feet());
    s.shot("pit_trap");
}

#[test]
fn snowshoes_cross_a_drift_far_faster_than_bare_feet() {
    use primitive_shared::inventory::SLOTS;
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0 - 4, z));
    s.fill((x0 - 2, GROUND + 1, z - 2), (x0 + 30, GROUND + 1, z + 2), t::BLOCK_SNOW);
    let walked = |s: &mut Scenario| {
        s.stand_at((x0 as f64 + 0.5, GROUND as f64 + 2.0, z as f64 + 0.5));
        s.seconds(0.4);
        let start = s.feet().x;
        s.face(0.0);
        s.hold(Action::Forward);
        s.seconds(2.0);
        s.release_all();
        s.seconds(0.2);
        s.feet().x - start
    };
    let bare = walked(&mut s);
    s.give(t::BLOCK_SNOWSHOES, 1);
    let slot = (0..SLOTS).find(|&i| s.inventory.block_in(i) == Some(t::BLOCK_SNOWSHOES)).expect("snowshoes");
    s.send(ClientMessage::Equip { slot: slot as u8 });
    assert!(s.until(3.0, |s| s.equipment.snowshoes()), "the snowshoes did not go on");
    let shod = walked(&mut s);
    assert!(shod > bare * 1.3, "snowshoes walked {shod:.2} where bare feet walked {bare:.2}");
    no_corrections(&s);
}

// The cheese that was pressed here by hand is made in a barrel now, and is
// played whole in `keeping_tests` (the ewe, the jug, the rennet, the cellar).
#[test]
fn mead_warms_a_cold_drinker_and_pemmican_is_pounded_by_hand() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    // Mead: two combs in a jug of the river, a day in the warm.
    s.give(t::BLOCK_HONEY, 2);
    s.give(t::jug_of(primitive_shared::body::Water::Fresh), 1);
    craft(&mut s, "set mead");
    assert!(s.until(3.0, |s| slot_of(s, t::BLOCK_JUG_MUST).is_some()), "no must was set");
    s.server().work_pack(4, 20.0);
    assert!(s.until(2.0, |s| s.inventory.count(t::BLOCK_JUG_MEAD) == 1), "a warm day did not make mead");
    // Drunk cold, on a full stomach: warmer, and the jug back.
    s.server().chill_player(primitive_shared::body::CHILLED);
    let slot = slot_of(&s, t::BLOCK_JUG_MEAD).expect("the mead");
    s.send(ClientMessage::Eat { slot: slot as u8 });
    assert!(s.until(3.0, |s| s.inventory.count(t::BLOCK_JUG) == 1), "the mead was not drunk, or its jug kept");
    let warm = s.server().player_body_c().expect("a body");
    assert!(warm > primitive_shared::body::CHILLED + 2.0, "the mead warmed nobody: {warm}");
    // Pemmican: the rack's meat, fat and berries, pounded by hand.
    s.give(t::BLOCK_DRIED_MEAT, 2);
    s.give(t::BLOCK_FAT, 1);
    s.give(t::BLOCK_BERRIES, 1);
    craft(&mut s, "pemmican");
    assert!(s.until(3.0, |s| s.inventory.count(t::BLOCK_PEMMICAN) == 2), "no pemmican was pounded");
    no_corrections(&s);
}

#[test]
fn a_knife_takes_bark_off_a_birch_and_a_willow_and_bast_off_a_nettle_and_the_bark_binds_a_bruise() {
    use primitive_shared::injury::{Kind, Part, Treatment};
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    s.build(&[
        ((x0 + 2, GROUND + 1, z), t::BLOCK_BIRCH_LOG),
        ((x0 + 2, GROUND + 2, z), t::BLOCK_BIRCH_LOG),
        ((x0, GROUND + 1, z + 2), t::BLOCK_WILLOW_LOG),
        ((x0, GROUND + 2, z + 2), t::BLOCK_WILLOW_LOG),
        ((x0 - 2, GROUND + 1, z), t::BLOCK_NETTLE),
    ]);
    s.give(t::BLOCK_FLINT_KNIFE, 1);
    s.select(t::BLOCK_FLINT_KNIFE);
    s.look_at(DVec3::new(x0 as f64 + 2.0, GROUND as f64 + 2.2, z as f64 + 0.5));
    s.use_aimed();
    assert!(s.until(3.0, |s| s.inventory.count(t::BLOCK_BIRCH_BARK) == 1), "the birch gave no bark");
    s.look_at(DVec3::new(x0 as f64 + 0.5, GROUND as f64 + 2.2, z as f64 + 2.0));
    s.use_aimed();
    assert!(s.until(3.0, |s| s.inventory.count(t::BLOCK_WILLOW_BARK) == 1), "the willow gave no bark");
    assert_eq!(s.inventory.count(t::BLOCK_RESIN), 0, "a hardwood bled resin");
    // The nettle, cut with the knife: bast where the fibre would have been.
    let nettle = (x0 - 2, GROUND + 1, z);
    s.look_at(DVec3::new(nettle.0 as f64 + 0.5, nettle.1 as f64 + 0.3, nettle.2 as f64 + 0.5));
    s.input.breaking = true;
    let cut = s.until(8.0, |s| s.block(nettle) == Some(t::BLOCK_AIR));
    s.input.breaking = false;
    assert!(cut, "the nettle was not cut");
    s.seconds(0.6);
    s.pick_up_round(3.5);
    assert!(s.until(4.0, |s| s.inventory.count(t::BLOCK_NETTLE_BAST) == 1), "the nettle gave no bast");
    assert_eq!(s.inventory.count(t::BLOCK_FIBER), 0, "the knife took fibre as well as bast");
    // A bruised leg, and the bark bound on it.
    s.server().injure(Part::LeftLeg, Kind::Bruise, 0.8);
    s.seconds(0.3);
    let slot = slot_of(&s, t::BLOCK_WILLOW_BARK).expect("the bark");
    s.send(ClientMessage::TreatInjury { slot: slot as u8, part: Part::LeftLeg.index() as u8 });
    let bound = s.until(3.0, |s| {
        s.server()
            .player_injuries()
            .is_some_and(|w| w.wound(Part::LeftLeg, Kind::Bruise).dressed == Some(Treatment::WillowBark))
    });
    assert!(bound, "the bark was not bound on the bruise");
    assert!(s.until(2.0, |s| s.inventory.count(t::BLOCK_WILLOW_BARK) == 0), "the bark was not spent");
    no_corrections(&s);
}

// ---------------------------------------------------------------- steps

/// Which way is *up* a step of this facing: the side its riser stands on
/// (`geometry::step_boxes`), as a unit step in x and z.
fn up_of(facing: Facing) -> (i32, i32) {
    match facing {
        Facing::North => (0, 1),
        Facing::East => (-1, 0),
        Facing::South => (0, -1),
        Facing::West => (1, 0),
    }
}

/// Holds forward along `yaw` until `done` or `seconds`, and answers every
/// rise of the feet from one frame to the next.
fn walk_until(s: &mut Scenario, yaw: f32, seconds: f32, done: impl Fn(&Scenario) -> bool) -> Vec<f64> {
    s.face(yaw);
    s.hold(Action::Forward);
    let mut rises = Vec::new();
    let mut last = s.feet().y;
    for _ in 0..(seconds / FRAME) as usize {
        s.frame();
        let y = s.feet().y;
        if y > last + 1e-4 {
            rises.push(y - last);
        }
        last = y;
        if done(s) {
            break;
        }
    }
    s.release_all();
    s.seconds(0.4);
    rises
}

/// **Up and down a flight of every kind of step, from each of the four
/// sides it can face, straight and at a slant, with the server watching.**
///
/// "у ступенек странная коллизия": a flight is three steps on a rising
/// fill, five cells wide, to a landing. Each is climbed from its low side
/// and walked back down, head-on and twenty-five degrees off, and every
/// frame's rise is at most a step's height -- never the whole block a
/// riser caught by the wrong side would give -- and nothing is ever
/// corrected. The kinds take turns by facing so every material and every
/// facing is walked.
#[test]
fn every_kind_of_step_is_walked_up_and_down_from_every_side_without_a_correction() {
    let mut s = Scenario::new();
    let (x0, z0) = FIELD;
    let g = GROUND + 1;
    for (i, facing) in FACINGS.into_iter().enumerate() {
        let kind = STEP_KINDS[i % STEP_KINDS.len()];
        let roof = STEP_KINDS[(i + 2) % STEP_KINDS.len()];
        for (j, kind) in [kind, roof].into_iter().enumerate() {
            let (ux, uz) = up_of(facing);
            let (px, pz) = (uz.abs(), ux.abs());
            let base = (x0 + 12 * i as i32 - 6, z0 + 12 * j as i32);
            let mut cells = Vec::new();
            for w in -2..=2 {
                for k in 1..=3 {
                    let (x, z) = (base.0 + ux * k + px * w, base.1 + uz * k + pz * w);
                    for y in g..g + k - 1 {
                        cells.push(((x, y, z), t::BLOCK_PLANKS));
                    }
                    cells.push(((x, g + k - 1, z), t::faced(kind, facing)));
                }
                for k in 4..=5 {
                    for y in g..g + 3 {
                        cells.push(((base.0 + ux * k + px * w, y, base.1 + uz * k + pz * w), t::BLOCK_PLANKS));
                    }
                }
            }
            s.stand_at(feet_on(base.0 - ux, base.1 - uz));
            s.build(&cells);
            let up_yaw = (uz as f32).atan2(ux as f32);
            for slant in [0.0_f32, 25.0, -25.0] {
                let yaw = up_yaw + slant.to_radians();
                s.stand_at(feet_on(base.0 - ux, base.1 - uz));
                let landing = f64::from(g + 3);
                let rises = walk_until(&mut s, yaw, 6.0, |s| (s.feet().y - landing).abs() < 0.01 && s.player.grounded);
                let biggest = rises.iter().copied().fold(0.0, f64::max);
                assert!(
                    (s.feet().y - landing).abs() < 0.05,
                    "{kind} {facing:?} slant {slant}: the climb did not reach the landing, stuck at {:?}",
                    s.feet()
                );
                assert!(
                    biggest <= f64::from(primitive_shared::geometry::PLAYER_STEP_HEIGHT) + 0.02,
                    "{kind} {facing:?} slant {slant}: one frame lifted the player {biggest:.3}: {rises:?}"
                );
                // And down again, facing the other way.
                let ground = f64::from(g);
                walk_until(&mut s, yaw + std::f32::consts::PI, 6.0, |s| (s.feet().y - ground).abs() < 0.01 && s.player.grounded);
                assert!(
                    (s.feet().y - ground).abs() < 0.05,
                    "{kind} {facing:?} slant {slant}: the walk down stopped at {:?}",
                    s.feet()
                );
            }
        }
    }
    no_corrections(&s);
}

/// **Into the corner of two flights and out again, on the diagonal**: an
/// outside corner, where the two flights' risers meet at a post, and an
/// inside one, where they run round the corner. Each is one course of
/// steps round a landing a block up; the walk goes at the corner along the
/// diagonal, reaches the landing, and comes back down, never lifted more
/// than a step in a frame and never corrected. The corner shape is decided
/// from the neighbours by the client's collider and the server's alike
/// (`geometry::step_shape`), and a corner the two disagreed about would be
/// a rubber-band here.
#[test]
fn the_corners_of_a_flight_are_walked_up_and_down_on_the_diagonal_without_a_correction() {
    let mut s = Scenario::new();
    let (x0, z0) = FIELD;
    let g = GROUND + 1;
    // Outside: a west-facing flight along z and a south-facing one along x,
    // their risers toward the landing in the angle between them.
    let (ox, oz) = (x0 + 4, z0 + 6);
    // Inside: the same two directions of rise with the landing round the
    // outside of the L, so the walker comes at the corner from inside it.
    let (ix, iz) = (x0 + 16, z0 + 6);
    s.stand_at(feet_on(ox - 3, oz + 3));
    let mut cells = Vec::new();
    for d in 0..4 {
        cells.push(((ox, g, oz - d), t::faced(t::BLOCK_PLANK_STAIRS, Facing::West)));
        cells.push(((ox + 1 + d, g, oz), t::faced(t::BLOCK_TILE_ROOF, Facing::South)));
        cells.push(((ix, g, iz - d), t::faced(t::BLOCK_COBBLESTONE_STAIRS, Facing::West)));
        cells.push(((ix - 1 - d, g, iz), t::faced(t::BLOCK_THATCH_ROOF, Facing::North)));
        for e in 1..4 {
            cells.push(((ox + e, g, oz - d - 1), t::BLOCK_PLANKS));
        }
    }
    for x in ix - 4..=ix + 3 {
        for z in iz - 4..=iz + 3 {
            if x > ix || z > iz {
                cells.push(((x, g, z), t::BLOCK_PLANKS));
            }
        }
    }
    s.build(&cells);
    let landing = f64::from(g + 1);
    let ground = f64::from(g);
    for (name, start, yaw) in [
        // From outside the angle, toward the landing in it: +x and -z.
        ("outside", (ox - 2, oz + 2), (-1.0_f32).atan2(1.0)),
        // From the angle, toward the landing round it: +x and +z.
        ("inside", (ix - 2, iz - 2), 1.0_f32.atan2(1.0)),
    ] {
        s.stand_at(feet_on(start.0, start.1));
        let rises = walk_until(&mut s, yaw, 4.0, |s| (s.feet().y - landing).abs() < 0.01 && s.player.grounded);
        let biggest = rises.iter().copied().fold(0.0, f64::max);
        s.shot(&format!("corner_{name}_climbed"));
        assert!((s.feet().y - landing).abs() < 0.05, "{name}: the walk at the corner stopped at {:?}", s.feet());
        assert!(
            biggest <= f64::from(primitive_shared::geometry::PLAYER_STEP_HEIGHT) + 0.02,
            "{name}: one frame lifted the player {biggest:.3}: {rises:?}"
        );
        walk_until(&mut s, yaw + std::f32::consts::PI, 4.0, |s| (s.feet().y - ground).abs() < 0.01 && s.player.grounded);
        assert!((s.feet().y - ground).abs() < 0.05, "{name}: the walk down from the corner stopped at {:?}", s.feet());
    }
    no_corrections(&s);
}

#[test]
fn a_block_set_beside_a_step_keeps_the_face_the_step_does_not_cover() {
    // **"если поставить с блоком, то грань блока будет пустая".** A step
    // counted as a whole block to the mesher, so a cobblestone set beside
    // one lost its whole face toward it -- and the step covers only the
    // lower half of it and a quarter of the upper, so the rest was a hole
    // into the cobblestone, with the grass beyond showing through. Every
    // kind, every facing, a block on each of its four sides: the area of
    // that block's face drawn toward the step is at least what the step
    // leaves open of it.
    let mut s = Scenario::new();
    let (x0, z0) = FIELD;
    let g = GROUND + 1;
    s.stand_at(feet_on(x0, z0));
    let mut cells = Vec::new();
    let mut cases = Vec::new();
    for (k, kind) in STEP_KINDS.into_iter().enumerate() {
        for (f, facing) in FACINGS.into_iter().enumerate() {
            let step = (x0 + 3 + 4 * k as i32, g, z0 + 3 + 4 * f as i32);
            cells.push((step, t::faced(kind, facing)));
            for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let beside = (step.0 + dx, g, step.2 + dz);
                cells.push((beside, t::BLOCK_COBBLESTONE));
                cases.push((kind, facing, beside, (-dx, -dz)));
            }
        }
    }
    s.build(&cells);
    s.seconds(0.5);
    for (kind, facing, cell, (nx, nz)) in cases {
        // The face of `cell` looking along (nx, nz), toward the step.
        let plane = if nx > 0 || nz > 0 { 1024 } else { 0 };
        let axis = if nx != 0 { 0 } else { 2 };
        let at = [cell.0 * 1024, cell.1 * 1024, cell.2 * 1024];
        let area: f64 = triangles_in(&s, cell, cell)
            .iter()
            .filter(|tri| tri.iter().all(|p| p[axis] - at[axis] == plane))
            .map(|tri| {
                let (s_axis, t_axis) = (if axis == 0 { 2 } else { 0 }, 1);
                let a = [f64::from(tri[1][s_axis] - tri[0][s_axis]), f64::from(tri[1][t_axis] - tri[0][t_axis])];
                let b = [f64::from(tri[2][s_axis] - tri[0][s_axis]), f64::from(tri[2][t_axis] - tri[0][t_axis])];
                (a[0] * b[1] - a[1] * b[0]).abs() * 0.5 / (1024.0 * 1024.0)
            })
            .sum();
        assert!(
            area > 0.999,
            "{} facing {facing:?}: the cobblestone at {cell:?} draws {area:.3} of its face toward the step",
            t::block_name(kind)
        );
    }
    let eye = DVec3::new(f64::from(x0) + 1.0, f64::from(g) + 1.62, f64::from(z0) + 1.0);
    look_from(&mut s, eye, DVec3::new(f64::from(x0) + 5.0, f64::from(g) + 0.5, f64::from(z0) + 5.0));
    s.shot("steps_beside_blocks");
    no_corrections(&s);
}

#[test]
fn nothing_is_put_or_set_down_over_the_air_of_a_partial_top() {
    // **"исправь баг наложения мешей и 3D-моделей на неполные блоки".** A
    // thing that rests on the block below is drawn from the floor of its own
    // cell -- the top of a *whole* block. Put on a slab, the tread of a step,
    // a floor dug down a quarter, a heap of a handful or a campfire, a chair
    // stood half a block over the slab and a knife lay in the air over the
    // tread, sunk into nothing and floating at once. They are refused there
    // now (`types::has_full_top`, `types::can_grow_on`), and the same things
    // on a whole floor still go down -- which is what says the refusal is
    // the rule and not a harness that places nothing.
    let mut s = Scenario::new();
    let (x0, z0) = FIELD;
    let g = GROUND + 1;
    s.stand_at(feet_on(x0, z0));
    let dug = primitive_shared::dig::next_bite(t::BLOCK_DIRT, primitive_shared::dig::Side::PosY).expect("dirt bites");
    let grounds = [
        t::BLOCK_STONE,
        t::BLOCK_TILE_SLAB,
        t::faced(t::BLOCK_PLANK_STAIRS, Facing::West),
        dug,
        primitive_shared::dig::heaped(t::BLOCK_DIRT),
        t::BLOCK_CAMPFIRE,
    ];
    // Grounds along z, two cells in front of the player, one per row.
    let ground_at = |i: usize| (x0 + 2, g, z0 - 5 + 2 * i as i32);
    s.build(&grounds.iter().enumerate().map(|(i, &b)| (ground_at(i), b)).collect::<Vec<_>>());
    s.give(t::BLOCK_CHAIR, 8);
    s.give(t::BLOCK_BARREL, 8);
    s.give(t::BLOCK_PEAT, 8);
    for (i, &ground) in grounds.iter().enumerate() {
        let cell = ground_at(i);
        let over = (cell.0, cell.1 + 1, cell.2);
        s.stand_at(feet_on(x0, cell.2));
        // Where a player aims to put a thing on a step: its tread.
        let aim = if t::is_step(ground) {
            DVec3::new(f64::from(cell.0) + 0.25, f64::from(cell.1) + 0.5, f64::from(cell.2) + 0.5)
        } else {
            let top = f64::from(t::collision_height(ground));
            DVec3::new(f64::from(cell.0) + 0.5, f64::from(cell.1) + top, f64::from(cell.2) + 0.5)
        };
        for (thing, set_down) in [(t::BLOCK_CHAIR, false), (t::BLOCK_BARREL, false), (t::BLOCK_PEAT, true)] {
            s.select(thing);
            s.look_at(aim);
            assert_eq!(s.aimed().map(|(c, _)| c), Some(cell), "not aiming at the {}", t::block_name(ground));
            if set_down {
                s.hold(Action::Sprint);
            }
            s.use_aimed();
            s.release_all();
            s.seconds(0.6);
            let there = s.server().block_at(over.0, over.1, over.2);
            // ...except a thing set down, which has no foot to hang and lies
            // on any level top at its height (`types::set_down_drop`): the
            // slab, the tread, the floor dug down and the heap. Not the fire.
            // And a thing on legs -- the chair, the barrel -- stands on any
            // level top a cell across, drawn and collided at its height
            // (`types::standing_drop`): the slab, the dug floor, the heap, but
            // not the tread, where two legs would be in the riser. It was
            // refused on every lip of a hillside once.
            let whole = ground == t::BLOCK_STONE
                || (set_down && t::set_down_drop(ground).is_some())
                || (t::is_standing_model(thing) && t::standing_drop(ground).is_some());
            let went = there.is_some_and(|b| !t::is_air(b));
            assert_eq!(
                went,
                whole,
                "a {} {} a {}: the cell over it holds {:?}",
                t::block_name(thing),
                if whole { "was refused on" } else { "went down over" },
                t::block_name(ground),
                there.map(t::block_name)
            );
            if went {
                s.server().place_block(over.0, over.1, over.2, t::BLOCK_AIR);
                s.until(3.0, |s| s.block(over).is_some_and(t::is_air));
            }
        }
    }
    let eye = DVec3::new(f64::from(x0) - 1.0, f64::from(g) + 2.2, f64::from(z0));
    look_from(&mut s, eye, DVec3::new(f64::from(x0) + 2.5, f64::from(g) + 0.5, f64::from(z0)));
    s.shot("nothing_over_partial_tops");
    no_corrections(&s);
}

#[test]
fn a_thing_set_down_on_a_lip_a_slab_and_a_stair_lies_on_it_and_is_picked_up_again() {
    // **"через шифт можно ставить только на полные блоки".** Setting down
    // asked for a whole top, and the ground is full of tops that are not:
    // the lip every generated slope is edged with, a slab, a stair. A knife
    // goes down on each, is drawn and aimed at on the surface it lies on --
    // not a quarter or half a block over it -- and comes back to the hand.
    let mut s = Scenario::new();
    let (x0, z0) = FIELD;
    let g = GROUND + 1;
    let lip = primitive_shared::dig::lowered(t::BLOCK_GRASS, 1);
    s.stand_at(feet_on(x0, z0));
    let grounds = [lip, t::BLOCK_TILE_SLAB, t::faced(t::BLOCK_PLANK_STAIRS, Facing::West)];
    let ground_at = |i: usize| (x0 + 2, g, z0 - 3 + 3 * i as i32);
    s.build(&grounds.iter().enumerate().map(|(i, &b)| (ground_at(i), b)).collect::<Vec<_>>());
    s.give(t::BLOCK_COPPER_KNIFE, 4);
    for (i, &ground) in grounds.iter().enumerate() {
        let cell = ground_at(i);
        let over = (cell.0, cell.1 + 1, cell.2);
        let top = if t::is_step(ground) { 0.5 } else { 1.0 - t::set_down_drop(ground).expect("no floor") };
        s.stand_at(feet_on(x0, cell.2));
        // At the top a player can see: the tread of the stair, toward them.
        let across = if t::is_step(ground) { 0.25 } else { 0.5 };
        let aim = DVec3::new(f64::from(cell.0) + across, f64::from(cell.1) + f64::from(top), f64::from(cell.2) + 0.5);
        s.select(t::BLOCK_COPPER_KNIFE);
        s.look_at(aim);
        // **Given the frames the cell takes to arrive.** Asked at once, it
        // was asked of a chunk a busy machine had not meshed yet, and the
        // full suite saw "not aiming" about one run in two.
        s.until(2.0, |s| s.aimed().map(|(c, _)| c) == Some(cell));
        assert_eq!(s.aimed().map(|(c, _)| c), Some(cell), "not aiming at the {}", t::block_name(ground));
        let before = s.inventory.count(t::BLOCK_COPPER_KNIFE);
        s.hold(Action::Sprint);
        s.use_aimed();
        s.release_all();
        let laid = s.until(3.0, |s| s.chunks.set_down_laid().any(|(c, _, item, _)| c == over && t::block_kind(item) == t::BLOCK_COPPER_KNIFE));
        assert!(laid, "a knife was not set down on a {}: {:?}", t::block_name(ground), s.block(over).map(t::block_name));
        let (_, _, _, rest) = s.chunks.set_down_laid().find(|&(c, ..)| c == over).expect("laid");
        let lies_at = f64::from(over.1) + f64::from(rest[1]);
        let surface = f64::from(cell.1) + f64::from(top);
        assert!(
            (lies_at - surface).abs() < 1e-4,
            "a knife on a {} is drawn at {lies_at}, the surface is at {surface}",
            t::block_name(ground)
        );
        // Drawn over the tread, not the riser: the front half of a stair
        // facing west is its -x half.
        if t::is_step(ground) {
            assert!(rest[0] < 0.0 && rest[2].abs() < 1e-6, "a knife on a stair lies at {rest:?}, not on its tread");
        }
        // Aimed at where it lies, and taken back.
        let knife = DVec3::new(
            f64::from(over.0) + 0.5 + f64::from(rest[0]),
            lies_at + 0.05,
            f64::from(over.2) + 0.5 + f64::from(rest[2]),
        );
        s.look_at(knife);
        assert_eq!(s.aimed().map(|(c, _)| c), Some(over), "the knife on a {} is not aimed at", t::block_name(ground));
        s.shot(&format!("set_down_on_{}", ["lip", "slab", "stair"][i]));
        s.use_aimed();
        s.release_all();
        let back = s.until(3.0, |s| s.inventory.count(t::BLOCK_COPPER_KNIFE) == before && s.block(over).is_some_and(t::is_air));
        assert!(back, "the knife on a {} did not come back to the hand", t::block_name(ground));
    }
    no_corrections(&s);
}

/// **"предметы не подбираются, если их выкинул игрок".** A stack thrown a
/// little ahead lands inside the thrower's reach, and the thrower walked
/// onto it and it stayed on the ground -- under the timers that kept a throw
/// from being walked straight back up. There is no walking things up now:
/// standing still or walking over it, a throw stays down (that is the
/// firepit), and a hand reaching for it takes it -- the thrower's, or a
/// friend's for the next throw.
#[test]
fn a_stack_thrown_ahead_stays_down_until_a_hand_takes_it_the_throwers_or_a_friends() {
    let mut host = Scenario::new();
    let mut friend = host.join("friend");
    let (x0, z) = FIELD;
    let stone = t::BLOCK_COBBLESTONE;
    host.stand_at(feet_on(x0, z));
    friend.stand_at(feet_on(x0 + 8, z));
    // The same four both times: the second throw is what the first one
    // brought back.
    let throw = |host: &mut Scenario| {
        if host.inventory.count(stone) == 0 {
            host.give(stone, 4);
        }
        host.select(stone);
        // Ahead and down, the way a stack is let go at the ground in front.
        host.look_at(DVec3::new(x0 as f64 + 1.5, GROUND as f64 + 1.0, z as f64 + 0.5));
        // Long enough for the server to have the look: a throw goes where
        // the server thinks the head is pointing.
        host.seconds(0.3);
        host.send(ClientMessage::DropSlot { slot: host.input.hotbar_slot as u8, whole_stack: true });
    };

    throw(&mut host);
    host.until_both(&mut friend, 2.5, |_, _| false);
    assert_eq!(host.inventory.count(stone), 0, "a thrower standing still took the throw straight back");
    let feet = host.feet();
    let lies = host.server().items_of(stone);
    assert!(
        lies.iter().any(|at| ((at.0 - feet.x).powi(2) + (at.2 - feet.z).powi(2)).sqrt() < 1.4),
        "the throw landed out of reach, which never was the bug: {lies:?} from {feet:?}"
    );
    // Walked over, it stays down: things are bent down for now.
    host.face(0.0);
    host.hold(Action::Forward);
    host.until_both(&mut friend, 1.0, |_, _| false);
    host.release_all();
    assert_eq!(host.inventory.count(stone), 0, "walking over the throw picked it up");
    // Back to it, and bent down for.
    let at = host.server().items_of(stone)[0];
    host.stand_at((at.0 + 1.2, f64::from(GROUND + 1), at.2));
    host.pick_up_at(DVec3::new(at.0, at.1, at.2));
    let back = host.until_both(&mut friend, 3.0, |h, _| h.inventory.count(stone) == 4);
    assert!(back, "the thrower reached for their throw and it stayed on the ground: {:?}", host.server().items_of(stone));

    host.stand_at(feet_on(x0, z));
    throw(&mut host);
    host.until_both(&mut friend, 1.5, |_, _| false);
    friend.stand_at(feet_on(x0 + 3, z));
    let at = host.server().items_of(stone)[0];
    friend.pick_up_at(DVec3::new(at.0, at.1, at.2));
    let took = host.until_both(&mut friend, 4.0, |_, f| f.inventory.count(stone) == 4);
    assert!(took, "a friend reached for the host's throw and it stayed on the ground: {:?}", host.server().items_of(stone));
    assert_eq!(host.inventory.count(stone), 0, "the host took back what the friend was walking to");
    no_corrections(&host);
    no_corrections(&friend);
}

/// Looks from `eye` at `target` for a picture, without moving the body.
fn look_from(s: &mut Scenario, eye: DVec3, target: DVec3) {
    let dir = (target - eye).as_vec3().normalize();
    s.camera.position = eye;
    s.camera.yaw = dir.z.atan2(dir.x);
    s.camera.pitch = dir.y.asin();
}

const STEP_KINDS: [BlockId; 5] =
    [t::BLOCK_PLANK_STAIRS, t::BLOCK_COBBLESTONE_STAIRS, t::BLOCK_TILE_ROOF, t::BLOCK_THATCH_ROOF, t::BLOCK_BRANCH_ROOF];
const FACINGS: [Facing; 4] = [Facing::North, Facing::East, Facing::South, Facing::West];

/// **Every step, every facing, alone, in rows, at corners, against a wall
/// and stacked**, from eye height on four sides and from above, through the
/// real renderer. A diagnostic, not a check:
///
/// ```text
/// PRIMITIVE_SCENARIO_SHOTS=<absolute dir> cargo test -p primitive_client --lib scenario::tests::a_gallery_of_steps -- --ignored --nocapture
/// ```
#[test]
#[ignore]
fn a_gallery_of_steps() {
    let mut s = Scenario::new();
    let (x0, z0) = FIELD;
    let g = GROUND + 1;
    s.stand_at(feet_on(x0 + 16, z0 + 8));
    let mut cells = Vec::new();
    // Kinds along x, facings along z: every one alone.
    for (k, kind) in STEP_KINDS.into_iter().enumerate() {
        for (f, facing) in FACINGS.into_iter().enumerate() {
            cells.push(((x0 + 3 * k as i32, g, z0 + 3 * f as i32), t::faced(kind, facing)));
        }
    }
    // Rows of four, one per facing: north and south along x, east and west
    // along z.
    let rx = x0 + 18;
    for facing in FACINGS {
        for i in 0..4 {
            let (x, z) = match facing {
                Facing::North => (rx + i, z0),
                Facing::South => (rx + i, z0 + 3),
                Facing::East => (rx + 6, z0 + 6 + i),
                Facing::West => (rx + 9, z0 + 6 + i),
            };
            cells.push(((x, g, z), t::faced(t::BLOCK_PLANK_STAIRS, facing)));
        }
    }
    // Corners: an L of steps meeting with the low sides outward (the
    // corner an outside one) and one with them inward (an inside one).
    let cx = x0 + 30;
    for (i, kind) in [t::BLOCK_PLANK_STAIRS, t::BLOCK_TILE_ROOF].into_iter().enumerate() {
        let z = z0 + 7 * i as i32;
        for d in 0..4 {
            cells.push(((cx, g, z + d), t::faced(kind, Facing::West)));
            cells.push(((cx + 1 + d, g, z + 3), t::faced(kind, Facing::South)));
            cells.push(((cx + 10, g, z + d), t::faced(kind, Facing::West)));
            cells.push(((cx + 6 + d, g, z + 3), t::faced(kind, Facing::North)));
        }
    }
    // A roof: two slopes meeting at a ridge, two courses high.
    let px = x0 + 12;
    let pz = z0 + 16;
    for d in 0..4 {
        for h in 0..2 {
            cells.push(((px + h, g + h, pz + d), t::faced(t::BLOCK_TILE_ROOF, Facing::West)));
            cells.push(((px + 3 - h, g + h, pz + d), t::faced(t::BLOCK_TILE_ROOF, Facing::East)));
        }
    }
    // A staircase up to a wall, and steps stacked on steps.
    let (wx, wz) = (x0, z0 + 16);
    for k in 0..3 {
        for y in g..g + k {
            cells.push(((wx + k, y, wz), t::BLOCK_PLANKS));
        }
        cells.push(((wx + k, g + k, wz), t::faced(t::BLOCK_COBBLESTONE_STAIRS, Facing::West)));
    }
    for y in g..g + 4 {
        cells.push(((wx + 3, y, wz), t::BLOCK_PLANKS));
    }
    for y in g..g + 3 {
        cells.push(((wx + 6, y, wz), t::faced(t::BLOCK_PLANK_STAIRS, Facing::West)));
    }
    s.build(&cells);
    s.seconds(0.5);

    let eye_h = f64::from(g) + 1.62;
    let shoot = |s: &mut Scenario, name: &str, centre: DVec3, dist: f64| {
        for (i, (dx, dz)) in [(-1.0, -0.6), (0.6, -1.0), (1.0, 0.6), (-0.6, 1.0)].into_iter().enumerate() {
            let eye = DVec3::new(centre.x + dx * dist, eye_h, centre.z + dz * dist);
            look_from(s, eye, centre);
            s.shot(&format!("{name}_side{i}"));
        }
        look_from(s, centre + DVec3::new(-0.8, dist, -0.5), centre);
        s.shot(&format!("{name}_above"));
    };
    let c = |x: f64, z: f64| DVec3::new(x, f64::from(g) + 0.5, z);
    shoot(&mut s, "alone", c(f64::from(x0) + 7.5, f64::from(z0) + 5.0), 9.0);
    for (k, _) in STEP_KINDS.iter().enumerate() {
        let at = c(f64::from(x0) + 3.0 * k as f64 + 0.5, f64::from(z0) + 3.5);
        look_from(&mut s, at + DVec3::new(-1.6, 1.3, -2.2), at);
        s.shot(&format!("kind{k}_close"));
    }
    shoot(&mut s, "rows", c(f64::from(rx) + 5.0, f64::from(z0) + 5.0), 8.0);
    shoot(&mut s, "corners", c(f64::from(cx) + 5.5, f64::from(z0) + 5.0), 9.0);
    // Each corner close, from outside the L and from inside it.
    for (i, _) in ["plank", "tile"].iter().enumerate() {
        let z = f64::from(z0 + 7 * i as i32) + 3.5;
        for (name, x, out) in [("outside", f64::from(cx) + 0.5, (-1.0, 1.0)), ("inside", f64::from(cx + 10) + 0.5, (1.0, 1.0))] {
            let at = c(x, z);
            look_from(&mut s, at + DVec3::new(out.0 * 2.2, 2.0, out.1 * 2.2), at);
            s.shot(&format!("corner{i}_{name}_from_out"));
            look_from(&mut s, at + DVec3::new(-out.0 * 2.2, 2.0, -out.1 * 2.2), at);
            s.shot(&format!("corner{i}_{name}_from_in"));
        }
    }
    shoot(&mut s, "roof", c(f64::from(px) + 2.0, f64::from(pz) + 2.0), 6.0);
    shoot(&mut s, "wall", c(f64::from(wx) + 3.0, f64::from(wz) + 0.5), 6.0);
}

/// The same server with the keepalive and the timeout at their floor (a
/// second and two), so a pause twice as long as the timeout is four
/// seconds of a test rather than a minute -- what is being tested is the
/// pause being longer than the timeout, not how long either is.
/// A world that times a silent client out in two seconds -- **and whose
/// server keeps its own wall clock**, unlike every other scenario's.
///
/// The two scenarios below are the only ones whose subject is that clock:
/// what the world does while nobody draws a frame. A server that ticked
/// only when a frame asked would make both of them pass by saying
/// nothing -- no frames, so of course nothing happened. See
/// `Scenario::with_a_server_on_its_own_clock`.
fn impatient_world() -> Scenario {
    Scenario::with_a_server_on_its_own_clock(primitive_server::settings::ServerSettings {
        keepalive_interval_secs: 1.0,
        client_timeout_secs: 2.0,
        ..super::scenario_settings()
    })
}

fn kicks(s: &Scenario) -> Vec<&ServerMessage> {
    s.heard.iter().filter(|m| matches!(m, ServerMessage::Kick(_))).collect()
}

fn around(s: &Scenario, feet: DVec3) -> Vec<Option<BlockId>> {
    let (x, y, z) = (feet.x.floor() as i32, feet.y.floor() as i32, feet.z.floor() as i32);
    let mut cells = Vec::new();
    for dx in -2..=2 {
        for dz in -2..=2 {
            for dy in -2..=1 {
                cells.push(s.block((x + dx, y + dy, z + dz)));
            }
        }
    }
    cells
}

/// What a player coming back to the game would check: still in it, still
/// where they were, the ground still the ground, and nobody pulled them.
fn came_back_to_the_same_world(s: &Scenario, feet: DVec3, ground: &[Option<BlockId>]) {
    assert!(kicks(s).is_empty(), "the player was thrown out for putting the game down: {:?}", kicks(s));
    let on_server = s.server().position_of("scenario").expect("the player is no longer on the server");
    assert!(
        DVec3::new(on_server.0, on_server.1, on_server.2).distance(feet) < 0.1,
        "the server has the player somewhere else: {on_server:?}, not {feet:?}"
    );
    assert!(s.feet().distance(feet) < 0.1, "the player moved while the game was down: {:?}", s.feet());
    assert_eq!(around(s, feet), ground, "the ground changed while the game was down");
    no_corrections(s);
}

#[test]
fn minimising_the_game_on_a_phone_is_not_a_disconnection() {
    // "ошибка internal server error на Android при сворачивании": the
    // activity went to the background, the loop stopped answering, and the
    // embedded server -- still ticking -- timed its only player out. Now
    // `Suspended` holds the server still (`hold_the_world`), and this is
    // that: the frames stop, the server is held, the frames start again.
    let mut s = impatient_world();
    s.stand_at(feet_on(FIELD.0, FIELD.1));
    s.seconds(1.0);
    let feet = s.feet();
    let ground = around(&s, feet);

    s.server().set_paused(true);
    std::thread::sleep(Duration::from_millis(200));
    let held_at = s.server().ticks();
    std::thread::sleep(Duration::from_secs(4));
    assert!(s.server().ticks() <= held_at + 1, "the world ran on while the game was in the background");
    // Resumed: the first frame that draws lets the world go.
    s.server().set_paused(false);
    s.seconds(3.0);

    came_back_to_the_same_world(&s, feet, &ground);
}

#[test]
fn a_computer_that_slept_wakes_up_still_in_the_world() {
    // "...или на ПК при сне": the whole process froze, the server's clock
    // counted the sleep, and its first tick awake found the player silent
    // for all of it. The tick loop's thread is stopped here the way sleep
    // stops it, and the client says nothing for as long.
    let mut s = impatient_world();
    s.stand_at(feet_on(FIELD.0, FIELD.1));
    s.seconds(1.0);
    let feet = s.feet();
    let ground = around(&s, feet);

    s.server().stall_tick_loop_for(Duration::from_secs(4));
    std::thread::sleep(Duration::from_secs(4));
    s.seconds(3.0);

    came_back_to_the_same_world(&s, feet, &ground);
}

/// **A player standing still through slow frames is not timed out.** The
/// same short fuse -- a ping a second, out after two seconds of silence --
/// on the server every other scenario has, whose ticks come from the
/// frames, and every frame fifty milliseconds of wall longer than it should
/// be: a debug build with three more copies of itself beside it. Standing
/// still, a player sends no transform, so all they say is the answer to each
/// ping, a second of ticks apart -- four seconds of this wall. The server
/// counted that silence by the wall and threw them out after the first one;
/// see the keepalive in the server's tick loop.
#[test]
fn a_player_standing_still_through_slow_frames_is_not_timed_out() {
    let mut s = Scenario::with_long_frames(
        primitive_server::settings::ServerSettings {
            keepalive_interval_secs: 1.0,
            client_timeout_secs: 2.0,
            ..super::scenario_settings()
        },
        1,
    );
    s.stand_at(feet_on(FIELD.0, FIELD.1));
    s.seconds(1.0);
    let feet = s.feet();
    let ground = around(&s, feet);
    for _ in 0..(3.0 / FRAME) as usize {
        std::thread::sleep(Duration::from_millis(50));
        s.frame();
    }
    came_back_to_the_same_world(&s, feet, &ground);
}

// ------------------------------------------------------------- the storm

/// A lone tree standing on the field: four logs and a crown over them.
///
/// Planted rather than found, for the reason the huts and the anvils in
/// these scenarios are: what is being tested is what a bolt does to a
/// tree, and a scenario that had to go and look for one would fail for
/// the wrong reason on a seed that grew none in sight.
fn plant_a_tree(s: &mut Scenario, x: i32, z: i32) -> (i32, i32, i32) {
    let trunk_top = (x, GROUND + 4, z);
    for y in GROUND + 1..=trunk_top.1 {
        s.server().place_block(x, y, z, t::BLOCK_LOG);
    }
    for dx in -1..=1 {
        for dz in -1..=1 {
            s.server().place_block(x + dx, GROUND + 5, z + dz, t::BLOCK_LEAVES);
        }
    }
    s.seconds(0.5);
    trunk_top
}

#[test]
fn a_bolt_out_of_a_storm_sets_a_lone_tree_alight_and_the_client_sees_the_flash() {
    // «добавь грозу с молниями». A storm was a darker shower with an
    // ambience track of thunder over it, and nothing in the world ever
    // happened. What a bolt does is here: it finds the tallest thing, it
    // lights it, and the wildfire takes it from there.
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    let tree = plant_a_tree(&mut s, x0 + 6, z);
    s.server().console_command("/weather storm");
    s.seconds(0.5);

    let said = s.server().console_command(&format!("/lightning {} {}", tree.0, tree.2));
    assert!(said.iter().any(|line| line.contains("struck")), "the bolt was refused: {said:?}");

    // **The crown flashes and the trunk burns.** A bolt that lit only the
    // leaves would be a tree struck by lightning that did not burn, which
    // is the one thing everybody knows lightning does -- see `strike`.
    let alight = s.until(3.0, |s| s.block(tree).map(t::block_kind) == Some(t::BLOCK_BURNING_LOG));
    assert!(alight, "the tree did not catch: {:?}", s.block(tree).map(t::block_name));

    // ...and the client was told, so the sky flashed and the crack is on
    // its way (`ServerMessage::Lightning`).
    assert!(
        s.heard_any(|m| matches!(m, ServerMessage::Lightning { .. })),
        "the client never heard the bolt it was standing under"
    );
    no_corrections(&s);
}

#[test]
fn the_rain_puts_out_the_fire_a_bolt_started() {
    // «сделай горение лесов»: a fire that could not be stopped would be
    // a disaster rather than a risk, and what stops one is water falling
    // on it. The other half of the rule -- that a storm over the desert
    // brings no water and stops nothing -- is
    // `a_storm_over_the_desert_does_not_put_the_fire_out`, where it can
    // be stated against a climate a test can choose.
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    let tree = plant_a_tree(&mut s, x0 + 6, z);
    s.server().console_command("/weather clear");
    s.server().console_command(&format!("/lightning {} {}", tree.0, tree.2));
    let alight = s.until(3.0, |s| s.block(tree).map(t::block_kind) == Some(t::BLOCK_BURNING_LOG));
    assert!(alight, "the tree did not catch under a clear sky");

    // The sky opens, and the tree under it is out as char long before its
    // three minutes are up.
    s.server().console_command("/weather rain");
    let out = s.until(8.0, |s| s.block(tree).map(t::block_kind) == Some(t::BLOCK_CHARRED_LOG));
    assert!(out, "the rain did not put the fire out: {:?}", s.block(tree).map(t::block_name));
    no_corrections(&s);
}

#[test]
fn biometp_steppe_puts_the_player_on_solid_ground_in_the_steppe() {
    // «сделай /biometp». Finding a biome used to be twenty minutes of
    // walking, or a world generated over and over until one turned up
    // under the spawn point -- and a scenario cannot walk at all. See
    // `Command::BiomeTeleport`.
    use primitive_shared::worldgen::Biome;
    let mut s = Scenario::with(primitive_server::settings::ServerSettings {
        world_preset: primitive_shared::worldgen::Preset::Normal,
        ..scenario_settings()
    });
    s.seconds(0.5);
    let from = cell_of(s.feet());
    // **Typed into the chat, the way a player types it**, and not run at
    // the console: the console is not standing anywhere, so it is the
    // one caller this command refuses. A world of your own makes you its
    // operator (`commands::permission_for`), which is what lets the
    // scenario ask at all.
    s.send(ClientMessage::Chat("/biometp steppe".to_string()));

    // Long enough for the search and the teleport.
    s.seconds(2.0);
    assert_ne!(cell_of(s.feet()), from, "the command moved nobody");
    // **Asked of the server, not of the client**, and that is not a
    // dodge: a teleport a kilometre and a half away lands in country
    // nobody has streamed, and where the client *thinks* it is while the
    // chunks are still arriving is a question about the loading screen
    // rather than about the command.
    let landed = s.server().position_of("scenario").expect("the scenario is online");
    let feet = cell_of(DVec3::new(landed.0, landed.1, landed.2));
    assert_eq!(
        s.server().biome_at(feet.0, feet.2),
        Biome::Steppe,
        "the player landed somewhere that is not a steppe"
    );

    // **On the ground**: there is something under the soles, and they
    // are resting on it rather than falling through country nobody has
    // loaded. Asserted as "they stopped" rather than as a cell being
    // solid, because a player standing on a turf lip stands at the
    // *middle* of a cell and the cell under their feet is the lip --
    // which reads as "inside the ground" to anything that only looks at
    // whole blocks, and is the ordinary way to stand on the downs.
    let under = cell_of(DVec3::new(landed.0, landed.1 - 0.6, landed.2));
    assert!(
        s.server().block_at(under.0, under.1, under.2).is_some_and(t::is_collidable),
        "the player landed over a hole: {:?}",
        s.server().block_at(under.0, under.1, under.2).map(t::block_name)
    );
    s.seconds(2.0);
    let rested = s.server().position_of("scenario").expect("the scenario is online");
    assert!(
        (rested.1 - landed.1).abs() < 0.2,
        "the player was still moving two seconds after landing: {} then {}",
        landed.1,
        rested.1
    );
}

// ---------------------------------------------------------------- the shore

#[test]
fn a_player_wades_out_to_a_mussel_bed_strips_it_and_is_left_looking_at_bare_rock() {
    // **The whole of what a shore is worth, played as a player plays it.**
    // Every unit test of `shore::gather` passed while the gesture itself was
    // unreachable: a bed is picked with the right click the berry bush uses
    // (`types::picks_by_hand`), and whether *that* is what a click on this
    // block does is a question about the client's gesture table, the
    // server's `use_block` and the block's own id all agreeing.
    //
    // It also states the thing the mechanic is for: the rock changes picture
    // when the last mussel comes off it, so a stripped headland is something
    // a player can see rather than a number they have to remember.
    use primitive_shared::shore;
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let rock = (x0 + 2, GROUND + 1, z);
    s.stand_at(feet_on(x0, z));
    // **A stick in the hand, and it is not decoration.** The first handful
    // of mussels lands in the selected slot, and from that moment a right
    // click on anything is a player eating raw shellfish (`UseGesture::Eat`
    // outranks the pick) -- which is what this scenario did on its first
    // run, and is also exactly what would happen to a player. Holding
    // something that is not food is the answer both of them have.
    s.give(t::BLOCK_STICK, 1);
    s.select(t::BLOCK_STICK);
    // One cell, and it is the sea floor itself: a bed *is* the rock
    // (`types::BLOCK_MUSSEL_BED`), which is what the generator lays in the
    // shallows (`worldgen::place_seabed`).
    s.build(&[(rock, shore::bed_holding(shore::BED_FULL))]);
    s.look_at_face(rock, (-1, 0, 0));
    assert_eq!(s.aimed().map(|(cell, _)| cell), Some(rock), "not looking at the bed");

    // Once for every mussel on it, and one more for luck: the spare gesture
    // has to give nothing rather than a fifth mussel off a bare rock.
    for _ in 0..usize::from(shore::BED_FULL) + 1 {
        s.use_aimed();
        s.seconds(0.4);
    }
    let want = u32::from(shore::BED_FULL);
    assert!(
        s.until(3.0, |s| s.inventory.count(t::BLOCK_MUSSELS) >= want),
        "the pack holds {} mussels after stripping a bed",
        s.inventory.count(t::BLOCK_MUSSELS)
    );
    assert_eq!(s.inventory.count(t::BLOCK_MUSSELS), want, "a bare rock went on giving");
    // ...and what is left is the other picture, on the client's own copy of
    // the world: this is the half a server-side test cannot see.
    assert!(
        s.until(3.0, |s| s.block(rock) == Some(t::BLOCK_MUSSEL_ROCK)),
        "the rock still looks full: {:?}",
        s.block(rock).map(t::block_name)
    );
    s.shot("mussel_bed_stripped");
    no_corrections(&s);
}

#[test]
fn a_starfish_prised_off_a_flooded_floor_comes_up_in_the_water_and_into_the_pack() {
    // «В море проблемы с выпадением предметов: сломать и получить морскую
    // звезду нельзя.» A starfish gave nothing at all (`blocks`, its row),
    // and the swing at it read as the sea swallowing the drop. Played in
    // water, because water is where the drop has to survive: the cell it
    // leaves is the water it stood in (`types::block_residue`), the drop
    // is born in that water and has to come up where a swimmer's reach is.
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    // A flooded hole two deep in the turf with the player wading in it, and
    // beside them a starfish on a floor a block shallower with water over
    // it: the sea bed in miniature, walled by the ground.
    let star = (x0 + 1, GROUND - 1, z);
    s.stand_at(feet_on(x0, z));
    s.build(&[
        ((x0, GROUND - 1, z), t::BLOCK_WATER),
        ((x0, GROUND, z), t::BLOCK_WATER),
        (star, t::BLOCK_STARFISH),
        ((x0 + 1, GROUND, z), t::BLOCK_WATER),
    ]);
    s.stand_at((f64::from(x0) + 0.5, f64::from(GROUND - 1), f64::from(z) + 0.5));
    s.frames(2);
    // At the flat thing itself, a hair above the floor it lies on.
    s.look_at(DVec3::new(f64::from(star.0) + 0.5, f64::from(star.1) + 0.03, f64::from(star.2) + 0.5));
    // The swing's own aim, which looks through water (`aimed_block_to_mine`);
    // a click from above the surface would be a drink.
    assert_eq!(
        crate::aimed_block_to_mine(&s.chunks, &s.camera).map(|(cell, _)| cell),
        Some(star),
        "the swing does not reach the starfish through the water"
    );
    s.input.breaking = true;
    let gone = s.until(6.0, |s| s.block(star).is_some_and(|b| t::block_kind(b) != t::BLOCK_STARFISH));
    s.input.breaking = false;
    assert!(gone, "the starfish never came off: {:?}", s.block(star).map(t::block_name));
    // ...and is reached for where it came up in the water.
    s.seconds(1.0);
    s.pick_up_round(3.0);
    assert!(
        s.until(6.0, |s| s.inventory.count(t::BLOCK_STARFISH) >= 1),
        "the starfish came off the floor and never reached the pack"
    );
    // ...and the seagrass beside it gives what its row says: dried seagrass,
    // a coast's thatch and bedding (the owner's choice over fibre).
    assert_eq!(t::block_drop(t::BLOCK_SEAGRASS), Some(t::BLOCK_DRIED_SEAGRASS), "seagrass cut under water does not give dried seagrass");
    assert_eq!(t::block_drop(t::BLOCK_SHELL), Some(t::BLOCK_SHELL), "a shell prised off gives nothing");
}

#[test]
fn a_monkey_that_reaches_a_player_holding_food_takes_one_and_the_player_is_told() {
    use primitive_shared::animals::Species;
    // **The troop's whole point, end to end.** A monkey decides in the
    // animals module (`animals::raid`), the theft is settled in the tick loop
    // against a pack the animals cannot reach (`rob_the_hand`), and the
    // player learns about it from a notice -- three parts that have to agree
    // about one event, which is exactly what a scenario is for.
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    s.give(t::BLOCK_APPLE, 3);
    s.select(t::BLOCK_APPLE);
    // Standing still for a moment, so the sign the animals read already says
    // "holding an apple" before the monkey is asked anything.
    s.seconds(0.5);
    let feet = s.feet();
    let at = (feet.x as f32 + 4.0, feet.y as f32, feet.z as f32);
    s.server().spawn_animal(Species::Monkey, at).expect("no monkey would come");

    let robbed = s.until(15.0, |s| {
        s.heard.iter().any(|m| matches!(m, ServerMessage::Notice { what: Notice::MonkeyTakesIt }))
    });
    assert!(robbed, "a monkey stood four blocks from an apple for fifteen seconds and did nothing");
    assert!(
        s.until(2.0, |s| s.inventory.count(t::BLOCK_APPLE) == 2),
        "the monkey took {} apples",
        3 - s.inventory.count(t::BLOCK_APPLE)
    );
    no_corrections(&s);
}

// ---------------------------------------------------------------- the first two minutes

/// What the client's journal knows, rebuilt from the last list the server
/// sent -- which is exactly how `lib.rs` rebuilds it
/// (`ServerMessage::Discovered`). Read through the wire rather than off the
/// server's own state, because the line over the belt is drawn from the
/// client's copy and a client that never got the list would show the wrong
/// prompt forever.
pub(super) fn knowledge(s: &Scenario) -> primitive_shared::discovery::Discovered {
    s.heard
        .iter()
        .rev()
        .find_map(|m| match m {
            ServerMessage::Discovered { kinds } => {
                Some(primitive_shared::discovery::Discovered::from_kinds(kinds.iter().copied()))
            }
            _ => None,
        })
        .unwrap_or_default()
}

/// Breaks whatever is at `cell` with bare hands, the way a player does:
/// look at it, hold the button, and wait for it to go.
fn break_by_hand(s: &mut Scenario, cell: (i32, i32, i32)) {
    // **Aimed until it is actually aimed at.** A pebble and a tuft of grass
    // are sprites that stand on the floor of their cell, so the middle of
    // the cell is over the top of them and the ray goes through -- which is
    // a player squinting at the ground, and the same three heights a player
    // would try.
    let found = [0.12f64, 0.35, 0.6].into_iter().any(|up| {
        s.look_at(DVec3::new(cell.0 as f64 + 0.5, cell.1 as f64 + up, cell.2 as f64 + 0.5));
        s.frame();
        s.aimed().map(|(at, _)| at) == Some(cell)
    });
    assert!(found, "{:?} could not be aimed at", s.block(cell).map(t::block_name));
    s.input.breaking = true;
    let gone = s.until(8.0, |s| s.block(cell).is_none_or(|b| b == t::BLOCK_AIR));
    s.input.breaking = false;
    s.seconds(0.2);
    assert!(gone, "{:?} would not break by hand", s.block(cell).map(t::block_name));
}

/// Breaks what is at `cell` from two steps away and then bends down for
/// what fell.
///
/// **The reach is not a formality.** A break leaves the thing lying on the
/// ground as an item (`spawn_block_drop`); nothing goes straight into the
/// pack but a crop, and nothing is walked up. A test that skipped the reach
/// would be testing a game this is not.
fn take_by_hand(s: &mut Scenario, cell: (i32, i32, i32)) {
    s.stand_at((cell.0 as f64 + 2.5, cell.1 as f64, cell.2 as f64 + 0.5));
    s.seconds(0.3);
    break_by_hand(s, cell);
    s.seconds(0.6);
    s.pick_up_round(3.0);
    s.seconds(0.3);
}

/// **A new player is told the first three things and does them.**
///
/// The player's complaint was that the progression is completely unclear,
/// and its sharpest end is the first two minutes: a meadow, empty hands,
/// and nothing saying which of the ten thousand blocks in sight is the one
/// to touch. The answer is one line over the belt at a time
/// (`ladder::first_step`), and this is that line driven the whole way
/// through the real server -- mined, dropped, learned, sent over the wire
/// and read back off the client's own copy of the knowledge.
///
/// The prompt has to *stop*, which is the second half of the test: a line
/// that is still telling a knapper to pick up a stone is a line every
/// player learns to look past, and then the next one is wasted too.
#[test]
fn a_player_who_has_just_woken_up_is_shown_three_things_to_do_and_then_left_alone() {
    use primitive_shared::ladder::{first_step, FirstStep};

    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let g = GROUND;
    s.stand_at(feet_on(x0, z));
    s.seconds(0.5);
    assert_eq!(first_step(&knowledge(&s)), Some(FirstStep::Stone), "an empty-handed player was told nothing");

    // A stone on the grass, two steps away, and picked up.
    let stone = (x0 + 2, g + 1, z);
    s.build(&[(stone, t::BLOCK_PEBBLE)]);
    s.seconds(0.3);
    take_by_hand(&mut s, stone);
    assert!(s.until(3.0, |s| s.inventory.count(t::BLOCK_PEBBLE) >= 1), "the stone did not come up");
    assert!(
        s.until(3.0, |s| first_step(&knowledge(s)) == Some(FirstStep::Fibre)),
        "the stone was in the pack and the game was still asking for a stone",
    );

    // Tall grass, torn until it gives fibre: a tuft does not always, which
    // is the game and not the test being unlucky.
    let mut tufts = Vec::new();
    for step in 0..8 {
        tufts.push(((x0 + 2, g + 1, z + 1 + step), t::BLOCK_TALL_GRASS));
    }
    s.build(&tufts);
    s.seconds(0.3);
    for &(cell, _) in &tufts {
        if s.inventory.count(t::BLOCK_FIBER) > 0 {
            break;
        }
        take_by_hand(&mut s, cell);
    }
    assert!(s.inventory.count(t::BLOCK_FIBER) > 0, "eight tufts of grass gave no fibre at all");
    assert!(
        s.until(3.0, |s| first_step(&knowledge(s)) == Some(FirstStep::Flake)),
        "fibre was in the pack and the game was still asking for grass",
    );

    // A flint off the gravel, knapped: a third of the strikes shatter the
    // nodule, so there are several of them, exactly as there would be on a
    // riverbank. **Ten, not six.** The die is the server's, from the clock
    // (`acts::crafting`), and with six laid and four or five of them
    // coming up, every one shattering is a chance in seventy: "six nodules
    // and not one flake" went red once in a full run and never alone. Ten
    // is a chance in thirty thousand.
    let flints: Vec<_> = (0..10).map(|n| ((x0 + 3, g + 1, z + 1 + n), t::BLOCK_FLINT)).collect();
    s.build(&flints);
    s.seconds(0.3);
    for &(cell, _) in &flints {
        take_by_hand(&mut s, cell);
    }
    assert!(s.until(3.0, |s| s.inventory.count(t::BLOCK_FLINT) >= 4), "the flint did not come up");
    for _ in 0..10 {
        if s.inventory.count(t::BLOCK_FLINT_FLAKE) > 0 || s.inventory.count(t::BLOCK_FLINT) == 0 {
            break;
        }
        craft(&mut s, "flint flakes");
        s.seconds(0.4);
    }
    assert!(s.inventory.count(t::BLOCK_FLINT_FLAKE) > 0, "ten nodules and not one flake");
    assert!(
        s.until(3.0, |s| first_step(&knowledge(s)).is_none()),
        "all three were done and the game was still prompting: {:?}",
        first_step(&knowledge(&s)),
    );

    // ...and the ladder page agrees with the belt: the stone age is behind
    // this player and the page says what is above it.
    let held = knowledge(&s);
    assert_eq!(
        primitive_shared::ladder::standing_on(&held).map(|r| r.age),
        Some(primitive_shared::ladder::Age::Flint),
        "a knapper's ladder page did not mark the flint age",
    );
    s.shot("first_three_things_done");
    no_corrections(&s);
}

// ---------------------------------------------------------------- winter feed

/// The world's first day of winter, off the calendar.
fn first_winter_day() -> f32 {
    use primitive_shared::season::Season;
    (0..400).map(|q| q as f32 * 0.25).find(|&day| Season::at(day) == Season::Winter).expect("a year with no winter")
}

#[test]
fn hay_built_into_a_stack_by_the_pen_keeps_a_ewe_through_a_winter_week_and_the_ewe_without_one_goes_wild() {
    // **The whole of the winter feed, as a player meets it.** Eight hay
    // built into a stack, the stack set down by the pen, and then a week of
    // winter -- turf that feeds nothing (`husbandry::grazes`) -- in one jump
    // of the calendar, as a week away on the road would be. The ewe by the
    // stack is still tame and fed, and the stack a player looks at is lower
    // by what she ate; the ewe twelve blocks off, on the same turf with
    // nothing put up for her, has gone wild.
    use primitive_shared::animals::Species;
    use primitive_shared::husbandry::Keeping;
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let g = GROUND;
    s.stand_at(feet_on(x0, z));
    s.give(t::BLOCK_HAY, t::HAYSTACK_HOLDS as u32);
    craft(&mut s, "haystack");
    assert!(s.until(3.0, |s| s.inventory.count(t::BLOCK_HAYSTACK) == 1), "eight hay did not build a stack");
    assert_eq!(s.inventory.count(t::BLOCK_HAY), 0, "the stack did not take the hay");
    s.select(t::BLOCK_HAYSTACK);
    let ground = (x0 + 2, g, z);
    s.look_at_face(ground, (0, 1, 0));
    s.use_aimed();
    let stack = (x0 + 2, g + 1, z);
    assert!(
        s.until(3.0, |s| s.block(stack).and_then(t::hay_in_stack) == Some(t::HAYSTACK_HOLDS)),
        "the stack never stood by the pen: {:?}",
        s.block(stack).map(t::block_name)
    );

    // Winter first, and the ewes after: the jump from the world's first
    // day to its first winter is three weeks, and a flock kept before it
    // would have lived those too.
    let winter = first_winter_day();
    s.server().set_world_days(winter + 0.5);
    s.seconds(0.5);
    let tame_here = |at: (f32, f32, f32)| Keeping { trust: 1.0, tame: true, home: Some(at), hunger: 0.0, ..Keeping::wild() };
    let by_stack = ((x0 + 3) as f32 + 0.5, (g + 1) as f32, z as f32 + 0.5);
    let far_off = ((x0 - 12) as f32 + 0.5, (g + 1) as f32, z as f32 + 0.5);
    let fed = s.server().spawn_animal(Species::Sheep, by_stack).expect("no room for a ewe");
    let unfed = s.server().spawn_animal(Species::Sheep, far_off).expect("no room for a ewe");
    s.server().keep_animal(fed, tame_here(by_stack), None);
    s.server().keep_animal(unfed, tame_here(far_off), None);
    s.seconds(0.5);
    s.server().set_world_days(winter + 7.5);
    let eaten = |s: &Scenario| t::HAYSTACK_HOLDS - s.block(stack).and_then(t::hay_in_stack).unwrap_or(0);
    assert!(s.until(5.0, |s| eaten(s) >= 5), "a winter week took {} bites of the stack the player can see", eaten(&s));
    s.shot("haystack_after_a_winter_week");
    let kept = s.server().animal_keeping(fed).expect("the ewe by the stack is gone");
    assert!(kept.tame && !kept.is_hungry(), "the ewe by the stack went hungry or wild: {kept:?}");
    let left = s.server().animal_keeping(unfed);
    assert!(!left.is_some_and(|k| k.tame), "a ewe with nothing put up for her kept tame through a winter week: {left:?}");
    // A bite a day and not faster: eight bites last a ewe a week.
    assert!(
        s.block(stack).and_then(t::hay_in_stack).is_some(),
        "one ewe ate a stack of eight in a week: {:?}",
        s.block(stack).map(t::block_kind)
    );
    // ...and lower by what she ate, to the eye: the stack is drawn as tall
    // as its hay (`types::block_layers`). It was the whole cube in the
    // night check's picture of this scenario, five bites in.
    let left = s.block(stack).and_then(t::hay_in_stack).expect("the stack is gone");
    let (_, top) = s.drawn_bounds(stack, stack).expect("nothing is drawn of the stack");
    let height = f32::from(left) / f32::from(t::HAYSTACK_HOLDS);
    assert!(
        (top[1] - (stack.1 as f32 + height)).abs() < 0.02,
        "a stack with {left} hay of {} left is drawn {} high",
        t::HAYSTACK_HOLDS,
        top[1] - stack.1 as f32
    );
    no_corrections(&s);
}

/// **A stack eaten to half is half a block high, wherever it is asked.**
/// Drawn, walked onto, stood on and aimed at, as a player meets one in the
/// pen after a flock has had four days of it: the night check's picture of
/// the winter scenario showed a whole cube five bites in, because the stack
/// was its row's cube whatever was eaten (`types::block_layers`). Walked at,
/// the half stack is a step up -- `PLAYER_STEP_HEIGHT` is half a block --
/// and the player stands on the hay that is left, not on the air over it
/// where the whole cube used to hold them, with the server agreeing all the
/// way: one collider on both sides (`geometry::for_each_block_box`), and the
/// anticheat's ground under the feet.
#[test]
fn a_haystack_eaten_to_half_is_walked_onto_and_stood_on_half_a_block_up_without_a_correction() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let g = GROUND;
    let stack = (x0 + 3, g + 1, z);
    s.stand_at(feet_on(x0, z));
    s.build(&[(stack, t::haystack_holding(t::HAYSTACK_HOLDS))]);
    let middle = DVec3::new(f64::from(stack.0) + 0.5, f64::from(stack.1) + 0.4, f64::from(stack.2) + 0.5);
    let view = middle + DVec3::new(-3.2, 1.9, 2.6);
    photograph(&mut s, view, middle, "haystack_whole");
    // Four days of one ewe, written as the server's own bites would leave it.
    let half = t::HAYSTACK_HOLDS / 2;
    s.build(&[(stack, t::haystack_holding(half))]);
    photograph(&mut s, view, middle, "haystack_eaten_to_half");
    let (_, top) = s.drawn_bounds(stack, stack).expect("nothing is drawn of the stack");
    let half_up = g as f32 + 1.5;
    assert!((top[1] - half_up).abs() < 0.02, "a half stack is drawn up to {}, not {half_up}", top[1]);

    // The ray: aimed at the hay, it is the stack; aimed over it, through
    // where the whole stack's top used to be, it is the ground beyond.
    s.look_at(DVec3::new(f64::from(stack.0) + 0.5, f64::from(half_up) - 0.2, f64::from(stack.2) + 0.5));
    assert_eq!(s.aimed().map(|(cell, _)| cell), Some(stack), "the hay that is left is not aimed at");
    s.look_at(DVec3::new(f64::from(stack.0) + 0.5, f64::from(half_up) + 0.25, f64::from(stack.2) + 0.5));
    let over = s.aimed();
    assert!(over.is_none_or(|(cell, _)| cell != stack), "the crosshair stopped at the eaten half of the stack: {over:?}");

    // Walked at, it is a step up, and the feet come to rest on the hay.
    s.face(0.0);
    s.hold(Action::Forward);
    let on = s.until(4.0, |s| {
        let feet = s.feet();
        feet.x.floor() as i32 == stack.0 && (feet.y - f64::from(half_up)).abs() < 1e-3 && s.player.grounded
    });
    s.release_all();
    assert!(on, "the player never stood on the half stack: feet at {:?}", s.feet());
    s.seconds(1.0);
    let feet = s.feet();
    assert!(
        (feet.y - f64::from(half_up)).abs() < 1e-3 && s.player.grounded,
        "standing on a half stack, the feet are at {} and not on the hay at {half_up}",
        feet.y
    );
    no_corrections(&s);
}

// ---------------------------------------------------------------- downed

/// How far the feet go across the ground in `seconds` of holding forward.
fn crawled(s: &mut Scenario, seconds: f32, sprint: bool) -> f64 {
    let from = s.feet();
    s.face(0.0);
    s.hold(Action::Forward);
    if sprint {
        s.hold(Action::Sprint);
    }
    s.seconds(seconds);
    s.release_all();
    let to = s.feet();
    ((to.x - from.x).powi(2) + (to.z - from.z).powi(2)).sqrt()
}

/// **A fall that used to kill breaks you instead**: twenty blocks onto the
/// meadow puts the player on the ground with the eye at the grass, crawling
/// at a tenth of a walk whatever they hold down, and -- left there -- dead
/// when the clock runs out, of the fall, with the pack in a corpse.
///
/// The clock is ninety seconds, and a scenario runs on the wall's time, so
/// most of it is taken off by blows the way a wolf would take it (two
/// seconds a point, `downed::SECONDS_PER_HEALTH`) -- what is asserted is
/// that the last few seconds run out on their own and not faster.
#[test]
fn a_player_who_falls_from_a_height_is_downed_crawls_slowly_and_dies_when_the_time_runs_out() {
    use primitive_shared::downed::{Cause, CRAWL_EYE};
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at((x0 as f64 + 0.5, (GROUND + 21) as f64, z as f64 + 0.5));
    assert!(s.until(10.0, |s| s.downed().is_some() || s.dead.is_some()), "a twenty-block fall did nothing");
    assert!(s.dead.is_none(), "a twenty-block fall killed outright: {:?}", s.dead);
    assert_eq!(s.downed().map(|d| d.cause), Some(Cause::Fall));
    s.seconds(0.5);
    let eye = s.camera.position.y - s.feet().y;
    assert!((eye - f64::from(CRAWL_EYE)).abs() < 0.01, "the eye stayed at {eye} over the feet");

    // The crawl, measured: three seconds of forward, then the same with the
    // sprint key held, which a body on the ground does not have.
    let walk = f64::from(crate::settings::ClientSettings::default().move_speed);
    let slow = crawled(&mut s, 3.0, false) / 3.0;
    let sprinting = crawled(&mut s, 3.0, true) / 3.0;
    assert!(slow > walk * 0.03, "a downed player could not crawl at all: {slow} blocks/s");
    assert!(slow < walk * 0.2, "a broken body crawled at {slow} blocks/s against a walk of {walk}");
    assert!(sprinting < walk * 0.2, "the sprint key ran a downed player at {sprinting} blocks/s");

    // Most of the clock taken off by blows, then the last seconds left alone.
    let left = s.server().player_downed().expect("the server lost the downed body").left;
    let leave = 5.0;
    // In bites under a bar each: one blow of a bar or more on a downed body
    // is `downed::OVERKILL`, which is a death and not a clock.
    let mut owed = (left - leave) / primitive_shared::downed::SECONDS_PER_HEALTH;
    while owed > 0.0 {
        let bite = owed.min(10.0);
        s.server().hurt_player(bite, "was pulled down by a wolf");
        owed -= bite;
    }
    assert!(s.until(2.0, |s| s.downed().is_some_and(|d| d.left < leave + 1.0)), "the blow never reached the client's clock");
    s.seconds(leave - 2.0);
    assert!(s.dead.is_none(), "died before the clock ran out");
    assert!(s.until(6.0, |s| s.dead.is_some()), "the clock ran out and nobody died");
    assert!(s.dead.as_deref().is_some_and(|c| c.contains("fell")), "died of {:?}", s.dead);
    assert!(s.downed().is_none());
    no_corrections(&s);
}

/// **A starving player on the ground eats and gets up**: the bread in the
/// pack is the whole rescue, and afterwards they walk at a walk.
#[test]
fn a_player_downed_by_hunger_who_eats_gets_up_and_walks() {
    use primitive_shared::downed::{Cause, RAISED_HEALTH};
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    s.give(t::BLOCK_BREAD, 2);
    s.server().set_player_nourishment(0.0);
    s.server().hurt_player(30.0, "starved");
    assert!(s.until(3.0, |s| s.downed().is_some()), "a starving body at nought never went down");
    assert_eq!(s.downed().map(|d| d.cause), Some(Cause::Hunger));
    let crawl = crawled(&mut s, 1.5, false) / 1.5;

    let slot = slot_of(&s, t::BLOCK_BREAD).expect("the bread");
    s.send(ClientMessage::Eat { slot: slot as u8 });
    assert!(s.until(3.0, |s| s.downed().is_none()), "the bread went down and the body stayed down");
    assert!(s.dead.is_none());
    assert!(s.until(2.0, |s| s.health * 20.0 >= RAISED_HEALTH - 0.01), "raised on {} of a bar", s.health);
    let walk = crawled(&mut s, 1.5, false) / 1.5;
    assert!(walk > crawl * 2.5, "up again, and still crawling: {walk} against {crawl}");
    no_corrections(&s);
}

/// **A body on the ground breathes at the ground.** Knee-deep water, which
/// a standing player wades through without a thought, closes over the face
/// of one who is down in it: the server used to ask about the standing
/// head, a block up in the air, and the downed player lay under the water
/// line on their own screen and never lost a breath.
#[test]
fn a_player_downed_in_knee_deep_water_runs_out_of_breath_and_one_standing_in_it_does_not() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let g = GROUND;
    s.stand_at(feet_on(x0, z));
    s.fill((x0 - 2, g, z - 2), (x0 + 2, g, z + 2), t::BLOCK_WATER);
    // The field's own turf dug out and filled: the feet on the bed a
    // block down, the water up to the knee.
    s.stand_at((x0 as f64 + 0.5, g as f64, z as f64 + 0.5));
    s.seconds(3.0);
    assert!(
        !s.heard_any(|m| matches!(m, ServerMessage::Breath { .. })),
        "standing in water to the knee took the breath"
    );
    s.server().hurt_player(30.0, "starved");
    assert!(s.until(3.0, |s| s.downed().is_some()), "the blow never put the body down");
    assert!(
        s.until(5.0, |s| s.heard_any(|m| matches!(m, ServerMessage::Breath { fraction } if *fraction < 1.0))),
        "a face down in knee-deep water was never short of air"
    );
}

/// The age the ladder page says this player stands on, off the client's own
/// copy of what they have held.
fn age_of(s: &Scenario) -> Option<primitive_shared::ladder::Age> {
    primitive_shared::ladder::standing_on(&knowledge(s)).map(|rung| rung.age)
}

/// Puts the pack's stack of `block` into hearth square `slot` the way a
/// player drags it: picked up off the pack, put down on the square.
pub(super) fn load_hearth(s: &mut Scenario, block: t::BlockId, slot: usize) {
    let square = crate::ui::chest_screen::hearth_slot_rect(slot).expect("a hearth square");
    let from = pack_square(s, block);
    s.chest_click(from);
    s.seconds(0.2);
    s.chest_click(centre(square));
    let landed = s.until(3.0, |s| last_contents(s).block_in(slot).map(t::block_kind) == Some(t::block_kind(block)));
    assert!(landed, "{} never reached hearth square {slot}: {:?}", t::block_name(block), s.heard.iter().rev().take(4).collect::<Vec<_>>());
}

/// **The first hour, played to its end: bare hands, flint, fire, clay and a
/// copper ingot out of a kiln.**
///
/// `a_player_who_has_just_woken_up_is_shown_three_things_to_do_and_then_left_alone`
/// is the first two minutes and `progression` is the whole walk on paper;
/// neither had ever put a player in front of a kiln. This is the spine of
/// the ladder page (`ladder::LADDER`) done through the real server and the
/// real screens -- sticks and a log thrown down and struck alight, a kiln made and set
/// down, its squares filled by dragging, struck, and the ingot taken out of
/// its tray -- with the page asked at every rung whether it agrees.
///
/// **What is given rather than gathered**, and why: stone and flint are
/// taken off the ground as a player takes them (the test above has the rest
/// of the gathering), but the cobbles, clay and ore come from the script's
/// hand, because digging is a scenario of its own
/// (`earth_dug_out_comes_as_four_handfuls_and_four_handfuls_heap_back_into_the_hole`)
/// and a mine is a walk this harness cannot make in real time. The pot and
/// the mould are given fired: a firing is four minutes of a hearth's clock
/// each (`hearth::batch_seconds`), the smelt here runs the same batch code,
/// and a scenario that took eight minutes would be one nobody runs.
#[test]
fn the_first_hour_goes_from_bare_hands_through_flint_fire_and_clay_to_a_copper_ingot() {
    use primitive_shared::hearth::{FUEL_SLOT, INPUT_SLOTS, OUTPUT_SLOTS};
    use primitive_shared::ladder::Age;

    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let g = GROUND;
    s.stand_at(feet_on(x0, z));
    s.seconds(0.5);
    assert_eq!(age_of(&s), None, "an empty-handed player already stands on a rung");

    // ---- bare hands: stones off the grass ----
    let stones: Vec<_> = (0..2).map(|n| ((x0 + 2, g + 1, z + n), t::BLOCK_PEBBLE)).collect();
    s.build(&stones);
    s.seconds(0.3);
    for &(cell, _) in &stones {
        take_by_hand(&mut s, cell);
    }
    assert!(s.until(3.0, |s| age_of(s) == Some(Age::BareHands)), "stones in the pack and no rung: {:?}", age_of(&s));

    // ---- flint: nodules off the gravel, knapped ----
    let flints: Vec<_> = (0..6).map(|n| ((x0 + 3, g + 1, z + n), t::BLOCK_FLINT)).collect();
    s.build(&flints);
    s.seconds(0.3);
    for &(cell, _) in &flints {
        take_by_hand(&mut s, cell);
    }
    s.stand_at(feet_on(x0, z));
    for _ in 0..6 {
        if s.inventory.count(t::BLOCK_FLINT_FLAKE) > 0 {
            break;
        }
        craft(&mut s, "flint flakes");
        s.seconds(0.4);
    }
    assert!(s.until(3.0, |s| age_of(s) == Some(Age::Flint)), "flakes in the pack and not the flint age: {:?}", age_of(&s));
    assert!(s.inventory.count(t::BLOCK_FLINT) >= 2, "knapping left no nodule to strike a fire with");

    // ---- fire: a firepit, the fire that wants no cobblestone ----
    //
    // Sticks and a log thrown down in front of the player and struck where
    // they lie: the first fire there is, because the campfire's ring of
    // cobbles wants a pick the flint age has not got. It used to leave the
    // path page in the flint age -- nothing about a firepit passes through
    // the pack -- which is why the rung is asked here.
    s.give(t::BLOCK_STICK, 3);
    s.give(t::BLOCK_LOG, 1);
    // Thrown the way a player throws: looking ahead and a little down, so
    // the wood lands a couple of steps off rather than at the feet -- where
    // `items::PICKUP_DELAY` hands it straight back to its thrower.
    s.look_at(DVec3::new(x0 as f64 + 4.0, g as f64 + 1.2, z as f64 + 0.5));
    s.seconds(0.3);
    for kind in [t::BLOCK_STICK, t::BLOCK_LOG] {
        let slot = slot_of(&s, kind).expect("in the pack");
        s.send(ClientMessage::DropSlot { slot: slot as u8, whole_stack: true });
        s.seconds(0.2);
    }
    s.seconds(1.5);
    assert_eq!(s.inventory.count(t::BLOCK_STICK), 0, "the thrown sticks came straight back into the pack");
    // Struck at the ground under the sticks: where the client sees them lie.
    let under_the_sticks = s
        .entities
        .values()
        .find_map(|e| match e.kind {
            primitive_shared::protocol::EntityKind::Item { block, .. } if t::block_kind(block) == t::BLOCK_STICK => {
                Some((e.x.floor() as i32, e.y.floor() as i32 - 1, e.z.floor() as i32))
            }
            _ => None,
        })
        .expect("the sticks are nowhere on the ground");
    let over = (under_the_sticks.0, under_the_sticks.1 + 1, under_the_sticks.2);
    s.select(t::BLOCK_FLINT);
    s.look_at_face(under_the_sticks, (0, 1, 0));
    assert!(s.until(1.0, |s| s.aimed().map(|(cell, _)| cell) == Some(under_the_sticks)), "the ground under the sticks cannot be aimed at");
    // What the frame sends for flint at the makings of a firepit
    // (`ground_fire_claim`, which turns the placement into a strike). Sent
    // as itself: the harness's `use_aimed` has no copy of that claim, and
    // would set the nodule down instead.
    s.send(ClientMessage::UseBlock { global_x: under_the_sticks.0, global_y: under_the_sticks.1, global_z: under_the_sticks.2 });
    let lit = s.until(3.0, |s| s.block(over).map(t::block_kind) == Some(t::BLOCK_FIREPIT_LIT));
    assert!(
        lit,
        "flint struck where the sticks and the log lay lit nothing: {:?}",
        s.heard
            .iter()
            .filter(|m| matches!(m, ServerMessage::Said { .. } | ServerMessage::Notice { .. } | ServerMessage::Error(_)))
            .collect::<Vec<_>>(),
    );
    assert!(s.until(3.0, |s| age_of(s) == Some(Age::Fire)), "a lit firepit and not the fire age: {:?}", age_of(&s));

    // ---- clay: the pottery raw, and a kiln ----
    s.give(t::BLOCK_CLAY, 15);
    s.give(t::BLOCK_SAND, 1);
    s.give(t::BLOCK_COBBLESTONE, 4);
    s.seconds(0.3);
    for (name, made) in [("clay vessel", t::BLOCK_VESSEL_RAW), ("ingot mould", t::BLOCK_MOULD_RAW), ("kiln", t::BLOCK_KILN)] {
        craft(&mut s, name);
        assert!(s.until(3.0, |s| s.inventory.count(made) == 1), "{name} was not made");
    }
    assert!(s.until(3.0, |s| age_of(s) == Some(Age::Clay)), "a kiln in the pack and not the clay age: {:?}", age_of(&s));
    let kiln = (x0 + 2, g + 1, z + 2);
    s.select(t::BLOCK_KILN);
    s.look_at_face((kiln.0, g, kiln.2), (0, 1, 0));
    s.use_aimed();
    assert!(s.until(3.0, |s| s.block(kiln).map(t::block_kind) == Some(t::BLOCK_KILN)), "the kiln was not set down");

    // ---- copper: ore, charcoal, a fired pot and mould, in the kiln ----
    s.give(t::BLOCK_COPPER_ORE, 3);
    s.give(t::BLOCK_COAL, 6);
    s.give(t::BLOCK_VESSEL, 1);
    s.give(t::BLOCK_MOULD, 1);
    s.select(t::BLOCK_PEBBLE);
    s.look_at_face(kiln, (-1, 0, 0));
    s.use_aimed();
    assert!(
        s.until(3.0, |s| s.chest_screen.is_open()),
        "the kiln never opened: {:?}",
        s.heard.iter().rev().take(4).collect::<Vec<_>>()
    );
    let mut inputs = INPUT_SLOTS;
    for block in [t::BLOCK_COPPER_ORE, t::BLOCK_VESSEL, t::BLOCK_MOULD, t::BLOCK_COAL] {
        load_hearth(&mut s, block, inputs.next().expect("a free input square"));
    }
    // The recipe takes two of the coal; the fire gets the rest, dragged in
    // again from what is left in the pack if the first drag took it all.
    if s.inventory.count(t::BLOCK_COAL) == 0 {
        s.give(t::BLOCK_COAL, 4);
        s.seconds(0.3);
    }
    load_hearth(&mut s, t::BLOCK_COAL, FUEL_SLOT);
    s.close_screens();
    s.select(t::BLOCK_FLINT);
    s.look_at_face(kiln, (-1, 0, 0));
    s.use_aimed();
    assert!(
        s.until(3.0, |s| s.block(kiln).map(t::block_kind) == Some(t::BLOCK_KILN_LIT)),
        "flint struck on a loaded kiln did not light it: {:?}",
        s.heard.iter().rev().take(4).collect::<Vec<_>>()
    );
    // The hearth's own clock: a heat to climb to copper's and 75 seconds of
    // smelt once it is there. The screen is opened to be told.
    s.select(t::BLOCK_PEBBLE);
    s.look_at_face(kiln, (-1, 0, 0));
    s.use_aimed();
    assert!(s.until(3.0, |s| s.chest_screen.is_open()), "the lit kiln never opened");
    let holds_ingot = |s: &Scenario| {
        OUTPUT_SLOTS.clone().find(|&slot| last_contents(s).block_in(slot).map(t::block_kind) == Some(t::BLOCK_COPPER_INGOT))
    };
    let smelted = s.until(240.0, |s| holds_ingot(s).is_some());
    let state = s.heard.iter().rev().find_map(|m| match m {
        ServerMessage::ChestState { hearth, .. } => Some(*hearth),
        _ => None,
    });
    assert!(smelted, "four minutes of a lit kiln and no ingot: {state:?}, {:?}", last_contents(&s));
    let tray = holds_ingot(&s).expect("the ingot's tray");
    s.chest_shift_click(centre(crate::ui::chest_screen::hearth_slot_rect(tray).expect("a tray square")));
    assert!(s.until(3.0, |s| s.inventory.count(t::BLOCK_COPPER_INGOT) == 1), "the ingot would not come out of the tray");
    assert!(s.until(3.0, |s| age_of(s) == Some(Age::Copper)), "an ingot in the pack and not the copper age: {:?}", age_of(&s));
    s.shot("first_hour_copper");
    no_corrections(&s);
}

// ------------------------------------------------------------------ the night

/// The server's circle a night hunter will not step into round a lit fire
/// (`logic::animals::FIRE_RADIUS`), written out: the scenario asserts what a
/// player would measure, not the constant.
const FIRE_KEEPS: f64 = 5.0;

/// Wolves near `at` on the server, and the nearest one's distance.
fn wolves_near(s: &Scenario, at: DVec3, within: f64) -> (usize, f64) {
    let wolves = s.server().animals_of(primitive_shared::animals::Species::Wolf);
    let apart = |w: &(f32, f32, f32)| (f64::from(w.0) - at.x).hypot(f64::from(w.2) - at.z);
    let near = wolves.iter().filter(|w| apart(w) <= within).count();
    let nearest = wolves.iter().map(apart).fold(f64::INFINITY, f64::min);
    (near, nearest)
}

/// Lies down on the straw at `bed`, and waits to be told the eyes are shut.
fn lie_down_on(s: &mut Scenario, bed: (i32, i32, i32)) {
    s.look_at(DVec3::new(bed.0 as f64 + 0.5, bed.1 as f64 + 0.2, bed.2 as f64 + 0.5));
    s.use_aimed();
    assert!(
        s.until(3.0, |s| s.heard_any(|m| matches!(m, ServerMessage::Asleep { asleep: true }))),
        "the straw could not be slept on: aimed at {:?}",
        s.aimed().map(|(c, b)| (c, t::block_name(b)))
    );
}

/// **A night by a lit firepit.** A pair of wolves put down in the dark twelve
/// blocks off: the fire is what they see, so they come -- and it is what
/// stops them, so they walk the edge of its light and never step in, and
/// nobody is bitten. Then the player lies down on straw beside it with the
/// night's dice rigged to the worst roll there is, and sleeps to dawn anyway:
/// a fire by the bed is odds of nought, and no roll beats nought.
#[test]
fn a_night_by_a_lit_firepit_keeps_the_wolves_at_the_edge_of_its_light_and_the_sleeper_sleeps_till_dawn() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    s.server().console_command("/time night");
    let fire = (x0 - 2, GROUND + 1, z);
    s.server().place_block(fire.0, fire.1, fire.2, t::BLOCK_FIREPIT_LIT);
    let fire_at = DVec3::new(fire.0 as f64 + 0.5, fire.1 as f64, fire.2 as f64 + 0.5);
    let ground = (GROUND + 1) as f32;
    // Twelve blocks off, well inside the twenty a fire is seen from: at
    // sixteen a slow runner once had the pair stand eighteen blocks out for
    // the whole ninety seconds, never having turned towards it at all.
    for dz in [0.5, 2.5] {
        s.server()
            .spawn_animal(primitive_shared::animals::Species::Wolf, (x0 as f32 + 12.5, ground, z as f32 + dz))
            .expect("no room for a wolf");
    }
    let health = s.health;
    // **Until they come, and then five seconds of them circling**, rather
    // than twenty seconds flat: under a full test run the server's ticks
    // arrive late, and the pair was still eighteen blocks out when the
    // twenty seconds ended -- a red test about a slow machine, not about the
    // fire. What is asserted is the same: that they reach the edge, and that
    // the whole time they are watched none of them steps inside it.
    let (mut nearest, mut came, mut circled) = (f64::INFINITY, false, 0);
    for _ in 0..360 {
        s.seconds(0.25);
        let (_, closest) = wolves_near(&s, fire_at, 64.0);
        nearest = nearest.min(closest);
        came |= closest <= FIRE_KEEPS + 6.0;
        if came {
            circled += 1;
            if circled >= 20 {
                break;
            }
        }
    }
    s.shot("night_firepit");
    assert!(came, "the wolves never came to the edge of the firelight: nearest {nearest:.1}");
    assert!(nearest >= FIRE_KEEPS - 0.5, "a wolf came {nearest:.1} blocks from a lit firepit after dark");
    assert!(s.health >= health, "somebody sitting by a lit firepit was bitten: {health} -> {}", s.health);

    // Down on the straw by the fire, and the worst roll there is.
    let before_sleep = s.server().world_days();
    let bed = (x0, GROUND + 1, z + 1);
    s.server().place_block(bed.0, bed.1, bed.2, t::BLOCK_STRAW_BED);
    assert!(s.until(2.0, |s| s.block(bed) == Some(t::BLOCK_STRAW_BED)), "the straw never arrived");
    s.server().set_sleeper_dice(Some(0.0));
    lie_down_on(&mut s, bed);
    let dawn = s.until(10.0, |s| {
        s.heard_any(|m| matches!(m, ServerMessage::TimeSync { time_of_day, .. } if (*time_of_day - 0.25).abs() < 1e-3))
    });
    assert!(dawn, "a night asleep by a lit firepit never reached the morning");
    assert!(s.server().world_days() > before_sleep, "the sun rose but the calendar went back to yesterday");
    assert!(
        !s.heard_any(|m| matches!(m, ServerMessage::Notice { what: Notice::WokenByWolves })),
        "woken by wolves beside a lit firepit"
    );
    no_corrections(&s);
}

/// **A night in the open.** No fire, straw on the grass, and the same rigged
/// roll: the night finds the sleeper. They are told, in their own language
/// (`Notice::WokenByWolves`), on their feet rather than lying there, with a
/// pair of wolves a couple of seconds' run off -- and with nothing to keep
/// them off, the pair comes in.
#[test]
fn a_night_asleep_in_the_open_without_a_fire_is_woken_by_wolves_that_come_in() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let (x0, z) = (x0 + 40, z + 20);
    s.stand_at(feet_on(x0, z));
    s.server().console_command("/time night");
    let bed = (x0 + 1, GROUND + 1, z);
    s.server().place_block(bed.0, bed.1, bed.2, t::BLOCK_STRAW_BED);
    assert!(s.until(2.0, |s| s.block(bed) == Some(t::BLOCK_STRAW_BED)), "the straw never arrived");
    s.server().set_sleeper_dice(Some(0.0));
    lie_down_on(&mut s, bed);

    let woken = s.until(10.0, |s| s.heard_any(|m| matches!(m, ServerMessage::Notice { what: Notice::WokenByWolves })));
    assert!(woken, "a night asleep in the open with the worst roll there is passed quietly");
    let name = s.name.clone();
    assert!(s.until(2.0, |s| !s.server().asleep(&name)), "woken by wolves and still asleep");
    // About the bed, not the player: by the time the client has been told,
    // the pair is already running in and may be anywhere between.
    let bed_at = DVec3::new(bed.0 as f64 + 0.5, bed.1 as f64, bed.2 as f64 + 0.5);
    let (pair, nearest) = wolves_near(&s, bed_at, 14.0);
    assert!(pair >= 2, "woken by wolves with {pair} wolves about the bed (nearest {nearest:.1})");
    s.shot("night_open_woken");

    // Stand there: the pack comes in.
    let health = s.health;
    let bitten = s.until(30.0, |s| s.health < health || s.downed().is_some());
    let (_, closest) = wolves_near(&s, s.feet(), 64.0);
    assert!(bitten, "the pack that woke a sleeper in the open never came in: nearest {closest:.1}");
    no_corrections(&s);
}

/// **A player who walks to the brink of a bank sees the clay in its face.**
/// The whole point of making the clay a bed instead of a patch
/// (`worldgen::clay_bed`): a layer is either read in a wall or it is a
/// statistic. So this walks a body over real generated ground to the edge
/// of a real generated bank and asserts what is in the wall of it -- turf,
/// a layer of earth, an unbroken stripe of clay, rock -- and that the
/// stripe is out in the open air and can be aimed at and dug.
///
/// **The place is named rather than searched for.** Clay country is flat --
/// that is what makes it clay country -- so a bank in it is at water, and a
/// bank at water within walking distance of a scenario's spawn is not
/// something a sweep of the loaded chunks would find. It is seed 1337's,
/// and `worldgen::clay_tests::probe_clay_banks` is what prints this one and
/// what will print the next if the ground moves under it.
#[test]
fn a_player_who_walks_to_the_brink_of_a_bank_sees_the_clay_in_its_face() {
    let mut s = landforms_world();
    // The brink: flat clay country to the east of it, a bank falling away
    // west into the water that cut it.
    const BRINK: (i32, i32) = (-195, -551);
    // Set down four columns back from the edge, on ground the probe says is
    // level to within a block, so the walk in is a walk and not a fall.
    s.stand_at((BRINK.0 as f64 + 4.5, 69.0, BRINK.1 as f64 + 0.5));
    let top = |s: &Scenario, x: i32, z: i32| {
        (0..t::CHUNK_SIZE_Y as i32).rev().find(|&y| s.block((x, y, z)).is_some_and(t::is_collidable))
    };
    let brink_top = top(&s, BRINK.0, BRINK.1).expect("the brink column is loaded");

    // Walk west to the edge, forward held and the jump never pressed.
    s.face(std::f32::consts::PI);
    s.hold(Action::Forward);
    let arrived = s.until(8.0, |s| s.feet().x < BRINK.0 as f64 + 1.0);
    s.release_all();
    s.seconds(0.3);
    assert!(arrived, "the walk to the brink stopped at {:?}", s.feet());
    let at = s.feet();
    assert!(
        (at.y - (brink_top + 1) as f64).abs() < 1.2,
        "the player is at {at:?} and the brink stands at {brink_top}: this is not the top of the bank"
    );

    // The face of the bank, read down from the ground the player is
    // standing on: the soil, then the clay, then the rock.
    let column: Vec<t::BlockId> =
        (0..6).map(|k| s.block((BRINK.0, brink_top - k, BRINK.1)).map(t::block_kind).unwrap_or(t::BLOCK_AIR)).collect();
    let first = column.iter().position(|&id| id == t::BLOCK_CLAY).unwrap_or_else(|| {
        panic!("no clay in the bank at {BRINK:?}: {:?}", column.iter().map(|&b| t::block_name(b)).collect::<Vec<_>>())
    });
    let run = column[first..].iter().take_while(|&&id| id == t::BLOCK_CLAY).count();
    assert!(run >= 2, "the band in the bank is {run} layer(s): that is a seam, not a stripe");
    // **Within reach of a spade**, which is what `CLAY_BED_SOIL` is for: the
    // clay starts under the turf and one layer of earth, not under five.
    assert!(first <= 2, "the clay is {first} blocks down: nobody digs that far to find out it is there");
    // Earth over it and rock under it -- what makes it read as a band is
    // that it is between two other things.
    assert!(
        primitive_shared::ground::is_soil(column[first - 1]) || column[first - 1] == t::BLOCK_DIRT,
        "the clay in the bank has {} over it rather than soil",
        t::block_name(column[first - 1])
    );
    assert!(
        !primitive_shared::ground::is_soil(column[first + run]) && column[first + run] != t::BLOCK_CLAY,
        "the band runs on into {}",
        t::block_name(column[first + run])
    );

    // **And it is out in the open**, which is the difference between a band
    // a player sees and a band in a save file: the cells west of the clay
    // are air or water, not more ground.
    let clay_y = brink_top - first as i32;
    for k in 0..run as i32 {
        let beside = s.block((BRINK.0 - 1, clay_y - k, BRINK.1)).map(t::block_kind);
        assert!(
            matches!(beside, Some(t::BLOCK_AIR) | Some(t::BLOCK_WATER)),
            "the clay at {} is walled in by {:?}: nothing to see",
            clay_y - k,
            beside.map(t::block_name)
        );
    }

    // **Down to the water and look back at the bank**, which is the only
    // place the face can be seen from and the place a player would be: a
    // ray from the brink to the cells under it goes *through* the bank's
    // own blocks -- that was this scenario's first version, and what it
    // proved is that nobody sees a bank by standing on it.
    let cell = (BRINK.0, clay_y, BRINK.1);
    s.hold(Action::Forward);
    let off = s.until(6.0, |s| s.feet().x < BRINK.0 as f64 - 0.4);
    s.release_all();
    s.seconds(1.0);
    assert!(off, "the player never got off the brink and down to the water: {:?}", s.feet());

    // The crosshair finding the clay is the strongest thing a scenario can
    // say about "sees it": the ray the game itself casts from the eye lands
    // on the band rather than on the turf over it or the rock under it.
    s.look_at_face(cell, (-1, 0, 0));
    s.frames(2);
    let aimed = s.aimed();
    assert_eq!(
        aimed.map(|(_, b)| t::block_kind(b)),
        Some(t::BLOCK_CLAY),
        "the crosshair over the bank finds {:?} rather than the clay at {cell:?}",
        aimed.map(|(c, b)| (c, t::block_name(b)))
    );
    s.shot("clay/bank");

    // **Back on the bank, three spadefuls down.** The other half of the
    // mechanic and the one a player meets first: the clay is not only in
    // the face of a bank, it is under the meadow behind it, a spade's
    // depth down.
    //
    // **Dug from dry land and not from the water**, which is where this
    // scenario tried it first: a swimmer is spending everything they have
    // on staying up (`stamina`), and twenty seconds of the button held in
    // the river took nothing at all out of the wall.
    s.stand_at((BRINK.0 as f64 + 2.5, (brink_top + 1) as f64, BRINK.1 as f64 + 0.5));
    // **Handfuls, because that is what a dug soil has always given**: a
    // clay cell comes away in four slices and every slice is a lump
    // (`build::handfuls_left`), which is what the potter's recipes take.
    // The bed is a new place to find clay, not a new way of getting it.
    let before = s.inventory.count(t::BLOCK_HANDFUL_CLAY);
    let mut taken: Vec<&'static str> = Vec::new();
    for _ in 0..6 {
        // Straight down at the block under the feet. Not quite a right
        // angle: a look direction of exactly (0, -1, 0) has no yaw.
        s.camera.pitch = -1.5;
        s.frames(2);
        let Some((cell, id)) = s.aimed() else {
            panic!("the crosshair found nothing under the player's feet at {:?}", s.feet())
        };
        // The tuft of grass standing on the turf is taken first and is not
        // a spadeful: it comes off in one swing and the ground under it has
        // not been touched. Counting it would have made the clay the fourth
        // block down in a scenario about it being the third.
        let name = t::block_name(t::block_kind(id));
        if t::is_collidable(id) {
            taken.push(name);
        }
        s.input.breaking = true;
        let gone = s.until(25.0, |s| s.block(cell) == Some(t::BLOCK_AIR));
        s.input.breaking = false;
        assert!(gone, "the {name} under the player's feet never came out");
        // Down into the hole they just made, and settled there.
        s.seconds(0.6);
        if t::block_kind(id) == t::BLOCK_CLAY {
            break;
        }
    }
    assert!(
        taken.last() == Some(&"clay"),
        "digging down from the meadow behind the bank went through {taken:?} and never reached clay"
    );
    assert!(taken.len() <= 3, "the clay was {} spadefuls down: {taken:?}", taken.len());
    // The lump lies in the hole it came out of, and is bent down for.
    s.pick_up_round(3.0);
    assert!(
        s.until(5.0, |s| s.inventory.count(t::BLOCK_HANDFUL_CLAY) > before),
        "the clay came out of the ground and never reached the pack"
    );
    no_corrections(&s);
}

// ---------------------------------------------------------------- the wind in the grass

/// The storm's wind as the server rolls tumbleweeds in it, as a unit vector
/// (x, z) and its strength.
fn storm_wind(s: &Scenario) -> ((f64, f64), f32) {
    let wind = primitive_shared::raft::wind(s.server().world_days(), primitive_shared::weather::Weather::Storm);
    let (sin, cos) = wind.toward.sin_cos();
    ((f64::from(cos), f64::from(sin)), wind.strength)
}

/// The tumbleweed nearest a point, if there is one.
fn nearest_ball(s: &Scenario, to: (f64, f64, f64)) -> Option<(f64, f64, f64)> {
    s.server().items_of(t::BLOCK_TUMBLEWEED).into_iter().min_by(|a, b| {
        let d = |p: &(f64, f64, f64)| (p.0 - to.0).powi(2) + (p.2 - to.2).powi(2);
        d(a).total_cmp(&d(b))
    })
}

#[test]
fn a_tumbleweed_rolls_before_a_storm_and_stops_at_a_wall_across_its_way() {
    let mut s = Scenario::new();
    s.server().console_command("/weather storm");
    let ((dx, dz), strength) = storm_wind(&s);
    assert!(strength >= primitive_server::logic::tumbleweeds::STILL, "a storm too still to roll anything ({strength})");
    let start = (FIELD.0 as f64 + 0.5, (GROUND + 1) as f64 + 0.4, FIELD.1 as f64 + 0.5);
    // The player well upwind and aside, out of the ball's way.
    s.stand_at(feet_on((start.0 - dx * 6.0 + dz * 6.0).floor() as i32, (start.2 - dz * 6.0 - dx * 6.0).floor() as i32));
    // A wall two high and two thick across the wind, nine blocks down it.
    let mut wall = Vec::new();
    for along in [9.0, 10.0] {
        for across in -10..=10 {
            let x = (start.0 + dx * along - dz * f64::from(across)).floor() as i32;
            let z = (start.2 + dz * along + dx * f64::from(across)).floor() as i32;
            for y in [GROUND + 1, GROUND + 2] {
                wall.push(((x, y, z), t::BLOCK_COBBLESTONE));
            }
        }
    }
    s.build(&wall);
    assert!(s.server().drop_item(t::BLOCK_TUMBLEWEED, start), "the store refused the ball");
    s.seconds(8.0);
    let ball = nearest_ball(&s, start).expect("the ball is gone");
    let went = (ball.0 - start.0) * dx + (ball.2 - start.2) * dz;
    assert!(went > 4.0, "in a storm the ball went {went:.2} blocks down the wind");
    // The wall's near face is eight and a half blocks down the wind or more
    // wherever the ball meets it: its cells are rounded down from nine.
    assert!(went < 9.0, "the ball is {went:.2} blocks down the wind -- through a wall at nine");
    no_corrections(&s);
}

/// **A tumbleweed blown into a player rolls on by, and is caught by hand.**
/// It used to go into the pack of whoever it touched; nothing does that now
/// -- a ball of dry stems bumps a shin and goes on with the wind -- and a
/// hand reaching for it as it passes takes it.
#[test]
fn a_tumbleweed_blown_into_a_player_rolls_on_and_is_caught_by_hand() {
    let mut s = Scenario::new();
    s.server().console_command("/weather storm");
    let ((dx, dz), _) = storm_wind(&s);
    let start = (FIELD.0 as f64 + 0.5, (GROUND + 1) as f64 + 0.4, FIELD.1 as f64 + 0.5);
    // Standing three blocks down the wind: the ball comes to the player.
    s.stand_at(feet_on((start.0 + dx * 3.0).floor() as i32, (start.2 + dz * 3.0).floor() as i32));
    assert!(s.server().drop_item(t::BLOCK_TUMBLEWEED, start), "the store refused the ball");
    // Reached for, through the game's own hand, while it is within reach.
    let mut caught = false;
    for _ in 0..(10.0 / FRAME) as usize {
        let feet = s.feet();
        if let Some(ball) = nearest_ball(&s, start).filter(|b| ((b.0 - feet.x).powi(2) + (b.2 - feet.z).powi(2)).sqrt() < 2.5) {
            s.pick_up_at(DVec3::new(ball.0, ball.1, ball.2));
        } else {
            s.frame();
        }
        if s.inventory.count(t::BLOCK_TUMBLEWEED) > 0 {
            caught = true;
            break;
        }
    }
    assert!(caught, "the ball was never caught; it is at {:?}", nearest_ball(&s, start));
    no_corrections(&s);
}

// ---- fishing ----

/// A pond nine blocks square and four deep, dug into the field in front of
/// where the player will stand, a rod and a few worms in the pack, and the
/// rod in hand. Answers the pond's near corner (x, z).
///
/// **Dug into the field rather than found**: the test world's water is
/// wherever its plots put it, and a scenario about a float wants open water
/// a throw away with nothing between it and the bank.
fn at_the_pond(s: &mut Scenario) -> (i32, i32) {
    let (x0, z0) = (FIELD.0, FIELD.1 + 3);
    let g = GROUND;
    s.stand_at(feet_on(x0 + 4, z0 - 3));
    s.fill((x0, g - 3, z0), (x0 + 8, g, z0 + 8), t::BLOCK_WATER);
    s.stand_at(feet_on(x0 + 4, z0 - 3));
    s.give(t::BLOCK_FISHING_ROD, 1);
    s.give(t::BLOCK_WORM, 4);
    s.select(t::BLOCK_FISHING_ROD);
    (x0, z0)
}

/// Looks at the middle of the pond and throws: the use button held for
/// `held` seconds and let go, through the frame's own rod. Waits for the
/// server to answer with a float of its own.
fn cast_into(s: &mut Scenario, pond: (i32, i32), held: f32) {
    let g = GROUND;
    s.look_at(DVec3::new(pond.0 as f64 + 4.5, g as f64 + 0.9, pond.1 as f64 + 3.5));
    s.press_use(true);
    s.seconds(held);
    s.press_use(false);
    s.frames(2);
    assert!(s.fishing_float.is_some(), "the throw never left the hand: {:?}", s.notice.as_ref().map(|n| &n.0));
    let answered = s.until(5.0, |s| s.heard_any(|m| matches!(m, ServerMessage::Line { float: Some(_), .. })));
    assert!(answered, "the server never put the float on the water");
}

/// Brings a fish to the bait and waits for the float to do `wanted`,
/// hurrying another fish whenever one noses the bait and swims off -- which
/// a tremble sometimes does (`fishing::Bite::nothing`).
fn until_the_float(s: &mut Scenario, wanted: crate::logic::fishing::Phase) -> bool {
    use crate::logic::fishing::Phase;
    for _ in 0..12 {
        let name = s.name.clone();
        s.server().hurry_bite(&name);
        let moved = s.until(8.0, |s| s.fishing_float.is_some_and(|f| f.phase == wanted || f.phase == Phase::Nibbling));
        if !moved {
            continue;
        }
        if s.fishing_float.is_some_and(|f| f.phase == wanted) {
            return true;
        }
        // Trembling: wait for it to go down, or to go still again.
        let next = s.until(6.0, |s| s.fishing_float.is_none_or(|f| f.phase != Phase::Nibbling));
        if next && s.fishing_float.is_some_and(|f| f.phase == wanted) {
            return true;
        }
    }
    false
}

/// The float and the water round it, as specks for a shot: the float, and
/// a ring of foam round it while it is moving -- what the particles draw.
fn float_specks(s: &Scenario) -> Vec<(DVec3, f32, BlockId)> {
    let Some(float) = s.fishing_float else { return Vec::new() };
    let at = float.position(|x, y, z| s.chunks.block_at(x, y, z));
    let at = DVec3::new(f64::from(at.0), f64::from(at.1), f64::from(at.2));
    let mut specks = vec![(at + DVec3::Y * 0.05, 0.08, t::BLOCK_BRICKS)];
    if !matches!(float.phase, crate::logic::fishing::Phase::Waiting | crate::logic::fishing::Phase::Settling) {
        let surface = (at.y + 0.3).floor() - 0.05;
        for i in 0..12 {
            let a = i as f64 / 12.0 * std::f64::consts::TAU;
            specks.push((DVec3::new(at.x + a.cos() * 0.45, surface, at.z + a.sin() * 0.45), 0.035, t::BLOCK_SNOW));
        }
    }
    specks
}

#[test]
fn a_player_casts_waits_for_the_dip_strikes_and_plays_a_fish_to_the_bank() {
    use crate::logic::fishing::Phase;
    let mut s = Scenario::new();
    let pond = at_the_pond(&mut s);
    let (fish_before, worms_before) = (s.inventory.count(t::BLOCK_RAW_FISH), s.inventory.count(t::BLOCK_WORM));
    cast_into(&mut s, pond, 0.6);
    let float = s.fishing_float.expect("a float");
    assert!(
        (pond.0..=pond.0 + 8).contains(&float.at.0) && (pond.1..=pond.1 + 8).contains(&float.at.2),
        "the float came down at {:?}, not in the pond",
        float.at
    );
    // It lands, and then it is on the water -- and the client is told so,
    // or the float never twitches with how lively the water is.
    let settled = s.until(3.0, |s| s.fishing_float.is_some_and(|f| f.phase == Phase::Waiting));
    assert!(settled, "the float was never on the water, only landing: {:?}", s.fishing_float.map(|f| f.phase));
    s.shot_with("fishing/cast", &float_specks(&s));
    // The bite, read: the tremble is waited through, and the strike comes
    // on the dip.
    assert!(until_the_float(&mut s, Phase::Dipping), "the float never went under");
    s.frames(10);
    s.shot_with("fishing/bite-dip", &float_specks(&s));
    assert!(s.sounds().contains(&crate::audio::Sfx::FloatBite), "the float went under without a sound");
    s.press_use(true);
    s.frame();
    s.press_use(false);
    let hooked = s.until(2.0, |s| s.fishing_float.is_some_and(|f| f.phase == Phase::Fighting));
    assert!(hooked, "a strike on the dip did not hook the fish: {:?}", s.fishing_float.map(|f| f.phase));
    // Played by the gauge: pulled while the line is easy, given when it
    // tightens -- the way a player with only the strain to go on would, a
    // server tick and a frame late.
    let mut reeling = false;
    let mut photographed = false;
    let mut frames = 0;
    let mut tightest: f32 = 0.0;
    while s.fishing_float.is_some() && frames < 60 * 120 {
        let strain = s.fishing_float.map_or(0.0, |f| f.strain);
        tightest = tightest.max(strain);
        if reeling && strain >= 0.5 {
            reeling = false;
            s.press_use(false);
        } else if !reeling && strain <= 0.25 {
            reeling = true;
            s.press_use(true);
        }
        if !photographed && strain > 0.3 {
            s.shot_with("fishing/fight", &float_specks(&s));
            photographed = true;
        }
        s.frame();
        frames += 1;
    }
    s.press_use(false);
    assert!(s.fishing_float.is_none(), "two minutes and the fish was still on");
    let caught = s.until(3.0, |s| s.inventory.count(t::BLOCK_RAW_FISH) > fish_before);
    assert!(caught, "the line came out of the water with no fish (tightest {tightest:.2}): {:?}", s.notice.as_ref().map(|n| &n.0));
    assert!(s.heard_any(|m| matches!(m, ServerMessage::Caught { .. })), "a fish landed and nobody said which");
    assert_eq!(s.inventory.count(t::BLOCK_WORM), worms_before - 1, "the worm the fish took was not the one spent");
    no_corrections(&s);
}

#[test]
fn a_player_who_strikes_at_the_tremble_loses_the_fish_and_keeps_the_worm() {
    use crate::logic::fishing::Phase;
    let mut s = Scenario::new();
    let pond = at_the_pond(&mut s);
    let (fish_before, worms_before) = (s.inventory.count(t::BLOCK_RAW_FISH), s.inventory.count(t::BLOCK_WORM));
    cast_into(&mut s, pond, 0.6);
    assert!(until_the_float(&mut s, Phase::Nibbling), "the float never trembled");
    s.frames(6);
    s.shot_with("fishing/tremble", &float_specks(&s));
    // Struck at once, on the tremble.
    s.press_use(true);
    s.frame();
    s.press_use(false);
    let gone = s.until(2.0, |s| {
        s.fishing_float.is_none() && s.heard.last().is_some_and(|m| matches!(m, ServerMessage::Line { float: None, .. }))
    });
    assert!(gone, "a strike at a trembling float left the line in the water: {:?}", s.fishing_float.map(|f| f.phase));
    let said = crate::settings::ClientSettings::default().language.text(crate::ui::lang::Msg::FishingStruckTooSoon).to_string();
    assert_eq!(s.notice.as_ref().map(|n| n.0.clone()), Some(said), "the player was not told it was too soon");
    s.seconds(1.0);
    assert_eq!(s.inventory.count(t::BLOCK_WORM), worms_before, "a worm went on a fish that only nosed it");
    assert_eq!(s.inventory.count(t::BLOCK_RAW_FISH), fish_before, "a fish came out on a strike at a tremble");
    no_corrections(&s);
}

#[test]
fn fish_near_the_top_of_a_pond_rise_where_they_are_and_nowhere_else() {
    // Morning, so the fish are feeding; the pond is the one above, and a
    // school is put in it a block under the surface.
    let mut settings = scenario_settings();
    settings.start_time_of_day = 0.3;
    let mut s = Scenario::with(settings);
    let pond = at_the_pond(&mut s);
    let g = GROUND as f32;
    let (cx, cz) = (pond.0 as f32 + 4.5, pond.1 as f32 + 4.5);
    for i in 0..6 {
        let a = i as f32 / 6.0 * std::f32::consts::TAU;
        s.server().spawn_animal(primitive_shared::animals::Species::Fish, (cx + a.cos() * 1.5, g - 0.6, cz + a.sin() * 1.5));
    }
    // Looking out over the water, the rod put away.
    s.look_at(DVec3::new(f64::from(cx), f64::from(g), f64::from(cz) + 1.0));
    let rose = s.until(90.0, |s| s.heard_any(|m| matches!(m, ServerMessage::FishRise { .. })));
    assert!(rose, "a school a block under a pond in the morning never broke the surface in a minute and a half");
    // A little longer, for a picture with more than one ring in it.
    s.until(20.0, |s| s.heard.iter().filter(|m| matches!(m, ServerMessage::FishRise { .. })).count() >= 4);
    let rises: Vec<(f32, f32, f32, bool)> = s
        .heard
        .iter()
        .filter_map(|m| match *m {
            ServerMessage::FishRise { x, y, z, leap } => Some((x, y, z, leap)),
            _ => None,
        })
        .collect();
    for &(x, y, z, _) in &rises {
        // On the pond's surface, never on the grass round it: a ring is a
        // fish under it.
        assert!(
            (pond.0 as f32..pond.0 as f32 + 9.0).contains(&x) && (pond.1 as f32..pond.1 as f32 + 9.0).contains(&z),
            "a fish rose at ({x}, {z}), outside the pond"
        );
        assert!((y - (g + 1.0)).abs() < 0.3, "a ring at height {y}, and the water's surface is {}", g + 1.0);
    }
    // The picture: the rings where they came up, and the school under the
    // water where the server last said it was.
    let mut specks = Vec::new();
    for &(x, y, z, leap) in &rises {
        for i in 0..14 {
            let a = i as f64 / 14.0 * std::f64::consts::TAU;
            let r = 0.6;
            specks.push((DVec3::new(f64::from(x) + a.cos() * r, f64::from(y) - 0.04, f64::from(z) + a.sin() * r), 0.04, t::BLOCK_SNOW));
        }
        if leap {
            specks.push((DVec3::new(f64::from(x), f64::from(y) + 0.6, f64::from(z)), 0.15, t::BLOCK_GRAVEL));
        }
    }
    for state in s.entities.values() {
        if let primitive_shared::protocol::EntityKind::Animal { species, .. } = state.kind {
            if species.swims() {
                specks.push((DVec3::new(state.x, state.y + 0.15, state.z), 0.12, t::BLOCK_GRAVEL));
            }
        }
    }
    s.shot_with("fishing/rises", &specks);
    no_corrections(&s);
}

// ---------------------------------------------------------------- the woods' and the water's animals
//
// What each of the five is for, played end to end against the real server:
// a hare runs, a bear at its hive in autumn comes at whoever walks up, a fox
// carries a grouse out of a coop somebody left open, a cow elk stands over
// her calf, a flock of ducks goes up off the pond, a frog goes quiet, and a
// beaver goes under. See `primitive_shared::animals`, the module doc's
// "woods' and water's five", and the server's `logic::animals::woods`.

/// The client's own copy of an animal, as the last snapshot said it: where
/// it is, what its body is doing, and its tack byte.
fn seen_animal(s: &Scenario, id: primitive_shared::protocol::EntityId) -> Option<(DVec3, primitive_shared::protocol::Attitude, u8)> {
    match s.entities.get(&id) {
        Some(primitive_shared::protocol::EntityState {
            kind: primitive_shared::protocol::EntityKind::Animal { attitude, tack, .. },
            x,
            y,
            z,
            ..
        }) => Some((DVec3::new(*x, *y, *z), *attitude, *tack)),
        _ => None,
    }
}

/// A pond cut into the field, two deep, `along` by `across` cells from
/// `(x, z)`: its surface level with the grass round it.
fn dig_a_pond(s: &mut Scenario, x: i32, z: i32, across: i32, along: i32) {
    s.fill((x, GROUND - 1, z), (x + along - 1, GROUND, z + across - 1), t::BLOCK_WATER);
}

fn apart_on_the_ground(a: DVec3, b: DVec3) -> f64 {
    (a.x - b.x).hypot(a.z - b.z)
}

/// A picture taken from `from`, looking at `at`, with the player left where
/// they stand: the camera is this client's alone and the server never hears
/// of it, so a fox that will only come with the player twenty blocks off can
/// still be photographed from four.
fn photograph(s: &mut Scenario, from: DVec3, at: DVec3, name: &str) {
    let kept = (s.camera.position, s.camera.yaw, s.camera.pitch);
    let dir = (at - from).as_vec3().normalize();
    s.camera.position = from;
    s.camera.yaw = dir.z.atan2(dir.x);
    s.camera.pitch = dir.y.asin();
    s.shot(name);
    (s.camera.position, s.camera.yaw, s.camera.pitch) = kept;
}

/// Where the server has an animal's feet, as a point.
fn server_sees(s: &Scenario, id: primitive_shared::protocol::EntityId) -> Option<DVec3> {
    s.server().animal_position(id).map(|p| DVec3::new(f64::from(p.0), f64::from(p.1), f64::from(p.2)))
}

#[test]
fn a_hare_the_player_walks_at_bolts_and_is_not_caught() {
    use primitive_shared::animals::Species;
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    s.seconds(0.5);
    let feet = s.feet();
    let hare = s
        .server()
        .spawn_animal(Species::Hare, (feet.x as f32 + 9.0, feet.y as f32, feet.z as f32))
        .expect("no hare would come");
    s.seconds(1.0);
    s.face(0.0);
    s.hold(Action::Forward);
    let fled = s.until(8.0, |s| server_sees(s, hare).is_some_and(|at| apart_on_the_ground(at, s.feet()) > 16.0));
    s.release(Action::Forward);
    assert!(fled, "a hare nine blocks off let a walking player close on it for eight seconds");
    no_corrections(&s);
}

/// **A boar that charges stops, turns where it stands, and comes again -- and
/// never gores while it is still coming round.** The owner's complaint, as a
/// player sees it: "it charges, then turns round on a perfect arc, runs
/// back and strikes while it is still turning, like a robot". Played: a
/// boar provoked at close range, a sidestep as it arrives, and eight seconds
/// of what the client is sent -- where the boar is, which way it faces, and
/// every blow that takes health off. See `animals::GROUND_TURN_ACCEL` for
/// the body under it and `hunter::gore` for the blow.
#[test]
fn a_boar_charging_a_player_who_sidesteps_stops_turns_and_comes_again_and_never_gores_mid_turn() {
    use primitive_shared::animals::Species;
    use primitive_shared::protocol::EntityKind;
    let mut s = Scenario::new();
    s.server().hold_wild_spawning();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    s.seconds(0.5);
    s.face(0.0);
    let feet = s.feet();
    let boar = s
        .server()
        .spawn_animal(Species::Boar, (feet.x as f32 + 2.8, feet.y as f32, feet.z as f32 + 0.3))
        .expect("no boar would come");
    // What the player is shown, a frame at a time: the boar's middle, its
    // facing, the player's own feet and health.
    struct Seen {
        boar: DVec3,
        yaw: f32,
        feet: DVec3,
        health: f32,
    }
    let look = |s: &Scenario| {
        let state = s.entities.get(&boar)?;
        let EntityKind::Animal { yaw, .. } = state.kind else {
            return None;
        };
        Some(Seen { boar: DVec3::new(state.x, state.y, state.z), yaw, feet: s.feet(), health: s.health })
    };
    // The sidestep, as soon as it is seen coming: it spawned 2.8 off, and a
    // tenth of a block nearer is a boar that has wound up and set off. Late
    // enough that some runs take the tusks and some see it go past -- the
    // properties below are asked of both.
    let coming = s.until(8.0, |s| look(s).is_some_and(|b| apart_on_the_ground(b.boar, b.feet) < 2.7));
    assert!(coming, "a boar a few blocks off never came at the player");
    let mut seen: Vec<Seen> = Vec::new();
    s.hold(Action::Left);
    for _ in 0..(0.6 / FRAME) as u32 {
        s.frame();
        seen.extend(look(&s));
    }
    s.release(Action::Left);
    for _ in 0..(8.0 / FRAME) as u32 {
        s.frame();
        seen.extend(look(&s));
    }
    // **...and then it is gone up to.** A boar that is not angry only comes
    // at somebody inside its provoking range (`Species::provoke_range`,
    // three), and a sidestep that carried the player out of it leaves a
    // boar watching, which is its design and not this scenario's question.
    // So the player walks back up to it, and it has to come again rather
    // than stand there -- the blows of this part are judged with the rest.
    let back_at = |seen: &[Seen]| {
        seen.iter().skip(60).any(|b| apart_on_the_ground(b.boar, b.feet) < 2.3)
            || seen.windows(2).any(|w| w[1].health < w[0].health - 0.05)
    };
    if !back_at(&seen) {
        if let Some(b) = look(&s) {
            s.face(((b.boar.z - b.feet.z) as f32).atan2((b.boar.x - b.feet.x) as f32));
        }
        s.hold(Action::Forward);
        for _ in 0..(6.0 / FRAME) as u32 {
            s.frame();
            seen.extend(look(&s));
            if seen.last().is_some_and(|b| apart_on_the_ground(b.boar, b.feet) < 2.8) {
                break;
            }
        }
        s.release(Action::Forward);
        for _ in 0..(4.0 / FRAME) as u32 {
            s.frame();
            seen.extend(look(&s));
        }
    }
    let swing = |from: f32, to: f32| {
        let d = (to - from).rem_euclid(std::f32::consts::TAU);
        if d > std::f32::consts::PI { d - std::f32::consts::TAU } else { d }
    };
    // **Every blow came from a boar facing the player and settled.** Judged
    // against where the player stood over the last few frames, the nearest
    // of them to its nose: a client's own feet run ahead of the ones the
    // server judged the blow by, by the round trip, and a player strafing
    // at a block from the tusks is a tenth of a radian a frame. The
    // allowance over `STRIKE_AIM` is for the facing, which is the last one
    // sent.
    let mut blows = 0;
    for i in 1..seen.len() {
        // A blow, not the bleeding after one: a gore is a fifth of the bar
        // at once, and the wound it leaves takes health off a hair a frame.
        if seen[i].health >= seen[i - 1].health - 0.05 {
            continue;
        }
        blows += 1;
        let b = &seen[i - 1];
        let off = (1..=i.min(8))
            .map(|k| {
                let p = &seen[i - k];
                let toward = ((p.feet.z - b.boar.z) as f32).atan2((p.feet.x - b.boar.x) as f32);
                swing(b.yaw, toward).abs()
            })
            .fold(f32::MAX, f32::min);
        let back = i.min(6);
        let turned = swing(seen[i - back].yaw, b.yaw).abs() / ((back - 1).max(1) as f32 * FRAME);
        assert!(off < 0.65, "a blow landed at frame {i} from a boar {off:.2} rad off facing the player");
        assert!(turned < 1.8, "a blow landed at frame {i} from a boar turning at {turned:.2} rad/s");
    }
    // **It stopped before it came round.** Speed over six frames, because
    // what the client holds is the last snapshot and it moves in steps of
    // three frames. The charge's line is the facing at its fastest; from
    // there until its nose is three quarters round, every moment it is
    // between a quarter and three quarters off that line it is shown at no
    // more than a walk.
    let speed = |i: usize| apart_on_the_ground(seen[i - 6].boar, seen[i].boar) / (6.0 * f64::from(FRAME));
    let peak = (6..seen.len()).max_by(|&a, &b| speed(a).total_cmp(&speed(b))).expect("a run");
    let charged = seen[peak].yaw;
    let mut fastest_round = 0.0f64;
    for (i, b) in seen.iter().enumerate().skip(peak) {
        let off = swing(charged, b.yaw).abs();
        if off >= std::f32::consts::FRAC_PI_4 * 3.0 {
            break;
        }
        if off > std::f32::consts::FRAC_PI_4 {
            fastest_round = fastest_round.max(speed(i));
        }
    }
    assert!(
        speed(peak) > f64::from(Species::Boar.walk_speed()) * 1.5,
        "the boar never ran: {:.1} blocks a second at the most",
        speed(peak)
    );
    assert!(
        fastest_round < f64::from(Species::Boar.walk_speed()),
        "the boar came round at {fastest_round:.1} blocks a second -- an arc, not a stop and a turn"
    );
    // **...and came again.** It is back at the player or has struck them:
    // a boar that ran off and stayed off would pass everything above by
    // never fighting.
    let came = blows > 0 || seen.iter().skip(60).any(|b| apart_on_the_ground(b.boar, b.feet) < 2.3);
    assert!(came, "the boar that missed never came at the player again");
    if let Some(b) = seen.last() {
        photograph(&mut s, b.feet + DVec3::new(-3.0, 2.5, 3.0), b.boar, "animals/boar_after_the_sidestep");
    }
    no_corrections(&s);
}

#[test]
fn a_bear_eating_at_a_wild_hive_in_autumn_comes_at_a_player_who_walks_up() {
    use primitive_shared::animals::Species;
    use primitive_shared::bees::{hive_holding, honey_in, HIVE_FULL};
    let mut s = Scenario::new();
    // Two days into the first autumn, at noon. Asked of the calendar rather
    // than worked out from `SEASON_DAYS`, because the world does not open on
    // the first day of spring (`season::WORLD_OPENS_ON_DAY`): two and a half
    // seasons in was midwinter, and this bear slept through its scenario.
    let autumn = (0..400)
        .map(|q| q as f32 * 0.25)
        .find(|&day| primitive_shared::season::Season::at(day) == primitive_shared::season::Season::Autumn)
        .expect("a year with no autumn");
    s.server().set_world_days(autumn + 2.5);
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    // A trunk twenty-two blocks off with a full hive on its near side.
    let trunk = x0 + 22;
    let hive = (trunk - 1, GROUND + 2, z);
    s.build(&[
        ((trunk, GROUND + 1, z), t::BLOCK_LOG),
        ((trunk, GROUND + 2, z), t::BLOCK_LOG),
        ((trunk, GROUND + 3, z), t::BLOCK_LOG),
        (hive, hive_holding(HIVE_FULL)),
    ]);
    let bear = s
        .server()
        .spawn_animal(Species::Bear, (trunk as f32 - 4.5, (GROUND + 1) as f32, z as f32 + 0.5))
        .expect("no bear would come");
    // It finds the hive and eats: the comb goes down on this client's copy.
    let ate = s.until(30.0, |s| s.block(hive).is_some_and(|b| honey_in(b) < HIVE_FULL));
    assert!(ate, "a bear stood beside a full hive in autumn for half a minute and did not touch it");
    let hive_side = DVec3::new(trunk as f64 - 1.5, (GROUND + 2) as f64, z as f64 + 0.5);
    photograph(&mut s, hive_side + DVec3::new(-5.0, 1.5, 4.0), hive_side, "animals/bear_at_the_hive");
    // Walking up to look: somewhere inside its guard, and it comes.
    //
    // **Came is "reached the player or struck them", over the walk and the
    // wait both.** A bear quick off the mark charges while the player is
    // still walking up, and a charge that lands knocks the player back: a
    // check that only started counting once the walk was over, and only by
    // distance, missed exactly the bear that did its job best -- which is
    // how this went red once, with the machine loaded and the bear early.
    let struck = |s: &Scenario| s.heard_any(|m| matches!(m, ServerMessage::Health { current, max } if current < max));
    let reached = |s: &Scenario| server_sees(s, bear).is_some_and(|at| apart_on_the_ground(at, s.feet()) < 2.6);
    s.face(0.0);
    s.hold(Action::Forward);
    let near = s.until(10.0, |s| {
        reached(s) || struck(s) || server_sees(s, bear).is_some_and(|at| apart_on_the_ground(at, s.feet()) < 8.0)
    });
    s.release(Action::Forward);
    assert!(near, "the player never got near the bear");
    let came = s.until(8.0, |s| reached(s) || struck(s));
    assert!(came, "a bear at its hive let a player stand eight blocks off");
}

#[test]
fn a_fox_takes_a_grouse_out_of_a_coop_left_open_and_carries_it_off() {
    use primitive_shared::animals::Species;
    use primitive_shared::horse::TACK_CARRYING;
    let mut s = Scenario::new();
    // **Only the fox and the grouse.** A run that went red had two wild hares
    // in the field beside the coop, and a hare in sight is quarry to a fox
    // as much as a grouse is: whatever the scenario is asking, it is not
    // asking about those.
    s.server().hold_wild_spawning();
    let (x0, z) = FIELD;
    // **A coop**: stone walls round a three-by-three floor, a roof two blocks
    // up, and the door left open -- one cell wide, the full two high, on the
    // side facing the fox. Low, because a hen house is: under a roof three up
    // a grouse flutters at the rafters out of any fox's reach, and the first
    // version of this scenario watched a fox pace under one for forty
    // seconds.
    let (cx, cz) = (x0 + 14, z - 2);
    let mut cells = Vec::new();
    for dx in 0..5 {
        for dz in 0..5 {
            let edge = dx == 0 || dx == 4 || dz == 0 || dz == 4;
            for dy in 1..=2 {
                let door = dx == 0 && dz == 2;
                if edge && !door {
                    cells.push(((cx + dx, GROUND + dy, cz + dz), t::BLOCK_COBBLESTONE));
                }
            }
            cells.push(((cx + dx, GROUND + 3, cz + dz), t::BLOCK_PLANKS));
        }
    }
    // The player well back, standing still: a fox does not come for a bird
    // with somebody watching from close by.
    s.stand_at(feet_on(cx - 24, cz + 2));
    s.seconds(1.0);
    s.build(&cells);
    s.server()
        .spawn_animal(Species::Fowl, (cx as f32 + 2.5, (GROUND + 1) as f32, cz as f32 + 2.5))
        .expect("no grouse would come");
    let fox = s
        .server()
        .spawn_animal(Species::Fox, (cx as f32 - 3.5, (GROUND + 1) as f32, cz as f32 + 2.5))
        .expect("no fox would come");
    let carried = s.until(40.0, |s| {
        s.server().animals_of(Species::Fowl).is_empty() && seen_animal(s, fox).is_some_and(|(_, _, tack)| tack & TACK_CARRYING != 0)
    });
    assert!(carried, "a fox at the open door of a coop with a grouse in it came away with nothing");
    // ...and it comes out with it: a kill is eaten where the fox was going,
    // not in the coop. Out means off the coop's floor by a stride -- where it
    // goes then is round the back, away from the player watching, which is
    // what a fox would do.
    let out = |at: DVec3| {
        let (x, z) = (at.x - cx as f64, at.z - cz as f64);
        !(-1.0..6.0).contains(&x) || !(-1.0..6.0).contains(&z)
    };
    let gone = s.until(12.0, |s| server_sees(s, fox).is_none_or(out));
    assert!(gone, "the fox stayed in the coop with the grouse in its jaws");
    // The picture once it is out in the open, the grouse still in its jaws.
    if let Some((at, _, tack)) = seen_animal(&s, fox) {
        assert!(tack & TACK_CARRYING != 0, "the fox dropped the grouse with nobody near it");
        photograph(&mut s, at + DVec3::new(-2.2, 1.0, 2.0), at, "animals/fox_carrying_the_grouse");
    }
}

#[test]
fn a_cow_elk_with_her_calf_comes_at_a_player_who_walks_up_on_it() {
    use primitive_shared::animals::Species;
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    s.seconds(0.5);
    let cow = s
        .server()
        .spawn_animal(Species::Elk, (x0 as f32 + 16.5, (GROUND + 1) as f32, z as f32 + 0.5))
        .expect("no elk would come");
    s.server().animal_gives_birth(cow).expect("the cow had no calf");
    s.seconds(1.0);
    if let Some((at, _, _)) = seen_animal(&s, cow) {
        photograph(&mut s, at + DVec3::new(-5.5, 1.2, 3.5), at, "animals/elk_cow_and_calf");
    }
    s.face(0.0);
    s.hold(Action::Forward);
    let came = s.until(12.0, |s| server_sees(s, cow).is_some_and(|at| apart_on_the_ground(at, s.feet()) < 2.8));
    s.release(Action::Forward);
    assert!(came, "a cow elk let a player walk up on her calf");
}

#[test]
fn a_flock_of_ducks_goes_up_off_the_pond_when_a_player_comes_down_the_bank() {
    use primitive_shared::animals::Species;
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    s.seconds(1.0);
    dig_a_pond(&mut s, x0 + 12, z - 4, 9, 10);
    let ducks: Vec<_> = (0..3)
        .filter_map(|n| {
            s.server()
                .spawn_animal(Species::Duck, (x0 as f32 + 16.5 + n as f32, GROUND as f32 + 0.6, z as f32 + 0.5 + n as f32))
        })
        .collect();
    assert_eq!(ducks.len(), 3, "the ducks would not come");
    // **Until they are all sitting on it**, not after a fixed wait: the world
    // goes on round a scenario, its spawner puts a fox or a wolf where it
    // likes, and a flock put up by one of those is doing its job -- and comes
    // back down on its own pond (`woods::duck`), which is what this waits for.
    let on_the_water =
        |s: &Scenario| ducks.iter().all(|&d| seen_animal(s, d).is_some_and(|(at, _, _)| (at.y - f64::from(GROUND)).abs() < 1.6));
    assert!(s.until(15.0, on_the_water), "the ducks never settled on the pond");
    let flock = DVec3::new(x0 as f64 + 17.5, GROUND as f64 + 0.8, z as f64 + 1.5);
    photograph(&mut s, flock + DVec3::new(-4.0, 1.4, 2.5), flock, "animals/ducks_on_the_pond");
    s.face(0.0);
    s.hold(Action::Forward);
    let up = s.until(10.0, |s| ducks.iter().any(|&d| seen_animal(s, d).is_some_and(|(at, _, _)| at.y > f64::from(GROUND) + 3.0)));
    s.release(Action::Forward);
    assert!(up, "a player walked down to the pond and the ducks sat on");
}

#[test]
fn a_duck_put_up_off_a_deep_pond_goes_up_smoothly_on_the_screen_and_never_under() {
    // **What the owner saw**: ducks that "twitch and dive at random as they
    // fly off". Two things, both the server's. The water was a switch, so a
    // duck on a still pond bounced four tenths of a block twice a second; and
    // a duck's flight was held over the pond's *bed*, so off a deep pond the
    // fright took it down to the mud with its wings open. Both are read here
    // where the player reads them: the position the client draws, frame by
    // frame, between the snapshots it is sent.
    use primitive_shared::animals::Species;
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    s.seconds(1.0);
    // Four deep and twenty across, its surface level with the grass round it:
    // wide enough that the duck is still over it when it reads the ground
    // ahead (`flight_floor`'s look-ahead), which is where a flight held over
    // the bed took it down. In pieces, because one fill that size can outlast
    // the wait for the server to say it was built.
    for (dx, dz) in [(12, -9), (22, -9), (12, 1), (22, 1)] {
        s.fill((x0 + dx, GROUND - 3, z + dz), (x0 + dx + 9, GROUND, z + dz + 9), t::BLOCK_WATER);
    }
    // Six and a half blocks out from the near bank -- further than a bird
    // looks ahead (`AIR_LOOK_AHEAD`, five), so whichever way it is facing
    // when it goes up, all it can see under it is water -- and the player
    // stops on the grass at the edge, inside how far it notices somebody.
    let duck = s
        .server()
        .spawn_animal(Species::Duck, (x0 as f32 + 18.5, GROUND as f32 + 0.6, z as f32 + 0.5))
        .expect("no duck would come");
    let surface = f64::from(GROUND) + f64::from(primitive_shared::fluid::surface_height(t::BLOCK_WATER));
    // What the client draws is the body's *middle* (`Entities::drawn_at`; the
    // feet are half a height under it), so "on the water" is the middle at
    // the surface and "off it" is the feet over it.
    let half = f64::from(Species::Duck.height()) * 0.5;
    let settled = s.until(10.0, |s| s.sim.drawn_at(duck).is_some_and(|at| (at.y - surface).abs() < 0.3));
    assert!(settled, "the duck never settled on the pond");
    s.seconds(2.0);
    let shots = std::env::var("PRIMITIVE_SCENARIO_SHOTS").is_ok();
    // Pictures, when asked for: the duck sitting, close and at the water's
    // level, every sixth frame (two snapshots) for a second; then its going,
    // from the far bank, every fifth of a second once it is off its spot.
    let bank = DVec3::new(f64::from(x0) + 26.0, surface + 1.0, f64::from(z) + 7.0);
    // Sitting first: the bounce was there before anybody came.
    let mut track = Vec::new();
    for frame in 0..120 {
        s.frame();
        let at = s.sim.drawn_at(duck).expect("the duck went from the screen");
        track.push(at);
        if shots && frame % 6 == 0 && frame < 60 {
            let close = DVec3::new(track[0].x + 1.4, surface + 0.35, track[0].z + 1.4);
            let look = DVec3::new(track[0].x, surface + 0.15, track[0].z);
            photograph(&mut s, close, look, &format!("animals/duck_sitting_{:02}", frame / 6));
        }
    }
    let (low, high) = track.iter().fold((f64::MAX, f64::MIN), |(l, h), at| (l.min(at.y), h.max(at.y)));
    // Then the walk down to the water, and every frame of what it does.
    s.face(0.0);
    s.hold(Action::Forward);
    let mut shot = 1;
    for frame in 0..(7 * 60) {
        if s.feet().x > f64::from(x0) + 11.6 {
            s.release(Action::Forward);
        }
        s.frame();
        let Some(at) = s.sim.drawn_at(duck) else { break };
        track.push(at);
        if shots && frame % 12 == 0 && shot <= 16 && (at - track[119]).length() > 0.3 {
            photograph(&mut s, bank, at, &format!("animals/duck_flush_{shot:02}"));
            shot += 1;
        }
    }
    s.release(Action::Forward);
    let lowest = track.iter().map(|at| at.y - surface).fold(f64::MAX, f64::min);
    let highest = track.iter().map(|at| at.y - half - surface).fold(f64::MIN, f64::max);
    // **The bounce, as the eye takes it: the body turning round in the
    // vertical.** A rise of more than a hair a frame followed by a fall of
    // the same, or the other way: the bounce did it every third of a second,
    // and a flight's own climb and glide (`AIR_CYCLE`, seven seconds) does it
    // once or twice in the whole walk. Counted rather than measured, because
    // a snapshot that reaches this harness a frame late stalls the body for
    // a frame -- a jolt, but not a turn.
    let rises: Vec<f64> = track.windows(2).map(|w| w[1].y - w[0].y).filter(|dy| dy.abs() > 0.004).collect();
    let turns = rises.windows(2).filter(|w| w[0].signum() != w[1].signum()).count();
    let jolt = track.windows(3).map(|w| ((w[2] - w[1]) - (w[1] - w[0])).length()).fold(0.0, f64::max);
    eprintln!(
        "duck flush: sitting {:.3} up and down, lowest middle {lowest:+.2} of the surface, highest feet {highest:+.2}, {turns} turns in the vertical, worst jolt {jolt:.3} a frame",
        high - low
    );
    // With the pictures, the numbers that go under them: a tenth of a second
    // apart, where the middle is and how far it moved in that frame.
    if shots {
        for (frame, w) in track.windows(2).enumerate().filter(|(f, _)| f % 6 == 0) {
            eprintln!("duck frame {frame}: middle {:+.3} over the surface, step {:.4}", w[1].y - surface, (w[1] - w[0]).length());
        }
    }
    assert!(high - low < 0.05, "a duck sitting on a still pond went up and down {:.2} of a block on the screen", high - low);
    assert!(highest > 2.5, "the duck never got up off the pond ({highest:.2} over it)");
    assert!(lowest > -0.3, "a duck put up off a deep pond went {:.2} under its surface", -lowest);
    assert!(turns <= 4, "a duck on and off a pond turned up and down {turns} times in nine seconds on the screen");
}

#[test]
fn a_frog_at_the_marsh_goes_quiet_when_a_player_walks_up_at_night() {
    use primitive_shared::animals::Species;
    use primitive_shared::protocol::Attitude;
    let mut s = Scenario::new();
    s.server().set_time_of_day(0.9);
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    s.seconds(1.0);
    dig_a_pond(&mut s, x0 + 20, z - 3, 7, 6);
    let frog = s
        .server()
        .spawn_animal(Species::Frog, (x0 as f32 + 19.5, (GROUND + 1) as f32, z as f32 + 0.5))
        .expect("no frog would come");
    s.seconds(3.0);
    assert!(
        seen_animal(&s, frog).is_some_and(|(_, attitude, _)| attitude != Attitude::Alert),
        "a frog alone at night is quiet already"
    );
    s.face(0.0);
    s.hold(Action::Forward);
    let hushed = s.until(8.0, |s| seen_animal(s, frog).is_some_and(|(_, attitude, _)| attitude == Attitude::Alert));
    s.release(Action::Forward);
    assert!(hushed, "a frog went on singing with a player walking up to it");
    let distance = seen_animal(&s, frog).map_or(0.0, |(at, _, _)| apart_on_the_ground(at, s.feet()));
    assert!(distance > 5.0, "the frog only went quiet with the player {distance:.1} blocks off, on top of it");
}

/// **A frog sitting in the pond goes quiet too.** The server hushed it, but
/// a body afloat was shown `Swimming` whatever its mind said, and the chorus
/// is sung by every frog not shown `Alert` (`soundscape::calls`): a frog in
/// the water sang on with a player standing over it -- the marsh's one
/// warning gone wherever the frogs were in it, which is where frogs are.
/// It was the marsh scenario above going red one run in three: the frog had
/// wandered off the bank into the water.
#[test]
fn a_frog_in_the_pond_goes_quiet_when_a_player_walks_up_at_night() {
    use primitive_shared::animals::Species;
    use primitive_shared::protocol::Attitude;
    let mut s = Scenario::new();
    s.server().set_time_of_day(0.9);
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    s.seconds(1.0);
    dig_a_pond(&mut s, x0 + 18, z - 5, 11, 12);
    let frog = s
        .server()
        .spawn_animal(Species::Frog, (x0 as f32 + 23.5, GROUND as f32 - 0.5, z as f32 + 0.5))
        .expect("no frog would come");
    s.seconds(3.0);
    assert!(
        seen_animal(&s, frog).is_some_and(|(_, attitude, _)| attitude == Attitude::Swimming),
        "the frog is not sitting in the pond: {:?}",
        seen_animal(&s, frog)
    );
    s.face(0.0);
    s.hold(Action::Forward);
    let hushed = s.until(8.0, |s| seen_animal(s, frog).is_some_and(|(_, attitude, _)| attitude == Attitude::Alert));
    s.release(Action::Forward);
    assert!(hushed, "a frog in the pond went on singing with a player walking up to it: {:?}", seen_animal(&s, frog));
    let distance = seen_animal(&s, frog).map_or(0.0, |(at, _, _)| apart_on_the_ground(at, s.feet()));
    assert!(distance > 5.0, "the frog in the pond only went quiet with the player {distance:.1} blocks off");
}

#[test]
fn a_beaver_in_its_pond_goes_under_when_a_player_comes_along_the_bank() {
    use primitive_shared::animals::Species;
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    s.seconds(1.0);
    dig_a_pond(&mut s, x0 + 12, z - 4, 9, 10);
    let beaver = s
        .server()
        .spawn_animal(Species::Beaver, (x0 as f32 + 14.5, GROUND as f32 + 0.3, z as f32 + 0.5))
        .expect("no beaver would come");
    // **Swimming first**, as the client sees it: a beaver on its pond. It may
    // have paddled to the bank in the meantime -- it lives on both -- and one
    // on the bank makes for the water before it can go under it, which is a
    // different scenario from this one.
    use primitive_shared::protocol::Attitude;
    let afloat = s.until(15.0, |s| seen_animal(s, beaver).is_some_and(|(_, attitude, _)| attitude == Attitude::Swimming));
    assert!(afloat, "the beaver never swam on its pond");
    let surface = f64::from(GROUND) + 1.0;
    // **Walking at the beaver, wherever it has paddled to, and stopping on
    // the bank**, turned a quarter of a second at a time -- what the name
    // says a player does. The first version walked a straight line down the
    // pond and on into it, and went red about one run in three. Most of that
    // was the beaver's: frightened at the top of its bob it paddled off
    // across the surface instead of diving (`woods::plunge`, and the test
    // `a_beaver_frightened_at_the_top_of_its_bob_still_goes_under`). The
    // rest was the walk: a player who wades in and sinks to the bed is not
    // one on the bank, and the edge is a block and a half short of the water
    // because a quarter of a second of walking is a block.
    let edge = f64::from(x0 + 12) - 1.5;
    let mut under = false;
    for _ in 0..48 {
        if s.feet().x < edge {
            if let Some(at) = server_sees(&s, beaver) {
                let to = at - s.feet();
                s.face(to.z.atan2(to.x) as f32);
            }
            s.hold(Action::Forward);
        } else {
            s.release(Action::Forward);
        }
        under = s.until(0.25, |s| seen_animal(s, beaver).is_some_and(|(at, _, _)| at.y < surface - 0.45));
        if under {
            break;
        }
    }
    s.release(Action::Forward);
    assert!(under, "a beaver on its pond let a player walk up the bank to it");
}

#[test]
fn the_woods_and_the_waters_five_stand_for_their_picture() {
    use primitive_shared::animals::Species;
    // **Not a test of anything but the drawing**: every new animal in one
    // frame through the real renderer, standing about at noon by a pond, so
    // the models, the coats and the poses can be looked at in the light they
    // live in. Asserts only that the five came.
    let mut s = Scenario::new();
    s.server().set_time_of_day(0.45);
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    s.seconds(1.0);
    dig_a_pond(&mut s, x0 + 14, z - 1, 6, 5);
    let at = |dx: f32, dz: f32, y: f32| (x0 as f32 + dx, y, z as f32 + dz);
    let ground = (GROUND + 1) as f32;
    let five = [
        (Species::Fox, at(10.5, -2.5, ground)),
        (Species::Elk, at(12.5, 5.5, ground)),
        (Species::Beaver, at(13.5, 1.5, ground)),
        (Species::Duck, at(16.5, 1.5, GROUND as f32 + 0.6)),
        (Species::Frog, at(13.5, -0.5, ground)),
    ];
    for (species, spot) in five {
        s.server().spawn_animal(species, spot).unwrap_or_else(|| panic!("no {} would come", species.name()));
    }
    s.seconds(0.6);
    let middle = DVec3::new(x0 as f64 + 13.5, GROUND as f64 + 1.1, z as f64 + 1.5);
    photograph(&mut s, middle + DVec3::new(-6.5, 1.6, 1.0), middle, "animals/the_five");
    assert!(s.entities.len() >= 5, "only {} of the five were ever seen", s.entities.len());
}

// ---------------------------------------------------------------- the garden

/// The point to look at to aim at the plant standing in `cell`: where it is
/// drawn (`plant_spot`), a third of the way up.
fn plant_point(cell: (i32, i32, i32), plant: t::BlockId) -> DVec3 {
    let spot = primitive_shared::plant_spot::spot([cell.0, cell.1, cell.2], plant);
    DVec3::new(
        f64::from(cell.0) + f64::from(spot.middle[0]),
        f64::from(cell.1) + f64::from(spot.height) * 0.35,
        f64::from(cell.2) + f64::from(spot.middle[1]),
    )
}

/// The first rooted plant in the pack, if any (`garden::is_rooted`).
fn rooted_in_pack(s: &Scenario) -> Option<t::BlockId> {
    s.inventory.slots().iter().flatten().map(|stack| stack.block).find(|&b| primitive_shared::garden::is_rooted(b))
}

/// Selects the hotbar square holding exactly `block` -- stage and all, where
/// `Scenario::select` takes the first of its kind: a rooted flower and a cut
/// one are the same kind, and planting the wrong one is refused.
fn select_exactly(s: &mut Scenario, block: t::BlockId) {
    let slot = (0..crate::logic::inventory::HOTBAR_SLOTS)
        .find(|&i| s.inventory.block_in(i) == Some(block))
        .unwrap_or_else(|| panic!("{block:#x} is not on the hotbar"));
    s.input.hotbar_slot = slot;
    s.net.send(ClientMessage::SelectSlot { slot: slot as u8 });
    s.frames(3);
}

/// Holds the swing on whatever is aimed at until `cell` holds something else,
/// and says how many frames that took.
fn swing_until_it_changes(s: &mut Scenario, cell: (i32, i32, i32), seconds: f32) -> Option<u32> {
    let was = s.block(cell);
    s.input.breaking = true;
    let mut frames = None;
    for frame in 1..=(seconds / FRAME) as u32 {
        s.frame();
        if s.block(cell) != was {
            frames = Some(frame);
            break;
        }
    }
    s.input.breaking = false;
    s.frames(2);
    frames
}

#[test]
fn a_meadow_mown_with_a_knife_gives_cut_grass_and_grows_back_and_a_bare_hand_only_tears_it() {
    // "Почему-то трава не ломается": the first swing at a meadow takes the
    // grass off it and leaves the turf, a knife gathers what it cut, a hand
    // gathers nothing, and the server grows it back.
    let mut s = Scenario::new();
    s.server().console_command("/time noon");
    let (x0, z) = FIELD;
    let g = GROUND;
    let cut = (x0 + 2, g, z);
    let torn = (x0 + 2, g, z + 1);
    for cell in [cut, torn] {
        s.server().place_block(cell.0, cell.1, cell.2, t::BLOCK_GRASS);
        s.server().place_block(cell.0, cell.1 + 1, cell.2, t::BLOCK_AIR);
    }
    // A patch of tufts and flowers beside it, for the picture of where plants
    // stand in their cells now (`plant_spot`): no two on the same spot.
    let mut patch = Vec::new();
    for dx in 4..9 {
        for dz in -2..3 {
            let plant = if (dx + dz) % 3 == 0 { t::BLOCK_FLOWER } else { t::BLOCK_TALL_GRASS };
            s.server().place_block(x0 + dx, g, z + dz, t::BLOCK_GRASS);
            s.server().place_block(x0 + dx, g + 1, z + dz, plant);
            patch.push((x0 + dx, g + 1, z + dz));
        }
    }
    s.stand_at(feet_on(x0 + 1, z));
    assert!(s.until(5.0, |s| s.block(cut) == Some(t::BLOCK_GRASS)), "the meadow never arrived");
    assert!(s.until(5.0, |s| patch.iter().all(|&c| s.block(c).is_some_and(t::is_cross))), "the patch never arrived");
    let middle = DVec3::new(f64::from(x0) + 6.5, f64::from(g) + 1.0, f64::from(z) + 0.5);
    photograph(&mut s, middle + DVec3::new(-3.5, 2.2, 0.8), middle, "garden/plants_off_the_grid");
    s.shot("garden/meadow_before_the_mow");

    s.give(t::BLOCK_FLINT_KNIFE, 1);
    s.select(t::BLOCK_FLINT_KNIFE);
    s.look_at_face(cut, (0, 1, 0));
    assert!(swing_until_it_changes(&mut s, cut, 5.0).is_some(), "the knife never took the grass off");
    let mown = s.block(cut).unwrap();
    assert!(primitive_shared::garden::is_mown(mown), "the first swing left {mown:#x}, not mown turf");
    assert!(
        s.until(4.0, |s| s.inventory.count(t::BLOCK_FIBER) > 0 || !s.server().items_of(t::BLOCK_FIBER).is_empty()),
        "a knife mowed a meadow and nothing was gathered"
    );
    s.shot("garden/meadow_after_the_mow");

    // A bare hand: the grass comes off, and nothing with it.
    let fibre_before = s.server().items_of(t::BLOCK_FIBER).len() as u32 + s.inventory.count(t::BLOCK_FIBER);
    s.input.hotbar_slot = (0..crate::logic::inventory::HOTBAR_SLOTS).find(|&i| s.inventory.block_in(i).is_none()).expect("an empty hand");
    s.net.send(ClientMessage::SelectSlot { slot: s.input.hotbar_slot as u8 });
    s.frames(3);
    s.look_at_face(torn, (0, 1, 0));
    assert!(swing_until_it_changes(&mut s, torn, 5.0).is_some(), "a hand never tore the grass off");
    assert!(primitive_shared::garden::is_mown(s.block(torn).unwrap()), "a hand's swing did not leave mown turf");
    s.seconds(1.0);
    let fibre_after = s.server().items_of(t::BLOCK_FIBER).len() as u32 + s.inventory.count(t::BLOCK_FIBER);
    assert_eq!(fibre_after, fibre_before, "a bare hand gathered cut grass");

    // ...and it grows back, on the server, where everybody sees it.
    s.server().advance_growth(primitive_shared::garden::MOWN_REGROW_SECONDS * 1.4);
    assert!(
        s.until(3.0, |s| s.block(cut) == Some(t::BLOCK_GRASS) && s.block(torn) == Some(t::BLOCK_GRASS)),
        "the mown meadow never grew back: {:?} {:?}",
        s.block(cut),
        s.block(torn)
    );
    no_corrections(&s);
}

#[test]
fn a_meadow_the_water_stood_on_comes_out_of_it_bare_earth_and_has_not_grown_back_an_hour_later() {
    // "После затопления трава снова появляется": the water over a meadow
    // only hid its blades, and the frame it went they were all there again.
    // Now the turf it stood on drowns (`garden::drowned`): bare earth, no
    // blades, greening over from its rim as stubble first and growing its
    // blades on the mown clock after that -- so an hour on it is not a
    // meadow yet.
    let mut s = Scenario::new();
    s.server().console_command("/time noon");
    let (x0, z) = FIELD;
    let centre = (x0 + 4, GROUND, z);
    open_meadow(&s, centre, t::BLOCK_GRASS);
    // A kerb of stone round the middle three by three, so the water stays
    // where it is poured instead of running off over the field.
    for dx in -2..=2i32 {
        for dz in -2..=2i32 {
            if dx.abs() == 2 || dz.abs() == 2 {
                s.server().place_block(centre.0 + dx, GROUND + 1, centre.2 + dz, t::BLOCK_STONE);
            }
        }
    }
    let pond: Vec<(i32, i32, i32)> =
        (-1..=1).flat_map(|dx| (-1..=1).map(move |dz| (centre.0 + dx, GROUND, centre.2 + dz))).collect();
    s.stand_at(feet_on(x0, z));
    assert!(
        s.until(5.0, |s| pond.iter().all(|&c| s.block(c) == Some(t::BLOCK_GRASS))
            && s.block((centre.0 + 2, GROUND + 1, centre.2)) == Some(t::BLOCK_STONE)),
        "the meadow never arrived"
    );
    assert!(s.blades_over(centre) > 0, "no blades stood on the meadow before the flood");

    // The flood: the middle and its four sides full, the corners filled from them.
    for (dx, dz) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
        s.server().place_block(centre.0 + dx, GROUND + 1, centre.2 + dz, t::BLOCK_WATER);
    }
    assert!(
        s.until(10.0, |s| pond.iter().all(|&c| s.block(c) == Some(t::BLOCK_DIRT))),
        "the turf under the flood never drowned: {:?}",
        pond.iter().map(|&c| s.block(c).map(t::block_name)).collect::<Vec<_>>()
    );
    // ...and the water let out.
    for &(x, y, z) in &pond {
        s.server().place_block(x, y + 1, z, t::BLOCK_AIR);
    }
    assert!(
        s.until(5.0, |s| pond.iter().all(|&(x, y, z)| s.block((x, y + 1, z)) == Some(t::BLOCK_AIR))),
        "the water never went"
    );
    s.frames(10);
    for &cell in &pond {
        assert_eq!(s.blades_over(cell), 0, "the meadow stood at {cell:?} the moment the water went");
    }
    s.shot("grass-bugs/meadow_after_the_flood");

    // An hour on -- the time a mown meadow takes, short of its jitter --
    // the earth may have greened at its rim, but only as stubble.
    s.server().advance_growth(primitive_shared::garden::MOWN_REGROW_SECONDS * 0.7);
    s.frames(30);
    for &cell in &pond {
        let ground = s.block(cell).unwrap_or(t::BLOCK_AIR);
        assert!(
            ground == t::BLOCK_DIRT || primitive_shared::garden::is_mown(ground),
            "the drowned turf at {cell:?} is {} an hour after the flood",
            t::block_name(ground)
        );
        assert_eq!(s.blades_over(cell), 0, "the meadow grew back at {cell:?} within the hour");
    }
    no_corrections(&s);
}

/// A patch of open meadow round `centre`: turf with air over it, so the
/// blades grow there as they do in a field (`engine::meadow`).
fn open_meadow(s: &Scenario, centre: (i32, i32, i32), ground: t::BlockId) {
    for dx in -2..=2 {
        for dz in -2..=2 {
            s.server().place_block(centre.0 + dx, centre.1, centre.2 + dz, ground);
            s.server().place_block(centre.0 + dx, centre.1 + 1, centre.2 + dz, t::BLOCK_AIR);
        }
    }
}

/// What a player holding the button on a meadow sees and hears, frame by
/// frame: when the grass went, whether the blades were gone in that very
/// frame, what was heard and whether anything flew.
struct Mow {
    /// Frames from the press to the frame the mown turf arrived.
    frames: u32,
    blades_before: usize,
    /// Blades on the turf in the frame the server's word was applied.
    blades_then: usize,
    rustled: bool,
    thudded: bool,
    specks: usize,
    /// What the turf was when the button had been held `held` seconds.
    after: t::BlockId,
}

/// Holds the button on `turf` for `held` seconds through `breaking` -- a
/// mouse button, or a thumb rested on the glass -- and watches.
fn hold_on_the_meadow(s: &mut Scenario, turf: (i32, i32, i32), held: f32, mut breaking: impl FnMut(&mut Scenario) -> bool) -> Mow {
    use crate::audio::bank::{Impact, Material};
    let blades_before = s.blades_over(turf);
    let heard_before = s.sounds().len();
    let specks_before = s.specks_thrown();
    let mut mown_at = None;
    let mut blades_then = usize::MAX;
    for frame in 1..=(held / FRAME) as u32 {
        s.input.breaking = breaking(s);
        s.frame();
        if mown_at.is_none() && s.block(turf).is_some_and(primitive_shared::garden::is_mown) {
            mown_at = Some(frame);
            blades_then = s.blades_over(turf);
        }
    }
    s.input.breaking = false;
    s.frames(2);
    let heard: Vec<crate::audio::Sfx> = s.sounds()[heard_before..].to_vec();
    let grass = Material::of(t::BLOCK_TALL_GRASS);
    Mow {
        frames: mown_at.unwrap_or(0),
        blades_before,
        blades_then,
        rustled: heard.contains(&crate::audio::Sfx::Material(Impact::Break, grass)),
        thudded: heard.iter().any(|sfx| matches!(sfx, crate::audio::Sfx::Material(Impact::Place, _))),
        specks: s.specks_thrown() - specks_before,
        after: s.block(turf).unwrap_or(t::BLOCK_AIR),
    }
}

#[test]
fn grass_held_under_the_button_is_cut_in_the_frame_the_server_says_so_with_a_rustle_and_the_turf_stays() {
    // **"Трава не ломается", the second time.** The mow was there and every
    // test of it passed; what the owner saw was a player's: the button held
    // on a meadow for as long as it takes to "break the grass", the quarter
    // second of the mow lost inside it, no sound but the thud of a turf being
    // *set down*, nothing flying -- and the hold rolling straight on into the
    // sod, so after three seconds the grass was gone the way it always went,
    // with the earth. Asked here as the player asks it: holding the button.
    let mut s = Scenario::new();
    s.server().console_command("/time noon");
    let (x0, z) = FIELD;
    let turf = (x0 + 3, GROUND, z);
    open_meadow(&s, turf, t::BLOCK_GRASS);
    s.stand_at(feet_on(x0, z));
    assert!(s.until(5.0, |s| s.block(turf) == Some(t::BLOCK_GRASS) && s.block((turf.0, turf.1 + 1, turf.2)) == Some(t::BLOCK_AIR)), "the meadow never arrived");
    s.look_at_face(turf, (0, 1, 0));
    assert_eq!(s.aimed().map(|(c, _)| c), Some(turf), "the crosshair is not on the turf");
    s.shot("grass-bugs/meadow_before_the_swing");

    let mow = hold_on_the_meadow(&mut s, turf, 6.0, |_| true);
    s.shot("grass-bugs/meadow_after_the_swing");
    assert!(mow.blades_before > 0, "no blades stood on the open turf to be cut");
    assert!(mow.frames > 0, "a held button never cut the grass");
    assert!(
        (mow.frames as f32) * FRAME < primitive_shared::garden::mow_seconds(None).unwrap() + 0.3,
        "the grass took {} frames to go",
        mow.frames
    );
    assert_eq!(mow.blades_then, 0, "the blades were still standing in the frame the mown turf arrived");
    assert!(mow.rustled, "the grass went without the sound of grass being cut");
    assert!(!mow.thudded, "the mow was heard as a turf being set down");
    assert!(mow.specks > 0, "the grass went and nothing flew");
    assert!(
        primitive_shared::garden::is_mown(mow.after),
        "six seconds of the button held on grass ended as {} -- the hold went on into the sod",
        t::block_name(mow.after)
    );
    // ...and the sod is a second press, as the design says.
    assert!(swing_until_it_changes(&mut s, turf, 6.0).is_some(), "a second press never lifted the sod");
    assert_eq!(s.block(turf).map(t::block_kind), Some(t::BLOCK_DIRT), "the second press left {:?}", s.block(turf));
    no_corrections(&s);
}

#[test]
fn on_glass_a_thumb_rested_on_the_meadow_cuts_the_grass_and_goes_no_further() {
    use crate::platform::touch::Touch;
    use crate::platform::{Size, TouchPhase};
    // The phone draws no blades by default (`settings::grass_reach`), so
    // what tells a thumb its grass is cut is the stubble on the turf's top,
    // the rustle and the cut grass flying -- and a thumb is held longer than
    // a click, which is the hold most likely to go on into the sod.
    let mut s = Scenario::new();
    s.server().console_command("/time noon");
    let (x0, z) = FIELD;
    let turf = (x0 + 3, GROUND, z + 1);
    open_meadow(&s, turf, t::BLOCK_GRASS);
    s.stand_at(feet_on(x0, z + 1));
    assert!(s.until(5.0, |s| s.block(turf) == Some(t::BLOCK_GRASS)), "the meadow never arrived");
    s.look_at_face(turf, (0, 1, 0));
    let phone = Size { width: 2712, height: 1220 };
    let mut touch = Touch::default();
    touch.resize(phone, crate::settings::TouchLayout::default(), 1.0);
    // A thumb in the look area, well right of the stick and below the
    // buttons' column: where a player rests it to break what is aimed at.
    let thumb = (phone.width as f32 * 0.62, phone.height as f32 * 0.45);
    touch.handle(3, TouchPhase::Started, thumb.0, thumb.1, std::time::Instant::now());
    let mow = hold_on_the_meadow(&mut s, turf, 6.0, |_| touch.is_mining(std::time::Instant::now()));
    touch.handle(3, TouchPhase::Ended, thumb.0, thumb.1, std::time::Instant::now());
    assert!(mow.frames > 0, "a thumb rested on the meadow never cut the grass");
    assert!(mow.rustled && !mow.thudded, "the thumb's mow was not heard as grass cut (rustle {}, thud {})", mow.rustled, mow.thudded);
    assert!(mow.specks > 0, "the thumb cut the grass and nothing flew");
    assert!(
        primitive_shared::garden::is_mown(mow.after),
        "a thumb rested six seconds on grass ended as {} -- it went on into the sod",
        t::block_name(mow.after)
    );
    no_corrections(&s);
}

#[test]
fn a_row_of_tufts_comes_away_half_a_second_each_and_gives_fibre_and_leaves_no_blades() {
    // The other half of "трава не ломается": the tufts are blocks, and a
    // player swinging at one has to see it go quickly and get its fibre --
    // from about one tuft in two, by design (`fibrous` on the server: a
    // meadow that paid a strand a tuft paid for every tool in a minute), so
    // a row of them, as a player pulls a row.
    let mut s = Scenario::new();
    s.server().console_command("/time noon");
    let (x0, z) = FIELD;
    // Within reach, and each one in the clear when its turn comes: the last
    // stands behind the first.
    let tufts: Vec<(i32, i32, i32)> = [(2, 2), (2, 1), (2, 3), (3, 2)].iter().map(|&(dx, dz)| (x0 + dx, GROUND + 1, z + dz)).collect();
    for &tuft in &tufts {
        s.server().place_block(tuft.0, tuft.1 - 1, tuft.2, t::BLOCK_GRASS);
        s.server().place_block(tuft.0, tuft.1, tuft.2, t::BLOCK_TALL_GRASS);
    }
    s.stand_at(feet_on(x0, z + 2));
    assert!(s.until(5.0, |s| tufts.iter().all(|&c| s.block(c) == Some(t::BLOCK_TALL_GRASS))), "the tufts never arrived");
    for &tuft in &tufts {
        s.look_at(plant_point(tuft, t::BLOCK_TALL_GRASS));
        assert_eq!(s.aimed().map(|(c, _)| c), Some(tuft), "the crosshair is not on the tuft it is drawn on");
        let frames = swing_until_it_changes(&mut s, tuft, 4.0).expect("a tuft never came away");
        assert!((frames as f32) * FRAME < 1.0, "a tuft took {frames} frames by hand");
        assert_eq!(s.block(tuft), Some(t::BLOCK_AIR), "the tuft left {:?}", s.block(tuft));
        // ...and the turf under it is left mown, not standing in blades.
        assert_eq!(s.blades_over((tuft.0, tuft.1 - 1, tuft.2)), 0, "blades stood where a tuft was pulled");
    }
    assert!(
        s.until(4.0, |s| s.inventory.count(t::BLOCK_FIBER) > 0 || !s.server().items_of(t::BLOCK_FIBER).is_empty()),
        "four pulled tufts gave no fibre at all"
    );
    no_corrections(&s);
}

#[test]
fn a_flower_dug_up_with_sprint_takes_three_times_as_long_comes_up_rooted_and_wilts_in_the_pack() {
    let mut s = Scenario::new();
    s.server().console_command("/time noon");
    let (x0, z) = FIELD;
    let g = GROUND;
    let picked = (x0 + 2, g + 1, z);
    let dug = (x0 + 2, g + 1, z + 1);
    for cell in [picked, dug] {
        s.server().place_block(cell.0, cell.1 - 1, cell.2, t::BLOCK_GRASS);
        s.server().place_block(cell.0, cell.1, cell.2, t::BLOCK_FLOWER);
    }
    s.stand_at(feet_on(x0 + 1, z));
    assert!(s.until(5.0, |s| s.block(dug) == Some(t::BLOCK_FLOWER)), "the flowers never arrived");

    // Picked the ordinary way: the flower, cut.
    s.look_at(plant_point(picked, t::BLOCK_FLOWER));
    assert_eq!(s.aimed().map(|(c, _)| c), Some(picked), "the crosshair is not on the flower it is drawn on");
    let plain = swing_until_it_changes(&mut s, picked, 5.0).expect("the flower was never picked");

    // Dug up, sprint held: three times the swing, and it comes up whole.
    s.look_at(plant_point(dug, t::BLOCK_FLOWER));
    assert_eq!(s.aimed().map(|(c, _)| c), Some(dug), "the crosshair is not on the flower it is drawn on");
    s.hold(Action::Sprint);
    let careful = swing_until_it_changes(&mut s, dug, 10.0).expect("the flower was never dug up");
    s.release(Action::Sprint);
    let ratio = careful as f32 / plain as f32;
    assert!((2.5..3.6).contains(&ratio), "a careful dig took {careful} frames against {plain}: {ratio} times");
    assert!(s.until(3.0, |s| rooted_in_pack(s).is_some()), "the dug-up flower never reached the pack");
    let rooted = rooted_in_pack(&s).unwrap();
    assert_eq!(t::block_kind(rooted), t::BLOCK_FLOWER);
    assert!(
        primitive_shared::garden::is_mown(s.block((dug.0, dug.1 - 1, dug.2)).unwrap()),
        "the clod came out of the turf and left it unmarked"
    );

    // Planted, it is the flower again, its clock stopped.
    let bed = (x0 + 2, g, z + 2);
    s.server().place_block(bed.0, bed.1, bed.2, t::BLOCK_GRASS);
    s.server().place_block(bed.0, bed.1 + 1, bed.2, t::BLOCK_AIR);
    s.frames(10);
    select_exactly(&mut s, rooted);
    s.look_at_face(bed, (0, 1, 0));
    s.use_aimed();
    let above = (bed.0, bed.1 + 1, bed.2);
    assert!(s.until(3.0, |s| s.block(above) == Some(t::BLOCK_FLOWER)), "the rooted flower did not go in: {:?}, aimed {:?}, heard {:?}", s.block(above), s.aimed(), s.heard.iter().filter(|m| matches!(m, ServerMessage::Notice { .. })).collect::<Vec<_>>());

    // A cut flower has no root, and says so.
    if s.until(3.0, |s| s.inventory.count(t::BLOCK_FLOWER) > 0) {
        select_exactly(&mut s, t::BLOCK_FLOWER);
        let other = (x0 + 3, g, z + 2);
        s.server().place_block(other.0, other.1, other.2, t::BLOCK_GRASS);
        s.server().place_block(other.0, other.1 + 1, other.2, t::BLOCK_AIR);
        s.frames(10);
        s.look_at_face(other, (0, 1, 0));
        s.use_aimed();
        assert!(
            s.until(3.0, |s| s.heard_any(|m| matches!(m, ServerMessage::Notice { what: Notice::NoRootToPlant }))),
            "a cut flower was not refused with its reason"
        );
        assert_eq!(s.block((other.0, other.1 + 1, other.2)), Some(t::BLOCK_AIR), "a cut flower took root");
    }

    // Out of the ground, it wilts: a day and more in a warm pack is dead stalks.
    s.give(rooted, 1);
    s.server().work_pack(u64::from(primitive_shared::food::ROT_STEPS_PER_DAY) * 3, 20.0);
    assert!(
        s.until(3.0, |s| rooted_in_pack(s).is_none() && s.inventory.count(t::BLOCK_WITHERED_CROP) > 0),
        "a flower three days out of the ground was still alive"
    );
    no_corrections(&s);
}

#[test]
fn a_pot_is_planted_fed_overfed_dug_up_whole_and_put_down_again_with_its_plant_and_its_earth() {
    use primitive_shared::garden::{fertility, potted_contents, rooted};
    let mut s = Scenario::new();
    s.server().console_command("/time noon");
    let (x0, z) = FIELD;
    let g = GROUND;
    let pot = (x0 + 2, g + 1, z);
    s.server().place_block(pot.0, pot.1 - 1, pot.2, t::BLOCK_GRASS);
    s.server().place_block(pot.0, pot.1, pot.2, t::BLOCK_PLANTER);
    s.server().place_block(pot.0, pot.1 + 1, pot.2, t::BLOCK_AIR);
    s.stand_at(feet_on(x0, z));
    assert!(s.until(5.0, |s| s.block(pot) == Some(t::BLOCK_PLANTER)), "the pot never arrived");

    // Planted with a bush dug up whole.
    let bush = rooted(t::BLOCK_BERRY_BUSH).unwrap();
    s.give(bush, 1);
    s.select(bush);
    s.look_at_face(pot, (0, 1, 0));
    s.use_aimed();
    let over = (pot.0, pot.1 + 1, pot.2);
    assert!(s.until(3.0, |s| s.block(over) == Some(t::BLOCK_BERRY_BUSH)), "the bush did not go into the pot");

    // Fed with ash, once and then too often.
    s.give(t::BLOCK_ASH, 3);
    s.select(t::BLOCK_ASH);
    s.look_at_face(pot, (-1, 0, 0));
    s.use_aimed();
    assert!(s.until(3.0, |s| s.block(pot).map(fertility) == Some(1)), "ash did not feed the pot");
    assert!(s.heard_any(|m| matches!(m, ServerMessage::Notice { what: Notice::PotFed })), "feeding the pot said nothing");
    for level in 2..=3 {
        s.use_aimed();
        assert!(s.until(3.0, |s| s.block(pot).map(fertility) == Some(level)), "the pot did not take dose {level}");
    }
    assert!(s.heard_any(|m| matches!(m, ServerMessage::Notice { what: Notice::PotOverfed })), "an overfed pot was not called one");
    s.shot("garden/a_bush_in_a_pot");

    // Dug up whole, sprint held: the pot and its bush, and its earth as fed.
    s.hold(Action::Sprint);
    s.look_at_face(pot, (-1, 0, 0));
    assert!(swing_until_it_changes(&mut s, pot, 20.0).is_some(), "the pot was never lifted");
    s.release(Action::Sprint);
    assert_eq!(s.block(over), Some(t::BLOCK_AIR), "the bush was left behind when the pot came up");
    let carried = |s: &Scenario| {
        s.inventory
            .slots()
            .iter()
            .flatten()
            .find(|stack| t::block_kind(stack.block) == t::BLOCK_POTTED_PLANT)
            .and_then(potted_contents)
    };
    assert!(s.until(3.0, |s| carried(s).is_some()), "the pot never reached the pack");
    assert_eq!(carried(&s), Some((t::BLOCK_BERRY_BUSH, 3)), "the pot came up without its bush or its earth");

    // Put down somewhere else: the pot, as fed, and the bush over it.
    let floor = (x0 + 2, g, z + 2);
    s.server().place_block(floor.0, floor.1, floor.2, t::BLOCK_GRASS);
    s.server().place_block(floor.0, floor.1 + 1, floor.2, t::BLOCK_AIR);
    s.server().place_block(floor.0, floor.1 + 2, floor.2, t::BLOCK_AIR);
    s.frames(10);
    s.select(t::BLOCK_POTTED_PLANT);
    s.look_at_face(floor, (0, 1, 0));
    s.use_aimed();
    let down = (floor.0, floor.1 + 1, floor.2);
    assert!(
        s.until(3.0, |s| s.block(down).map(fertility) == Some(3)
            && s.block(down).map(t::block_kind) == Some(t::BLOCK_PLANTER)
            && s.block((down.0, down.1 + 1, down.2)) == Some(t::BLOCK_BERRY_BUSH)),
        "the pot was not put down with its bush and its earth: {:?} {:?}",
        s.block(down),
        s.block((down.0, down.1 + 1, down.2))
    );
    no_corrections(&s);
}

#[test]
fn on_glass_the_dig_up_button_is_there_only_at_a_plant_is_pressed_where_it_is_drawn_and_lifts_it_whole() {
    use crate::platform::touch::{Hit, Touch};
    use crate::platform::{Size, TouchPhase};
    let mut s = Scenario::new();
    s.server().console_command("/time noon");
    let (x0, z) = FIELD;
    let g = GROUND;
    let fern = (x0 + 2, g + 1, z);
    s.server().place_block(fern.0, fern.1 - 1, fern.2, t::BLOCK_GRASS);
    s.server().place_block(fern.0, fern.1, fern.2, t::BLOCK_FERN);
    s.stand_at(feet_on(x0 + 1, z));
    assert!(s.until(5.0, |s| s.block(fern) == Some(t::BLOCK_FERN)), "the fern never arrived");

    let phone = Size { width: 2712, height: 1220 };
    let mut touch = Touch::default();
    let arrangement = crate::settings::TouchLayout::default();
    let slot = (0..crate::settings::TouchLayout::BUTTONS)
        .find(|&i| arrangement.buttons[i].emits == crate::settings::Emits::Act)
        .expect("the arrangement has no act button");
    // The glass, as the frame keeps it: laid out, and told what is aimed at.
    let glass = |s: &Scenario, touch: &mut Touch| {
        touch.resize(phone, arrangement, 1.0);
        let here = crate::aimed_block_to_mine(&s.chunks, &s.camera).is_some_and(|((x, y, z), block)| {
            primitive_shared::garden::uproots(block, s.chunks.block_at(x, y + 1, z).unwrap_or(t::BLOCK_AIR))
        });
        touch.set_uproot_here(here);
    };

    // Looking at the bare field: no button.
    s.look_at_face((x0 + 4, g, z + 3), (0, 1, 0));
    glass(&s, &mut touch);
    assert!(!touch.layout().buttons[slot].shown, "the dig-up button stood on the glass with nothing to dig up");

    // At the fern: the button, pressed where it is drawn.
    s.look_at(plant_point(fern, t::BLOCK_FERN));
    glass(&s, &mut touch);
    let button = touch.layout().buttons[slot];
    assert!(button.shown, "the dig-up button did not come at a plant");
    assert_eq!(
        crate::settings::Emits::Act.label_as(touch.layout().act(), crate::ui::lang::Language::English),
        "DIG UP",
        "the act button at a plant with no bow is not DIG UP"
    );
    assert!(button.half.0 * 2.0 >= 1220.0 * crate::ui::widgets::FINGER_SIDE, "the dig-up button is narrower than a finger");
    let hit = touch.handle(7, TouchPhase::Started, button.centre.0, button.centre.1, std::time::Instant::now());
    assert_eq!(hit, Hit::Pressed(slot), "a thumb on the drawn button pressed something else");

    // Held, it digs the fern up whole: the frame's own polling, a frame at a
    // time -- and the thumb stays down for two seconds more after the fern
    // is out, which is what a player's thumb does, with the crosshair now
    // on the turf.
    let mut lifted = false;
    let mut after = 0;
    for _ in 0..(10.0 / FRAME) as usize {
        glass(&s, &mut touch);
        s.input.uprooting = touch.is_uprooting();
        s.input.breaking = s.input.uprooting;
        s.frame();
        if s.block(fern) != Some(t::BLOCK_FERN) {
            lifted = true;
        }
        if lifted {
            after += 1;
            if after as f32 * FRAME > 2.0 {
                break;
            }
        }
    }
    touch.handle(7, TouchPhase::Ended, button.centre.0, button.centre.1, std::time::Instant::now());
    s.input.uprooting = false;
    s.input.breaking = false;
    assert!(lifted, "a thumb held on the dig-up button never lifted the fern");
    assert!(s.until(3.0, |s| rooted_in_pack(s).is_some_and(|b| t::block_kind(b) == t::BLOCK_FERN)), "the fern did not come up with its root");
    // ...and with the fern gone, the button is gone, and the held thumb dug
    // nothing after it: the turf under it is only mown by the clod.
    glass(&s, &mut touch);
    assert!(!touch.layout().buttons[slot].shown, "the dig-up button stayed after the plant was gone");
    assert_eq!(s.block((fern.0, fern.1 - 1, fern.2)).map(t::block_kind), Some(t::BLOCK_GRASS), "the held button went on into the turf");
    no_corrections(&s);
}

/// **The third round of plants, for two players**: high grass breaks as one
/// plant and pays one strand, a bine of hop comes down when its leaf does, a
/// cloudberry is picked and stays a plant, and a knife cuts camelthorn
/// without the thorns -- each seen the same by the one who did not do it.
#[test]
fn two_players_see_the_high_grass_the_hop_and_the_cloudberry_come_and_go_the_same() {
    let mut host = Scenario::new();
    let mut friend = host.join("friend");
    host.server().console_command("/time noon");
    let (x0, z) = FIELD;
    let g = GROUND;
    let grass = (x0 + 2, g + 1, z);
    let berry = (x0 + 2, g + 1, z + 2);
    let thorn = (x0 + 4, g + 1, z + 2);
    let leaf = (x0 + 4, g + 5, z - 2);
    for (x, _, zz) in [grass, berry, thorn] {
        host.server().place_block(x, g, zz, t::BLOCK_GRASS);
    }
    host.server().place_block(thorn.0, g, thorn.2, t::BLOCK_SAND);
    host.server().place_block(grass.0, grass.1, grass.2, t::BLOCK_HIGH_GRASS);
    host.server().place_block(grass.0, grass.1 + 1, grass.2, t::BLOCK_HIGH_GRASS | t::PLANT_TOP);
    host.server().place_block(berry.0, berry.1, berry.2, t::BLOCK_CLOUDBERRY);
    host.server().place_block(thorn.0, thorn.1, thorn.2, t::BLOCK_CAMELTHORN);
    host.server().place_block(leaf.0, leaf.1, leaf.2, t::BLOCK_LEAVES);
    for y in leaf.1 - 3..leaf.1 {
        host.server().place_block(leaf.0, y, leaf.2, t::BLOCK_HOP);
    }
    // Beside each plant in turn, inside the reach a drop is picked up from.
    host.stand_at(feet_on(x0 + 1, z));
    friend.stand_at(feet_on(x0 + 6, z + 1));
    let hop_low = (leaf.0, leaf.1 - 3, leaf.2);
    assert!(
        host.until_both(&mut friend, 8.0, |h, f| {
            [h, f].iter().all(|p| p.block(berry) == Some(t::BLOCK_CLOUDBERRY) && p.block(hop_low) == Some(t::BLOCK_HOP))
        }),
        "the plants never reached both players"
    );

    // The host pulls the high grass up by its lower half: both halves go,
    // for both, and one strand comes of it -- the meadow grown to the chest,
    // the first cord's fibre (`blocks`, `BLOCK_HIGH_GRASS`'s row).
    let fibre_before = host.inventory.count(t::BLOCK_FIBER);
    host.look_at(plant_point(grass, t::BLOCK_HIGH_GRASS));
    host.input.breaking = true;
    let gone = host.until_both(&mut friend, 6.0, |h, _| h.block(grass) == Some(t::BLOCK_AIR));
    host.input.breaking = false;
    assert!(gone, "the host never pulled the high grass up");
    let top = (grass.0, grass.1 + 1, grass.2);
    assert!(
        host.until_both(&mut friend, 3.0, |h, f| [h, f].iter().all(|p| p.block(grass) == Some(t::BLOCK_AIR) && p.block(top) == Some(t::BLOCK_AIR))),
        "half a high grass was left standing: host {:?}, friend {:?}",
        host.block(top),
        friend.block(top)
    );
    let _ = host.until_both(&mut friend, 1.0, |_, _| false); // a second for the strand to come down
    host.pick_up_round(4.0);
    assert_eq!(
        host.inventory.count(t::BLOCK_FIBER),
        fibre_before + 1,
        "high grass did not pay its one strand"
    );

    // The host picks the cloudberry: the plant stays, bare, for both.
    host.stand_at(feet_on(x0 + 1, z + 2));
    host.look_at(plant_point(berry, t::BLOCK_CLOUDBERRY));
    host.input.breaking = true;
    let picked = host.until_both(&mut friend, 6.0, |h, _| h.block(berry) == Some(t::BLOCK_CLOUDBERRY_BARE));
    host.input.breaking = false;
    assert!(picked, "the host never picked the cloudberry: {:?}", host.block(berry));
    assert!(
        host.until_both(&mut friend, 3.0, |_, f| f.block(berry) == Some(t::BLOCK_CLOUDBERRY_BARE)),
        "the friend never saw the cloudberry picked"
    );
    assert!(host.until_both(&mut friend, 4.0, |h, _| h.inventory.count(t::BLOCK_CLOUDBERRIES) > 0), "no cloudberries in the pack");

    // The friend breaks the leaf the hop hangs from: the whole bine comes
    // down, and the host sees it go.
    friend.stand_at(feet_on(leaf.0, leaf.2 + 2));
    friend.look_at_face(leaf, (0, 0, 1));
    friend.input.breaking = true;
    let leaf_gone = friend.until_both(&mut host, 8.0, |f, _| f.block(leaf) == Some(t::BLOCK_AIR));
    friend.input.breaking = false;
    assert!(leaf_gone, "the friend never broke the leaf");
    assert!(
        host.until_both(&mut friend, 3.0, |h, f| (leaf.1 - 3..leaf.1)
            .all(|y| h.block((leaf.0, y, leaf.2)) == Some(t::BLOCK_AIR) && f.block((leaf.0, y, leaf.2)) == Some(t::BLOCK_AIR))),
        "the bine was left hanging from nothing: host {:?}",
        (leaf.1 - 3..leaf.1).map(|y| host.block((leaf.0, y, leaf.2))).collect::<Vec<_>>()
    );
}

/// **Cutting the lowest cell of a bine takes that cell and nothing else**
/// ("если сломать нижний кусок лианы, падает вся лиана"). A bine is held by
/// the bough it hangs off (`types::support_at`), so what hangs over the cut
/// is still held: three cells of hop left hanging from the leaf, for as long
/// as the scenario watches, and the cut cell's two strands in the pack. The
/// run up from a broken cell used to ask the bine above it whether it could
/// grow on the air the cut left, and the whole bine came down.
#[test]
fn cutting_the_lowest_cell_of_a_bine_leaves_the_rest_hanging() {
    let mut s = Scenario::new();
    s.server().console_command("/time noon");
    let (x0, z) = FIELD;
    let g = GROUND;
    let leaf = (x0 + 3, g + 5, z);
    s.server().place_block(leaf.0, leaf.1, leaf.2, t::BLOCK_LEAVES);
    for y in g + 1..leaf.1 {
        s.server().place_block(leaf.0, y, leaf.2, t::BLOCK_HOP);
    }
    let lowest = (leaf.0, g + 1, leaf.2);
    // A block off, within a hand's reach of what falls.
    s.stand_at(feet_on(x0 + 2, z));
    assert!(s.until(8.0, |s| s.block(lowest) == Some(t::BLOCK_HOP)), "the bine never reached the player");
    // At the middle of the box the crosshair stops at, a third of the way up.
    let (lo, hi) = primitive_shared::geometry::block_box_for_aim(t::BLOCK_HOP, lowest.0, lowest.1, lowest.2, false).unwrap();
    s.look_at(DVec3::new(
        f64::from(lo[0] + hi[0]) * 0.5,
        f64::from(lo[1]) + f64::from(hi[1] - lo[1]) * 0.35,
        f64::from(lo[2] + hi[2]) * 0.5,
    ));
    let fibre_before = s.inventory.count(t::BLOCK_FIBER);
    s.input.breaking = true;
    let cut = s.until(6.0, |s| s.block(lowest) == Some(t::BLOCK_AIR));
    s.input.breaking = false;
    assert!(cut, "the player never cut the lowest cell of the bine: {:?}", s.block(lowest));
    // Two seconds for a collapse to arrive, if one were coming.
    let fell = s.until(2.0, |s| (g + 2..leaf.1).any(|y| s.block((leaf.0, y, leaf.2)) != Some(t::BLOCK_HOP)));
    assert!(
        !fell,
        "cutting the lowest cell took the bine above it: {:?}",
        (g + 2..leaf.1).map(|y| s.block((leaf.0, y, leaf.2))).collect::<Vec<_>>()
    );
    assert_eq!(s.block(leaf), Some(t::BLOCK_LEAVES), "the leaf the bine hangs from went too");
    // What fell is bent down for.
    s.pick_up_round(3.0);
    assert!(
        s.until(4.0, |s| s.inventory.count(t::BLOCK_FIBER) == fibre_before + 2),
        "one cell of bine is two strands, and the pack has {} more",
        s.inventory.count(t::BLOCK_FIBER) - fibre_before
    );
    no_corrections(&s);
}

/// **A prickly pear, for two players** (`opuntia`): the host picks the fruit
/// off a clump in fruit with a bare hand -- three fruit in the pack, a prick
/// for it, and the clump left standing bare, which the friend sees; the friend
/// cuts it with a knife -- its pads and no prick; and a pad set on the sand is
/// a cutting for both. Written before the clump could be picked at all: the
/// column was broken or nothing.
/// **A prickly pear tree felled at its foot, for two players** (`opuntia`,
/// "the tree"): the host breaks the trunk's lowest piece by hand -- cactus
/// wood is ribs, no axe wanted -- and the whole tree comes down for both:
/// trunk, limbs and every clump of pads in its crown, none left in the air,
/// and cactus wood lying on the sand where it fell.
#[test]
fn two_players_see_a_prickly_pear_tree_felled_whole() {
    use primitive_shared::opuntia::tree_cells;
    let mut host = Scenario::new();
    let mut friend = host.join("friend");
    host.server().console_command("/time noon");
    let (x0, z) = FIELD;
    let g = GROUND;
    let root = (x0 + 6, g + 1, z);
    for dz in -3..=3 {
        for dx in -6..=3 {
            host.server().place_block(root.0 + dx, g, root.2 + dz, t::BLOCK_SAND);
            for dy in 1..10 {
                host.server().place_block(root.0 + dx, g + dy, root.2 + dz, t::BLOCK_AIR);
            }
        }
    }
    let cells: Vec<((i32, i32, i32), t::BlockId)> = tree_cells(3, 0x40, |_, _| 0)
        .unwrap()
        .into_iter()
        .map(|((dx, dy, dz), id)| ((root.0 + dx, g + dy, root.2 + dz), id))
        .collect();
    // Wood over pads, as the world writes a tree.
    for &(at, id) in cells.iter().filter(|(_, id)| !t::is_branch(*id)) {
        host.server().place_block(at.0, at.1, at.2, id);
    }
    for &(at, id) in cells.iter().filter(|(_, id)| t::is_branch(*id)) {
        host.server().place_block(at.0, at.1, at.2, id);
    }
    let crown: Vec<(i32, i32, i32)> = cells.iter().filter(|(_, id)| t::block_kind(*id) == t::BLOCK_CACTUS).map(|&(at, _)| at).collect();
    // Off the diagonal: the grown tree's four limbs and their forks lie
    // along the axes, and a step west of the trunk is under a limb.
    host.stand_at(feet_on(root.0 - 2, root.2 - 2));
    friend.stand_at(feet_on(root.0 - 4, root.2 + 4));
    assert!(
        host.until_both(&mut friend, 8.0, |h, f| crown.iter().all(|&c| h.block(c).map(t::block_kind) == Some(t::BLOCK_CACTUS) && f.block(c).map(t::block_kind) == Some(t::BLOCK_CACTUS))),
        "the tree never reached both players"
    );
    host.shot("opuntia_tree_before_felling");
    host.look_at(DVec3::new(f64::from(root.0) + 0.5, f64::from(root.1) + 0.5, f64::from(root.2) + 0.5));
    assert_eq!(host.aimed().map(|(cell, _)| cell), Some(root), "the host is not aiming at the trunk's foot");
    host.input.breaking = true;
    let felled = host.until_both(&mut friend, 20.0, |h, f| [h, f].iter().all(|p| crown.iter().all(|&c| p.block(c).map(t::block_kind) != Some(t::BLOCK_CACTUS))));
    host.input.breaking = false;
    assert!(
        felled,
        "the crown was left in the air: host {:?}",
        crown.iter().map(|&c| host.block(c)).collect::<Vec<_>>()
    );
    // Cactus wood on the sand, for both.
    let lying = |p: &Scenario| {
        (-6..=6).any(|dx: i32| (-6..=6).any(|dz: i32| p.block((root.0 + dx, g + 1, root.2 + dz)).map(t::block_kind) == Some(t::BLOCK_CACTUS_LOG)))
    };
    assert!(host.until_both(&mut friend, 3.0, |h, f| lying(h) && lying(f)), "no cactus wood lies where the tree fell");
    host.shot("opuntia_tree_after_felling");
    no_corrections(&host);
    no_corrections(&friend);
}

#[test]
fn two_players_see_a_prickly_pear_picked_cut_and_planted_the_same() {
    use primitive_shared::opuntia::{at_stage, Stage, CUTTING, FRUIT_ON_A_CLUMP};
    let mut host = Scenario::new();
    let mut friend = host.join("friend");
    host.server().console_command("/time noon");
    let (x0, z) = FIELD;
    let g = GROUND;
    let clump = (x0 + 3, g + 1, z);
    let bed = (x0 + 3, g + 1, z + 2);
    for (x, _, zz) in [clump, bed] {
        host.server().place_block(x, g, zz, t::BLOCK_SAND);
        host.server().place_block(x, g + 1, zz, t::BLOCK_AIR);
    }
    host.server().place_block(clump.0, clump.1, clump.2, at_stage(Stage::Fruiting));
    host.stand_at(feet_on(x0 + 1, z));
    friend.stand_at(feet_on(x0 + 5, z + 1));
    assert!(
        host.until_both(&mut friend, 8.0, |h, f| [h, f].iter().all(|p| p.block(clump) == Some(at_stage(Stage::Fruiting)))),
        "the clump in fruit never reached both players"
    );
    // The middle of the first pad, which stands on the middle of the cell's
    // floor whichever way the cell turns the clump.
    let heart = DVec3::new(f64::from(clump.0) + 0.5, f64::from(clump.1) + 0.3, f64::from(clump.2) + 0.5);
    host.shot("opuntia_scenario_before");

    // The host picks with a bare hand: the fruit, a prick, and the clump bare.
    let health = host.health;
    host.look_at(heart);
    assert_eq!(host.aimed().map(|(cell, _)| cell), Some(clump), "the host is not aiming at the clump");
    host.use_aimed();
    assert!(
        host.until_both(&mut friend, 4.0, |h, f| [h, f].iter().all(|p| p.block(clump) == Some(at_stage(Stage::Grown)))),
        "the clump was not left standing bare for both: host {:?}, friend {:?}",
        host.block(clump),
        friend.block(clump)
    );
    assert!(
        host.until(3.0, |h| h.inventory.count(t::BLOCK_PRICKLY_PEAR) == u32::from(FRUIT_ON_A_CLUMP)),
        "picked {} fruit, not {FRUIT_ON_A_CLUMP}",
        host.inventory.count(t::BLOCK_PRICKLY_PEAR)
    );
    assert!(host.until(3.0, |h| h.health < health), "a bare hand picked a prickly pear and was not pricked");
    host.shot("opuntia_scenario_picked");

    // The friend cuts it with a knife: its pads, and no prick.
    friend.give(t::BLOCK_FLINT_KNIFE, 1);
    friend.select(t::BLOCK_FLINT_KNIFE);
    // A step off, inside the reach a drop is picked up from.
    friend.stand_at(feet_on(clump.0 + 1, clump.2));
    let friends_health = friend.health;
    friend.look_at(heart);
    friend.input.breaking = true;
    let cut = friend.until_both(&mut host, 8.0, |f, h| f.block(clump) == Some(t::BLOCK_AIR) && h.block(clump) == Some(t::BLOCK_AIR));
    friend.input.breaking = false;
    assert!(cut, "the friend never cut the clump: {:?}", friend.block(clump));
    friend.until_both(&mut host, 0.6, |_, _| false);
    friend.pick_up_round(3.0);
    assert!(friend.until(4.0, |f| f.inventory.count(t::BLOCK_CACTUS) == 3), "a grown clump cut gave {} pads, not three", friend.inventory.count(t::BLOCK_CACTUS));
    assert!(friend.health >= friends_health, "a knife was pricked: {friends_health} -> {}", friend.health);

    // ...and plants one: a cutting in the sand, for both.
    friend.select(t::BLOCK_CACTUS);
    friend.stand_at(feet_on(bed.0 + 2, bed.2));
    friend.look_at_face((bed.0, bed.1 - 1, bed.2), (0, 1, 0));
    friend.use_aimed();
    assert!(
        friend.until_both(&mut host, 4.0, |f, h| f.block(bed) == Some(CUTTING) && h.block(bed) == Some(CUTTING)),
        "the pad did not go in as a cutting: friend {:?}, host {:?}",
        friend.block(bed),
        host.block(bed)
    );
    assert_eq!(friend.inventory.count(t::BLOCK_CACTUS), 2, "planting a pad did not spend one");

    // **A stand cut at its foot drops everything it held**: the clump in
    // fruit on top comes down with the one it stood on, as its pads and its
    // fruit -- not a harvest deleted by cutting low.
    let foot = (x0 + 3, g + 1, z - 2);
    let top = (foot.0, foot.1 + 1, foot.2);
    host.server().place_block(foot.0, g, foot.2, t::BLOCK_SAND);
    host.server().place_block(foot.0, foot.1, foot.2, at_stage(Stage::Grown));
    host.server().place_block(top.0, top.1, top.2, at_stage(Stage::Fruiting));
    assert!(
        friend.until_both(&mut host, 4.0, |f, h| [f, h].iter().all(|p| p.block(top) == Some(at_stage(Stage::Fruiting)))),
        "the stand never reached both players"
    );
    friend.stand_at(feet_on(foot.0 + 1, foot.2));
    let (pads, fruit) = (friend.inventory.count(t::BLOCK_CACTUS), friend.inventory.count(t::BLOCK_PRICKLY_PEAR));
    friend.look_at(DVec3::new(f64::from(foot.0) + 0.5, f64::from(foot.1) + 0.3, f64::from(foot.2) + 0.5));
    friend.input.breaking = true;
    let felled = friend.until_both(&mut host, 8.0, |f, h| {
        [f, h].iter().all(|p| p.block(foot) == Some(t::BLOCK_AIR) && p.block(top) == Some(t::BLOCK_AIR))
    });
    friend.input.breaking = false;
    assert!(felled, "the stand was not taken whole: foot {:?}, top {:?}", host.block(foot), host.block(top));
    friend.until_both(&mut host, 1.0, |_, _| false);
    friend.pick_up_round(3.5);
    assert!(
        friend.until(6.0, |f| f.inventory.count(t::BLOCK_CACTUS) == pads + 6
            && f.inventory.count(t::BLOCK_PRICKLY_PEAR) == fruit + u32::from(FRUIT_ON_A_CLUMP)),
        "cutting the foot of a stand gave {} pads and {} fruit, not six and {FRUIT_ON_A_CLUMP}",
        friend.inventory.count(t::BLOCK_CACTUS) - pads,
        friend.inventory.count(t::BLOCK_PRICKLY_PEAR) - fruit
    );
    no_corrections(&host);
    no_corrections(&friend);
}

#[test]
fn two_players_see_the_same_mown_turf_the_same_dug_up_plant_and_the_same_pot_growing() {
    use primitive_shared::garden::potted_contents;
    let mut host = Scenario::new();
    let mut friend = host.join("friend");
    host.server().console_command("/time noon");
    let (x0, z) = FIELD;
    let g = GROUND;
    let turf = (x0 + 2, g, z);
    let flower = (x0 + 2, g + 1, z + 1);
    let pot = (x0 + 3, g + 1, z - 1);
    host.server().place_block(turf.0, turf.1, turf.2, t::BLOCK_GRASS);
    host.server().place_block(turf.0, turf.1 + 1, turf.2, t::BLOCK_AIR);
    host.server().place_block(flower.0, flower.1 - 1, flower.2, t::BLOCK_GRASS);
    host.server().place_block(flower.0, flower.1, flower.2, t::BLOCK_FLOWER);
    host.server().place_block(pot.0, pot.1 - 1, pot.2, t::BLOCK_GRASS);
    host.server().place_block(pot.0, pot.1, pot.2, t::BLOCK_PLANTER);
    host.server().place_block(pot.0, pot.1 + 1, pot.2, t::BLOCK_BARE_BUSH);
    host.stand_at(feet_on(x0 + 1, z));
    friend.stand_at(feet_on(x0 + 5, z + 2));
    assert!(
        host.until_both(&mut friend, 8.0, |h, f| h.block(flower) == Some(t::BLOCK_FLOWER) && f.block(flower) == Some(t::BLOCK_FLOWER)),
        "the garden never reached both players"
    );

    // The host mows: the friend sees stubble.
    host.look_at_face(turf, (0, 1, 0));
    host.input.breaking = true;
    let mown = host.until_both(&mut friend, 5.0, |h, _| h.block(turf).is_some_and(primitive_shared::garden::is_mown));
    host.input.breaking = false;
    assert!(mown, "the host never mowed the turf");
    assert!(
        host.until_both(&mut friend, 3.0, |_, f| f.block(turf).is_some_and(primitive_shared::garden::is_mown)),
        "the friend never saw the mown turf: {:?}",
        friend.block(turf)
    );

    // The host digs the flower up whole: the friend sees it gone.
    host.look_at(plant_point(flower, t::BLOCK_FLOWER));
    host.hold(Action::Sprint);
    host.input.breaking = true;
    let up = host.until_both(&mut friend, 8.0, |h, _| h.block(flower) == Some(t::BLOCK_AIR));
    host.input.breaking = false;
    host.release(Action::Sprint);
    assert!(up, "the host never dug the flower up");
    assert!(host.until_both(&mut friend, 3.0, |_, f| f.block(flower) == Some(t::BLOCK_AIR)), "the friend still sees the flower");
    assert!(host.until_both(&mut friend, 3.0, |h, _| rooted_in_pack(h).is_some()), "the flower did not reach the host's pack");

    // The host lifts the pot with its picked bush and puts it down by the
    // friend: the friend sees the pot and the bush, and both see it fill.
    host.look_at_face(pot, (-1, 0, 0));
    host.hold(Action::Sprint);
    host.input.breaking = true;
    let lifted = host.until_both(&mut friend, 15.0, |h, _| h.block(pot) == Some(t::BLOCK_AIR));
    host.input.breaking = false;
    host.release(Action::Sprint);
    assert!(lifted, "the host never lifted the pot");
    let carried = |h: &Scenario| {
        h.inventory.slots().iter().flatten().find(|stack| t::block_kind(stack.block) == t::BLOCK_POTTED_PLANT).and_then(potted_contents)
    };
    assert!(host.until_both(&mut friend, 3.0, |h, _| carried(h).is_some()), "the pot never reached the host's pack");
    // Within a hand's reach of where the host stands (`combat::BLOCK_REACH`,
    // three and a half from the eye): the top of a cell two over and three
    // along was four away, and the pot was never put down.
    let floor = (x0 + 3, g, z + 2);
    host.server().place_block(floor.0, floor.1, floor.2, t::BLOCK_GRASS);
    host.server().place_block(floor.0, floor.1 + 1, floor.2, t::BLOCK_AIR);
    host.server().place_block(floor.0, floor.1 + 2, floor.2, t::BLOCK_AIR);
    host.until_both(&mut friend, 0.3, |_, _| false);
    host.select(t::BLOCK_POTTED_PLANT);
    host.look_at_face(floor, (0, 1, 0));
    host.use_aimed();
    let (down, bush) = ((floor.0, floor.1 + 1, floor.2), (floor.0, floor.1 + 2, floor.2));
    assert!(
        host.until_both(&mut friend, 3.0, |h, f| {
            [h, f].iter().all(|p| p.block(down).map(t::block_kind) == Some(t::BLOCK_PLANTER) && p.block(bush) == Some(t::BLOCK_BARE_BUSH))
        }),
        "the pot put down by one was not the pot the other saw: host {:?} {:?}, friend {:?} {:?}",
        host.block(down),
        host.block(bush),
        friend.block(down),
        friend.block(bush)
    );
    host.server().advance_growth(3600.0 * 2.0);
    assert!(
        host.until_both(&mut friend, 3.0, |h, f| h.block(bush) == Some(t::BLOCK_BERRY_BUSH) && f.block(bush) == Some(t::BLOCK_BERRY_BUSH)),
        "the potted bush did not fill for both: host {:?}, friend {:?}",
        host.block(bush),
        friend.block(bush)
    );
    no_corrections(&host);
    no_corrections(&friend);
}

// ------------------------------------------------- two friends and the wild

/// Both clients' last word on an animal: where each was told it is, and in
/// what pose.
type Sighting = (DVec3, primitive_shared::protocol::Attitude);

fn both_see(a: &Scenario, b: &Scenario, id: primitive_shared::protocol::EntityId) -> Option<(Sighting, Sighting)> {
    let (pa, aa, _) = seen_animal(a, id)?;
    let (pb, ab, _) = seen_animal(b, id)?;
    Some(((pa, aa), (pb, ab)))
}

/// **Two friends see one ostrich on its nest in the same place and the same
/// pose, and the bird goes for the one who walked up on it.**
///
/// The game is a server with two people on it as often as one, and an animal
/// is the one thing in the world that decides something on its own -- so the
/// question this asks is whether the deciding is the server's alone: both
/// clients are told the same bird sitting on the same scrape, and when one of
/// them walks in, the kick lands on that one and the other, twenty blocks
/// off, is never touched.
#[test]
fn two_friends_see_one_ostrich_on_its_nest_alike_and_it_kicks_the_one_who_came_near() {
    use primitive_shared::animals::Species;
    use primitive_shared::protocol::Attitude;
    let mut host = Scenario::new();
    let mut friend = host.join("friend");
    host.server().set_time_of_day(0.45);
    let (x0, z) = FIELD;
    host.stand_at(feet_on(x0, z));
    friend.stand_at(feet_on(x0, z + 3));
    let nest = (x0 + 24, GROUND + 1, z + 1);
    host.build(&[(nest, t::ostrich_nest(t::OSTRICH_CLUTCH))]);
    let hen = host
        .server()
        .spawn_animal(Species::Ostrich, (nest.0 as f32 + 0.5, (GROUND + 1) as f32, nest.2 as f32 + 0.5))
        .expect("no ostrich would come");
    host.server().give_nest(hen, nest, true);
    let alike = host.until_both(&mut friend, 10.0, |a, b| {
        both_see(a, b, hen).is_some_and(|((pa, aa), (pb, ab))| aa == Attitude::Resting && ab == Attitude::Resting && (pa - pb).length() < 0.05)
    });
    assert!(alike, "the two friends were not shown one hen sitting on one nest");
    if let Some((at, _, _)) = seen_animal(&host, hen) {
        photograph(&mut host, at + DVec3::new(-5.0, 1.8, 3.0), at, "animals/two_friends_and_the_hen");
    }

    let host_name = host.name.clone();
    let host_health = host.server().health_named(&host_name).expect("the host");
    let friend_health = host.server().health_named("friend").expect("the friend");
    // **Up to the nest and no further.** The friend used to keep walking
    // with forward held for the whole fifteen seconds, which carried them
    // past the scrape at a walk while the hen came at them -- and a charge
    // is run at where its target was when it was decided (`start_charge`),
    // so whether it met a body walking straight through it depended on how
    // many ticks old the server's picture of that body was. On a loaded
    // machine the transform arrives a tick or two later, the charge went
    // by a block and a half behind the friend, and the friend walked on
    // out of the guard: 3 runs in 50 under load. Stopping inside the
    // guard is the "came near" this is about; the walk past it was a
    // dodge nobody meant.
    friend.face(0.0);
    friend.hold(Action::Forward);
    let near = (nest.0 - 4) as f64;
    let arrived = host.until_both(&mut friend, 10.0, |_, f| f.feet().x >= near);
    friend.release(Action::Forward);
    assert!(arrived, "the friend never walked up to the nest: at {:?}", friend.feet());
    let kicked = host.until_both(&mut friend, 15.0, |h, _| h.server().health_named("friend").is_some_and(|hp| hp < friend_health - 1.0));
    assert!(
        kicked,
        "the friend stood at the nest and the hen let them: the friend at {:?}, the hen at {:?} {:?}",
        friend.feet(),
        host.server().animal_position(hen),
        seen_animal(&friend, hen).map(|a| a.1)
    );
    host.until_both(&mut friend, 1.0, |_, _| false);
    assert_eq!(host.server().health_named(&host_name), Some(host_health), "the hen kicked the one who stayed back");
}

/// **A snake that bites one friend poisons that friend and nobody else**,
/// and both see it lying in the same place.
#[test]
fn an_adder_that_bites_one_friend_poisons_that_friend_and_not_the_other() {
    use primitive_shared::animals::Species;
    let mut host = Scenario::new();
    let mut friend = host.join("friend");
    host.server().set_time_of_day(0.55);
    let (x0, z) = FIELD;
    host.stand_at(feet_on(x0, z));
    friend.stand_at(feet_on(x0, z + 10));
    let adder = host
        .server()
        .spawn_animal(Species::Adder, (x0 as f32 + 1.4, (GROUND + 1) as f32, z as f32 + 0.5))
        .expect("no adder would come");
    let alike = host.until_both(&mut friend, 4.0, |a, b| both_see(a, b, adder).is_some_and(|((pa, _), (pb, _))| (pa - pb).length() < 0.3));
    assert!(alike, "the two friends were shown the adder in two places");
    let host_name = host.name.clone();
    let bitten = host.until_both(&mut friend, 10.0, |h, _| h.server().sick_for_named(&host_name).is_some_and(|s| s > 0.0));
    assert!(bitten, "a person standing over an adder for ten seconds was not bitten");
    assert_eq!(host.server().sick_for_named("friend"), Some(0.0), "the venom of a bite on one friend reached the other");
}

/// **A boot keeps a sand viper's venom out**: two friends each stand beside
/// a buried viper, one barefoot and one in leather boots, and the barefoot
/// one is ill far longer.
#[test]
fn a_sand_viper_bites_a_bare_foot_far_worse_than_a_booted_one() {
    use primitive_shared::animals::Species;
    let mut host = Scenario::new();
    let mut friend = host.join("friend");
    host.server().set_time_of_day(0.5);
    let (x0, z) = FIELD;
    host.stand_at(feet_on(x0, z));
    friend.stand_at(feet_on(x0, z + 12));
    friend.give(t::BLOCK_LEATHER_BOOTS, 1);
    let slot = (0..primitive_shared::inventory::SLOTS)
        .find(|&i| friend.inventory.block_in(i) == Some(t::BLOCK_LEATHER_BOOTS))
        .expect("boots");
    friend.send(ClientMessage::Equip { slot: slot as u8 });
    host.until_both(&mut friend, 2.0, |_, _| false);
    for at in [(x0, z), (x0, z + 12)] {
        host.server()
            .spawn_animal(Species::SandViper, (at.0 as f32 + 1.3, (GROUND + 1) as f32, at.1 as f32 + 0.5))
            .expect("no viper would come");
    }
    let host_name = host.name.clone();
    let both = host.until_both(&mut friend, 10.0, |h, _| {
        h.server().sick_for_named(&host_name).is_some_and(|s| s > 0.0) && h.server().sick_for_named("friend").is_some_and(|s| s > 0.0)
    });
    assert!(both, "two people standing over sand vipers were not both bitten");
    let (bare, shod) = (
        host.server().sick_for_named(&host_name).unwrap_or(0.0),
        host.server().sick_for_named("friend").unwrap_or(0.0),
    );
    assert!(shod * 2.5 < bare, "a boot kept out nothing: {shod:.0}s of venom against {bare:.0}s barefoot");
}

/// **A python holds the friend it seizes, and the other friend's spear frees
/// them**: the held one walks and goes nowhere; a thrust or two and they are
/// off.
#[test]
fn a_python_holds_one_friend_until_the_other_spears_it() {
    use primitive_shared::animals::Species;
    use primitive_shared::protocol::Attitude;
    let mut host = Scenario::new();
    let mut friend = host.join("friend");
    host.server().set_time_of_day(0.5);
    let (x0, z) = FIELD;
    host.stand_at(feet_on(x0, z));
    // Within a spear's reach of the python (`combat::SPEAR_REACH`, four and a
    // half since reach was made a body's): from four blocks over and three
    // along the thrust fell short of a python an arm's length off the host.
    friend.stand_at(feet_on(x0 + 3, z + 2));
    friend.give(t::BLOCK_FLINT_SPEAR, 1);
    friend.select(t::BLOCK_FLINT_SPEAR);
    let python = host
        .server()
        .spawn_animal(Species::Python, (x0 as f32 + 1.5, (GROUND + 1) as f32, z as f32 + 0.5))
        .expect("no python would come");
    let held = host.until_both(&mut friend, 6.0, |h, _| seen_animal(h, python).is_some_and(|(_, a, _)| a == Attitude::Gripping));
    assert!(held, "a python with a person beside it took no hold");
    if let Some((at, _, _)) = seen_animal(&friend, python) {
        photograph(&mut friend, at + DVec3::new(3.5, 2.2, 3.0), at, "animals/the_python_holds_the_host");
    }
    let host_name = host.name.clone();
    let seized = host.server().position_named(&host_name).expect("the host");
    host.face(std::f32::consts::PI);
    host.hold(Action::Forward);
    host.until_both(&mut friend, 2.0, |_, _| false);
    let now = host.server().position_named(&host_name).expect("the host");
    assert!((now.0 - seized.0).hypot(now.2 - seized.2) < 1.0, "a held person walked off from a python");
    // The friend comes in with the spear.
    let mut freed = false;
    for _ in 0..12 {
        if let Some((at, _, _)) = seen_animal(&friend, python) {
            friend.look_at(at);
        }
        friend.send(ClientMessage::AttackEntity { target: python });
        freed = host.until_both(&mut friend, 0.6, |h, _| seen_animal(h, python).is_none_or(|(_, a, _)| a != Attitude::Gripping));
        if freed {
            break;
        }
    }
    assert!(freed, "a friend's spear did not get the python off");
    let walked = host.until_both(&mut friend, 3.0, |h, _| {
        h.server().position_named(&host_name).is_some_and(|p| (p.0 - seized.0).hypot(p.2 - seized.2) > 2.0)
    });
    host.release(Action::Forward);
    assert!(walked, "the freed friend still could not walk away");
}

/// **The six snakes, the squirrel, the turtle and the ostrich stand for their
/// picture**, and the poses that are one species' each with them: the cobra
/// with its hood out, the turtle in its shell. Asserts only that they came.
#[test]
fn the_squirrel_the_turtle_the_snakes_and_the_ostrich_stand_for_their_picture() {
    use primitive_shared::animals::Species;
    let mut s = Scenario::new();
    s.server().set_time_of_day(0.45);
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    s.seconds(1.0);
    let ground = (GROUND + 1) as f32;
    let at = |dx: f32, dz: f32| (x0 as f32 + dx, ground, z as f32 + dz);
    let line = [
        (Species::Squirrel, at(12.5, -3.5)),
        (Species::Turtle, at(12.5, -1.5)),
        (Species::GrassSnake, at(13.5, 0.5)),
        (Species::Adder, at(13.5, 2.5)),
        (Species::SandViper, at(11.5, 4.5)),
        (Species::Cobra, at(14.5, 6.5)),
        (Species::RatSnake, at(13.5, 8.5)),
        (Species::Python, at(16.5, 11.5)),
        (Species::Ostrich, at(18.5, -1.5)),
    ];
    for (species, spot) in line {
        s.server().spawn_animal(species, spot).unwrap_or_else(|| panic!("no {} would come", species.name()));
    }
    s.seconds(0.6);
    let middle = DVec3::new(x0 as f64 + 14.0, GROUND as f64 + 1.1, z as f64 + 3.0);
    photograph(&mut s, middle + DVec3::new(-8.0, 2.4, 0.5), middle, "animals/the_newcomers");
    assert!(s.entities.len() >= 9, "only {} of the nine were ever seen", s.entities.len());
}

#[test]
fn a_torch_put_on_a_wall_burns_there_and_comes_down_with_the_wall() {
    // **The wall torch, played**: the owner asked for one, and the thing a
    // player does with it is put a lit torch on a wall, see the light, and
    // later take the wall down. So: a lit torch in the hand, a right click
    // on the side of a wall of planks -- the ordinary place action, the one
    // a phone's button makes -- and the torch is on the wall facing out of
    // it, its cell is lit, and it is drawn there; then the plank is broken
    // through a real break and the torch comes down with it, the stick left
    // on the ground. A click on a floor with the same torch puts nothing
    // down: a torch on a floor is still nothing (the standing torch stands).
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    let wall = (x0 + 2, GROUND + 2, z);
    s.build(&[((wall.0, GROUND + 1, wall.2), t::BLOCK_PLANKS), (wall, t::BLOCK_PLANKS)]);
    // **A twist of grass does not go up** (`types::on_a_wall`): only a
    // tarred wad lasts long enough to be worth a bracket. Tried, and then
    // thrown away so the tarred one is the torch in the hand.
    s.give(t::BLOCK_TORCH_LIT, 1);
    s.select(t::BLOCK_TORCH_LIT);
    s.seconds(0.3);
    s.look_at_face(wall, (-1, 0, 0));
    s.use_aimed();
    s.seconds(0.5);
    assert!(s.block((wall.0 - 1, wall.1, wall.2)).is_some_and(t::is_air), "a grass torch went on the wall");
    let slot = slot_of(&s, t::BLOCK_TORCH_LIT).expect("the grass torch left the hand");
    s.look_at(DVec3::new(x0 as f64 - 4.0, GROUND as f64 + 1.2, z as f64 + 0.5));
    s.send(ClientMessage::DropSlot { slot: slot as u8, whole_stack: true });
    assert!(s.until(3.0, |s| s.inventory.count(t::BLOCK_TORCH_LIT) == 0), "the grass torch would not be thrown");
    s.give(t::BLOCK_TORCH_LIT | t::TARRED, 1);
    s.select(t::BLOCK_TORCH_LIT);
    s.seconds(0.3);

    // The floor first: nothing happens, and the torch stays in the hand.
    let floor = (x0 + 1, GROUND, z + 1);
    s.look_at_face(floor, (0, 1, 0));
    s.use_aimed();
    s.seconds(0.5);
    assert!(s.block((floor.0, floor.1 + 1, floor.2)).is_some_and(t::is_air), "a torch clicked on a floor was put down");
    assert_eq!(s.inventory.count(t::BLOCK_TORCH_LIT), 1, "the torch left the hand for the floor");

    // The wall's west face.
    s.look_at_face(wall, (-1, 0, 0));
    s.use_aimed();
    let at = (wall.0 - 1, wall.1, wall.2);
    assert!(
        s.until(3.0, |s| s.block(at).is_some_and(t::is_wall_torch)),
        "the torch did not go on the wall: {:?}",
        s.block(at).map(t::block_name)
    );
    let torch = s.block(at).expect("checked above");
    assert_eq!(t::block_kind(torch), t::BLOCK_WALL_TORCH, "it went on the wall but not alight");
    let (dx, dy, dz) = t::support_at(torch);
    assert_eq!((at.0 + dx, at.1 + dy, at.2 + dz), wall, "the torch is held by some other cell than its wall");
    assert_eq!(s.inventory.count(t::BLOCK_TORCH_LIT), 0, "the torch went on the wall and stayed in the hand");
    // Lit as the mesher lights it: the chunk's light worked out from the
    // blocks the client holds, the torch's emission among them.
    let lit = {
        let mut light = primitive_shared::lighting::LightMap::new();
        light.load_chunk(&s.chunks, ChunkPos::new(at.0.div_euclid(16), at.2.div_euclid(16)));
        light.block(at.0, at.1, at.2)
    };
    assert!(lit >= 11, "the torch's cell is lit to {lit}, not by a torch");
    // With the cell above: the fire's top is there, as a standing torch's
    // is (`mesh::WALL_TORCH_STICK`), and `drawn_bounds` keeps only what is
    // wholly inside -- the stick, which goes on into its wall, never is.
    let (lo, hi) = s.drawn_bounds(at, (at.0, at.1 + 1, at.2)).expect("the torch on the wall is not drawn");
    assert!(hi[1] - lo[1] > 0.5, "the torch on the wall is drawn {} tall", hi[1] - lo[1]);

    // The wall goes, and the torch with it.
    s.give(t::BLOCK_COPPER_AXE, 1);
    s.select(t::BLOCK_COPPER_AXE);
    s.send(ClientMessage::SetBlock { global_x: wall.0, global_y: wall.1, global_z: wall.2, block_id: t::BLOCK_AIR });
    assert!(
        s.until(5.0, |s| s.block(at).is_some_and(t::is_air)),
        "the torch outlived its wall: {:?}",
        s.block(at).map(t::block_name)
    );
    assert!(
        s.until(3.0, |s| s
            .entities
            .values()
            .any(|e| matches!(e.kind, primitive_shared::protocol::EntityKind::Item { block, .. } if t::block_kind(block) == t::BLOCK_TORCH_SPENT))),
        "the torch came off the wall and left no stick behind"
    );
    no_corrections(&s);
}

#[test]
fn a_standing_torch_put_on_meadow_turf_beside_a_trodden_path_stands_on_its_pole() {
    // **The homestead's torches by the path were flames on the grass**, and
    // the question was whose: the builder's, which set the flame alone
    // straight on the turf (`primitive_server/tests/homestead.rs`), or the
    // game's, drawing a torch wrongly on that ground. The game's half,
    // played: the same turf the yard is (`BLOCK_GRASS`, what the builder
    // reads off the meadow there) with a path of bare earth beside it, a
    // standing torch in the hand, the ordinary right click on the top of
    // the turf -- and a pole stands in the cell over it with the flame a
    // cell over that, drawn the height of both.
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    let turf = (x0 + 2, GROUND, z);
    s.build(&[(turf, t::BLOCK_GRASS), ((turf.0, GROUND, z + 1), t::BLOCK_DIRT), ((turf.0, GROUND, z - 1), t::BLOCK_DIRT)]);
    s.give(t::BLOCK_STANDING_TORCH, 1);
    s.select(t::BLOCK_STANDING_TORCH);
    s.seconds(0.3);
    s.look_at_face(turf, (0, 1, 0));
    s.use_aimed();
    let (pole, top) = ((turf.0, GROUND + 1, turf.2), (turf.0, GROUND + 2, turf.2));
    assert!(
        s.until(3.0, |s| s.block(pole).map(t::block_kind) == Some(t::BLOCK_STANDING_TORCH)),
        "no pole went into the turf: {:?}",
        s.block(pole).map(t::block_name)
    );
    assert!(
        s.until(3.0, |s| s.block(top).map(t::block_kind) == Some(t::BLOCK_STANDING_TORCH_LIT)),
        "the pole stands with no flame over it: {:?}",
        s.block(top).map(t::block_name)
    );
    let (lo, hi) = s.drawn_bounds(pole, top).expect("the standing torch is not drawn");
    assert!(hi[1] - lo[1] > 1.5, "the standing torch is drawn {} tall, which is a flame on the grass", hi[1] - lo[1]);
    assert!(lo[1] < GROUND as f32 + 1.1, "the torch is drawn from {} up, off the turf", lo[1]);
    no_corrections(&s);
}

#[test]
fn a_dry_stone_wall_laid_against_a_post_set_by_hand_meets_the_post() {
    // **The pen's walls stood a quarter of a cell off every post**
    // ("стены не доходят до балок"), and the question was the torches'
    // again: the builder's pen or the game's walls. A player's pen, then: a
    // pit prop stood on the floor by the ordinary right click -- which is
    // what makes it a post in the middle of its cell -- with a finished
    // course of dry stone laid either side of it along x. The post's cell
    // has to be drawn wall to wall along the run at the stone's height
    // (`types::prop_walls`), and a body walking at the gap is stopped by
    // what it sees.
    use primitive_shared::build::lay;
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    let floor = (x0 + 2, GROUND, z + 2);
    // Bare turf with nothing standing on it, so the click lands on its top.
    s.build(&[(floor, t::BLOCK_GRASS), ((floor.0, GROUND + 1, floor.2), t::BLOCK_AIR)]);
    s.give(t::BLOCK_PROP, 1);
    s.select(t::BLOCK_PROP);
    s.seconds(0.3);
    s.look_at_face(floor, (0, 1, 0));
    assert_eq!(s.aimed().map(|(c, _)| c), Some(floor), "the click would not land on the floor");
    s.use_aimed();
    let post = (floor.0, GROUND + 1, floor.2);
    assert!(
        s.until(3.0, |s| s.block(post).is_some_and(|b| t::is_prop(b) && b & t::PROP_CENTRED != 0)),
        "the prop did not stand in the middle of its cell: {:?}",
        s.block(post).map(|b| (t::block_name(t::block_kind(b)), format!("{b:#x}")))
    );
    let mut stone = lay(t::BLOCK_PEBBLE, t::BLOCK_PEBBLE, false, t::BLOCK_GRASS, true).unwrap().result;
    for _ in 0..3 {
        stone = lay(stone, t::BLOCK_PEBBLE, false, t::BLOCK_GRASS, true).unwrap().result;
    }
    s.build(&[((post.0 - 1, post.1, post.2), stone), ((post.0 + 1, post.1, post.2), stone)]);
    s.seconds(0.5);
    // The two faces of the wall, x by x across the post's cell, as the
    // client draws the chunk: a face looking out of the wall (along z) has
    // to cover every quarter of the run at the stone's height, the two
    // beside the post included. (`drawn_bounds` cannot say it: it leaves out
    // faces lying on a cell's sides, and a wall's faces are nothing else.)
    let pos = ChunkPos::from_world(post.0, post.2);
    let mesh = s.mesh(pos);
    let origin = [pos.x as f32 * 16.0, 0.0, pos.z as f32 * 16.0];
    let covered = |x: f32, side_z: f32| {
        let y = post.1 as f32 + 0.5;
        mesh.indices[..mesh.leaf_end as usize].chunks_exact(3).any(|tri| {
            let p = [tri[0], tri[1], tri[2]].map(|i| {
                let v = mesh.vertices[i as usize].position;
                [v[0] + origin[0], v[1], v[2] + origin[2]]
            });
            let flat = p.iter().all(|c| (c[2] - side_z).abs() < 0.01);
            let (x0, x1) = (p.iter().map(|c| c[0]).fold(f32::MAX, f32::min), p.iter().map(|c| c[0]).fold(f32::MIN, f32::max));
            let (y0, y1) = (p.iter().map(|c| c[1]).fold(f32::MAX, f32::min), p.iter().map(|c| c[1]).fold(f32::MIN, f32::max));
            flat && x0 <= x && x <= x1 && y0 <= y && y <= y1
        })
    };
    let mut open = Vec::new();
    for quarter in [0.125f32, 0.375, 0.625, 0.875] {
        for side_z in [post.2 as f32, post.2 as f32 + 1.0] {
            if !covered(post.0 as f32 + quarter, side_z) {
                open.push(format!("{quarter} along the post's cell, on the face at z {}", side_z - post.2 as f32));
            }
        }
    }
    assert!(open.is_empty(), "daylight between the wall and the post: nothing drawn at {open:?}");
    no_corrections(&s);
}

// ---------------------------------------------------------------- the pack's way to the book

/// **On a phone with no map, the pack is the way to the recipe book and
/// back.** "Make the recipes and the map simply options in the inventory
/// menu": a player who has made no map had no way to the book on glass at
/// all, because the thumb button that opened the journal was MAP and stood
/// only while a map was carried.
///
/// Played as a thumb plays it, on a 2400x1080 phone: the pack opened, the
/// title band read for what it offers (RECIPES, and no MAP without a map),
/// RECIPES pressed at the middle of where it is drawn -- grown onto the
/// glass and read back the way the frame reads a finger -- the book drawn
/// with a recipe this player knows on it, and Back (which is Escape on a
/// phone) taking the player to the pack and not to the world. Then a map
/// is given by the server, and MAP appears and opens the map.
#[test]
fn on_a_phone_with_no_map_the_pack_opens_the_recipe_book_and_back_leads_to_the_pack() {
    use crate::ui::inventory_screen::{self as pack_screen, Button, Intent, InventoryScreen};
    use crate::ui::journal::{self, Journal, Tab};
    use crate::ui::lang::Language;
    let mut s = Scenario::new();
    s.stand_at(feet_on(FIELD.0, FIELD.1));
    s.give(t::BLOCK_STICK, 4);
    s.give(t::BLOCK_FLINT, 2);
    s.seconds(0.5);
    crate::ui::widgets::as_a_phone(|| {
        let layout = crate::ui::widgets::Layout::for_screen(2400.0 / 1080.0, 1.0);
        pack_screen::lay_out_for(layout);
        let scale = pack_screen::grow_by(layout);
        // The journal as `lib.rs` keeps it: what the server says this
        // player has held, and whether the pack it sent holds a map.
        let mut journal = Journal::new();
        journal.set_discovered(knowledge(&s));
        journal.set_carries_map(primitive_shared::trail::carries_map(&s.inventory));
        let mut pack = InventoryScreen::new();
        pack.set_touch(true);
        let press = |pack: &mut InventoryScreen, inventory: &crate::logic::inventory::Inventory, page: Tab| {
            let carries = primitive_shared::trail::carries_map(inventory);
            let rect = pack_screen::journal_button_rect(page, carries).unwrap_or_else(|| panic!("the pack offers no {page:?}"));
            pack.set_cursor(Some(layout.hit((rect.centre_x() * scale, rect.centre_y() * scale), scale)));
            pack.click(inventory, Button::Left, false)
        };

        // PACK on the glass.
        pack.open_at(Some((0.0, 0.0)));
        pack.sync(&s.inventory);
        assert_eq!(pack_screen::journal_button_rect(Tab::Map, false), None, "MAP offered to a player with no map");

        // The making tab, pressed at its middle: RECIPES stands under its
        // grid and on no other page (`ui::craft_menu`).
        let making = pack_screen::tabs().iter().position(|&tab| tab == pack_screen::Tab::Make).expect("a making tab");
        let tab = pack_screen::tab_rect(making);
        pack.set_cursor(Some(layout.hit((tab.centre_x() * scale, tab.centre_y() * scale), scale)));
        assert_eq!(pack.click(&s.inventory, Button::Left, false), None);
        assert_eq!(pack.tab(), pack_screen::Tab::Make, "the making tab did not turn to the making page");

        // RECIPES.
        let Some(Intent::Journal(page)) = press(&mut pack, &s.inventory, Tab::Recipes) else {
            panic!("RECIPES in the pack did not ask for the book");
        };
        assert_eq!(page, Tab::Recipes);
        assert!(journal::open_from_the_pack(&mut journal, &mut pack, page), "the book would not open");
        assert!(!pack.open && journal.page() == Some(Tab::Recipes), "the book is not what is up");

        // The book, with something this player can read in it.
        let font = crate::engine::texture::FontAtlas::for_size(32, 1_000);
        let layers = crate::engine::texture::FaceLayers::empty_for_test();
        let entries = crate::ui::recipe_book::entries(journal.discovered(), Default::default(), "");
        let first = entries.first().expect("a player holding sticks and flint knows of no recipe at all");
        let name = crate::ui::names::recipe(primitive_shared::crafting::RECIPES[first.index].name, Language::English).into_owned();
        let ((), written) = crate::ui::widgets::while_recording_text(|| {
            let mut out = Vec::new();
            let mark = crate::ui::map_screen::PlayerMark::default();
            journal.build_into(font, &layers, &s.inventory, mark, 2400.0 / 1080.0, Language::English, &mut out);
        });
        assert!(
            written.iter().any(|w| w.text == name || (w.text.ends_with("..") && name.starts_with(w.text.trim_end_matches('.')))),
            "the book was opened and {name:?} is not written on it",
        );

        // Back -- Escape, which is what a phone's Back gesture is.
        journal.close();
        assert!(journal::back_from_the_journal(&mut journal, &mut pack), "Back from the book left the pack shut");
        assert!(pack.open, "Back from the book went to the world, not to the pack it came from");
    });

    // A map, made or given: MAP is in the band now, and opens the map.
    s.give(t::BLOCK_MAP, 1);
    s.seconds(0.3);
    crate::ui::widgets::as_a_phone(|| {
        let layout = crate::ui::widgets::Layout::for_screen(2400.0 / 1080.0, 1.0);
        pack_screen::lay_out_for(layout);
        let mut journal = Journal::new();
        journal.set_carries_map(primitive_shared::trail::carries_map(&s.inventory));
        let mut pack = InventoryScreen::new();
        pack.open_at(None);
        pack.set_tab(pack_screen::Tab::Make);
        let rect = pack_screen::journal_button_rect(Tab::Map, true).expect("a map in the pack and no MAP");
        pack.set_cursor(Some((rect.centre_x(), rect.centre_y())));
        assert_eq!(pack.click(&s.inventory, Button::Left, false), Some(Intent::Journal(Tab::Map)));
        assert!(journal::open_from_the_pack(&mut journal, &mut pack, Tab::Map), "MAP would not open the map");
        assert_eq!(journal.page(), Some(Tab::Map));
    });
    no_corrections(&s);
}

/// **A new player with no map opens the recipe book in the first minute --
/// by B at a keyboard and by RECIPES on the glass -- and the book shows a
/// row their hands can make now.**
///
/// "I found out you get the recipe book/guide only after you get the map":
/// a phone player on itch, on 1.5.1, where the journal's one door on the
/// glass was MAP. Played as each player plays it: the line over the belt
/// read for where the book is; the key looked up in the bindings and taken
/// to the page it opens (`journal::Tab::opened_by`, the frame's own
/// answer); on a 2400x1080 phone the RECIPES button found on the glass,
/// pressed at its middle, turned into the event the frame would send
/// (`events::glass_button_event`) and that event's key taken to its page.
/// Each time the book is drawn and a row the pack can make is written on
/// it -- a page that opened onto rows of things nobody can make yet would
/// be a book that answers nothing -- and the line over the belt has gone.
#[test]
fn a_new_player_with_no_map_opens_the_recipe_book_by_key_and_by_its_button_on_the_glass_and_finds_a_row_to_make() {
    use crate::platform::{Event, Key, Size, TouchPhase};
    use crate::platform::touch::{Hit, Touch};
    use crate::settings::{Emits, TouchLayout};
    use crate::ui::journal::{Journal, Tab};
    use crate::ui::keybinds::{Action, Keybinds};
    use crate::ui::lang::Language;
    let mut s = Scenario::new();
    s.stand_at(feet_on(FIELD.0, FIELD.1));
    // What a first few minutes on the meadow leave in the hands: stones
    // off the ground and grass torn for fibre. No map, and nothing made.
    s.give(t::BLOCK_PEBBLE, 4);
    s.give(t::BLOCK_FIBER, 6);
    assert!(s.until(3.0, |s| !knowledge(s).is_empty()), "the server never said what this player has held");
    assert!(!primitive_shared::trail::carries_map(&s.inventory), "the newcomer was handed a map");
    let keys = Keybinds::default();

    // The rows of the book this pack can make now.
    let makeable: Vec<String> = crate::ui::recipe_book::entries(&knowledge(&s), Default::default(), "")
        .into_iter()
        .filter(|entry| entry.knowledge == primitive_shared::discovery::Knowledge::Known)
        .map(|entry| &primitive_shared::crafting::RECIPES[entry.index])
        .filter(|recipe| primitive_shared::crafting::has_ingredients(&s.inventory, recipe))
        .map(|recipe| crate::ui::names::recipe(recipe.name, Language::English).into_owned())
        .collect();
    assert!(!makeable.is_empty(), "four stones and six fibre make nothing the book knows of");
    let opened_by = |journal: &mut Journal, event: Event| {
        let Event::Keyboard { key: Some(key), pressed: true, .. } = event else {
            panic!("not a key going down: {event:?}");
        };
        let action = Action::ALL.into_iter().find(|a| keys.key(*a) == Some(key)).unwrap_or_else(|| panic!("{key:?} is bound to nothing"));
        let page = Tab::opened_by(action).unwrap_or_else(|| panic!("{action:?} opens no page of the journal"));
        assert!(journal.toggle(page), "{page:?} would not open for a player with no map");
        assert_eq!(journal.page(), Some(Tab::Recipes), "the key opened {page:?}, not the book");
    };
    let written_on = |journal: &Journal, aspect: f32, inventory: &crate::logic::inventory::Inventory| {
        let font = crate::engine::texture::FontAtlas::for_size(32, 1_000);
        let layers = crate::engine::texture::FaceLayers::empty_for_test();
        let ((), written) = crate::ui::widgets::while_recording_text(|| {
            let mut out = Vec::new();
            journal.build_into(font, &layers, inventory, crate::ui::map_screen::PlayerMark::default(), aspect, Language::English, &mut out);
        });
        makeable.iter().find(|name| written.iter().any(|w| &w.text == *name || (w.text.ends_with("..") && name.starts_with(w.text.trim_end_matches('.'))))).cloned()
    };

    // ---- at a keyboard: told B, press B ----
    let mut journal = Journal::new();
    journal.set_discovered(knowledge(&s));
    let told = crate::ui::hints::first_minutes(&journal, &s.inventory, Language::English, &keys, false).expect("the newcomer is not told where the book is");
    assert!(told.contains(keys.label(Action::Recipes)), "the line names no key: {told:?}");
    opened_by(&mut journal, Event::Keyboard { key: Some(Key::KeyB), text: Default::default(), pressed: true, repeat: false });
    let row = written_on(&journal, 16.0 / 9.0, &s.inventory);
    assert!(row.is_some(), "the book opened by B shows none of {makeable:?}");
    assert_eq!(crate::ui::hints::first_minutes(&journal, &s.inventory, Language::English, &keys, false), None, "the line outlived the book being opened");

    // ---- on a phone: told RECIPES, press RECIPES ----
    let phone = Size::new(2400, 1080);
    crate::ui::widgets::as_a_phone(|| {
        let mut journal = Journal::new();
        journal.set_discovered(knowledge(&s));
        journal.set_carries_map(false);
        let told = crate::ui::hints::first_minutes(&journal, &s.inventory, Language::English, &keys, true).expect("the newcomer on glass is not told where the book is");
        assert!(told.contains(Emits::Key(Key::KeyB).label_in(Language::English)), "the line names no button: {told:?}");
        let mut touch = Touch::default();
        touch.resize(phone, TouchLayout::default(), 1.0);
        touch.set_holding(Default::default());
        let slot = (0..TouchLayout::BUTTONS).find(|&i| touch.layout().buttons[i].emits == Emits::Key(Key::KeyB)).expect("no RECIPES on the glass");
        let button = touch.layout().buttons[slot];
        assert!(button.shown, "RECIPES is not on the glass of a player with no map");
        assert_eq!(touch.handle(1, TouchPhase::Started, button.centre.0, button.centre.1, std::time::Instant::now()), Hit::Pressed(slot));
        let event = crate::frame::events::glass_button_event(button.emits, true, &touch, &mut s.input, &keys).expect("a thumb on RECIPES sent nothing");
        opened_by(&mut journal, event);
        let row = written_on(&journal, phone.width as f32 / phone.height as f32, &s.inventory);
        assert!(row.is_some(), "the book opened by RECIPES on the glass shows none of {makeable:?}");
        assert_eq!(crate::ui::hints::first_minutes(&journal, &s.inventory, Language::English, &keys, true), None);
    });
    no_corrections(&s);
}

/// **The load is stages a player feels, and the last one is a standstill.**
/// Fifty kilos of stone and the jump key does nothing; a hundred and twenty
/// and the walk does nothing either, the server says why the moment the line
/// is crossed, and throwing the stone down is all it takes to walk again --
/// with the server's own budget holding a body that does not move, and never
/// once correcting one that honestly did not.
#[test]
fn a_pack_past_what_a_body_can_carry_stands_the_player_still_until_the_stone_is_put_down() {
    use primitive_shared::load;
    let mut s = Scenario::new();
    s.stand_at(feet_on(FIELD.0, FIELD.1));
    s.face(0.0);
    s.seconds(0.5);
    let stone = t::BLOCK_COBBLESTONE;
    let each = t::block_weight(stone);

    // Fifty kilos: a walk, no jump.
    let heavy = (50.0 / each).ceil() as u32;
    s.give(stone, heavy);
    assert_eq!(load::burden(s.inventory.total_weight()), load::Burden::Heavy);
    let ground = s.feet().y;
    s.hold(Action::Jump);
    s.seconds(0.6);
    s.release_all();
    assert!(s.feet().y < ground + 0.1, "a player jumped under {:.0} kg", s.inventory.total_weight());
    let before = s.feet();
    s.hold(Action::Forward);
    s.seconds(1.5);
    s.release_all();
    assert!((s.feet() - before).length() > 2.0, "fifty kilos stopped a walk");

    // A hundred and twenty: told, and stood still.
    let more = (120.0 / each).ceil() as u32 - heavy;
    s.give(stone, more);
    assert_eq!(load::burden(s.inventory.total_weight()), load::Burden::Immovable);
    assert!(
        s.until(2.0, |s| s.heard_any(|m| matches!(m, ServerMessage::Notice { what: Notice::TooHeavyToMove }))),
        "nobody said why the player cannot move"
    );
    // The last walk's stride run out first.
    s.seconds(0.5);
    let stuck = s.feet();
    s.hold(Action::Forward);
    s.seconds(2.0);
    s.release_all();
    let moved = (s.feet() - stuck).length();
    assert!(moved < 0.1, "a player walked {moved:.2} blocks under {:.0} kg", s.inventory.total_weight());

    // Thrown ahead, and walked away from the other way.
    while let Some(slot) = slot_of(&s, stone) {
        s.send(ClientMessage::DropSlot { slot: slot as u8, whole_stack: true });
        s.seconds(0.3);
    }
    assert!(s.until(3.0, |s| s.inventory.count(stone) == 0), "the stone never left the pack");
    s.face(std::f32::consts::PI);
    let freed = s.feet();
    s.hold(Action::Forward);
    s.seconds(1.5);
    s.release_all();
    assert!((s.feet() - freed).length() > 3.0, "the player was still held with the pack emptied");
    no_corrections(&s);
}

/// **Deep water takes a fall, and a puddle over the ground does not.** Two
/// drops of twelve blocks side by side on the field: one into a pool four
/// cells deep, which the player climbs out of whole, and one onto a single
/// cell of water lying on the turf, which is a landing on the turf and
/// costs what twelve blocks cost. It used to be that any water at all was a
/// feather bed, from any height.
#[test]
fn a_twelve_block_drop_into_a_deep_pool_is_unhurt_and_onto_a_puddle_is_not() {
    let (x0, z) = FIELD;
    let g = GROUND;
    let drop = |pool_depth: i32| {
        let mut s = Scenario::new();
        s.stand_at(feet_on(x0, z));
        s.seconds(0.3);
        if pool_depth > 1 {
            s.fill((x0 + 3, g - pool_depth + 1, z - 2), (x0 + 7, g, z + 2), t::BLOCK_WATER);
        } else {
            s.fill((x0 + 3, g + 1, z - 2), (x0 + 7, g + 1, z + 2), t::BLOCK_WATER);
        }
        s.seconds(0.5);
        let surface = if pool_depth > 1 { g + 1 } else { g + 2 };
        s.stand_at((x0 as f64 + 5.5, f64::from(surface + 12), z as f64 + 0.5));
        assert!(s.until(6.0, |s| s.player.in_water || s.player.grounded), "never came down");
        s.seconds(2.0);
        let health = s.health;
        no_corrections(&s);
        health
    };
    assert!(drop(4) >= 0.999, "a deep pool hurt a twelve-block fall: {}", drop(4));
    assert!(drop(1) < 0.8, "a puddle on the turf broke a twelve-block fall");
}

// ---------------------------------------------------------------- a swamp pool round a snag

/// The water lids drawn over the column at `(x, z)`: translucent triangles
/// lying flat (a tenth of a block of rise at most) whose middle is inside the
/// column, as the height of their middle in world blocks.
fn water_lids_over(s: &Scenario, x: i32, z: i32) -> Vec<f32> {
    let pos = ChunkPos::from_world(x, z);
    let mesh = s.mesh(pos);
    let origin = [pos.x as f32 * 16.0, pos.z as f32 * 16.0];
    let mut out = Vec::new();
    for tri in mesh.indices[mesh.sprite_end as usize..].chunks(3) {
        let corners: Vec<&crate::engine::mesh::Vertex> = tri.iter().map(|&i| &mesh.vertices[i as usize]).collect();
        if corners.iter().any(|v| v.packed & crate::engine::mesh::TRANSLUCENT_BIT == 0) {
            continue;
        }
        let ys: Vec<f32> = corners.iter().map(|v| v.position[1]).collect();
        let (low, high) = (ys.iter().copied().fold(f32::MAX, f32::min), ys.iter().copied().fold(f32::MIN, f32::max));
        if high - low > 0.1 {
            continue;
        }
        let mx = corners.iter().map(|v| v.position[0]).sum::<f32>() / 3.0 + origin[0];
        let mz = corners.iter().map(|v| v.position[2]).sum::<f32>() / 3.0 + origin[1];
        if mx.floor() as i32 == x && mz.floor() as i32 == z {
            out.push(ys.iter().sum::<f32>() / 3.0);
        }
    }
    out
}

/// **A block laid in a swamp pool beside a snag leaves the pool over it
/// whole.** "Ставлю блок в болоте рядом с мёртвым деревом -- вода над блоком
/// становится прозрачной."
///
/// **Not reproduced as a hole** (2026-10-09), twice. The first version of
/// this never put a block in the pool at all: aimed at the bed from three
/// blocks back, the ray met the bank's turf first, and the dirt went on the
/// bank in front of the camera -- every lid was still there because nothing
/// had happened to the pool. And it dug its pool by filling the water in
/// before taking the turf off the top, so the turf over the pool fell into
/// it (turf falls, `blocks`) and raised its bed by a cell, now here and now
/// there, depending on which got to the server first.
///
/// Now the block is laid the way a player in a swamp lays one -- aimed at
/// the snag, the one thing standing in the pool to aim at -- and lands in
/// the water beside its foot with a cell of the pool over it. That lid is
/// drawn, with the drowned snag and with a dead tree of log cubes, and so is
/// every other along the pool. What *is* different over the block is how
/// clear the lid is drawn: it carries a depth of one cell rather than the
/// pool's two (`mesh::liquid_depth_below`), and over a block lit a cell
/// nearer the sky -- which is the block seen plainly through the water the
/// shots show. The mesh side is held for every block kind by
/// `every_block_laid_beside_a_snag_leaves_the_lid_of_the_pond_whole`.
#[test]
fn a_block_laid_in_a_swamp_pool_beside_a_snag_leaves_the_water_over_it_drawn() {
    for (name, pieces) in [("pieces", true), ("logs", false)] {
        let mut s = Scenario::new();
        let (x0, z) = FIELD;
        let g = GROUND;
        s.stand_at(feet_on(x0 - 1, z));
        // A pool two deep in the field, its surface the top of cell g - 1.
        // The turf comes off first: water put in under it first lets it fall.
        s.fill((x0 + 1, g, z - 1), (x0 + 7, g, z + 1), t::BLOCK_AIR);
        s.fill((x0 + 1, g - 2, z - 1), (x0 + 7, g - 1, z + 1), t::BLOCK_WATER);
        // A snag as the generator stands one (`place_swamp_growth`): drowned
        // under the surface, dry over it, thinning to a twig -- or a dead
        // tree of log cubes (`place_tree` with no canopy).
        let snag = x0 + 4;
        let mut cells = Vec::new();
        for (dy, width) in [(-2, 12), (-1, 10), (0, 10), (1, 8), (2, 4)] {
            let piece = t::branch(width);
            let id = if !pieces {
                t::BLOCK_LOG
            } else if dy < 0 {
                t::drowned(piece)
            } else {
                piece
            };
            cells.push(((snag, g + dy, z), id));
        }
        s.build(&cells);
        // From the bank in front of the snag, aimed at its piece just under
        // the surface: the block goes in the water on this side of it.
        s.stand_at(feet_on(snag + 1, z + 2));
        s.give(t::BLOCK_DIRT, 8);
        s.select(t::BLOCK_DIRT);
        s.look_at(DVec3::new(snag as f64 + 0.5, g as f64 - 0.5, z as f64 + 0.5));
        s.seconds(0.5);
        let aimed = s.aimed();
        let row = z + 1;
        let lids_before: Vec<_> = (x0 + 1..=x0 + 7).map(|x| water_lids_over(&s, x, row).len()).collect();
        s.use_aimed();
        s.seconds(2.0);
        let column: Vec<_> = (g - 3..=g).map(|y| s.block((snag, y, row)).map(t::block_name)).collect();
        let lids_after: Vec<_> = (x0 + 1..=x0 + 7).map(|x| water_lids_over(&s, x, row).len()).collect();
        s.stand_at(feet_on(snag, z + 2));
        s.look_at(DVec3::new(snag as f64 + 0.5, (g - 2) as f64, row as f64 + 0.3));
        s.seconds(0.5);
        s.shot(&format!("swamp_{name}_after"));
        // Water over it at whatever level the pool settled to: the dirt
        // took a cell of it, and the flow spreads the loss.
        assert!(
            s.block((snag, g - 2, row)) == Some(t::BLOCK_DIRT) && s.block((snag, g - 1, row)).is_some_and(t::is_liquid),
            "{name}: the dirt aimed at the snag ({aimed:?}) is not on the bed beside it under a cell of the pool: {column:?}"
        );
        assert!(
            lids_before.iter().zip(&lids_after).all(|(before, after)| after >= before),
            "{name}: a block laid in the pool took the lid off the water: {lids_before:?} -> {lids_after:?}, the column beside {column:?}"
        );
        no_corrections(&s);
    }
}

#[test]
fn a_bolt_in_a_dry_grove_runs_along_the_grass_to_the_next_tree() {
    // «скинь пару рендеров лесного пожара». A wildfire is the floor
    // burning as much as the trees: a bolt that lit one trunk and stopped
    // there would be a lit candle, not a burning wood. Nine trees three
    // apart with dry grass between them, a bolt into the middle one, and
    // the property is that the fire reaches a tree the bolt did not touch
    // -- with `PRIMITIVE_SCENARIO_SHOTS` set, it is also how it looks.
    let mut s = Scenario::new();
    let (x0, z0) = FIELD;
    let (cx, cz) = (x0 + 12, z0);
    s.stand_at(feet_on(x0, z0));
    let mut trees = Vec::new();
    for dx in [-3, 0, 3] {
        for dz in [-3, 0, 3] {
            trees.push(plant_a_tree(&mut s, cx + dx, cz + dz));
        }
    }
    for dx in -5..=5 {
        for dz in -5..=5 {
            if (dx % 3 != 0 || dz % 3 != 0) && s.block((cx + dx, GROUND + 1, cz + dz)) == Some(t::BLOCK_AIR) {
                s.server().place_block(cx + dx, GROUND + 1, cz + dz, t::BLOCK_DRY_GRASS);
            }
        }
    }
    s.server().console_command("/weather clear");
    s.server().console_command("/time 0.35");
    s.seconds(0.5);
    s.look_at(DVec3::new(cx as f64 + 0.5, (GROUND + 3) as f64, cz as f64 + 0.5));
    s.server().console_command(&format!("/lightning {} {}", cx, cz));
    s.seconds(3.0);
    s.shot("wildfire_1_struck");

    let burning = |s: &Scenario, cell: (i32, i32, i32)| {
        s.block(cell).map(t::block_kind) == Some(t::BLOCK_BURNING_LOG)
    };
    let centre = (cx, GROUND + 4, cz);
    let others: Vec<_> = trees.iter().copied().filter(|&c| c != centre).collect();
    let spread = s.until(90.0, |s| others.iter().any(|&c| burning(s, c)));
    s.shot("wildfire_2_spreading");
    s.seconds(20.0);
    s.shot("wildfire_3_the_grove");
    s.server().console_command("/time 0.85");
    s.seconds(1.0);
    s.shot("wildfire_4_at_night");
    assert!(spread, "the fire never left the tree the bolt hit");
}

#[test]
fn the_snow_round_a_campfire_melts_and_the_snow_beyond_its_ring_stays() {
    // «снег рядом с огнём, костром, очагом должен таять». The snowfall's
    // thaw reads only the climate and the season, so a campfire lit in a
    // white field sat in the snow all winter. A field of cover with three
    // quarters of snow banked round the fire; the fire lit; the ring round
    // it has to open to the ground and the field past it stay white. The
    // rain holds the snowfall's own thaw off (it waits for a dry sky), and
    // a slab over the fire keeps the rain off it.
    let mut s = Scenario::new();
    let (x0, z0) = FIELD;
    s.stand_at(feet_on(x0, z0));
    s.server().console_command("/weather rain");
    let fire = (x0 + 6, GROUND + 1, z0);
    for dx in -4..=4 {
        for dz in -4..=4 {
            let cell = (fire.0 + dx, fire.1, fire.2 + dz);
            if (dx, dz) == (0, 0) || s.block(cell) != Some(t::BLOCK_AIR) {
                continue;
            }
            let snow = if dx.abs() <= 1 && dz.abs() <= 1 {
                primitive_shared::dig::lowered(t::BLOCK_SNOW, 3)
            } else {
                t::BLOCK_SNOW_COVER
            };
            s.server().place_block(cell.0, cell.1, cell.2, snow);
        }
    }
    s.server().place_block(fire.0, fire.1 + 2, fire.2, t::BLOCK_STONE);
    s.server().place_block(fire.0, fire.1, fire.2, t::BLOCK_CAMPFIRE_LIT);
    s.look_at(DVec3::new(fire.0 as f64 + 0.5, fire.1 as f64, fire.2 as f64 + 0.5));
    s.seconds(0.5);
    s.shot("snow_by_a_fire_1_lit");

    let ring = [(fire.0 + 1, fire.1, fire.2), (fire.0 - 1, fire.1, fire.2 - 1), (fire.0 + 2, fire.1, fire.2 + 2)];
    let beyond = [(fire.0 + 4, fire.1, fire.2), (fire.0 - 4, fire.1, fire.2 + 3)];
    let melted = s.until(30.0, |s| ring.iter().all(|&cell| s.block(cell) == Some(t::BLOCK_AIR)));
    s.shot("snow_by_a_fire_2_melted");
    let ring_now: Vec<_> = ring.iter().map(|&cell| s.block(cell).map(t::block_name)).collect();
    assert!(melted, "the snow beside a campfire did not melt in half a minute: {ring_now:?}");
    for cell in beyond {
        assert_eq!(s.block(cell), Some(t::BLOCK_SNOW_COVER), "the snow four blocks from the fire melted too");
    }
    assert!(s.block(fire).is_some_and(t::is_burning), "the fire went out in the rain under its slab");
}

// ---------------------------------------------------------------- running

/// How fast the feet cross the ground, in blocks a second, over `seconds`
/// of holding `keys` -- from a standstill, with half a second to get going
/// left out of the measure.
fn pace(s: &mut Scenario, keys: &[Action], sprint: bool, seconds: f32) -> f64 {
    s.release_all();
    s.seconds(0.6);
    for &key in keys {
        s.hold(key);
    }
    if sprint {
        s.hold(Action::Sprint);
    }
    s.seconds(0.5);
    let from = s.feet();
    s.seconds(seconds);
    let to = s.feet();
    s.release_all();
    ((to.x - from.x).powi(2) + (to.z - from.z).powi(2)).sqrt() / f64::from(seconds)
}

/// **A run is forwards**: the sprint key runs a player ahead and on the
/// diagonals ahead, and backing away or stepping aside with it held is a
/// walk -- on this screen and on the server's, which corrects nobody for it.
/// A second player watching sees the same pace the runner felt.
#[test]
fn the_sprint_runs_ahead_and_on_the_diagonals_and_is_a_walk_backwards_and_to_the_side() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0 + 20, z));
    s.face(0.0);
    s.frames(5);
    let walk = f64::from(crate::settings::ClientSettings::default().move_speed);
    let run = walk * f64::from(crate::logic::physics::SPRINT_MULTIPLIER);
    let ahead = pace(&mut s, &[Action::Forward], true, 1.5);
    let back = pace(&mut s, &[Action::Back], true, 1.5);
    let aside = pace(&mut s, &[Action::Left], true, 1.5);
    let diagonal = pace(&mut s, &[Action::Forward, Action::Right], true, 1.5);
    let walked_back = pace(&mut s, &[Action::Back], false, 1.5);
    println!("walk {walk}, run {run}: ahead {ahead:.2}, back {back:.2}, aside {aside:.2}, diagonal {diagonal:.2}, walked back {walked_back:.2}");
    assert!(ahead > run * 0.9, "a sprint ahead went {ahead:.2} blocks a second against a run of {run:.2}");
    assert!(diagonal > run * 0.9, "a sprint on the diagonal ahead went {diagonal:.2}");
    assert!(back < walk * 1.05, "the sprint key ran a player backwards at {back:.2}, a walk is {walk:.2}");
    assert!(aside < walk * 1.05, "the sprint key ran a player sideways at {aside:.2}");
    assert!((back - walked_back).abs() < walk * 0.05, "backwards with the sprint key {back:.2}, without it {walked_back:.2}");
    no_corrections(&s);
}

/// The same, with the server watching from another client: the runner going
/// backwards with the sprint key held is seen at a walk, and the server
/// corrects neither of them.
#[test]
fn a_player_backing_away_with_the_sprint_key_held_is_seen_walking_by_another() {
    let mut runner = Scenario::new();
    let mut watcher = runner.join("watcher");
    let (x0, z) = FIELD;
    runner.stand_at(feet_on(x0 + 20, z));
    watcher.stand_at(feet_on(x0 + 10, z + 5));
    runner.face(0.0);
    runner.until_both(&mut watcher, 0.5, |_, _| false);
    // The one other player on the field, where the last snapshot put them.
    let seen = |w: &Scenario| w.remote.iter().next().map(|other| other.target_pos);
    runner.hold(Action::Back);
    runner.hold(Action::Sprint);
    runner.until_both(&mut watcher, 0.6, |_, _| false);
    let from = seen(&watcher).expect("the watcher cannot see the runner");
    runner.until_both(&mut watcher, 1.5, |_, _| false);
    let to = seen(&watcher).expect("the runner went out of sight");
    runner.release_all();
    let pace = ((to.x - from.x).powi(2) + (to.z - from.z).powi(2)).sqrt() / 1.5;
    let walk = f64::from(crate::settings::ClientSettings::default().move_speed);
    assert!(pace < walk * 1.1, "the watcher saw the runner back away at {pace:.2} blocks a second, a walk is {walk:.2}");
    assert!(pace > walk * 0.7, "the watcher saw the runner back away at {pace:.2}, which is not a walk either");
    no_corrections(&runner);
    no_corrections(&watcher);
}
#[test]
fn moss_can_be_transplanted_to_a_stone_and_scraped_back_off() {
    let mut s = Scenario::new();
    let (x, z) = FIELD;
    let stone = (x + 2, GROUND + 1, z);
    s.stand_at(feet_on(x, z));
    s.build(&[(stone, t::BLOCK_STONE)]);
    s.give(t::BLOCK_MOSS, 1);
    s.select(t::BLOCK_MOSS);
    s.look_at_face(stone, (0, 1, 0));
    s.use_aimed();
    assert!(s.until(2.0, |s| s.block(stone) == Some(primitive_shared::ground::with_moss(t::BLOCK_STONE))));
    s.seconds(0.6);
    s.use_aimed();
    assert!(s.until(2.0, |s| s.block(stone) == Some(t::BLOCK_STONE)));
}
