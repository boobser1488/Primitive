use super::*;

const EASES: [Ease; 6] = [Ease::Linear, Ease::InQuad, Ease::OutQuad, Ease::InOutQuad, Ease::OutCubic, Ease::InOutCubic];

/// **Every easing runs one way, from nought to one**: a segment eased by any
/// of them leaves its first key and arrives at its second without going
/// past it and coming back. An overshoot hidden in an easing is a blow
/// that stops, backs off and goes on -- the hitch the eye reads as a
/// broken animation -- and an overshoot that is meant is a key of its own.
#[test]
fn every_ease_runs_one_way_from_nought_to_one() {
    for ease in EASES {
        assert!(ease.of(0.0).abs() < 1e-6 && (ease.of(1.0) - 1.0).abs() < 1e-6, "{ease:?} does not run from 0 to 1");
        let mut last = 0.0;
        for i in 1..=200 {
            let now = ease.of(i as f32 / 200.0);
            assert!(now >= last - 1e-6, "{ease:?} goes back at {}", i as f32 / 200.0);
            last = now;
        }
    }
}

/// **A strike is fastest at the hit and a wind-up arrives slowly**: the
/// shape Better Combat gives both (`EASEINQUAD` on the strike), and vanilla's
/// swing too. Eased the other way a blow is fastest leaving the wind-up and
/// creeps onto the wood, which reads as a push, not a blow.
#[test]
fn a_strike_gathers_speed_and_a_wind_up_settles() {
    let speed = |ease: Ease, t: f32| (ease.of(t + 0.01) - ease.of(t)) / 0.01;
    assert!(speed(Ease::InQuad, 0.98) > 3.0 * speed(Ease::InQuad, 0.05), "a strike is not fastest at the hit");
    assert!(speed(Ease::OutQuad, 0.02) > 3.0 * speed(Ease::OutQuad, 0.95), "a wind-up does not settle at the top");
}

/// **Between two keys the arm goes from the one to the other and nowhere
/// else**: at a key it is at that key, and between them every part of it
/// -- the fist, the shoulder, the roll -- is on the way, never past either
/// end.
#[test]
fn between_two_keys_the_arm_is_on_the_way_from_one_to_the_other() {
    let a = Reach { fist: Vec3::new(0.1, 0.3, 0.1), shoulder: Vec3::new(0.0, 0.05, 0.02), roll: -0.4 };
    let b = Reach { fist: Vec3::new(-0.2, -0.1, -0.2), shoulder: Vec3::new(-0.02, -0.04, -0.06), roll: 0.3 };
    for ease in EASES {
        let keys = [key(0.0, Reach::REST, Ease::Linear), key(0.4, a, Ease::OutQuad), key(0.6, b, ease), key(1.0, Reach::REST, Ease::InOutQuad)];
        assert_eq!(sample(&keys, 0.4), a);
        assert_eq!(sample(&keys, 0.6), b);
        assert_eq!(sample(&keys, 1.0), Reach::REST);
        assert_eq!(sample(&keys, -0.2), Reach::REST);
        let mut last = 0.0f32;
        for i in 0..=50 {
            let t = 0.4 + 0.2 * i as f32 / 50.0;
            let at = sample(&keys, t);
            // How far along from `a` to `b`, by the fist; the shoulder and
            // the roll the same share.
            let along = (at.fist - a.fist).dot(b.fist - a.fist) / (b.fist - a.fist).length_squared();
            assert!((-1e-4..=1.0 + 1e-4).contains(&along) && along >= last - 1e-4, "{ease:?}: at {t} the fist is {along} of the way");
            assert!((at.roll - (a.roll + (b.roll - a.roll) * along)).abs() < 1e-4, "{ease:?}: the roll is not where the fist is");
            last = along;
        }
    }
}
