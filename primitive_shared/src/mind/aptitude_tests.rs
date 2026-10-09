use super::*;

#[test]
fn a_birth_roll_makes_no_one_better_at_everything() {
    for seed in 0..500u64 {
        let d = deviations(seed);
        let sum: f32 = d.iter().sum();
        assert!(sum.abs() < 1e-5, "seed {seed}: deviations {d:?} do not compensate one another");
        assert!(d.iter().all(|x| x.abs() <= SPREAD + 1e-6), "seed {seed}: a deviation past the spread: {d:?}");
        assert!(d.iter().any(|x| *x > 0.0) && d.iter().any(|x| *x < 0.0), "seed {seed}: nothing traded for anything");
    }
}

#[test]
fn the_same_player_is_the_same_person_in_one_world_and_a_different_one_in_another() {
    let uuid = 0x1234_5678_9abc_def0_0fed_cba9_8765_4321u128;
    assert_eq!(Aptitudes::rolled(seed_for(7, uuid)), Aptitudes::rolled(seed_for(7, uuid)));
    assert_ne!(Aptitudes::rolled(seed_for(7, uuid)), Aptitudes::rolled(seed_for(8, uuid)));
    assert_ne!(Aptitudes::rolled(seed_for(7, uuid)), Aptitudes::rolled(seed_for(7, uuid + 1)));
}

#[test]
fn the_crafts_are_not_rolled_and_start_equal() {
    let traits = Aptitudes::rolled(99);
    for kind in Aptitude::CRAFTS {
        assert_eq!(traits.skill(kind), Skill::base(kind), "{kind:?} was handed a talent at birth");
    }
}

#[test]
fn a_roll_is_made_once_and_never_again() {
    let mut traits = Aptitudes::default();
    assert!(!traits.is_rolled());
    assert!(traits.ensure(1));
    let first = traits.clone();
    assert!(!traits.ensure(2), "a second roll was made over the first");
    assert_eq!(traits, first);
}

#[test]
fn a_practice_before_the_roll_does_not_cost_the_roll() {
    let mut traits = Aptitudes::default();
    traits.practise(Aptitude::Combat, 1.0);
    assert!(traits.ensure(5), "the practice was taken for a roll");
}

#[test]
fn practice_approaches_the_ceiling_and_never_passes_it() {
    let mut skill = Skill::base(Aptitude::Clay);
    let mut last = skill.value;
    for _ in 0..20_000 {
        skill = grow(skill, MAX_EFFORT);
        assert!(skill.value >= last, "practice made a craft worse");
        assert!(skill.value <= skill.ceiling, "practice went through the ceiling");
        last = skill.value;
    }
    assert!(skill.ceiling - skill.value < 0.01, "a lifetime of practice stopped short: {}", skill.value);
}

#[test]
fn the_first_practices_teach_more_than_the_last() {
    let fresh = Skill::base(Aptitude::Wood);
    let seasoned = Skill { value: 0.9, ..fresh };
    let early = grow(fresh, 1.0).value - fresh.value;
    let late = grow(seasoned, 1.0).value - seasoned.value;
    assert!(early > late * 5.0, "the last tenth cost what the first did: {early} against {late}");
}

#[test]
fn two_half_practices_are_worth_one_whole_one() {
    let skill = Skill::base(Aptitude::Metal);
    let whole = grow(skill, 1.0).value;
    let halves = grow(grow(skill, 0.5), 0.5).value;
    assert!((whole - halves).abs() < 1e-6, "slicing the effort changed what was learned");
}

#[test]
fn a_nonsense_effort_teaches_nothing_or_at_most_the_cap() {
    let skill = Skill::base(Aptitude::Food);
    assert_eq!(grow(skill, f32::NAN), skill);
    assert_eq!(grow(skill, -3.0), skill);
    assert_eq!(grow(skill, 1e9).value, grow(skill, MAX_EFFORT).value);
}

#[test]
fn nothing_is_forgotten_inside_the_grace() {
    let skill = Skill { value: 0.7, ..Skill::base(Aptitude::Stone) };
    let after = forget(skill, GRACE_SECONDS * 0.99);
    assert_eq!(after.value, 0.7, "an evening on another craft cost this one");
}

#[test]
fn past_the_grace_half_of_what_was_learned_goes_in_a_half_life() {
    let skill = Skill { value: 0.7, ..Skill::base(Aptitude::Stone) };
    let after = forget(skill, GRACE_SECONDS + HALF_LIFE_SECONDS);
    let expected = CRAFT_BASE + (0.7 - CRAFT_BASE) * 0.5;
    assert!((after.value - expected).abs() < 1e-4, "{} against {expected}", after.value);
}

#[test]
fn forgetting_in_small_steps_is_forgetting_in_one() {
    // Twenty ticks a second for an hour past the grace, against one call:
    // the idle counter is capped exactly so that this still holds.
    let skill = Skill { value: 0.8, ..Skill::base(Aptitude::Leather) };
    let mut ticked = forget(skill, GRACE_SECONDS);
    for _ in 0..(20 * 3600) {
        ticked = forget(ticked, 0.05);
    }
    let once = forget(skill, GRACE_SECONDS + 3600.0);
    assert!((ticked.value - once.value).abs() < 1e-3, "{} against {}", ticked.value, once.value);
}

#[test]
fn nothing_is_ever_forgotten_below_where_the_player_started() {
    let skill = Skill { value: 0.9, ..Skill::base(Aptitude::Clay) };
    let after = forget(skill, 1e9);
    assert!(after.value >= skill.floor);
    assert!((after.value - skill.floor).abs() < 1e-3);
}

#[test]
fn practice_starts_the_grace_again() {
    let mut traits = Aptitudes::rolled(3);
    traits.practise(Aptitude::Wood, 50.0);
    traits.live(GRACE_SECONDS * 0.9);
    traits.practise(Aptitude::Wood, 1.0);
    let before = traits.value(Aptitude::Wood);
    traits.live(GRACE_SECONDS * 0.9);
    assert_eq!(traits.value(Aptitude::Wood), before, "a craft kept up was forgotten anyway");
}

#[test]
fn a_death_takes_part_of_the_training_and_more_of_the_body_than_of_the_hands() {
    let mut traits = Aptitudes::rolled(11);
    for _ in 0..40 {
        traits.practise(Aptitude::Combat, MAX_EFFORT);
        traits.practise(Aptitude::Metal, MAX_EFFORT);
    }
    let fight = traits.skill(Aptitude::Combat);
    let smith = traits.skill(Aptitude::Metal);
    traits.on_death();
    let fight_lost = (fight.value - traits.value(Aptitude::Combat)) / (fight.value - fight.floor);
    let smith_lost = (smith.value - traits.value(Aptitude::Metal)) / (smith.value - smith.floor);
    assert!((fight_lost - DEATH_LOSS_BODY).abs() < 1e-4);
    assert!((smith_lost - DEATH_LOSS_LEARNED).abs() < 1e-4);
    assert!(traits.value(Aptitude::Metal) > smith.floor, "a death wiped a craft");
}

#[test]
fn a_death_never_goes_below_the_floor() {
    let mut traits = Aptitudes::rolled(12);
    for _ in 0..50 {
        traits.on_death();
    }
    for kind in Aptitude::ALL {
        let skill = traits.skill(kind);
        assert!(skill.value >= skill.floor, "{kind:?} died below where it started");
    }
}

#[test]
fn a_damaged_file_comes_back_in_range_with_each_trait_once() {
    let mut traits = Aptitudes::rolled(4);
    traits.skills.push((Aptitude::Speed, Skill { value: 5.0, floor: 0.2, ceiling: 0.6, idle: -1.0 }));
    traits.skills.insert(0, (Aptitude::Clay, Skill { value: f32::NAN, floor: 0.1, ceiling: 1.0, idle: 0.0 }));
    traits.skills.push((Aptitude::Wood, Skill { value: 0.5, floor: 0.9, ceiling: 0.4, idle: 1e12 }));
    traits.sanitize();
    let speeds = traits.skills.iter().filter(|(k, _)| *k == Aptitude::Speed).count();
    assert_eq!(speeds, 1, "a trait was kept twice");
    assert_eq!(traits.skill(Aptitude::Clay), Skill::base(Aptitude::Clay));
    for kind in Aptitude::ALL {
        let s = traits.skill(kind);
        assert!(0.0 <= s.floor && s.floor <= s.value && s.value <= s.ceiling && s.ceiling <= 1.0, "{kind:?}: {s:?}");
        assert!((0.0..=GRACE_SECONDS).contains(&s.idle), "{kind:?}: {s:?}");
    }
}

#[test]
fn every_value_has_a_word_and_the_words_climb_with_it() {
    assert_eq!(word(f32::NAN), Word::Poor);
    assert_eq!(word(-1.0), Word::Poor);
    assert_eq!(word(2.0), Word::Superb);
    let mut last = Word::Poor;
    for step in 0..=100 {
        let w = word(step as f32 / 100.0);
        assert!(w >= last, "the words went down as the value went up");
        last = w;
    }
    assert_eq!(last, Word::Superb);
}

#[test]
fn a_new_player_is_called_ordinary_in_person_and_a_beginner_at_every_craft() {
    let traits = Aptitudes::rolled(21);
    for kind in Aptitude::PERSONAL {
        assert_eq!(word(traits.value(kind)), Word::Fair, "{kind:?} was born at the edge of a word");
    }
    for kind in Aptitude::CRAFTS {
        assert_eq!(word(traits.value(kind)), Word::Poor);
    }
}
