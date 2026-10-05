use super::*;
use crate::worldgen::{PlanetSize, Preset, Scale, WorldGen, Zone};
use std::collections::HashSet;

fn every_name(tongue: Tongue) -> Vec<String> {
    let mut out = Vec::new();
    for kind in [Kind::Continent, Kind::Sea, Kind::Range, Kind::River, Kind::Region(Country::Desert)] {
        for index in 0..roots(kind).len() {
            out.push(name(kind, index, tongue));
        }
    }
    out
}

#[test]
fn there_are_more_than_five_hundred_different_names_in_every_language() {
    for tongue in Tongue::ALL {
        let names = every_name(tongue);
        let unique: HashSet<&String> = names.iter().collect();
        assert!(unique.len() >= 500, "{tongue:?} has {} different names", unique.len());
        assert_eq!(unique.len(), names.len(), "{tongue:?} says two places the same way");
    }
    assert_eq!(CONTINENTS.len(), 60, "the owner asked for about sixty continents");
}

#[test]
fn no_root_is_in_two_lists() {
    let mut seen = HashSet::new();
    for list in [CONTINENTS, SEAS, RANGES, RIVERS, REGIONS] {
        for root in list {
            assert!(seen.insert(root.to_lowercase()), "{root} is in two lists, so two places share it");
        }
    }
}

#[test]
fn every_root_is_written_in_the_alphabet_the_rule_can_spell() {
    for list in [CONTINENTS, SEAS, RANGES, RIVERS, REGIONS] {
        for root in list {
            assert!(
                root.to_lowercase().chars().all(|c| "abdefghiklmnoprstuvyz".contains(c)),
                "{root} has a letter `spell` would copy through untouched"
            );
        }
    }
}

#[test]
fn a_name_is_spelled_by_rule_in_every_alphabet() {
    assert_eq!(spell("Kessavar", Tongue::Russian), "Кессавар");
    assert_eq!(spell("Shennevar", Tongue::Polish), "Szennewar");
    assert_eq!(spell("Merrodai", Tongue::Russian), "Мерродай");
    assert_eq!(spell("Merrodai", Tongue::Polish), "Merrodaj");
    assert_eq!(spell("Ezmeri", Tongue::Russian), "Эзмери");
    assert_eq!(spell("Yaldari", Tongue::Russian), "Яльдари");
    assert_eq!(spell("Tessal", Tongue::Russian), "Тессаль");
    assert_eq!(spell("Zhelmoran", Tongue::Polish), "Żelmoran");
    assert_eq!(spell("Abrakhel", Tongue::English), "Abrakhel");
    assert_eq!(name(Kind::Sea, 0, Tongue::Russian), "море Ильмара");
    assert_eq!(name(Kind::Range, 0, Tongue::Simple), "Torkun Mountains");
}

/// The accidents a rule can make out of innocent roots: the words a
/// reader of Russian or Polish would laugh at, or wince at, on a map.
#[test]
fn no_name_says_something_rude_in_any_language() {
    let rude = [
        "хуй", "хуе", "хуи", "пизд", "жоп", "бля", "ебл", "ебу", "сук", "сра", "говн", "дерьм", "залуп", "мудак", "тошн",
        "chuj", "kurw", "pizd", "dup", "jeb", "gówn", "sra", "kutas", "pierd", "cip", "huj", "zjeb",
        "fuck", "shit", "cunt", "piss", "dick", "cock", "merde", "pillu",
    ];
    for tongue in Tongue::ALL {
        for name in every_name(tongue).iter().chain(
            [Kind::Region(Country::Ice), Kind::Region(Country::Forest), Kind::Region(Country::Marsh)]
                .iter()
                .flat_map(|&kind| (0..REGIONS.len()).map(move |i| super::name(kind, i, tongue)))
                .collect::<Vec<_>>()
                .iter(),
        ) {
            let lower = name.to_lowercase();
            for word in rude {
                assert!(!lower.contains(word), "{name:?} ({tongue:?}) has {word:?} in it");
            }
        }
    }
}

#[test]
fn every_name_is_in_the_font() {
    // The font's letters, copied from `engine::font::ORDER` on the
    // client, which this crate cannot see; the client's own test holds
    // every interface string to the real table.
    let font = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz \
        АБВГДЕЖЗИЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯЁабвгдежзийклмнопрстуфхцчшщъыьэюяёĄąĆćĘęŁłŃńÓóŚśŹźŻż";
    for tongue in Tongue::ALL {
        for name in every_name(tongue) {
            assert!(name.chars().all(|c| font.contains(c)), "{name:?} has a letter the font cannot draw");
        }
    }
}

#[test]
fn a_world_name_is_one_to_three_words_and_the_same_roll_is_the_same_name() {
    for roll in 0..200u64 {
        for tongue in Tongue::ALL {
            let one = world_name(roll, tongue);
            assert_eq!(one, world_name(roll, tongue));
            let words = one.split(' ').count();
            assert!((1..=3).contains(&words), "{one:?}");
        }
    }
    let names: HashSet<String> = (0..200u64).map(|roll| world_name(roll, Tongue::English)).collect();
    assert!(names.len() > 190, "two hundred rolls gave only {} names", names.len());
}

fn small_planet(seed: u32) -> PlanetMap {
    WorldGen::with_planet(seed, Preset::Normal, Zone::Temperate, Scale::Planet, PlanetSize::Small)
        .planet_overview(72, 36)
        .expect("a planet")
}

#[test]
fn continents_of_one_planet_never_share_a_name_and_one_seed_is_one_atlas() {
    for seed in [1u32, 7, 1337] {
        let map = small_planet(seed);
        let labels = label_planet(seed, &map);
        assert_eq!(labels, label_planet(seed, &map), "seed {seed} named its planet two ways");
        let continents: Vec<usize> =
            labels.iter().filter(|l| l.kind == Kind::Continent).map(|l| l.index).collect();
        assert!(!continents.is_empty(), "seed {seed} has no continent to name");
        let unique: HashSet<usize> = continents.iter().copied().collect();
        assert_eq!(unique.len(), continents.len(), "seed {seed} named two continents alike");
        assert!(labels.iter().any(|l| l.kind == Kind::Sea), "seed {seed} has no sea to name");
    }
}

#[test]
fn a_continent_is_named_on_its_own_land() {
    let map = small_planet(7);
    for label in label_planet(7, &map).iter().filter(|l| l.kind == Kind::Continent) {
        let row = ((90.0 - label.latitude) / 180.0 * map.rows as f32) as usize;
        let column = ((label.longitude + 180.0) / 360.0 * map.columns as f32) as usize;
        assert!(map.at(column.min(map.columns - 1), row.min(map.rows - 1)).land, "{label:?} is written in the sea");
    }
}
