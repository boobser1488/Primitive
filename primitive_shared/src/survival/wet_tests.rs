use super::*;
use crate::types::*;

#[test]
fn a_wet_stick_is_still_a_stick_and_dries_back_into_the_same_one() {
    let wet = wetted(BLOCK_STICK);
    assert!(is_wet(wet));
    assert_eq!(block_kind(wet), BLOCK_STICK, "a wet stick stopped being a stick");
    assert!(is_known_block(wet), "a wet stick is an invented id");
    assert_eq!(dried(wet), BLOCK_STICK);
}

#[test]
fn a_stone_and_a_leaf_handful_never_get_wet() {
    assert_eq!(wetted(BLOCK_STONE), BLOCK_STONE);
    // The handful's sixteenth bit is which tree it fell from.
    let birch = in_wood(BLOCK_LEAF_HANDFUL, 4);
    assert_eq!(wetted(birch), birch, "a leaf handful's wood was taken for water");
    assert!(!is_wet(birch));
}

#[test]
fn every_kind_that_gets_wet_is_a_known_block_wet_and_dry() {
    for id in 1..1024 {
        if !crate::blocks::is_defined(id) || !gets_wet(id) {
            continue;
        }
        assert!(is_known_block(wetted(id)), "wet {} is invented", block_name(id));
        assert_eq!(dried(wetted(id)), id);
    }
}

#[test]
fn a_green_log_that_gets_wet_keeps_its_greenness_and_its_wood() {
    let log = crate::wood::green(BLOCK_FIR_LOG);
    let wet = wetted(log);
    assert!(is_known_block(wet));
    assert!(crate::wood::is_green(wet) && is_wet(wet));
    assert_eq!(dried(wet), log);
    assert_eq!(crate::wood::seasoned(dried(wet)), BLOCK_FIR_LOG);
}

#[test]
fn wet_fuel_burns_like_green_wood_and_dry_fuel_does_not() {
    use crate::hearth::{fuel_degrees, fuel_seconds, GREEN_HEAT};
    let dry = fuel_degrees(BLOCK_STICK).unwrap();
    let wet = fuel_degrees(wetted(BLOCK_STICK)).unwrap();
    assert!((wet - dry * GREEN_HEAT).abs() < 1e-3, "a wet stick burned as hot as a dry one");
    assert!(fuel_seconds(wetted(BLOCK_LOG)).unwrap() < fuel_seconds(BLOCK_LOG).unwrap());
    // ...and never twice: a green log soaked is not greener than green.
    let green = crate::wood::green(BLOCK_LOG);
    assert_eq!(fuel_degrees(wetted(green)), fuel_degrees(green));
}

#[test]
fn a_swim_soaks_the_pack_at_once_and_wading_does_not() {
    assert_eq!(pack_weather(true, false, 0.1, false, false, 0.0, 0.5).0, PackWeather::Soak);
    assert_eq!(pack_weather(false, false, 0.4, false, false, 0.0, 0.5).0, PackWeather::Keep);
}

#[test]
fn a_shower_soaks_the_coat_before_it_soaks_the_pack() {
    assert_eq!(pack_weather(false, true, PACK_SOAKS_AT - 0.1, false, false, 0.0, 0.5).0, PackWeather::Keep);
    assert_eq!(pack_weather(false, true, PACK_SOAKS_AT, false, false, 0.0, 0.5).0, PackWeather::Soak);
}

#[test]
fn a_pack_dries_in_a_minute_by_a_fire_and_in_two_in_the_sun() {
    let dry_in = |fire, sun| {
        let mut drying = 0.0;
        for tick in 1..=600 {
            let (weather, next) = pack_weather(false, false, 0.0, fire, sun, drying, 0.5);
            if weather == PackWeather::Dry {
                return tick as f32 * 0.5;
            }
            drying = next;
        }
        f32::INFINITY
    };
    assert_eq!(dry_in(true, false), PACK_DRIES_SECONDS);
    assert_eq!(dry_in(false, true), PACK_DRIES_SECONDS / SUN_DRIES);
    assert!(dry_in(false, false).is_infinite(), "a pack dried in the shade of a cloudy night");
}

#[test]
fn rain_stops_the_drying_and_starts_it_again_from_nothing() {
    let (_, drying) = pack_weather(false, false, 0.0, true, false, 0.0, 30.0);
    assert!(drying > 0.0);
    let (_, drying) = pack_weather(false, true, 0.2, true, false, drying, 0.5);
    assert_eq!(drying, 0.0, "a shower left the half-dried pack half dried");
}

#[test]
fn soaking_a_pack_wets_the_tinder_and_leaves_the_axe_alone() {
    let mut pack = crate::inventory::Inventory::new();
    pack.add(BLOCK_STICK, 5);
    pack.add(BLOCK_STONE_AXE, 1);
    assert!(weather_inventory(&mut pack, PackWeather::Soak));
    assert!(pack.slots().iter().flatten().any(|s| s.block == wetted(BLOCK_STICK) && s.count == 5));
    assert!(pack.slots().iter().flatten().any(|s| s.block == BLOCK_STONE_AXE));
    assert!(weather_inventory(&mut pack, PackWeather::Dry));
    assert_eq!(pack.count(BLOCK_STICK), 5);
    assert!(pack.slots().iter().flatten().all(|s| !is_wet(s.block)));
    assert!(!weather_inventory(&mut pack, PackWeather::Dry), "drying a dry pack changed it");
}

#[test]
fn wet_leather_is_refused_by_the_bench_until_it_dries() {
    assert!(must_dry_first(wetted(BLOCK_LEATHER)));
    assert!(!must_dry_first(BLOCK_LEATHER));
    assert!(!must_dry_first(wetted(BLOCK_STICK)), "a wet stick cannot be a haft");
}

#[test]
fn a_wet_torch_will_not_take_a_flame_and_a_dry_one_does() {
    let mut pack = crate::inventory::Inventory::new();
    pack.add(wetted(BLOCK_TORCH), 1);
    assert!(!pack.light_torch(0, BLOCK_TORCH_LIT), "a soaked wad caught");
    assert!(weather_inventory(&mut pack, PackWeather::Dry));
    assert!(pack.light_torch(0, BLOCK_TORCH_LIT));
}

#[test]
fn a_wet_log_put_down_is_still_wet_and_breaks_out_wet() {
    let torch = placed(wetted(BLOCK_TORCH), 0.0, (0, 1, 0));
    assert!(is_wet(torch) && block_kind(torch) == BLOCK_TORCH && is_known_block(torch));
    let log = placed(wetted(crate::wood::green(BLOCK_LOG)), 0.0, (1, 0, 0));
    assert!(is_wet(log) && is_known_block(log), "the wall dried the log it was built of");
    assert_eq!(block_axis(log), Axis::X, "the water took the log's lie");
    let back = block_drop(log).expect("a log gives a log");
    assert!(is_wet(back), "a wet log cut out of a wall came back dry");
    assert_eq!(block_drop(dried(log)).map(is_wet), Some(false), "a dry log came out wet");
}

#[test]
fn a_log_is_spent_on_a_placement_only_as_wet_as_it_went_down() {
    let green_wet = wetted(crate::wood::green(BLOCK_LOG));
    let down = placed(green_wet, 0.0, (0, 1, 0));
    assert!(spends(green_wet, down), "a felled, soaked log would not go into a wall");
    assert!(!spends(BLOCK_LOG, down), "a dry log was put down wet");
    assert!(!spends(green_wet, dried(down)), "a wet log was put down dry");
    assert!(spends(crate::wood::green(BLOCK_LOG), placed(crate::wood::green(BLOCK_LOG), 0.0, (1, 0, 0))));
}

#[test]
fn no_kind_that_gets_wet_spends_its_wet_bit_on_anything_in_the_world() {
    // The bit is a bite, a heap, a course or a wood on the kinds that
    // spend it; one of those that also got wet would be two meanings.
    for id in 1..1024 {
        if !crate::blocks::is_defined(id) || !gets_wet(id) {
            continue;
        }
        assert!(!crate::dig::may_be_bitten(id), "{} is quarried and gets wet", block_name(id));
        assert!(!crate::build::is_handful(id) && !crate::build::is_staged(id), "{} is built", block_name(id));
        assert!(!carries_wood(id), "{} carries a wood in the wet bit", block_name(id));
    }
}
