use super::*;

#[test]
fn the_same_seed_place_and_hour_roll_the_same_number() {
    for i in 0..64 {
        assert_eq!(roll(7, SALT_SLIDE, i, -i, 3), roll(7, SALT_SLIDE, i, -i, 3));
    }
    // ...and a different seed, salt or hour is a different number.
    assert_ne!(roll(7, SALT_SLIDE, 1, 2, 3), roll(8, SALT_SLIDE, 1, 2, 3));
    assert_ne!(roll(7, SALT_SLIDE, 1, 2, 3), roll(7, SALT_CAVE, 1, 2, 3));
    assert_ne!(roll(7, SALT_SLIDE, 1, 2, 3), roll(7, SALT_SLIDE, 1, 2, 4));
}

#[test]
fn the_rolls_are_spread_evenly_and_stay_below_one() {
    // A dice that leaned would make every chance here a different one
    // from the number written beside it.
    let n = 20_000;
    let mut below_a_tenth = 0;
    let mut sum = 0.0;
    for i in 0..n {
        let r = roll(1234, SALT_QUAKE, i, i / 7, i % 13);
        assert!((0.0..1.0).contains(&r), "{r}");
        sum += r;
        if r < 0.1 {
            below_a_tenth += 1;
        }
    }
    let mean = sum / n as f32;
    assert!((mean - 0.5).abs() < 0.02, "the mean roll is {mean}");
    let share = below_a_tenth as f32 / n as f32;
    assert!((share - 0.1).abs() < 0.01, "{share} of rolls fell under a tenth");
}

/// A steep bare slope, soaked.
const BARE: Slope = Slope { drop: 8, loose: 9, roots: 0, anchors: 0 };

#[test]
fn trees_on_a_slope_hold_it() {
    // The brief's own sentence: roots hold the earth, so the trees on a
    // hillside are worth leaving.
    let bare = slide_risk(&BARE, 1.0);
    assert!(bare > 0.9, "a steep bare soaked slope is at {bare}");
    let mut last = bare;
    for roots in 1..=4 {
        let wooded = slide_risk(&Slope { roots, ..BARE }, 1.0);
        assert!(wooded < last, "{roots} trees did not lower the risk below {last}");
        last = wooded;
    }
    assert!(last < bare * 0.3, "four trees left {last} of {bare}");
    // ...and stone set in it holds better than a tree, being put there
    // to hold.
    assert!(slide_risk(&Slope { anchors: 1, ..BARE }, 1.0) < slide_risk(&Slope { roots: 1, ..BARE }, 1.0));
}

#[test]
fn a_dry_or_gentle_slope_does_not_slide() {
    assert_eq!(slide_risk(&BARE, SOAK_THRESHOLD - 0.01), 0.0, "a dry slope slid");
    assert_eq!(slide_risk(&Slope { drop: SLIDE_MIN_DROP - 1, ..BARE }, 1.0), 0.0, "a gentle slope slid");
    assert_eq!(slide_risk(&Slope { loose: 0, ..BARE }, 1.0), 0.0, "bare rock slid");
    assert_eq!(slide_chance(1.0, Frequency::Off), 0.0, "a world set to off moved");
}

#[test]
fn rain_soaks_the_ground_and_the_sun_dries_it_more_slowly() {
    use crate::weather::Weather;
    let wet = soak_after(0.0, Weather::Rain, 0.5);
    assert!(wet > SOAK_THRESHOLD, "half a day of rain left the ground at {wet}");
    assert!(soak_after(0.0, Weather::Storm, 0.5) > wet, "a storm soaked no harder than rain");
    // The hill is still dangerous for a while after.
    let after = soak_after(wet, Weather::Clear, 0.25);
    assert!(after > SOAK_THRESHOLD, "a quarter of a day dried the hill to {after}");
    assert!(soak_after(wet, Weather::Clear, 3.0) < SOAK_THRESHOLD, "three dry days left the hill soaked");
    // Never past full, never below empty, whatever the clock does.
    assert!(soak_after(1.0, Weather::Storm, 100.0) <= 1.0);
    assert_eq!(soak_after(0.5, Weather::Rain, -3.0), 0.5);
}

#[test]
fn the_thaw_wets_the_snowy_country_in_the_first_days_of_spring_only() {
    let cold = 0.1;
    let warm = 0.8;
    // World time of the first day of spring of the second year.
    let spring = crate::season::YEAR_DAYS - crate::season::WORLD_OPENS_ON_DAY + 0.5;
    assert!(thaw_soak(cold, spring) > SOAK_THRESHOLD, "the thaw did not soak the snowy country");
    assert_eq!(thaw_soak(warm, spring), 0.0, "the thaw soaked country that never saw snow");
    assert_eq!(thaw_soak(cold, spring + THAW_DAYS + 1.0), 0.0, "the thaw lasted into summer");
}

#[test]
fn a_span_one_short_of_the_limit_stands_for_ever() {
    // Stone holds four the moment it is dug (`Looseness::max_span`).
    assert_eq!(roof_strain(3, 4), None);
    assert_eq!(roof_strain(4, 4), Some(1));
    assert_eq!(roof_strain(9, 4), Some(2));
    assert_eq!(cave_chance(0, true, Frequency::Lifelike), 0.0);
    // A hall a player dug sags far sooner than the world's own caves.
    assert!(cave_risk(1, true) > cave_risk(2, false) * 10.0);
    assert_eq!(cave_chance(2, true, Frequency::Off), 0.0);
}

#[test]
fn quakes_come_where_the_ground_is_rugged_and_faulted() {
    let plain = quake_chance(0.1, false, Frequency::Rare);
    let range = quake_chance(1.0, true, Frequency::Rare);
    assert!(range > plain * 10.0, "the mountains on a fault shake {range}, the plain {plain}");
    assert_eq!(quake_chance(1.0, true, Frequency::Off), 0.0);
    assert!(quake_chance(1.0, true, Frequency::Lifelike) > range);
}

#[test]
fn a_quake_is_strongest_at_its_centre_and_lands_in_its_region() {
    let quake = quake_of(42, (3, -2), 900);
    assert_eq!(quake, quake_of(42, (3, -2), 900), "the same quake drew two ways");
    assert!((0.3..=1.0).contains(&quake.magnitude));
    assert!((3 * QUAKE_REGION..4 * QUAKE_REGION).contains(&quake.epicentre.0));
    assert!((-2 * QUAKE_REGION..-QUAKE_REGION).contains(&quake.epicentre.1));
    assert!(felt(1.0, 0.0) > felt(1.0, 50.0));
    assert!(felt(1.0, 50.0) > felt(1.0, 150.0));
    assert_eq!(felt(1.0, QUAKE_FELT), 0.0);
    assert!((3.0..=7.0).contains(&quake.seconds));
}

#[test]
fn the_setting_reads_back_and_steps_round() {
    for f in Frequency::ALL {
        assert_eq!(Frequency::parse(f.name()), Some(*f));
    }
    assert_eq!(Frequency::default(), Frequency::Rare);
    assert_eq!(Frequency::Lifelike.step(1), Frequency::Off);
    assert_eq!(Frequency::Off.step(-1), Frequency::Lifelike);
    assert_eq!(Frequency::parse("sometimes"), None);
}
