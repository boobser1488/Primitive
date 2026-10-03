//! **What a body feels, in the words it would say it in.**
//!
//! The pack's health page read "health 85%, food 41%, water 23%, warmth
//! 17C, recovery x0.92, diet 3/4", the HUD said "20/20", the pack said
//! "268 kg carried, speed 15%" and a recipe said "50%". Nobody knows their
//! hunger to the per cent or their skin to the degree; they know that they
//! are hungry, that they are shivering, that the pack is very heavy. A
//! number on every gauge is an instrument panel strapped to a stone-age
//! body, and it turns every decision into arithmetic -- "eat at 40%" --
//! where the game wants a judgement.
//!
//! So every reading is a state, and the states are cut where the rules
//! underneath them change: the hunger words where the body starts to pay
//! for an empty stomach, the load words exactly at `load::Burden`'s lines.
//! The numbers are still there for whoever wants them -- the setting
//! "detailed numbers" (`ClientSettings::detailed_numbers`, off by default)
//! brings every one back -- because a player tuning a build, or reporting
//! a bug, is reading an instrument and should have one.
//!
//! Rejected: **numbers with a word beside them** ("41% hungry"). It keeps
//! the arithmetic and adds a word nobody reads, and it is twice as wide in
//! a column that has room for one.

use crate::ui::lang::Msg;

/// Health, from the fraction left: whole, hurt, badly hurt, dying.
///
/// "Dying" under a fifth, which is two hits of a wolf on a twenty-point
/// body -- the point at which running is no longer a choice but the only
/// one.
pub fn health(fraction: f32) -> Msg {
    let f = if fraction.is_finite() { fraction } else { 1.0 };
    if f >= 0.95 {
        Msg::StateWhole
    } else if f >= 0.5 {
        Msg::StateHurt
    } else if f >= 0.2 {
        Msg::StateBadlyHurt
    } else {
        Msg::StateDying
    }
}

/// The same four states, in the words the HUD's health well has room for.
///
/// **Short forms, because the well is where "20/20" stood**: five letters
/// at the size the figure was drawn at. The body page's words ("тяжело
/// ранен", "при смерти") fitted into it came out at a third of the size --
/// a pixel of the font to a pixel of the screen, which is a smudge -- so
/// the HUD says the same state in the shortest word that still says it.
pub fn health_short(fraction: f32) -> Msg {
    match health(fraction) {
        Msg::StateWhole => Msg::HudWhole,
        Msg::StateHurt => Msg::HudHurt,
        Msg::StateBadlyHurt => Msg::HudBadlyHurt,
        _ => Msg::HudDying,
    }
}

/// The stomach, from the nourishment bar: fed, hungry, weak with hunger.
///
/// Weak only at empty, because that is where the body starts to pay
/// (`food::Starvation`): an empty bar is weaker blows, less breath and a
/// colder body, and a word that said so earlier would be a lie the player
/// learns to ignore.
pub fn hunger(nourishment: f32) -> Msg {
    let n = if nourishment.is_finite() { nourishment } else { 1.0 };
    if n > 0.4 {
        Msg::StateFed
    } else if n > 0.0 {
        Msg::StateHungry
    } else {
        Msg::StateStarving
    }
}

/// Water, from the hydration bar: watered, thirsty, parched, dehydrated.
pub fn thirst(hydration: f32) -> Msg {
    let h = if hydration.is_finite() { hydration } else { 1.0 };
    if h > 0.6 {
        Msg::StateWatered
    } else if h > 0.25 {
        Msg::StateThirsty
    } else if h > 0.0 {
        Msg::StateParched
    } else {
        Msg::StateDehydrated
    }
}

/// Breath, from the stamina tank: easy, out of breath, spent.
pub fn breath(stamina: f32) -> Msg {
    let s = if stamina.is_finite() { stamina } else { 1.0 };
    if s > 0.6 {
        Msg::StateBreathEasy
    } else if s > 0.15 {
        Msg::StateWinded
    } else {
        Msg::StateSpent
    }
}

/// Tiredness, 0 fresh .. 1 finished: rested, tired, worn out.
pub fn tiredness(fatigue: f32) -> Msg {
    let f = if fatigue.is_finite() { fatigue } else { 0.0 };
    if f < 0.5 {
        Msg::StateRested
    } else if f < 0.8 {
        Msg::StateTired
    } else {
        Msg::StateWornOut
    }
}

/// Warmth, off the skin and what the server calls it.
///
/// **The cold has three words and `Comfort` has two cold states**, so the
/// skin temperature splits the milder one: a chill that is only felt
/// ("chilly") and one the body is already fighting ("shivering"), halfway
/// between `body::CHILLED` and `body::FREEZING`. Read off the server's
/// comfort first so the words can never say "comfortable" while the HUD's
/// thermometer warns.
pub fn warmth(comfort: primitive_shared::body::Comfort, skin_c: f32) -> Msg {
    use primitive_shared::body::{Comfort, CHILLED, FREEZING};
    match comfort {
        Comfort::Freezing => Msg::StateFreezing,
        Comfort::Cold if skin_c.is_finite() && skin_c < (CHILLED + FREEZING) / 2.0 => Msg::StateShivering,
        Comfort::Cold => Msg::StateChilly,
        Comfort::Comfortable => Msg::StateComfortable,
        Comfort::Warm => Msg::StateHot,
        Comfort::Scorching => Msg::StateOverheated,
    }
}

/// Wetness, 0 dry .. 1 soaked.
pub fn wetness(wet: f32) -> Msg {
    let w = if wet.is_finite() { wet } else { 0.0 };
    if w < 0.15 {
        Msg::StateDry
    } else if w < 0.6 {
        Msg::StateDamp
    } else {
        Msg::StateSoaked
    }
}

/// Dirt, 0 clean .. 1 caked.
pub fn dirt(grime: f32) -> Msg {
    let g = if grime.is_finite() { grime } else { 0.0 };
    if g < 0.25 {
        Msg::StateClean
    } else if g < 0.7 {
        Msg::StateDirty
    } else {
        Msg::StateFilthy
    }
}

/// The diet, from how many of the four groups it has had lately.
pub fn diet(groups: u8) -> Msg {
    match groups {
        4.. => Msg::StateVaried,
        2 | 3 => Msg::StatePlain,
        _ => Msg::StateMeagre,
    }
}

/// How fast breath comes back, from the comfort multiplier: on the same
/// lines the page coloured it by.
pub fn recovery(multiplier: f32) -> Msg {
    let m = if multiplier.is_finite() { multiplier } else { 1.0 };
    if m < 0.85 {
        Msg::StateRecoverySlow
    } else if m < 1.05 {
        Msg::StateRecoveryUsual
    } else {
        Msg::StateRecoveryQuick
    }
}

/// The pack, by the stage it is at -- the same five the rules read
/// (`load::burden`), so the word changes exactly where the walk does.
pub fn load(kilograms: f32) -> Msg {
    use primitive_shared::load::{burden, Burden};
    match burden(kilograms) {
        Burden::Light => Msg::LoadLight,
        Burden::Laden => Msg::LoadHeavy,
        Burden::Heavy => Msg::LoadVeryHeavy,
        Burden::Staggering => Msg::LoadStaggering,
        Burden::Immovable => Msg::LoadImmovable,
    }
}

/// A recipe's odds, from its failure chance: reliable, down to luck,
/// unlikely.
///
/// A knife head fails one time in two, and "down to luck" is what that
/// is; "unlikely" is kept for worse than two in three.
pub fn chance(failure: f32) -> Msg {
    let f = if failure.is_finite() { failure } else { 0.0 };
    if f <= 0.2 {
        Msg::ChanceReliable
    } else if f <= 0.65 {
        Msg::ChanceLuck
    } else {
        Msg::ChanceUnlikely
    }
}

/// Every word the health page can write in its reading column, for the
/// layout to measure once: the column is as wide as the widest of them in
/// the language being read, so the wounds beside it never move as a state
/// changes.
pub const VITAL_WORDS: &[Msg] = &[
    Msg::StateWhole,
    Msg::StateHurt,
    Msg::StateBadlyHurt,
    Msg::StateDying,
    Msg::StateFed,
    Msg::StateHungry,
    Msg::StateStarving,
    Msg::StateWatered,
    Msg::StateThirsty,
    Msg::StateParched,
    Msg::StateDehydrated,
    Msg::StateBreathEasy,
    Msg::StateWinded,
    Msg::StateSpent,
    Msg::StateRested,
    Msg::StateTired,
    Msg::StateWornOut,
    Msg::StateComfortable,
    Msg::StateChilly,
    Msg::StateShivering,
    Msg::StateFreezing,
    Msg::StateHot,
    Msg::StateOverheated,
    Msg::StateDry,
    Msg::StateDamp,
    Msg::StateSoaked,
    Msg::StateClean,
    Msg::StateDirty,
    Msg::StateFilthy,
    Msg::StateVaried,
    Msg::StatePlain,
    Msg::StateMeagre,
    Msg::StateRecoverySlow,
    Msg::StateRecoveryUsual,
    Msg::StateRecoveryQuick,
];

/// The pack's and the recipe's words, for the test that every word has a
/// row.
#[cfg(test)]
pub const OTHER_WORDS: &[Msg] = &[
    Msg::HudWhole,
    Msg::HudHurt,
    Msg::HudBadlyHurt,
    Msg::HudDying,
    Msg::LoadLight,
    Msg::LoadHeavy,
    Msg::LoadVeryHeavy,
    Msg::LoadStaggering,
    Msg::LoadImmovable,
    Msg::Load,
    Msg::ChanceReliable,
    Msg::ChanceLuck,
    Msg::ChanceUnlikely,
    Msg::DetailedNumbers,
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::lang::Language;

    #[test]
    fn every_state_has_a_word_in_every_language_and_the_font_can_draw_it() {
        for &msg in VITAL_WORDS.iter().chain(OTHER_WORDS) {
            for language in Language::ALL {
                let text = language.text(msg);
                assert!(!text.is_empty() && text != "???", "{msg:?} has no words in {language:?}");
                for c in text.chars() {
                    assert!(crate::engine::texture::GLYPHS.contains(c), "{msg:?} in {language:?} needs a glyph for {c:?}");
                }
                // A word, not a number: the whole point.
                assert!(!text.chars().any(|c| c.is_ascii_digit()), "{msg:?} in {language:?} is a number: {text}");
            }
        }
    }

    #[test]
    fn a_body_reads_worse_as_it_gets_worse_and_never_the_other_way() {
        // Each reading, walked from best to worst, never steps back up.
        fn rank(words: &[Msg], word: Msg) -> usize {
            words.iter().position(|&w| w == word).expect("a word outside its own scale")
        }
        let health = [Msg::StateWhole, Msg::StateHurt, Msg::StateBadlyHurt, Msg::StateDying];
        let thirst = [Msg::StateWatered, Msg::StateThirsty, Msg::StateParched, Msg::StateDehydrated];
        let hunger = [Msg::StateFed, Msg::StateHungry, Msg::StateStarving];
        let (mut h, mut t, mut f) = (0, 0, 0);
        for step in 0..=100 {
            let left = 1.0 - step as f32 / 100.0;
            let (nh, nt, nf) = (rank(&health, super::health(left)), rank(&thirst, super::thirst(left)), rank(&hunger, super::hunger(left)));
            assert!(nh >= h && nt >= t && nf >= f, "a reading got better as the bar fell, at {left}");
            (h, t, f) = (nh, nt, nf);
        }
        assert_eq!(super::health(1.0), Msg::StateWhole);
        assert_eq!(super::health(0.1), Msg::StateDying);
        assert_eq!(super::hunger(0.0), Msg::StateStarving);
        assert_eq!(super::thirst(0.0), Msg::StateDehydrated);
    }

    #[test]
    fn the_pack_word_changes_exactly_where_the_walk_does() {
        use primitive_shared::load::{CARRY_CAPACITY_KG, FREE_CARRY_KG, STAGGER_KG, WALK_ONLY_KG};
        let mut last = load(0.0);
        let mut changes = Vec::new();
        for tenth in 0..=1500 {
            let kg = tenth as f32 / 10.0;
            let word = load(kg);
            if word != last {
                changes.push(kg);
                last = word;
            }
        }
        // Each line is crossed a tenth of a kilo past it: the stage is
        // "up to and including".
        let lines = [FREE_CARRY_KG, WALK_ONLY_KG, STAGGER_KG, CARRY_CAPACITY_KG];
        assert_eq!(changes.len(), lines.len(), "{changes:?}");
        for (at, line) in changes.iter().zip(lines) {
            assert!((at - line - 0.1).abs() < 1e-3, "the word changed at {at} kg, not past {line}");
        }
    }

    #[test]
    fn the_huds_health_word_is_no_wider_than_the_figure_it_replaced() {
        // "20/20" is five letters, and the well is fitted to it; a longer
        // word is drawn smaller than the figure was, and a third of the
        // size is a smudge.
        for language in Language::ALL {
            for msg in [Msg::HudWhole, Msg::HudHurt, Msg::HudBadlyHurt, Msg::HudDying] {
                let text = language.text(msg);
                assert!(text.chars().count() <= 5, "{msg:?} in {language:?} is {text:?}, wider than \"20/20\"");
            }
        }
        assert_eq!(health_short(1.0), Msg::HudWhole);
        assert_eq!(health_short(0.05), Msg::HudDying);
    }

    #[test]
    fn a_knife_head_is_down_to_luck_and_splitting_a_log_is_not() {
        assert_eq!(chance(0.0), Msg::ChanceReliable);
        assert_eq!(chance(0.5), Msg::ChanceLuck);
        assert_eq!(chance(0.9), Msg::ChanceUnlikely);
    }

    #[test]
    fn the_cold_has_three_words_and_the_skin_decides_between_the_first_two() {
        use primitive_shared::body::{Comfort, CHILLED, FREEZING};
        assert_eq!(warmth(Comfort::Cold, CHILLED - 0.5), Msg::StateChilly);
        assert_eq!(warmth(Comfort::Cold, FREEZING + 0.5), Msg::StateShivering);
        assert_eq!(warmth(Comfort::Freezing, FREEZING - 3.0), Msg::StateFreezing);
        assert_eq!(warmth(Comfort::Scorching, 50.0), Msg::StateOverheated);
    }
}
