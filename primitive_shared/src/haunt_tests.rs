use super::*;

/// Standing still for this long, in seconds.
fn stand(haunts: &mut Haunts, at: (f32, f32), minutes: f32) {
    haunts.visit(at.0, at.1, minutes * 60.0);
}

#[test]
fn a_place_somebody_keeps_coming_back_to_becomes_lived_in() {
    let mut haunts = Haunts::new();
    assert!(!haunts.is_lived_in(0.0, 0.0), "an empty map has a home in it");
    stand(&mut haunts, (2.0, 2.0), 4.0);
    assert!(haunts.is_lived_in(2.0, 2.0), "four minutes in one room is not living there");
    // ...and the rest of the world is not.
    assert!(!haunts.is_lived_in(200.0, 200.0));
}

#[test]
fn walking_through_somewhere_does_not_make_it_a_home() {
    let mut haunts = Haunts::new();
    // A hundred cells, two seconds each: an hour's walk in a straight
    // line.
    for step in 0..100 {
        haunts.visit((step * CELL) as f32 + 1.0, 0.0, 2.0);
    }
    assert!(
        haunts.lived_in().is_empty(),
        "a walk left {} homes behind it",
        haunts.lived_in().len()
    );
}

#[test]
fn a_camp_left_behind_is_forgotten_and_a_camp_slept_in_is_not() {
    let mut haunts = Haunts::new();
    stand(&mut haunts, (2.0, 2.0), 10.0);
    assert!(haunts.is_lived_in(2.0, 2.0));
    // A night out: gone from dusk to dawn, which is the case this
    // must *not* forget.
    haunts.decay(10.0 * 60.0);
    assert!(
        haunts.is_lived_in(2.0, 2.0),
        "a night's hunting cost the player their home"
    );
    // A week away, and it is somebody else's wood again.
    haunts.decay(7.0 * 24.0 * 60.0 * 60.0);
    assert!(!haunts.is_lived_in(2.0, 2.0), "the abandoned camp is still a home");
    assert!(haunts.is_empty(), "the cold cell is still taking up room");
}

#[test]
fn the_map_never_grows_past_its_cap_however_far_a_player_walks() {
    let mut haunts = Haunts::new();
    for step in 0..MAX_CELLS as i32 * 10 {
        haunts.visit((step * CELL) as f32, (step * CELL) as f32, 1.0);
        assert!(
            haunts.len() <= MAX_CELLS,
            "the map reached {} cells",
            haunts.len()
        );
    }
    assert_eq!(haunts.len(), MAX_CELLS);
}

#[test]
fn the_home_survives_a_long_walk_that_fills_the_map() {
    let mut haunts = Haunts::new();
    stand(&mut haunts, (2.0, 2.0), 20.0);
    // The cap is reached by walking, and what is dropped is always
    // the coldest -- so the one warm cell is the last thing to go.
    for step in 1..MAX_CELLS as i32 * 4 {
        haunts.visit((step * CELL) as f32, 0.0, 1.0);
    }
    assert!(
        haunts.is_lived_in(2.0, 2.0),
        "a long walk evicted the player's own house"
    );
}

#[test]
fn the_warmest_cell_is_the_one_most_lived_in_and_the_order_is_the_same_twice() {
    let mut haunts = Haunts::new();
    stand(&mut haunts, (2.0, 2.0), 4.0);
    stand(&mut haunts, (2.0 + CELL as f32, 2.0), 12.0);
    let hot = haunts.lived_in();
    assert_eq!(hot.len(), 2);
    assert_eq!(hot[0].0, cell_of(2.0 + CELL as f32, 2.0), "the corridor beat the kitchen");
    assert_eq!(haunts.lived_in(), hot, "two readings of one map disagreed");
}

#[test]
fn a_cell_is_the_same_cell_on_both_sides_of_the_origin() {
    // `div_euclid` and not `/`: integer division rounds toward zero,
    // so -1 and 1 would share a cell and a house built west of the
    // spawn would be half in the cell east of it.
    assert_ne!(cell_of(-1.0, 0.0), cell_of(1.0, 0.0));
    assert_eq!(cell_of(-1.0, 0.0), cell_of(-CELL as f32, 0.0));
    let cell = cell_of(-20.0, -20.0);
    let (x, z) = cell_centre(cell);
    assert_eq!(cell_of(x, z), cell, "a cell's middle is in another cell");
}

#[test]
fn the_memory_of_a_world_survives_being_written_down() {
    let mut haunts = Haunts::new();
    stand(&mut haunts, (2.0, 2.0), 10.0);
    let bytes = bincode::serialize(&haunts).expect("a map that will not save");
    let back: Haunts = bincode::deserialize(&bytes).expect("a map that will not load");
    assert!(back.is_lived_in(2.0, 2.0));
    assert_eq!(back.len(), haunts.len());
}
