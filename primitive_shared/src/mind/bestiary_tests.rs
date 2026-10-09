use super::*;
use crate::types::{BLOCK_AIR, BLOCK_COPPER_ORE, BLOCK_POPPY, BLOCK_STONE};

#[test]
fn knowledge_only_ever_rises() {
    let mut journal = Bestiary::default();
    let boar = Subject::Creature(Species::Boar);
    assert!(journal.learn(boar, Knowledge::Observed));
    assert!(!journal.learn(boar, Knowledge::Seen), "a glimpse was news about something already watched");
    assert_eq!(journal.knows(boar), Some(Knowledge::Observed));
    assert!(journal.learn(boar, Knowledge::Handled));
    assert!(!journal.learn(boar, Knowledge::Handled), "the same lesson was news twice");
    assert_eq!(journal.knows(boar), Some(Knowledge::Handled));
    assert_eq!(journal.len(), 1);
}

#[test]
fn a_block_is_known_by_its_kind_and_not_by_the_variant_in_hand() {
    let mut journal = Bestiary::default();
    journal.learn(Subject::Block(BLOCK_COPPER_ORE), Knowledge::Handled);
    assert_eq!(journal.knows(Subject::block(BLOCK_COPPER_ORE)), Some(Knowledge::Handled));
    assert_eq!(journal.knows(Subject::block(BLOCK_STONE)), None);
}

#[test]
fn far_off_is_seen_close_and_long_enough_is_observed_and_beyond_sight_is_nothing() {
    assert_eq!(watched(SEEN_WITHIN + 1.0, 1000.0, 0.5), None);
    assert_eq!(watched(f32::NAN, 1000.0, 0.5), None);
    assert_eq!(watched(SEEN_WITHIN, 0.0, 0.5), Some(Knowledge::Seen));
    assert_eq!(watched(OBSERVED_WITHIN + 1.0, 1000.0, 0.5), Some(Knowledge::Seen), "watched from too far to learn habits");
    assert_eq!(watched(OBSERVED_WITHIN, 1.0, 0.5), Some(Knowledge::Seen), "a glance taught habits");
    assert_eq!(watched(OBSERVED_WITHIN, OBSERVE_SECONDS, 0.5), Some(Knowledge::Observed));
}

#[test]
fn a_sharper_mind_learns_habits_sooner() {
    assert!(observe_seconds(1.0) < observe_seconds(0.5));
    assert!(observe_seconds(0.5) < observe_seconds(0.0));
    assert_eq!(observe_seconds(f32::NAN), observe_seconds(0.0));
    let quick = observe_seconds(0.9);
    assert_eq!(watched(5.0, quick, 0.9), Some(Knowledge::Observed));
    assert_eq!(watched(5.0, quick, 0.1), Some(Knowledge::Seen));
}

#[test]
fn a_friends_journal_teaches_habits_but_not_the_hunt() {
    let mut hunter = Bestiary::default();
    hunter.learn(Subject::Creature(Species::Boar), Knowledge::Handled);
    hunter.learn(Subject::Creature(Species::Hare), Knowledge::Seen);
    let mut reader = Bestiary::default();
    reader.learn(Subject::Creature(Species::Hare), Knowledge::Observed);
    assert_eq!(reader.copy_from(&hunter), 1, "only the boar was news");
    assert_eq!(reader.knows(Subject::Creature(Species::Boar)), Some(Knowledge::Observed));
    assert_eq!(reader.knows(Subject::Creature(Species::Hare)), Some(Knowledge::Observed), "reading made the reader forget");
}

#[test]
fn a_damaged_file_comes_back_with_each_subject_once_at_its_best() {
    let mut journal = Bestiary {
        entries: vec![
            (Subject::Creature(Species::Hare), Knowledge::Seen),
            (Subject::Creature(Species::Hare), Knowledge::Handled),
            (Subject::Creature(Species::Hare), Knowledge::Observed),
        ],
    };
    journal.sanitize();
    assert_eq!(journal.entries(), &[(Subject::Creature(Species::Hare), Knowledge::Handled)]);
}

#[test]
fn breaking_an_ore_a_rock_or_a_flower_teaches_it_and_breaking_rubble_or_air_does_not() {
    assert_eq!(handled_by_breaking(BLOCK_COPPER_ORE), Some(Subject::Block(BLOCK_COPPER_ORE)));
    assert_eq!(handled_by_breaking(BLOCK_STONE), Some(Subject::Block(BLOCK_STONE)));
    assert_eq!(handled_by_breaking(BLOCK_POPPY), Some(Subject::Block(BLOCK_POPPY)));
    let (rock, _) = crate::ground::rock_of(BLOCK_STONE).expect("stone is a rock");
    assert_eq!(handled_by_breaking(rock.cobble), None, "rubble was taken for the rock");
    assert_eq!(handled_by_breaking(rock.pebble), None);
    assert_eq!(handled_by_breaking(BLOCK_AIR), None);
}
