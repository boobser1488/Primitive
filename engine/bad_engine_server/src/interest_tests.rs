//! The grid over a stand-in: things with a name and a place. The game's
//! players and entities, over the game's planets, are tested in the game.

use super::*;

fn thing(name: u32, x: f64, z: f64) -> (u32, At) {
    (name, (x, 30.0, z))
}

fn near(grid: &Grid<(u32, At)>, origin: At, radius: f32) -> Vec<u32> {
    let mut out = Vec::new();
    grid.each_near(origin, radius, |&(name, _)| out.push(name));
    out
}

/// The scan the grid replaced: every thing, tested.
fn scan(things: &[(u32, At)], origin: At, radius: f32) -> Vec<u32> {
    let mut out: Vec<u32> =
        things.iter().filter(|(_, at)| distance_sq(*at, origin) <= radius * radius).map(|&(name, _)| name).collect();
    out.sort_unstable();
    out
}

#[test]
fn the_grid_finds_what_a_scan_of_everything_finds() {
    let mut things = Vec::new();
    let mut seed = 0x2545_F491_4F6C_DD1Du64;
    for name in 0..400 {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let x = (seed % 2000) as f64 - 1000.0;
        let z = ((seed >> 20) % 2000) as f64 - 1000.0;
        things.push(thing(name, x, z));
    }
    let grid = Grid::build(things.clone(), 160.0, |&(_, at)| at);
    for origin in [(0.0, 30.0, 0.0), (-999.5, 30.0, 640.25), (159.9, 30.0, -160.1), (480.0, 30.0, 480.0)] {
        let mut found = near(&grid, origin, 160.0);
        found.sort_unstable();
        assert_eq!(found, scan(&things, origin, 160.0), "at {origin:?}");
    }
}

/// **A thing just inside the radius is found** though it sits two cells
/// away from the origin's cell along the diagonal of the 3x3 window's
/// edge: the window is exact only because a cell is at least the radius.
#[test]
fn a_thing_just_inside_the_radius_is_found_across_a_cell_seam() {
    let grid = Grid::build(vec![thing(1, 159.9, 0.0), thing(2, 160.1, 0.0)], 160.0, |&(_, at)| at);
    assert_eq!(near(&grid, (0.0, 30.0, 0.0), 160.0), vec![1]);
}

/// **Distance is measured in three dimensions though the grid is flat.**
#[test]
fn a_thing_straight_overhead_and_out_of_reach_is_not_found() {
    let grid = Grid::build(vec![(7u32, (0.0, 230.0, 0.0))], 160.0, |&(_, at)| at);
    assert!(near(&grid, (0.0, 30.0, 0.0), 160.0).is_empty());
}

/// **A stride over the date line is a stride**, on a world that closes:
/// the two are a lap apart in the numbers.
#[test]
fn a_thing_a_stride_over_the_date_line_is_found_on_a_closed_world() {
    let wrap = Wrap::round(65_536, -32_768);
    let things = vec![thing(1, 32_767.0, 0.0)];
    let plane = Grid::build(things.clone(), 160.0, |&(_, at)| at);
    assert!(near(&plane, (-32_767.0, 30.0, 0.0), 160.0).is_empty(), "a plane closed by itself");
    let closed = Grid::build(things, 160.0, |&(_, at)| at).with_wrap(wrap);
    assert_eq!(near(&closed, (-32_767.0, 30.0, 0.0), 160.0), vec![1]);
}

#[test]
fn an_empty_grid_finds_nothing_and_says_so() {
    let grid = Grid::build(Vec::<(u32, At)>::new(), 160.0, |&(_, at)| at);
    assert!(grid.is_empty());
    assert_eq!(grid.len(), 0);
    assert!(near(&grid, (0.0, 0.0, 0.0), 160.0).is_empty());
}
