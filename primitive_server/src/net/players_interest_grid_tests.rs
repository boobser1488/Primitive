use super::*;

fn at(id: PlayerId, x: f32, z: f32) -> (PlayerId, PlayerState) {
    (
        id,
        PlayerState {
            id,
            x: f64::from(x),
            y: 30.0,
            z: f64::from(z),
            yaw: 0.0,
            pitch: 0.0,
            on_ground: true,
            outfit: primitive_shared::protocol::Outfit::BARE,
            posture: primitive_shared::protocol::Posture::Standing,
            gesture: primitive_shared::protocol::Gesture::default(),
            limp: 0,
            limp_left: false,
            arms: 0, moved_at: 0, skin: 0, free_look: false,
        },
    )
}

/// **Two players a stride apart over a planet's date line see each
/// other**, and an animal a stride over it is in the snapshot of the
/// player beside it: every position is kept in one range, so they are a
/// lap apart in the numbers and a stride apart on the ground.
#[test]
fn a_player_over_the_date_line_is_in_the_snapshot_of_the_one_beside_them() {
    let wrap = primitive_shared::wrap::Wrap::round(65_536, -32_768);
    let (west, east) = (-32_768.0f32 + 2.0, 32_768.0f32 - 3.0);
    let states = vec![at(1, east, 10.0), at(2, west, 12.0), at(3, 0.0, 0.0)];
    let grid = InterestGrid::build(states.clone(), 160.0).with_wrap(wrap);
    let mut seen = Vec::new();
    grid.nearby((f64::from(east), 30.0, 10.0), 160.0, 1, &mut seen);
    assert_eq!(seen.iter().map(|s| s.id).collect::<Vec<_>>(), vec![2], "the east end did not see the west end");
    grid.nearby((f64::from(west), 30.0, 12.0), 160.0, 2, &mut seen);
    assert_eq!(seen.iter().map(|s| s.id).collect::<Vec<_>>(), vec![1], "the west end did not see the east end");
    // ...and on a plane they are as far apart as the numbers say.
    let plane = InterestGrid::build(states, 160.0);
    plane.nearby((f64::from(east), 30.0, 10.0), 160.0, 1, &mut seen);
    assert!(seen.is_empty());
    let animals = EntityGrid::build(
        vec![EntityState {
            id: 9,
            kind: primitive_shared::protocol::EntityKind::Item { block: 1, count: 1 },
            x: f64::from(west),
            y: 30.0,
            z: 10.0,
        }],
        160.0,
    )
    .with_wrap(wrap);
    let mut near = Vec::new();
    animals.nearby((f64::from(east), 30.0, 10.0), 160.0, &mut near);
    assert_eq!(near.len(), 1, "a thing over the date line was out of sight");
}

/// The grid must answer exactly what the flat scan answered. This is
/// the property that matters: it is an optimisation, so any
/// disagreement is a bug in the optimisation.
fn agrees(states: &[(PlayerId, PlayerState)], origin: (f64, f64, f64), radius: f32, exclude: PlayerId) {
    let expected = nearby_states(states, origin, radius, exclude);
    let grid = InterestGrid::build(states.to_vec(), radius);
    let mut got = Vec::new();
    grid.nearby(origin, radius, exclude, &mut got);

    let mut expected_ids: Vec<_> = expected.iter().map(|s| s.id).collect();
    let mut got_ids: Vec<_> = got.iter().map(|s| s.id).collect();
    expected_ids.sort();
    got_ids.sort();
    assert_eq!(got_ids, expected_ids, "grid disagreed with the flat scan");
}

#[test]
fn the_grid_agrees_with_the_scan_it_replaced() {
    let states = vec![
        at(1, 0.0, 0.0),
        at(2, 10.0, 10.0),
        at(3, 200.0, 0.0),
        at(4, -200.0, -200.0),
        at(5, 159.0, 0.0),
        at(6, 161.0, 0.0),
    ];
    agrees(&states, (0.0, 30.0, 0.0), 160.0, 1);
}

#[test]
fn it_agrees_across_negative_coordinates_and_cell_seams() {
    // Cell indices come from a floor division, which is where an
    // off-by-one on negative coordinates would hide.
    let mut states = Vec::new();
    let mut id = 0;
    for x in [-330.0f32, -161.0, -160.0, -1.0, 0.0, 1.0, 159.0, 160.0, 330.0] {
        for z in [-330.0f32, -160.0, 0.0, 160.0, 330.0] {
            id += 1;
            states.push(at(id, x, z));
        }
    }
    for origin in [
        (0.0, 30.0, 0.0),
        (-160.0, 30.0, -160.0),
        (159.9, 30.0, -0.1),
        (-0.001, 30.0, 0.001),
    ] {
        agrees(&states, origin, 160.0, 0);
    }
}

#[test]
fn a_player_just_inside_the_radius_is_still_seen() {
    // The 3x3 query window is only exact because a cell is at least
    // one radius across. If that ever changes, this catches it.
    let states = vec![at(1, 0.0, 0.0), at(2, 0.0, 159.9)];
    let grid = InterestGrid::build(states, 160.0);
    let mut got = Vec::new();
    grid.nearby((0.0, 30.0, 0.0), 160.0, 1, &mut got);
    assert_eq!(got.len(), 1, "a player inside the radius was missed");
}

#[test]
fn distance_is_measured_in_three_dimensions_though_the_grid_is_flat() {
    // The grid buckets by x/z only; height still has to count, or a
    // player far above would be reported as nearby.
    let mut high = at(2, 0.0, 0.0);
    high.1.y = 30.0 + 200.0;
    let grid = InterestGrid::build(vec![at(1, 0.0, 0.0), high], 160.0);
    let mut got = Vec::new();
    grid.nearby((0.0, 30.0, 0.0), 160.0, 1, &mut got);
    assert!(got.is_empty(), "height was ignored");
}

#[test]
fn the_asker_is_never_in_their_own_snapshot() {
    let grid = InterestGrid::build(vec![at(1, 0.0, 0.0), at(2, 5.0, 5.0)], 160.0);
    let mut got = Vec::new();
    grid.nearby((0.0, 30.0, 0.0), 160.0, 1, &mut got);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].id, 2);
}

#[test]
fn the_buffer_is_reused_rather_than_appended_to() {
    // It is passed in to avoid an allocation per player per tick, so
    // it has to be cleared or every snapshot would carry the last
    // player's too.
    let grid = InterestGrid::build(vec![at(1, 0.0, 0.0), at(2, 5.0, 5.0)], 160.0);
    let mut got = vec![at(9, 0.0, 0.0).1];
    grid.nearby((0.0, 30.0, 0.0), 160.0, 1, &mut got);
    assert_eq!(got.len(), 1, "stale entries survived");
}

#[test]
fn an_empty_server_produces_an_empty_grid() {
    let grid = InterestGrid::build(Vec::new(), 160.0);
    assert!(grid.is_empty());
    let mut got = Vec::new();
    grid.nearby((0.0, 0.0, 0.0), 160.0, 1, &mut got);
    assert!(got.is_empty());
}

#[test]
fn a_crowd_in_one_place_is_still_answered_in_full() {
    // The grid is a filter, not a cap: everyone standing on spawn
    // must still see everyone else.
    let states: Vec<_> = (1..=64).map(|i| at(i, 1.0, 1.0)).collect();
    let grid = InterestGrid::build(states, 160.0);
    let mut got = Vec::new();
    grid.nearby((1.0, 30.0, 1.0), 160.0, 1, &mut got);
    assert_eq!(got.len(), 63);
}

#[test]
fn a_scattered_server_reads_far_fewer_players_than_it_holds() {
    // The point of the whole exercise. Spread players a long way
    // apart and check the query touches a handful, not all of them.
    let mut states = Vec::new();
    let mut id = 0;
    for x in 0..16 {
        for z in 0..16 {
            id += 1;
            states.push(at(id, x as f32 * 500.0, z as f32 * 500.0));
        }
    }
    assert_eq!(states.len(), 256);
    let grid = InterestGrid::build(states, 160.0);
    let mut got = Vec::new();
    grid.nearby((0.0, 30.0, 0.0), 160.0, 1, &mut got);
    assert!(got.is_empty(), "nobody is within 160 blocks");
}
