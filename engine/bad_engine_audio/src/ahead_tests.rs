use super::*;
use crate::music::tests::TEST_BOOK;

#[test]
fn a_ring_gives_back_exactly_what_was_put_in_and_in_order() {
    let ring = Ring::new(100);
    assert_eq!(ring.capacity(), 128);
    let mut n = 0.0f32;
    assert_eq!(
        ring.fill(|| {
            n += 1.0;
            (n, -n)
        }),
        128
    );
    // Full: nothing more goes in.
    assert_eq!(ring.fill(|| (9.0, 9.0)), 0);
    for expected in 1..=128 {
        let e = expected as f32;
        assert_eq!(ring.pop(), Some((e, -e)));
    }
    assert_eq!(ring.pop(), None);
    // ...and the counters wrapping round the slots changes nothing.
    for round in 0..5 {
        let mut m = round as f32;
        ring.fill(|| {
            m += 0.5;
            (m, m)
        });
        assert_eq!(ring.available(), 128);
        while ring.pop().is_some() {}
    }
}

/// A starved callback must neither leave a hole nor jump: the music
/// goes away over a few milliseconds and comes back the same way.
#[test]
fn a_starved_callback_fades_out_rather_than_dropping_to_nothing() {
    let rate = 48_000.0;
    let ring = Arc::new(Ring::new(1024));
    let mut tap = Tap::new(ring.clone(), rate);
    // A loud steady tone, then nothing more written.
    let mut phase = 0.0f32;
    ring.fill(|| {
        phase += 440.0 / rate;
        let s = 0.8 * (phase * std::f32::consts::TAU).sin();
        (s, s)
    });
    let mut out = Vec::new();
    for _ in 0..(1024 + rate as usize / 50) {
        let (l, r) = tap.next();
        out.push(l);
        out.push(r);
    }
    assert!(tap.starved > 0);
    // The largest step anywhere is what a 440 Hz tone makes on its
    // own, not a cut.
    let tone_step = 0.8 * std::f32::consts::TAU * 440.0 / rate;
    let worst = out
        .chunks_exact(2)
        .zip(out.chunks_exact(2).skip(1))
        .map(|(a, b)| (a[0] - b[0]).abs())
        .fold(0.0f32, f32::max);
    assert!(worst <= tone_step * 1.05, "starving stepped by {worst}, the tone by {tone_step}");
    assert!(out[out.len() - 1].abs() < 1e-6, "the music did not fade to nothing");

    // Fed again, it comes back up gradually.
    ring.fill(|| (0.5, 0.5));
    let first = tap.next().0;
    assert!(first < 0.05, "the music came back at {first} in one sample");
}

/// The point of the whole module: a composer thread that is held up
/// for a long time -- here, half a second at a stretch, several times
/// -- is not heard, because the ring is longer than the stall.
#[test]
fn a_composer_that_stalls_for_half_a_second_is_never_heard_to() {
    let rate = 44_100.0;
    let ring = Arc::new(Ring::new((rate * 1.3) as usize));
    let mut tap = Tap::new(ring.clone(), rate);
    let mut composer = Composer::new(&TEST_BOOK, rate, 11);
    // The writer's first top-up, as `write` does it.
    ring.fill(|| composer.next());
    // A device asking for ten milliseconds at a time; the writer gets
    // to run every 25 ms of audio -- except during the stalls.
    let period = (rate * 0.010) as usize;
    let mut since_top_up = 0usize;
    let mut stalled_until = 0usize;
    for callback in 0..(10.0 * rate) as usize / period {
        let now = callback * period;
        if callback % 150 == 40 {
            stalled_until = now + (rate * 0.5) as usize;
        }
        for _ in 0..period {
            tap.next();
        }
        since_top_up += period;
        if now >= stalled_until && since_top_up >= (rate * 0.025) as usize {
            ring.fill(|| composer.next());
            since_top_up = 0;
        }
    }
    assert_eq!(tap.starved, 0, "the callback ran dry behind a stalled composer");
}
