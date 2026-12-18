use super::*;

#[test]
fn the_same_seed_is_the_same_stream() {
    let mut a = Rng::seeded(12345);
    let mut b = Rng::seeded(12345);
    for _ in 0..100 {
        assert_eq!(a.next_u64(), b.next_u64());
    }
}

#[test]
fn different_seeds_are_different_streams() {
    let mut a = Rng::seeded(1);
    let mut b = Rng::seeded(2);
    let differ = (0..20).filter(|_| a.next_u64() != b.next_u64()).count();
    assert!(differ > 15, "two seeds produced the same numbers {} times", 20 - differ);
}

#[test]
fn a_zero_seed_still_produces_numbers() {
    // The one state xorshift cannot leave. Without the guard this is
    // a generator that returns zero forever, which reads as a
    // mechanic that has stopped working rather than as a bad seed.
    let mut rng = Rng::seeded(0);
    assert!((0..10).any(|_| rng.next_u64() != 0));
}

#[test]
fn floats_stay_inside_the_unit_interval() {
    let mut rng = Rng::seeded(7);
    for _ in 0..10_000 {
        let v = rng.next_f32();
        assert!((0.0..1.0).contains(&v), "{v} is outside 0..1");
    }
}

#[test]
fn floats_are_spread_rather_than_clustered() {
    // The cheap check that would catch taking the low bits: count
    // how many land in each tenth of the range.
    let mut rng = Rng::seeded(99);
    let mut buckets = [0usize; 10];
    for _ in 0..10_000 {
        buckets[(rng.next_f32() * 10.0) as usize % 10] += 1;
    }
    for (i, &count) in buckets.iter().enumerate() {
        assert!(
            (700..1300).contains(&count),
            "bucket {i} got {count} of 10000, which is not a flat distribution"
        );
    }
}

#[test]
fn a_range_never_leaves_its_ends() {
    let mut rng = Rng::seeded(3);
    for _ in 0..1000 {
        let v = rng.range(-4.0, 9.5);
        assert!((-4.0..9.5).contains(&v));
    }
    // A backwards range is a caller's mistake, and the answer is one
    // of the two ends rather than something outside both.
    assert_eq!(rng.range(5.0, 1.0), 5.0);
    assert_eq!(rng.range(2.0, 2.0), 2.0);
}

#[test]
fn below_stays_below_and_covers_the_range() {
    let mut rng = Rng::seeded(11);
    let mut seen = [false; 6];
    for _ in 0..1000 {
        let v = rng.below(6);
        assert!(v < 6);
        seen[v as usize] = true;
    }
    assert!(seen.iter().all(|&s| s), "some values never came up");
    assert_eq!(rng.below(0), 0, "an empty range must not panic the caller");
}

#[test]
fn a_chance_is_roughly_the_chance_it_says() {
    let mut rng = Rng::seeded(2024);
    let hits = (0..10_000).filter(|_| rng.chance(0.25)).count();
    assert!((2200..2800).contains(&hits), "a quarter came up {hits} times in 10000");
    assert!(!rng.chance(0.0));
    assert!(rng.chance(1.0));
    // Nonsense probabilities are clamped rather than believed.
    assert!(!rng.chance(-3.0));
    assert!(rng.chance(9.0));
}

#[test]
fn picking_from_nothing_is_nothing() {
    let mut rng = Rng::seeded(5);
    let empty: [u8; 0] = [];
    assert!(rng.pick(&empty).is_none());
    assert_eq!(rng.pick(&[7]), Some(&7));
}

#[test]
fn two_generators_from_the_clock_are_not_the_same_one() {
    // Two mechanics that started in the same tick used to be the
    // problem this counter exists for: identical weather and
    // identical wandering, on every restart.
    let mut a = Rng::from_clock();
    let mut b = Rng::from_clock();
    assert_ne!(a.next_u64(), b.next_u64());
}
