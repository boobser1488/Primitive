use super::*;
use crate::types::{BLOCK_BOWL, BLOCK_FIBER, BLOCK_FLINT_KNIFE, BLOCK_GRAIN, BLOCK_PLANKS, BLOCK_ROOT};

const PEN: (f32, f32, f32) = (4.0, 20.0, 4.0);

fn tamed() -> Keeping {
    let mut k = Keeping::wild();
    for _ in 0..3 {
        let _ = k.feed(Species::Sheep, BLOCK_GRAIN, PEN);
        k.pass_days(SATED_DAYS, false);
    }
    k
}

#[test]
fn a_sheep_eats_grain_and_grass_and_a_boar_eats_roots_and_neither_eats_planks() {
    assert_eq!(ration(Species::Sheep, BLOCK_GRAIN), Some(Ration::Rich));
    assert_eq!(ration(Species::Sheep, BLOCK_FIBER), Some(Ration::Fodder));
    assert_eq!(ration(Species::Boar, BLOCK_ROOT), Some(Ration::Rich));
    assert_eq!(ration(Species::Sheep, BLOCK_ROOT), None);
    assert_eq!(ration(Species::Sheep, BLOCK_PLANKS), None);
    assert!(!tameable(Species::Deer) && !tameable(Species::Wolf));
}

#[test]
fn a_right_click_with_planks_is_not_a_tending_gesture() {
    assert!(is_tending_tool(BLOCK_GRAIN) && is_tending_tool(BLOCK_FLINT_KNIFE) && is_tending_tool(BLOCK_BOWL));
    assert!(!is_tending_tool(BLOCK_PLANKS));
}

#[test]
fn three_feeds_a_quarter_day_apart_tame_a_wild_sheep_and_three_at_once_do_not() {
    let mut hasty = Keeping::wild();
    assert_eq!(hasty.feed(Species::Sheep, BLOCK_GRAIN, PEN), Ok(false));
    assert_eq!(hasty.feed(Species::Sheep, BLOCK_GRAIN, PEN), Err(Refused::Sated));
    assert!(!hasty.tame);
    let k = tamed();
    assert!(k.tame, "three spaced feeds did not tame it");
    assert_eq!(k.home, Some(PEN), "home is where it was fed");
}

#[test]
fn a_tame_sheep_nobody_feeds_goes_wild_in_a_few_days_and_one_fed_daily_never_does() {
    let mut left = tamed();
    left.pass_days(6.0, false);
    assert!(!left.tame && left.home.is_none(), "a flock nobody fed for six days is still tame");
    let mut kept = tamed();
    for _ in 0..20 {
        kept.pass_days(1.0, false);
        kept.feed(Species::Sheep, BLOCK_FIBER, PEN).expect("a day later it was not hungry enough to eat");
    }
    assert!(kept.tame && kept.condition >= THRIVING);
}

#[test]
fn grass_under_the_pen_halves_the_hunger() {
    let (mut bare, mut meadow) = (tamed(), tamed());
    bare.pass_days(2.0, false);
    meadow.pass_days(2.0, true);
    assert!(bare.is_hungry() && !meadow.is_hungry());
}

#[test]
fn a_fleece_comes_back_twice_as_fast_on_grain_as_on_grass() {
    let mut grain = tamed();
    let mut grass = tamed();
    assert_eq!(grain.shear(), Some(FLEECE_WOOL));
    assert_eq!(grain.shear(), None, "a bare sheep gave wool");
    grass.shear();
    grain.feed(Species::Sheep, BLOCK_GRAIN, PEN).unwrap();
    grass.feed(Species::Sheep, BLOCK_FIBER, PEN).unwrap();
    for _ in 0..3 {
        grain.pass_days(1.0, false);
        grain.feed(Species::Sheep, BLOCK_GRAIN, PEN).unwrap();
        grass.pass_days(1.0, false);
        grass.feed(Species::Sheep, BLOCK_FIBER, PEN).unwrap();
    }
    assert!(grain.fleece_ready(), "three grain-fed days did not grow a fleece: {}", grain.fleece);
    assert!(!grass.fleece_ready(), "grass grew it as fast as grain");
}

#[test]
fn a_hungry_sheep_grows_no_wool_and_leaves_no_dung() {
    let mut k = tamed();
    k.shear();
    k.pass_days(HUNGRY_AFTER_DAYS, false);
    let fleece = k.fleece;
    assert_eq!(k.pass_days(2.0, false), 0, "a starving sheep left dung");
    assert_eq!(k.fleece, fleece, "a starving sheep grew wool");
}

#[test]
fn a_fed_animal_leaves_two_pats_a_day() {
    let mut k = tamed();
    assert_eq!(k.pass_days(1.0, false), 2);
}

#[test]
fn a_ewe_gives_milk_once_a_day_and_only_with_a_lamb() {
    let mut k = tamed();
    assert!(!k.milk(false), "milk with no lamb");
    assert!(k.milk(true));
    assert!(k.lamb_goes_short());
    assert!(!k.milk(true), "milked twice in a day");
    k.pass_days(MILK_EVERY_DAYS, false);
    assert!(k.milk(true));
}

#[test]
fn only_a_fed_tame_animal_in_condition_thrives() {
    let mut k = tamed();
    assert!(k.thriving(), "fed on grain an hour ago and not thriving");
    k.pass_days(WELL_FED_DAYS + 0.1, false);
    assert!(!k.thriving(), "still thriving a day after the grain ran out");
}

#[test]
fn five_feeds_gentle_a_horse_and_only_a_ride_tames_it() {
    let mut k = Keeping::wild();
    for n in 0..5 {
        assert!(!k.gentled(), "gentled after {n} feeds");
        k.feed(Species::Horse, BLOCK_GRAIN, PEN).expect("a hungry horse refused grain");
        k.pass_days(SATED_DAYS, false);
    }
    assert!(k.gentled() && !k.tame, "five feeds did not gentle it, or tamed it outright");
    k.break_in(PEN);
    assert!(k.tame && k.home == Some(PEN) && !k.gentled());
    assert!(tamed().tame, "a ewe needs breaking now");
}

#[test]
fn a_gentled_horse_throws_its_rider_a_few_times_and_then_never() {
    // Every roll a player could get: the first try is nearly always a
    // fall and the fourth never is.
    assert!(thrown(0, 0.5) && thrown(0, 0.85));
    assert!(!thrown(3, 0.0) && !thrown(200, 0.0), "the fourth try threw");
    let falls = |roll: f32| (0u8..).take_while(|&n| thrown(n, roll)).count();
    assert!((0..100).all(|r| falls(r as f32 / 100.0) <= 3));
}

#[test]
fn a_horse_left_out_in_the_rain_gallops_less_and_a_hungry_one_not_at_all() {
    let mut k = Keeping::wild();
    k.break_in(PEN);
    let fresh = k.most_wind();
    k.exposed(1.0);
    assert!(k.most_wind() < fresh * 0.85, "a wet day cost nothing: {} of {}", k.most_wind(), fresh);
    k.hunger = 0.0;
    assert!(k.will_gallop());
    k.pass_days(HUNGRY_AFTER_DAYS, false);
    assert!(!k.will_gallop(), "a hungry horse still galloped");
}

/// The world's first day of winter, found off the calendar rather than
/// written down, so a change to where a world opens moves it here too.
fn first_winter_day() -> f32 {
    (0..400)
        .map(|q| q as f32 * 0.25)
        .find(|&day| crate::season::Season::at(day) == crate::season::Season::Winter)
        .expect("a year with no winter in it")
}

#[test]
fn a_pen_on_turf_feeds_half_a_flock_in_summer_and_none_of_it_in_winter() {
    let summer = crate::season::MIDSUMMER_WORLD_TIME;
    let winter = first_winter_day();
    let (mut grazed, mut snowed) = (tamed(), tamed());
    let mut none = 0;
    grazed.winter_through(Species::Sheep, 2.0, Some(summer), true, &mut none);
    snowed.winter_through(Species::Sheep, 2.0, Some(winter), true, &mut none);
    assert!(!grazed.is_hungry(), "a meadow pen in summer did not feed its sheep");
    assert!(snowed.is_hungry(), "the turf fed a sheep in winter");
}

#[test]
fn a_flock_with_a_haystack_is_kept_through_a_winter_alone_and_one_without_goes_wild() {
    // **The trip the stack is for.** A whole winter -- ten days -- with
    // nobody there, on turf that feeds nothing in winter: the ewe with
    // a stack beside her comes out of it tame and in condition, the one
    // without is wild and skin and bone.
    let winter = first_winter_day();
    let mut kept = tamed();
    let mut left = tamed();
    let mut stack = u32::from(crate::types::HAYSTACK_HOLDS) + 4;
    let mut none = 0;
    let (_, eaten) = kept.winter_through(Species::Sheep, crate::season::SEASON_DAYS, Some(winter), true, &mut stack);
    left.winter_through(Species::Sheep, crate::season::SEASON_DAYS, Some(winter), true, &mut none);
    assert!(kept.tame && kept.condition >= THRIVING, "a ewe with hay in reach went wild or thin: {kept:?}");
    assert!(!left.tame, "a ewe left a winter with nothing to eat is still tame");
    // A bite a day, give or take the quarter day it waits for.
    assert!((8..=11).contains(&eaten), "a winter took {eaten} bites of hay, not about one a day");
    assert_eq!(stack, u32::from(crate::types::HAYSTACK_HOLDS) + 4 - eaten);
}

#[test]
fn a_stack_is_not_touched_by_an_animal_that_is_not_yet_getting_hungry() {
    let mut k = tamed();
    let mut stack = 8;
    k.winter_through(Species::Sheep, 0.75, Some(first_winter_day()), false, &mut stack);
    assert_eq!(stack, 8, "a sheep fed this morning ate from the stack");
    let mut wild = Keeping::wild();
    wild.hunger = 3.0;
    wild.winter_through(Species::Sheep, 1.0, None, false, &mut stack);
    assert_eq!(stack, 8, "a wild sheep ate a player's hay");
}

#[test]
fn hay_is_fodder_for_a_sheep_and_a_horse_and_nothing_to_a_boar() {
    use crate::types::BLOCK_HAY;
    assert_eq!(ration(Species::Sheep, BLOCK_HAY), Some(Ration::Fodder));
    assert_eq!(ration(Species::Horse, BLOCK_HAY), Some(Ration::Fodder));
    assert_eq!(ration(Species::Boar, BLOCK_HAY), None);
    assert!(!eats_hay(Species::Boar) && eats_hay(Species::Sheep));
    let mut boar = Keeping::wild();
    boar.tame = true;
    boar.hunger = 2.0;
    let mut stack = 8;
    boar.winter_through(Species::Boar, 1.0, None, false, &mut stack);
    assert_eq!(stack, 8, "a boar ate hay");
}

#[test]
fn a_lamb_of_a_kept_ewe_is_born_tame_at_her_home() {
    let lamb = Keeping::born_to(&tamed());
    assert!(lamb.tame && lamb.home == Some(PEN) && !lamb.fleece_ready());
}
