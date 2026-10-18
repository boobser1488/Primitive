use super::*;
use primitive_shared::types::ALL_BLOCK_IDS;

fn assert_printable(what: &str, text: &str) {
    assert!(!text.is_empty(), "{what} is empty");
    assert!(!text.contains('_'), "{what} {text:?} still reads like an identifier");
    assert_eq!(text.trim(), text, "{what} {text:?} has spaces at an end, which `fit` measures");
    for c in text.chars() {
        assert!(
            crate::engine::texture::GLYPHS.contains(c),
            "{what} {text:?} needs a glyph for {c:?}, which the font has not got -- add the letter to `font::ORDER` or say it another way"
        );
    }
}

/// Walks `Species::ALL`, so a new animal is a red test the day it is
/// added rather than an identifier on somebody's screen -- and the young,
/// through `youth::young_name`, so a species that starts breeding needs a
/// word for its young in all four languages too.
#[test]
fn every_biome_has_a_name_in_every_language() {
    for &biome in primitive_shared::worldgen::Biome::ALL {
        let row = BIOMES.iter().find(|row| row.id == biome.name()).unwrap_or_else(|| panic!("no name in `BIOMES` for {biome:?}"));
        for &language in Language::ALL {
            assert_printable(&format!("{biome:?} in {language:?}"), row.in_language(language));
        }
    }
}

/// **Read off the server's own sources**, because the causes are
/// literals scattered through it -- a fall in `survival`, rock in
/// `falling`, a tree in `lib` -- and there is no list of them to walk. A
/// new `hurt(.., "was ...")` with no row here is a death a Russian
/// player reads in English, which is what this table was written to end.
#[test]
fn every_death_the_server_can_write_has_words_in_every_language() {
    let sources = [
        include_str!("../../../primitive_server/src/lib.rs"),
        include_str!("../../../primitive_server/src/logic/survival.rs"),
        include_str!("../../../primitive_server/src/logic/falling.rs"),
        include_str!("../../../primitive_server/src/logic/horses.rs"),
        include_str!("../../../primitive_server/src/logic/api_impl.rs"),
    ];
    let starts = ["\"was ", "\"died ", "\"fell ", "\"drowned\"", "\"starved\"", "\"froze ", "\"burned ", "\"bled ", "\"choked ", "\"ran into ", "\"ate something", "\"drank "];
    let mut found = 0;
    for source in sources {
        // Not a comment, and not a test's own words: an assertion's
        // message ("burned by no fire") is not a way to die.
        let words = |line: &&str| {
            let line = line.trim_start();
            !line.starts_with("//") && !line.contains("assert") && !line.contains("expect(") && !line.contains("panic!")
        };
        for line in source.lines().filter(words) {
            for start in starts {
                let Some(at) = line.find(start) else { continue };
                let rest = &line[at + 1..];
                let Some(end) = rest.find('"') else { continue };
                let cause = &rest[..end];
                // Words about the code rather than a death.
                if cause.contains('?') || cause.ends_with(" possible") || cause.ends_with(" working") || cause.contains("alive") || cause == "was broken" {
                    continue;
                }
                found += 1;
                if let Some(who) = cause.strip_suffix("{}") {
                    assert_eq!(who, STRUCK_DOWN_BY, "a cause that names somebody is not the one this file knows how to say");
                    continue;
                }
                for &language in Language::ALL {
                    let said = death_cause(cause, language);
                    assert!(
                        language == Language::English || said != cause,
                        "{cause:?} has no words in {language:?} -- add a row to `CAUSES`",
                    );
                }
            }
        }
    }
    assert!(found >= 15, "only {found} causes found in the server: the scan has stopped seeing them");
    for row in CAUSES {
        for &language in Language::ALL {
            assert_printable(&format!("{} in {language:?}", row.id), row.in_language(language));
        }
    }
}

#[test]
fn every_species_has_a_name_in_every_language() {
    use primitive_shared::animals::Species;
    for &species in Species::ALL {
        let ids = std::iter::once(species.name()).chain(primitive_shared::youth::young_name(species));
        for id in ids {
            let row = ANIMALS.iter().find(|row| row.id == id).unwrap_or_else(|| panic!("no name in `ANIMALS` for {id}"));
            for language in Language::ALL {
                assert_printable(&format!("the {id} in {language:?}"), row.in_language(*language));
            }
        }
        // ...and the young's name is not the adult's, in any language:
        // a row copied and not changed would pass the line above.
        if primitive_shared::youth::young_name(species).is_some() {
            for language in Language::ALL {
                assert_ne!(young(species, *language), animal(species, *language), "{} in {language:?}", species.name());
            }
        }
    }
    for (i, row) in ANIMALS.iter().enumerate() {
        let known = Species::ALL
            .iter()
            .any(|&s| s.name() == row.id || primitive_shared::youth::young_name(s) == Some(row.id));
        assert!(known, "`ANIMALS` names {:?}, which is no animal", row.id);
        assert!(!ANIMALS[..i].iter().any(|earlier| earlier.id == row.id), "{:?} is in `ANIMALS` twice", row.id);
    }
}

/// Every animal that can kill somebody is named in their language when it
/// does, and the English is exactly what the server sent.
#[test]
fn an_animal_death_is_told_in_the_players_language() {
    use primitive_shared::animals::Species;
    for &species in Species::ALL.iter().filter(|s| s.damage() > 0.0) {
        let cause = species.death_cause();
        assert_eq!(Species::of_death_cause(cause), Some(species), "{cause:?} named nobody");
        assert_eq!(death_cause(cause, Language::English), cause, "the English changed");
        for language in Language::ALL {
            let told = death_cause(cause, *language);
            assert_printable(&format!("the {} death in {language:?}", species.name()), &told);
            if *language != Language::English {
                assert_ne!(told, cause, "the {} death was left in English for {language:?}", species.name());
            }
        }
    }
    // ...and what no table knows goes through untouched -- a mod's own
    // way to die, say -- rather than coming out blank.
    assert_eq!(death_cause("was eaten by a grue", Language::Russian), "was eaten by a grue");
}

/// Walks the shared table rather than this one, so a block added in
/// `primitive_shared` without a name here is caught the day it lands.
#[test]
fn every_block_has_a_name_in_every_language() {
    let mut missing = Vec::new();
    for &(_, id) in ALL_BLOCK_IDS {
        match block_row(id) {
            Some(row) => {
                for language in Language::ALL {
                    assert_printable(&format!("{id} in {language:?}"), row.in_language(*language));
                }
            }
            None => missing.push(id),
        }
    }
    assert!(missing.is_empty(), "no name in `ui::names::BLOCKS` for {missing:?}");
}

#[test]
fn every_recipe_has_a_name_in_every_language() {
    let mut missing = Vec::new();
    // A retired row is never drawn, so it is not owed a name (see the
    // note on `names::RECIPES`).
    for recipe in primitive_shared::crafting::RECIPES.iter().filter(|r| !primitive_shared::crafting::is_retired(r)) {
        match recipe_row(recipe.name) {
            Some(row) => {
                for language in Language::ALL {
                    assert_printable(&format!("recipe {:?} in {language:?}", recipe.name), row.in_language(*language));
                }
            }
            None => missing.push(recipe.name),
        }
    }
    missing.dedup();
    assert!(missing.is_empty(), "no name in `ui::names::RECIPES` for {missing:?}");
}

/// **A block's name is a lookup key, so it cannot hold a space.**
/// `blocks.toml` is keyed by it and so is the relief table; `/give`
/// takes it as one argument and a command splits on spaces. One block
/// was written `"roasted grubs"` -- the only one of five hundred --
/// and it drew the magenta placeholder, because the picture was filed
/// under `roasted_grubs` and nothing ever asked for that.
#[test]
fn a_block_identifier_is_one_word_because_everything_looks_it_up_by_it() {
    for &(_, id) in ALL_BLOCK_IDS {
        assert!(
            !id.contains(char::is_whitespace),
            "the block {id:?} has a space in its name: `blocks.toml` and `/give` cannot spell it"
        );
    }
}

/// A row for a block that no longer exists is a translation somebody
/// will keep fixing for nothing, and a row listed twice is dead after
/// the first -- the two say different things by the time anybody
/// notices, as `lang` has it.
#[test]
fn no_name_is_for_a_thing_that_does_not_exist_or_is_listed_twice() {
    for (i, row) in BLOCKS.iter().enumerate() {
        // "set_down" is a real block with no entry in `ALL_BLOCK_IDS`
        // on purpose: that table is also the anti-cheat's list of what a
        // `SetBlock` may carry, and a thing set down by hand is only ever
        // made by the server from the item in the hand. Its name is still
        // what the player reads when looking at one.
        let known = row.id == "set_down" || ALL_BLOCK_IDS.iter().any(|&(_, id)| id == row.id);
        assert!(known, "`BLOCKS` names {:?}, which is not a block", row.id);
        assert!(!BLOCKS[..i].iter().any(|earlier| earlier.id == row.id), "{:?} is in `BLOCKS` twice", row.id);
    }
    for (i, row) in RECIPES.iter().enumerate() {
        assert!(
            primitive_shared::crafting::RECIPES.iter().any(|recipe| recipe.name == row.id),
            "`RECIPES` names {:?}, which is not a recipe",
            row.id
        );
        assert!(!RECIPES[..i].iter().any(|earlier| earlier.id == row.id), "{:?} is in `RECIPES` twice", row.id);
    }
}

#[test]
fn every_condition_the_rules_can_print_is_translated() {
    use primitive_shared::body::Water;
    use primitive_shared::tools;
    use primitive_shared::types::{barrel_of, jug_of};
    let mut stacks = Vec::new();
    for water in [Water::Fresh, Water::Standing, Water::Salt] {
        stacks.push(jug_of(water));
        stacks.push(barrel_of(water, 1));
    }
    for &(block, _) in ALL_BLOCK_IDS {
        // Clay at every stage of drying, and wood at every stage of
        // seasoning.
        if primitive_shared::clay::is_raw_pottery(block) {
            use primitive_shared::clay::{with_dryness, Dryness};
            stacks.extend([Dryness::Wet, Dryness::LeatherHard, Dryness::BoneDry].map(|d| with_dryness(block, d)));
        }
        // ...and a plant dug up whole, at every stage of wilting.
        if primitive_shared::garden::transplantable(block) {
            let kind = primitive_shared::types::block_kind(block);
            stacks.extend((primitive_shared::garden::FIRST_STAGE..=primitive_shared::garden::LAST_STAGE).map(|stage| {
                kind | (primitive_shared::types::BlockId::from(stage) << primitive_shared::types::VARIANT_SHIFT)
            }));
        }
        if primitive_shared::wood::is_log(block) {
            let mut log = primitive_shared::wood::green(block);
            for _ in 0..primitive_shared::wood::GREENEST {
                stacks.push(log);
                log = primitive_shared::wood::season_a_stage(log);
            }
        }
        if !tools::takes_an_edge(block) {
            continue;
        }
        for step in 0..=tools::BLUNTEST {
            stacks.push(tools::with_edge(block, step));
            if tools::can_be_steeled(block) {
                stacks.push(tools::with_edge(tools::steeled(block), step));
            }
        }
    }
    let mut seen = 0;
    for block in stacks {
        let Some(label) = rules_label(block) else {
            continue;
        };
        seen += 1;
        let row = CONDITIONS.iter().find(|row| row.id == label);
        assert!(row.is_some(), "the rules print {label:?}, and `CONDITIONS` has no row for it");
        for language in Language::ALL {
            assert_printable(&format!("condition {label:?} in {language:?}"), row.unwrap().in_language(*language));
        }
    }
    assert!(seen >= CONDITIONS.len(), "the walk found {seen} labels -- it is no longer reaching the rules");
}

#[test]
fn a_russian_player_is_told_the_russian_name_and_the_save_still_says_the_identifier() {
    use primitive_shared::types::BLOCK_FLINT;
    assert_eq!(block(BLOCK_FLINT, Language::Russian), "Кремень");
    assert_eq!(block(BLOCK_FLINT, Language::English), "Flint");
    assert_eq!(block_name(BLOCK_FLINT), "flint", "the identifier is the save format and must not move");
}

#[test]
fn a_search_finds_a_block_by_any_language_and_by_its_identifier() {
    for query in ["flint_knife", "flint knife", "кремнёвый нож", "krzemienny", "нож"] {
        assert!(block_found("flint_knife", query), "{query:?} does not find the flint knife");
    }
    assert!(!block_found("flint_knife", "топор"));
    assert!(!block_found("vessel", "tin"), "a word's middle is not a match: melTINg pot");
    assert!(recipe_found("hone", "заточка"));
}

#[test]
fn a_block_with_no_row_is_drawn_readable_rather_than_as_nothing() {
    assert_eq!(identified("not_a_block_yet", Language::Polish), "not a block yet");
}
