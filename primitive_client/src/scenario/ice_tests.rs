//! **Ice in layers, played**: a lake that freezes from its bank in a patch
//! and thickens over the minutes of a winter, and a player on sheets of every
//! thickness. See `primitive_shared::ice` for what a sheet is and what breaks
//! one, `server logic::water::Frost` for how the cold lays and thickens them
//! and `server logic::thin_ice` for where a body's weight comes down.

use super::*;
use crate::ui::keybinds::Action;
use primitive_shared::ice;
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

/// A basin dug into the field, the water level with the grass: `x` and `z`
/// ranges inclusive, `depth` cells of water ending at the surface cell
/// (`GROUND`), which is what a lake in a meadow is. The banks are the turf
/// round it.
fn dig_a_lake(s: &mut Scenario, xs: (i32, i32), zs: (i32, i32), depth: i32, surface: t::BlockId) {
    for z in zs.0..=zs.1 {
        let mut row = Vec::new();
        for x in xs.0..=xs.1 {
            for y in GROUND - depth + 1..GROUND {
                row.push(((x, y, z), t::BLOCK_WATER));
            }
            row.push(((x, GROUND, z), surface));
        }
        s.build(&row);
    }
}

/// How thick the ice is in a surface cell: nought for water, eight for a block.
fn thickness(s: &Scenario, x: i32, z: i32) -> u8 {
    s.block((x, GROUND, z)).and_then(ice::eighths).unwrap_or(0)
}

/// The climate that puts a place `margin` degrees under the freezing line at
/// the world's day now, at the test world's one latitude (a swing of one).
fn warmth_for_margin(s: &Scenario, margin: f32) -> f32 {
    primitive_shared::worldgen::CLIMATE_FREEZING + primitive_shared::season::snow_line_shift(s.server().world_days())
        - margin / primitive_shared::season::CLIMATE_SPAN_C
}

fn midwinter() -> f32 {
    (primitive_shared::season::MIDWINTER_DAY_OF_YEAR - primitive_shared::season::WORLD_OPENS_ON_DAY).floor() + 0.45
}

/// **A body on thin ice goes through it and on thick ice does not**, both
/// walked, with the server's own weighing and the anticheat on: a player
/// strolls out along a lane of quarter-block ice and into the water under
/// it, and along a lane of seven eighths and across. The break is heard (the
/// glass, once -- `IceCracked`, and not the block change a thaw would also
/// write), and the one who stood on it is in the water.
#[test]
fn a_player_walking_out_on_thin_ice_goes_through_it_and_on_thick_ice_does_not() {
    let mut s = Scenario::new();
    let (x0, z0) = FIELD;
    // Summer, so that nothing here is being thickened under the player: the
    // sheets are what they were laid as, give or take a thaw's eighth.
    let thin_lane = z0 - 4;
    let thick_lane = z0 + 4;
    s.stand_at(feet_on(x0 - 2, z0));
    s.face(0.0);
    s.seconds(0.4);
    dig_a_lake(&mut s, (x0 + 1, x0 + 14), (z0 - 6, z0 + 6), 3, t::BLOCK_WATER);
    // The lanes, laid over the water's surface: a quarter of a block, and
    // seven eighths of one. Between them the water is open.
    let mut sheets = Vec::new();
    for x in x0 + 1..=x0 + 14 {
        for dz in -1..=1 {
            sheets.push(((x, GROUND, thin_lane + dz), ice::sheet(2)));
            sheets.push(((x, GROUND, thick_lane + dz), ice::sheet(7)));
        }
    }
    for chunk in sheets.chunks(21) {
        s.build(chunk);
    }
    photograph_from(
        &mut s,
        DVec3::new((x0 + 6) as f64, (GROUND + 1) as f64, z0 as f64 + 0.5),
        DVec3::new((x0 - 3) as f64, (GROUND + 4) as f64, z0 as f64 + 0.5),
        "ice_walk_1_the_lanes",
    );

    // ---- the thin lane ----
    s.stand_at(feet_on(x0, thin_lane));
    s.face(0.0);
    s.hold(Action::Forward);
    let through = s.until(8.0, |s| s.player.in_water);
    s.release(Action::Forward);
    let feet = s.feet();
    assert!(through, "a quarter of a block of ice carried the walker: feet at {feet:?}");
    assert!(feet.x > f64::from(x0) + 1.0, "the walker went into the water on the bank: {feet:?}");
    s.seconds(0.6);
    s.shot("ice_walk_2_through_the_thin_sheet");
    assert!(
        s.heard_any(|m| matches!(m, primitive_shared::protocol::ServerMessage::IceCracked { .. })),
        "the break was not announced to the client"
    );
    assert!(
        s.sounds().contains(&crate::audio::Sfx::Material(crate::audio::Impact::Break, crate::audio::Material::Glass)),
        "the glass did not break: {:?}",
        s.sounds()
    );
    let hole = (cell_of(feet).0, GROUND, cell_of(feet).2);
    assert!(
        t::is_liquid(s.block(hole).unwrap_or(t::BLOCK_AIR)),
        "the cell the walker went through is {:?}, not water",
        s.block(hole)
    );
    assert!(s.feet().y < (GROUND + 1) as f64 - 0.1, "the walker did not go below where the ice was: {:?}", s.feet());

    // ---- the thick lane ----
    s.stand_at(feet_on(x0, thick_lane));
    s.face(0.0);
    s.hold(Action::Forward);
    let across = s.until(10.0, |s| s.feet().x > f64::from(x0) + 11.0 || s.player.in_water);
    s.release(Action::Forward);
    s.seconds(0.4);
    let feet = s.feet();
    s.shot("ice_walk_3_across_the_thick_sheet");
    assert!(across && !s.player.in_water, "seven eighths of ice let the walker through: feet at {feet:?}");
    assert!((feet.y - (GROUND + 1) as f64).abs() < 0.06, "the walker stood at {:.3} on a sheet whose top is {}", feet.y, GROUND + 1);
    for x in x0 + 1..=x0 + 14 {
        assert!(
            thickness(&s, x, thick_lane) >= 5,
            "the sheet at {x} is {} eighths: a walker broke it",
            thickness(&s, x, thick_lane)
        );
    }
    no_corrections(&s);
}

/// **A fall breaks what a stand does not**: the same quarter of a block of
/// ice more than a walker needs, dropped onto from three blocks, goes through
/// at five eighths and not at seven.
#[test]
fn a_drop_from_three_blocks_breaks_five_eighths_of_ice_and_not_seven() {
    let mut s = Scenario::new();
    let (x0, z0) = FIELD;
    s.stand_at(feet_on(x0 - 2, z0));
    s.seconds(0.4);
    dig_a_lake(&mut s, (x0 + 1, x0 + 14), (z0 - 6, z0 + 6), 3, t::BLOCK_WATER);
    let mut sheets = Vec::new();
    for x in x0 + 3..=x0 + 5 {
        for z in z0 - 5..=z0 - 3 {
            sheets.push(((x, GROUND, z), ice::sheet(5)));
        }
        for z in z0 + 3..=z0 + 5 {
            sheets.push(((x, GROUND, z), ice::sheet(7)));
        }
    }
    s.build(&sheets[..9]);
    s.build(&sheets[9..]);

    // Standing on five eighths is no trouble: a walker is 70 kilograms and
    // the sheet carries 225.
    s.stand_at((f64::from(x0 + 4) + 0.5, (GROUND + 1) as f64, f64::from(z0 - 4) + 0.5));
    s.seconds(2.0);
    assert!(s.player.grounded && !s.player.in_water, "five eighths did not carry a person standing: {:?}", s.feet());
    assert_eq!(thickness(&s, x0 + 4, z0 - 4), 5);

    // From three blocks up: 70 x 5.5 = 385 kilograms. Seven eighths carries
    // 441, five carries 225.
    for (lane, label, should_break) in [(z0 + 4, "seven", false), (z0 - 4, "five", true)] {
        let cell = (x0 + 4, GROUND, lane);
        s.stand_at((f64::from(x0 + 4) + 0.5, (GROUND + 4) as f64, f64::from(lane) + 0.5));
        let landed = s.until(4.0, |s| s.player.grounded || s.player.in_water);
        s.seconds(0.8);
        assert!(landed, "the player never came down onto the {label}-eighth sheet");
        let after = s.block(cell).unwrap_or(t::BLOCK_AIR);
        if should_break {
            assert!(t::is_liquid(after), "{label} eighths of ice held under a drop of three blocks: {after:?}");
            assert!(s.player.in_water, "the player is not in the water they broke through to: {:?}", s.feet());
        } else {
            assert_eq!(ice::eighths(after), Some(7), "seven eighths of ice broke under a drop of three blocks: {after:?}");
            assert!(!s.player.in_water);
        }
    }
}

/// Which of the frozen cells of the pond are joined to the bank through ice:
/// every one of them, in a pond that froze as a patch and not as freckles.
fn all_joined_to_the_bank(frozen: &[(i32, i32)], is_bank: impl Fn(i32, i32) -> bool) -> bool {
    let mut reached: Vec<(i32, i32)> = frozen.iter().copied().filter(|&(x, z)| (-1..=1).any(|dx| (-1..=1).any(|dz| is_bank(x + dx, z + dz)))).collect();
    let mut i = 0;
    while i < reached.len() {
        let (x, z) = reached[i];
        i += 1;
        for &other in frozen {
            if !reached.contains(&other) && (other.0 - x).abs() <= 2 && (other.1 - z).abs() <= 2 {
                reached.push(other);
            }
        }
    }
    reached.len() == frozen.len()
}

/// **A lake freezing, played over the minutes of a winter**: ice starts at
/// the bank and in the cold corner, grows out from itself in a patch that is
/// always joined to the shore, thickens an eighth at a time, and stays open
/// by a lit fire. The pictures are the first patch, the pond half closed and
/// the pond shut.
#[test]
fn a_lake_freezes_in_a_patch_from_its_bank_thickens_over_time_and_keeps_open_by_a_fire() {
    let mut s = Scenario::new();
    let (x0, z0) = FIELD;
    // Midwinter and a hard frost: seven degrees under the line.
    s.server().set_world_days(midwinter());
    s.server().hold_climate(Some((warmth_for_margin(&s, 7.0), 0.5)));
    s.server().console_command("/weather clear");
    let (xs, zs) = ((x0 + 3, x0 + 19), (z0 - 5, z0 + 5));
    s.stand_at(feet_on(x0, z0));
    s.face(0.0);
    s.seconds(0.4);
    dig_a_lake(&mut s, xs, zs, 2, t::BLOCK_WATER);
    // A fire on the bank at the east end, beside the water.
    let fire = (xs.1 + 1, GROUND + 1, z0);
    s.build(&[(fire, t::BLOCK_CAMPFIRE_LIT)]);
    assert_eq!(s.block(fire).map(t::block_kind), Some(t::BLOCK_CAMPFIRE_LIT));
    let is_bank = |x: i32, z: i32| x < xs.0 || x > xs.1 || z < zs.0 || z > zs.1;
    let pond: Vec<(i32, i32)> = (xs.0..=xs.1).flat_map(|x| (zs.0..=zs.1).map(move |z| (x, z))).collect();

    let sky = DVec3::new(((xs.0 + xs.1) / 2) as f64 + 0.5, (GROUND + 15) as f64, z0 as f64 + 0.5);
    let centre = DVec3::new(sky.x, GROUND as f64 + 1.0, z0 as f64 + 0.5);
    let (mut first_frozen, mut seen_patch, mut shots, mut relit) = (None, false, 0, 0);
    let mut mean_at = Vec::new();
    for minute in 1..=16 {
        s.seconds(15.0);
        // A campfire burns down in four minutes; the player feeds it. Lit
        // again whenever it has gone out, so the fire is there for the whole
        // winter.
        if s.block(fire).map(t::block_kind) != Some(t::BLOCK_CAMPFIRE_LIT) {
            s.build(&[(fire, t::BLOCK_CAMPFIRE_LIT)]);
            relit += 1;
        }
        let frozen: Vec<(i32, i32)> = pond.iter().copied().filter(|&(x, z)| thickness(&s, x, z) > 0).collect();
        let mean = pond.iter().map(|&(x, z)| f32::from(thickness(&s, x, z))).sum::<f32>() / pond.len() as f32;
        mean_at.push(mean);
        println!("[ice patch] t={:>3}s frozen {:>3}/{} mean {:.2} eighths", minute * 15, frozen.len(), pond.len(), mean);
        if !frozen.is_empty() {
            first_frozen.get_or_insert(minute);
            assert!(
                all_joined_to_the_bank(&frozen, is_bank),
                "at {}s some of the {} frozen cells are not joined to the bank through ice",
                minute * 15,
                frozen.len()
            );
            seen_patch |= frozen.len() > 12;
            if shots < 3 && (frozen.len() > 12 && shots == 0 || mean > 3.0 && shots == 1 || mean > 6.0 && shots == 2) {
                shots += 1;
                photograph_from(&mut s, centre, sky + DVec3::new(0.0, 0.0, -6.0), &format!("ice_patch_{shots}_from_above"));
            }
        }
        if mean >= 7.9 {
            break;
        }
    }
    assert!(first_frozen.is_some(), "a hard frost froze nothing in four minutes");
    assert!(seen_patch, "the ice was never more than a dozen cells at once");
    assert!(mean_at.windows(2).all(|w| w[1] >= w[0] - 0.05), "the ice thinned in a frost: {mean_at:?}");
    assert!(mean_at.last().copied().unwrap_or(0.0) > 3.0, "the ice never thickened past three eighths: {mean_at:?}");

    // The fire, kept burning (a campfire burns down in four minutes and was lit again when it had), and the water
    // beside it thinner than the water the same distance from the other bank.
    println!("[ice patch] the fire was lit again {relit} time(s)");
    let near_fire = (thickness(&s, xs.1, z0) + thickness(&s, xs.1, z0 - 1) + thickness(&s, xs.1, z0 + 1)) as f32 / 3.0;
    let far_end = (thickness(&s, xs.0, z0) + thickness(&s, xs.0, z0 - 1) + thickness(&s, xs.0, z0 + 1)) as f32 / 3.0;
    println!("[ice patch] beside the fire {near_fire:.2}, at the far end {far_end:.2}");
    assert!(near_fire < far_end, "the water beside the fire ({near_fire}) froze as thick as the far end ({far_end})");
    photograph_from(
        &mut s,
        DVec3::new(f64::from(xs.1), GROUND as f64 + 1.0, z0 as f64 + 0.5),
        DVec3::new(f64::from(xs.1) - 7.0, (GROUND + 4) as f64, z0 as f64 + 6.0),
        "ice_patch_4_the_fire_keeps_its_corner_open",
    );
}

/// **A sheet in a picture**: a lake with water, a quarter of a block of ice,
/// half a block and a whole one side by side, from the bank and from over
/// the water. What the frames show is the thing: a sheet hung from the top
/// of its cell, water under it, and the lid of a block flush with its top.
#[test]
fn sheets_of_every_thickness_are_drawn_at_their_thickness_beside_open_water_and_a_block() {
    let mut s = Scenario::new();
    let (x0, z0) = FIELD;
    s.stand_at(feet_on(x0, z0));
    s.face(0.0);
    s.seconds(0.4);
    dig_a_lake(&mut s, (x0 + 3, x0 + 20), (z0 - 4, z0 + 4), 3, t::BLOCK_WATER);
    // A row of cells across the lake, west to east: water, 1, 2, 4, 6, 7 and
    // a block of ice.
    let mut cells = Vec::new();
    for (i, thick) in [0u8, 1, 2, 4, 6, 7, 8].into_iter().enumerate() {
        for dz in -1..=1 {
            let x = x0 + 5 + 2 * i as i32;
            for dx in 0..2 {
                let block = if thick == 0 { t::BLOCK_WATER } else { ice::sheet(thick) };
                cells.push(((x + dx, GROUND, z0 + dz), block));
            }
        }
    }
    for chunk in cells.chunks(14) {
        s.build(chunk);
    }
    let at = DVec3::new((x0 + 12) as f64, GROUND as f64 + 1.0, z0 as f64 + 0.5);
    photograph_from(&mut s, at, DVec3::new((x0 + 4) as f64, (GROUND + 3) as f64, z0 as f64 + 5.0), "ice_sheets_1_from_the_bank");
    photograph_from(&mut s, at, DVec3::new((x0 + 12) as f64, (GROUND + 7) as f64, z0 as f64 + 8.0), "ice_sheets_2_from_above");
    photograph_from(&mut s, DVec3::new((x0 + 11) as f64, GROUND as f64 + 1.0, z0 as f64 + 1.5), DVec3::new((x0 + 9) as f64, GROUND as f64 + 1.4, z0 as f64 + 3.2), "ice_sheets_3_close");
    // The drawing: the top of every sheet is the top of its cell, and its
    // sides reach down by its thickness and no further. Read off the mesh the
    // real mesher built (`Scenario::drawn_bounds` leaves out whatever lies on a
    // cell's boundary, which is the whole of a shape hung from the top).
    for (i, thick) in [1u8, 2, 4, 6, 7].into_iter().enumerate() {
        let x = x0 + 7 + 2 * i as i32;
        // The chunk this cell is in: the row crosses a chunk boundary.
        let pos = ChunkPos::from_world(x, z0);
        let mesh = s.mesh(pos);
        let origin = [pos.x as f32 * 16.0, 0.0, pos.z as f32 * 16.0];
        let (mut top, mut side_low) = (f32::MIN, f32::MAX);
        for tri in mesh.indices[..mesh.sprite_end as usize].chunks(3) {
            let c: Vec<[f32; 3]> = tri
                .iter()
                .map(|&k| {
                    let v = mesh.vertices[k as usize].position;
                    [v[0] + origin[0], v[1] + origin[1], v[2] + origin[2]]
                })
                .collect();
            // Within the sheet's cell and nowhere else: a column of it, in the
            // middle row of the lake so the faces of its neighbours in z are not
            // counted.
            if !c.iter().all(|p| p[0] >= x as f32 - 0.01 && p[0] <= (x + 1) as f32 + 0.01 && p[2] >= z0 as f32 - 0.01 && p[2] <= (z0 + 1) as f32 + 0.01 && p[1] > GROUND as f32 - 0.01 && p[1] <= (GROUND + 1) as f32 + 0.01) {
                continue;
            }
            let flat = c.iter().all(|p| (p[1] - c[0][1]).abs() < 1e-4);
            if flat {
                top = top.max(c[0][1]);
            } else {
                for p in &c {
                    side_low = side_low.min(p[1]);
                }
            }
        }
        let want = f32::from(thick) / 8.0;
        println!("[ice sheets] {thick} eighths: top {:.3}, sides down to {:.3} of the cell", top - GROUND as f32, side_low - GROUND as f32);
        assert!((top - (GROUND + 1) as f32).abs() < 0.01, "the top of a {thick}-eighth sheet is at {top} and not the top of its cell");
        assert!(
            ((GROUND + 1) as f32 - side_low - want).abs() < 0.02,
            "a {thick}-eighth sheet is drawn {:.3} thick and not {want}",
            (GROUND + 1) as f32 - side_low
        );
    }
}
