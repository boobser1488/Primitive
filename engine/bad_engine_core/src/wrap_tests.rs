use super::*;

const LAP: i32 = 65_536;
const WEST: i32 = -32_768 - 2_048;

/// Any row: a cylinder reads none of them.
const ROW: Row = Row(3);

fn round() -> Wrap {
    Wrap::round(LAP, WEST)
}

/// A Small globe whose equator is at z nought.
fn globe() -> Wrap {
    Wrap::rings(LAP, WEST, 0)
}

/// The Earth-sized lap, `PlanetSize::Earth`'s.
const EARTH: i32 = 40_075_264;

#[test]
fn a_plane_answers_every_question_with_its_input() {
    let plane = Wrap::PLANE;
    assert_eq!(plane.wrap(1.0e9, ROW), 1.0e9);
    assert_eq!(plane.wrap_block(-77, ROW), -77);
    assert_eq!(plane.near(5.0, ROW, 1.0e7), 5.0);
    assert_eq!(plane.east_of(10.0, 3.0, ROW), -7.0);
    assert_eq!(plane.ring(ROW), None);
}

#[test]
fn every_copy_of_a_column_wraps_to_the_one_in_the_range() {
    let w = round();
    for x in [WEST, WEST + 1, 0, 17, WEST + LAP - 1] {
        for laps in -3..=3 {
            let copy = x + laps * LAP;
            assert_eq!(w.wrap_block(copy, ROW), x, "{copy}");
            assert_eq!(w.wrap(f64::from(copy) + 0.25, ROW), f64::from(x) + 0.25, "{copy}");
        }
    }
    assert_eq!(w.wrap_chunk(WEST / 16 - 1, ROW), (WEST + LAP) / 16 - 1);
}

#[test]
fn the_copy_nearest_a_player_across_the_date_line_is_beside_them() {
    let w = round();
    let east_edge = f64::from(WEST + LAP) - 0.5;
    // A player just west of the date line, an animal just east of it.
    let animal = f64::from(WEST) + 1.5;
    assert!((w.near(animal, ROW, east_edge) - (east_edge + 2.0)).abs() < 1e-9);
    assert!((w.east_of(east_edge, animal, ROW) - 2.0).abs() < 1e-9);
    assert_eq!(w.near_block(WEST, ROW, WEST + LAP - 1), WEST + LAP);
    assert_eq!(w.near_chunk(WEST / 16, ROW, (WEST + LAP) / 16 - 1), (WEST + LAP) / 16);
    // A player a lap and more east of the range, as a client's walk can
    // leave it, still has the copy beside them.
    let far = east_edge + 3.0 * f64::from(LAP);
    assert!((w.near(animal, ROW, far) - (far + 2.0)).abs() < 1e-6);
}

#[test]
fn the_date_line_never_runs_through_a_chunk() {
    // Asked for a line seven blocks into a chunk, the range starts at
    // that chunk's west edge, and every column of every chunk wraps to
    // columns of one chunk -- in every row of a globe as well.
    for w in [Wrap::round(LAP, WEST + 7), Wrap::rings(LAP, WEST + 7, 0)] {
        for row in [Row(0), Row(700), Row(-1_000), Row(5_000)] {
            assert_eq!(w.west(row), WEST);
            let ring = w.ring(row).expect("a planet");
            for cx in [WEST / 16 - 1, WEST / 16, (WEST + ring) / 16 - 1, (WEST + ring) / 16] {
                let chunks: std::collections::HashSet<i32> =
                    (0..16).map(|lx| w.wrap_block(cx * 16 + lx, row).div_euclid(16)).collect();
                assert_eq!(chunks.len(), 1, "chunk {cx} of {row:?} is cut by the line");
                assert_eq!(chunks.into_iter().next(), Some(w.wrap_chunk(cx, row)));
            }
        }
    }
}

#[test]
fn a_player_by_the_date_line_has_a_copy_beside_whatever_is_over_it() {
    let w = round();
    let east_edge = f64::from(WEST + LAP) - 3.0;
    let players = [(1u8, east_edge), (2u8, 0.0)];
    let at = |p: &(u8, f64)| (p.1, ROW);
    let with = w.with_copies_over_the_line(&players, 100.0, at, |p, x| (p.0, x));
    assert_eq!(with.len(), 3, "{with:?}");
    // An animal two blocks over the line, at the west end of the range.
    let animal = f64::from(WEST) + 2.0;
    let nearest = with.iter().filter(|p| p.0 == 1).map(|p| (p.1 - animal).abs()).fold(f64::MAX, f64::min);
    assert!((nearest - 5.0).abs() < 1e-9, "the player's nearest copy is {nearest} from the animal");
    // Nobody near the line: the list itself, not a copy.
    let far = [(1u8, 0.0)];
    assert!(matches!(w.with_copies_over_the_line(&far, 100.0, at, |p, x| (p.0, x)), std::borrow::Cow::Borrowed(_)));
    assert!(matches!(Wrap::PLANE.with_copies_over_the_line(&players, 100.0, at, |p, x| (p.0, x)), std::borrow::Cow::Borrowed(_)));
}

#[test]
fn a_player_by_the_date_line_of_a_short_ring_is_copied_by_that_rings_lap() {
    // On a globe the east end of the range is a ring of the player's own
    // row east of the line: a player there far north is near the line,
    // though they are nowhere near the equator's end of it.
    let w = globe();
    let row = Row(900);
    let ring = w.ring(row).expect("a planet");
    assert!(ring < LAP / 2, "row 900 of a Small globe is {ring} round");
    let player = f64::from(WEST + ring) - 3.0;
    let players = [player];
    let with = w.with_copies_over_the_line(&players, 100.0, |p| (*p, row), |_, x| x);
    assert_eq!(&with[..], &[player, player - f64::from(ring)]);
}

#[test]
fn two_chunks_either_side_of_the_date_line_are_neighbours() {
    let w = round();
    let a = crate::ChunkPos::new((WEST + LAP) / 16 - 1, 5);
    let b = crate::ChunkPos::new(WEST / 16, 6);
    assert_eq!(w.chunk_distance(a, b), 1);
}

// ---------------------------------------------------------------------
// Rings (`docs/world/sphere_plan.md`, step 1)
// ---------------------------------------------------------------------

#[test]
fn a_ring_is_as_long_as_its_parallel_to_a_chunk() {
    // Against the platform's own cosine -- which is allowed here, in a test
    // that asks only whether the series is the cosine, and not whether two
    // machines agree on it (`a_rings_length_is_the_same_number_on_every_target`).
    for lap in [LAP, 524_288, 4_194_304, EARTH] {
        let w = Wrap::rings(lap, 0, 0);
        let quarter = lap / 4 / 16;
        let step = (quarter / 2_000).max(1);
        for cz in (-quarter..quarter).step_by(step as usize) {
            let ring = w.ring(Row(cz)).expect("a planet");
            let middle = f64::from(cz) * 16.0 + 8.0;
            let parallel = f64::from(lap) * (middle / f64::from(lap) * std::f64::consts::TAU).cos();
            if parallel > f64::from(P_MIN) {
                assert!(
                    (f64::from(ring) - parallel).abs() <= 8.0 + 1e-6,
                    "row {cz} of a {lap} lap: a ring of {ring} round a parallel of {parallel:.1}"
                );
            }
        }
    }
}

#[test]
fn the_rings_shrink_toward_both_poles_and_never_below_the_least_ring() {
    for lap in [LAP, 524_288] {
        let w = Wrap::rings(lap, WEST, 0);
        let quarter = lap / 4 / 16;
        assert_eq!(w.ring(Row(0)), Some(lap), "the equator's row is not the equator");
        let mut last = lap;
        // Out to well past the pole: a cylinder's meridian ends there, and a
        // row beyond it is the cap's and still a ring.
        for cz in 0..quarter + 64 {
            let (north, south) = (w.ring(Row(cz)).unwrap(), w.ring(Row(-1 - cz)).unwrap());
            assert_eq!(north, south, "rows {cz} and {} are not one parallel's two sides", -1 - cz);
            assert!(north <= last, "row {cz} is longer than the row before it ({north} > {last})");
            assert!(north >= P_MIN, "row {cz} is {north} round, under the least ring");
            assert_eq!(north % 16, 0, "row {cz} is not whole chunks round");
            last = north;
        }
        assert_eq!(last, P_MIN, "the pole's row is not the least ring");
        // The least ring is reached a little before the pole and not at
        // the equator's end: a tube, not a band.
        let first_least = (0..quarter).find(|&cz| w.ring(Row(cz)) == Some(P_MIN)).unwrap();
        assert!(first_least > quarter * 9 / 10, "the tube starts at row {first_least} of {quarter}");
    }
    // On a Small planet the tube is the last 652 blocks or so round the
    // pole, as the plan says: forty-one rows, 656 blocks, once the rings
    // are rounded to a chunk.
    let w = globe();
    let quarter = LAP / 4 / 16;
    let tube = (0..quarter).filter(|&cz| w.ring(Row(cz)) == Some(P_MIN)).count();
    assert_eq!(tube, 41, "the polar tube on a Small planet is {tube} rows deep");
}

#[test]
fn a_rings_length_is_the_same_number_on_every_target() {
    // Worked out apart from this code -- the same series and the same
    // operations in another language's IEEE doubles -- and written down.
    // A machine whose arithmetic gave any other number would keep its
    // chunks in another place than its neighbour, so these are not
    // tolerances: they are the numbers.
    let pinned: [(i32, i32, i32); 10] = [
        (LAP, 341, 56_752),
        (LAP, 512, 46_304),
        (LAP, 682, 32_784),
        (LAP, 921, 10_256),
        (LAP, 983, P_MIN),
        (524_288, 7_372, 82_048),
        (4_194_304, 43_690, 2_097_168),
        (EARTH, 208_725, 34_706_192),
        (EARTH, 417_450, 20_037_648),
        (EARTH, 563_558, 6_269_136),
    ];
    for (lap, cz, ring) in pinned {
        let w = Wrap::rings(lap, 0, 0);
        assert_eq!(w.ring(Row(cz)), Some(ring), "row {cz} of a {lap} lap");
        assert_eq!(w.ring(Row(-1 - cz)), Some(ring), "row {} of a {lap} lap", -1 - cz);
        assert_eq!(ring_blocks(lap, f64::from(cz) * 16.0 + 8.0), ring);
    }
    // The equator moved: the same parallel, the same ring, whatever block
    // z the world counts it from.
    assert_eq!(Wrap::rings(LAP, 0, 4_096).ring(Row(341 + 256)), Some(56_752));
}

/// **A row's ring is its parallel rounded to a chunk** (`parallel_blocks`,
/// the length a globe's longitude is read by): the two never part by more
/// than half a chunk at a row's middle, and the parallel itself changes by
/// a few blocks from one row of blocks to the next -- never by the chunk or
/// more that the ring jumps at a chunk row's edge, which is what drew a far
/// coast as a staircase.
#[test]
fn a_rows_ring_is_its_smooth_parallel_rounded_to_a_chunk() {
    for lap in [LAP, 524_288, 40_075_008] {
        for cz in (0..lap / 64).step_by(37) {
            let middle = f64::from(cz) * 16.0 + 8.0;
            let ring = f64::from(ring_blocks(lap, middle));
            let parallel = parallel_blocks(lap, middle);
            assert!((ring - parallel).abs() <= 8.0, "row {cz} of a {lap} lap: ring {ring}, parallel {parallel}");
            assert_eq!(parallel_blocks(lap, -middle), parallel);
            let step = (parallel_blocks(lap, middle + 1.0) - parallel).abs();
            assert!(step <= std::f64::consts::TAU + 1e-9, "row {cz} of a {lap} lap: {step} blocks between two block rows");
        }
    }
    assert_eq!(parallel_blocks(LAP, 0.0), f64::from(LAP));
    assert_eq!(parallel_blocks(LAP, f64::from(LAP) / 4.0), f64::from(P_MIN));
}

/// **A world's globe keeps every row's x in the ring centred on home**
/// (`Wrap::rings_about_home`): home is inside every row's range with half a
/// ring either side of it, to the chunk, and the range begins on a chunk
/// edge -- so a landing half a lap from the old fixed line is no longer
/// outside the range of a row whose ring is half the lap.
#[test]
fn a_globes_every_row_is_kept_in_the_ring_centred_on_home() {
    let home = 5_000;
    let w = Wrap::rings_about_home(LAP, home, 0);
    let quarter = LAP / 4 / 16;
    for cz in (-quarter - 8..quarter + 8).step_by(29) {
        let row = Row(cz);
        let ring = w.ring(row).expect("a planet");
        let west = w.west(row);
        assert_eq!(west.rem_euclid(16), 0, "{row:?}: the range begins in a chunk");
        assert!(home - west >= ring / 2 && home - west < ring / 2 + 16, "{row:?}: home {home} is not in the middle of {west}..+{ring}");
        for x in [home, home - ring / 2 + 16, home + ring / 2 - 16] {
            assert_eq!(w.wrap_block(x, row), x, "{row:?}: {x} near home is moved");
            assert_eq!(w.wrap_block(x + 3 * ring, row), x, "{row:?}: {x} three rings round is not {x}");
        }
    }
}

#[test]
fn a_block_and_the_same_block_a_ring_over_are_one_block_in_every_row() {
    let w = globe();
    let quarter = LAP / 4 / 16;
    for cz in (-quarter - 8..quarter + 8).step_by(37) {
        let row = Row(cz);
        let ring = w.ring(row).expect("a planet");
        for x in [WEST, WEST + 1, -5, 0, 1_234, WEST + ring - 1] {
            for laps in -2..=2 {
                let copy = x + laps * ring;
                assert_eq!(w.wrap_block(copy, row), w.wrap_block(x, row), "{copy} in row {cz}");
                let (a, b) = (w.wrap(f64::from(copy) + 0.5, row), w.wrap(f64::from(x) + 0.5, row));
                assert_eq!(a, b, "{copy}.5 in row {cz}");
                assert_eq!(w.near_block(copy, row, x), x, "{copy} near {x} in row {cz}");
            }
            let cx = x.div_euclid(16);
            assert_eq!(w.wrap_chunk(cx + ring / 16, row), w.wrap_chunk(cx, row), "chunk {cx} in row {cz}");
            // Kept in the range of its own row.
            let kept = w.wrap_block(x + 7 * ring, row);
            assert!((WEST..WEST + ring).contains(&kept), "{kept} is outside row {cz}'s range");
        }
    }
    // And a lap of *another* row is not a lap of this one: the row is read.
    let (equator, north) = (Row(0), Row(682));
    assert_eq!(w.wrap_block(100 + LAP, equator), 100);
    assert_ne!(w.wrap_block(100 + LAP, north), 100);
}

/// The wrapping as it was written before rows had rings, kept here word for
/// word against `a_plane_and_a_cylinder_wrap_exactly_as_they_did`.
mod before_rings {
    pub fn wrap(lap: Option<f64>, west: i32, x: f64) -> f64 {
        match lap {
            Some(lap) => {
                let west = f64::from(west);
                (x - west).rem_euclid(lap) + west
            }
            None => x,
        }
    }
    pub fn wrap_block(lap: Option<i32>, west: i32, x: i32) -> i32 {
        match lap {
            Some(blocks) => {
                let west = i64::from(west);
                ((i64::from(x) - west).rem_euclid(i64::from(blocks)) + west) as i32
            }
            None => x,
        }
    }
    pub fn wrap_chunk(lap: Option<i32>, west: i32, cx: i32) -> i32 {
        match lap {
            Some(blocks) => {
                let (west, round) = (i64::from(west.div_euclid(16)), i64::from(blocks / 16));
                ((i64::from(cx) - west).rem_euclid(round) + west) as i32
            }
            None => cx,
        }
    }
    pub fn near(lap: Option<f64>, x: f64, to: f64) -> f64 {
        match lap {
            Some(lap) => x + ((to - x) / lap).round() * lap,
            None => x,
        }
    }
    pub fn near_block(lap: Option<i32>, x: i32, to: i32) -> i32 {
        match lap {
            Some(lap) => {
                let lap = i64::from(lap);
                let (x, to) = (i64::from(x), i64::from(to));
                (x + (to - x + lap / 2).div_euclid(lap) * lap) as i32
            }
            None => x,
        }
    }
    pub fn near_chunk(lap: Option<i32>, cx: i32, to: i32) -> i32 {
        match lap {
            Some(lap) => {
                let round = i64::from(lap / 16);
                let (cx, to) = (i64::from(cx), i64::from(to));
                (cx + (to - cx + round / 2).div_euclid(round) * round) as i32
            }
            None => cx,
        }
    }
}

#[test]
fn a_plane_and_a_cylinder_wrap_exactly_as_they_did() {
    // Every cylinder size, a plane, and inputs from either side of the
    // range to a few laps out; compared bit for bit, not to a tolerance,
    // because a cylinder world that moved one position by one ulp is a world
    // whose saves and wire bytes are not what they were.
    let mut cases = vec![(Wrap::PLANE, None)];
    for lap in [LAP, 524_288, 4_194_304, EARTH] {
        cases.push((Wrap::round(lap, -lap / 2 + 7), Some(lap)));
    }
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for (w, lap) in cases {
        let west = w.west(ROW);
        let flap = lap.map(f64::from);
        for _ in 0..20_000 {
            let span = f64::from(lap.unwrap_or(1 << 20)) * 4.0;
            let x = (next() as f64 / u64::MAX as f64 - 0.5) * span;
            let to = (next() as f64 / u64::MAX as f64 - 0.5) * span;
            let row = Row((next() % 100_000) as i32 - 50_000);
            let (bx, bto) = (x.floor() as i32, to.floor() as i32);
            let (cx, cto) = (bx.div_euclid(16), bto.div_euclid(16));
            assert_eq!(w.wrap(x, row).to_bits(), before_rings::wrap(flap, west, x).to_bits(), "{x}");
            assert_eq!(w.near(x, row, to).to_bits(), before_rings::near(flap, x, to).to_bits(), "{x} near {to}");
            assert_eq!(w.east_of(to, x, row).to_bits(), (before_rings::near(flap, x, to) - to).to_bits());
            assert_eq!(w.wrap_block(bx, row), before_rings::wrap_block(lap, west, bx));
            assert_eq!(w.wrap_chunk(cx, row), before_rings::wrap_chunk(lap, west, cx));
            assert_eq!(w.near_block(bx, row, bto), before_rings::near_block(lap, bx, bto));
            assert_eq!(w.near_chunk(cx, row, cto), before_rings::near_chunk(lap, cx, cto));
            assert_eq!(w.ring(row), lap);
        }
        assert_eq!(w.circumference(), lap);
        assert!(!w.is_globe());
    }
}

/// **Two positions in different rows by the range's edge are as far apart
/// as they are** (`Wrap::kept_east_of`, `Wrap::beside`): a body walked east
/// past the end of a short ring is kept a ring west, and its next step,
/// north into a longer ring, is kept where it was walked. The two are a
/// stride apart, not the two rings' difference -- and a cylinder measures
/// exactly as it did.
#[test]
fn two_positions_in_different_rows_by_the_range_edge_are_as_far_apart_as_they_are() {
    let w = Wrap::rings_about_home(65_536, 0, 0);
    // Rows north of the equator, each pair a short ring north of a longer.
    let mut checked = 0;
    for r in -700..-100 {
        let (short, long) = (Row(r), Row(r + 1));
        let (a, b) = (w.ring(short).unwrap(), w.ring(long).unwrap());
        if a >= b {
            continue;
        }
        // Walked to three short of the long ring's east end: past the short
        // ring's, so kept a ring west there, and inside the long one.
        let walked = f64::from(w.west(long) + b) - 3.0;
        if walked < f64::from(w.west(short) + a) {
            // The two ends a chunk apart or less: no ground between them.
            continue;
        }
        let from = w.wrap(walked, short);
        let to = w.wrap(walked + 0.25, long);
        assert!((from - walked).abs() > 1.0 && (to - walked - 0.25).abs() < 1e-9, "row {r}: walked {walked} kept {from} and {to}");
        let east = w.kept_east_of(from, short, to, long);
        assert!((east - 0.25).abs() < 1e-9, "row {r}: a quarter-block step north measured {east} (rings {a} and {b})");
        let back = w.kept_east_of(to, long, from, short);
        assert!((back + 0.25).abs() < 1e-9, "row {r}: the step back measured {back}");
        let moved = w.beside((from, 0.0, f64::from(r) * 16.0 + 8.0), (to, 0.0, f64::from(r + 1) * 16.0 + 8.0));
        assert!((moved.0 - (to - 0.25)).abs() < 1e-9, "row {r}: beside put it at {} for {to}", moved.0);
        checked += 1;
    }
    assert!(checked > 20, "only {checked} pairs of rows of different rings");
    // A cylinder is untouched.
    let c = Wrap::round(65_536, -32_768);
    for (from, to) in [(32_000.0, -32_700.0), (-5.0, 7.5), (32_767.0, -32_768.0)] {
        assert_eq!(c.kept_east_of(from, Row(4), to, Row(9)).to_bits(), c.east_of(from, to, Row(9)).to_bits());
        let p = (to, 1.0, 9.0 * 16.0);
        assert_eq!(c.beside(p, (from, 0.0, 64.0)).0.to_bits(), c.near(to, Row(9), from).to_bits());
    }
}

/// **A chunk a row south of a player kept at the end of a short ring is
/// as near as it is** (`Wrap::chunk_distance`): numbered as the client
/// walked to it, past that end, it was the two rings' difference away --
/// six chunks a row at eighty degrees on Small -- and a teleport near the
/// end of a row's range never had the world round it sent.
#[test]
fn a_chunk_a_row_away_from_a_player_at_the_end_of_a_short_ring_is_as_near_as_it_is() {
    let w = Wrap::rings_about_home(65_536, 0, 0);
    let mut checked = 0;
    for r in -1_400..-100 {
        let (short, long) = (Row::chunk(r), Row::chunk(r + 3));
        let (a, b) = (w.ring(short).unwrap() / 16, w.ring(long).unwrap() / 16);
        if b - a < 2 {
            continue;
        }
        // The player walked past the east end of the short row, so kept a
        // ring west; the chunk three rows south, one east, as the client
        // numbers it -- inside the long row's range, kept where it is.
        let walked = w.west(long) / 16 + b - 2;
        if walked < w.west(short) / 16 + a {
            continue;
        }
        let player = crate::ChunkPos::new(w.wrap_chunk(walked, short), r);
        assert_ne!(player.x, walked);
        let asked = crate::ChunkPos::new(walked + 1, r + 3);
        assert_eq!(w.chunk_distance(player, asked), 3, "row {r}: rings of {a} and {b} chunks");
        // ...and the same chunk as the server keeps it.
        let kept = crate::ChunkPos::new(w.wrap_chunk(asked.x, long), asked.z);
        assert_eq!(w.chunk_distance(player, kept), 3, "row {r}: the kept copy");
        checked += 1;
    }
    assert!(checked > 20, "only {checked} rows checked");
    let c = Wrap::round(65_536, -32_768);
    let (p, q) = (crate::ChunkPos::new(2_047, 3), crate::ChunkPos::new(-2_048, 9));
    assert_eq!(c.chunk_distance(p, q), p.chebyshev_distance(crate::ChunkPos::new(c.near_chunk(q.x, Row::chunk(9), p.x), 9)));
    assert_eq!(c.chunk_distance(p, crate::ChunkPos::new(i32::MAX, i32::MIN)), i32::MAX);
}
