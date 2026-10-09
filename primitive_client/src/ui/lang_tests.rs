use super::*;

/// **A number the English row says is a number every row says**, in
/// the same slots. A translation that dropped `{1}` would tell a Polish
/// player the pit wants logs without saying how many; one that added a
/// `{2}` the server never sends would print the braces.
#[test]
fn every_language_says_the_same_numbers_in_a_notice() {
    let slots = |text: &str| (0..8).filter(|i| text.contains(&format!("{{{i}}}"))).collect::<Vec<_>>();
    for &notice in Notice::ALL {
        let english = slots(Language::English.text(Msg::Notice(notice)));
        for &language in Language::ALL {
            let text = language.text(Msg::Notice(notice));
            assert_eq!(slots(text), english, "{language:?} says other numbers than English in {notice:?}: {text}");
        }
        // ...and the same words: a row that dropped `{who}` would say
        // somebody died without saying who.
        for word in ["{who}", "{cause}"] {
            let english = Language::English.text(Msg::Notice(notice)).contains(word);
            for &language in Language::ALL {
                let text = language.text(Msg::Notice(notice));
                assert_eq!(text.contains(word), english, "{language:?} and English disagree about {word} in {notice:?}: {text}");
            }
        }
        // ...and filled, nothing of the braces is left.
        let filled = said(
            Language::Russian,
            &primitive_shared::notice::Said {
                who: Some("Vasya".to_string()),
                cause: Some("drowned".to_string()),
                ..primitive_shared::notice::Said::new(notice, &[7; 8])
            },
        );
        assert!(!filled.contains('{'), "{notice:?} left a placeholder: {filled}");
    }
}

/// **Another player's death reads in the reader's language**, name and
/// all: it was the server's English in every chat.
#[test]
fn another_players_death_is_told_in_the_readers_language() {
    let death = primitive_shared::notice::Said::death("Vasya", "drowned");
    assert_eq!(said(Language::English, &death), "Vasya drowned");
    assert_eq!(said(Language::Russian, &death), "Vasya утонул");
    assert_eq!(said(Language::Polish, &death), "Vasya utonął");
    let simple = said(Language::SimpleEnglish, &death);
    assert!(!simple.contains("you"), "Simple English told the reader they died: {simple}");
    // A cause the client has never heard of is still printed as sent.
    let odd = primitive_shared::notice::Said::death("Vasya", "was eaten by a grue");
    assert_eq!(said(Language::Russian, &odd), "Vasya was eaten by a grue");
}

/// Every character the interface can print has to have a glyph, or
/// the word comes out as a row of boxes. This is the check that the
/// font and the translations were extended together.
#[test]
fn every_translated_character_has_a_glyph() {
    for line in STRINGS {
        for (language, text) in [
            ("en", line.en),
            ("simple", line.simple),
            ("ru", line.ru),
            ("pl", line.pl),
        ] {
            for c in text.chars() {
                assert!(
                    crate::engine::texture::GLYPHS.contains(c),
                    "{language} {:?} needs a glyph for {c:?}, which the font has not got",
                    text
                );
            }
        }
    }
    for language in Language::ALL {
        for c in language.name().chars() {
            assert!(
                crate::engine::texture::GLYPHS.contains(c),
                "the name of {language:?} needs a glyph for {c:?}"
            );
        }
    }
}

#[test]
fn every_message_has_a_row_in_every_language() {
    for line in STRINGS {
        for language in Language::ALL {
            let text = language.text(line.msg);
            assert!(!text.is_empty(), "{:?} is empty in {language:?}", line.msg);
            assert_ne!(text, "???", "{:?} has no row", line.msg);
        }
    }
}

/// **Every notice the server can send has its words**, in every
/// language: a notice with no row is `???` in the banner, and the server
/// sends codes now, not English (`notice`).
#[test]
fn every_notice_the_server_sends_has_words_in_every_language() {
    for &notice in Notice::ALL {
        for language in Language::ALL {
            assert_ne!(language.text(Msg::Notice(notice)), "???", "{notice:?} has no words in {language:?}");
        }
    }
}

/// **Every trait has a name and every value a word**, in every language,
/// on both ladders -- so the screen that shows them, when it comes, cannot
/// open on a `???`.
#[test]
fn every_trait_and_every_word_for_it_is_said_in_every_language() {
    for kind in Aptitude::ALL {
        for step in 0..=10 {
            let word = aptitude_word(kind, step as f32 / 10.0);
            for language in Language::ALL {
                assert_ne!(language.text(Msg::Aptitude(kind)), "???", "{kind:?} has no name in {language:?}");
                assert_ne!(language.text(word), "???", "{word:?} has no words in {language:?}");
            }
        }
    }
    // A craft's words are not a person's: "master" said of speed was the
    // reason for two ladders.
    assert_ne!(
        Language::English.text(aptitude_word(Aptitude::Clay, 0.9)),
        Language::English.text(aptitude_word(Aptitude::Speed, 0.9))
    );
}

#[test]
fn no_message_is_listed_twice() {
    // A duplicate row makes the second one dead, and the two say
    // different things by the time anybody notices.
    for (i, line) in STRINGS.iter().enumerate() {
        assert!(
            !STRINGS[..i].iter().any(|earlier| earlier.msg == line.msg),
            "{:?} appears twice",
            line.msg
        );
    }
}

/// The numbers a settings row can actually be dialled to, and the
/// three that used to come out wrong in both Slavic languages.
#[test]
fn counting_in_russian_and_polish_uses_the_form_the_number_calls_for() {
    use Language::{English, Polish, Russian};
    for (n, ru, pl) in [
        (1_u64, "чанк", "chunk"),
        (2, "чанка", "chunki"),
        (4, "чанка", "chunki"),
        (5, "чанков", "chunków"),
        // The teens are the exception both languages make.
        (11, "чанков", "chunków"),
        (12, "чанков", "chunków"),
        (14, "чанков", "chunków"),
        (15, "чанков", "chunków"),
        // ...and 21 is where the two rules part company.
        (21, "чанк", "chunków"),
        (22, "чанка", "chunki"),
        (25, "чанков", "chunków"),
        (100, "чанков", "chunków"),
    ] {
        assert_eq!(counted(Russian, n, Msg::Chunks), ru, "{n} in Russian");
        assert_eq!(counted(Polish, n, Msg::Chunks), pl, "{n} in Polish");
    }
    // English takes the row it always took, and a word with no forms
    // of its own falls back to the row as well.
    assert_eq!(counted(English, 1, Msg::Chunks), English.text(Msg::Chunks));
    assert_eq!(counted(Russian, 3, Msg::Paused), Russian.text(Msg::Paused));
}

/// Every form a counted word has is a word the font can draw. The
/// glyph test above walks `STRINGS`, which these are not in.
#[test]
fn every_form_of_a_counted_word_has_a_glyph() {
    for row in COUNTED {
        for form in row.ru.iter().chain(row.pl.iter()) {
            for c in form.chars() {
                assert!(
                    crate::engine::texture::GLYPHS.contains(c),
                    "{form:?} needs a glyph for {c:?}, which the font has not got"
                );
            }
        }
    }
}

#[test]
fn stepping_through_the_languages_wraps_both_ways() {
    let first = Language::ALL[0];
    let last = Language::ALL[Language::ALL.len() - 1];
    assert_eq!(first.step(-1), last);
    assert_eq!(last.step(1), first);
    // ...and every language is reachable from every other.
    let mut at = first;
    for _ in 0..Language::ALL.len() {
        at = at.step(1);
    }
    assert_eq!(at, first, "stepping all the way round should come home");
}

#[test]
fn a_language_names_itself_in_itself() {
    // A list that says "Russian" to somebody who does not read
    // English is a list they cannot use.
    assert_eq!(Language::Russian.name(), "РУССКИЙ");
    assert_eq!(Language::Polish.name(), "POLSKI");
}
