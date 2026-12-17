use super::*;

const AT: (f32, f32, f32) = (0.5, 21., 0.5);

#[test]
fn a_crab_cannot_walk_up_a_solid_block_even_after_repeated_attempts() {
    let world = meadow(6);
    for z in -6..=6 { world.put(1, 21, z, BLOCK_STONE); }
    let mut herd = Animals::seeded(1);
    let id = herd.spawn(Species::Crab, AT).unwrap();
    let crab = herd.find_mut_for_test(id).unwrap();
    for _ in 0..120 {
        crab.mind = Mind::Chase;
        crab.yaw = 0.0;
        crab.wants_yaw = 0.0;
        walk(crab, &world, 0.05);
        assert!(crab.at().1 < 21.5 && crab.at().0 < 1.0);
    }
}

#[test]
fn a_bush_is_open_at_ground_level_but_a_tree_still_supports_a_roost() {
    use primitive_shared::types::{BLOCK_BUSH_LEAVES, BLOCK_LEAVES};
    assert_eq!(stand_height(BLOCK_BUSH_LEAVES), 0.0);
    assert_eq!(stand_height(BLOCK_LEAVES), 1.0);
}

#[test]
fn a_wolf_keeps_biting_a_stationary_player_after_a_light_hit() {
    let world = meadow(8);
    let mut herd = Animals::seeded(3);
    let id = herd.spawn(Species::Wolf, AT).unwrap();
    let people = player((1.5, 21., 0.5));
    let wolf = herd.find_mut_for_test(id).unwrap();
    wolf.target = Some(1);
    wolf.yaw = 0.;
    wolf.turn_rate = 0.;
    wolf.gore_cooldown = 0.;
    assert!(gore(wolf, &people, &[], 0.05).is_some());
    herd.strike(id, people[0].1, 3., 1.);
    let mut bites = 0;
    for _ in 0..180 {
        bites += herd.step(&world, &people, 0.05, NOON).len();
    }
    assert!(bites >= 2, "{bites} follow-up bites");
}
fn horse() -> (Animals, EntityId) {
    let mut h = Animals::seeded(4);
    let id = h.spawn(Species::Horse, AT).unwrap();
    let mut k = husbandry::Keeping::wild();
    k.tame = true;
    h.put_keeping(
        id,
        k,
        Some(horse::Gear {
            saddle: true,
            ..Default::default()
        }),
    );
    (h, id)
}
fn kill() -> (Animals, EntityId, EntityId) {
    let (mut h, id) = horse();
    let wolf = h.spawn(Species::Wolf, AT).unwrap();
    let fox = h.spawn(Species::Fox, AT).unwrap();
    h.take_deaths();
    h.settle_bites(vec![Bite {
        by: wolf,
        at: id,
        damage: 10000.,
        from: AT,
    }]);
    (h, id, fox)
}
#[test]
fn eaten_horse_leaves_tack() {
    assert!(!kill().0.take_spilled().is_empty());
}
#[test]
fn eaten_horse_announces_removal() {
    let (mut h, id, _) = kill();
    assert!(h.take_deaths().contains(&id));
}
#[test]
fn fox_does_not_feed_on_a_horse_killed_by_wolves() {
    let (h, _, id) = kill();
    assert_eq!(h.find(id).unwrap().fed_for, 0.);
}
#[test]
fn remount_keeps_wind() {
    let (mut h, id) = horse();
    h.mount(id, 1, AT);
    h.find_mut_for_test(id)
        .unwrap()
        .ride
        .as_mut()
        .unwrap()
        .body
        .wind = 0.;
    h.dismount(id, 1);
    h.mount(id, 1, AT);
    assert_eq!(h.find(id).unwrap().ride.unwrap().body.wind, 0.);
}
#[test]
fn stallion_cannot_be_a_mother() {
    let (mut h, id) = horse();
    h.make_stallion_for_test(id);
    assert!(h.bear_young(id).is_none());
}
fn sick(ride: bool) -> Animal {
    let (mut h, horse) = horse();
    let id = if ride {
        h.mount(horse, 1, AT);
        horse
    } else {
        h.spawn(Species::Trout, AT).unwrap()
    };
    let a = h.find_mut_for_test(id).unwrap();
    a.poison_for = 2.;
    a.wounds.take(primitive_shared::injury::Part::Head, 20.);
    for _ in 0..40 {
        h.step(&meadow(1), &player(AT), 0.05, NOON);
    }
    h.animals.into_iter().find(|a| a.id == id).unwrap()
}
#[test]
fn mounted_poison_ticks() {
    assert!(sick(true).poison_for < 1.);
}
#[test]
fn stunned_fish_recovers() {
    assert!(!sick(false).wounds.is_dazed());
}
fn grown() -> (Animals, EntityId, EntityId) {
    let (mut h, id) = horse();
    let child = h.bear_young(id).unwrap();
    h.calendar = Some(0.);
    h.forget_the_distant(&[]);
    h.calendar = Some(5.);
    h.unpark(&meadow(5), &player(AT));
    (h, id, child)
}
#[test]
fn parked_foal_gains_adult_health() {
    let (h, _, c) = grown();
    let a = h.find(c).unwrap();
    assert_eq!(a.growth, youth::GROWN);
    assert_eq!(a.health, Species::Horse.health());
}
#[test]
fn parked_mother_releases_adult_foal() {
    let (h, id, _) = grown();
    assert!(h.find(id).unwrap().young.is_none());
}
fn load(case: &str) -> Animal {
    let (mut h, id) = horse();
    let a = h.find_mut_for_test(id).unwrap();
    a.stallion = true;
    a.poison_for = 2.;
    a.stamina = 0.25;
    a.wounds.take(primitive_shared::injury::Part::Torso, 5.0);
    let dir = std::env::temp_dir().join(format!(
        "primitive-december-probe-{}-{case}",
        std::process::id()
    ));
    h.save_herd(&dir).unwrap();
    let mut other = Animals::seeded(5);
    other.load_herd(&dir).unwrap();
    std::fs::remove_dir_all(dir).unwrap();
    other.parked.pop().unwrap().0
}
#[test]
fn loading_keeps_the_stallion() {
    assert!(load("stallion").stallion);
}
#[test]
fn loading_keeps_active_poison() {
    assert_eq!(load("poison").poison_for, 2.);
}

#[test]
fn reloading_a_winded_horse_is_not_a_rest() {
    assert_eq!(load("wind").stamina, 0.25);
}

#[test]
fn closing_the_world_does_not_bandage_the_horse() {
    assert!(load("wounds").wounds.is_bleeding());
}
// Adjacent positions in a 1024-block ring, as stored by Animals::step.
const WEST: (f32, f32, f32) = (0.25, 21., 0.5);
const EAST: (f32, f32, f32) = (1023.75, 21., 0.5);
#[test]
fn seam_whistle_reaches_a_deer() {
    let mut h = Animals::seeded(4);
    h.wrap = primitive_shared::wrap::Wrap::round(1024, 0);
    let id = h.spawn(Species::Deer, EAST).unwrap();
    assert!(h.startle_by_sound(WEST, 1.).contains(&id));
    assert!(h.find(id).unwrap().wants_yaw.cos() < -0.99);
}
#[test]
fn seam_quarry_is_visible() {
    let mut h = Animals::seeded(4);
    h.wrap = primitive_shared::wrap::Wrap::round(1024, 0);
    h.spawn(Species::Wolf, EAST).unwrap();
    h.spawn(Species::Deer, WEST).unwrap();
    let (_, target) = h.survey(100.).0[0].quarry.unwrap();
    assert_eq!(target.0 - EAST.0, 0.5);
}
#[test]
fn seam_alarm_reaches_herd() {
    let mut h = Animals::seeded(4);
    h.wrap = primitive_shared::wrap::Wrap::round(1024, 0);
    h.spawn(Species::Deer, EAST).unwrap();
    let id = h.spawn(Species::Deer, WEST).unwrap();
    let a = h.find_mut_for_test(id).unwrap();
    a.target = Some(1);
    a.mind = Mind::Flee;
    assert!(h.survey(100.).0[0].alarm.is_some());
}
#[test]
fn seam_mount_is_within_reach() {
    let (mut h, id) = horse();
    h.wrap = primitive_shared::wrap::Wrap::round(1024, 0);
    h.find_mut_for_test(id).unwrap().position = (1023.75, 21., 0.5);
    assert!(matches!(h.mount(id, 1, WEST), Mounting::Riding { .. }));
}

#[test]
fn a_ridden_horse_takes_damage_when_it_lands_after_a_long_drop() {
    let world = meadow(4);
    let (mut herd, id) = horse();
    assert!(matches!(herd.mount(id, 1, AT), Mounting::Riding { .. }));
    let body = &mut herd.find_mut_for_test(id).unwrap().ride.as_mut().unwrap().body;
    body.y = 28.;
    body.on_ground = false;
    for _ in 0..65 {
        herd.step(&world, &player(AT), 0.05, NOON);
    }
    let a = herd.find(id).unwrap();
    assert!(a.on_ground && a.health < Species::Horse.health());
}

#[test]
fn neighbours_on_different_floors_do_not_push_each_other() {
    let mut h = Animals::seeded(13);
    let a = h.spawn(Species::Deer, AT).unwrap();
    let b = h.spawn(Species::Deer, (AT.0, 25., AT.2)).unwrap();
    h.unstack(&meadow(4));
    assert_eq!(h.find(a).unwrap().at(), AT);
    assert_eq!(h.find(b).unwrap().at(), (AT.0, 25., AT.2));
}

#[test]
fn a_parked_foal_prevents_a_second_birth_and_a_dead_foal_releases_its_mother() {
    let (mut h, mare) = horse();
    let foal = h.bear_young(mare).unwrap();
    h.find_mut_for_test(foal).unwrap().position.0 = 500.;
    h.forget_the_distant(&player(AT));
    assert_eq!(h.parked_count(), 1);
    assert!(h.bear_young(mare).is_none());
    h.parked[0].0.position.0 = 0.5;
    h.unpark(&meadow(5), &player(AT));
    assert!(h.hurt(foal, 10000.).is_some());
    assert!(h.find(mare).unwrap().young.is_none());
}

#[test]
fn a_horses_bags_can_be_fitted_opened_and_removed_across_the_date_line() {
    let (mut h, id) = horse();
    h.wrap = primitive_shared::wrap::Wrap::round(1024, 0);
    h.find_mut_for_test(id).unwrap().position.0 = f64::from(EAST.0);
    assert_eq!(h.tend(id, WEST, Some(primitive_shared::types::BLOCK_SADDLEBAGS)), Tended::Bagged);
    assert!(h.bags_within(id, WEST, 2.).is_some());
    assert!(matches!(h.unbuckle(id, WEST, |_| true), Unbuckled::Bags(_)));
    assert!(!matches!(h.strike(id, WEST, 2., 1.), Struck::Missed));
}

#[test]
fn melee_reaches_the_visible_back_and_not_the_air_below_the_hooves() {
    let (herd, id) = horse();
    let a = herd.find(id).unwrap();
    let y = a.state().y as f32;
    let half = a.species.half_extents().1;
    assert_eq!(a.distance_to_box((AT.0, y + half - 0.01, AT.2)), 0.0);
    assert!(a.distance_to_box((AT.0, y - half - 0.25, AT.2)) > 0.24);
}

#[test]
fn a_milked_ewes_lamb_grows_the_same_over_two_days_parked_or_watched() {
    let world = meadow(8);
    let grow = |park| {
        let mut h = Animals::seeded(12);
        let ewe = h.spawn(Species::Sheep, AT).unwrap();
        h.put_keeping(ewe, husbandry::Keeping { tame: true, trust: 1.0, hunger: 0.0, ..husbandry::Keeping::wild() }, None);
        let lamb = h.bear_young(ewe).unwrap();
        assert_eq!(h.tend(ewe, AT, Some(primitive_shared::types::BLOCK_BOWL)), Tended::Milked);
        h.calendar(0.0);
        if park {
            h.forget_the_distant(&[]);
            h.calendar = Some(2.);
            h.unpark(&world, &player(AT));
        } else {
            h.calendar(2.);
            h.step(&world, &player(AT), 0.05, NOON);
        }
        h.growth(lamb).unwrap()
    };
    let expected = (1. + husbandry::MILKED_LAMB_GROWTH) / youth::GROWN_DAYS;
    assert!((grow(false) - expected).abs() < 1e-5);
    assert!((grow(true) - expected).abs() < 1e-5);
}
