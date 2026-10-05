use super::*;

const LAP: i32 = 65_536;
const WEST: i32 = -32_768 - 2_048;

fn round() -> Wrap {
    Wrap::round(LAP, WEST)
}

#[test]
fn a_plane_answers_every_question_with_its_input() {
    let plane = Wrap::PLANE;
    assert_eq!(plane.wrap(1.0e9), 1.0e9);
    assert_eq!(plane.wrap_block(-77), -77);
    assert_eq!(plane.near(5.0, 1.0e7), 5.0);
    assert_eq!(plane.east_of(10.0, 3.0), -7.0);
}

#[test]
fn every_copy_of_a_column_wraps_to_the_one_in_the_range() {
    let w = round();
    for x in [WEST, WEST + 1, 0, 17, WEST + LAP - 1] {
        for laps in -3..=3 {
            let copy = x + laps * LAP;
            assert_eq!(w.wrap_block(copy), x, "{copy}");
            assert_eq!(w.wrap(f64::from(copy) + 0.25), f64::from(x) + 0.25, "{copy}");
        }
    }
    assert_eq!(w.wrap_chunk(WEST / 16 - 1), (WEST + LAP) / 16 - 1);
}

#[test]
fn the_copy_nearest_a_player_across_the_date_line_is_beside_them() {
    let w = round();
    let east_edge = f64::from(WEST + LAP) - 0.5;
    // A player just west of the date line, an animal just east of it.
    let animal = f64::from(WEST) + 1.5;
    assert!((w.near(animal, east_edge) - (east_edge + 2.0)).abs() < 1e-9);
    assert!((w.east_of(east_edge, animal) - 2.0).abs() < 1e-9);
    assert_eq!(w.near_block(WEST, WEST + LAP - 1), WEST + LAP);
    assert_eq!(w.near_chunk(WEST / 16, (WEST + LAP) / 16 - 1), (WEST + LAP) / 16);
    // A player a lap and more east of the range, as a client's walk can
    // leave it, still has the copy beside them.
    let far = east_edge + 3.0 * f64::from(LAP);
    assert!((w.near(animal, far) - (far + 2.0)).abs() < 1e-6);
}

#[test]
fn the_date_line_never_runs_through_a_chunk() {
    // Asked for a line seven blocks into a chunk, the range starts at
    // that chunk's west edge, and every column of every chunk wraps to
    // columns of one chunk.
    let w = Wrap::round(LAP, WEST + 7);
    assert_eq!(w.west(), WEST);
    for cx in [WEST / 16 - 1, WEST / 16, (WEST + LAP) / 16 - 1, (WEST + LAP) / 16] {
        let chunks: std::collections::HashSet<i32> =
            (0..16).map(|lx| w.wrap_block(cx * 16 + lx).div_euclid(16)).collect();
        assert_eq!(chunks.len(), 1, "chunk {cx} is cut by the line");
        assert_eq!(chunks.into_iter().next(), Some(w.wrap_chunk(cx)));
    }
}

#[test]
fn a_player_by_the_date_line_has_a_copy_beside_whatever_is_over_it() {
    let w = round();
    let east_edge = f64::from(WEST + LAP) - 3.0;
    let players = [(1u8, east_edge), (2u8, 0.0)];
    let with = w.with_copies_over_the_line(&players, 100.0, |p| p.1, |p, x| (p.0, x));
    assert_eq!(with.len(), 3, "{with:?}");
    // An animal two blocks over the line, at the west end of the range.
    let animal = f64::from(WEST) + 2.0;
    let nearest = with.iter().filter(|p| p.0 == 1).map(|p| (p.1 - animal).abs()).fold(f64::MAX, f64::min);
    assert!((nearest - 5.0).abs() < 1e-9, "the player's nearest copy is {nearest} from the animal");
    // Nobody near the line: the list itself, not a copy.
    let far = [(1u8, 0.0)];
    assert!(matches!(w.with_copies_over_the_line(&far, 100.0, |p| p.1, |p, x| (p.0, x)), std::borrow::Cow::Borrowed(_)));
    assert!(matches!(Wrap::PLANE.with_copies_over_the_line(&players, 100.0, |p| p.1, |p, x| (p.0, x)), std::borrow::Cow::Borrowed(_)));
}

#[test]
fn two_chunks_either_side_of_the_date_line_are_neighbours() {
    let w = round();
    let a = crate::types::ChunkPos::new((WEST + LAP) / 16 - 1, 5);
    let b = crate::types::ChunkPos::new(WEST / 16, 6);
    assert_eq!(w.chunk_distance(a, b), 1);
}
